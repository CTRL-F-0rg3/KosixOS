//! Typy.

use xore_span::Span;

use crate::{Expr, Path};

#[derive(Debug, Clone, PartialEq)]
pub struct Type {
    pub kind: TypeKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypeKind {
    /// Typ nazwany: `i32`, `str`, `Map<str, i32>`, `crate::models::User`, `Self`.
    Path(Path),
    /// `[T; N]` — tablica o stałym rozmiarze, albo `[T]` — tablica dynamiczna (`size == None`).
    Array {
        element: Box<Type>,
        size: Option<Box<Expr>>,
    },
    /// `(A, B, C)`.
    Tuple(Vec<Type>),
    /// `fn(A, B) -> C`.
    Function {
        parameters: Vec<Type>,
        returns: Box<Type>,
    },
    /// `T?` — wartość albo `none`.
    Optional(Box<Type>),
}
