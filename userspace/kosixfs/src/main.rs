use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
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
    fs.sync().unwrap_or_else(|e| fail(format!("sync: {e:?}")));
    let st = fs.statfs();
    println!("kosixfs: {} bloków, wolnych {}", st.blocks, st.free_blocks);
}
