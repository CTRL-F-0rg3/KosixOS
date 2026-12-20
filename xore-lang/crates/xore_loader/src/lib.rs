//! Wczytywanie programu: plik główny, moduły projektu, biblioteki i nagłówki.
//!
//! Gdzie szukamy plików:
//!
//! | w kodzie                       | plik                                                   |
//! |--------------------------------|--------------------------------------------------------|
//! | plik główny `main.xore`        | moduł `[app]` (nazwa projektu)                         |
//! | `use crate::models::User`      | `models.xro` / `models.xore` / `models.xrh` obok main  |
//! | `use crate::utils::math`       | `utils/math.xro` ...                                   |
//! | `use import std::io`           | `<biblioteki>/std/io.xro` ...                          |
//! | `use import json`              | `<biblioteki>/json/lib.xro` ...                        |
//! | `#included <"math.xrh">`       | `math.xrh` obok pliku, który go dołącza, albo w `lib/` |
//!
//! Katalogi bibliotek przeszukujemy po kolei: najpierw `lib/` projektu, potem biblioteki
//! dostarczane z xore (`core`, `std`).
//!
//! Moduł może mieć tylko nagłówek `.xrh` (deklaracje) i skompilowany kod `.xrb` obok —
//! wtedy `.xrb` trafia na listę `prebuilt_bitcode` i zostanie dołączony przy linkowaniu.
//!
//! Biblioteka, która korzysta z biblioteki C (np. GTK, LLVM), może mieć w swoim katalogu plik
//! `lib.link`: po jednym argumencie linkera w linii (np. `-lgtk-4`), puste linie i linie
//! zaczynające się od `#` pomijamy. Argumenty trafiają do `link_arguments` i są przekazywane
//! kompilatorowi C przy linkowaniu programu (tylko `exe`).

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};

use xore_ast::{IncludeTarget, ItemKind, Module, UseSource, UseTree, UseTreeKind};
use xore_diagnostics::{Diagnostic, E0200, E0201, E0202};
use xore_span::{FileId, SourceMap, Span};

/// Rozszerzenia plików z kodem, w kolejności sprawdzania.
const SOURCE_EXTENSIONS: &[&str] = &["xro", "xore"];
const HEADER_EXTENSION: &str = "xrh";
const BITCODE_EXTENSION: &str = "xrb";
/// Plik główny biblioteki: `lib/<nazwa>/lib.xro`.
const LIBRARY_ROOT: &str = "lib";
/// Argumenty linkera biblioteki: `lib/<nazwa>/lib.link`.
const LINK_FILE: &str = "lib.link";

pub struct LoadOptions {
    /// Nazwa projektu; moduł główny ma ścieżkę `[crate_name]`.
    pub crate_name: String,
    /// Katalogi z bibliotekami, w kolejności przeszukiwania.
    pub library_paths: Vec<PathBuf>,
    /// Moduły bibliotek wczytywane zawsze, nawet bez `use` (np. `["std", "io"]`).
    pub implicit_modules: Vec<Vec<String>>,
}

/// Cały wczytany program.
pub struct Program {
    pub modules: Vec<LoadedModule>,
    /// Indeks modułu głównego (pliku podanego w `xore build`).
    pub root: usize,
    /// Skompilowane moduły `.xrb` bibliotek dostarczonych tylko jako nagłówek.
    pub prebuilt_bitcode: Vec<PathBuf>,
    /// Argumenty linkera z plików `lib.link` użytych bibliotek (w kolejności wczytania).
    pub link_arguments: Vec<String>,
    /// Pary (moduł dołączający, nagłówek) z `#included`.
    pub includes: Vec<(usize, usize)>,
}

pub struct LoadedModule {
    /// Pełna ścieżka modułu, np. `["app", "models"]` albo `["std", "io"]`.
    pub path: Vec<String>,
    pub file: FileId,
    pub ast: Module,
    pub kind: ModuleKind,
    pub origin: Origin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModuleKind {
    /// Plik `.xro`/`.xore` z definicjami.
    Source,
    /// Nagłówek `.xrh` z samymi deklaracjami.
    Header,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    /// Kod tego projektu.
    Crate,
    /// Biblioteka o podanej nazwie.
    Library(String),
}

/// Wczytuje plik główny i wszystko, czego używa. Błędy (także leksera i parsera) trafiają do `errors`.
pub fn load(
    root_file: &Path,
    options: &LoadOptions,
    sources: &mut SourceMap,
    errors: &mut Vec<Diagnostic>,
) -> Option<Program> {
    let mut loader = Loader {
        options,
        sources,
        errors,
        crate_dir: root_file
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default(),
        modules: Vec::new(),
        by_file: HashMap::new(),
        queue: VecDeque::new(),
        prebuilt_bitcode: Vec::new(),
        link_arguments: Vec::new(),
        linked_libraries: Vec::new(),
        includes: Vec::new(),
    };

    let root_path = vec![options.crate_name.clone()];
    let root = loader.load_file(root_file, root_path, ModuleKind::Source, Origin::Crate)?;

    for module in &options.implicit_modules {
        loader.load_library_module(module, None);
    }
    loader.process_queue();

    Some(Program {
        modules: loader.modules,
        root,
        prebuilt_bitcode: loader.prebuilt_bitcode,
        link_arguments: loader.link_arguments,
        includes: loader.includes,
    })
}

struct Loader<'a> {
    options: &'a LoadOptions,
    sources: &'a mut SourceMap,
    errors: &'a mut Vec<Diagnostic>,
    /// Katalog pliku głównego — tu zaczynają się ścieżki `crate::`.
    crate_dir: PathBuf,
    modules: Vec<LoadedModule>,
    /// Już wczytane pliki (każdy plik wczytujemy raz).
    by_file: HashMap<PathBuf, usize>,
    /// Moduły, których `use` i `#included` jeszcze nie przejrzeliśmy.
    queue: VecDeque<usize>,
    prebuilt_bitcode: Vec<PathBuf>,
    link_arguments: Vec<String>,
    /// Biblioteki, których `lib.link` już przeczytaliśmy.
    linked_libraries: Vec<String>,
    includes: Vec<(usize, usize)>,
}

impl Loader<'_> {
    /// Przegląda `use` i `#included` kolejnych modułów i wczytuje to, czego używają.
    fn process_queue(&mut self) {
        while let Some(index) = self.queue.pop_front() {
            let requests = collect_requests(&self.modules[index].ast);
            let directory = self.directory_of(index);
            for request in requests {
                match request {
                    Request::Crate(path, span) => self.load_crate_module(&path, span),
                    Request::Library(path, span) => self.load_library_module(&path, Some(span)),
                    Request::Header(target, span) => {
                        self.load_header(&target, &directory, index, span)
                    }
                }
            }
        }
    }

    // ---------- trzy rodzaje odwołań ----------

    /// `use crate::a::b::c` — wczytuje każdy istniejący moduł na tej ścieżce
    /// (`a`, `a::b`, `a::b::c`). Ostatni segment może być elementem modułu, a nie plikiem.
    fn load_crate_module(&mut self, path: &[String], span: Span) {
        let mut found_any = false;
        for length in 1..=path.len() {
            let relative: PathBuf = path[..length].iter().collect();
            if let Some((file, kind)) = find_module_file(&self.crate_dir.join(relative)) {
                let mut module_path = vec![self.options.crate_name.clone()];
                module_path.extend(path[..length].iter().cloned());
                self.load_file(&file, module_path, kind, Origin::Crate);
                found_any = true;
            }
        }
        if !found_any {
            let name = path.first().cloned().unwrap_or_default();
            let error = Diagnostic::error(&E0200, span)
                .label(format!("no file for module `{name}`"))
                .help(format!("create `{name}.xro` next to the main file"));
            self.errors.push(error);
        }
    }

    /// `use import nazwa::moduł` — wczytuje plik główny biblioteki i istniejące podmoduły.
    fn load_library_module(&mut self, path: &[String], span: Option<Span>) {
        let Some(library) = path.first() else { return };
        let Some(library_dir) = self.find_library(library) else {
            if let Some(span) = span {
                let searched: Vec<String> = self
                    .options
                    .library_paths
                    .iter()
                    .map(|dir| dir.display().to_string())
                    .collect();
                let error = Diagnostic::error(&E0201, span)
                    .label(format!("library `{library}` not found"))
                    .note(format!("searched in: {}", searched.join(", ")));
                self.errors.push(error);
            }
            return;
        };
        self.read_link_file(library, &library_dir);

        if let Some((file, kind)) = find_module_file(&library_dir.join(LIBRARY_ROOT)) {
            self.load_file(
                &file,
                vec![library.clone()],
                kind,
                Origin::Library(library.clone()),
            );
        }
        for length in 2..=path.len() {
            let relative: PathBuf = path[1..length].iter().collect();
            if let Some((file, kind)) = find_module_file(&library_dir.join(relative)) {
                self.load_file(
                    &file,
                    path[..length].to_vec(),
                    kind,
                    Origin::Library(library.clone()),
                );
            }
        }
    }

    /// `#included <"plik.xrh">` — nagłówek obok pliku dołączającego albo w katalogach bibliotek.
    fn load_header(
        &mut self,
        target: &IncludeTarget,
        directory: &Path,
        includer: usize,
        span: Span,
    ) {
        let relative = match target {
            IncludeTarget::File { path, .. } => PathBuf::from(path),
            IncludeTarget::Module(path) => {
                let mut file: PathBuf = path
                    .segments
                    .iter()
                    .map(|segment| segment.ident.name.clone())
                    .collect();
                file.set_extension(HEADER_EXTENSION);
                file
            }
        };

        let candidates = std::iter::once(directory.join(&relative)).chain(
            self.options
                .library_paths
                .iter()
                .map(|dir| dir.join(&relative)),
        );
        let Some(file) = candidates.into_iter().find(|candidate| candidate.is_file()) else {
            let error = Diagnostic::error(&E0202, span)
                .label(format!("cannot find `{}`", relative.display()))
                .note(format!(
                    "looked next to the including file, in {}",
                    directory.display()
                ));
            self.errors.push(error);
            return;
        };

        // Moduł nagłówka to „rodzeństwo” modułu dołączającego:
        // `main.xore` (moduł `app`) dołącza `math.xrh` → moduł `app::math`,
        // `utils.xro` (moduł `app::utils`) dołącza `math.xrh` → też `app::math`.
        let stem = file
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        let includer_module = &self.modules[includer];
        let mut module_path = includer_module.path.clone();
        if module_path.len() > 1 {
            module_path.pop(); // moduł główny (`app`, `std`) zostaje rodzicem
        }
        module_path.push(stem);
        let origin = includer_module.origin.clone();
        if let Some(header) = self.load_file(&file, module_path, ModuleKind::Header, origin) {
            self.includes.push((includer, header));
        }
    }

    // ---------- wczytywanie pliku ----------

    /// Wczytuje i parsuje plik (raz). Zwraca indeks modułu.
    fn load_file(
        &mut self,
        file: &Path,
        path: Vec<String>,
        kind: ModuleKind,
        origin: Origin,
    ) -> Option<usize> {
        let key = file.canonicalize().unwrap_or_else(|_| file.to_path_buf());
        if let Some(&index) = self.by_file.get(&key) {
            return Some(index);
        }

        let text = match std::fs::read_to_string(file) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("cannot read {}: {error}", file.display());
                return None;
            }
        };
        let id = self.sources.add(file, text);
        let output = xore_parser::parse_source(id, &self.sources.get(id).text);
        self.errors.extend(output.errors);

        // Moduł tylko z nagłówkiem: dołączamy skompilowany `.xrb`, jeśli leży obok.
        if kind == ModuleKind::Header && !has_source_sibling(file) {
            let bitcode = file.with_extension(BITCODE_EXTENSION);
            if bitcode.is_file() {
                self.prebuilt_bitcode.push(bitcode);
            }
        }

        let index = self.modules.len();
        self.modules.push(LoadedModule {
            path,
            file: id,
            ast: output.module,
            kind,
            origin,
        });
        self.by_file.insert(key, index);
        self.queue.push_back(index);
        Some(index)
    }

    /// Argumenty linkera z `lib.link` biblioteki (raz na bibliotekę).
    fn read_link_file(&mut self, library: &str, library_dir: &Path) {
        if self.linked_libraries.iter().any(|name| name == library) {
            return;
        }
        self.linked_libraries.push(library.to_string());
        let Ok(text) = std::fs::read_to_string(library_dir.join(LINK_FILE)) else {
            return;
        };
        for line in text.lines() {
            let argument = line.trim();
            if !argument.is_empty() && !argument.starts_with('#') {
                self.link_arguments.push(argument.to_string());
            }
        }
    }

    fn find_library(&self, name: &str) -> Option<PathBuf> {
        self.options
            .library_paths
            .iter()
            .map(|dir| dir.join(name))
            .find(|dir| dir.is_dir())
    }

    fn directory_of(&self, module: usize) -> PathBuf {
        let file = &self.sources.get(self.modules[module].file).path;
        file.parent().map(Path::to_path_buf).unwrap_or_default()
    }
}

/// Szuka pliku modułu: `<base>.xro`, `<base>.xore`, a jeśli ich nie ma — `<base>.xrh`.
fn find_module_file(base: &Path) -> Option<(PathBuf, ModuleKind)> {
    for extension in SOURCE_EXTENSIONS {
        let file = base.with_extension(extension);
        if file.is_file() {
            return Some((file, ModuleKind::Source));
        }
    }
    let header = base.with_extension(HEADER_EXTENSION);
    header.is_file().then_some((header, ModuleKind::Header))
}

fn has_source_sibling(header: &Path) -> bool {
    SOURCE_EXTENSIONS
        .iter()
        .any(|extension| header.with_extension(extension).is_file())
}

// ---------- co moduł chce wczytać ----------

enum Request {
    /// `use crate::...` — ścieżka bez `crate`.
    Crate(Vec<String>, Span),
    /// `use import ...`
    Library(Vec<String>, Span),
    /// `#included ...`
    Header(IncludeTarget, Span),
}

fn collect_requests(module: &Module) -> Vec<Request> {
    let mut requests = Vec::new();
    for item in &module.items {
        match &item.kind {
            ItemKind::Use(declaration) => {
                for path in use_tree_leaves(&declaration.tree, &[]) {
                    requests.push(match declaration.source {
                        UseSource::Crate => Request::Crate(path, declaration.tree.span),
                        UseSource::Library => Request::Library(path, declaration.tree.span),
                    });
                }
            }
            ItemKind::Include(include) => {
                for target in &include.targets {
                    requests.push(Request::Header(target.clone(), item.span));
                }
            }
            _ => {}
        }
    }
    requests
}

/// Wszystkie pełne ścieżki z drzewa `use`: `a::{b, c::d}` → `a::b`, `a::c::d`.
pub fn use_tree_leaves(tree: &UseTree, prefix: &[String]) -> Vec<Vec<String>> {
    let mut path = prefix.to_vec();
    path.extend(tree.prefix.iter().map(|ident| ident.name.clone()));
    match &tree.kind {
        UseTreeKind::Single { .. } => vec![path],
        UseTreeKind::Group(children) => children
            .iter()
            .flat_map(|child| use_tree_leaves(child, &path))
            .collect(),
    }
}
