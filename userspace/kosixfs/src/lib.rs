//! KosixFS, the native file system of KosixOS: on-disk format (4 KiB
//! blocks, owner and mode bits) and file system operations.

#![no_std]

extern crate alloc;

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

pub const BLOCK: usize = 4096;
pub const MAGIC: &[u8; 8] = b"KOSIXFS1";
pub const ROOT: u32 = 1;
pub const NAME_MAX: usize = 255;
pub const KIND_FILE: u16 = 1;
pub const KIND_DIR: u16 = 2;

const INODE_SIZE: usize = 128;
const INODES_PER_BLOCK: u64 = (BLOCK / INODE_SIZE) as u64;
const ENTRY_SIZE: usize = 64;
/// A directory entry holds the inode, kind, name length and the first
/// HEAD_NAME bytes of the name; longer names go on in the entries right
/// after it, each marked with CONT in place of an inode.
const HEAD_NAME: usize = ENTRY_SIZE - 6;
const CONT_NAME: usize = ENTRY_SIZE - 4;
const CONT: u32 = u32::MAX;
const PTRS: u64 = (BLOCK / 4) as u64;
const DIRECT: u64 = 12;
const BITS: u64 = (BLOCK * 8) as u64;
const CACHE_BLOCKS: usize = 512;
const MAX_RUN: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    NotFound,
    NotDir,
    IsDir,
    Exists,
    NotEmpty,
    NoSpace,
    Io,
    NameTooLong,
    Invalid,
    Corrupt,
}

pub type Result<T> = core::result::Result<T, Error>;

pub trait Device {
    fn read(&mut self, block: u64, buf: &mut [u8]) -> bool;
    fn write(&mut self, block: u64, buf: &[u8]) -> bool;
    fn flush(&mut self) -> bool;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Inode {
    pub kind: u16,
    pub links: u16,
    pub mode: u32,
    pub size: u64,
    pub mtime: u64,
    pub ctime: u64,
    pub uid: u32,
    pub gid: u32,
    direct: [u32; DIRECT as usize],
    indirect: u32,
    double: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirEntry {
    pub name: String,
    pub inode: u32,
    pub kind: u16,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct StatFs {
    pub blocks: u64,
    pub free_blocks: u64,
    pub inodes: u32,
    pub free_inodes: u32,
}

#[derive(Clone, Copy, Debug, Default)]
struct Super {
    blocks: u64,
    inodes: u32,
    free_inodes: u32,
    free_blocks: u64,
    block_bitmap: u64,
    block_bitmap_len: u64,
    inode_bitmap: u64,
    inode_bitmap_len: u64,
    inode_table: u64,
    inode_table_len: u64,
    data: u64,
    created: u64,
    label: [u8; 32],
}

fn get16(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}

fn get32(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

fn get64(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

fn put16(b: &mut [u8], o: usize, v: u16) {
    b[o..o + 2].copy_from_slice(&v.to_le_bytes());
}

fn put32(b: &mut [u8], o: usize, v: u32) {
    b[o..o + 4].copy_from_slice(&v.to_le_bytes());
}

fn put64(b: &mut [u8], o: usize, v: u64) {
    b[o..o + 8].copy_from_slice(&v.to_le_bytes());
}

impl Super {
    fn decode(b: &[u8]) -> Option<Super> {
        if &b[0..8] != MAGIC || get32(b, 12) as usize != BLOCK {
            return None;
        }
        let mut label = [0u8; 32];
        label.copy_from_slice(&b[112..144]);
        Some(Super {
            blocks: get64(b, 16),
            inodes: get32(b, 24),
            free_inodes: get32(b, 28),
            free_blocks: get64(b, 32),
            block_bitmap: get64(b, 40),
            block_bitmap_len: get64(b, 48),
            inode_bitmap: get64(b, 56),
            inode_bitmap_len: get64(b, 64),
            inode_table: get64(b, 72),
            inode_table_len: get64(b, 80),
            data: get64(b, 88),
            created: get64(b, 96),
            label,
        })
    }

    fn encode(&self, b: &mut [u8]) {
        b.fill(0);
        b[0..8].copy_from_slice(MAGIC);
        put32(b, 8, 1);
        put32(b, 12, BLOCK as u32);
        put64(b, 16, self.blocks);
        put32(b, 24, self.inodes);
        put32(b, 28, self.free_inodes);
        put64(b, 32, self.free_blocks);
        put64(b, 40, self.block_bitmap);
        put64(b, 48, self.block_bitmap_len);
        put64(b, 56, self.inode_bitmap);
        put64(b, 64, self.inode_bitmap_len);
        put64(b, 72, self.inode_table);
        put64(b, 80, self.inode_table_len);
        put64(b, 88, self.data);
        put64(b, 96, self.created);
        b[112..144].copy_from_slice(&self.label);
    }
}

impl Inode {
    fn decode(b: &[u8]) -> Inode {
        let mut direct = [0u32; DIRECT as usize];
        for (i, d) in direct.iter_mut().enumerate() {
            *d = get32(b, 32 + i * 4);
        }
        Inode {
            kind: get16(b, 0),
            links: get16(b, 2),
            mode: get32(b, 4),
            size: get64(b, 8),
            mtime: get64(b, 16),
            ctime: get64(b, 24),
            direct,
            indirect: get32(b, 80),
            double: get32(b, 84),
            uid: get32(b, 88),
            gid: get32(b, 92),
        }
    }

    fn encode(&self, b: &mut [u8]) {
        b.fill(0);
        put16(b, 0, self.kind);
        put16(b, 2, self.links);
        put32(b, 4, self.mode);
        put64(b, 8, self.size);
        put64(b, 16, self.mtime);
        put64(b, 24, self.ctime);
        for (i, d) in self.direct.iter().enumerate() {
            put32(b, 32 + i * 4, *d);
        }
        put32(b, 80, self.indirect);
        put32(b, 84, self.double);
        put32(b, 88, self.uid);
        put32(b, 92, self.gid);
    }

    pub fn is_dir(&self) -> bool {
        self.kind == KIND_DIR
    }
}

struct Cached {
    data: Box<[u8; BLOCK]>,
    dirty: bool,
    used: u64,
}

pub struct Fs<D: Device> {
    dev: D,
    sb: Super,
    cache: BTreeMap<u64, Cached>,
    tick: u64,
    hint: u64,
    super_dirty: bool,
    clock: fn() -> u64,
}

pub fn split(path: &str) -> (&str, &str) {
    let path = path.trim_end_matches('/');
    match path.rfind('/') {
        Some(i) => (if i == 0 { "/" } else { &path[..i] }, &path[i + 1..]),
        None => ("/", path),
    }
}

fn entry_slots(name_len: usize) -> usize {
    1 + name_len.saturating_sub(HEAD_NAME).div_ceil(CONT_NAME)
}

fn check_name(name: &str) -> Result<()> {
    if name.is_empty() || name == "." || name == ".." || name.contains('/') || name.contains('\0') {
        return Err(Error::Invalid);
    }
    if name.len() > NAME_MAX {
        return Err(Error::NameTooLong);
    }
    Ok(())
}

impl<D: Device> Fs<D> {
    pub fn format(dev: D, blocks: u64, label: &str, clock: fn() -> u64) -> Result<Self> {
        if blocks < 64 {
            return Err(Error::NoSpace);
        }
        let inodes = (blocks / 4).clamp(64, u32::MAX as u64 / 2) as u32;
        let block_bitmap_len = blocks.div_ceil(BITS);
        let inode_bitmap_len = (inodes as u64).div_ceil(BITS);
        let inode_table_len = (inodes as u64).div_ceil(INODES_PER_BLOCK);
        let data = 1 + block_bitmap_len + inode_bitmap_len + inode_table_len;
        if data + 8 > blocks {
            return Err(Error::NoSpace);
        }
        let mut name = [0u8; 32];
        let n = label.len().min(32);
        name[..n].copy_from_slice(&label.as_bytes()[..n]);
        let sb = Super {
            blocks,
            inodes,
            free_inodes: inodes - 2,
            free_blocks: blocks - data,
            block_bitmap: 1,
            block_bitmap_len,
            inode_bitmap: 1 + block_bitmap_len,
            inode_bitmap_len,
            inode_table: 1 + block_bitmap_len + inode_bitmap_len,
            inode_table_len,
            data,
            created: clock(),
            label: name,
        };
        let mut fs = Fs { dev, sb, cache: BTreeMap::new(), tick: 0, hint: data, super_dirty: true, clock };
        for b in 1..data {
            fs.zero_block(b)?;
        }
        for b in 0..data {
            fs.set_bit(fs.sb.block_bitmap, b, true)?;
        }
        for b in blocks..block_bitmap_len * BITS {
            fs.set_bit(fs.sb.block_bitmap, b, true)?;
        }
        fs.set_bit(fs.sb.inode_bitmap, 0, true)?;
        fs.set_bit(fs.sb.inode_bitmap, ROOT as u64, true)?;
        for i in inodes as u64..inode_bitmap_len * BITS {
            fs.set_bit(fs.sb.inode_bitmap, i, true)?;
        }
        let now = fs.now();
        fs.write_inode(ROOT, &Inode { kind: KIND_DIR, links: 1, mode: 0o755, mtime: now, ctime: now, ..Inode::default() })?;
        fs.sync()?;
        Ok(fs)
    }

    pub fn mount(mut dev: D, clock: fn() -> u64) -> Result<Self> {
        let mut buf = vec![0u8; BLOCK];
        if !dev.read(0, &mut buf) {
            return Err(Error::Io);
        }
        let sb = Super::decode(&buf).ok_or(Error::Corrupt)?;
        let hint = sb.data;
        Ok(Fs { dev, sb, cache: BTreeMap::new(), tick: 0, hint, super_dirty: false, clock })
    }

    pub fn label(&self) -> String {
        let n = self.sb.label.iter().position(|&b| b == 0).unwrap_or(32);
        String::from_utf8_lossy(&self.sb.label[..n]).into_owned()
    }

    pub fn statfs(&self) -> StatFs {
        StatFs { blocks: self.sb.blocks, free_blocks: self.sb.free_blocks, inodes: self.sb.inodes, free_inodes: self.sb.free_inodes }
    }

    fn now(&self) -> u64 {
        (self.clock)()
    }

    fn evict(&mut self) -> Result<()> {
        while self.cache.len() >= CACHE_BLOCKS {
            let (&victim, _) = self.cache.iter().min_by_key(|(_, c)| c.used).ok_or(Error::Io)?;
            let entry = self.cache.remove(&victim).ok_or(Error::Io)?;
            if entry.dirty && !self.dev.write(victim, &entry.data[..]) {
                return Err(Error::Io);
            }
        }
        Ok(())
    }

    fn load(&mut self, block: u64, read: bool) -> Result<&mut Cached> {
        if block >= self.sb.blocks {
            return Err(Error::Corrupt);
        }
        self.tick += 1;
        if !self.cache.contains_key(&block) {
            self.evict()?;
            let mut data = Box::new([0u8; BLOCK]);
            if read && !self.dev.read(block, &mut data[..]) {
                return Err(Error::Io);
            }
            self.cache.insert(block, Cached { data, dirty: !read, used: 0 });
        }
        let tick = self.tick;
        let entry = self.cache.get_mut(&block).ok_or(Error::Io)?;
        entry.used = tick;
        Ok(entry)
    }

    fn block(&mut self, block: u64) -> Result<&[u8; BLOCK]> {
        Ok(&self.load(block, true)?.data)
    }

    fn block_mut(&mut self, block: u64) -> Result<&mut [u8; BLOCK]> {
        let entry = self.load(block, true)?;
        entry.dirty = true;
        Ok(&mut entry.data)
    }

    fn zero_block(&mut self, block: u64) -> Result<()> {
        let entry = self.load(block, false)?;
        entry.data.fill(0);
        entry.dirty = true;
        Ok(())
    }

    pub fn sync(&mut self) -> Result<()> {
        if self.super_dirty {
            let mut buf = vec![0u8; BLOCK];
            self.sb.encode(&mut buf);
            if !self.dev.write(0, &buf) {
                return Err(Error::Io);
            }
            self.super_dirty = false;
        }
        for (&b, entry) in self.cache.iter_mut() {
            if entry.dirty {
                if !self.dev.write(b, &entry.data[..]) {
                    return Err(Error::Io);
                }
                entry.dirty = false;
            }
        }
        if self.dev.flush() { Ok(()) } else { Err(Error::Io) }
    }

    fn get_bit(&mut self, start: u64, bit: u64) -> Result<bool> {
        let b = self.block(start + bit / BITS)?;
        let byte = (bit % BITS / 8) as usize;
        Ok(b[byte] & (1 << (bit % 8)) != 0)
    }

    fn set_bit(&mut self, start: u64, bit: u64, on: bool) -> Result<()> {
        let b = self.block_mut(start + bit / BITS)?;
        let byte = (bit % BITS / 8) as usize;
        if on {
            b[byte] |= 1 << (bit % 8);
        } else {
            b[byte] &= !(1 << (bit % 8));
        }
        Ok(())
    }

    fn find_free(&mut self, start: u64, len: u64, total: u64, from: u64) -> Result<Option<u64>> {
        let words = (BLOCK / 8) as u64;
        let first = from.min(total) / BITS;
        for step in 0..len {
            let blk = (first + step) % len;
            let data = self.block(start + blk)?;
            for w in 0..words {
                let word = get64(data, w as usize * 8);
                if word != u64::MAX {
                    let bit = blk * BITS + w * 64 + (!word).trailing_zeros() as u64;
                    if bit < total {
                        return Ok(Some(bit));
                    }
                }
            }
        }
        Ok(None)
    }

    fn alloc_block(&mut self) -> Result<u32> {
        if self.sb.free_blocks == 0 {
            return Err(Error::NoSpace);
        }
        let b = self.find_free(self.sb.block_bitmap, self.sb.block_bitmap_len, self.sb.blocks, self.hint)?.ok_or(Error::NoSpace)?;
        self.set_bit(self.sb.block_bitmap, b, true)?;
        self.zero_block(b)?;
        self.sb.free_blocks -= 1;
        self.super_dirty = true;
        self.hint = b + 1;
        Ok(b as u32)
    }

    fn free_block(&mut self, b: u32) -> Result<()> {
        let b = b as u64;
        if b < self.sb.data || b >= self.sb.blocks {
            return Err(Error::Corrupt);
        }
        if self.get_bit(self.sb.block_bitmap, b)? {
            self.set_bit(self.sb.block_bitmap, b, false)?;
            self.sb.free_blocks += 1;
            self.super_dirty = true;
        }
        self.cache.remove(&b);
        Ok(())
    }

    fn alloc_inode(&mut self) -> Result<u32> {
        if self.sb.free_inodes == 0 {
            return Err(Error::NoSpace);
        }
        let i = self.find_free(self.sb.inode_bitmap, self.sb.inode_bitmap_len, self.sb.inodes as u64, 0)?.ok_or(Error::NoSpace)?;
        self.set_bit(self.sb.inode_bitmap, i, true)?;
        self.sb.free_inodes -= 1;
        self.super_dirty = true;
        Ok(i as u32)
    }

    fn free_inode(&mut self, ino: u32) -> Result<()> {
        self.write_inode(ino, &Inode::default())?;
        self.set_bit(self.sb.inode_bitmap, ino as u64, false)?;
        self.sb.free_inodes += 1;
        self.super_dirty = true;
        Ok(())
    }

    fn inode_location(&self, ino: u32) -> Result<(u64, usize)> {
        if ino == 0 || ino >= self.sb.inodes {
            return Err(Error::Corrupt);
        }
        let ino = ino as u64;
        Ok((self.sb.inode_table + ino / INODES_PER_BLOCK, (ino % INODES_PER_BLOCK) as usize * INODE_SIZE))
    }

    pub fn inode(&mut self, ino: u32) -> Result<Inode> {
        let (b, off) = self.inode_location(ino)?;
        let inode = Inode::decode(&self.block(b)?[off..off + INODE_SIZE]);
        if inode.kind == 0 { Err(Error::NotFound) } else { Ok(inode) }
    }

    fn write_inode(&mut self, ino: u32, inode: &Inode) -> Result<()> {
        let (b, off) = self.inode_location(ino)?;
        inode.encode(&mut self.block_mut(b)?[off..off + INODE_SIZE]);
        Ok(())
    }

    fn ptr(&mut self, table: u32, index: u64) -> Result<u32> {
        Ok(get32(self.block(table as u64)?, index as usize * 4))
    }

    fn set_ptr(&mut self, table: u32, index: u64, value: u32) -> Result<()> {
        put32(self.block_mut(table as u64)?, index as usize * 4, value);
        Ok(())
    }

    fn table(&mut self, slot: &mut u32, alloc: bool) -> Result<Option<u32>> {
        if *slot == 0 {
            if !alloc {
                return Ok(None);
            }
            *slot = self.alloc_block()?;
        }
        Ok(Some(*slot))
    }

    fn child_table(&mut self, parent: u32, index: u64, alloc: bool) -> Result<Option<u32>> {
        let mut slot = self.ptr(parent, index)?;
        let was = slot;
        let r = self.table(&mut slot, alloc)?;
        if slot != was {
            self.set_ptr(parent, index, slot)?;
        }
        Ok(r)
    }

    fn map(&mut self, inode: &mut Inode, index: u64, alloc: bool) -> Result<u32> {
        if index < DIRECT {
            let mut slot = inode.direct[index as usize];
            self.table(&mut slot, alloc)?;
            inode.direct[index as usize] = slot;
            return Ok(slot);
        }
        let index = index - DIRECT;
        let (table, index) = if index < PTRS {
            let Some(t) = self.table(&mut inode.indirect, alloc)? else { return Ok(0) };
            (t, index)
        } else {
            let index = index - PTRS;
            if index >= PTRS * PTRS {
                return Err(Error::NoSpace);
            }
            let Some(outer) = self.table(&mut inode.double, alloc)? else { return Ok(0) };
            let Some(inner) = self.child_table(outer, index / PTRS, alloc)? else { return Ok(0) };
            (inner, index % PTRS)
        };
        Ok(self.child_table(table, index, alloc)?.unwrap_or(0))
    }

    fn unmap(&mut self, inode: &mut Inode, index: u64) -> Result<()> {
        if index < DIRECT {
            let b = core::mem::take(&mut inode.direct[index as usize]);
            return if b != 0 { self.free_block(b) } else { Ok(()) };
        }
        let index = index - DIRECT;
        let (table, index) = if index < PTRS {
            if inode.indirect == 0 {
                return Ok(());
            }
            (inode.indirect, index)
        } else {
            let index = index - PTRS;
            if inode.double == 0 {
                return Ok(());
            }
            let inner = self.ptr(inode.double, index / PTRS)?;
            if inner == 0 {
                return Ok(());
            }
            (inner, index % PTRS)
        };
        let b = self.ptr(table, index)?;
        if b != 0 {
            self.set_ptr(table, index, 0)?;
            self.free_block(b)?;
        }
        Ok(())
    }

    fn shrink(&mut self, inode: &mut Inode, size: u64) -> Result<()> {
        let keep = size.div_ceil(BLOCK as u64);
        let old = inode.size.div_ceil(BLOCK as u64);
        for index in (keep..old).rev() {
            self.unmap(inode, index)?;
        }
        if inode.double != 0 {
            let first = DIRECT + PTRS;
            for k in 0..PTRS {
                if first + k * PTRS >= keep {
                    let inner = self.ptr(inode.double, k)?;
                    if inner != 0 {
                        self.set_ptr(inode.double, k, 0)?;
                        self.free_block(inner)?;
                    }
                }
            }
            if keep <= first {
                let d = core::mem::take(&mut inode.double);
                self.free_block(d)?;
            }
        }
        if keep <= DIRECT && inode.indirect != 0 {
            let t = core::mem::take(&mut inode.indirect);
            self.free_block(t)?;
        }
        let tail = (size % BLOCK as u64) as usize;
        if tail != 0 {
            let b = self.map(inode, size / BLOCK as u64, false)?;
            if b != 0 {
                self.block_mut(b as u64)?[tail..].fill(0);
            }
        }
        inode.size = size;
        Ok(())
    }

    pub fn truncate(&mut self, ino: u32, size: u64) -> Result<()> {
        let mut inode = self.inode(ino)?;
        if inode.is_dir() {
            return Err(Error::IsDir);
        }
        if size < inode.size {
            self.shrink(&mut inode, size)?;
        } else {
            inode.size = size;
        }
        inode.mtime = self.now();
        self.write_inode(ino, &inode)
    }

    pub fn read(&mut self, ino: u32, offset: u64, buf: &mut [u8]) -> Result<usize> {
        let mut inode = self.inode(ino)?;
        if offset >= inode.size {
            return Ok(0);
        }
        let len = (buf.len() as u64).min(inode.size - offset) as usize;
        let mut done = 0;
        while done < len {
            let pos = offset + done as u64;
            let within = (pos % BLOCK as u64) as usize;
            let n = (BLOCK - within).min(len - done);
            let index = pos / BLOCK as u64;
            let b = self.map(&mut inode, index, false)?;
            if within == 0 && n == BLOCK && self.uncached(b) {
                let run = self.uncached_run(&mut inode, index, b, (len - done) / BLOCK)?;
                if !self.dev.read(b as u64, &mut buf[done..done + run * BLOCK]) {
                    return Err(Error::Io);
                }
                done += run * BLOCK;
                continue;
            }
            if b == 0 {
                buf[done..done + n].fill(0);
            } else {
                buf[done..done + n].copy_from_slice(&self.block(b as u64)?[within..within + n]);
            }
            done += n;
        }
        Ok(len)
    }

    fn uncached(&self, block: u32) -> bool {
        block != 0 && !self.cache.contains_key(&(block as u64))
    }

    /// Whole data blocks that lie next to each other on disk and are not
    /// cached can be read straight into the caller's buffer in one request.
    fn uncached_run(&mut self, inode: &mut Inode, index: u64, first: u32, limit: usize) -> Result<usize> {
        let mut run = 1;
        while run < limit.min(MAX_RUN) {
            let next = self.map(inode, index + run as u64, false)?;
            if next != first + run as u32 || !self.uncached(next) {
                break;
            }
            run += 1;
        }
        Ok(run)
    }

    fn write_raw(&mut self, ino: u32, inode: &mut Inode, offset: u64, data: &[u8]) -> Result<usize> {
        let mut done = 0;
        let mut result = Ok(());
        while done < data.len() {
            let pos = offset + done as u64;
            let within = (pos % BLOCK as u64) as usize;
            let n = (BLOCK - within).min(data.len() - done);
            match self.map(inode, pos / BLOCK as u64, true).and_then(|b| self.block_mut(b as u64)) {
                Ok(block) => block[within..within + n].copy_from_slice(&data[done..done + n]),
                Err(e) => {
                    result = Err(e);
                    break;
                }
            }
            done += n;
        }
        inode.size = inode.size.max(offset + done as u64);
        inode.mtime = self.now();
        self.write_inode(ino, inode)?;
        match result {
            Err(e) if done == 0 => Err(e),
            _ => Ok(done),
        }
    }

    pub fn write(&mut self, ino: u32, offset: u64, data: &[u8]) -> Result<usize> {
        let mut inode = self.inode(ino)?;
        if inode.is_dir() {
            return Err(Error::IsDir);
        }
        self.write_raw(ino, &mut inode, offset, data)
    }

    fn dir_bytes(&mut self, dir: u32) -> Result<Vec<u8>> {
        let inode = self.inode(dir)?;
        if !inode.is_dir() {
            return Err(Error::NotDir);
        }
        let mut buf = vec![0u8; inode.size as usize];
        let n = self.read(dir, 0, &mut buf)?;
        buf.truncate(n - n % ENTRY_SIZE);
        Ok(buf)
    }

    fn entries(&mut self, dir: u32) -> Result<Vec<(u64, DirEntry)>> {
        let raw = self.dir_bytes(dir)?;
        let slots = raw.as_chunks::<ENTRY_SIZE>().0;
        let mut out = Vec::new();
        let mut i = 0;
        while i < slots.len() {
            let e = &slots[i];
            let ino = get32(e, 0);
            if ino == 0 || ino == CONT {
                i += 1;
                continue;
            }
            let len = e[5] as usize;
            let mut name = e[6..6 + len.min(HEAD_NAME)].to_vec();
            let mut used = 1;
            while name.len() < len && slots.get(i + used).is_some_and(|c| get32(c, 0) == CONT) {
                let c = &slots[i + used];
                let take = (len - name.len()).min(CONT_NAME);
                name.extend_from_slice(&c[4..4 + take]);
                used += 1;
            }
            let name = String::from_utf8_lossy(&name).into_owned();
            out.push(((i * ENTRY_SIZE) as u64, DirEntry { name, inode: ino, kind: e[4] as u16 }));
            i += used;
        }
        Ok(out)
    }

    pub fn read_dir(&mut self, dir: u32) -> Result<Vec<DirEntry>> {
        let mut list: Vec<DirEntry> = self.entries(dir)?.into_iter().map(|(_, e)| e).collect();
        list.sort_by(|a, b| (b.kind == KIND_DIR).cmp(&(a.kind == KIND_DIR)).then_with(|| a.name.cmp(&b.name)));
        Ok(list)
    }

    fn find(&mut self, dir: u32, name: &str) -> Result<Option<(u64, DirEntry)>> {
        Ok(self.entries(dir)?.into_iter().find(|(_, e)| e.name == name))
    }

    pub fn lookup(&mut self, path: &str) -> Result<u32> {
        let mut ino = ROOT;
        for part in path.split('/').filter(|p| !p.is_empty() && *p != ".") {
            let (_, e) = self.find(ino, part)?.ok_or(Error::NotFound)?;
            ino = e.inode;
        }
        Ok(ino)
    }

    fn add_entry(&mut self, dir: u32, name: &str, ino: u32, kind: u16) -> Result<()> {
        let need = entry_slots(name.len());
        let raw = self.dir_bytes(dir)?;
        let mut run_start = None;
        let mut run = 0;
        for (i, e) in raw.as_chunks::<ENTRY_SIZE>().0.iter().enumerate() {
            if get32(e, 0) != 0 {
                run_start = None;
                run = 0;
                continue;
            }
            run_start.get_or_insert(i);
            run += 1;
            if run == need {
                break;
            }
        }
        // a free run at the very end may grow past the directory's size
        let slot = run_start.map_or(raw.len(), |i| i * ENTRY_SIZE) as u64;
        let mut bytes = vec![0u8; need * ENTRY_SIZE];
        put32(&mut bytes, 0, ino);
        bytes[4] = kind as u8;
        bytes[5] = name.len() as u8;
        let name = name.as_bytes();
        let head = name.len().min(HEAD_NAME);
        bytes[6..6 + head].copy_from_slice(&name[..head]);
        for (k, part) in name[head..].chunks(CONT_NAME).enumerate() {
            let e = &mut bytes[(k + 1) * ENTRY_SIZE..(k + 2) * ENTRY_SIZE];
            put32(e, 0, CONT);
            e[4..4 + part.len()].copy_from_slice(part);
        }
        let mut inode = self.inode(dir)?;
        self.write_raw(dir, &mut inode, slot, &bytes).map(|_| ())
    }

    fn clear_entry(&mut self, dir: u32, offset: u64) -> Result<()> {
        let mut span = vec![0u8; ENTRY_SIZE * entry_slots(NAME_MAX)];
        let n = self.read(dir, offset, &mut span)?;
        let wanted = entry_slots(span[5] as usize);
        let slots = span[..n].as_chunks::<ENTRY_SIZE>().0;
        let used = 1 + slots.iter().skip(1).take(wanted - 1).take_while(|c| get32(*c, 0) == CONT).count();
        let mut inode = self.inode(dir)?;
        self.write_raw(dir, &mut inode, offset, &vec![0u8; used * ENTRY_SIZE])?;
        let entries = self.entries(dir)?;
        let end = entries.last().map(|(o, e)| o + (entry_slots(e.name.len()) * ENTRY_SIZE) as u64).unwrap_or(0);
        if end < inode.size && end.div_ceil(BLOCK as u64) < inode.size.div_ceil(BLOCK as u64) {
            let mut inode = self.inode(dir)?;
            self.shrink(&mut inode, end.div_ceil(BLOCK as u64) * BLOCK as u64)?;
            self.write_inode(dir, &inode)?;
        }
        Ok(())
    }

    pub fn create(&mut self, path: &str, kind: u16) -> Result<u32> {
        let mode = if kind == KIND_DIR { 0o755 } else { 0o644 };
        self.create_owned(path, kind, mode, 0, 0)
    }

    pub fn create_owned(&mut self, path: &str, kind: u16, mode: u32, uid: u32, gid: u32) -> Result<u32> {
        let (parent, name) = split(path);
        check_name(name)?;
        let dir = self.lookup(parent)?;
        if !self.inode(dir)?.is_dir() {
            return Err(Error::NotDir);
        }
        if self.find(dir, name)?.is_some() {
            return Err(Error::Exists);
        }
        let ino = self.alloc_inode()?;
        let now = self.now();
        self.write_inode(ino, &Inode { kind, links: 1, mode: mode & 0o7777, uid, gid, mtime: now, ctime: now, ..Inode::default() })?;
        if let Err(e) = self.add_entry(dir, name, ino, kind) {
            self.free_inode(ino)?;
            return Err(e);
        }
        Ok(ino)
    }

    fn release(&mut self, ino: u32) -> Result<()> {
        let mut inode = self.inode(ino)?;
        inode.links = inode.links.saturating_sub(1);
        if inode.links > 0 {
            return self.write_inode(ino, &inode);
        }
        self.shrink(&mut inode, 0)?;
        self.free_inode(ino)
    }

    pub fn unlink(&mut self, path: &str) -> Result<()> {
        let ino = self.unlink_entry(path)?;
        self.release(ino)
    }

    /// Removes the name only and returns its inode, for a file that is
    /// still open: `release_inode` frees it after the last close.
    pub fn unlink_entry(&mut self, path: &str) -> Result<u32> {
        let (parent, name) = split(path);
        check_name(name)?;
        let dir = self.lookup(parent)?;
        let (offset, e) = self.find(dir, name)?.ok_or(Error::NotFound)?;
        if e.kind == KIND_DIR && !self.entries(e.inode)?.is_empty() {
            return Err(Error::NotEmpty);
        }
        self.clear_entry(dir, offset)?;
        self.touch(dir)?;
        Ok(e.inode)
    }

    pub fn release_inode(&mut self, ino: u32) -> Result<()> {
        self.release(ino)
    }

    pub fn set_attr(&mut self, ino: u32, mode: Option<u32>, uid: Option<u32>, gid: Option<u32>) -> Result<()> {
        let mut inode = self.inode(ino)?;
        if let Some(mode) = mode {
            inode.mode = mode & 0o7777;
        }
        if let Some(uid) = uid {
            inode.uid = uid;
        }
        if let Some(gid) = gid {
            inode.gid = gid;
        }
        inode.ctime = self.now();
        self.write_inode(ino, &inode)
    }

    fn touch(&mut self, ino: u32) -> Result<()> {
        let mut inode = self.inode(ino)?;
        inode.mtime = self.now();
        self.write_inode(ino, &inode)
    }

    pub fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        let from = from.trim_end_matches('/');
        let to = to.trim_end_matches('/');
        if from == to {
            return Ok(());
        }
        if to.starts_with(from) && to.as_bytes().get(from.len()) == Some(&b'/') {
            return Err(Error::Invalid);
        }
        let (src_parent, src_name) = split(from);
        let (dst_parent, dst_name) = split(to);
        check_name(src_name)?;
        check_name(dst_name)?;
        let src_dir = self.lookup(src_parent)?;
        let dst_dir = self.lookup(dst_parent)?;
        if !self.inode(dst_dir)?.is_dir() {
            return Err(Error::NotDir);
        }
        let (_, entry) = self.find(src_dir, src_name)?.ok_or(Error::NotFound)?;
        if let Some((offset, existing)) = self.find(dst_dir, dst_name)? {
            match (entry.kind == KIND_DIR, existing.kind == KIND_DIR) {
                (false, true) => return Err(Error::IsDir),
                (true, false) => return Err(Error::NotDir),
                (true, true) if !self.entries(existing.inode)?.is_empty() => return Err(Error::NotEmpty),
                _ => {}
            }
            self.clear_entry(dst_dir, offset)?;
            self.release(existing.inode)?;
        }
        self.add_entry(dst_dir, dst_name, entry.inode, entry.kind)?;
        let (offset, _) = self.find(src_dir, src_name)?.ok_or(Error::Corrupt)?;
        self.clear_entry(src_dir, offset)?;
        self.touch(src_dir)?;
        self.touch(dst_dir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::format;

    struct Ram(Vec<u8>);

    impl Device for Ram {
        fn read(&mut self, block: u64, buf: &mut [u8]) -> bool {
            let o = block as usize * BLOCK;
            buf.copy_from_slice(&self.0[o..o + buf.len()]);
            true
        }
        fn write(&mut self, block: u64, buf: &[u8]) -> bool {
            let o = block as usize * BLOCK;
            self.0[o..o + buf.len()].copy_from_slice(buf);
            true
        }
        fn flush(&mut self) -> bool {
            true
        }
    }

    fn fs() -> Fs<Ram> {
        Fs::format(Ram(vec![0; 1024 * BLOCK]), 1024, "test", || 0).unwrap()
    }

    fn names(fs: &mut Fs<Ram>, dir: &str) -> Vec<String> {
        let ino = fs.lookup(dir).unwrap();
        fs.read_dir(ino).unwrap().into_iter().map(|e| e.name).collect()
    }

    #[test]
    fn long_names() {
        let mut fs = fs();
        fs.create("/d", KIND_DIR).unwrap();
        let long = "x".repeat(200);
        let tmp = format!("{}-{}.dat", "0123abcd-0000-1111-2222-333344445555", u64::MAX);
        fs.create("/d/a", KIND_FILE).unwrap();
        fs.create(&format!("/d/{long}"), KIND_FILE).unwrap();
        fs.create(&format!("/d/{tmp}"), KIND_FILE).unwrap();
        fs.create("/d/b", KIND_FILE).unwrap();
        assert_eq!(names(&mut fs, "/d"), [tmp.clone(), String::from("a"), String::from("b"), long.clone()]);
        fs.rename(&format!("/d/{tmp}"), "/d/player.dat").unwrap();
        fs.unlink(&format!("/d/{long}")).unwrap();
        fs.create("/d/c", KIND_FILE).unwrap();
        let more = "y".repeat(255);
        fs.create(&format!("/d/{more}"), KIND_FILE).unwrap();
        assert_eq!(fs.lookup(&format!("/d/{more}")).is_ok(), true);
        let mut got = names(&mut fs, "/d");
        got.sort();
        assert_eq!(got, [String::from("a"), String::from("b"), String::from("c"), String::from("player.dat"), more]);
        assert_eq!(fs.create(&format!("/d/{}", "z".repeat(256)), KIND_FILE), Err(Error::NameTooLong));
    }
}
