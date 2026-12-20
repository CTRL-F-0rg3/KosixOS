//! Argumenty `xore build` / `xore run`.

use std::path::PathBuf;

use xore_codegen::OptLevel;

/// Co ma powstać (`--emit`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Emit {
    /// Zwykły program dla systemu, na którym budujemy (albo `--target`).
    Exe,
    /// Statyczny ELF bez systemu operacyjnego i biblioteki C.
    Elf,
    /// Surowy obraz pamięci z `.elf`.
    Bin,
    /// Cały program jako jeden plik bitcode.
    Xrb,
    /// Tekstowy IR LLVM (do czytania).
    Ll,
    /// Asembler.
    Asm,
    /// Plik obiektowy.
    Obj,
}

impl Emit {
    fn parse(name: &str) -> Option<Emit> {
        Some(match name {
            "exe" => Emit::Exe,
            "elf" => Emit::Elf,
            "bin" => Emit::Bin,
            "xrb" => Emit::Xrb,
            "ll" | "ir" => Emit::Ll,
            "asm" | "s" => Emit::Asm,
            "obj" | "o" => Emit::Obj,
            _ => return None,
        })
    }

    /// Plik wykonywalny (a nie plik pośredni)?
    pub fn is_final(self) -> bool {
        matches!(self, Emit::Exe | Emit::Elf | Emit::Bin)
    }
}

pub struct BuildOptions {
    pub input: PathBuf,
    pub emit: Vec<Emit>,
    pub output: Option<PathBuf>,
    pub out_dir: Option<PathBuf>,
    pub target: Option<String>,
    pub name: Option<String>,
    pub optimization: OptLevel,
    /// `--lib`: biblioteka (`.xrb`) zamiast programu.
    pub library: bool,
    /// `--linker-script`: skrypt linkera dla `.elf`/`.bin` (np. jądro w górnej połowie pamięci).
    pub linker_script: Option<PathBuf>,
    /// `--verbose`: pokazuje polecenia linkera.
    pub verbose: bool,
    /// Argumenty dla programu po `--` (tylko `xore run`).
    pub program_arguments: Vec<String>,
}

pub const BUILD_HELP: &str = "\
usage: xore build <main.xore> [options]
       xore run <main.xore> [options] [-- program arguments]

options:
  --emit <kinds>      what to produce, comma separated (default: exe)
                        exe   native executable for the operating system
                        elf   static ELF without an operating system (no std)
                        bin   raw binary image made from the ELF
                        xrb   whole program as LLVM bitcode
                        ll    LLVM IR as text
                        asm   assembly
                        obj   object file
  -o <path>           output path (when one executable is produced)
  --out-dir <dir>     where to put artifacts (default: build/ next to the main file)
  --target <triple>   target platform, e.g. aarch64-unknown-linux-gnu
  --name <name>       program name (default: name of the main file)
  --lib               build a library: build/<name>/lib.xrb + lib.xrh
  --linker-script <f> linker script for elf/bin (ld.lld -T), e.g. for a kernel
  -O0 -O1 -O2 -O3     optimization level (default: -O2)
  -v, --verbose       show linker commands
";

pub fn parse(args: &[String]) -> Result<BuildOptions, String> {
    let mut options = BuildOptions {
        input: PathBuf::new(),
        emit: Vec::new(),
        output: None,
        out_dir: None,
        target: None,
        name: None,
        optimization: OptLevel::Default,
        library: false,
        verbose: false,
        program_arguments: Vec::new(),
        linker_script: None,
    };
    let mut input = None;
    let mut args = args.iter();

    while let Some(arg) = args.next() {
        let mut value = |flag: &str| {
            args.next()
                .cloned()
                .ok_or_else(|| format!("`{flag}` needs a value"))
        };
        match arg.as_str() {
            "--emit" => {
                for name in value("--emit")?
                    .split(',')
                    .map(str::trim)
                    .filter(|name| !name.is_empty())
                {
                    let kind =
                        Emit::parse(name).ok_or_else(|| format!("unknown --emit kind `{name}`"))?;
                    if !options.emit.contains(&kind) {
                        options.emit.push(kind);
                    }
                }
            }
            "-o" | "--output" => options.output = Some(PathBuf::from(value(arg)?)),
            "--out-dir" => options.out_dir = Some(PathBuf::from(value(arg)?)),
            "--target" => options.target = Some(value(arg)?),
            "--name" => options.name = Some(value(arg)?),
            "--lib" => options.library = true,
            "--linker-script" => options.linker_script = Some(PathBuf::from(value(arg)?)),
            "-v" | "--verbose" => options.verbose = true,
            "-O0" => options.optimization = OptLevel::None,
            "-O1" => options.optimization = OptLevel::Less,
            "-O2" => options.optimization = OptLevel::Default,
            "-O3" => options.optimization = OptLevel::Aggressive,
            "--" => {
                options.program_arguments = args.by_ref().cloned().collect();
            }
            flag if flag.starts_with('-') => return Err(format!("unknown option `{flag}`")),
            path => {
                if input.is_some() {
                    return Err(format!(
                        "only one main file can be built, got another: `{path}`"
                    ));
                }
                input = Some(PathBuf::from(path));
            }
        }
    }

    options.input = input.ok_or("no input file")?;
    if options.emit.is_empty() {
        options.emit.push(if options.library {
            Emit::Xrb
        } else {
            Emit::Exe
        });
    }
    if options.library && options.emit.iter().any(|emit| emit.is_final()) {
        return Err("`--lib` builds a library; it cannot produce exe/elf/bin".to_string());
    }
    let final_count = options.emit.iter().filter(|emit| emit.is_final()).count();
    if options.output.is_some() && final_count > 1 {
        return Err("`-o` works with a single executable; use --out-dir for several".to_string());
    }
    Ok(options)
}
