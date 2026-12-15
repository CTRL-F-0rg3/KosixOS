//! Installation from the live medium onto a physical disk, served as the
//! `install:` scheme:
//!   install:/disks   one line per disk that can take the system
//!   install:/start   write the request (key=value lines), see `Request`
//!   install:/status  state, bytes done, bytes in total, message
//!
//! The disk gets the live image's layout (BIOS boot, ESP, KosixFS root to
//! the end of the disk). BIOS boot and ESP are copied sector by sector, the
//! root file system is created anew and the live tree copied into it, then
//! the accounts and settings of the request are written. The work is done in
//! small steps between requests so the live system stays usable.

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use kfat::{Partition, partitions};
use kosixfs::{Fs, KIND_DIR, KIND_FILE};
use rt::dev;
use rt::fs::{Error, KIND_FILE as STAT_FILE, O_STAT, O_WRITE, Result, Stat};
use rt::scheme::{Handles, Scheme, caller, normalize};

use crate::Disk;

const SECTOR: u64 = 512;
const STEP_BYTES: usize = 4 << 20;
const ENTRIES_SECTORS: u64 = 32;
const MIN_SPARE: u64 = 512 << 20;
const WHEEL: u32 = 10;

const TYPE_BIOS: &str = "21686148-6449-6E6F-744E-656564454649";
const TYPE_ESP: &str = "C12A7328-F81F-11D2-BA4B-00A0C93EC93B";
const TYPE_DATA: &str = "0FC63DAF-8483-4772-8E79-3D69D8477DE4";

/// Paths of the live tree that are not copied: generated for the new
/// system, scratch space, or meaningful only on the live medium.
const SKIPPED: [&str; 9] = [
    "/tmp",
    "/home",
    "/etc/passwd",
    "/etc/group",
    "/etc/shadow",
    "/etc/hostname",
    "/etc/sys/locale.conf",
    "/etc/sys/greeter.conf",
    "/usr/share/apps/instalator.app",
];

/// What the installer asked for. Passwords arrive hashed.
#[derive(Default, Clone)]
struct Request {
    device: u32,
    user: String,
    full_name: String,
    password_hash: String,
    root_hash: String,
    hostname: String,
    lang: String,
    autologin: bool,
}

impl Request {
    fn parse(text: &str) -> Option<Request> {
        let mut r = Request::default();
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
            match k {
                "device" => r.device = v.parse().ok()?,
                "user" => r.user = v.into(),
                "name" => r.full_name = v.into(),
                "password" => r.password_hash = v.into(),
                "root" => r.root_hash = v.into(),
                "hostname" => r.hostname = v.into(),
                "lang" => r.lang = v.into(),
                "autologin" => r.autologin = v == "1",
                _ => {}
            }
        }
        let clean = |s: &str| !s.contains(':') && !s.contains('\n');
        let ok = !r.user.is_empty() && !r.password_hash.is_empty() && clean(&r.user) && clean(&r.full_name) && clean(&r.hostname);
        ok.then_some(r)
    }
}

enum Stage {
    Idle,
    Raw { from: u64, to: u64, done: u64, sectors: u64 },
    Format,
    Tree,
    Accounts,
    Done,
    Failed(String),
}

struct Copy {
    src: u32,
    dst: u32,
    size: u64,
    offset: u64,
}

struct Job {
    request: Request,
    live: u32,
    layout: Vec<Partition>,
    raw: Vec<(u64, u64)>,
    target: Option<Fs<Disk>>,
    pending: Vec<String>,
    file: Option<Copy>,
}

pub struct Installer {
    stage: Stage,
    job: Option<Job>,
    queued: Option<String>,
    done: u64,
    total: u64,
    handles: Handles<Open>,
}

struct Open {
    name: String,
    data: Vec<u8>,
    pos: usize,
    written: Vec<u8>,
}

fn clock() -> u64 {
    rt::time::unix_ns() / 1_000_000_000
}

fn guid(text: &str) -> [u8; 16] {
    let hex: Vec<u8> = text.split('-').flat_map(|part| (0..part.len()).step_by(2).map(move |i| u8::from_str_radix(&part[i..i + 2], 16).unwrap_or(0))).collect();
    let mut g = [0u8; 16];
    g[..4].copy_from_slice(&[hex[3], hex[2], hex[1], hex[0]]);
    g[4..6].copy_from_slice(&[hex[5], hex[4]]);
    g[6..8].copy_from_slice(&[hex[7], hex[6]]);
    g[8..].copy_from_slice(&hex[8..16]);
    g
}

fn random_guid() -> [u8; 16] {
    let mut g = [0u8; 16];
    if let Ok(mut f) = rt::fs::File::open("sys:/random", rt::fs::O_READ) {
        let _ = f.read(&mut g);
    }
    for (b, t) in g.iter_mut().zip(rt::time::now_ns().to_le_bytes().iter().cycle()) {
        *b ^= t;
    }
    g[6] = (g[6] & 0x0F) | 0x40;
    g[8] = (g[8] & 0x3F) | 0x80;
    g
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn put(buf: &mut [u8], at: usize, bytes: &[u8]) {
    buf[at..at + bytes.len()].copy_from_slice(bytes);
}

fn entry(kind: &str, first: u64, last: u64, name: &str) -> [u8; 128] {
    let mut e = [0u8; 128];
    put(&mut e, 0, &guid(kind));
    put(&mut e, 16, &random_guid());
    put(&mut e, 32, &first.to_le_bytes());
    put(&mut e, 40, &last.to_le_bytes());
    for (i, c) in name.encode_utf16().take(36).enumerate() {
        put(&mut e, 56 + i * 2, &c.to_le_bytes());
    }
    e
}

fn header(current: u64, backup: u64, entries_at: u64, last_usable: u64, disk: &[u8; 16], entries_crc: u32) -> Vec<u8> {
    let mut h = vec![0u8; SECTOR as usize];
    put(&mut h, 0, b"EFI PART");
    put(&mut h, 8, &0x0001_0000u32.to_le_bytes());
    put(&mut h, 12, &92u32.to_le_bytes());
    put(&mut h, 24, &current.to_le_bytes());
    put(&mut h, 32, &backup.to_le_bytes());
    put(&mut h, 40, &(2 + ENTRIES_SECTORS).to_le_bytes());
    put(&mut h, 48, &last_usable.to_le_bytes());
    put(&mut h, 56, disk);
    put(&mut h, 72, &entries_at.to_le_bytes());
    put(&mut h, 80, &128u32.to_le_bytes());
    put(&mut h, 84, &128u32.to_le_bytes());
    put(&mut h, 88, &entries_crc.to_le_bytes());
    let crc = crc32(&h[..92]);
    put(&mut h, 16, &crc.to_le_bytes());
    h
}

/// A status message the installer translates: a template with `{}` and its
/// arguments, separated by tabs.
fn message(template: &str, args: &[&dyn core::fmt::Display]) -> String {
    let mut out = String::from(template);
    for a in args {
        out += &format!("\t{a}");
    }
    out
}

/// The kernel moves at most this many sectors per call.
const CALL_SECTORS: usize = 128;

fn read(dev: u32, lba: u64, buf: &mut [u8]) -> core::result::Result<(), String> {
    let chunk = CALL_SECTORS * SECTOR as usize;
    let ok = buf.chunks_mut(chunk).enumerate().all(|(i, part)| dev::blk_read(dev, lba + (i * CALL_SECTORS) as u64, part));
    if ok { Ok(()) } else { Err(String::from("nie można odczytać nośnika live")) }
}

fn write(dev: u32, lba: u64, data: &[u8]) -> core::result::Result<(), String> {
    let chunk = CALL_SECTORS * SECTOR as usize;
    for (i, part) in data.chunks(chunk).enumerate() {
        let at = lba + (i * CALL_SECTORS) as u64;
        if !dev::blk_write(dev, at, part) {
            return Err(message("zapis na dysk nie powiódł się (sektor {})", &[&at]));
        }
    }
    Ok(())
}

/// Writes a GPT with the live medium's first two partitions and the root
/// file system stretched to the end of the disk; returns the new layout.
fn partition(live: u32, target: u32, sectors: u64, layout: &[Partition]) -> core::result::Result<Vec<Partition>, String> {
    let (bios, esp, root) = (&layout[0], &layout[1], &layout[2]);
    let last_usable = sectors - 2 - ENTRIES_SECTORS;
    let parts = [(TYPE_BIOS, bios.start, bios.start + bios.sectors - 1, "BIOS"), (TYPE_ESP, esp.start, esp.start + esp.sectors - 1, "ESP"), (TYPE_DATA, root.start, last_usable, "KOSIX")];
    let mut entries = vec![0u8; (ENTRIES_SECTORS * SECTOR) as usize];
    for (i, (kind, first, last, name)) in parts.iter().enumerate() {
        put(&mut entries, i * 128, &entry(kind, *first, *last, name));
    }
    let entries_crc = crc32(&entries);
    let disk = random_guid();

    let mut mbr = vec![0u8; SECTOR as usize];
    read(live, 0, &mut mbr)?;
    mbr[440..510].fill(0);
    put(&mut mbr, 446, &[0x00, 0x00, 0x02, 0x00, 0xEE, 0xFF, 0xFF, 0xFF]);
    put(&mut mbr, 454, &1u32.to_le_bytes());
    put(&mut mbr, 458, &((sectors - 1).min(0xFFFF_FFFF) as u32).to_le_bytes());
    put(&mut mbr, 510, &[0x55, 0xAA]);

    write(target, 0, &mbr)?;
    write(target, 1, &header(1, sectors - 1, 2, last_usable, &disk, entries_crc))?;
    write(target, 2, &entries)?;
    write(target, sectors - 1 - ENTRIES_SECTORS, &entries)?;
    write(target, sectors - 1, &header(sectors - 1, 1, sectors - 1 - ENTRIES_SECTORS, last_usable, &disk, entries_crc))?;
    if !dev::blk_flush(target) {
        return Err(String::from("dysk nie potwierdził zapisu tablicy partycji"));
    }
    Ok(parts.iter().map(|(_, first, last, name)| Partition { start: *first, sectors: last - first + 1, name: String::from(*name) }).collect())
}

fn used_bytes(live: &mut Fs<Disk>) -> u64 {
    let st = live.statfs();
    (st.blocks - st.free_blocks) * kosixfs::BLOCK as u64
}

fn suitable(info: &dev::BlkInfo) -> bool {
    !info.live() && info.kind != dev::BLK_KIND_RAM && info.flags & dev::BLK_GONE == 0 && info.sector_size == SECTOR
}

fn disks_text() -> String {
    let mut out = String::new();
    for i in 0..dev::blk_count() {
        let Some(info) = dev::blk_info(i) else { continue };
        if !suitable(&info) {
            continue;
        }
        let kind = match info.kind {
            dev::BLK_KIND_NVME => "nvme",
            dev::BLK_KIND_AHCI => "sata",
            dev::BLK_KIND_USB => "usb",
            dev::BLK_KIND_SD => "sd",
            _ => "?",
        };
        let removable = info.flags & dev::BLK_REMOVABLE != 0;
        out.push_str(&format!("{i}\t{kind}\t{}\t{}\t{}\n", info.sectors * SECTOR / (1 << 20), removable as u8, info.model()));
    }
    out
}

impl Default for Installer {
    fn default() -> Self {
        Installer { stage: Stage::Idle, job: None, queued: None, done: 0, total: 0, handles: Handles::default() }
    }
}

impl Installer {
    pub fn busy(&self) -> bool {
        matches!(self.stage, Stage::Raw { .. } | Stage::Format | Stage::Tree | Stage::Accounts)
    }

    /// Work waiting for `step`: a request to start or an installation in progress.
    pub fn pending(&self) -> bool {
        self.queued.is_some() || self.busy()
    }

    fn status_text(&self) -> String {
        let (state, message) = match &self.stage {
            Stage::Idle => ("idle", String::new()),
            Stage::Raw { .. } => ("partitions", String::new()),
            Stage::Format => ("format", String::new()),
            Stage::Tree => ("files", self.job.as_ref().and_then(|j| j.pending.last().cloned()).unwrap_or_default()),
            Stage::Accounts => ("accounts", String::new()),
            Stage::Done => ("done", String::new()),
            Stage::Failed(e) => ("failed", e.clone()),
        };
        format!("state={state}\ndone={}\ntotal={}\nmessage={message}\n", self.done, self.total.max(1))
    }

    fn begin(&mut self, text: &str, live_fs: &mut Fs<Disk>) -> core::result::Result<(), String> {
        let request = Request::parse(text).ok_or("niepełne żądanie instalacji")?;
        let live = (0..dev::blk_count()).find(|&i| dev::blk_info(i).is_some_and(|b| b.live())).ok_or("system nie działa z nośnika live")?;
        let layout = partitions(&Disk { dev: live, start: 0 });
        let info = dev::blk_info(request.device).ok_or("nie ma takiego dysku")?;
        if layout.len() < 3 || !suitable(&info) {
            return Err(String::from("na ten dysk nie można instalować"));
        }
        let need = layout[2].start * SECTOR + used_bytes(live_fs) + MIN_SPARE;
        if info.sectors * SECTOR < need {
            return Err(message("za mały dysk: potrzeba co najmniej {} MiB", &[&(need >> 20)]));
        }
        if !dev::blk_unlock(request.device) {
            return Err(String::from("jądro nie pozwoliło zapisać tego dysku"));
        }
        rt::println!("[fsd] instalacja na dysk {} ({})", request.device, info.model());
        let target_layout = partition(live, request.device, info.sectors, &layout)?;
        let raw = vec![(layout[0].start, layout[0].sectors), (layout[1].start, layout[1].sectors)];
        self.total = raw.iter().map(|(_, n)| n * SECTOR).sum::<u64>() + used_bytes(live_fs);
        self.done = 0;
        self.stage = Stage::Raw { from: raw[0].0, to: target_layout[0].start, done: 0, sectors: raw[0].1 };
        self.job = Some(Job { request, live, layout: target_layout, raw, target: None, pending: Vec::new(), file: None });
        Ok(())
    }

    /// Does a few megabytes of work; called between requests while busy.
    pub fn step(&mut self, live_fs: Option<&mut Fs<Disk>>) {
        let Some(live_fs) = live_fs else {
            self.queued = None;
            self.stage = Stage::Failed(String::from("brak systemu plików live"));
            return;
        };
        let result = match self.queued.take() {
            Some(text) if !self.busy() => self.begin(&text, live_fs),
            _ => self.advance(live_fs),
        };
        if let Err(e) = result {
            let mut parts = e.split('\t');
            let template = parts.next().unwrap_or_default();
            let text = parts.fold(String::from(template), |t, arg| t.replacen("{}", arg, 1));
            rt::println!("[fsd] instalacja przerwana: {text}");
            self.stage = Stage::Failed(e);
            self.job = None;
        }
    }

    fn advance(&mut self, live_fs: &mut Fs<Disk>) -> core::result::Result<(), String> {
        let Some(job) = self.job.as_mut() else { return Ok(()) };
        let next = match self.stage {
            Stage::Raw { from, to, done, sectors } => {
                let n = (STEP_BYTES as u64 / SECTOR).min(sectors - done);
                let mut buf = vec![0u8; (n * SECTOR) as usize];
                read(job.live, from + done, &mut buf)?;
                write(job.request.device, to + done, &buf)?;
                self.done += buf.len() as u64;
                if done + n < sectors {
                    Stage::Raw { from, to, done: done + n, sectors }
                } else {
                    let i = job.raw.iter().position(|(start, _)| *start == from).unwrap_or(0) + 1;
                    match job.raw.get(i) {
                        Some(&(start, count)) => Stage::Raw { from: start, to: job.layout[i].start, done: 0, sectors: count },
                        None => Stage::Format,
                    }
                }
            }
            Stage::Format => {
                let root = &job.layout[2];
                let disk = Disk { dev: job.request.device, start: root.start };
                let blocks = root.sectors * SECTOR / kosixfs::BLOCK as u64;
                job.target = Some(Fs::format(disk, blocks, "kosix", clock).map_err(|e| message("formatowanie: {}", &[&format!("{e:?}")]))?);
                let top = live_fs.read_dir(kosixfs::ROOT).map_err(|e| message("odczyt /: {}", &[&format!("{e:?}")]))?;
                job.pending = top.into_iter().rev().map(|e| format!("/{}", e.name)).collect();
                Stage::Tree
            }
            Stage::Tree => {
                let done = copy_some(job, live_fs, &mut self.done)?;
                if done { Stage::Accounts } else { Stage::Tree }
            }
            Stage::Accounts => {
                let target = job.target.as_mut().ok_or("brak docelowego systemu plików")?;
                write_system(target, live_fs, &job.request).map_err(|e| message("konfiguracja: {}", &[&format!("{e:?}")]))?;
                target.sync().map_err(|e| format!("sync: {e:?}"))?;
                if !dev::blk_flush(job.request.device) {
                    return Err(String::from("dysk nie potwierdził zapisu"));
                }
                rt::println!("[fsd] instalacja zakończona");
                self.done = self.total;
                self.job = None;
                Stage::Done
            }
            _ => return Ok(()),
        };
        self.stage = next;
        Ok(())
    }
}

/// Copies files of the live tree for a while; true once everything is copied.
fn copy_some(job: &mut Job, live_fs: &mut Fs<Disk>, progress: &mut u64) -> core::result::Result<bool, String> {
    let target = job.target.as_mut().ok_or("brak docelowego systemu plików")?;
    let mut budget = STEP_BYTES;
    while budget > 0 {
        if let Some(copy) = job.file.as_mut() {
            let n = budget.min((copy.size - copy.offset) as usize).min(256 << 10);
            let mut buf = vec![0u8; n];
            let got = live_fs.read(copy.src, copy.offset, &mut buf).map_err(|e| message("odczyt: {}", &[&format!("{e:?}")]))?;
            target.write(copy.dst, copy.offset, &buf[..got]).map_err(|e| message("zapis: {}", &[&format!("{e:?}")]))?;
            copy.offset += got as u64;
            *progress += got as u64;
            budget = budget.saturating_sub(got.max(1));
            if got == 0 || copy.offset >= copy.size {
                job.file = None;
            }
            continue;
        }
        let Some(path) = job.pending.pop() else { return Ok(true) };
        budget = budget.saturating_sub(4096);
        if SKIPPED.contains(&path.as_str()) {
            if path == "/home" || path == "/tmp" {
                let mode = if path == "/tmp" { 0o1777 } else { 0o755 };
                target.create_owned(&path, KIND_DIR, mode, 0, 0).map_err(|e| format!("{path}: {e:?}"))?;
            }
            continue;
        }
        let src = live_fs.lookup(&path).map_err(|e| format!("{path}: {e:?}"))?;
        let node = live_fs.inode(src).map_err(|e| format!("{path}: {e:?}"))?;
        let kind = if node.is_dir() { KIND_DIR } else { KIND_FILE };
        let dst = target.create_owned(&path, kind, node.mode, node.uid, node.gid).map_err(|e| format!("{path}: {e:?}"))?;
        if node.is_dir() {
            let children = live_fs.read_dir(src).map_err(|e| format!("{path}: {e:?}"))?;
            job.pending.extend(children.into_iter().rev().map(|e| format!("{path}/{}", e.name)));
        } else if node.size > 0 {
            job.file = Some(Copy { src, dst, size: node.size, offset: 0 });
        }
    }
    Ok(false)
}

fn put_file(fs: &mut Fs<Disk>, path: &str, text: &str, mode: u32, uid: u32, gid: u32) -> kosixfs::Result<()> {
    if fs.lookup(path).is_ok() {
        fs.unlink(path)?;
    }
    let ino = fs.create_owned(path, KIND_FILE, mode, uid, gid)?;
    fs.write(ino, 0, text.as_bytes()).map(|_| ())
}

/// Copies a directory of the live tree into a new home, owned by the user.
fn copy_skel(target: &mut Fs<Disk>, live: &mut Fs<Disk>, from: &str, to: &str, uid: u32) -> kosixfs::Result<()> {
    let Ok(dir) = live.lookup(from) else { return Ok(()) };
    for e in live.read_dir(dir)? {
        let (src_path, dst_path) = (format!("{from}/{}", e.name), format!("{to}/{}", e.name));
        if e.kind == KIND_DIR {
            target.create_owned(&dst_path, KIND_DIR, 0o755, uid, uid)?;
            copy_skel(target, live, &src_path, &dst_path, uid)?;
        } else {
            let node = live.inode(e.inode)?;
            let mut data = vec![0u8; node.size as usize];
            let n = live.read(e.inode, 0, &mut data)?;
            let ino = target.create_owned(&dst_path, KIND_FILE, 0o644, uid, uid)?;
            target.write(ino, 0, &data[..n])?;
        }
    }
    Ok(())
}

fn write_system(target: &mut Fs<Disk>, live: &mut Fs<Disk>, r: &Request) -> kosixfs::Result<()> {
    const UID: u32 = 1000;
    let user = &r.user;
    let full_name = if r.full_name.is_empty() { user.as_str() } else { r.full_name.as_str() };
    let root_hash = if r.root_hash.is_empty() { "!" } else { r.root_hash.as_str() };
    put_file(target, "/etc/passwd", &format!("root:x:0:0:Administrator:/root:/bin/kosh\n{user}:x:{UID}:{UID}:{full_name}:/home/{user}:/bin/kosh\n"), 0o644, 0, 0)?;
    put_file(target, "/etc/group", &format!("root:x:0:\nwheel:x:{WHEEL}:{user}\nusers:x:100:{user}\n{user}:x:{UID}:\n"), 0o644, 0, 0)?;
    put_file(target, "/etc/shadow", &format!("root:{root_hash}\n{user}:{}\n", r.password_hash), 0o600, 0, 0)?;
    let hostname = if r.hostname.is_empty() { "kosix" } else { r.hostname.as_str() };
    put_file(target, "/etc/hostname", &format!("{hostname}\n"), 0o644, 0, 0)?;
    let lang = rt::i18n::Lang::from_code(&r.lang).unwrap_or(rt::i18n::Lang::Pl);
    put_file(target, "/etc/sys/locale.conf", &format!("# Język interfejsu: pl, en albo ja.\nlang = {}\n", lang.code()), 0o644, 0, 0)?;
    let autologin = if r.autologin { user.as_str() } else { "" };
    put_file(target, "/etc/sys/greeter.conf", &format!("# Nazwa konta logowanego automatycznie (puste = ekran logowania).\nautologin={autologin}\n"), 0o644, 0, 0)?;
    let home = format!("/home/{user}");
    target.create_owned(&home, KIND_DIR, 0o700, UID, UID)?;
    copy_skel(target, live, "/etc/skel", &home, UID)
}

impl Scheme for Installer {
    fn open(&mut self, path: &str, flags: usize, _pid: usize) -> Result<usize> {
        let name = String::from(normalize(path).trim_start_matches('/'));
        let (_, c) = caller();
        let allowed = c.is_root() || c.in_group(WHEEL);
        let data = match name.as_str() {
            "disks" => disks_text().into_bytes(),
            "status" => self.status_text().into_bytes(),
            "start" if flags & O_WRITE != 0 && allowed => Vec::new(),
            "start" => return Err(Error::Denied),
            _ => return Err(Error::NotFound),
        };
        let data = if flags & O_STAT != 0 { Vec::new() } else { data };
        Ok(self.handles.insert(Open { name, data, pos: 0, written: Vec::new() }))
    }

    fn write(&mut self, id: usize, data: &[u8]) -> Result<usize> {
        let h = self.handles.get(id)?;
        if h.name != "start" {
            return Err(Error::ReadOnly);
        }
        h.written.extend_from_slice(data);
        Ok(data.len())
    }

    fn read(&mut self, id: usize, buf: &mut [u8]) -> Result<usize> {
        let h = self.handles.get(id)?;
        let n = buf.len().min(h.data.len() - h.pos);
        buf[..n].copy_from_slice(&h.data[h.pos..h.pos + n]);
        h.pos += n;
        Ok(n)
    }

    /// The request is complete when the installer closes `start`.
    fn close(&mut self, id: usize) -> Result<()> {
        let h = self.handles.remove(id)?;
        if h.name == "start" && !h.written.is_empty() {
            if self.busy() {
                return Err(Error::Busy);
            }
            self.queued = Some(String::from_utf8_lossy(&h.written).into_owned());
            self.stage = Stage::Idle;
        }
        Ok(())
    }

    fn fstat(&mut self, _id: usize) -> Result<Stat> {
        Ok(Stat { kind: STAT_FILE, mode: 0o644, nlink: 1, ..Stat::default() })
    }
}
