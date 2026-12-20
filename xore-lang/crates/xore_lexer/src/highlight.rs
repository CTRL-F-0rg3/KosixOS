//! Kolorowanie składni dla linii kodu pokazywanych przy błędach i w `xore explain`.

use std::ops::Range;

use xore_diagnostics::{Highlight, Highlighter};
use xore_span::FileId;

use crate::lexer::tokenize;
use crate::token::{Keyword, TokenKind};

/// Typy wbudowane, kolorowane tak samo jak typy pisane wielką literą.
const BUILTIN_TYPES: &[&str] = &[
    "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64", "u128", "usize", "f32",
    "f64", "bool", "char", "str", "unit",
];

pub struct SyntaxHighlighter;

impl Highlighter for SyntaxHighlighter {
    fn highlight(&self, line: &str) -> Vec<(Range<usize>, Highlight)> {
        // Linia jest czytana osobno, więc błędy leksera (np. napis kończący się
        // w następnej linii) ignorujemy — to tylko kolorowanie.
        let tokens = tokenize(FileId(0), line).tokens;
        let mut regions = Vec::new();
        let mut previous_end = 0;

        for token in &tokens {
            let range = token.span.start as usize..token.span.end as usize;

            // Komentarze nie są tokenami: szukamy ich w przerwach między tokenami.
            if let Some(comment) = find_comment(line, previous_end..range.start) {
                regions.push((comment, Highlight::Comment));
            }
            if let Some(kind) = classify(&token.kind) {
                regions.push((range.clone(), kind));
            }
            previous_end = range.end;
        }
        regions
    }
}

fn classify(kind: &TokenKind) -> Option<Highlight> {
    match kind {
        TokenKind::Keyword(Keyword::SelfType) => Some(Highlight::Type),
        TokenKind::Keyword(Keyword::True | Keyword::False) => Some(Highlight::Number),
        TokenKind::Keyword(_) | TokenKind::Directive(_) => Some(Highlight::Keyword),
        TokenKind::Str(_) | TokenKind::Char(_) => Some(Highlight::String),
        TokenKind::Int(_) | TokenKind::Float(_) => Some(Highlight::Number),
        TokenKind::Ident(name) if is_type_name(name) => Some(Highlight::Type),
        _ => None,
    }
}

fn is_type_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_uppercase()) || BUILTIN_TYPES.contains(&name)
}

/// Komentarz w przerwie między tokenami: od `//` albo `/*` do końca przerwy.
fn find_comment(line: &str, gap: Range<usize>) -> Option<Range<usize>> {
    let text = &line[gap.clone()];
    let offset = [text.find("//"), text.find("/*")]
        .into_iter()
        .flatten()
        .min()?;
    Some(gap.start + offset..gap.end)
}
