//! Literały: liczby całkowite i zmiennoprzecinkowe, napisy i znaki.

use xore_diagnostics::{Diagnostic, E0002, E0003, E0004, E0005, E0006, E0007};

use crate::lexer::{Lexer, is_identifier_continue, is_identifier_start};
use crate::token::TokenKind;

/// Lista poprawnych sekwencji ucieczki, pokazywana w podpowiedziach.
const VALID_ESCAPES: &str = r#"\n \t \r \0 \\ \" \' \{ \} \u{...}"#;

impl Lexer<'_> {
    // ---------- liczby ----------

    /// Liczba: `123`, `1_000`, `0xFF`, `0b1010`, `0o17`, `3.14`, `1.5e3`, `2E-4`.
    pub(crate) fn number(&mut self) -> Option<TokenKind> {
        let start = self.cursor.pos();

        if let Some(radix) = self.radix_prefix() {
            return self.integer_with_radix(start, radix);
        }

        self.eat_decimal_digits();
        let mut is_float = false;

        // Część ułamkowa liczy się tylko wtedy, gdy po kropce stoi cyfra.
        // Dzięki temu `0..10` to zakres, a `300.try_as<u8>()` to wywołanie metody.
        if self.cursor.peek() == Some('.') && is_digit(self.cursor.peek_nth(1)) {
            self.cursor.bump(); // `.`
            self.eat_decimal_digits();
            is_float = true;
        }

        if self.exponent_follows() {
            self.cursor.bump(); // `e` albo `E`
            if !self.cursor.eat('+') {
                self.cursor.eat('-');
            }
            self.eat_decimal_digits();
            is_float = true;
        }

        if self.cursor.peek().is_some_and(is_identifier_start) {
            return self.invalid_number_suffix(start);
        }

        let text = self.cursor.slice_from(start).replace('_', "");

        if is_float {
            let value = text
                .parse::<f64>()
                .expect("tekst liczby został sprawdzony powyżej");
            return Some(TokenKind::Float(value));
        }
        match text.parse::<u128>() {
            Ok(value) => Some(TokenKind::Int(value)),
            Err(_) => self.number_too_large(start),
        }
    }

    /// Rozpoznaje przedrostek `0x`, `0b` albo `0o` i zwraca podstawę systemu liczbowego.
    fn radix_prefix(&mut self) -> Option<u32> {
        if self.cursor.peek() != Some('0') {
            return None;
        }
        let radix = match self.cursor.peek_nth(1)? {
            'x' => 16,
            'b' => 2,
            'o' => 8,
            _ => return None,
        };
        self.cursor.bump(); // `0`
        self.cursor.bump(); // `x`, `b` albo `o`
        Some(radix)
    }

    /// Cyfry po przedrostku, np. `FF` w `0xFF`.
    fn integer_with_radix(&mut self, start: usize, radix: u32) -> Option<TokenKind> {
        // Czytamy wszystkie znaki alfanumeryczne, żeby np. `0b102` zgłosić jako jeden błąd.
        let digits_start = self.cursor.pos();
        self.cursor
            .eat_while(|c| c.is_ascii_alphanumeric() || c == '_');
        let digits = self.cursor.slice_from(digits_start).replace('_', "");
        let prefix = self
            .cursor
            .slice_from(start)
            .get(..2)
            .unwrap_or("0x")
            .to_string();

        if digits.is_empty() {
            let span = self.span_from(start);
            let example = match radix {
                16 => "0xFF",
                2 => "0b1010",
                _ => "0o17",
            };
            self.report(
                Diagnostic::error(&E0006, span)
                    .label(format!("expected digits after `{prefix}`"))
                    .suggestion("for example:", example),
            );
            return None;
        }
        if let Some(bad) = digits.chars().find(|c| !c.is_digit(radix)) {
            let span = self.span_from(start);
            self.report(
                Diagnostic::error(&E0006, span)
                    .label(format!("`{bad}` is not a valid digit in base {radix}"))
                    .note(format!("numbers starting with `{prefix}` use base {radix}")),
            );
            return None;
        }
        match u128::from_str_radix(&digits, radix) {
            Ok(value) => Some(TokenKind::Int(value)),
            Err(_) => self.number_too_large(start),
        }
    }

    fn eat_decimal_digits(&mut self) {
        self.cursor.eat_while(|c| c.is_ascii_digit() || c == '_');
    }

    /// Czy dalej jest wykładnik, np. `e3`, `E-5`, `e+10`?
    fn exponent_follows(&self) -> bool {
        let starts_with_e = matches!(self.cursor.peek(), Some('e' | 'E'));
        let has_digit = is_digit(self.cursor.peek_nth(1))
            || (matches!(self.cursor.peek_nth(1), Some('+' | '-'))
                && is_digit(self.cursor.peek_nth(2)));
        starts_with_e && has_digit
    }

    /// Litery doklejone do liczby, np. `10u8` albo `123abc`.
    fn invalid_number_suffix(&mut self, start: usize) -> Option<TokenKind> {
        let number = self.cursor.slice_from(start).to_string();
        let suffix_start = self.cursor.pos();
        self.cursor.eat_while(is_identifier_continue);
        let suffix = self.cursor.slice_from(suffix_start).to_string();

        let span = self.span_from(start);
        self.report(
            Diagnostic::error(&E0006, span)
                .label(format!("unexpected `{suffix}` after the number"))
                .note("xore has no number suffixes: the type comes from the annotation")
                .suggestion(
                    "write the type explicitly:",
                    format!("let x : {suffix} = {number};"),
                ),
        );
        None
    }

    fn number_too_large(&mut self, start: usize) -> Option<TokenKind> {
        let span = self.span_from(start);
        self.report(
            Diagnostic::error(&E0007, span)
                .label("this number does not fit in 128 bits")
                .note("the largest integer literal is 340282366920938463463374607431768211455"),
        );
        None
    }

    // ---------- napisy i znaki ----------

    /// Napis `"..."`. Może zajmować kilka linii.
    pub(crate) fn string(&mut self) -> Option<TokenKind> {
        let start = self.cursor.pos();
        self.cursor.bump(); // otwierający `"`
        let mut value = String::new();

        loop {
            match self.cursor.bump() {
                Some('"') => break,
                Some('\\') => {
                    // Przy błędnej sekwencji błąd jest już zapisany; czytamy napis dalej.
                    if let Some(c) = self.escape_sequence() {
                        value.push(c);
                    }
                }
                Some(c) => value.push(c),
                None => {
                    let opening = self.span_at(start, start + 1);
                    self.report(
                        Diagnostic::error(&E0002, opening)
                            .label("this string is never closed")
                            .help("add a closing `\"` where the string should end"),
                    );
                    return None;
                }
            }
        }
        Some(TokenKind::Str(value))
    }

    /// Napis `f"..."` (wywoływana, gdy kursor stoi na `"` po `f`). Token trzyma tekst między
    /// cudzysłowami bez zmian — `{...}` i sekwencje ucieczki rozdziela dopiero parser.
    /// Sekwencje sprawdzamy tu, tak jak w zwykłym napisie.
    pub(crate) fn format_string(&mut self) -> Option<TokenKind> {
        let start = self.cursor.pos() - 1; // razem z `f`
        self.cursor.bump(); // otwierający `"`
        let content_start = self.cursor.pos();

        loop {
            match self.cursor.bump() {
                Some('"') => {
                    let with_quote = self.cursor.slice_from(content_start);
                    let content = &with_quote[..with_quote.len() - 1];
                    return Some(TokenKind::FormatStr(content.to_string()));
                }
                Some('\\') => {
                    self.escape_sequence();
                }
                Some(_) => {}
                None => {
                    let opening = self.span_at(start, start + 2);
                    self.report(
                        Diagnostic::error(&E0002, opening)
                            .label("this string is never closed")
                            .help("add a closing `\"` where the string should end"),
                    );
                    return None;
                }
            }
        }
    }

    /// Znak `'x'`, np. `'a'`, `'\n'`, `'ż'`.
    pub(crate) fn char_literal(&mut self) -> Option<TokenKind> {
        let start = self.cursor.pos();
        self.cursor.bump(); // otwierający `'`

        let value = match self.cursor.bump() {
            Some('\'') => {
                let span = self.span_from(start);
                self.report(
                    Diagnostic::error(&E0004, span)
                        .label("empty character literal")
                        .help("a character literal holds exactly one character, e.g. `'a'`"),
                );
                return None;
            }
            Some('\n') | None => return self.unterminated_char(start),
            Some('\\') => self.escape_sequence(),
            Some(c) => Some(c),
        };

        if !self.cursor.eat('\'') {
            // Np. `'ab'`: przewijamy do zamykającego apostrofu w tej samej linii.
            let content_start = start + 1;
            self.cursor.eat_while(|c| c != '\'' && c != '\n');
            if !self.cursor.eat('\'') {
                return self.unterminated_char(start);
            }
            let content = self
                .cursor
                .slice_from(content_start)
                .trim_end_matches('\'')
                .to_string();
            let span = self.span_from(start);
            self.report(
                Diagnostic::error(&E0004, span)
                    .label("a character literal holds exactly one character")
                    .suggestion("for text, use a string:", format!("\"{content}\"")),
            );
            return None;
        }

        value.map(TokenKind::Char)
    }

    fn unterminated_char(&mut self, start: usize) -> Option<TokenKind> {
        let opening = self.span_at(start, start + 1);
        self.report(
            Diagnostic::error(&E0003, opening)
                .label("this character literal is never closed")
                .help("add a closing `'` after the character"),
        );
        None
    }

    /// Sekwencja ucieczki (wywoływana zaraz po `\`):
    /// `\n` `\t` `\r` `\0` `\\` `\"` `\'` `\{` `\}` `\u{1F600}`.
    fn escape_sequence(&mut self) -> Option<char> {
        let start = self.cursor.pos() - 1; // razem z `\`

        let c = match self.cursor.bump() {
            Some('n') => '\n',
            Some('t') => '\t',
            Some('r') => '\r',
            Some('0') => '\0',
            Some('\\') => '\\',
            Some('"') => '"',
            Some('\'') => '\'',
            Some('{') => '{',
            Some('}') => '}',
            Some('u') => return self.unicode_escape(start),
            Some(other) => {
                let span = self.span_from(start);
                self.report(
                    Diagnostic::error(&E0005, span)
                        .label(format!("unknown escape sequence `\\{other}`"))
                        .note(format!("valid escapes: {VALID_ESCAPES}"))
                        .suggestion(
                            "for a literal backslash, double it:",
                            format!("\\\\{other}"),
                        ),
                );
                return None;
            }
            None => {
                let span = self.span_from(start);
                self.report(Diagnostic::error(&E0005, span).label("unfinished escape sequence"));
                return None;
            }
        };
        Some(c)
    }

    /// `\u{XXXX}`: znak Unicode podany szesnastkowo (wywoływana po `\u`).
    fn unicode_escape(&mut self, start: usize) -> Option<char> {
        if !self.cursor.eat('{') {
            let span = self.span_from(start);
            self.report(
                Diagnostic::error(&E0005, span)
                    .label("expected `{` after `\\u`")
                    .suggestion("write the code point in braces:", "\\u{1F600}"),
            );
            return None;
        }

        let digits_start = self.cursor.pos();
        self.cursor.eat_while(|c| c.is_ascii_hexdigit());
        let digits = self.cursor.slice_from(digits_start).to_string();

        if !self.cursor.eat('}') {
            let span = self.span_from(start);
            self.report(
                Diagnostic::error(&E0005, span)
                    .label("expected `}` to close `\\u{...}`")
                    .note("the code point must be hexadecimal, e.g. `\\u{1F600}`"),
            );
            return None;
        }

        let character = u32::from_str_radix(&digits, 16)
            .ok()
            .and_then(char::from_u32);
        if character.is_none() {
            let span = self.span_from(start);
            self.report(
                Diagnostic::error(&E0005, span)
                    .label(format!("`{digits}` is not a valid Unicode code point"))
                    .note("code points go from 0 to 10FFFF, without D800-DFFF"),
            );
        }
        character
    }
}

fn is_digit(c: Option<char>) -> bool {
    c.is_some_and(|c| c.is_ascii_digit())
}
