//! Napisy `f"..."`: tekst z wartościami w `{...}`.
//!
//! Lekser oddaje cały tekst między cudzysłowami bez zmian. Tu dzielimy go na kawałki:
//! zwykły tekst (z rozwiniętymi sekwencjami ucieczki) i wyrażenia z `{...}`, które czytamy
//! osobnym lekserem i parserem — z zakresami wskazującymi właściwe miejsca w pliku.
//!
//! `f"x = {x}, suma = {a + b}"`  →  `Text("x = ")`, `Value(x)`, `Text(", suma = ")`, `Value(a + b)`
//! `\{` i `\}` to zwykłe nawiasy w tekście.

use xore_ast::{Expr, ExprKind, FormatPart};
use xore_diagnostics::{Diagnostic, E0107};
use xore_lexer::TokenKind;
use xore_span::Span;

use crate::parser::{ParseResult, Parser};

impl Parser {
    pub(crate) fn parse_format_string(&mut self) -> ParseResult<Expr> {
        let TokenKind::FormatStr(raw) = self.kind().clone() else {
            return Err(self.unexpected("an `f\"...\"` string"));
        };
        let span = self.bump().span;
        // Tekst zaczyna się za `f"`.
        let content_start = span.start as usize + 2;

        let mut parts = Vec::new();
        let mut text = String::new();
        let mut chars = raw.char_indices().peekable();
        while let Some((position, c)) = chars.next() {
            match c {
                '\\' => {
                    if let Some(decoded) = unescape(&mut chars) {
                        text.push(decoded);
                    }
                }
                '{' => {
                    let Some(end) = closing_brace(&raw, position) else {
                        let at = Span::new(
                            span.file,
                            content_start + position,
                            content_start + position + 1,
                        );
                        let error = Diagnostic::error(&E0107, at)
                            .label("this `{` is never closed")
                            .help("close the value with `}`, or write `\\{` for the brace itself");
                        self.report(error);
                        break;
                    };
                    let value_start = content_start + position + 1;
                    // Błędna wartość nie dzieli tekstu: tekst przed nią i za nią to jeden kawałek.
                    if let Some(value) =
                        self.parse_format_value(&raw[position + 1..end], value_start, span)
                    {
                        if !text.is_empty() {
                            parts.push(FormatPart::Text(std::mem::take(&mut text)));
                        }
                        parts.push(FormatPart::Value(value));
                    }
                    while chars.peek().is_some_and(|&(next, _)| next <= end) {
                        chars.next();
                    }
                }
                '}' => {
                    let at = Span::new(
                        span.file,
                        content_start + position,
                        content_start + position + 1,
                    );
                    let error = Diagnostic::error(&E0107, at)
                        .label("this `}` has no matching `{`")
                        .suggestion("write the brace itself with a backslash:", "\\}");
                    self.report(error);
                }
                other => text.push(other),
            }
        }
        if !text.is_empty() {
            parts.push(FormatPart::Text(text));
        }
        Ok(Expr {
            kind: ExprKind::Format(parts),
            span,
        })
    }

    /// Wyrażenie z `{...}`. `offset` — gdzie w pliku zaczyna się jego tekst.
    fn parse_format_value(
        &mut self,
        source: &str,
        offset: usize,
        string_span: Span,
    ) -> Option<Expr> {
        if source.trim().is_empty() {
            let at = Span::new(string_span.file, offset - 1, offset + source.len() + 1);
            let error = Diagnostic::error(&E0107, at)
                .label("expected a value inside `{}`")
                .help("write the braces themselves as `\\{\\}`");
            self.report(error);
            return None;
        }
        let lexed = xore_lexer::tokenize_at(string_span.file, source, offset);
        self.errors.extend(lexed.errors);
        let mut inner = Parser::new(lexed.tokens);
        let value = inner.parse_expr().ok();
        if value.is_some() && !matches!(inner.kind(), TokenKind::Eof) {
            inner.unexpected("`}` after the value");
        }
        self.errors.append(&mut inner.errors);
        value
    }
}

/// Indeks `}` zamykającego `{` z pozycji `open` (z uwzględnieniem zagnieżdżonych nawiasów).
fn closing_brace(raw: &str, open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (position, c) in raw[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(open + position);
                }
            }
            _ => {}
        }
    }
    None
}

/// Sekwencja ucieczki po `\`. Błędne sekwencje zgłosił już lekser — tu je pomijamy.
fn unescape(chars: &mut std::iter::Peekable<std::str::CharIndices<'_>>) -> Option<char> {
    let (_, c) = chars.next()?;
    let decoded = match c {
        'n' => '\n',
        't' => '\t',
        'r' => '\r',
        '0' => '\0',
        '\\' => '\\',
        '"' => '"',
        '\'' => '\'',
        '{' => '{',
        '}' => '}',
        'u' => {
            if chars.peek().map(|&(_, c)| c) != Some('{') {
                return None;
            }
            chars.next();
            let mut digits = String::new();
            while let Some(&(_, c)) = chars.peek() {
                if !c.is_ascii_hexdigit() {
                    break;
                }
                digits.push(c);
                chars.next();
            }
            if chars.peek().map(|&(_, c)| c) != Some('}') {
                return None;
            }
            chars.next();
            return u32::from_str_radix(&digits, 16)
                .ok()
                .and_then(char::from_u32);
        }
        _ => return None,
    };
    Some(decoded)
}
