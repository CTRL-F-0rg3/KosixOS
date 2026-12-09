#![no_std]
#![no_main]

extern crate alloc;

mod nic;

use alloc::format;
use alloc::string::String;

use rt::hw;
use rt::println;
use rt::scheme::{Server, Tree};

rt::entry!(main);

const CLASS_NETWORK: u8 = 0x02;

fn main() {
    let mut tree = Tree::default();
    let mut list = String::new();
    let mut count = 0;
    for dev in hw::pci_devices().iter().filter(|d| d.class == CLASS_NETWORK) {
        let name = format!("eth{count}");
        let Some(n) = nic::probe(dev) else {
            println!("[netd] {:04x}:{:04x} @ {}: brak sterownika", dev.vendor, dev.device, dev.location());
            continue;
        };
        count += 1;
        let mac = n.mac.as_ref().map_or_else(|| String::from("nieznany"), nic::mac_text);
        let link = match &n.link {
            Some(l) if l.up && l.speed_mbps > 0 => format!("łącze up {} Mb/s {}", l.speed_mbps, if l.full_duplex { "full" } else { "half" }),
            Some(l) if l.up => String::from("łącze up"),
            Some(_) => String::from("łącze down"),
            None => String::from("łącze nieznane"),
        };
        let line = format!("{name}  {}  {}  {mac}  {link}", n.driver, n.model);
        println!("[netd] {line}");
        list.push_str(&line);
        list.push('\n');
        tree.set(
            &name,
            format!(
                "interfejs: {name}\nmodel: {}\nsterownik: {} (szkielet)\nPCI: {:04x}:{:04x} @ {} irq {}\nMAC: {mac}\n{link}\nbrak: pierścienie DMA RX/TX, przerwania, stos IP\n",
                n.model,
                n.driver,
                dev.vendor,
                dev.device,
                dev.location(),
                dev.irq
            ),
        );
    }
    if count == 0 {
        return;
    }
    tree.set("interfaces", list);
    let mut server = Server::default();
    if server.register("net").is_ok() {
        server.serve(&mut [("net", &mut tree)]);
    }
}
