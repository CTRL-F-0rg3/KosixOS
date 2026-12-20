//! Rdzeń parsera: poruszanie się po tokenach, zgłaszanie błędów i odzyskiwanie po błędzie.

use xore_ast::Ident;
use xore_diagnostics::{Diagnostic, E0100, E0101, E0105};
use xore_lexer::{Keyword, Token, TokenKind};
use xore_span::Span;

/// Znacznik „błąd został już zgłoszony”. Funkcja parsująca zwraca go, żeby przerwać
/// bieżącą konstrukcję; wywołujący decyduje, gdzie wznowić czytanie.
#[derive(Debug)]
pub(crate) struct Reported;

pub(crate) type ParseResult<T> = Result<T, Reported>;

pub(crate) struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    pub(crate) errors: Vec<Diagnostic>,
    /// Czy w bieżącym wyrażeniu wolno użyć literału struktury `Nazwa { ... }`.
    /// Wyłączone w warunkach `if`/`while`/`match`/`for`, bo tam `{` zaczyna blok:
    /// `if x == y { ... }` to nie jest struktura `y`.
    pub(crate) struct_literals_allowed: bool,
    /// Tokeny zmienione przy rozbijaniu `>>` na `>` `>` (do cofnięcia w `try_parse`).
    split_tokens: Vec<(usize, Token)>,
}

impl Parser {
    pub fn new(tokens: Vec<Token>) -> Self {
        assert!(
            matches!(
                tokens.last(),
                Some(Token {
                    kind: TokenKind::Eof,
                    ..
                })
            ),
            "lista tokenów musi kończyć się Eof"
        );
        Parser {
            tokens,
            pos: 0,
            errors: Vec::new(),
            struct_literals_allowed: true,
            split_tokens: Vec::new(),
        }
    }

    // ---------- podglądanie ----------

    /// Bieżący token.
    pub fn peek(&self) -> &Token {
        &self.tokens[self.pos]
    }

    /// Rodzaj bieżącego tokenu.
    pub fn kind(&self) -> &TokenKind {
        &self.peek().kind
    }

    /// Rodzaj tokenu `n` pozycji dalej (`nth_kind(0) == kind()`).
    pub fn nth_kind(&self, n: usize) -> &TokenKind {
        let index = (self.pos + n).min(self.tokens.len() - 1);
        &self.tokens[index].kind
    }

    pub fn at(&self, kind: &TokenKind) -> bool {
        self.kind() == kind
    }

    pub fn at_keyword(&self, keyword: Keyword) -> bool {
        self.kind() == &TokenKind::Keyword(keyword)
    }

    pub fn at_eof(&self) -> bool {
        self.at(&TokenKind::Eof)
    }

    /// Miejsce bieżącego tokenu.
    pub fn span(&self) -> Span {
        self.peek().span
    }

    /// Miejsce ostatnio pobranego tokenu.
    pub fn previous_span(&self) -> Span {
        self.tokens[self.pos.saturating_sub(1)].span
    }

    /// Zakres od `start` do końca ostatnio pobranego tokenu.
    pub fn span_since(&self, start: Span) -> Span {
        start.to(self.previous_span())
    }

    // ---------- pobieranie ----------

    /// Pobiera bieżący token i przechodzi do następnego (na `Eof` stoi w miejscu).
    pub fn bump(&mut self) -> Token {
        let token = self.peek().clone();
        if !self.at_eof() {
            self.pos += 1;
        }
        token
    }

    /// Jeśli bieżący token to `kind`, pobiera go i zwraca `true`.
    pub fn eat(&mut self, kind: &TokenKind) -> bool {
        let found = self.at(kind);
        if found {
            self.bump();
        }
        found
    }

    pub fn eat_keyword(&mut self, keyword: Keyword) -> bool {
        self.eat(&TokenKind::Keyword(keyword))
    }

    /// Wymaga tokenu `kind`; w przeciwnym razie zgłasza błąd "expected `kind`, found ...".
    pub fn expect(&mut self, kind: &TokenKind) -> ParseResult<Span> {
        if self.at(kind) {
            return Ok(self.bump().span);
        }
        Err(self.unexpected(&format!("`{kind}`")))
    }

    pub fn expect_keyword(&mut self, keyword: Keyword) -> ParseResult<Span> {
        self.expect(&TokenKind::Keyword(keyword))
    }

    /// Wymaga nazwy. `what` opisuje, czego szukamy, np. "a function name".
    pub fn expect_ident(&mut self, what: &str) -> ParseResult<Ident> {
        if let TokenKind::Ident(name) = self.kind() {
            let name = name.clone();
            let span = self.bump().span;
            return Ok(Ident { name, span });
        }
        Err(self.unexpected(what))
    }

    /// Wymaga `;` kończącego instrukcję.
    pub fn expect_semicolon(&mut self) -> ParseResult<()> {
        if self.eat(&TokenKind::Semicolon) {
            return Ok(());
        }
        // Wskazujemy miejsce tuż za poprzednim tokenem — tam brakuje `;`.
        let missing_at = self.previous_span().after();
        let error = Diagnostic::error(&E0101, missing_at)
            .label("expected `;` here")
            .help("end the statement with `;`");
        Err(self.report(error))
    }

    /// Wymaga nawiasu zamykającego `close` do nawiasu otwartego w `open`.
    pub fn expect_closing(&mut self, close: &TokenKind, open: Span) -> ParseResult<Span> {
        if self.at(close) {
            return Ok(self.bump().span);
        }
        let opening = opening_for(close);
        if self.at_eof() {
            let error = Diagnostic::error(&E0105, open)
                .label(format!("this `{opening}` is never closed"))
                .help(format!("add `{close}` where it should end"));
            return Err(self.report(error));
        }
        let found = describe(self.kind());
        let error = Diagnostic::error(&E0100, self.span())
            .label(format!("expected `{close}`, found {found}"))
            .secondary(open, format!("to close this `{opening}`"));
        Err(self.report(error))
    }

    /// Strzałka: `->` i `=>` znaczą w xore to samo (typ zwracany, ramię `match`).
    pub fn at_arrow(&self) -> bool {
        matches!(self.kind(), TokenKind::Arrow | TokenKind::FatArrow)
    }

    pub fn eat_arrow(&mut self) -> bool {
        let found = self.at_arrow();
        if found {
            self.bump();
        }
        found
    }

    /// Wymaga strzałki `->` albo `=>`.
    pub fn expect_arrow(&mut self) -> ParseResult<Span> {
        if self.at_arrow() {
            return Ok(self.bump().span);
        }
        Err(self.unexpected("`->` or `=>`"))
    }

    /// Czy stoimy na `>` (także jako początek `>>`, `>=`, `>>=`)?
    pub fn at_closing_angle(&self) -> bool {
        matches!(
            self.kind(),
            TokenKind::Gt | TokenKind::Shr | TokenKind::Ge | TokenKind::ShrEq
        )
    }

    /// Pobiera `>` zamykające generyki. Z `>>` zabiera tylko pierwszy znak,
    /// żeby `Map<str, Vec<i32>>` zamknęło oba nawiasy.
    pub fn eat_closing_angle(&mut self) -> bool {
        let rest = match self.kind() {
            TokenKind::Gt => {
                self.bump();
                return true;
            }
            TokenKind::Shr => TokenKind::Gt,
            TokenKind::Ge => TokenKind::Eq,
            TokenKind::ShrEq => TokenKind::Ge,
            _ => return false,
        };
        // Podmieniamy bieżący token na jego resztę (bez pierwszego `>`).
        let original = self.peek().clone();
        let mut remainder = original.clone();
        remainder.kind = rest;
        remainder.span.start += 1;
        self.tokens[self.pos] = remainder;
        self.split_tokens.push((self.pos, original));
        true
    }

    // ---------- błędy ----------

    /// Zapisuje błąd i zwraca znacznik `Reported`.
    pub fn report(&mut self, diagnostic: Diagnostic) -> Reported {
        self.errors.push(diagnostic);
        Reported
    }

    /// Błąd "expected {expected}, found {bieżący token}".
    pub fn unexpected(&mut self, expected: &str) -> Reported {
        let found = describe(self.kind());
        let error = Diagnostic::error(&E0100, self.span())
            .label(format!("expected {expected}, found {found}"));
        self.report(error)
    }

    // ---------- odzyskiwanie po błędzie ----------

    /// Pomija resztę zepsutej instrukcji: za najbliższy `;` albo do `}` zamykającego blok.
    pub fn skip_to_statement_end(&mut self) {
        let mut depth = 0usize;
        loop {
            match self.kind() {
                TokenKind::Eof => return,
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => depth += 1,
                TokenKind::RParen | TokenKind::RBracket => depth = depth.saturating_sub(1),
                TokenKind::RBrace if depth == 0 => return,
                TokenKind::RBrace => depth -= 1,
                TokenKind::Semicolon if depth == 0 => {
                    self.bump();
                    return;
                }
                _ => {}
            }
            self.bump();
        }
    }

    /// Pomija tokeny do początku następnego elementu (`fn`, `struct`, `use`...),
    /// za `;` albo za `}` kończący zepsuty element. Nie zjada `}`, który zamyka blok wyżej.
    pub fn skip_to_next_item(&mut self) {
        let start = self.pos;
        let mut depth = 0usize;
        loop {
            if depth == 0 && self.pos > start && starts_item(self.kind()) {
                return;
            }
            match self.kind() {
                TokenKind::Eof => return,
                TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace => depth += 1,
                TokenKind::RParen | TokenKind::RBracket => depth = depth.saturating_sub(1),
                TokenKind::RBrace if depth == 0 => return,
                TokenKind::RBrace => {
                    depth -= 1;
                    if depth == 0 {
                        self.bump();
                        return;
                    }
                }
                TokenKind::Semicolon if depth == 0 => {
                    self.bump();
                    return;
                }
                _ => {}
            }
            self.bump();
        }
    }

    // ---------- próby ----------

    /// Próbuje sparsować coś za pomocą `parse`. Jeśli się nie uda, cofa się do stanu
    /// sprzed próby (pozycja, błędy, rozbite tokeny) i zwraca `None`.
    ///
    /// Potrzebne tam, gdzie z góry nie wiadomo, co jest dalej, np. czy `a<b>(c)`
    /// to wywołanie generyczne, czy porównania.
    pub fn try_parse<T>(&mut self, parse: impl FnOnce(&mut Self) -> ParseResult<T>) -> Option<T> {
        let saved_pos = self.pos;
        let saved_errors = self.errors.len();
        let saved_splits = self.split_tokens.len();
        let saved_struct_literals = self.struct_literals_allowed;

        match parse(self) {
            Ok(value) => Some(value),
            Err(Reported) => {
                self.pos = saved_pos;
                self.errors.truncate(saved_errors);
                while self.split_tokens.len() > saved_splits {
                    let (index, original) = self.split_tokens.pop().expect("sprawdzona długość");
                    self.tokens[index] = original;
                }
                self.struct_literals_allowed = saved_struct_literals;
                None
            }
        }
    }

    /// Sprawdza, czy `check` się powiedzie, ale niczego nie pobiera (stan zawsze jest cofany).
    pub fn lookahead(&mut self, check: impl FnOnce(&mut Self) -> ParseResult<()>) -> bool {
        let mut succeeded = false;
        self.try_parse(|parser| {
            succeeded = check(parser).is_ok();
            Err::<(), _>(Reported) // zawsze „porażka”, żeby `try_parse` cofnął stan
        });
        succeeded
    }

    /// Uruchamia `parse` z włączonymi albo wyłączonymi literałami struktur
    /// i przywraca poprzednie ustawienie.
    pub fn with_struct_literals<T>(
        &mut self,
        allowed: bool,
        parse: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let saved = self.struct_literals_allowed;
        self.struct_literals_allowed = allowed;
        let result = parse(self);
        self.struct_literals_allowed = saved;
        result
    }

    /// Lista elementów w nawiasach, oddzielonych przecinkami (przecinek na końcu jest dozwolony):
    /// `(a, b, c)`, `[1, 2]`, `{ x, y }`. W środku nawiasów literały struktur są znowu dozwolone.
    pub fn parse_delimited<T>(
        &mut self,
        open: TokenKind,
        close: TokenKind,
        mut parse_element: impl FnMut(&mut Self) -> ParseResult<T>,
    ) -> ParseResult<Vec<T>> {
        let open_span = self.expect(&open)?;
        self.with_struct_literals(true, |parser| {
            let mut elements = Vec::new();
            while !parser.at(&close) && !parser.at_eof() {
                elements.push(parse_element(parser)?);
                if !parser.eat(&TokenKind::Comma) {
                    break;
                }
            }
            parser.expect_closing(&close, open_span)?;
            Ok(elements)
        })
    }
}

/// Opis tokenu do komunikatów: "identifier `x`", "keyword `let`", "end of file"...
pub(crate) fn describe(kind: &TokenKind) -> String {
    match kind {
        TokenKind::Ident(name) => format!("identifier `{name}`"),
        TokenKind::Keyword(keyword) => format!("keyword `{}`", keyword.as_str()),
        TokenKind::Int(_) | TokenKind::Float(_) => format!("number `{kind}`"),
        TokenKind::Str(_) => "a string".to_string(),
        TokenKind::Char(_) => "a character".to_string(),
        TokenKind::Directive(name) => format!("directive `#{name}`"),
        TokenKind::Eof => "end of file".to_string(),
        other => format!("`{other}`"),
    }
}

/// Nawias otwierający dla podanego zamykającego.
fn opening_for(close: &TokenKind) -> &'static str {
    match close {
        TokenKind::RParen => "(",
        TokenKind::RBracket => "[",
        TokenKind::RBrace => "{",
        TokenKind::Gt => "<",
        TokenKind::Pipe => "|",
        _ => "?",
    }
}

/// Czy token zaczyna nowy element pliku? Używane przy odzyskiwaniu po błędzie.
fn starts_item(kind: &TokenKind) -> bool {
    use Keyword::*;
    match kind {
        TokenKind::Directive(_) => true,
        TokenKind::Keyword(keyword) => matches!(
            keyword,
            Fn | Struct
                | Enum
                | Trait
                | Impl
                | Type
                | Use
                | Const
                | Let
                | Public
                | Private
                | Pure
                | Inline
                | Async
                | Extern
        ),
        _ => false,
    }
}
