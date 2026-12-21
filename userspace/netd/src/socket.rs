use alloc::vec;
use alloc::vec::Vec;
use core::net::Ipv4Addr;

use rt::fs::{Error, Result};
use smoltcp::iface::SocketHandle;
use smoltcp::socket::{tcp, udp};
use smoltcp::time::Duration;
use smoltcp::wire::{IpAddress, IpEndpoint, IpListenEndpoint};

use crate::iface::Iface;

pub const CALL_CONNECT: u64 = 0x4E01;
pub const CALL_BIND: u64 = 0x4E02;
pub const CALL_SENDTO: u64 = 0x4E03;
pub const CALL_RECVFROM: u64 = 0x4E04;
pub const CALL_SOCKNAME: u64 = 0x4E05;
pub const CALL_PEERNAME: u64 = 0x4E06;
pub const CALL_ERROR: u64 = 0x4E07;
pub const CALL_SHUTDOWN: u64 = 0x4E08;
pub const CALL_LISTEN: u64 = 0x4E09;
pub const CALL_ACCEPT: u64 = 0x4E0A;

pub const POLLIN: i32 = 0x001;
pub const POLLOUT: i32 = 0x004;
pub const POLLERR: i32 = 0x008;
pub const POLLHUP: i32 = 0x010;

pub const ENETUNREACH: i32 = 101;
pub const EISCONN: i32 = 106;
pub const ECONNREFUSED: i32 = 111;
pub const EINPROGRESS: i32 = 115;
pub const EADDRINUSE: i32 = 98;
pub const EINVAL: i32 = 22;
pub const EAGAIN: i32 = 11;

const TCP_BUFFER: usize = 256 * 1024;
const UDP_PACKETS: usize = 32;
const UDP_BUFFER: usize = 64 * 1024;
const CONNECT_TIMEOUT_S: u64 = 30;
const FIRST_EPHEMERAL: u16 = 49152;
const MAX_BACKLOG: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Proto {
    Tcp,
    Udp,
}

pub struct Socket {
    pub proto: Proto,
    pub bound: Option<(usize, SocketHandle)>,
    pub local_port: u16,
    pub connecting: bool,
    pub error: i32,
    pub listening: Vec<(usize, SocketHandle)>,
}

impl Socket {
    pub fn new(proto: Proto) -> Socket {
        Socket { proto, bound: None, local_port: 0, connecting: false, error: 0, listening: Vec::new() }
    }

    fn accepted(local_port: u16, bound: (usize, SocketHandle)) -> Socket {
        Socket { proto: Proto::Tcp, bound: Some(bound), local_port, connecting: false, error: 0, listening: Vec::new() }
    }
}

pub struct Ports(u16);

impl Ports {
    pub fn new() -> Ports {
        Ports(FIRST_EPHEMERAL + (rt::time::now_ns() % 8000) as u16)
    }

    pub fn next(&mut self) -> u16 {
        self.0 = if self.0 == u16::MAX { FIRST_EPHEMERAL } else { self.0 + 1 };
        self.0
    }
}

pub fn endpoint(data: &[u8]) -> Option<(Ipv4Addr, u16)> {
    let ip = Ipv4Addr::new(*data.first()?, *data.get(1)?, *data.get(2)?, *data.get(3)?);
    let port = u16::from_be_bytes([*data.get(4)?, *data.get(5)?]);
    Some((ip, port))
}

pub fn encode_endpoint(ip: Ipv4Addr, port: u16) -> [u8; 6] {
    let o = ip.octets();
    let p = port.to_be_bytes();
    [o[0], o[1], o[2], o[3], p[0], p[1]]
}

fn ipv4(addr: IpAddress) -> Ipv4Addr {
    match addr {
        IpAddress::Ipv4(ip) => ip,
    }
}

fn tcp_socket() -> tcp::Socket<'static> {
    let mut s = tcp::Socket::new(tcp::SocketBuffer::new(vec![0; TCP_BUFFER]), tcp::SocketBuffer::new(vec![0; TCP_BUFFER]));
    s.set_timeout(Some(Duration::from_secs(CONNECT_TIMEOUT_S)));
    s.set_nagle_enabled(false);
    s
}

fn udp_socket() -> udp::Socket<'static> {
    let buffer = || udp::PacketBuffer::new(vec![udp::PacketMetadata::EMPTY; UDP_PACKETS], vec![0; UDP_BUFFER]);
    udp::Socket::new(buffer(), buffer())
}

pub fn route(ifaces: &[Iface], to: Option<Ipv4Addr>) -> Option<usize> {
    if let Some(ip) = to
        && (ip.is_loopback() || ifaces.iter().any(|i| i.loopback && i.ip() == Some(ip)))
    {
        return ifaces.iter().position(|i| i.loopback);
    }
    // a neighbour or the DNS server of one interface (a phone sharing its
    // connection) is only reachable through that interface
    if let Some(i) = to.and_then(|ip| ifaces.iter().position(|i| !i.loopback && i.reaches(ip))) {
        return Some(i);
    }
    ifaces.iter().position(|i| i.configured() && !i.loopback).or_else(|| ifaces.iter().position(|i| i.loopback))
}

fn listener(port: u16) -> Option<tcp::Socket<'static>> {
    let mut s = tcp_socket();
    s.set_timeout(None);
    s.listen(port).ok()?;
    Some(s)
}

pub fn listen(sock: &mut Socket, ifaces: &mut [Iface], ports: &mut Ports, backlog: usize) -> i32 {
    if sock.proto != Proto::Tcp || sock.bound.is_some() {
        return EINVAL;
    }
    if !sock.listening.is_empty() {
        return 0;
    }
    if sock.local_port == 0 {
        sock.local_port = ports.next();
    }
    let depth = backlog.clamp(1, MAX_BACKLOG);
    for (i, iface) in ifaces.iter_mut().enumerate() {
        for _ in 0..depth {
            let Some(l) = listener(sock.local_port) else { return EADDRINUSE };
            sock.listening.push((i, iface.sockets.add(l)));
        }
    }
    0
}

fn arrived(ifaces: &mut [Iface], b: (usize, SocketHandle)) -> bool {
    matches!(tcp_state(ifaces, b).state(), tcp::State::Established | tcp::State::CloseWait)
}

pub fn pending_accept(sock: &mut Socket, ifaces: &mut [Iface]) -> bool {
    sock.listening.clone().into_iter().any(|b| arrived(ifaces, b))
}

pub fn accept(sock: &mut Socket, ifaces: &mut [Iface]) -> Option<Socket> {
    let at = sock.listening.clone().into_iter().position(|b| arrived(ifaces, b))?;
    let (i, handle) = sock.listening[at];
    match listener(sock.local_port) {
        Some(fresh) => sock.listening[at] = (i, ifaces[i].sockets.add(fresh)),
        None => {
            sock.listening.remove(at);
        }
    }
    tcp_state(ifaces, (i, handle)).set_timeout(Some(Duration::from_secs(CONNECT_TIMEOUT_S)));
    Some(Socket::accepted(sock.local_port, (i, handle)))
}

pub fn connect(sock: &mut Socket, ifaces: &mut [Iface], ports: &mut Ports, ip: Ipv4Addr, port: u16) -> i32 {
    if sock.bound.is_some() {
        return EISCONN;
    }
    let Some(i) = route(ifaces, Some(ip)) else { return ENETUNREACH };
    let iface = &mut ifaces[i];
    let local = if sock.local_port != 0 { sock.local_port } else { ports.next() };
    match sock.proto {
        Proto::Tcp => {
            let handle = iface.sockets.add(tcp_socket());
            let cx = iface.net.context();
            let result = iface.sockets.get_mut::<tcp::Socket>(handle).connect(cx, (IpAddress::Ipv4(ip), port), local);
            if result.is_err() {
                iface.sockets.remove(handle);
                return ECONNREFUSED;
            }
            sock.bound = Some((i, handle));
            sock.connecting = true;
        }
        Proto::Udp => {
            let handle = iface.sockets.add(udp_socket());
            if iface.sockets.get_mut::<udp::Socket>(handle).bind(local).is_err() {
                iface.sockets.remove(handle);
                return EADDRINUSE;
            }
            sock.bound = Some((i, handle));
        }
    }
    sock.local_port = local;
    0
}

pub fn bind_udp(sock: &mut Socket, ifaces: &mut [Iface], ports: &mut Ports, port: u16) -> i32 {
    if sock.bound.is_some() {
        return EISCONN;
    }
    let Some(i) = route(ifaces, None) else { return ENETUNREACH };
    let local = if port == 0 { ports.next() } else { port };
    let handle = ifaces[i].sockets.add(udp_socket());
    if ifaces[i].sockets.get_mut::<udp::Socket>(handle).bind(IpListenEndpoint { addr: None, port: local }).is_err() {
        ifaces[i].sockets.remove(handle);
        return EADDRINUSE;
    }
    sock.bound = Some((i, handle));
    sock.local_port = local;
    0
}

pub fn tcp_state(ifaces: &mut [Iface], (i, h): (usize, SocketHandle)) -> &mut tcp::Socket<'static> {
    ifaces[i].sockets.get_mut::<tcp::Socket>(h)
}

pub fn udp_state(ifaces: &mut [Iface], (i, h): (usize, SocketHandle)) -> &mut udp::Socket<'static> {
    ifaces[i].sockets.get_mut::<udp::Socket>(h)
}

pub fn settle(sock: &mut Socket, ifaces: &mut [Iface]) {
    let (Proto::Tcp, Some(b), true) = (sock.proto, sock.bound, sock.connecting) else { return };
    match tcp_state(ifaces, b).state() {
        tcp::State::Established | tcp::State::CloseWait => sock.connecting = false,
        tcp::State::Closed => {
            sock.connecting = false;
            sock.error = ECONNREFUSED;
        }
        _ => {}
    }
}

pub fn events(sock: &mut Socket, ifaces: &mut [Iface], wanted: i32) -> i32 {
    settle(sock, ifaces);
    if !sock.listening.is_empty() {
        return if pending_accept(sock, ifaces) { POLLIN & wanted } else { 0 };
    }
    let Some(b) = sock.bound else {
        return if sock.proto == Proto::Udp { POLLOUT & wanted } else { POLLHUP };
    };
    let mut ready = 0;
    match sock.proto {
        Proto::Tcp => {
            if sock.connecting {
                return 0;
            }
            if sock.error != 0 {
                return POLLERR | POLLHUP | POLLOUT | POLLIN;
            }
            let s = tcp_state(ifaces, b);
            if s.can_recv() || !s.may_recv() {
                ready |= POLLIN;
            }
            if s.can_send() {
                ready |= POLLOUT;
            }
            if !s.may_recv() && !s.may_send() {
                ready |= POLLHUP;
            }
        }
        Proto::Udp => {
            let s = udp_state(ifaces, b);
            if s.can_recv() {
                ready |= POLLIN;
            }
            if s.can_send() {
                ready |= POLLOUT;
            }
        }
    }
    ready & (wanted | POLLERR | POLLHUP)
}

pub enum Progress<T> {
    Done(T),
    Pending,
}

pub fn read(sock: &mut Socket, ifaces: &mut [Iface], len: usize) -> Progress<Result<Vec<u8>>> {
    settle(sock, ifaces);
    let Some(b) = sock.bound else { return Progress::Done(Err(Error::BadHandle)) };
    if sock.connecting {
        return Progress::Pending;
    }
    match sock.proto {
        Proto::Tcp => {
            let s = tcp_state(ifaces, b);
            if s.can_recv() {
                let mut out = vec![0; len.min(s.recv_queue()).max(1)];
                let n = s.recv_slice(&mut out).unwrap_or(0);
                out.truncate(n);
                Progress::Done(Ok(out))
            } else if !s.may_recv() {
                Progress::Done(Ok(Vec::new()))
            } else {
                Progress::Pending
            }
        }
        Proto::Udp => match recv_from(sock, ifaces, len) {
            Progress::Done(Ok(mut out)) => Progress::Done(Ok(out.split_off(6))),
            Progress::Done(Err(e)) => Progress::Done(Err(e)),
            Progress::Pending => Progress::Pending,
        },
    }
}

pub fn recv_from(sock: &mut Socket, ifaces: &mut [Iface], len: usize) -> Progress<Result<Vec<u8>>> {
    let Some(b) = sock.bound else { return Progress::Done(Err(Error::BadHandle)) };
    let s = udp_state(ifaces, b);
    if !s.can_recv() {
        return Progress::Pending;
    }
    let mut payload = vec![0; len.max(1)];
    match s.recv_slice(&mut payload) {
        Ok((n, meta)) => {
            let mut out = encode_endpoint(ipv4(meta.endpoint.addr), meta.endpoint.port).to_vec();
            out.extend_from_slice(&payload[..n]);
            Progress::Done(Ok(out))
        }
        Err(_) => Progress::Done(Err(Error::Io)),
    }
}

pub fn write(sock: &mut Socket, ifaces: &mut [Iface], data: &[u8], done: &mut usize) -> Progress<Result<usize>> {
    settle(sock, ifaces);
    let Some(b) = sock.bound else { return Progress::Done(Err(Error::BrokenPipe)) };
    if sock.connecting {
        return Progress::Pending;
    }
    if sock.proto == Proto::Udp {
        return Progress::Done(Err(Error::Invalid));
    }
    let s = tcp_state(ifaces, b);
    if !s.may_send() {
        return Progress::Done(if *done > 0 { Ok(*done) } else { Err(Error::BrokenPipe) });
    }
    *done += s.send_slice(&data[*done..]).unwrap_or(0);
    if *done < data.len() { Progress::Pending } else { Progress::Done(Ok(*done)) }
}

pub fn send_to(sock: &mut Socket, ifaces: &mut [Iface], ports: &mut Ports, ip: Ipv4Addr, port: u16, payload: &[u8]) -> Result<usize> {
    if sock.bound.is_none() && bind_udp(sock, ifaces, ports, 0) != 0 {
        return Err(Error::Io);
    }
    if let Some(i) = route(ifaces, Some(ip)) {
        move_udp(sock, ifaces, i);
    }
    let b = sock.bound.ok_or(Error::Io)?;
    let target = IpEndpoint::new(IpAddress::Ipv4(ip), port);
    match udp_state(ifaces, b).send_slice(payload, target) {
        Ok(()) => Ok(payload.len()),
        Err(udp::SendError::BufferFull) => Err(Error::Busy),
        Err(_) => Err(Error::Io),
    }
}

/// A UDP socket bound before its first datagram (the resolver binds port 0
/// first) follows the destination to the interface that reaches it.
fn move_udp(sock: &mut Socket, ifaces: &mut [Iface], to: usize) {
    let Some((from, handle)) = sock.bound else { return };
    if from == to {
        return;
    }
    let mut moved = udp_socket();
    if moved.bind(IpListenEndpoint { addr: None, port: sock.local_port }).is_err() {
        return;
    }
    ifaces[from].sockets.remove(handle);
    sock.bound = Some((to, ifaces[to].sockets.add(moved)));
}

pub fn local_name(sock: &Socket, ifaces: &[Iface]) -> [u8; 7] {
    let ip = sock.bound.and_then(|(i, _)| ifaces[i].ip()).unwrap_or(Ipv4Addr::UNSPECIFIED);
    let [a, b, c, d, e, f] = encode_endpoint(ip, sock.local_port);
    let proto = match sock.proto {
        Proto::Tcp => 1,
        Proto::Udp => 2,
    };
    [a, b, c, d, e, f, proto]
}

pub fn peer_name(sock: &mut Socket, ifaces: &mut [Iface]) -> Option<[u8; 6]> {
    let b = sock.bound?;
    if sock.proto != Proto::Tcp {
        return None;
    }
    let remote = tcp_state(ifaces, b).remote_endpoint()?;
    Some(encode_endpoint(ipv4(remote.addr), remote.port))
}

pub fn shutdown(sock: &mut Socket, ifaces: &mut [Iface]) {
    if let (Proto::Tcp, Some(b)) = (sock.proto, sock.bound) {
        tcp_state(ifaces, b).close();
    }
}

pub fn release(sock: Socket, ifaces: &mut [Iface], lingering: &mut Vec<(usize, SocketHandle)>) {
    for &(i, h) in &sock.listening {
        ifaces[i].sockets.remove(h);
    }
    let Some(b) = sock.bound else { return };
    match sock.proto {
        Proto::Tcp => {
            tcp_state(ifaces, b).close();
            lingering.push(b);
        }
        Proto::Udp => {
            ifaces[b.0].sockets.remove(b.1);
        }
    }
}

pub fn reap(ifaces: &mut [Iface], lingering: &mut Vec<(usize, SocketHandle)>) {
    lingering.retain(|&b| {
        let state = tcp_state(ifaces, b).state();
        let finished = matches!(state, tcp::State::Closed | tcp::State::TimeWait);
        if finished {
            ifaces[b.0].sockets.remove(b.1);
        }
        !finished
    });
}
