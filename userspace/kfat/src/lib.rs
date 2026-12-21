//! FAT12/16/32 over a [`BlockDevice`], used for the `boot:` partition.

#![no_std]

extern crate alloc;

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;

pub const SECTOR: usize = 512;

pub trait BlockDevice {
    fn read_sectors(&self, lba: u64, buf: &mut [u8]) -> bool;
}

#[derive(Clone, Debug)]
pub struct Partition {
    pub start: u64,
    pub sectors: u64,
    pub name: String,
}

fn le16(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}

fn le32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn le64(b: &[u8], o: usize) -> u64 {
    le32(b, o) as u64 | (le32(b, o + 4) as u64) << 32
}

pub fn partitions(dev: &impl BlockDevice) -> Vec<Partition> {
    let mut out = Vec::new();
    let mut hdr = [0u8; SECTOR];
    if dev.read_sectors(1, &mut hdr) && &hdr[0..8] == b"EFI PART" {
        let table = le64(&hdr, 72);
        let count = le32(&hdr, 80).min(128) as u64;
        let size = le32(&hdr, 84) as usize;
        if (128..=SECTOR).contains(&size) {
            let per = SECTOR / size;
            let mut buf = [0u8; SECTOR];
            for i in 0..count {
                if (i as usize).is_multiple_of(per) && !dev.read_sectors(table + i / per as u64, &mut buf) {
                    break;
                }
                let e = &buf[(i as usize % per) * size..][..size];
                if e[0..16].iter().all(|&b| b == 0) {
                    continue;
                }
                let (first, last) = (le64(e, 32), le64(e, 40));
                let name: String = char::decode_utf16((0..36).map(|k| le16(e, 56 + k * 2)).take_while(|&c| c != 0))
                    .map(|c| c.unwrap_or('?'))
                    .collect();
                out.push(Partition { start: first, sectors: last + 1 - first, name });
            }
            return out;
        }
    }
    let mut mbr = [0u8; SECTOR];
    if dev.read_sectors(0, &mut mbr) && mbr[510] == 0x55 && mbr[511] == 0xAA {
        for i in 0..4 {
            let e = &mbr[446 + i * 16..][..16];
            let (start, sectors) = (le32(e, 8) as u64, le32(e, 12) as u64);
            if e[4] != 0 && sectors != 0 {
                out.push(Partition { start, sectors, name: alloc::format!("part{}", i + 1) });
            }
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FatType {
    Fat12,
    Fat16,
    Fat32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub is_dir: bool,
    pub size: u32,
    cluster: u32,
}

pub struct Fat<D: BlockDevice> {
    dev: D,
    start: u64,
    kind: FatType,
    sectors_per_cluster: u64,
    fat_start: u64,
    root_start: u64,
    root_sectors: u64,
    data_start: u64,
    root_cluster: u32,
    clusters: u32,
    fat_cache: RefCell<(u64, [u8; SECTOR * 2])>,
}

impl<D: BlockDevice> Fat<D> {
    pub fn mount(dev: D, start: u64) -> Option<Self> {
        let mut bs = [0u8; SECTOR];
        if !dev.read_sectors(start, &mut bs) || bs[510] != 0x55 || bs[511] != 0xAA {
            return None;
        }
        let bytes_per_sector = le16(&bs, 11) as u64;
        let spc = bs[13] as u64;
        let reserved = le16(&bs, 14) as u64;
        let fats = bs[16] as u64;
        let root_entries = le16(&bs, 17) as u64;
        let total = match le16(&bs, 19) {
            0 => le32(&bs, 32) as u64,
            n => n as u64,
        };
        let fat_size = match le16(&bs, 22) {
            0 => le32(&bs, 36) as u64,
            n => n as u64,
        };
        if bytes_per_sector != SECTOR as u64 || spc == 0 || fats == 0 || fat_size == 0 {
            return None;
        }
        let root_sectors = (root_entries * 32).div_ceil(SECTOR as u64);
        let fat_start = start + reserved;
        let root_start = fat_start + fats * fat_size;
        let data_start = root_start + root_sectors;
        let clusters = ((total - (data_start - start)) / spc) as u32;
        let kind = if clusters < 4085 {
            FatType::Fat12
        } else if clusters < 65525 {
            FatType::Fat16
        } else {
            FatType::Fat32
        };
        Some(Fat {
            dev,
            start,
            kind,
            sectors_per_cluster: spc,
            fat_start,
            root_start,
            root_sectors,
            data_start,
            root_cluster: if kind == FatType::Fat32 { le32(&bs, 44) } else { 0 },
            clusters,
            fat_cache: RefCell::new((u64::MAX, [0; SECTOR * 2])),
        })
    }

    pub fn kind(&self) -> FatType {
        self.kind
    }

    pub fn start(&self) -> u64 {
        self.start
    }

    pub fn total_bytes(&self) -> u64 {
        self.clusters as u64 * self.sectors_per_cluster * SECTOR as u64
    }

    fn fat_entry(&self, cluster: u32) -> u32 {
        let offset = match self.kind {
            FatType::Fat12 => cluster as u64 + cluster as u64 / 2,
            FatType::Fat16 => cluster as u64 * 2,
            FatType::Fat32 => cluster as u64 * 4,
        };
        let sector = self.fat_start + offset / SECTOR as u64;
        let mut cache = self.fat_cache.borrow_mut();
        if cache.0 != sector {
            if !self.dev.read_sectors(sector, &mut cache.1) {
                return 0x0FFF_FFFF;
            }
            cache.0 = sector;
        }
        let o = (offset % SECTOR as u64) as usize;
        let buf = &cache.1;
        match self.kind {
            FatType::Fat12 => {
                let v = le16(buf, o) as u32;
                if cluster & 1 == 1 { v >> 4 } else { v & 0xFFF }
            }
            FatType::Fat16 => le16(buf, o) as u32,
            FatType::Fat32 => le32(buf, o) & 0x0FFF_FFFF,
        }
    }

    fn is_end(&self, v: u32) -> bool {
        v < 2
            || match self.kind {
                FatType::Fat12 => v >= 0xFF8,
                FatType::Fat16 => v >= 0xFFF8,
                FatType::Fat32 => v >= 0x0FFF_FFF8,
            }
    }

    fn chain(&self, first: u32) -> Vec<u32> {
        let mut out = Vec::new();
        let mut c = first;
        while !self.is_end(c) && out.len() <= self.clusters as usize {
            out.push(c);
            c = self.fat_entry(c);
        }
        out
    }

    fn read_cluster(&self, cluster: u32, buf: &mut [u8]) -> bool {
        let lba = self.data_start + (cluster as u64 - 2) * self.sectors_per_cluster;
        self.dev.read_sectors(lba, buf)
    }

    fn cluster_bytes(&self) -> usize {
        self.sectors_per_cluster as usize * SECTOR
    }

    fn read_chain(&self, first: u32, limit: Option<usize>) -> Option<Vec<u8>> {
        let size = self.cluster_bytes();
        let mut out = Vec::new();
        let mut buf = vec![0u8; size];
        for c in self.chain(first) {
            if !self.read_cluster(c, &mut buf) {
                return None;
            }
            out.extend_from_slice(&buf);
            if limit.is_some_and(|l| out.len() >= l) {
                break;
            }
        }
        if let Some(l) = limit {
            out.truncate(l);
        }
        Some(out)
    }

    fn dir_bytes(&self, cluster: u32) -> Option<Vec<u8>> {
        if cluster == 0 && self.kind != FatType::Fat32 {
            let mut buf = vec![0u8; self.root_sectors as usize * SECTOR];
            for (i, chunk) in buf.chunks_mut(SECTOR).enumerate() {
                if !self.dev.read_sectors(self.root_start + i as u64, chunk) {
                    return None;
                }
            }
            return Some(buf);
        }
        self.read_chain(if cluster == 0 { self.root_cluster } else { cluster }, None)
    }

    fn list(&self, cluster: u32) -> Option<Vec<Entry>> {
        let raw = self.dir_bytes(cluster)?;
        let mut out = Vec::new();
        let mut lfn: Vec<(u8, [u16; 13])> = Vec::new();
        for e in raw.as_chunks::<32>().0 {
            match e[0] {
                0x00 => break,
                0xE5 => {
                    lfn.clear();
                    continue;
                }
                _ => {}
            }
            let attr = e[11];
            if attr == 0x0F {
                let mut part = [0u16; 13];
                for (k, off) in [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30].iter().enumerate() {
                    part[k] = le16(e, *off);
                }
                lfn.push((e[0] & 0x3F, part));
                continue;
            }
            if attr & 0x08 != 0 {
                lfn.clear();
                continue;
            }
            let name = if lfn.is_empty() { short_name(e) } else { long_name(&mut lfn) };
            lfn.clear();
            if name == "." || name == ".." {
                continue;
            }
            let cluster = (le16(e, 20) as u32) << 16 | le16(e, 26) as u32;
            out.push(Entry { name, is_dir: attr & 0x10 != 0, size: le32(e, 28), cluster });
        }
        out.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        Some(out)
    }

    pub fn stat(&self, path: &str) -> Option<Entry> {
        let mut cur = Entry { name: String::from("/"), is_dir: true, size: 0, cluster: 0 };
        for part in path.split('/').filter(|p| !p.is_empty()) {
            if !cur.is_dir {
                return None;
            }
            cur = self.list(cur.cluster)?.into_iter().find(|e| e.name.eq_ignore_ascii_case(part))?;
        }
        Some(cur)
    }

    pub fn read_dir(&self, path: &str) -> Option<Vec<Entry>> {
        let e = self.stat(path)?;
        if e.is_dir { self.list(e.cluster) } else { None }
    }

    pub fn read_file(&self, path: &str) -> Option<Vec<u8>> {
        let e = self.stat(path)?;
        if e.is_dir {
            return None;
        }
        if e.size == 0 {
            return Some(Vec::new());
        }
        self.read_chain(e.cluster, Some(e.size as usize))
    }
}

fn short_name(e: &[u8]) -> String {
    let lower_base = e[12] & 0x08 != 0;
    let lower_ext = e[12] & 0x10 != 0;
    let conv = |b: &[u8], lower: bool| -> String {
        let s: String = b.iter().map(|&c| c as char).collect::<String>().trim_end().into();
        if lower { s.to_lowercase() } else { s }
    };
    let mut base = e[0..8].to_vec();
    if base[0] == 0x05 {
        base[0] = 0xE5;
    }
    let base = conv(&base, lower_base);
    let ext = conv(&e[8..11], lower_ext);
    if ext.is_empty() { base } else { alloc::format!("{base}.{ext}") }
}

fn long_name(parts: &mut [(u8, [u16; 13])]) -> String {
    parts.sort_by_key(|p| p.0);
    let units: Vec<u16> = parts.iter().flat_map(|p| p.1).take_while(|&c| c != 0 && c != 0xFFFF).collect();
    char::decode_utf16(units).map(|c| c.unwrap_or('?')).collect()
}
