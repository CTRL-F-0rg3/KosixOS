//! Lekser języka Xore: zamienia tekst źródłowy (`.xro`, `.xore`, `.xrh`) na listę tokenów.
//!
//! ```
//! use xore_lexer::{tokenize, TokenKind};
//! use xore_span::FileId;
//!
//! let output = tokenize(FileId(0), "let x : i32 = 1;");
//! assert!(output.errors.is_empty());
//! assert_eq!(output.tokens.last().unwrap().kind, TokenKind::Eof);
//! ```
//!
//! Budowa:
//! - `token.rs`    — rodzaje tokenów, słowa kluczowe i tabela operatorów,
//! - `cursor.rs`   — czytanie tekstu znak po znaku,
//! - `lexer.rs`    — główna pętla, komentarze, identyfikatory, operatory,
//! - `literals.rs` — liczby, napisy i znaki,
//! - `highlight.rs` — kolorowanie składni w komunikatach o błędach.

mod cursor;
mod highlight;
mod lexer;
mod literals;
mod token;

pub use highlight::SyntaxHighlighter;
pub use lexer::{LexOutput, tokenize, tokenize_at};
pub use token::{Keyword, Token, TokenKind, dump};
