use alloc::string::String;
use alloc::vec::Vec;

use kosixfs::{Fs, KIND_DIR, KIND_FILE};
use rt::fs::{Error, O_APPEND, O_CREATE, O_DIR, O_EXCL, O_STAT, O_TRUNC, O_WRITE, Result, SEEK_CUR, SEEK_END, SEEK_SET, Stat};
use rt::scheme::{Handles, Scheme, normalize};

use crate::Disk;

pub struct Volume {
    pub fs: Fs<Disk>,
    pub size: u64,
}

struct Open {
    inode: u32,
    flags: usize,
    pos: u64,
    listing: Option<Vec<u8>>,
    dirty: bool,
}

pub struct FileScheme {
    volume: Option<Volume>,
    handles: Handles<Open>,
    model: String,
}

fn map(e: kosixfs::Error) -> Error {
    match e {
        kosixfs::Error::NotFound => Error::NotFound,
        kosixfs::Error::NotDir => Error::NotDir,
        kosixfs::Error::IsDir => Error::IsDir,
        kosixfs::Error::Exists => Error::Exists,
        kosixfs::Error::NotEmpty => Error::NotEmpty,
        kosixfs::Error::NoSpace => Error::NoSpace,
        kosixfs::Error::NameTooLong => Error::NameTooLong,
        kosixfs::Error::Invalid => Error::Invalid,
        kosixfs::Error::Io | kosixfs::Error::Corrupt => Error::Io,
    }
}

impl FileScheme {
    pub fn new(volume: Option<Volume>, model: String) -> Self {
        FileScheme { volume, handles: Handles::default(), model }
    }

    pub fn mounted(&self) -> bool {
        self.volume.is_some()
    }

    fn fs(&mut self) -> Result<&mut Fs<Disk>> {
        self.volume.as_mut().map(|v| &mut v.fs).ok_or(Error::Io)
    }

    fn sync(&mut self) -> Result<()> {
        self.fs()?.sync().map_err(map)
    }

    fn listing(&mut self, inode: u32) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        for e in self.fs()?.read_dir(inode).map_err(map)? {
            out.extend_from_slice(e.name.as_bytes());
            if e.kind == KIND_DIR {
                out.push(b'/');
            }
            out.push(b'\n');
        }
        Ok(out)
    }

    fn info(&mut self) -> Vec<u8> {
        let Some(v) = self.volume.as_ref() else { return Vec::new() };
        let st = v.fs.statfs();
        let block = kosixfs::BLOCK as u64;
        alloc::format!(
            "system=KosixFS\netykieta={}\ndysk={}\npartycja={}\nrozmiar={}\nwolne={}\ni-wezly={}\nwolne-i-wezly={}\n",
            v.fs.label(),
            self.model,
            v.size,
            st.blocks * block,
            st.free_blocks * block,
            st.inodes,
            st.free_inodes
        )
        .into_bytes()
    }
}

impl Scheme for FileScheme {
    fn open(&mut self, path: &str, flags: usize, _pid: usize) -> Result<usize> {
        if path == "?" {
            let info = self.info();
            return Ok(self.handles.insert(Open { inode: 0, flags: 0, pos: 0, listing: Some(info), dirty: false }));
        }
        let path = normalize(path);
        let fs = self.fs()?;
        let inode = match fs.lookup(&path) {
            Ok(ino) if flags & O_EXCL != 0 && flags & O_CREATE != 0 => {
                let _ = ino;
                return Err(Error::Exists);
            }
            Ok(ino) => ino,
            Err(kosixfs::Error::NotFound) if flags & O_CREATE != 0 => fs.create(&path, KIND_FILE).map_err(map)?,
            Err(e) => return Err(map(e)),
        };
        let node = fs.inode(inode).map_err(map)?;
        if flags & O_STAT != 0 {
            return Ok(self.handles.insert(Open { inode, flags, pos: 0, listing: None, dirty: false }));
        }
        if node.is_dir() {
            if flags & O_WRITE != 0 {
                return Err(Error::IsDir);
            }
            let listing = self.listing(inode)?;
            return Ok(self.handles.insert(Open { inode, flags, pos: 0, listing: Some(listing), dirty: false }));
        }
        if flags & O_DIR != 0 {
            return Err(Error::NotDir);
        }
        let mut dirty = false;
        if flags & O_TRUNC != 0 && flags & O_WRITE != 0 && node.size > 0 {
            fs.truncate(inode, 0).map_err(map)?;
            dirty = true;
        }
        Ok(self.handles.insert(Open { inode, flags, pos: 0, listing: None, dirty }))
    }

    fn read(&mut self, id: usize, buf: &mut [u8]) -> Result<usize> {
        let h = self.handles.get(id)?;
        if let Some(list) = &h.listing {
            let start = (h.pos as usize).min(list.len());
            let n = buf.len().min(list.len() - start);
            buf[..n].copy_from_slice(&list[start..start + n]);
            h.pos += n as u64;
            return Ok(n);
        }
        if h.flags & O_STAT != 0 {
            return Err(Error::BadHandle);
        }
        let (inode, pos) = (h.inode, h.pos);
        let n = self.fs()?.read(inode, pos, buf).map_err(map)?;
        self.handles.get(id)?.pos += n as u64;
        Ok(n)
    }

    fn write(&mut self, id: usize, data: &[u8]) -> Result<usize> {
        let h = self.handles.get(id)?;
        if h.flags & O_WRITE == 0 || h.listing.is_some() {
            return Err(Error::Denied);
        }
        let (inode, append, pos) = (h.inode, h.flags & O_APPEND != 0, h.pos);
        let fs = self.fs()?;
        let pos = if append { fs.inode(inode).map_err(map)?.size } else { pos };
        let n = fs.write(inode, pos, data).map_err(map)?;
        let h = self.handles.get(id)?;
        h.pos = pos + n as u64;
        h.dirty = true;
        Ok(n)
    }

    fn seek(&mut self, id: usize, offset: i64, whence: usize) -> Result<u64> {
        let h = self.handles.get(id)?;
        let (inode, pos, listed) = (h.inode, h.pos, h.listing.as_ref().map(|l| l.len() as u64));
        let end = match listed {
            Some(len) => len,
            None => self.fs()?.inode(inode).map_err(map)?.size,
        };
        let base = match whence {
            SEEK_SET => 0,
            SEEK_CUR => pos as i64,
            SEEK_END => end as i64,
            _ => return Err(Error::Invalid),
        };
        let target = base.checked_add(offset).filter(|t| *t >= 0).ok_or(Error::Invalid)? as u64;
        self.handles.get(id)?.pos = target;
        Ok(target)
    }

    fn close(&mut self, id: usize) -> Result<()> {
        if self.handles.remove(id)?.dirty {
            self.sync()?;
        }
        Ok(())
    }

    fn fstat(&mut self, id: usize) -> Result<Stat> {
        let h = self.handles.get(id)?;
        if let (0, Some(list)) = (h.inode, &h.listing) {
            return Ok(Stat { kind: rt::fs::KIND_FILE, mode: 0o444, size: list.len() as u64, nlink: 1, ..Stat::default() });
        }
        let inode = h.inode;
        let node = self.fs()?.inode(inode).map_err(map)?;
        Ok(Stat { kind: node.kind as u32, mode: node.mode, size: node.size, mtime: node.mtime, ctime: node.ctime, ino: inode as u64, nlink: 1, pad: 0 })
    }

    fn truncate(&mut self, id: usize, size: u64) -> Result<()> {
        let h = self.handles.get(id)?;
        if h.flags & O_WRITE == 0 || h.listing.is_some() {
            return Err(Error::Denied);
        }
        h.dirty = true;
        let inode = h.inode;
        self.fs()?.truncate(inode, size).map_err(map)
    }

    fn fsync(&mut self, id: usize) -> Result<()> {
        if let Ok(h) = self.handles.get(id) {
            h.dirty = false;
        }
        self.sync()
    }

    fn unlink(&mut self, path: &str) -> Result<()> {
        let path = normalize(path);
        if path == "/" {
            return Err(Error::Denied);
        }
        self.fs()?.unlink(&path).map_err(map)?;
        self.sync()
    }

    fn mkdir(&mut self, path: &str) -> Result<()> {
        self.fs()?.create(&normalize(path), KIND_DIR).map_err(map)?;
        self.sync()
    }

    fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        let (from, to) = (normalize(from), normalize(to));
        if from == "/" || to == "/" {
            return Err(Error::Denied);
        }
        self.fs()?.rename(&from, &to).map_err(map)?;
        self.sync()
    }
}
