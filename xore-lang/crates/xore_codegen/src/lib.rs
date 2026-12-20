//! Generator kodu: HIR → LLVM IR → pliki `.xrb` (bitcode) → plik obiektowy.
//!
//! Przebieg:
//! 1. `generate` — każdy moduł xore staje się osobnym modułem LLVM (zapisywanym jako `.xrb`),
//!    plus moduł z punktem wejścia programu,
//! 2. `Compilation::link` — wszystkie moduły (i gotowe `.xrb` bibliotek) łączymy w jeden,
//! 3. `Linked` — optymalizacja i zapis: `.o`, `.s`, `.ll` albo `.xrb`.
//!
//! - `llvm.rs`     — cienka warstwa nad C API LLVM
//! - `types.rs`    — typy xore w LLVM
//! - `module.rs`   — jeden moduł
//! - `function.rs` — jedna funkcja: układ bloków, instrukcje, wyjście z funkcji
//! - `expr.rs`     — wyrażenia i operatory
//! - `control.rs`  — `if`, `match`, pętle, `?`, `catch`
//! - `entry.rs`    — `main` / `_start`
//! - `target.rs`   — platforma docelowa, optymalizacja, pliki

mod control;
mod entry;
mod expr;
mod function;
mod glue;
mod llvm;
mod module;
mod target;
mod types;

use std::path::{Path, PathBuf};

use xore_sema::hir;

pub use module::Runtime;
pub use target::{OptLevel, host_triple};

use crate::llvm::{Context, Llvm};
use crate::target::Target;
use crate::types::Types;

/// Wersja LLVM, z którą jesteśmy połączeni (np. "23.1.5").
pub fn llvm_version() -> String {
    let (mut major, mut minor, mut patch) = (0, 0, 0);
    unsafe { llvm_sys::core::LLVMGetVersion(&mut major, &mut minor, &mut patch) };
    format!("{major}.{minor}.{patch}")
}

pub struct Options {
    /// Z systemem operacyjnym (i biblioteką C) czy bez.
    pub runtime: Runtime,
    /// Platforma docelowa; `None` — ta, na której działa kompilator.
    pub target: Option<String>,
    pub optimization: OptLevel,
    /// Czy dodać punkt wejścia (`main` / `_start`). Biblioteki go nie mają.
    pub with_entry: bool,
    /// Czy generować też moduły bibliotek (`core`, `std`), czy tylko kod projektu.
    pub include_libraries: bool,
}

/// Wygenerowany moduł LLVM odpowiadający jednemu modułowi xore.
pub struct Unit {
    /// Np. `app.models`, `std.io`, `xore.entry`.
    pub name: String,
    llvm: Llvm,
}

/// Wynik generowania: osobne moduły, jeszcze niepołączone.
pub struct Compilation {
    // Kolejność pól ma znaczenie: moduły trzeba zwolnić przed kontekstem LLVM.
    units: Vec<Unit>,
    target: Target,
    optimization: OptLevel,
    context: Context,
}

/// Wszystkie moduły połączone w jeden, gotowy do zapisu.
pub struct Linked {
    llvm: Llvm,
    target: Target,
    optimization: OptLevel,
    _context: Context,
}

/// Generuje moduły LLVM dla całego programu. Błąd oznacza problem z platformą docelową
/// albo błąd w samym kompilatorze (niepoprawny IR).
pub fn generate(program: &hir::Program, options: &Options) -> Result<Compilation, String> {
    let context = Context::new();
    // Kod zawsze jest relokowalny (PIC): programy systemowe to PIE, a `.elf` można połączyć
    // pod dowolnym adresem (np. jądro w górnej połowie pamięci, 0xffffffff80000000).
    // Możliwości procesora, na którym budujemy, używamy tylko w programach dla tego systemu:
    // `.elf`/`.bin` uruchamia się na innej maszynie (albo w emulatorze).
    let target = Target::new(
        options.target.as_deref(),
        options.optimization,
        options.runtime == Runtime::Hosted,
    )?;

    let mut units = Vec::new();
    {
        let scratch = Llvm::new(&context, "xore.types");
        let types = Types::new(&scratch, program, &target.data_layout);

        for (id, info) in program.modules.iter().enumerate() {
            let has_code = program
                .functions
                .iter()
                .any(|function| function.module == id && function.body.is_some());
            if !has_code || (!info.is_crate && !options.include_libraries) {
                continue;
            }
            let name = info.path.join(".");
            let mut module =
                module::ModuleGen::new(&context, &name, program, &types, options.runtime);
            module.generate_module(id);
            units.push(Unit {
                name,
                llvm: module.llvm,
            });
        }

        if let (true, Some(main)) = (options.with_entry, &program.entry) {
            let entry_modules = match options.runtime {
                Runtime::Hosted => entry::hosted(&context, program, &types, main)?,
                Runtime::Freestanding => {
                    entry::freestanding(&context, program, &types, main, &target)?
                }
            };
            for llvm in entry_modules {
                units.push(Unit {
                    name: "xore.entry".to_string(),
                    llvm,
                });
            }
        }
    }

    for unit in &units {
        target.configure(&unit.llvm);
        if let Err(message) = unit.llvm.verify() {
            return Err(format!(
                "internal compiler error: invalid LLVM IR in `{}`:\n{message}",
                unit.name
            ));
        }
    }
    Ok(Compilation {
        units,
        target,
        optimization: options.optimization,
        context,
    })
}

impl Compilation {
    pub fn target_triple(&self) -> &str {
        &self.target.triple
    }

    /// Zapisuje każdy moduł jako `<katalog>/<moduł>.xrb`.
    pub fn write_units(&self, directory: &Path) -> Result<Vec<PathBuf>, String> {
        std::fs::create_dir_all(directory)
            .map_err(|error| format!("cannot create `{}`: {error}", directory.display()))?;
        let mut written = Vec::new();
        for (index, unit) in self.units.iter().enumerate() {
            // Moduł punktu wejścia może być podzielony na kilka części.
            let duplicates = self.units[..index]
                .iter()
                .filter(|other| other.name == unit.name)
                .count();
            let name = if duplicates == 0 {
                unit.name.clone()
            } else {
                format!("{}.{duplicates}", unit.name)
            };
            let path = directory.join(format!("{name}.xrb"));
            target::write_bitcode(&unit.llvm, &path)?;
            written.push(path);
        }
        Ok(written)
    }

    /// Łączy moduły (i gotowe pliki `.xrb`) w jeden. Dla programu (`executable`) wszystko poza
    /// punktem wejścia staje się wewnętrzne, dzięki czemu optymalizator usuwa nieużywany kod.
    pub fn link(self, prebuilt: &[PathBuf], executable: bool) -> Result<Linked, String> {
        let Compilation {
            units,
            target,
            optimization,
            context,
        } = self;
        let linked = Llvm::new(&context, "xore.linked");
        target.configure(&linked);

        for unit in units {
            target::link_into(&linked, unit.llvm)
                .map_err(|message| format!("{}: {message}", unit.name))?;
        }
        for path in prebuilt {
            let module = target::read_bitcode(&context, path)?;
            target.configure(&module);
            target::link_into(&linked, module)
                .map_err(|message| format!("{}: {message}", path.display()))?;
        }

        if executable {
            for function in linked.functions() {
                let name = linked.value_name(function);
                if !linked.is_declaration(function)
                    && !entry::EXPORTED_SYMBOLS.contains(&name.as_str())
                {
                    linked.set_internal(function);
                }
            }
        }
        linked.verify().map_err(|message| {
            format!("internal compiler error: invalid LLVM IR after linking:\n{message}")
        })?;
        Ok(Linked {
            llvm: linked,
            target,
            optimization,
            _context: context,
        })
    }
}

impl Linked {
    pub fn optimize(&self) -> Result<(), String> {
        self.target.optimize(&self.llvm, self.optimization)
    }

    pub fn write_object(&self, path: &Path) -> Result<(), String> {
        self.target.emit(&self.llvm, path, false)
    }

    pub fn write_assembly(&self, path: &Path) -> Result<(), String> {
        self.target.emit(&self.llvm, path, true)
    }

    pub fn write_bitcode(&self, path: &Path) -> Result<(), String> {
        target::write_bitcode(&self.llvm, path)
    }

    pub fn write_ir(&self, path: &Path) -> Result<(), String> {
        std::fs::write(path, self.llvm.to_ir_text())
            .map_err(|error| format!("cannot write `{}`: {error}", path.display()))
    }

    pub fn target_triple(&self) -> &str {
        &self.target.triple
    }

    pub fn is_windows(&self) -> bool {
        self.target.is_windows()
    }
}
