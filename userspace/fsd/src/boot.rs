use alloc::vec::Vec;

use kfat::Fat;
use rt::fs::{Error, KIND_DIR, KIND_FILE, O_STAT, O_WRITE, Result, SEEK_CUR, SEEK_END, SEEK_SET, Stat};
use rt::scheme::{Handles, Scheme, normalize};

use crate::Disk;

struct Open {
    data: Vec<u8>,
    pos: usize,
    dir: bool,
    size: u64,
}

pub struct BootScheme {
    fat: Option<Fat<Disk>>,
    handles: Handles<Open>,
}

impl BootScheme {
    pub fn new(fat: Option<Fat<Disk>>) -> Self {
        BootScheme { fat, handles: Handles::default() }
    }

    pub fn mounted(&self) -> bool {
        self.fat.is_some()
    }
}

impl Scheme for BootScheme {
    fn open(&mut self, path: &str, flags: usize, _pid: usize) -> Result<usize> {
        if flags & O_WRITE != 0 {
            return Err(Error::ReadOnly);
        }
        let fat = self.fat.as_ref().ok_or(Error::Io)?;
        let path = normalize(path);
        let entry = fat.stat(&path).ok_or(Error::NotFound)?;
        let data = if flags & O_STAT != 0 {
            Vec::new()
        } else if entry.is_dir {
            let mut out = Vec::new();
            for e in fat.read_dir(&path).ok_or(Error::Io)? {
                out.extend_from_slice(e.name.as_bytes());
                if e.is_dir {
                    out.push(b'/');
                }
                out.push(b'\n');
            }
            out
        } else {
            fat.read_file(&path).ok_or(Error::Io)?
        };
        Ok(self.handles.insert(Open { data, pos: 0, dir: entry.is_dir, size: entry.size as u64 }))
    }

    fn read(&mut self, id: usize, buf: &mut [u8]) -> Result<usize> {
        let h = self.handles.get(id)?;
        let start = h.pos.min(h.data.len());
        let n = buf.len().min(h.data.len() - start);
        buf[..n].copy_from_slice(&h.data[start..start + n]);
        h.pos += n;
        Ok(n)
    }

    fn seek(&mut self, id: usize, offset: i64, whence: usize) -> Result<u64> {
        let h = self.handles.get(id)?;
        let base = match whence {
            SEEK_SET => 0,
            SEEK_CUR => h.pos as i64,
            SEEK_END => h.data.len() as i64,
            _ => return Err(Error::Invalid),
        };
        let target = base.checked_add(offset).filter(|t| *t >= 0).ok_or(Error::Invalid)?;
        h.pos = target as usize;
        Ok(target as u64)
    }

    fn close(&mut self, id: usize) -> Result<()> {
        self.handles.remove(id).map(|_| ())
    }

    fn fstat(&mut self, id: usize) -> Result<Stat> {
        let h = self.handles.get(id)?;
        let kind = if h.dir { KIND_DIR } else { KIND_FILE };
        Ok(Stat { kind, mode: 0o444, size: h.size, nlink: 1, ..Stat::default() })
    }
}
