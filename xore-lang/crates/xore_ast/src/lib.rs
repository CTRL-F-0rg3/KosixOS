//! Drzewo składni (AST) języka xore: wynik parsera, wejście dla analizy semantycznej.
//!
//! - `item.rs`    — elementy pliku: funkcje, struktury, `use`, `#included`...
//! - `expr.rs`    — wyrażenia, bloki i instrukcje
//! - `pattern.rs` — wzorce (`match`, `let`, parametry)
//! - `ty.rs`      — typy
//! - `print.rs`   — zwarty zapis tekstowy (do testów i debugowania), np. `(+ 1 (* 2 3))`

mod expr;
mod item;
mod pattern;
mod print;

pub use print::{dump_module, escape};
mod ty;

pub use expr::*;
pub use item::*;
pub use pattern::*;
pub use ty::*;

use xore_span::Span;

/// Nazwa wraz z miejscem w kodzie.
#[derive(Debug, Clone, PartialEq)]
pub struct Ident {
    pub name: String,
    pub span: Span,
}

/// Ścieżka `a::b::c`. Każdy segment może mieć argumenty generyczne: `Map<str, i32>`.
#[derive(Debug, Clone, PartialEq)]
pub struct Path {
    pub segments: Vec<PathSegment>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PathSegment {
    pub ident: Ident,
    pub generics: Vec<Type>,
}

impl Path {
    /// Czy to pojedyncza nazwa bez `::` i bez generyków, np. `x`?
    pub fn as_single_name(&self) -> Option<&Ident> {
        match self.segments.as_slice() {
            [segment] if segment.generics.is_empty() => Some(&segment.ident),
            _ => None,
        }
    }
}
