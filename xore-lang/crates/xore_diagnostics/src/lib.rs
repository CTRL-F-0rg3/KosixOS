//! Diagnostyki: kody błędów, komunikaty i ich wyświetlanie.
//!
//! Jak dodać nowy błąd:
//! 1. Dopisz wpis w `codes.rs`: kod, tytuł i wyjaśnienie dla `xore explain`.
//! 2. Zgłoś go w kompilatorze:
//!    `Diagnostic::error(&E0101, span).label("expected `;` here").help("...")`
//!
//! Nagłówek `error[E0101]: missing semicolon`, linie kodu wokół błędu
//! i odnośnik `= docs: run xore explain E0101` powstają automatycznie.

mod codes;
mod diagnostic;
mod explain;
mod highlight;
mod render;
mod style;
mod text;

pub use codes::*;
pub use diagnostic::{Diagnostic, Help, Label};
pub use highlight::{Highlight, Highlighter};
pub use render::Renderer;
