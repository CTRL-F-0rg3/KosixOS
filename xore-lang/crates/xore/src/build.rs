//! `xore build`: plik źródłowy → plik wykonywalny.
//!
//! ```text
//! wczytanie (loader) → analiza (sema) → LLVM IR (codegen) → build/<rodzaj>/xrb/*.xrb
//!   → połączenie modułów → optymalizacja → .o → linker → program / .elf → .bin
//! ```
//!
//! Program dla systemu (`exe`) i bez systemu (`elf`, `bin`) to dwa osobne przebiegi:
//! różnią się dostępnością `std` i punktem wejścia.
//!
//! Artefakty:
//! ```text
//! build/
//!   exe/xrb/app.xrb, std.io.xrb, ...   moduły jako bitcode
//!   exe/app.o                          plik obiektowy
//!   app                                program (app.exe na Windows)
//!   elf/...                            to samo dla wersji bez systemu
//!   app.elf, app.bin
//!   mylib/lib.xrb, mylib/lib.xrh       biblioteka (`--lib`): skopiuj katalog do `lib/` projektu
//! ```

use std::path::{Path, PathBuf};
use std::time::Instant;

use xore_codegen::Runtime;
use xore_diagnostics::{Diagnostic, E0500, E0501, Renderer};
use xore_lexer::SyntaxHighlighter;
use xore_link::{LinkKind, LinkRequest};
use xore_span::SourceMap;

use crate::options::{BuildOptions, Emit};

/// Biblioteki dostarczane z kompilatorem (`lib/core`, `lib/std`).
const BUNDLED_LIBRARIES: &[&str] = &["core", "std"];

/// Wynik udanego budowania.
pub struct Built {
    /// Zbudowany zwykły program (`--emit exe`), jeśli był.
    pub executable: Option<PathBuf>,
}

/// Jeden przebieg kompilacji: z systemem (`std`) albo bez.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Flavor {
    Hosted,
    Freestanding,
}

impl Flavor {
    fn directory(self) -> &'static str {
        match self {
            Flavor::Hosted => "exe",
            Flavor::Freestanding => "elf",
        }
    }

    fn runtime(self) -> Runtime {
        match self {
            Flavor::Hosted => Runtime::Hosted,
            Flavor::Freestanding => Runtime::Freestanding,
        }
    }
}

struct Build<'a> {
    options: &'a BuildOptions,
    name: String,
    out_dir: PathBuf,
    library_paths: Vec<PathBuf>,
}

pub fn build(options: &BuildOptions) -> Option<Built> {
    let started = Instant::now();
    let name = options
        .name
        .clone()
        .unwrap_or_else(|| file_stem(&options.input));
    let project_dir = options
        .input
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    let out_dir = options
        .out_dir
        .clone()
        .unwrap_or_else(|| project_dir.join("build"));

    let library_paths = library_paths(&options.input);

    let build = Build {
        options,
        name,
        out_dir,
        library_paths,
    };

    // Które przebiegi są potrzebne. Same pliki pośrednie (ll, asm...) — wersja dla systemu.
    let wants = |kind: Emit| options.emit.contains(&kind);
    let mut flavors = Vec::new();
    if wants(Emit::Exe) || !(wants(Emit::Elf) || wants(Emit::Bin)) {
        flavors.push(Flavor::Hosted);
    }
    if wants(Emit::Elf) || wants(Emit::Bin) {
        flavors.push(Flavor::Freestanding);
    }

    let mut built = Built { executable: None };
    for &flavor in &flavors {
        let label = match (flavor, flavors.len()) {
            (_, 1) => String::new(),
            (Flavor::Hosted, _) => " [exe]".to_string(),
            (Flavor::Freestanding, _) => " [elf]".to_string(),
        };
        let executable = build.run(flavor, flavors.len() > 1, &label)?;
        if executable.is_some() {
            built.executable = executable;
        }
    }
    println!(
        "{:>12} in {:.2}s",
        "Finished",
        started.elapsed().as_secs_f64()
    );
    Some(built)
}

impl Build<'_> {
    /// Jeden przebieg; zwraca ścieżkę zbudowanego programu (dla `exe`).
    fn run(&self, flavor: Flavor, several_flavors: bool, label: &str) -> Option<Option<PathBuf>> {
        let options = self.options;
        let mut sources = SourceMap::new();
        let mut errors = Vec::new();

        // 1. wczytanie
        let implicit_modules = implicit_modules(flavor == Flavor::Hosted);
        let load_options = xore_loader::LoadOptions {
            crate_name: self.name.clone(),
            library_paths: self.library_paths.clone(),
            implicit_modules,
        };
        let program = xore_loader::load(&options.input, &load_options, &mut sources, &mut errors);
        let Some(program) = program.filter(|_| errors.is_empty()) else {
            return self.fail(&sources, &errors);
        };

        // 2. analiza
        let analyze_options = xore_sema::AnalyzeOptions {
            require_main: !options.library,
            std_available: flavor == Flavor::Hosted,
        };
        let (hir, errors) = xore_sema::analyze(&program, &analyze_options);
        if !errors.is_empty() {
            return self.fail(&sources, &errors);
        }

        // 3. generowanie kodu
        let codegen_options = xore_codegen::Options {
            runtime: flavor.runtime(),
            target: options.target.clone(),
            optimization: options.optimization,
            with_entry: !options.library,
            include_libraries: !options.library,
        };
        let compilation = match xore_codegen::generate(&hir, &codegen_options) {
            Ok(compilation) => compilation,
            Err(message) => return self.fail_global(&sources, &E0501, &message, None),
        };
        println!(
            "{:>12} {}{label} ({})",
            "Compiling",
            self.name,
            compilation.target_triple()
        );

        let work_dir = self.out_dir.join(flavor.directory());
        if let Err(message) = compilation.write_units(&work_dir.join("xrb")) {
            return self.fail_global(&sources, &E0501, &message, None);
        }

        // 4. łączenie modułów i optymalizacja
        let executable = !options.library;
        let linked = match compilation.link(&program.prebuilt_bitcode, executable) {
            Ok(linked) => linked,
            Err(message) => return self.fail_global(&sources, &E0500, &message, None),
        };
        if let Err(message) = linked.optimize() {
            return self.fail_global(&sources, &E0501, &message, None);
        }

        // 5. pliki pośrednie
        let suffix = if several_flavors && flavor == Flavor::Freestanding {
            "-elf"
        } else {
            ""
        };
        let artifact = |extension: &str| {
            self.out_dir
                .join(format!("{}{suffix}.{extension}", self.name))
        };
        let mut produced = Vec::new();

        // Biblioteka: gotowy katalog `build/<nazwa>/` z `lib.xrb` i `lib.xrh` do skopiowania do `lib/`.
        if options.library {
            let package = self.out_dir.join(&self.name);
            let root = &program.modules[program.root];
            let header =
                crate::header::generate(&hir, &root.path, &root.ast, sources.get(root.file));
            let written = std::fs::create_dir_all(&package)
                .and_then(|()| std::fs::write(package.join("lib.xrh"), header))
                .map_err(|error| format!("cannot write `{}`: {error}", package.display()))
                .and_then(|()| linked.write_bitcode(&package.join("lib.xrb")));
            if let Err(message) = written {
                return self.fail_global(&sources, &E0501, &message, None);
            }
            produced.push(package.join("lib.xrb"));
            produced.push(package.join("lib.xrh"));
        }

        for emit in &options.emit {
            let result = match emit {
                Emit::Xrb if !options.library => {
                    Some((artifact("xrb"), linked.write_bitcode(&artifact("xrb"))))
                }
                Emit::Ll => Some((artifact("ll"), linked.write_ir(&artifact("ll")))),
                Emit::Asm => Some((artifact("s"), linked.write_assembly(&artifact("s")))),
                _ => None,
            };
            if let Some((path, result)) = result {
                if let Err(message) = result {
                    return self.fail_global(&sources, &E0501, &message, None);
                }
                produced.push(path);
            }
        }

        let object = if options.emit.contains(&Emit::Obj) {
            artifact("o")
        } else {
            work_dir.join(format!("{}.o", self.name))
        };
        let needs_object = options
            .emit
            .iter()
            .any(|emit| matches!(emit, Emit::Obj | Emit::Exe | Emit::Elf | Emit::Bin));
        if needs_object {
            if let Err(message) = linked.write_object(&object) {
                return self.fail_global(&sources, &E0501, &message, None);
            }
            if options.emit.contains(&Emit::Obj) {
                produced.push(object.clone());
            }
        }

        // 6. linkowanie
        let mut executable_path = None;
        match flavor {
            Flavor::Hosted if options.emit.contains(&Emit::Exe) => {
                let extension = if linked.is_windows() { ".exe" } else { "" };
                let path = options
                    .output
                    .clone()
                    .unwrap_or_else(|| self.out_dir.join(format!("{}{extension}", self.name)));
                self.link(
                    &sources,
                    &object,
                    &path,
                    LinkKind::Hosted,
                    &program.link_arguments,
                )?;
                produced.push(path.clone());
                executable_path = Some(path);
            }
            Flavor::Freestanding => {
                let wants_elf = options.emit.contains(&Emit::Elf);
                let wants_bin = options.emit.contains(&Emit::Bin);
                let elf = match &options.output {
                    Some(output) if wants_elf => output.clone(),
                    _ if wants_elf => artifact("elf"),
                    _ => work_dir.join(format!("{}.elf", self.name)),
                };
                self.link(
                    &sources,
                    &object,
                    &elf,
                    LinkKind::Freestanding,
                    &program.link_arguments,
                )?;
                if wants_elf {
                    produced.push(elf.clone());
                }
                if wants_bin {
                    let bin = match &options.output {
                        Some(output) if !wants_elf => output.clone(),
                        _ => artifact("bin"),
                    };
                    match xore_link::elf_to_bin(&elf, &bin) {
                        Ok(image) => {
                            println!(
                                "{:>12} {} (load at {:#x}, entry {:#x}, {} bytes)",
                                "Image",
                                bin.display(),
                                image.load_address,
                                image.entry,
                                image.size
                            );
                            produced.push(bin);
                        }
                        Err(message) => return self.fail_global(&sources, &E0500, &message, None),
                    }
                }
            }
            Flavor::Hosted => {}
        }

        for path in produced {
            println!("{:>12} {}", "Created", path.display());
        }
        Some(executable_path)
    }

    fn link(
        &self,
        sources: &SourceMap,
        object: &Path,
        output: &Path,
        kind: LinkKind,
        arguments: &[String],
    ) -> Option<()> {
        if let Some(parent) = output.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let objects = [object.to_path_buf()];
        let request = LinkRequest {
            objects: &objects,
            output,
            kind,
            arguments,
            script: self.options.linker_script.as_deref(),
            target: self.options.target.as_deref(),
        };
        match xore_link::link(&request) {
            Ok(()) => Some(()),
            Err(error) => {
                let mut details = Vec::new();
                if let Some(command) = &error.command {
                    details.push(format!("command: {command}"));
                }
                if !error.output.is_empty() {
                    details.push(error.output.clone());
                }
                let help = match kind {
                    LinkKind::Hosted => {
                        "check that a C compiler (cc, clang or gcc) is installed, or set XORE_CC"
                    }
                    LinkKind::Freestanding => "check that ld.lld is installed, or set XORE_LD",
                };
                self.fail_global(sources, &E0500, &error.message, Some((details, help)))
            }
        }
    }

    /// Wypisuje błędy z kodu i podsumowanie.
    fn fail<T>(&self, sources: &SourceMap, errors: &[Diagnostic]) -> Option<T> {
        let renderer = renderer(sources);
        for error in errors {
            eprint!("{}", renderer.render(error));
        }
        // Bez błędów z kodu (np. nie da się przeczytać pliku) komunikat już wypisano.
        if !errors.is_empty() {
            eprint!("{}", renderer.render_summary(errors.len(), &self.name));
        }
        None
    }

    /// Błąd bez miejsca w kodzie (generowanie kodu, linkowanie).
    fn fail_global<T>(
        &self,
        sources: &SourceMap,
        code: &'static xore_diagnostics::ErrorCode,
        message: &str,
        extra: Option<(Vec<String>, &str)>,
    ) -> Option<T> {
        let mut error = Diagnostic::global(code).note(message);
        if let Some((details, help)) = extra {
            for detail in details {
                error = error.note(detail);
            }
            error = error.help(help);
        }
        self.fail(sources, &[error])
    }
}

pub fn renderer(sources: &SourceMap) -> Renderer<'_> {
    Renderer::new(sources)
        .colors(Renderer::should_use_colors())
        .highlighter(&SyntaxHighlighter)
}

/// Katalogi bibliotek dla programu `input`: najpierw `lib/` obok pliku głównego, potem `core`/`std`.
pub fn library_paths(input: &Path) -> Vec<PathBuf> {
    let project_dir = input.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut library_paths = vec![project_dir.join("lib")];
    match bundled_library_dir() {
        Some(bundled) => library_paths.push(bundled),
        None => eprintln!(
            "warning: the bundled libraries (core, std) were not found; set XORE_LIB to their directory"
        ),
    }
    library_paths
}

/// Moduły wczytywane zawsze, bez `use`. Tylko program dla systemu ma `std`.
pub fn implicit_modules(hosted: bool) -> Vec<Vec<String>> {
    if !hosted {
        return Vec::new();
    }
    vec![
        module_path(&["std", "io"]),
        module_path(&["std", "rt"]),
        module_path(&["std", "fmt"]),
    ]
}

fn module_path(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| part.to_string()).collect()
}

pub fn file_stem(path: &Path) -> String {
    path.file_stem().map_or_else(
        || "program".to_string(),
        |stem| stem.to_string_lossy().into_owned(),
    )
}

/// Katalog z bibliotekami `core` i `std`. Szukamy kolejno:
/// `$XORE_LIB`, `<katalog xore>/../lib` (instalacja), `<katalog xore>/../../lib` (`target/debug`),
/// katalog `lib/` repozytorium, z którego zbudowano kompilator.
fn bundled_library_dir() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(path) = std::env::var_os("XORE_LIB") {
        candidates.push(PathBuf::from(path));
    }
    if let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    {
        candidates.push(exe_dir.join("../lib"));
        candidates.push(exe_dir.join("../../lib"));
    }
    candidates.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../lib"));

    candidates
        .into_iter()
        .find(|directory| {
            BUNDLED_LIBRARIES
                .iter()
                .any(|library| directory.join(library).join("lib.xro").is_file())
        })
        .map(|directory| directory.canonicalize().unwrap_or(directory))
}
