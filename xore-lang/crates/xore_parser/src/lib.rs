//! Parser języka xore: zamienia tokeny z leksera na drzewo składni (AST).
//!
//! ```
//! use xore_span::FileId;
//!
//! let output = xore_parser::parse_source(FileId(0), "fn square(n : i32) -> i32 = n * n;");
//! assert!(output.errors.is_empty());
//! assert_eq!(output.module.items.len(), 1);
//! ```
//!
//! Budowa (każdy plik dokłada metody do `Parser`):
//! - `parser.rs`      — rdzeń: poruszanie się po tokenach, błędy, odzyskiwanie po błędzie
//! - `items.rs`       — plik, `use`, `#included`, struktury, enumy, traity, `impl`
//! - `functions.rs`   — funkcje: parametry, guardy, `where`, kontrakty, klauzule
//! - `statements.rs`  — bloki i instrukcje
//! - `expressions.rs` — wyrażenia i priorytety operatorów
//! - `format.rs`      — napisy `f"..."`
//! - `patterns.rs`    — wzorce
//! - `types.rs`       — typy i parametry generyczne
//!
//! Parser nie zatrzymuje się na pierwszym błędzie: zgłasza go, pomija resztę
//! zepsutej instrukcji i czyta dalej.

mod expressions;
mod format;
mod functions;
mod items;
mod parser;
mod patterns;
mod statements;
mod types;

use xore_ast::Module;
use xore_diagnostics::Diagnostic;
use xore_lexer::Token;
use xore_span::FileId;

pub struct ParseOutput {
    pub module: Module,
    pub errors: Vec<Diagnostic>,
}

/// Parsuje tokeny jednego pliku. Ostatnim tokenem musi być `Eof` (tak zwraca lekser).
pub fn parse(tokens: Vec<Token>) -> ParseOutput {
    let mut parser = parser::Parser::new(tokens);
    let module = parser.parse_module();
    ParseOutput {
        module,
        errors: parser.errors,
    }
}

/// Lekser i parser naraz. Błędy obu etapów trafiają do `errors`.
pub fn parse_source(file: FileId, text: &str) -> ParseOutput {
    let lexed = xore_lexer::tokenize(file, text);
    let mut output = parse(lexed.tokens);
    let mut errors = lexed.errors;
    errors.append(&mut output.errors);
    output.errors = errors;
    output
}
