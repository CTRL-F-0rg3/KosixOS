#![no_std]
#![no_main]

extern crate alloc;

mod device;
mod e1000;
mod iface;
mod nic;
mod rtl8169;
mod socket;
mod usbnet;

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::net::Ipv4Addr;

use rt::fs::{Error, KIND_DIR, KIND_FILE, KIND_SOCKET, Result, Stat};
use rt::hw;
use rt::println;
use rt::scheme::{self, Handles, OP_CALL, OP_CLOSE, OP_FSTAT, OP_FSYNC, OP_OPEN, OP_READ, OP_WRITE, Packet};
use smoltcp::iface::SocketHandle;

use iface::Iface;
use socket::{Ports, Progress, Proto, Socket};

rt::entry!(main);

const CLASS_NETWORK: u8 = 0x02;
const KCALL_POLL: u64 = 0x4B50;
const FIONREAD: u64 = 0x541B;
const BUFFER: usize = 256 * 1024;
const IDLE_MS: u64 = 10;
/// Upper bound on a sleep with nothing pending at all.
const MAX_IDLE_MS: u64 = 1000;
/// Requests served before the interfaces get their turn again: clients that
/// poll their sockets in a loop must not starve packet processing.
const REQUESTS_PER_ROUND: usize = 32;
const NONBLOCK: u8 = 1;
/// How often USB network adapters are looked for (they come and go).
const USB_SCAN_MS: u64 = 1000;

/// `net:` scheme
///   net:/interfaces       one line per interface: name, driver, model, MAC, link, IPv4, prefix length
///                         (fields separated by two spaces)
///   net:/eth0             details: MAC, link, IPv4, gateway, DNS, counters
///   net:/routes           default route
///   net:/ping/1.2.3.4     sends 4 echo requests, the file is the report
///   net:tcp, net:udp      sockets, driven by read/write and the CALL_* requests
enum Handle {
    Info { dir: bool, data: Vec<u8>, pos: usize },
    Socket(Socket),
}

enum Wait {
    Connect,
    Read { len: usize },
    Write { data: Vec<u8>, done: usize },
    RecvFrom { len: usize },
    Poll { events: i32, deadline: Option<u64> },
    Accept,
}

struct Waiter {
    request: u64,
    handle: usize,
    wait: Wait,
}

struct Net {
    scheme: u64,
    ifaces: Vec<Iface>,
    passive: Vec<String>,
    handles: Handles<Handle>,
    waiters: Vec<Waiter>,
    lingering: Vec<(usize, SocketHandle)>,
    ports: Ports,
    accepted: Vec<(u32, Socket)>,
    next_token: u32,
    usb_seen: Vec<usize>,
    next_usb_scan: u64,
}

fn reply(request: u64, result: Result<usize>, data: &[u8]) {
    let code = match result {
        Ok(n) => n as isize,
        Err(e) => e.code(),
    };
    scheme::reply(request, code, data);
}

fn status(request: u64, errno: i32) {
    reply(request, Ok(0), &errno.to_le_bytes());
}

fn int_at(data: &[u8], at: usize) -> i32 {
    data.get(at..at + 4).map_or(0, |b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

impl Net {
    fn listing(&self) -> String {
        let mut s = String::from("interfaces\nroutes\nping/\ntcp\nudp\n");
        for i in &self.ifaces {
            s.push_str(&i.name);
            s.push('\n');
        }
        s
    }

    fn interfaces(&self) -> String {
        let mut s = String::new();
        for line in self.ifaces.iter().map(Iface::summary).chain(self.passive.iter().cloned()) {
            s.push_str(&line);
            s.push('\n');
        }
        s
    }

    fn open(&mut self, path: &str) -> Result<usize> {
        let name = String::from(scheme::normalize(path).trim_start_matches('/'));
        let handle = match name.as_str() {
            "tcp" => Handle::Socket(Socket::new(Proto::Tcp)),
            "udp" => Handle::Socket(Socket::new(Proto::Udp)),
            n if n.starts_with("accepted/") => {
                let token: u32 = n[9..].parse().map_err(|_| Error::Invalid)?;
                let at = self.accepted.iter().position(|(t, _)| *t == token).ok_or(Error::NotFound)?;
                Handle::Socket(self.accepted.swap_remove(at).1)
            }
            "" => Handle::Info { dir: true, data: self.listing().into_bytes(), pos: 0 },
            "ping" => Handle::Info { dir: true, data: Vec::new(), pos: 0 },
            "interfaces" => Handle::Info { dir: false, data: self.interfaces().into_bytes(), pos: 0 },
            "routes" => Handle::Info { dir: false, data: self.ifaces.iter().map(Iface::routes).collect::<String>().into_bytes(), pos: 0 },
            n if n.starts_with("ping/") => {
                let target: Ipv4Addr = n[5..].parse().map_err(|_| Error::Invalid)?;
                let i = socket::route(&self.ifaces, Some(target)).ok_or(Error::NotFound)?;
                Handle::Info { dir: false, data: self.ifaces[i].ping(target, 4).into_bytes(), pos: 0 }
            }
            n => {
                let iface = self.ifaces.iter().find(|i| i.name == n).ok_or(Error::NotFound)?;
                Handle::Info { dir: false, data: iface.describe().into_bytes(), pos: 0 }
            }
        };
        Ok(self.handles.insert(handle))
    }

    fn close(&mut self, id: usize) {
        self.waiters.retain(|w| {
            let gone = w.handle == id;
            if gone {
                reply(w.request, Err(Error::BadHandle), &[]);
            }
            !gone
        });
        if let Ok(Handle::Socket(sock)) = self.handles.remove(id) {
            socket::release(sock, &mut self.ifaces, &mut self.lingering);
        }
    }

    fn handle(&mut self, pkt: &Packet, data: &[u8]) {
        match pkt.op {
            OP_OPEN => {
                let result = core::str::from_utf8(data).map_err(|_| Error::Invalid).and_then(|p| self.open(p));
                return reply(pkt.id, result, &[]);
            }
            OP_CLOSE => {
                self.close(pkt.handle as usize);
                if pkt.pid != 0 {
                    reply(pkt.id, Ok(0), &[]);
                }
                return;
            }
            _ => {}
        }
        let id = pkt.handle as usize;
        let Ok(handle) = self.handles.get(id) else { return reply(pkt.id, Err(Error::BadHandle), &[]) };
        let sock = match handle {
            Handle::Info { dir, data: content, pos } => return info_request(pkt, *dir, content, pos),
            Handle::Socket(sock) => sock,
        };
        let wait = match (pkt.op, pkt.arg0) {
            (OP_READ, _) => Wait::Read { len: pkt.len as usize },
            (OP_WRITE, _) => Wait::Write { data: data.to_vec(), done: 0 },
            (OP_FSTAT, _) => {
                let st = Stat { kind: KIND_SOCKET, mode: 0o666, nlink: 1, ..Stat::default() };
                return reply(pkt.id, Ok(0), stat_bytes(&st));
            }
            (OP_FSYNC, _) => return reply(pkt.id, Ok(0), &[]),
            (OP_CALL, KCALL_POLL) => {
                let deadline = match int_at(data, 4) {
                    0 => Some(0),
                    t if t > 0 => Some(rt::time::now_ms() + t as u64),
                    _ => None,
                };
                Wait::Poll { events: int_at(data, 0), deadline }
            }
            (OP_CALL, FIONREAD) => {
                let queued = match sock.bound {
                    Some(b) if sock.proto == Proto::Tcp => socket::tcp_state(&mut self.ifaces, b).recv_queue(),
                    _ => 0,
                };
                return reply(pkt.id, Ok(0), &(queued as i32).to_le_bytes());
            }
            (OP_CALL, socket::CALL_CONNECT) => {
                let Some((ip, port)) = socket::endpoint(data) else { return reply(pkt.id, Err(Error::Invalid), &[]) };
                let errno = socket::connect(sock, &mut self.ifaces, &mut self.ports, ip, port);
                if errno != 0 || sock.proto == Proto::Udp {
                    return status(pkt.id, errno);
                }
                if data.get(6).is_some_and(|f| f & NONBLOCK != 0) {
                    return status(pkt.id, socket::EINPROGRESS);
                }
                Wait::Connect
            }
            (OP_CALL, socket::CALL_BIND) => {
                let Some((_, port)) = socket::endpoint(data) else { return reply(pkt.id, Err(Error::Invalid), &[]) };
                let errno = match sock.proto {
                    Proto::Udp => socket::bind_udp(sock, &mut self.ifaces, &mut self.ports, port),
                    Proto::Tcp => {
                        sock.local_port = port;
                        0
                    }
                };
                return status(pkt.id, errno);
            }
            (OP_CALL, socket::CALL_SENDTO) => {
                let Some((ip, port)) = socket::endpoint(data) else { return reply(pkt.id, Err(Error::Invalid), &[]) };
                let result = socket::send_to(sock, &mut self.ifaces, &mut self.ports, ip, port, &data[6..]);
                return reply(pkt.id, result, &[]);
            }
            (OP_CALL, socket::CALL_RECVFROM) => Wait::RecvFrom { len: (pkt.len as usize).saturating_sub(6) },
            (OP_CALL, socket::CALL_SOCKNAME) => return reply(pkt.id, Ok(0), &socket::local_name(sock, &self.ifaces)),
            (OP_CALL, socket::CALL_PEERNAME) => {
                return match socket::peer_name(sock, &mut self.ifaces) {
                    Some(name) => reply(pkt.id, Ok(0), &name),
                    None => reply(pkt.id, Err(Error::NotFound), &[]),
                };
            }
            (OP_CALL, socket::CALL_ERROR) => {
                socket::settle(sock, &mut self.ifaces);
                let errno = core::mem::take(&mut sock.error);
                return status(pkt.id, errno);
            }
            (OP_CALL, socket::CALL_LISTEN) => {
                let errno = socket::listen(sock, &mut self.ifaces, &mut self.ports, int_at(data, 0).max(1) as usize);
                return status(pkt.id, errno);
            }
            (OP_CALL, socket::CALL_ACCEPT) => {
                if sock.listening.is_empty() {
                    return status(pkt.id, socket::EINVAL);
                }
                let nonblock = data.first().is_some_and(|f| f & NONBLOCK != 0);
                if nonblock && !socket::pending_accept(sock, &mut self.ifaces) {
                    return status(pkt.id, socket::EAGAIN);
                }
                Wait::Accept
            }
            (OP_CALL, socket::CALL_SHUTDOWN) => {
                socket::shutdown(sock, &mut self.ifaces);
                return reply(pkt.id, Ok(0), &[]);
            }
            _ => return reply(pkt.id, Err(Error::NoSys), &[]),
        };
        self.waiters.push(Waiter { request: pkt.id, handle: id, wait });
    }

    fn try_finish(&mut self, w: &mut Waiter, now: u64) -> bool {
        let Ok(Handle::Socket(sock)) = self.handles.get(w.handle) else {
            reply(w.request, Err(Error::BadHandle), &[]);
            return true;
        };
        let ifaces = &mut self.ifaces;
        match &mut w.wait {
            Wait::Accept => {
                let Some(mut conn) = socket::accept(sock, ifaces) else { return false };
                let peer = socket::peer_name(&mut conn, ifaces).unwrap_or_default();
                self.next_token = self.next_token.wrapping_add(1);
                let token = self.next_token;
                self.accepted.push((token, conn));
                let mut out = 0i32.to_le_bytes().to_vec();
                out.extend_from_slice(&token.to_le_bytes());
                out.extend_from_slice(&peer);
                reply(w.request, Ok(0), &out);
            }
            Wait::Connect => {
                socket::settle(sock, ifaces);
                if sock.connecting {
                    return false;
                }
                status(w.request, core::mem::take(&mut sock.error));
            }
            Wait::Read { len } => match socket::read(sock, ifaces, *len) {
                Progress::Pending => return false,
                Progress::Done(Ok(data)) => {
                    scheme::deliver(w.request, data.len() as isize, &data);
                }
                Progress::Done(Err(e)) => reply(w.request, Err(e), &[]),
            },
            Wait::RecvFrom { len } => match socket::recv_from(sock, ifaces, *len) {
                Progress::Pending => return false,
                Progress::Done(Ok(data)) => {
                    scheme::deliver(w.request, data.len() as isize, &data);
                }
                Progress::Done(Err(e)) => reply(w.request, Err(e), &[]),
            },
            Wait::Write { data, done } => match socket::write(sock, ifaces, data, done) {
                Progress::Pending => return false,
                Progress::Done(result) => reply(w.request, result, &[]),
            },
            Wait::Poll { events, deadline } => {
                let ready = socket::events(sock, ifaces, *events);
                if ready == 0 && deadline.is_none_or(|d| now < d) {
                    return false;
                }
                reply(w.request, Ok(ready as usize), &[]);
            }
        }
        true
    }

    fn service(&mut self) {
        let now = rt::time::now_ms();
        let mut waiters = core::mem::take(&mut self.waiters);
        waiters.retain_mut(|w| !self.try_finish(w, now));
        waiters.append(&mut self.waiters);
        self.waiters = waiters;
        socket::reap(&mut self.ifaces, &mut self.lingering);
    }

    fn poll_ifaces(&mut self) -> bool {
        let mut busy = false;
        let mut lost = false;
        for i in &mut self.ifaces {
            busy |= i.poll();
            lost |= core::mem::take(&mut i.lost_link);
        }
        if lost {
            self.ifaces.iter_mut().for_each(Iface::rewrite_resolv);
        }
        busy
    }

    /// Adds an interface for each newly plugged USB network adapter. One
    /// that is unplugged keeps its interface (sockets refer to interfaces
    /// by position) with the link down; plugging it again adds a new one.
    fn scan_usb(&mut self) {
        let now = rt::time::now_ms();
        if now < self.next_usb_scan {
            return;
        }
        self.next_usb_scan = now + USB_SCAN_MS;
        for dev in hw::pkt_devices() {
            if dev.kind() != hw::PktKind::Ethernet || !dev.present() || self.usb_seen.contains(&dev.handle()) {
                continue;
            }
            self.usb_seen.push(dev.handle());
            let name = format!("usb{}", self.ifaces.iter().filter(|i| i.name.starts_with("usb")).count());
            let model = format!("{} {:04x}:{:04x}", dev.model(), dev.vendor, dev.product);
            let iface = Iface::new(name, model, "usbnet", alloc::boxed::Box::new(usbnet::UsbNic::new(&dev)));
            println!("[netd] {} (USB)", iface.summary());
            self.ifaces.push(iface);
        }
    }

    /// How long nothing needs doing: smoltcp timers, poll() deadlines and,
    /// for a card without interrupts, IDLE_MS. Interrupts end the wait early.
    fn idle_ms(&mut self) -> u64 {
        let now = rt::time::now_ms();
        let stack = self.ifaces.iter_mut().map(Iface::delay_ms).min().unwrap_or(u64::MAX);
        let deadline = self
            .waiters
            .iter()
            .filter_map(|w| match w.wait {
                Wait::Poll { deadline: Some(d), .. } => Some(d.saturating_sub(now)),
                _ => None,
            })
            .min()
            .unwrap_or(u64::MAX);
        let nic = if self.ifaces.iter().any(|i| !i.loopback && !i.interrupts) { IDLE_MS } else { MAX_IDLE_MS };
        stack.min(deadline).min(nic)
    }

    fn serve(&mut self, pkt: &Packet, buf: &[u8]) {
        let len = if pkt.op == OP_READ { 0 } else { (pkt.len as usize).min(buf.len()) };
        self.handle(pkt, &buf[..len]);
    }

    fn run(&mut self) -> ! {
        let mut buf = vec![0u8; BUFFER];
        loop {
            self.scan_usb();
            let mut busy = self.poll_ifaces();
            let mut pkt = Packet::default();
            let mut served = 0;
            while served < REQUESTS_PER_ROUND && scheme::recv(self.scheme, &mut pkt, &mut buf, true) >= 0 {
                self.serve(&pkt, &buf);
                busy = true;
                served += 1;
                pkt = Packet::default();
            }
            if busy {
                self.poll_ifaces();
            }
            self.service();
            let idle_ms = self.idle_ms();
            if !busy && idle_ms > 0 {
                if scheme::recv_timeout(self.scheme, &mut pkt, &mut buf, idle_ms * 1_000_000) >= 0 {
                    self.serve(&pkt, &buf);
                }
            }
        }
    }
}

fn stat_bytes(st: &Stat) -> &[u8] {
    unsafe { core::slice::from_raw_parts(st as *const Stat as *const u8, core::mem::size_of::<Stat>()) }
}

fn info_request(pkt: &Packet, dir: bool, data: &[u8], pos: &mut usize) {
    match pkt.op {
        OP_READ => {
            let start = (*pos).min(data.len());
            let n = (pkt.len as usize).min(data.len() - start);
            *pos += n;
            reply(pkt.id, Ok(n), &data[start..start + n]);
        }
        OP_FSTAT => {
            let st = Stat { kind: if dir { KIND_DIR } else { KIND_FILE }, mode: 0o444, size: data.len() as u64, nlink: 1, ..Stat::default() };
            reply(pkt.id, Ok(0), stat_bytes(&st));
        }
        OP_WRITE => reply(pkt.id, Err(Error::ReadOnly), &[]),
        _ => reply(pkt.id, Err(Error::NoSys), &[]),
    }
}

fn probe(net: &mut Net) {
    for dev in hw::pci_devices().iter().filter(|d| d.class == CLASS_NETWORK) {
        let name = format!("eth{}", net.ifaces.len() - 1);
        let info = nic::probe(dev);
        match nic::open(dev) {
            Some(mut driver) => {
                let (model, drv) = info.as_ref().map_or((String::from("?"), "?"), |n| (n.model.clone(), n.driver));
                let interrupts = hw::irq_claim_msi(dev).is_some() && driver.enable_interrupts();
                let mut iface = Iface::new(name, model, drv, driver);
                iface.interrupts = interrupts;
                println!("[netd] {} ({})", iface.summary(), if interrupts { "msi" } else { "polling" });
                net.ifaces.push(iface);
            }
            None => {
                let what = match (&info, dev.subclass) {
                    (Some(n), _) => {
                        let mac = n.mac.as_ref().map_or_else(|| String::from("?"), nic::mac_text);
                        let link = match &n.link {
                            Some(l) if l.up => format!("łącze up {} Mb/s{}", l.speed_mbps, if l.full_duplex { " full" } else { "" }),
                            Some(_) => String::from("łącze down"),
                            None => String::from("łącze ?"),
                        };
                        format!("{} {} {mac} {link} (tylko informacje, brak sterownika RX/TX)", n.driver, n.model)
                    }
                    (None, 0x80) => String::from("karta Wi-Fi - brak sterownika"),
                    _ => String::from("brak sterownika"),
                };
                let line = format!("{:04x}:{:04x} @ {}: {}", dev.vendor, dev.device, dev.location(), what);
                println!("[netd] {line}");
                net.passive.push(line);
            }
        }
    }
}

fn main() {
    let mut net = Net {
        scheme: 0,
        ifaces: vec![Iface::loopback()],
        passive: Vec::new(),
        handles: Handles::default(),
        waiters: Vec::new(),
        lingering: Vec::new(),
        ports: Ports::new(),
        accepted: Vec::new(),
        next_token: 0,
        usb_seen: Vec::new(),
        next_usb_scan: 0,
    };
    probe(&mut net);
    net.scheme = match scheme::create("net") {
        Ok(id) => id,
        Err(e) => {
            println!("[netd] nie można zarejestrować schematu net: {}", e.message());
            return;
        }
    };
    net.run()
}
