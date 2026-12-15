use std::collections::HashMap;
use std::io::{self, BufRead, Write};
use std::process::Command;
use std::time::Instant;
use std::{env, fs};

fn main() -> io::Result<()> {
    let start = Instant::now();
    println!("hello z Rust std na KosixOS! argumenty: {:?}", env::args().collect::<Vec<_>>());
    println!("katalog: {}", env::current_dir()?.display());
    let mut sizes = HashMap::new();
    for entry in fs::read_dir("/bin")? {
        let entry = entry?;
        sizes.insert(entry.file_name().to_string_lossy().into_owned(), entry.metadata()?.len());
    }
    let mut names: Vec<_> = sizes.iter().collect();
    names.sort();
    for (name, size) in names {
        println!("  /bin/{name:<12} {size:>8} B");
    }
    fs::write("/tmp/rust.txt", "zapisane przez std::fs\n").or_else(|_| fs::create_dir_all("/tmp").and_then(|_| fs::write("/tmp/rust.txt", "zapisane przez std::fs\n")))?;
    print!("odczyt: {}", fs::read_to_string("/tmp/rust.txt")?);
    print!("hostname: {}", fs::read_to_string("sys:/hostname")?);
    let status = Command::new("hello").arg("z-rusta").status();
    println!("Command::status -> {status:?}");
    print!("napisz coś: ");
    io::stdout().flush()?;
    let mut line = String::new();
    io::stdin().lock().read_line(&mut line)?;
    println!("wpisano {:?}, czas {:?}", line.trim(), start.elapsed());
    Ok(())
}
