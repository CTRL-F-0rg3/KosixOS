//! Tokeny: najmniejsze znaczące kawałki kodu (słowo kluczowe, nazwa, liczba, operator...).

use std::fmt;

use xore_span::Span;

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    // ----- literały i nazwy -----
    /// Liczba całkowita, np. `123`, `0xFF`, `0b1010`. Znak minus to osobny token.
    Int(u128),
    /// Liczba zmiennoprzecinkowa, np. `3.14`, `1.5e3`.
    Float(f64),
    /// Napis `"..."` z już rozwiniętymi sekwencjami ucieczki (`\n`, `\"`...).
    Str(String),
    /// Napis z wartościami: `f"Witaj, {name}!"`. Tekst między cudzysłowami bez zmian
    /// (z `{...}` i sekwencjami ucieczki); rozkłada go parser.
    FormatStr(String),
    /// Znak `'x'`.
    Char(char),
    /// Nazwa: zmienna, funkcja, typ (`i32`, `str` to też nazwy), moduł...
    Ident(String),
    Keyword(Keyword),
    /// Dyrektywa `#nazwa`, np. `#included`. Przechowuje nazwę bez `#`.
    Directive(String),
    /// Samotne `_` (wzorzec „cokolwiek”).
    Underscore,

    // ----- nawiasy -----
    LParen,   // (
    RParen,   // )
    LBracket, // [
    RBracket, // ]
    LBrace,   // {
    RBrace,   // }

    // ----- interpunkcja -----
    Comma,      // ,
    Semicolon,  // ;
    Colon,      // :
    ColonColon, // ::
    Dot,        // .
    DotDot,     // ..
    DotDotEq,   // ..=
    /// `...` — dowolna liczba dalszych argumentów w `extern fn` (np. `printf`)
    Ellipsis, // ...
    Arrow,      // ->
    FatArrow,   // =>
    PipeGt,     // |>
    Question,   // ?
    QuestionQuestion, // ??
    QuestionDot, // ?.

    // ----- operatory -----
    Plus,     // +
    Minus,    // -
    Star,     // *
    StarStar, // **
    Slash,    // /
    Percent,  // %
    Amp,      // &
    Pipe,     // |
    Caret,    // ^
    Tilde,    // ~
    Bang,     // !
    Shl,      // <<
    Shr,      // >>  (parser rozbija na dwa `>` przy zamykaniu generyków, np. `A<B<C>>`)

    // ----- porównania -----
    EqEq,  // ==
    NotEq, // !=
    Lt,    // <
    Le,    // <=
    Gt,    // >
    Ge,    // >=

    // ----- przypisania -----
    Eq,        // =
    PlusEq,    // +=
    MinusEq,   // -=
    StarEq,    // *=
    SlashEq,   // /=
    PercentEq, // %=
    AmpEq,     // &=
    PipeEq,    // |=
    CaretEq,   // ^=
    ShlEq,     // <<=
    ShrEq,     // >>=

    /// Koniec pliku. Zawsze ostatni token.
    Eof,
}

/// Operatory i interpunkcja.
///
/// Kolejność ma znaczenie: dłuższe symbole muszą być przed krótszymi,
/// żeby `..=` nie zostało odczytane jako `..` i `=`.
pub(crate) const OPERATORS: &[(&str, TokenKind)] = {
    use TokenKind::*;
    &[
        // trzy znaki
        ("<<=", ShlEq),
        (">>=", ShrEq),
        ("..=", DotDotEq),
        ("...", Ellipsis),
        // dwa znaki
        ("::", ColonColon),
        ("..", DotDot),
        ("->", Arrow),
        ("=>", FatArrow),
        ("|>", PipeGt),
        ("??", QuestionQuestion),
        ("?.", QuestionDot),
        ("**", StarStar),
        ("<<", Shl),
        (">>", Shr),
        ("==", EqEq),
        ("!=", NotEq),
        ("<=", Le),
        (">=", Ge),
        ("+=", PlusEq),
        ("-=", MinusEq),
        ("*=", StarEq),
        ("/=", SlashEq),
        ("%=", PercentEq),
        ("&=", AmpEq),
        ("|=", PipeEq),
        ("^=", CaretEq),
        // jeden znak
        ("(", LParen),
        (")", RParen),
        ("[", LBracket),
        ("]", RBracket),
        ("{", LBrace),
        ("}", RBrace),
        (",", Comma),
        (";", Semicolon),
        (":", Colon),
        (".", Dot),
        ("?", Question),
        ("+", Plus),
        ("-", Minus),
        ("*", Star),
        ("/", Slash),
        ("%", Percent),
        ("&", Amp),
        ("|", Pipe),
        ("^", Caret),
        ("~", Tilde),
        ("!", Bang),
        ("=", Eq),
        ("<", Lt),
        (">", Gt),
    ]
};

impl TokenKind {
    /// Symbol operatora, np. `"->"` dla `Arrow`. Dla innych tokenów `None`.
    pub fn symbol(&self) -> Option<&'static str> {
        OPERATORS
            .iter()
            .find(|(_, kind)| kind == self)
            .map(|(symbol, _)| *symbol)
    }
}

impl fmt::Display for TokenKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TokenKind::Int(value) => write!(f, "{value}"),
            TokenKind::Float(value) => write!(f, "{value:?}"),
            TokenKind::Str(text) => write!(f, "{text:?}"),
            TokenKind::FormatStr(text) => write!(f, "f\"{text}\""),
            TokenKind::Char(c) => write!(f, "{c:?}"),
            TokenKind::Ident(name) => write!(f, "{name}"),
            TokenKind::Keyword(keyword) => write!(f, "{}", keyword.as_str()),
            TokenKind::Directive(name) => write!(f, "#{name}"),
            TokenKind::Underscore => write!(f, "_"),
            TokenKind::Eof => write!(f, "koniec pliku"),
            operator => write!(f, "{}", operator.symbol().unwrap_or("?")),
        }
    }
}

/// Zapis tokenu dla `xore tokens`. Format jest prosty i stały, żeby lekser napisany w xore
/// (`selfhost/lexer`) mógł wypisywać dokładnie to samo i dało się porównać oba wyniki:
///
/// - liczba całkowita — wartość dziesiętnie (`0xFF` -> `255`),
/// - liczba zmiennoprzecinkowa — tekst z kodu bez `_` (`1_000.5` -> `1000.5`),
/// - napis i znak — w cudzysłowie/apostrofach; `\n \t \r \0 \\` i cudzysłów (apostrof)
///   z ukośnikiem, inne znaki sterujące jako `\u{1b}`, reszta bez zmian,
/// - napis `f"..."` — `f` i tekst z kodu w cudzysłowie, z tymi samymi zasadami ucieczki
///   co zwykły napis (więc `\n` z kodu to `\\n`),
/// - koniec pliku — `eof`, reszta jak w `Display`.
pub fn dump(kind: &TokenKind, text: &str) -> String {
    match kind {
        TokenKind::Float(_) => text.replace('_', ""),
        TokenKind::Str(value) => format!("\"{}\"", escape(value, '"')),
        TokenKind::FormatStr(raw) => format!("f\"{}\"", escape(raw, '"')),
        TokenKind::Char(c) => format!("'{}'", escape(&c.to_string(), '\'')),
        TokenKind::Eof => String::from("eof"),
        other => other.to_string(),
    }
}

fn escape(text: &str, quote: char) -> String {
    let mut escaped = String::new();
    for c in text.chars() {
        match c {
            '\n' => escaped.push_str("\\n"),
            '\t' => escaped.push_str("\\t"),
            '\r' => escaped.push_str("\\r"),
            '\0' => escaped.push_str("\\0"),
            '\\' => escaped.push_str("\\\\"),
            c if c == quote => {
                escaped.push('\\');
                escaped.push(c);
            }
            c if (c as u32) < 0x20 || c as u32 == 0x7F => {
                escaped.push_str(&format!("\\u{{{:x}}}", c as u32))
            }
            c => escaped.push(c),
        }
    }
    escaped
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Keyword {
    // moduły
    Use,
    Import,
    Crate,
    As,
    // deklaracje
    Let,
    Mut,
    Const,
    Fn,
    Type,
    Struct,
    Enum,
    Trait,
    Impl,
    // modyfikatory funkcji
    Public,
    Private,
    Pure,
    Inline,
    Async,
    Await,
    Extern,
    // nagłówek funkcji
    Where,
    Requires,
    Ensures,
    // sterowanie
    If,
    Elif,
    Else,
    Match,
    For,
    In,
    While,
    Break,
    Continue,
    Return,
    // błędy
    Fail,
    Catch,
    // wartości
    True,
    False,
    /// `self` — bieżąca wartość w `impl`
    SelfValue,
    /// `Self` — bieżący typ w `impl`
    SelfType,
    // logika
    And,
    Or,
    Not,
}

/// Tabela słów kluczowych: zapis w kodzie <-> wariant `Keyword`.
const KEYWORDS: &[(&str, Keyword)] = {
    use Keyword::*;
    &[
        ("use", Use),
        ("import", Import),
        ("crate", Crate),
        ("as", As),
        ("let", Let),
        ("mut", Mut),
        ("const", Const),
        ("fn", Fn),
        ("type", Type),
        ("struct", Struct),
        ("enum", Enum),
        ("trait", Trait),
        ("impl", Impl),
        ("public", Public),
        ("private", Private),
        ("pure", Pure),
        ("inline", Inline),
        ("async", Async),
        ("await", Await),
        ("extern", Extern),
        ("where", Where),
        ("requires", Requires),
        ("ensures", Ensures),
        ("if", If),
        ("elif", Elif),
        ("else", Else),
        ("match", Match),
        ("for", For),
        ("in", In),
        ("while", While),
        ("break", Break),
        ("continue", Continue),
        ("return", Return),
        ("fail", Fail),
        ("catch", Catch),
        ("true", True),
        ("false", False),
        ("self", SelfValue),
        ("Self", SelfType),
        ("and", And),
        ("or", Or),
        ("not", Not),
    ]
};

impl Keyword {
    /// Szuka słowa kluczowego o podanym zapisie, np. `"fn"` -> `Some(Keyword::Fn)`.
    pub fn lookup(text: &str) -> Option<Keyword> {
        KEYWORDS
            .iter()
            .find(|(word, _)| *word == text)
            .map(|(_, keyword)| *keyword)
    }

    /// Zapis słowa kluczowego w kodzie, np. `Keyword::Fn` -> `"fn"`.
    pub fn as_str(self) -> &'static str {
        KEYWORDS
            .iter()
            .find(|(_, keyword)| *keyword == self)
            .map(|(word, _)| *word)
            .expect("każde słowo kluczowe musi być w tabeli KEYWORDS")
    }
}
