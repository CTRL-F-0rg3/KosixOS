//! Ostatni krok budowania: z pliku obiektowego robimy plik wykonywalny.
//!
//! | rodzaj        | jak                                                        |
//! |---------------|------------------------------------------------------------|
//! | program (exe) | kompilator C systemu (`cc`/`clang`) — dołącza bibliotekę C |
//! | `.elf`        | `ld.lld -nostdlib -static -e _start` — bez systemu i libc  |
//! | `.bin`        | `.elf` przepisany na surowy obraz pamięci (`elf2bin.rs`)   |
//!
//! Programy można wskazać zmiennymi `XORE_CC` (kompilator C) i `XORE_LD` (linker).

mod elf2bin;

use std::path::{Path, PathBuf};
use std::process::Command;

pub use elf2bin::{BinImage, elf_to_bin};

/// Rodzaj pliku wykonywalnego.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkKind {
    /// Zwykły program dla systemu operacyjnego.
    Hosted,
    /// Statyczny ELF bez systemu i biblioteki C.
    Freestanding,
}

pub struct LinkRequest<'a> {
    pub objects: &'a [PathBuf],
    pub output: &'a Path,
    pub kind: LinkKind,
    /// Dodatkowe argumenty linkera (z plików `lib.link` bibliotek), np. `-lgtk-4`.
    pub arguments: &'a [String],
    /// Skrypt linkera dla `.elf` (`ld.lld -T`); `None` — domyślny układ linkera.
    pub script: Option<&'a Path>,
    /// Platforma docelowa (np. `aarch64-unknown-linux-gnu`); `None` — ta sama co kompilatora.
    pub target: Option<&'a str>,
}

/// Błąd linkowania — z poleceniem, które się nie powiodło, i tym, co wypisało.
#[derive(Debug)]
pub struct LinkError {
    pub message: String,
    pub command: Option<String>,
    pub output: String,
}

pub fn link(request: &LinkRequest) -> Result<(), LinkError> {
    match request.kind {
        LinkKind::Hosted => link_hosted(request),
        LinkKind::Freestanding => link_freestanding(request),
    }
}

/// Program dla systemu: kompilator C dołącza start programu (`crt1.o`) i bibliotekę C.
fn link_hosted(request: &LinkRequest) -> Result<(), LinkError> {
    let candidates = from_environment("XORE_CC", &["cc", "clang", "gcc"]);
    let linker = find_program(&candidates)
        .ok_or_else(|| missing_program("a C compiler to link with", &candidates))?;

    let mut command = Command::new(&linker);
    if let Some(target) = request.target
        && linker.contains("clang")
    {
        command.arg(format!("--target={target}"));
    }
    command
        .args(request.objects)
        .arg("-o")
        .arg(request.output)
        .args(request.arguments)
        .arg("-lm");
    run(command)
}

/// ELF bez systemu: sam linker, bez biblioteki C, punkt wejścia `_start`.
fn link_freestanding(request: &LinkRequest) -> Result<(), LinkError> {
    let candidates = from_environment("XORE_LD", &["ld.lld", "ld"]);
    let linker =
        find_program(&candidates).ok_or_else(|| missing_program("a linker", &candidates))?;

    let mut command = Command::new(&linker);
    command
        .args([
            "-nostdlib",
            "-static",
            "--gc-sections",
            "-e",
            "_start",
            "--build-id=none",
        ])
        .args(request.objects)
        .arg("-o")
        .arg(request.output)
        .args(request.arguments);
    if let Some(script) = request.script {
        command.arg("-T").arg(script);
    }
    run(command)
}

/// Lista programów do sprawdzenia: najpierw ten ze zmiennej środowiskowej.
fn from_environment(variable: &str, defaults: &[&str]) -> Vec<String> {
    let mut candidates: Vec<String> = std::env::var(variable)
        .into_iter()
        .filter(|value| !value.is_empty())
        .collect();
    candidates.extend(defaults.iter().map(|name| name.to_string()));
    candidates
}

/// Pierwszy program z listy, który istnieje w `PATH` (albo pod podaną ścieżką).
fn find_program(candidates: &[String]) -> Option<String> {
    candidates.iter().find(|name| program_exists(name)).cloned()
}

fn program_exists(name: &str) -> bool {
    let path = Path::new(name);
    if path.components().count() > 1 {
        return path.is_file();
    }
    let Some(paths) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&paths).any(|directory| {
        let candidate = directory.join(name);
        candidate.is_file() || candidate.with_extension("exe").is_file()
    })
}

fn missing_program(what: &str, candidates: &[String]) -> LinkError {
    LinkError {
        message: format!("cannot find {what} (tried: {})", candidates.join(", ")),
        command: None,
        output: String::new(),
    }
}

fn run(mut command: Command) -> Result<(), LinkError> {
    let description = describe(&command);
    let output = command.output().map_err(|error| LinkError {
        message: format!("cannot run the linker: {error}"),
        command: Some(description.clone()),
        output: String::new(),
    })?;
    if output.status.success() {
        return Ok(());
    }
    let mut text = String::from_utf8_lossy(&output.stderr).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stdout));
    Err(LinkError {
        message: format!("the linker exited with {}", output.status),
        command: Some(description),
        output: text.trim_end().to_string(),
    })
}

/// Polecenie w postaci do wyświetlenia, np. `cc build/app.o -o app -lm`.
fn describe(command: &Command) -> String {
    let mut parts = vec![command.get_program().to_string_lossy().into_owned()];
    parts.extend(
        command
            .get_args()
            .map(|argument| argument.to_string_lossy().into_owned()),
    );
    parts.join(" ")
}
