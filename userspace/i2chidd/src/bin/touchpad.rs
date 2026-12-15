#![no_std]
#![no_main]

//! touchpad: command line front end to the i2chidd debug scheme `i2c:`.

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;

use rt::fs::{File, O_READ, O_WRITE};
use rt::{err, out};

rt::entry!(main);

const HELP: &str = "\
touchpad                  stan sterownika (to samo co `status`)
touchpad report           pełny raport do sfotografowania (strona po stronie)
touchpad log [n]          ostatnie n wpisów logu sterownika (domyślnie 40)
touchpad pci              funkcje PCI Intel serial IO
touchpad lspci            wszystkie urządzenia PCI
touchpad ps2              co sterownik PS/2 (ps2d) zgłosił przy starcie
touchpad buses            kontrolery I2C: rejestry, prędkość, błędy transferów
touchpad acpi             urządzenia I2C zadeklarowane w ACPI
touchpad scan             wszystkie adresy odpowiadające na każdej magistrali
touchpad devices          znalezione urządzenia HID
touchpad hid              deskryptory raportów HID (pola i bajty)
touchpad raw              surowe raporty na żywo (Ctrl+C kończy)
touchpad watch            palce i zdarzenia wskaźnika na żywo
touchpad events           tylko zdarzenia wysyłane do systemu, na żywo
touchpad <komenda>        rescan, reset, mode, speed, pause, resume, probe, read, recv, send
                          (`touchpad ctl` opisuje komendy)
";

const FILE_COMMANDS: [&str; 9] = ["status", "pci", "lspci", "buses", "acpi", "scan", "devices", "hid", "ctl"];
const CTL_COMMANDS: [&str; 10] = ["rescan", "reset", "mode", "speed", "pause", "resume", "probe", "read", "recv", "send"];

fn fetch(name: &str) -> Result<String, String> {
    let path = alloc::format!("i2c:/{name}");
    let mut f = File::open(&path, O_READ).map_err(describe_error)?;
    let data = f.read_to_end().map_err(describe_error)?;
    Ok(String::from_utf8_lossy(&data).into_owned())
}

fn describe_error(e: rt::fs::Error) -> String {
    match e {
        rt::fs::Error::NoScheme => String::from("sterownik i2chidd nie działa (brak schematu i2c:)"),
        rt::fs::Error::Denied => String::from("brak uprawnień: potrzebny root albo grupa wheel (użyj sudo)"),
        e => e.message().into(),
    }
}

fn show(name: &str) {
    match fetch(name) {
        Ok(text) => out!("{text}"),
        Err(e) => {
            err!("touchpad: {e}\n");
            rt::sys::exit(1)
        }
    }
}

fn control(words: &[String]) {
    let line = words.join(" ");
    let sent = File::open("i2c:/ctl", O_WRITE).and_then(|mut f| f.write_all(line.as_bytes()));
    if let Err(e) = sent {
        err!("touchpad: {}\n", describe_error(e));
        rt::sys::exit(1);
    }
    show("result");
}

fn tail(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(n);
    let mut out = lines[start..].join("\n");
    out.push('\n');
    out
}

fn split_seq(line: &str) -> Option<(u64, &str)> {
    let (seq, rest) = line.split_once(' ')?;
    Some((seq.parse().ok()?, rest))
}

/// Prints new lines of the given rings as they appear, until killed.
fn follow(rings: &[(&str, &str)]) {
    let mut seen: Vec<u64> = rings.iter().map(|(name, _)| last_seq(name)).collect();
    out!("czekam na dane (Ctrl+C kończy)...\n");
    loop {
        for (i, (name, label)) in rings.iter().enumerate() {
            let Ok(text) = fetch(name) else { return };
            for (seq, rest) in text.lines().filter_map(split_seq) {
                if seq > seen[i] {
                    out!("{label}{rest}\n");
                    seen[i] = seq;
                }
            }
        }
        rt::time::sleep_ms(50);
    }
}

fn last_seq(name: &str) -> u64 {
    fetch(name).ok().and_then(|t| t.lines().filter_map(split_seq).map(|(s, _)| s).next_back()).unwrap_or(0)
}

fn wait_for_enter() {
    if rt::io::Termios::get(rt::io::STDIN).is_none() {
        return;
    }
    out!("\x1b[7m-- Enter: dalej --\x1b[0m");
    let mut b = [0u8; 64];
    let _ = rt::io::read(rt::io::STDIN, &mut b);
}

fn ps2() {
    let log = rt::sys::klog();
    let text = String::from_utf8_lossy(&log);
    let lines: Vec<&str> = text.lines().filter(|l| l.contains("[ps2d]")).collect();
    if lines.is_empty() {
        out!("brak wpisów [ps2d] w logu jądra (sterownik PS/2 nie wystartował?)\n");
    }
    for l in lines {
        out!("{l}\n");
    }
}

fn report() {
    let pages: [(&str, &[&str]); 5] = [
        ("stan, PS/2, ACPI", &["status", "ps2", "acpi"]),
        ("PCI", &["pci", "lspci"]),
        ("magistrale I2C", &["buses"]),
        ("urządzenia", &["devices"]),
        ("log", &["log"]),
    ];
    for (i, (title, files)) in pages.iter().enumerate() {
        out!("\x1b[1m== touchpad report {}/{}: {title}\x1b[0m\n", i + 1, pages.len());
        for f in *files {
            match *f {
                "ps2" => ps2(),
                "log" => out!("{}", tail(&fetch("log").unwrap_or_default(), 30)),
                f => show(f),
            }
        }
        if i + 1 < pages.len() {
            wait_for_enter();
            out!("\n");
        }
    }
}

fn main() {
    let args: Vec<String> = rt::env::args().iter().skip(1).cloned().collect();
    let first = args.first().map(String::as_str).unwrap_or("status");
    match first {
        "help" | "-h" | "--help" => out!("{HELP}"),
        "report" => report(),
        "log" => {
            let n = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(40);
            match fetch("log") {
                Ok(text) => out!("{}", tail(&text, n)),
                Err(e) => err!("touchpad: {e}\n"),
            }
        }
        "ps2" => ps2(),
        "raw" => follow(&[("raw", "")]),
        "watch" => follow(&[("frames", ""), ("events", "  -> ")]),
        "events" => follow(&[("events", "")]),
        f if FILE_COMMANDS.contains(&f) => show(f),
        c if CTL_COMMANDS.contains(&c) => control(&args),
        other => {
            err!("touchpad: nieznana komenda {other}\n{HELP}");
            rt::sys::exit(1);
        }
    }
}
