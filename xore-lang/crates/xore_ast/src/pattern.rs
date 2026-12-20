//! Wzorce: lewa strona `match`, `let`, parametry funkcji i domknięć.

use xore_span::Span;

use crate::{Expr, Ident, Path};

#[derive(Debug, Clone, PartialEq)]
pub struct Pattern {
    pub kind: PatternKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PatternKind {
    /// `_`
    Wildcard,
    /// `x`, `mut x`, `self`. Pojedyncza nazwa zawsze tworzy nową zmienną.
    Binding { name: Ident, mutable: bool },
    /// `0`, `-1`, `"tekst"`, `'c'`, `true`.
    Literal(Box<Expr>),
    /// `1..=9`, `0..10`.
    Range {
        start: Box<Expr>,
        end: Box<Expr>,
        inclusive: bool,
    },
    /// `(a, b)`.
    Tuple(Vec<Pattern>),
    /// `Shape::Circle(r)`, `some(x)`.
    TupleStruct { path: Path, fields: Vec<Pattern> },
    /// `Point { x: px, y, .. }`.
    Struct {
        path: Path,
        fields: Vec<FieldPattern>,
        has_rest: bool,
    },
    /// Ścieżka bez nawiasów, np. `Shape::Empty`.
    Path(Path),
    /// `0 | 1 | 2`.
    Or(Vec<Pattern>),
}

/// Pole we wzorcu struktury: `x: px` albo skrót `x` (gdy `pattern == None`).
#[derive(Debug, Clone, PartialEq)]
pub struct FieldPattern {
    pub name: Ident,
    pub pattern: Option<Pattern>,
}
