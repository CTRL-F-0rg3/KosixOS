//! Główna pętla leksera: białe znaki, komentarze, identyfikatory, dyrektywy i operatory.
//! Literały (liczby, napisy, znaki) są w `literals.rs`.

use xore_diagnostics::{Diagnostic, E0001, E0008, E0009};
use xore_span::{FileId, Span};

use crate::cursor::Cursor;
use crate::token::{Keyword, OPERATORS, Token, TokenKind};

/// Wynik leksowania: tokeny (zawsze zakończone `Eof`) i wszystkie znalezione błędy.
///
/// Lekser nie zatrzymuje się na pierwszym błędzie, tylko pomija błędny fragment
/// i czyta dalej, żeby zgłosić od razu wszystkie problemy w pliku.
pub struct LexOutput {
    pub tokens: Vec<Token>,
    pub errors: Vec<Diagnostic>,
}

/// Zamienia tekst pliku na tokeny.
pub fn tokenize(file: FileId, text: &str) -> LexOutput {
    Lexer::new(file, text, 0).run()
}

/// Jak `tokenize`, ale `text` to fragment pliku zaczynający się w bajcie `offset`
/// (np. wyrażenie z `f"...{x + 1}..."`); zakresy tokenów wskazują miejsca w całym pliku.
pub fn tokenize_at(file: FileId, text: &str, offset: usize) -> LexOutput {
    Lexer::new(file, text, offset).run()
}

pub(crate) struct Lexer<'a> {
    file: FileId,
    /// Gdzie w pliku zaczyna się `text` (0 dla całego pliku).
    offset: usize,
    pub(crate) cursor: Cursor<'a>,
    tokens: Vec<Token>,
    errors: Vec<Diagnostic>,
}

impl<'a> Lexer<'a> {
    fn new(file: FileId, text: &'a str, offset: usize) -> Self {
        Lexer {
            file,
            offset,
            cursor: Cursor::new(text),
            tokens: Vec::new(),
            errors: Vec::new(),
        }
    }

    fn run(mut self) -> LexOutput {
        loop {
            self.skip_whitespace_and_comments();

            let start = self.cursor.pos();
            let Some(c) = self.cursor.peek() else { break };

            if let Some(kind) = self.next_token(c) {
                let span = self.span_from(start);
                self.tokens.push(Token { kind, span });
            }
        }

        let end = self.cursor.pos();
        let end = end + self.offset;
        self.tokens.push(Token {
            kind: TokenKind::Eof,
            span: Span::new(self.file, end, end),
        });

        LexOutput {
            tokens: self.tokens,
            errors: self.errors,
        }
    }

    /// Czyta jeden token zaczynający się od znaku `c`.
    /// Zwraca `None`, jeśli fragment był błędny (błąd jest już zapisany).
    fn next_token(&mut self, c: char) -> Option<TokenKind> {
        match c {
            c if is_identifier_start(c) => Some(self.identifier_or_keyword()),
            '0'..='9' => self.number(),
            '"' => self.string(),
            '\'' => self.char_literal(),
            '#' => self.directive(),
            _ => self.operator(c),
        }
    }

    // ---------- białe znaki i komentarze ----------

    fn skip_whitespace_and_comments(&mut self) {
        loop {
            self.cursor.eat_while(char::is_whitespace);

            if self.cursor.rest().starts_with("//") {
                self.cursor.eat_while(|c| c != '\n');
            } else if self.cursor.rest().starts_with("/*") {
                self.block_comment();
            } else {
                break;
            }
        }
    }

    /// Komentarz `/* ... */`. Może być zagnieżdżony: `/* a /* b */ c */`.
    fn block_comment(&mut self) {
        let start = self.cursor.pos();
        let mut depth = 0;

        loop {
            if self.cursor.eat_str("/*") {
                depth += 1;
            } else if self.cursor.eat_str("*/") {
                depth -= 1;
                if depth == 0 {
                    return;
                }
            } else if self.cursor.bump().is_none() {
                let opening = self.span_at(start, start + 2);
                self.report(
                    Diagnostic::error(&E0008, opening)
                        .label("this comment is never closed")
                        .help("add `*/` where the comment should end"),
                );
                return;
            }
        }
    }

    // ---------- nazwy, słowa kluczowe, dyrektywy ----------

    fn identifier_or_keyword(&mut self) -> TokenKind {
        let start = self.cursor.pos();
        self.cursor.eat_while(is_identifier_continue);
        let text = self.cursor.slice_from(start);

        if text == "_" {
            return TokenKind::Underscore;
        }
        // `f"..."` — napis z wartościami w `{...}`.
        if text == "f" && self.cursor.peek() == Some('"') {
            return self
                .format_string()
                .unwrap_or(TokenKind::Ident(String::from("f")));
        }
        match Keyword::lookup(text) {
            Some(keyword) => TokenKind::Keyword(keyword),
            None => TokenKind::Ident(text.to_string()),
        }
    }

    /// Dyrektywa `#nazwa`, np. `#included`. Jej znaczenie sprawdza dopiero parser.
    fn directive(&mut self) -> Option<TokenKind> {
        let start = self.cursor.pos();
        self.cursor.bump(); // `#`

        if !self.cursor.peek().is_some_and(is_identifier_start) {
            let hash = self.span_from(start);
            self.report(
                Diagnostic::error(&E0009, hash)
                    .label("expected a directive name right after `#`")
                    .suggestion("for example:", "#included <\"file.xrh\">;"),
            );
            return None;
        }

        let name_start = self.cursor.pos();
        self.cursor.eat_while(is_identifier_continue);
        Some(TokenKind::Directive(
            self.cursor.slice_from(name_start).to_string(),
        ))
    }

    // ---------- operatory i interpunkcja ----------

    fn operator(&mut self, c: char) -> Option<TokenKind> {
        for (symbol, kind) in OPERATORS {
            if self.cursor.eat_str(symbol) {
                return Some(kind.clone());
            }
        }

        let start = self.cursor.pos();
        self.cursor.bump();
        let span = self.span_from(start);
        self.report(Diagnostic::error(&E0001, span).label(format!("`{c}` is not valid here")));
        None
    }

    // ---------- pomocnicze ----------

    /// Zakres od `start` do bieżącej pozycji kursora.
    pub(crate) fn span_from(&self, start: usize) -> Span {
        Span::new(
            self.file,
            self.offset + start,
            self.offset + self.cursor.pos(),
        )
    }

    /// Zakres dokładnie od `start` do `end`.
    pub(crate) fn span_at(&self, start: usize, end: usize) -> Span {
        Span::new(self.file, self.offset + start, self.offset + end)
    }

    /// Zapisuje błąd. Lekser czyta dalej, żeby znaleźć kolejne.
    pub(crate) fn report(&mut self, diagnostic: Diagnostic) {
        self.errors.push(diagnostic);
    }
}

/// Czy znak może zaczynać nazwę? Litery (także polskie) i `_`.
pub(crate) fn is_identifier_start(c: char) -> bool {
    c == '_' || c.is_alphabetic()
}

/// Czy znak może wystąpić dalej w nazwie? Litery, cyfry i `_`.
pub(crate) fn is_identifier_continue(c: char) -> bool {
    c == '_' || c.is_alphanumeric()
}
