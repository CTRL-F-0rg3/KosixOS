use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::cell::RefCell;

use kfat::{BlockDevice, Fat, partitions};

struct ImageFile(RefCell<File>);

impl BlockDevice for ImageFile {
    fn read_sectors(&self, lba: u64, buf: &mut [u8]) -> bool {
        let mut f = self.0.borrow_mut();
        f.seek(SeekFrom::Start(lba * 512)).is_ok() && f.read_exact(buf).is_ok()
    }
}

fn image() -> Option<ImageFile> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../build/kosixos.img");
    File::open(path).ok().map(|f| ImageFile(RefCell::new(f)))
}

#[test]
fn reads_system_image() {
    let Some(dev) = image() else {
        eprintln!("build/kosixos.img not found, run `just img` first");
        return;
    };
    let parts = partitions(&dev);
    let esp = parts.iter().find(|p| p.name == "ESP").expect("ESP partition");
    let fat = Fat::mount(dev, esp.start).expect("mount");
    let root: Vec<String> = fat.read_dir("/").unwrap().into_iter().map(|e| e.name).collect();
    assert!(root.contains(&"boot".to_string()), "{root:?}");
    assert!(root.contains(&"home".to_string()), "{root:?}");
    let home = fat.read_dir("/home").unwrap();
    assert!(home.iter().any(|e| e.name == "Dokumenty" && e.is_dir));
    let notes = fat.read_file("/home/notatki.txt").unwrap();
    assert!(String::from_utf8(notes).unwrap().starts_with("Witaj w KosixOS"));
    let kernel = fat.stat("/boot/kosixos.elf").unwrap();
    let data = fat.read_file("/boot/kosixos.elf").unwrap();
    assert_eq!(data.len(), kernel.size as usize);
    assert_eq!(&data[..4], b"\x7fELF");
}
