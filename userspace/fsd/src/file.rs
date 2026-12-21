use alloc::string::String;
use alloc::vec::Vec;

use kosixfs::{Fs, Inode, KIND_DIR, KIND_FILE};
use rt::cred::Cred;
use rt::fs::{
    CALL_CHMOD, CALL_CHOWN, Error, MODE_SETGID, MODE_STICKY, O_APPEND, O_CREATE, O_DIR, O_EXCL, O_STAT, O_TRUNC, O_WRITE, Result, SEEK_CUR,
    SEEK_END, SEEK_SET, Stat,
};
use rt::scheme::{Handles, Scheme, caller, normalize};

const READ: u32 = 4;
const WRITE: u32 = 2;
const SEARCH: u32 = 1;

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
    /// Unlinked while open: freed when the last handle closes.
    orphans: Vec<u32>,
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

fn allows(c: &Cred, node: &Inode, want: u32) -> bool {
    c.allows(node.uid, node.gid, node.mode, want)
}

fn parent_of(path: &str) -> &str {
    match path.rfind('/') {
        Some(0) | None => "/",
        Some(i) => &path[..i],
    }
}

impl FileScheme {
    fn is_open(&mut self, inode: u32) -> bool {
        self.handles.iter_mut().any(|h| h.inode == inode)
    }

    /// The mounted file system, for the installer.
    pub fn volume_fs(&mut self) -> Option<&mut Fs<Disk>> {
        self.volume.as_mut().map(|v| &mut v.fs)
    }

    pub fn new(volume: Option<Volume>, model: String) -> Self {
        FileScheme { volume, handles: Handles::default(), model, orphans: Vec::new() }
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

    /// Inode of `path` after checking search permission on every directory
    /// on the way to it.
    fn walk(&mut self, path: &str, c: &Cred) -> Result<u32> {
        let fs = self.fs()?;
        let mut current = String::new();
        let mut ino = kosixfs::ROOT;
        for part in path.split('/').filter(|p| !p.is_empty()) {
            let dir = fs.inode(ino).map_err(map)?;
            if !dir.is_dir() {
                return Err(Error::NotDir);
            }
            if !allows(c, &dir, SEARCH) {
                return Err(Error::Denied);
            }
            current.push('/');
            current.push_str(part);
            ino = fs.lookup(&current).map_err(map)?;
        }
        Ok(ino)
    }

    /// The directory that will hold a new or removed entry at `path`, checked
    /// for write and search permission.
    fn writable_parent(&mut self, path: &str, c: &Cred) -> Result<Inode> {
        let dir = self.walk(parent_of(path), c)?;
        let node = self.fs()?.inode(dir).map_err(map)?;
        if !node.is_dir() {
            return Err(Error::NotDir);
        }
        if !allows(c, &node, WRITE | SEARCH) {
            return Err(Error::Denied);
        }
        Ok(node)
    }

    /// In a sticky directory such as /tmp only the owner of an entry (or of
    /// the directory, or root) may remove or rename it.
    fn may_remove(&mut self, path: &str, c: &Cred) -> Result<()> {
        let dir = self.writable_parent(path, c)?;
        if dir.mode & MODE_STICKY == 0 || c.is_root() || dir.uid == c.uid {
            return Ok(());
        }
        let ino = self.walk(path, c)?;
        if self.fs()?.inode(ino).map_err(map)?.uid == c.uid { Ok(()) } else { Err(Error::Denied) }
    }

    fn create(&mut self, path: &str, kind: u16, c: &Cred) -> Result<u32> {
        let parent = self.writable_parent(path, c)?;
        let gid = if parent.mode & MODE_SETGID != 0 { parent.gid } else { c.gid };
        let mode = if kind == KIND_DIR { 0o755 | (parent.mode & MODE_SETGID) } else { 0o644 };
        self.fs()?.create_owned(path, kind, mode, c.uid, gid).map_err(map)
    }

    fn chmod(&mut self, inode: u32, mode: u32, c: &Cred) -> Result<()> {
        let node = self.fs()?.inode(inode).map_err(map)?;
        if !c.is_root() && node.uid != c.uid {
            return Err(Error::Denied);
        }
        let mode = if c.is_root() || c.in_group(node.gid) { mode } else { mode & !MODE_SETGID };
        self.fs()?.set_attr(inode, Some(mode), None, None).map_err(map)?;
        self.sync()
    }

    fn chown(&mut self, inode: u32, uid: Option<u32>, gid: Option<u32>, c: &Cred) -> Result<()> {
        let node = self.fs()?.inode(inode).map_err(map)?;
        if !c.is_root() {
            let changes_user = uid.is_some_and(|u| u != node.uid);
            let foreign_group = gid.is_some_and(|g| !c.in_group(g));
            if node.uid != c.uid || changes_user || foreign_group {
                return Err(Error::Denied);
            }
        }
        self.fs()?.set_attr(inode, None, uid, gid).map_err(map)?;
        self.sync()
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
        let (_, c) = caller();
        let path = normalize(path);
        let inode = match self.walk(&path, &c) {
            Ok(_) if flags & O_EXCL != 0 && flags & O_CREATE != 0 => return Err(Error::Exists),
            Ok(ino) => ino,
            Err(Error::NotFound) if flags & O_CREATE != 0 => self.create(&path, KIND_FILE, &c)?,
            Err(e) => return Err(e),
        };
        let node = self.fs()?.inode(inode).map_err(map)?;
        if flags & O_STAT != 0 {
            return Ok(self.handles.insert(Open { inode, flags, pos: 0, listing: None, dirty: false }));
        }
        let wants_write = flags & O_WRITE != 0;
        let want = if wants_write { WRITE } else { 0 } | if flags & 1 != 0 || !wants_write { READ } else { 0 };
        if !allows(&c, &node, want) {
            return Err(Error::Denied);
        }
        if node.is_dir() {
            if wants_write {
                return Err(Error::IsDir);
            }
            let listing = self.listing(inode)?;
            return Ok(self.handles.insert(Open { inode, flags, pos: 0, listing: Some(listing), dirty: false }));
        }
        if flags & O_DIR != 0 {
            return Err(Error::NotDir);
        }
        let mut dirty = false;
        if flags & O_TRUNC != 0 && wants_write && node.size > 0 {
            self.fs()?.truncate(inode, 0).map_err(map)?;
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
        let h = self.handles.remove(id)?;
        if h.dirty {
            self.sync()?;
        }
        if self.orphans.contains(&h.inode) && !self.is_open(h.inode) {
            self.orphans.retain(|&i| i != h.inode);
            self.fs()?.release_inode(h.inode).map_err(map)?;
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
        Ok(Stat {
            kind: node.kind as u32,
            mode: node.mode,
            size: node.size,
            mtime: node.mtime,
            ctime: node.ctime,
            ino: inode as u64,
            nlink: 1,
            owner: Stat::pack_owner(node.uid, node.gid),
        })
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
        let (_, c) = caller();
        self.may_remove(&path, &c)?;
        let ino = self.fs()?.lookup(&path).map_err(map)?;
        if self.is_open(ino) {
            self.fs()?.unlink_entry(&path).map_err(map)?;
            self.orphans.push(ino);
        } else {
            self.fs()?.unlink(&path).map_err(map)?;
        }
        self.sync()
    }

    fn mkdir(&mut self, path: &str) -> Result<()> {
        let (_, c) = caller();
        self.create(&normalize(path), KIND_DIR, &c)?;
        self.sync()
    }

    fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        let (from, to) = (normalize(from), normalize(to));
        if from == "/" || to == "/" {
            return Err(Error::Denied);
        }
        let (_, c) = caller();
        self.may_remove(&from, &c)?;
        match self.walk(&to, &c) {
            Ok(_) => self.may_remove(&to, &c)?,
            Err(Error::NotFound) => {
                self.writable_parent(&to, &c)?;
            }
            Err(e) => return Err(e),
        }
        self.fs()?.rename(&from, &to).map_err(map)?;
        self.sync()
    }

    fn call(&mut self, id: usize, req: usize, buf: &mut [u8]) -> Result<usize> {
        let inode = self.handles.get(id)?.inode;
        if inode == 0 {
            return Err(Error::NoSys);
        }
        let (_, c) = caller();
        let word = |at: usize| buf.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).ok_or(Error::Invalid);
        match req {
            CALL_CHMOD => self.chmod(inode, word(0)?, &c).map(|_| 0),
            CALL_CHOWN => {
                let keep = |v: u32| (v != u32::MAX).then_some(v);
                self.chown(inode, keep(word(0)?), keep(word(4)?), &c).map(|_| 0)
            }
            _ => Err(Error::NoSys),
        }
    }
}
