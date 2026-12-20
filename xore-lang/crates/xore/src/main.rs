//! `xore` — kompilator języka xore.
//!
//! ```text
//! xore build <main.xore>    buduje program (`--emit exe,elf,bin,...`, patrz `options.rs`)
//! xore run <main.xore>      buduje i uruchamia program
//! xore check <pliki...>     sprawdza same pliki (lekser + parser)
//! xore explain <kod>        pełne wyjaśnienie błędu, np. `xore explain E0101`
//! xore tokens <pliki...>    wypisuje tokeny (do sprawdzania leksera)
//! xore ast <pliki...>       wypisuje drzewo składni (do sprawdzania parsera)
//! xore modules <main.xore>  wypisuje moduły wczytane przez loader (do sprawdzania loadera)
//! ```

mod build;
mod header;
mod options;

use std::path::Path;
use std::process::ExitCode;

use xore_diagnostics::{Diagnostic, Renderer};
use xore_lexer::SyntaxHighlighter;
use xore_span::{FileId, SourceMap};

/// Rodzaj pliku rozpoznawany po rozszerzeniu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileKind {
    /// Kod źródłowy: `.xro` i `.xore` są równoważne.
    Source,
    /// Nagłówek z deklaracjami (jak `.h` w C), dołączany przez `#included`.
    Header,
    /// Skompilowany plik pośredni (LLVM bitcode), później łączony.
    Bitcode,
}

fn file_kind(path: &Path) -> Option<FileKind> {
    match path.extension()?.to_str()? {
        "xro" | "xore" => Some(FileKind::Source),
        "xrh" => Some(FileKind::Header),
        "xrb" => Some(FileKind::Bitcode),
        _ => None,
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rest = args.get(1..).unwrap_or_default();

    match args.first().map(String::as_str) {
        None | Some("help" | "--help" | "-h") => {
            print_usage();
            ExitCode::SUCCESS
        }
        Some("version" | "--version" | "-V") => {
            println!("{}", version_line());
            ExitCode::SUCCESS
        }
        Some("build") => build(rest),
        Some("run") => run(rest),
        Some("check") => check(rest),
        Some("explain") => explain(rest),
        Some("tokens") => print_tokens(rest),
        Some("ast") => print_ast(rest),
        Some("modules") => print_modules(rest),
        Some(other) => {
            eprintln!("unknown command `{other}`\n");
            print_usage();
            ExitCode::FAILURE
        }
    }
}

/// Np. `xore 0.1.0 (LLVM 23.1.5)`.
fn version_line() -> String {
    format!(
        "xore {} (LLVM {})",
        env!("CARGO_PKG_VERSION"),
        xore_codegen::llvm_version()
    )
}

fn print_usage() {
    println!("{}", version_line());
    println!();
    println!("usage:");
    println!("  xore build <main.xore>   build a program (see `xore build --help`)");
    println!("  xore run <main.xore>     build and run a program");
    println!("  xore check <files...>    check the syntax of .xro/.xore/.xrh files");
    println!("  xore explain <code>      explain an error code, e.g. `xore explain E0101`");
    println!("  xore tokens <files...>   print the tokens of each file");
    println!("  xore ast <files...>      print the syntax tree of each file");
    println!("  xore modules <main.xore> print the modules a program loads");
    println!("  xore --version           print the version");
}

// ---------- komendy ----------

fn build(args: &[String]) -> ExitCode {
    let Some(options) = parse_build_options(args) else {
        return ExitCode::FAILURE;
    };
    match build::build(&options) {
        Some(_) => ExitCode::SUCCESS,
        None => ExitCode::FAILURE,
    }
}

/// Buduje program i uruchamia go; kod wyjścia programu staje się kodem wyjścia `xore run`.
fn run(args: &[String]) -> ExitCode {
    let Some(mut options) = parse_build_options(args) else {
        return ExitCode::FAILURE;
    };
    options.emit = vec![options::Emit::Exe];
    let Some(built) = build::build(&options) else {
        return ExitCode::FAILURE;
    };
    let Some(executable) = built.executable else {
        return ExitCode::FAILURE;
    };

    println!("{:>12} {}", "Running", executable.display());
    match std::process::Command::new(&executable)
        .args(&options.program_arguments)
        .status()
    {
        Ok(status) => match status.code() {
            Some(code) => ExitCode::from(code as u8),
            None => {
                eprintln!("the program was killed by a signal ({status})");
                ExitCode::FAILURE
            }
        },
        Err(error) => {
            eprintln!("cannot run {}: {error}", executable.display());
            ExitCode::FAILURE
        }
    }
}

fn parse_build_options(args: &[String]) -> Option<options::BuildOptions> {
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        print!("{}", options::BUILD_HELP);
        return None;
    }
    match options::parse(args) {
        Ok(options) => Some(options),
        Err(message) => {
            eprintln!("error: {message}\n");
            eprint!("{}", options::BUILD_HELP);
            None
        }
    }
}

/// Lekser + parser dla każdego pliku i wypisanie błędów (bez budowania).
fn check(paths: &[String]) -> ExitCode {
    let Some(sources) = load_sources(paths) else {
        return ExitCode::FAILURE;
    };

    let mut errors = Vec::new();
    for file in sources.files() {
        errors.extend(check_file(file.id, &file.text));
    }

    let renderer = renderer(&sources);
    for error in &errors {
        eprint!("{}", renderer.render(error));
    }

    if !errors.is_empty() {
        eprint!(
            "{}",
            renderer.render_summary(errors.len(), &target_name(paths))
        );
        return ExitCode::FAILURE;
    }
    println!("    Checked {} file(s)", sources.files().len());
    ExitCode::SUCCESS
}

/// Błędy leksera; jeśli ich nie ma, także błędy parsera.
/// (Po błędzie leksera, np. niezamkniętym napisie, parser zgłaszałby tylko skutki uboczne.)
fn check_file(file: FileId, text: &str) -> Vec<Diagnostic> {
    let lexed = xore_lexer::tokenize(file, text);
    if !lexed.errors.is_empty() {
        return lexed.errors;
    }
    xore_parser::parse(lexed.tokens).errors
}

fn explain(args: &[String]) -> ExitCode {
    let [code] = args else {
        eprintln!("usage: xore explain <code>, e.g. `xore explain E0101`");
        return ExitCode::FAILURE;
    };
    let Some(error) = xore_diagnostics::lookup(code) else {
        eprintln!("`{code}` is not a known error code");
        return ExitCode::FAILURE;
    };
    let sources = SourceMap::new();
    let colors = std::io::IsTerminal::is_terminal(&std::io::stdout());
    let renderer = Renderer::new(&sources)
        .colors(colors)
        .highlighter(&SyntaxHighlighter);
    print!("{}", renderer.render_explanation(error));
    ExitCode::SUCCESS
}

fn print_tokens(paths: &[String]) -> ExitCode {
    let Some(sources) = load_sources(paths) else {
        return ExitCode::FAILURE;
    };
    let renderer = renderer(&sources);
    let mut failed = false;

    for file in sources.files() {
        let output = xore_lexer::tokenize(file.id, &file.text);
        for token in &output.tokens {
            let position = file.line_col(token.span.start);
            let text = &file.text[token.span.start as usize..token.span.end as usize];
            println!(
                "{:>5}:{:<4} {}",
                position.line,
                position.col,
                xore_lexer::dump(&token.kind, text)
            );
        }
        for error in &output.errors {
            eprint!("{}", renderer.render(error));
            failed = true;
        }
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn print_ast(paths: &[String]) -> ExitCode {
    let Some(sources) = load_sources(paths) else {
        return ExitCode::FAILURE;
    };
    let renderer = renderer(&sources);
    let mut failed = false;

    for file in sources.files() {
        let output = xore_parser::parse_source(file.id, &file.text);
        print!("{}", xore_ast::dump_module(&output.module, &file.text));
        for error in &output.errors {
            eprint!("{}", renderer.render(error));
            failed = true;
        }
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// Loader tak jak w `xore build` (program dla systemu, z `std`), a potem lista tego, co wczytał:
///
/// ```text
/// library lib                                katalogi bibliotek, w kolejności szukania
/// module app source crate main.xore          ścieżka modułu, rodzaj, pochodzenie, plik
/// module std::io source library:std /.../lib/std/io.xro
/// include app -> app::math                   `#included`: moduł dołączający -> nagłówek
/// bitcode lib/json/lib.xrb                   gotowy kod bibliotek z samym nagłówkiem
/// link -lgtk-4                              argumenty linkera z `lib.link` bibliotek
/// ```
///
/// Błędy (także leksera i parsera) idą na stderr, jak w `xore build`.
fn print_modules(args: &[String]) -> ExitCode {
    let [input] = args else {
        eprintln!("usage: xore modules <main.xore>");
        return ExitCode::FAILURE;
    };
    let input = Path::new(input);
    let name = build::file_stem(input);
    let options = xore_loader::LoadOptions {
        crate_name: name.clone(),
        library_paths: build::library_paths(input),
        implicit_modules: build::implicit_modules(true),
    };
    let mut sources = SourceMap::new();
    let mut errors = Vec::new();
    let Some(program) = xore_loader::load(input, &options, &mut sources, &mut errors) else {
        return ExitCode::FAILURE;
    };

    for directory in &options.library_paths {
        println!("library {}", directory.display());
    }
    for module in &program.modules {
        let kind = match module.kind {
            xore_loader::ModuleKind::Source => "source",
            xore_loader::ModuleKind::Header => "header",
        };
        let origin = match &module.origin {
            xore_loader::Origin::Crate => "crate".to_string(),
            xore_loader::Origin::Library(library) => format!("library:{library}"),
        };
        let file = sources.get(module.file).path.display();
        println!("module {} {kind} {origin} {file}", module.path.join("::"));
    }
    for &(includer, header) in &program.includes {
        let path = |index: usize| program.modules[index].path.join("::");
        println!("include {} -> {}", path(includer), path(header));
    }
    for bitcode in &program.prebuilt_bitcode {
        println!("bitcode {}", bitcode.display());
    }
    for argument in &program.link_arguments {
        println!("link {argument}");
    }

    if errors.is_empty() {
        return ExitCode::SUCCESS;
    }
    let renderer = renderer(&sources);
    for error in &errors {
        eprint!("{}", renderer.render(error));
    }
    eprint!("{}", renderer.render_summary(errors.len(), &name));
    ExitCode::FAILURE
}

// ---------- pomocnicze ----------

/// Wczytuje pliki źródłowe i nagłówki (`.xrb` to już skompilowany kod — nie ma czego sprawdzać).
fn load_sources(paths: &[String]) -> Option<SourceMap> {
    if paths.is_empty() {
        eprintln!("no input files");
        return None;
    }

    let mut sources = SourceMap::new();
    for path in paths {
        match file_kind(Path::new(path)) {
            Some(FileKind::Source | FileKind::Header) => {}
            Some(FileKind::Bitcode) => {
                eprintln!("{path}: .xrb is compiled bitcode, skipping");
                continue;
            }
            None => {
                eprintln!("{path}: unknown file type (expected .xro, .xore, .xrh or .xrb)");
                return None;
            }
        }
        match std::fs::read_to_string(path) {
            Ok(text) => {
                sources.add(path, text);
            }
            Err(error) => {
                eprintln!("cannot read {path}: {error}");
                return None;
            }
        }
    }
    Some(sources)
}

fn renderer(sources: &SourceMap) -> Renderer<'_> {
    build::renderer(sources)
}

/// Nazwa do podsumowania "could not compile `...`": nazwa pierwszego pliku bez rozszerzenia.
fn target_name(paths: &[String]) -> String {
    paths
        .first()
        .and_then(|path| Path::new(path).file_stem())
        .map_or_else(
            || "program".to_string(),
            |stem| stem.to_string_lossy().into_owned(),
        )
}
