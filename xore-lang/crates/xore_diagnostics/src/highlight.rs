//! Kolorowanie składni w liniach kodu pokazywanych przy błędach.
//!
//! Sam moduł diagnostyk nie zna składni xore. Kolorowanie dostarcza lekser
//! (`xore_lexer::SyntaxHighlighter`) przez ten trait.

use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Highlight {
    Keyword,
    Type,
    String,
    Number,
    Comment,
}

pub trait Highlighter {
    /// Fragmenty linii do pokolorowania: zakresy w bajtach, posortowane i rozłączne.
    fn highlight(&self, line: &str) -> Vec<(Range<usize>, Highlight)>;
}
