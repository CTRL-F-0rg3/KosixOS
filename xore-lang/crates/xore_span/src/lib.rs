//! Pozycje w kodzie źródłowym i pliki źródłowe.

mod source;

pub use source::{LineCol, SourceFile, SourceMap};

/// Identyfikator pliku źródłowego (indeks w `SourceMap`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FileId(pub u32);

/// Fragment pliku: bajty od `start` (włącznie) do `end` (wyłącznie).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Span {
    pub file: FileId,
    pub start: u32,
    pub end: u32,
}

impl Span {
    pub fn new(file: FileId, start: usize, end: usize) -> Self {
        Span {
            file,
            start: start as u32,
            end: end as u32,
        }
    }

    /// Zakres obejmujący oba fragmenty (od początku `self` do końca `other`).
    pub fn to(self, other: Span) -> Span {
        Span {
            file: self.file,
            start: self.start,
            end: other.end.max(self.end),
        }
    }

    /// Pusty zakres tuż za końcem tego fragmentu (np. „tu brakuje `;`”).
    pub fn after(self) -> Span {
        Span {
            file: self.file,
            start: self.end,
            end: self.end,
        }
    }

    pub fn len(self) -> u32 {
        self.end - self.start
    }

    pub fn is_empty(self) -> bool {
        self.start == self.end
    }
}
