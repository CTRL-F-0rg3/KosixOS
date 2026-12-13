#![no_std]
#![no_main]

extern crate alloc;

mod boot;
mod file;
mod install;

use alloc::string::String;
use alloc::vec::Vec;

use kfat::{BlockDevice, Fat, partitions};
use rt::dev;
use rt::println;
use rt::scheme::{Scheme, Server};

use crate::boot::BootScheme;
use crate::file::{FileScheme, Volume};
use crate::install::Installer;

rt::entry!(main);

const REQUEST_SECTORS: u64 = 128;
const REQUESTS_PER_STEP: usize = 16;

#[derive(Clone, Copy)]
pub struct Disk {
    dev: u32,
    start: u64,
}

impl BlockDevice for Disk {
    fn read_sectors(&self, lba: u64, buf: &mut [u8]) -> bool {
        buf.chunks_mut(REQUEST_SECTORS as usize * 512)
            .enumerate()
            .all(|(i, chunk)| dev::blk_read(self.dev, self.start + lba + i as u64 * REQUEST_SECTORS, chunk))
    }
}

impl kosixfs::Device for Disk {
    fn read(&mut self, block: u64, buf: &mut [u8]) -> bool {
        self.read_sectors(block * 8, buf)
    }

    fn write(&mut self, block: u64, buf: &[u8]) -> bool {
        dev::blk_write(self.dev, self.start + block * 8, buf)
    }

    fn flush(&mut self) -> bool {
        dev::blk_flush(self.dev)
    }
}

fn clock() -> u64 {
    rt::time::unix_ns() / 1_000_000_000
}

/// Search order: the live medium (RAM), then writable disks, then read-only
/// ones. In live mode physical disks are read-only, so the session never
/// touches them.
fn device_order() -> Vec<(u32, dev::BlkInfo)> {
    let mut devs: Vec<(u32, dev::BlkInfo)> = (0..dev::blk_count()).filter_map(|i| dev::blk_info(i).map(|info| (i, info))).collect();
    devs.sort_by_key(|(i, info)| (!info.live(), info.read_only(), *i));
    devs
}

fn main() {
    let devs = device_order();
    if devs.is_empty() {
        println!("[fsd] brak dysku");
        return;
    }
    let mut volume = None;
    let mut boot = None;
    let mut model = String::new();
    let mut volume_dev = None;
    for (idx, info) in &devs {
        let parts = partitions(&Disk { dev: *idx, start: 0 });
        if volume.is_none() && !info.read_only() {
            let whole = kfat::Partition { name: String::from("cały dysk"), start: 0, sectors: info.sectors };
            for p in parts.iter().chain(core::iter::once(&whole)) {
                if let Ok(fs) = kosixfs::Fs::mount(Disk { dev: *idx, start: p.start }, clock) {
                    println!("[fsd] file: KosixFS na {} ({}, {} MiB){}", p.name, info.model(), p.sectors / 2048, if info.live() { " [live]" } else { "" });
                    volume = Some(Volume { fs, size: p.sectors * 512 });
                    model = String::from(info.model());
                    volume_dev = Some(*idx);
                    break;
                }
            }
        }
        if boot.is_none() && (volume_dev.is_none() || volume_dev == Some(*idx)) {
            for p in &parts {
                if let Some(fat) = Fat::mount(Disk { dev: *idx, start: 0 }, p.start) {
                    println!("[fsd] boot: FAT na partycji {} ({})", p.name, info.model());
                    boot = Some(fat);
                    break;
                }
            }
        }
    }
    let live = devs.iter().any(|(_, info)| info.live());
    let mut server = Server::default();
    let mut file = FileScheme::new(volume, model);
    let mut boot = BootScheme::new(boot);
    let mut install = Installer::default();
    let serve_file = file.mounted() && server.register("file").is_ok();
    let serve_boot = boot.mounted() && server.register("boot").is_ok();
    let serve_install = live && serve_file && server.register("install").is_ok();
    if !serve_file && !serve_boot {
        println!("[fsd] nic do obsłużenia");
        return;
    }
    loop {
        let installing = install.pending();
        {
            let mut table: Vec<(&str, &mut dyn Scheme)> = Vec::new();
            if serve_file {
                table.push(("file", &mut file));
            }
            if serve_boot {
                table.push(("boot", &mut boot));
            }
            if serve_install {
                table.push(("install", &mut install));
            }
            if installing {
                // keep the live system responsive while the disk is written
                for _ in 0..REQUESTS_PER_STEP {
                    if !server.serve_once(&mut table, true) {
                        break;
                    }
                }
            } else if !server.serve_once(&mut table, false) {
                rt::time::sleep_ms(10);
            }
        }
        if installing {
            install.step(file.volume_fs());
        }
    }
}
