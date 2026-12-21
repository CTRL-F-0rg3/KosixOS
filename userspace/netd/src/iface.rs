use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::net::Ipv4Addr;

use rt::time;
use smoltcp::iface::{Config, Interface, PollResult, SocketHandle, SocketSet};
use smoltcp::phy::ChecksumCapabilities;
use smoltcp::socket::{dhcpv4, icmp};
use smoltcp::time::Instant;
use smoltcp::wire::{
    ArpOperation, ArpPacket, ArpRepr, EthernetAddress, EthernetFrame, EthernetProtocol, EthernetRepr, HardwareAddress, Icmpv4Packet, Icmpv4Repr, IpAddress, IpCidr,
};

use crate::device::NicDevice;
use crate::nic::{Driver, Loopback, mac_text};

const RESOLV_CONF: &str = "/etc/resolv.conf";
const PING_IDENT: u16 = 0x4B58;
const PING_TIMEOUT_MS: u64 = 1000;
/// smoltcp forgets a neighbour after 60 s and asks for at most one address
/// per second, so the gateway and DNS server are asked for ahead of time.
const ARP_REFRESH_MS: u64 = 30_000;

pub fn now() -> Instant {
    Instant::from_millis(time::now_ms() as i64)
}

pub struct Iface {
    pub name: String,
    pub model: String,
    pub driver_name: &'static str,
    pub mac: [u8; 6],
    dev: NicDevice,
    pub net: Interface,
    pub sockets: SocketSet<'static>,
    dhcp: Option<SocketHandle>,
    pub loopback: bool,
    /// The card interrupts on receive, so it need not be polled.
    pub interrupts: bool,
    gateway: Option<Ipv4Addr>,
    dns: Option<Ipv4Addr>,
    resolv_written: bool,
    was_up: bool,
    /// Set when the link went down; the owner clears it.
    pub lost_link: bool,
    ping_seq: u16,
    next_arp: u64,
}

impl Iface {
    pub fn new(name: String, model: String, driver_name: &'static str, nic: Box<dyn Driver>) -> Iface {
        let mac = nic.mac();
        let mut dev = NicDevice::new(nic);
        let mut config = Config::new(HardwareAddress::Ethernet(EthernetAddress(mac)));
        config.random_seed = time::now_ns() ^ u64::from_le_bytes([mac[0], mac[1], mac[2], mac[3], mac[4], mac[5], 0, 0]);
        let net = Interface::new(config, &mut dev, now());
        let mut sockets = SocketSet::new(Vec::new());
        let dhcp = Some(sockets.add(dhcpv4::Socket::new()));
        Iface { name, model, driver_name, mac, dev, net, sockets, dhcp, loopback: false, interrupts: false, gateway: None, dns: None, resolv_written: false, was_up: false, lost_link: false, ping_seq: 0, next_arp: 0 }
    }

    pub fn loopback() -> Iface {
        let mut iface = Iface::new(String::from("lo"), String::from("loopback"), "lo", Box::new(Loopback::new()));
        if let Some(dhcp) = iface.dhcp.take() {
            iface.sockets.remove(dhcp);
        }
        iface.loopback = true;
        iface.was_up = true;
        iface.net.update_ip_addrs(|addrs| {
            let _ = addrs.push(IpCidr::new(IpAddress::v4(127, 0, 0, 1), 8));
        });
        iface
    }

    pub fn ip(&self) -> Option<Ipv4Addr> {
        self.net.ipv4_addr()
    }

    pub fn configured(&self) -> bool {
        self.ip().is_some()
    }

    /// The address is on this interface's network or is its DNS server.
    pub fn reaches(&self, ip: Ipv4Addr) -> bool {
        self.configured() && (self.dns == Some(ip) || self.net.ip_addrs().iter().any(|c| c.contains_addr(&IpAddress::Ipv4(ip))))
    }

    pub fn link_text(&self) -> String {
        let (up, speed, full) = self.dev.nic.link();
        match (up, speed) {
            (false, _) => String::from("łącze down"),
            (true, 0) => String::from("łącze up"),
            (true, _) => format!("łącze up {speed} Mb/s {}", if full { "full" } else { "half" }),
        }
    }

    pub fn poll(&mut self) -> bool {
        if self.interrupts {
            self.dev.nic.ack_interrupts();
        }
        let (up, _, _) = self.dev.nic.link();
        if up != self.was_up {
            rt::println!("[netd] {}: {}", self.name, self.link_text());
            self.was_up = up;
            if !up {
                self.deconfigure();
                self.lost_link = true;
            }
        }
        if !up {
            return false;
        }
        let changed = self.net.poll(now(), &mut self.dev, &mut self.sockets) == PollResult::SocketStateChanged;
        self.write_resolv();
        self.refresh_neighbors();
        let Some(dhcp) = self.dhcp else { return changed };
        let event = self.sockets.get_mut::<dhcpv4::Socket>(dhcp).poll();
        match event {
            Some(dhcpv4::Event::Configured(c)) => {
                let address = c.address;
                let router = c.router;
                let dns = c.dns_servers.first().copied();
                self.configure(IpCidr::Ipv4(address), router, dns);
                true
            }
            Some(dhcpv4::Event::Deconfigured) => {
                self.deconfigure();
                true
            }
            None => changed,
        }
    }

    pub fn delay_ms(&mut self) -> u64 {
        if self.dev.nic.pending() {
            return 0;
        }
        self.net.poll_delay(now(), &self.sockets).map_or(u64::MAX, |d| d.total_millis())
    }

    fn configure(&mut self, address: IpCidr, router: Option<Ipv4Addr>, dns: Option<Ipv4Addr>) {
        self.net.update_ip_addrs(|addrs| {
            addrs.clear();
            let _ = addrs.push(address);
        });
        match router {
            Some(r) => {
                let _ = self.net.routes_mut().add_default_ipv4_route(r);
            }
            None => {
                self.net.routes_mut().remove_default_ipv4_route();
            }
        }
        self.gateway = router;
        self.dns = dns;
        self.next_arp = 0;
        rt::println!("[netd] {}: {} brama {} DNS {}", self.name, address, opt_ip(router), opt_ip(dns));
        self.resolv_written = false;
        self.write_resolv();
    }

    fn refresh_neighbors(&mut self) {
        let Some(ip) = self.ip() else { return };
        let now = time::now_ms();
        if self.loopback || now < self.next_arp {
            return;
        }
        self.next_arp = now + ARP_REFRESH_MS;
        let on_link = |a: &Ipv4Addr| self.net.ip_addrs().iter().any(|c| c.contains_addr(&IpAddress::Ipv4(*a)));
        let mut targets: Vec<Ipv4Addr> = [self.gateway, self.dns].into_iter().flatten().filter(on_link).collect();
        targets.dedup();
        for target in targets {
            let frame = arp_request(self.mac, ip, target);
            self.dev.nic.send(&frame);
        }
    }

    /// Another interface lost its DNS server: offer ours again.
    pub fn rewrite_resolv(&mut self) {
        self.resolv_written = false;
    }

    fn write_resolv(&mut self) {
        if self.resolv_written {
            return;
        }
        let Some(dns) = self.dns else { return };
        self.resolv_written = rt::fs::write(RESOLV_CONF, format!("nameserver {dns}\n").as_bytes()).is_ok();
    }

    fn deconfigure(&mut self) {
        self.net.update_ip_addrs(|addrs| addrs.clear());
        self.net.routes_mut().remove_default_ipv4_route();
        self.gateway = None;
        self.dns = None;
    }

    pub fn describe(&self) -> String {
        let (rx, tx) = self.dev.nic.counters();
        let state = if self.configured() { "skonfigurowany (DHCP)" } else if self.was_up { "DHCP w toku" } else { "czeka na łącze" };
        let address = self.net.ip_addrs().first().map_or_else(|| String::from("0.0.0.0"), |a| format!("{a}"));
        format!(
            "interfejs: {}\nmodel: {}\nsterownik: {}\nMAC: {}\n{}\nstan: {}\nIPv4: {}\nbrama: {}\nDNS: {}\npakiety RX: {}\npakiety TX: {}\n",
            self.name,
            self.model,
            self.driver_name,
            mac_text(&self.mac),
            self.link_text(),
            state,
            address,
            opt_ip(self.gateway),
            opt_ip(self.dns),
            rx,
            tx
        )
    }

    pub fn summary(&self) -> String {
        let ip = self.ip().map_or_else(|| String::from("brak IP"), |ip| format!("{ip}"));
        let prefix = self.net.ip_addrs().first().map_or(0, IpCidr::prefix_len);
        format!("{}  {}  {}  {}  {}  {}  {}", self.name, self.driver_name, self.model, mac_text(&self.mac), self.link_text(), ip, prefix)
    }

    pub fn routes(&self) -> String {
        match self.gateway {
            Some(gw) => format!("default via {gw} dev {}\n", self.name),
            None => String::new(),
        }
    }

    fn wait<T>(&mut self, timeout_ms: u64, mut done: impl FnMut(&mut Iface) -> Option<T>) -> Option<T> {
        let end = time::now_ms() + timeout_ms;
        loop {
            self.poll();
            if let Some(v) = done(self) {
                return Some(v);
            }
            if time::now_ms() >= end {
                return None;
            }
            time::sleep_ms(1);
        }
    }

    pub fn ping(&mut self, target: Ipv4Addr, count: u16) -> String {
        let mut out = format!("PING {target} z {} ({})\n", opt_ip(self.ip()), self.name);
        if !self.configured() {
            out.push_str("brak adresu IP (DHCP jeszcze nie zakończony albo brak łącza)\n");
            return out;
        }
        let buffer = || icmp::PacketBuffer::new(vec![icmp::PacketMetadata::EMPTY; 8], vec![0; 2048]);
        let mut socket = icmp::Socket::new(buffer(), buffer());
        if socket.bind(icmp::Endpoint::Ident(PING_IDENT)).is_err() {
            out.push_str("nie można otworzyć gniazda ICMP\n");
            return out;
        }
        let handle = self.sockets.add(socket);
        let mut received = 0;
        for _ in 0..count {
            self.ping_seq = self.ping_seq.wrapping_add(1);
            let seq = self.ping_seq;
            let sent = time::now_ns();
            self.send_echo(handle, target, seq);
            match self.wait(PING_TIMEOUT_MS, |s| s.echo_reply(handle, seq)) {
                Some(at) => {
                    received += 1;
                    let us = (at - sent) / 1000;
                    out.push_str(&format!("odpowiedź od {target}: icmp_seq={seq} czas={}.{:03} ms\n", us / 1000, us % 1000));
                }
                None => out.push_str(&format!("icmp_seq={seq}: brak odpowiedzi\n")),
            }
        }
        self.sockets.remove(handle);
        out.push_str(&format!("--- {count} wysłano, {received} odebrano ---\n"));
        out
    }

    fn send_echo(&mut self, handle: SocketHandle, target: Ipv4Addr, seq: u16) {
        let payload = b"KosixOS ping payload 0123456789abcdef";
        let repr = Icmpv4Repr::EchoRequest { ident: PING_IDENT, seq_no: seq, data: payload };
        let socket = self.sockets.get_mut::<icmp::Socket>(handle);
        if let Ok(buf) = socket.send(repr.buffer_len(), IpAddress::Ipv4(target)) {
            repr.emit(&mut Icmpv4Packet::new_unchecked(buf), &ChecksumCapabilities::default());
        }
    }

    fn echo_reply(&mut self, handle: SocketHandle, seq: u16) -> Option<u64> {
        let socket = self.sockets.get_mut::<icmp::Socket>(handle);
        while socket.can_recv() {
            let (data, _) = socket.recv().ok()?;
            let packet = Icmpv4Packet::new_checked(data).ok()?;
            if let Ok(Icmpv4Repr::EchoReply { seq_no, .. }) = Icmpv4Repr::parse(&packet, &ChecksumCapabilities::default())
                && seq_no == seq
            {
                return Some(time::now_ns());
            }
        }
        None
    }
}

fn opt_ip(ip: Option<Ipv4Addr>) -> String {
    ip.map_or_else(|| String::from("-"), |ip| format!("{ip}"))
}

fn arp_request(mac: [u8; 6], ip: Ipv4Addr, target: Ipv4Addr) -> Vec<u8> {
    let arp = ArpRepr::EthernetIpv4 {
        operation: ArpOperation::Request,
        source_hardware_addr: EthernetAddress(mac),
        source_protocol_addr: ip,
        target_hardware_addr: EthernetAddress([0; 6]),
        target_protocol_addr: target,
    };
    let eth = EthernetRepr { src_addr: EthernetAddress(mac), dst_addr: EthernetAddress::BROADCAST, ethertype: EthernetProtocol::Arp };
    let mut frame = vec![0; eth.buffer_len() + arp.buffer_len()];
    let mut packet = EthernetFrame::new_unchecked(&mut frame[..]);
    eth.emit(&mut packet);
    arp.emit(&mut ArpPacket::new_unchecked(packet.payload_mut()));
    frame
}
