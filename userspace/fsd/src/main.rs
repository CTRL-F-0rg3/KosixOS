#![no_std]
#![no_main]

extern crate alloc;

mod boot;
mod file;

use alloc::string::String;
use alloc::vec::Vec;

use kfat::{BlockDevice, Fat, partitions};
use rt::dev;
use rt::println;
use rt::scheme::{Scheme, Server};

use crate::boot::BootScheme;
use crate::file::{FileScheme, Volume};

rt::entry!(main);

pub const DISK: u32 = 0;

#[derive(Clone, Copy)]
pub struct Disk {
    start: u64,
}

impl BlockDevice for Disk {
    fn read_sectors(&self, lba: u64, buf: &mut [u8]) -> bool {
        buf.chunks_mut(128 * 512).enumerate().all(|(i, chunk)| dev::blk_read(DISK, self.start + lba + i as u64 * 128, chunk))
    }
}

impl kosixfs::Device for Disk {
    fn read(&mut self, block: u64, buf: &mut [u8]) -> bool {
        dev::blk_read(DISK, self.start + block * 8, buf)
    }

    fn write(&mut self, block: u64, buf: &[u8]) -> bool {
        dev::blk_write(DISK, self.start + block * 8, buf)
    }

    fn flush(&mut self) -> bool {
        dev::blk_flush(DISK)
    }
}

fn clock() -> u64 {
    rt::time::unix_ns() / 1_000_000_000
}

fn main() {
    let Some(info) = dev::blk_info(DISK) else {
        println!("[fsd] brak dysku");
        return;
    };
    let len = info.model.iter().position(|&b| b == 0).unwrap_or(info.model.len());
    let model = String::from_utf8_lossy(&info.model[..len]).into_owned();
    let parts = partitions(&Disk { start: 0 });
    let mut volume = None;
    let mut boot = None;
    for p in &parts {
        let disk = Disk { start: p.start };
        if volume.is_none()
            && let Ok(fs) = kosixfs::Fs::mount(disk, clock)
        {
            println!("[fsd] file: KosixFS na partycji {} ({} MiB)", p.name, p.sectors / 2048);
            volume = Some(Volume { fs, size: p.sectors * 512 });
            continue;
        }
        if boot.is_none()
            && let Some(fat) = Fat::mount(Disk { start: 0 }, p.start)
        {
            println!("[fsd] boot: FAT na partycji {}", p.name);
            boot = Some(fat);
        }
    }
    let mut server = Server::default();
    let mut file = FileScheme::new(volume, model);
    let mut boot = BootScheme::new(boot);
    let mut table: Vec<(&str, &mut dyn Scheme)> = Vec::new();
    if file.mounted() && server.register("file").is_ok() {
        table.push(("file", &mut file));
    }
    if boot.mounted() && server.register("boot").is_ok() {
        table.push(("boot", &mut boot));
    }
    if table.is_empty() {
        println!("[fsd] nic do obsłużenia");
        return;
    }
    server.serve(&mut table);
}
