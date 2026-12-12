use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::exit;
use std::time::{SystemTime, UNIX_EPOCH};

use kosixfs::{BLOCK, Device, Fs, KIND_DIR, KIND_FILE};

struct Image {
    file: File,
    offset: u64,
}

impl Device for Image {
    fn read(&mut self, block: u64, buf: &mut [u8]) -> bool {
        self.file.seek(SeekFrom::Start(self.offset + block * BLOCK as u64)).is_ok() && self.file.read_exact(buf).is_ok()
    }

    fn write(&mut self, block: u64, buf: &[u8]) -> bool {
        self.file.seek(SeekFrom::Start(self.offset + block * BLOCK as u64)).is_ok() && self.file.write_all(buf).is_ok()
    }

    fn flush(&mut self) -> bool {
        self.file.flush().is_ok()
    }
}

fn clock() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn fail(msg: String) -> ! {
    eprintln!("mkkosixfs: {msg}");
    exit(1)
}

fn put_file(fs: &mut Fs<Image>, host: &Path, target: &str) {
    let data = fs::read(host).unwrap_or_else(|e| fail(format!("{}: {e}", host.display())));
    let ino = match fs.lookup(target) {
        Ok(ino) => {
            fs.truncate(ino, 0).unwrap_or_else(|e| fail(format!("{target}: {e:?}")));
            ino
        }
        Err(_) => fs.create(target, KIND_FILE).unwrap_or_else(|e| fail(format!("{target}: {e:?}"))),
    };
    fs.write(ino, 0, &data).unwrap_or_else(|e| fail(format!("{target}: {e:?}")));
    let executable = fs::metadata(host).map(|m| m.permissions().mode() & 0o111 != 0).unwrap_or(false);
    let mode = if executable { 0o755 } else { 0o644 };
    fs.set_attr(ino, Some(mode), None, None).unwrap_or_else(|e| fail(format!("{target}: {e:?}")));
}

fn set(fs: &mut Fs<Image>, path: &str, mode: Option<u32>, uid: Option<u32>, gid: Option<u32>) {
    if let Ok(ino) = fs.lookup(path) {
        fs.set_attr(ino, mode, uid, gid).unwrap_or_else(|e| fail(format!("{path}: {e:?}")));
    }
}

fn chown_tree(fs: &mut Fs<Image>, path: &str, uid: u32, gid: u32) {
    set(fs, path, None, Some(uid), Some(gid));
    let Ok(ino) = fs.lookup(path) else { return };
    let Ok(entries) = fs.read_dir(ino) else { return };
    for e in entries {
        let child = format!("{}/{}", path.trim_end_matches('/'), e.name);
        if e.kind == KIND_DIR {
            chown_tree(fs, &child, uid, gid);
        } else {
            set(fs, &child, None, Some(uid), Some(gid));
        }
    }
}

fn read_text(fs: &mut Fs<Image>, path: &str) -> String {
    let Ok(ino) = fs.lookup(path) else { return String::new() };
    let size = fs.inode(ino).map(|i| i.size as usize).unwrap_or(0);
    let mut buf = vec![0u8; size];
    let n = fs.read(ino, 0, &mut buf).unwrap_or(0);
    String::from_utf8_lossy(&buf[..n]).into_owned()
}

/// Ownership the image needs for several users to share it: every home
/// directory belongs to its user, secrets are root-only, /tmp is shared.
fn apply_accounts(fs: &mut Fs<Image>) {
    for line in read_text(fs, "/etc/passwd").lines() {
        let fields: Vec<&str> = line.split(':').collect();
        let [_, _, uid, gid, _, home, ..] = fields[..] else { continue };
        let (Ok(uid), Ok(gid)) = (uid.parse::<u32>(), gid.parse::<u32>()) else { continue };
        if home == "/" || home.is_empty() {
            continue;
        }
        ensure_dir(fs, home);
        chown_tree(fs, home, uid, gid);
        set(fs, home, Some(0o700), None, None);
    }
    set(fs, "/etc/shadow", Some(0o600), Some(0), Some(0));
    ensure_dir(fs, "/tmp");
    set(fs, "/tmp", Some(0o1777), Some(0), Some(0));
}

fn ensure_dir(fs: &mut Fs<Image>, target: &str) {
    let mut path = String::new();
    for part in target.split('/').filter(|p| !p.is_empty()) {
        path.push('/');
        path.push_str(part);
        if fs.lookup(&path).is_err() {
            fs.create(&path, KIND_DIR).unwrap_or_else(|e| fail(format!("{path}: {e:?}")));
        }
    }
}

fn put_tree(fs: &mut Fs<Image>, host: &Path, target: &str) {
    let mut entries: Vec<_> = fs::read_dir(host).unwrap_or_else(|e| fail(format!("{}: {e}", host.display()))).flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == ".keep" {
            continue;
        }
        let path = format!("{}/{}", target.trim_end_matches('/'), name);
        if entry.path().is_dir() {
            ensure_dir(fs, &path);
            put_tree(fs, &entry.path(), &path);
        } else {
            put_file(fs, &entry.path(), &path);
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 4 {
        fail("użycie: mkkosixfs <obraz> <offset> <rozmiar> <katalog> [plik=ścieżka ...]".into());
    }
    let number = |s: &str| s.parse::<u64>().unwrap_or_else(|_| fail(format!("zła liczba: {s}")));
    let (offset, size) = (number(&args[1]), number(&args[2]));
    let file = File::options().read(true).write(true).open(&args[0]).unwrap_or_else(|e| fail(format!("{}: {e}", args[0])));
    let mut fs = Fs::format(Image { file, offset }, size / BLOCK as u64, "kosix", clock).unwrap_or_else(|e| fail(format!("format: {e:?}")));
    put_tree(&mut fs, Path::new(&args[3]), "/");
    for pair in &args[4..] {
        let (host, target) = pair.split_once('=').unwrap_or_else(|| fail(format!("zły argument: {pair}")));
        if Path::new(host).is_dir() {
            ensure_dir(&mut fs, target);
            put_tree(&mut fs, Path::new(host), target);
            continue;
        }
        if let Some((dir, _)) = target.rsplit_once('/') {
            ensure_dir(&mut fs, dir);
        }
        put_file(&mut fs, Path::new(host), target);
    }
    apply_accounts(&mut fs);
    fs.sync().unwrap_or_else(|e| fail(format!("sync: {e:?}")));
    let st = fs.statfs();
    println!("kosixfs: {} bloków, wolnych {}", st.blocks, st.free_blocks);
}
