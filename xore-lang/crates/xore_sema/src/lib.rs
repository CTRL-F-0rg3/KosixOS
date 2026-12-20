//! Analiza semantyczna: sprawdza, czy program ma sens, i zamienia AST na typowany HIR.
//!
//! Etapy (`collect.rs`):
//! 1. moduły — każdy wczytany plik dostaje swój zakres nazw,
//! 2. elementy — funkcje, struktury, stałe, aliasy typów trafiają do zakresów,
//! 3. importy — `use` i `#included` dodają nazwy z innych modułów,
//! 4. sygnatury — typy pól, parametrów i wyników; metody z `impl`,
//! 5. ciała funkcji — sprawdzanie typów i budowa HIR (`check/`), potem własność (`ownership.rs`),
//! 6. `main` i funkcje specjalne biblioteki `std`.
//!
//! - `types.rs`    — typy
//! - `hir.rs`      — wynik analizy
//! - `analyzer.rs` — wspólne tablice i rozwiązywanie nazw oraz typów
//! - `check/`      — sprawdzanie ciał funkcji
//! - `ownership.rs` — przeniesienia wartości z listami `[T]` (po sprawdzeniu typów)

mod analyzer;
mod check;
mod collect;
pub mod hir;
mod ownership;
pub mod types;

use xore_diagnostics::Diagnostic;
use xore_loader::Program;

pub use analyzer::{type_name, type_name_with_enums};

pub struct AnalyzeOptions {
    /// Program musi mieć `main` (wyłączone przy budowaniu biblioteki).
    pub require_main: bool,
    /// Czy dostępna jest biblioteka `std` (nie ma jej w plikach `.elf`/`.bin` bez systemu).
    pub std_available: bool,
}

/// Analizuje cały program. Gdy lista błędów jest pusta, HIR można przekazać do generatora kodu.
pub fn analyze(program: &Program, options: &AnalyzeOptions) -> (hir::Program, Vec<Diagnostic>) {
    let mut analyzer = analyzer::Analyzer::new(program, options);
    analyzer.run();
    analyzer.finish()
}
