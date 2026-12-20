use xore_lexer::{Keyword, TokenKind, tokenize};
use xore_span::FileId;

use TokenKind::*;

/// Rodzaje tokenów bez końcowego `Eof`. Test nie przechodzi, jeśli lekser zgłosi błąd.
fn kinds(source: &str) -> Vec<TokenKind> {
    let output = tokenize(FileId(0), source);
    assert!(
        output.errors.is_empty(),
        "nieoczekiwane błędy: {:?}",
        output.errors
    );
    let mut kinds: Vec<TokenKind> = output.tokens.into_iter().map(|t| t.kind).collect();
    assert_eq!(kinds.pop(), Some(Eof));
    kinds
}

/// Kody błędów zgłoszonych dla `source`, np. `["E0001"]`.
fn error_codes(source: &str) -> Vec<&'static str> {
    tokenize(FileId(0), source)
        .errors
        .into_iter()
        .map(|e| e.code.code)
        .collect()
}

/// Opis głównego podkreślenia pierwszego błędu.
fn first_label(source: &str) -> String {
    tokenize(FileId(0), source).errors[0].labels[0]
        .message
        .clone()
}

fn ident(name: &str) -> TokenKind {
    Ident(name.to_string())
}

fn kw(keyword: Keyword) -> TokenKind {
    Keyword(keyword)
}

#[test]
fn let_with_type() {
    assert_eq!(
        kinds("let mut counter : u64 = 0;"),
        vec![
            kw(Keyword::Let),
            kw(Keyword::Mut),
            ident("counter"),
            Colon,
            ident("u64"),
            Eq,
            Int(0),
            Semicolon
        ]
    );
}

#[test]
fn identifiers_and_underscore() {
    assert_eq!(
        kinds("_ _x żółw x1"),
        vec![Underscore, ident("_x"), ident("żółw"), ident("x1")]
    );
    assert_eq!(
        kinds("self Self"),
        vec![kw(Keyword::SelfValue), kw(Keyword::SelfType)]
    );
}

#[test]
fn integers() {
    assert_eq!(
        kinds("123 1_000_000 0xFF 0b1010_1010 0o17"),
        vec![Int(123), Int(1_000_000), Int(255), Int(170), Int(15)]
    );
}

#[test]
fn floats() {
    assert_eq!(
        kinds("2.5 1.5e3 2E-4 1e+2"),
        vec![Float(2.5), Float(1500.0), Float(0.0002), Float(100.0)]
    );
}

#[test]
fn dot_after_integer_is_not_a_float() {
    assert_eq!(kinds("0..10"), vec![Int(0), DotDot, Int(10)]);
    assert_eq!(kinds("1..=9"), vec![Int(1), DotDotEq, Int(9)]);
    assert_eq!(
        kinds("300.to_str()"),
        vec![Int(300), Dot, ident("to_str"), LParen, RParen]
    );
}

#[test]
fn strings_and_chars() {
    assert_eq!(kinds(r#""Witaj!""#), vec![Str("Witaj!".into())]);
    assert_eq!(
        kinds(r#""a\n\t\"b\" \{x\}""#),
        vec![Str("a\n\t\"b\" {x}".into())]
    );
    assert_eq!(kinds(r#""\u{1F600}""#), vec![Str("😀".into())]);
    assert_eq!(
        kinds(r"'x' '\n' 'ż' '\''"),
        vec![Char('x'), Char('\n'), Char('ż'), Char('\'')]
    );
}

#[test]
fn longest_operator_wins() {
    assert_eq!(
        kinds("-> => |> ?? ?. :: ** << >> <<= >>= == != <= >="),
        vec![
            Arrow,
            FatArrow,
            PipeGt,
            QuestionQuestion,
            QuestionDot,
            ColonColon,
            StarStar,
            Shl,
            Shr,
            ShlEq,
            ShrEq,
            EqEq,
            NotEq,
            Le,
            Ge
        ]
    );
}

#[test]
fn closure_and_error_type() {
    assert_eq!(kinds("|n| n"), vec![Pipe, ident("n"), Pipe, ident("n")]);
    assert_eq!(
        kinds("-> u16 ! str"),
        vec![Arrow, ident("u16"), Bang, ident("str")]
    );
    assert_eq!(
        kinds("maybe?.abs()"),
        vec![ident("maybe"), QuestionDot, ident("abs"), LParen, RParen]
    );
}

#[test]
fn comments_are_skipped() {
    assert_eq!(
        kinds("a // komentarz\nb /* blok /* zagnieżdżony */ dalej */ c"),
        vec![ident("a"), ident("b"), ident("c")]
    );
}

#[test]
fn included_directive() {
    assert_eq!(
        kinds(r#"#included <"math.xrh">;"#),
        vec![
            Directive("included".into()),
            Lt,
            Str("math.xrh".into()),
            Gt,
            Semicolon
        ]
    );
    assert_eq!(
        kinds("#included { math, strings };"),
        vec![
            Directive("included".into()),
            LBrace,
            ident("math"),
            Comma,
            ident("strings"),
            RBrace,
            Semicolon
        ]
    );
}

#[test]
fn spans_point_at_source_text() {
    let source = "let pi : f64 = 3.14;";
    let output = tokenize(FileId(0), source);
    let texts: Vec<&str> = output
        .tokens
        .iter()
        .map(|t| &source[t.span.start as usize..t.span.end as usize])
        .collect();
    assert_eq!(texts, vec!["let", "pi", ":", "f64", "=", "3.14", ";", ""]);
}

#[test]
fn reports_errors_with_codes() {
    assert_eq!(error_codes("a $ b @"), vec!["E0001", "E0001"]);
    assert_eq!(error_codes("\"abc"), vec!["E0002"]);
    assert_eq!(error_codes("'x"), vec!["E0003"]);
    assert_eq!(error_codes("'' 'ab'"), vec!["E0004", "E0004"]);
    assert_eq!(error_codes(r#""\q" "\u{110000}""#), vec!["E0005", "E0005"]);
    assert_eq!(
        error_codes("0x 0b102 10u8"),
        vec!["E0006", "E0006", "E0006"]
    );
    assert_eq!(
        error_codes("999999999999999999999999999999999999999999"),
        vec!["E0007"]
    );
    assert_eq!(error_codes("/* bez końca"), vec!["E0008"]);
    assert_eq!(error_codes("# x"), vec!["E0009"]);
}

#[test]
fn error_labels_explain_the_problem() {
    assert_eq!(first_label("0b102"), "`2` is not a valid digit in base 2");
    assert_eq!(first_label("10u8"), "unexpected `u8` after the number");
    assert_eq!(first_label("let x = $;"), "`$` is not valid here");
}

#[test]
fn keeps_going_after_an_error() {
    let output = tokenize(FileId(0), "a $ b");
    let kinds: Vec<TokenKind> = output.tokens.into_iter().map(|t| t.kind).collect();
    assert_eq!(kinds, vec![ident("a"), ident("b"), Eof]);
}

#[test]
fn highlighter_marks_keywords_types_strings_and_comments() {
    use xore_diagnostics::{Highlight, Highlighter};
    use xore_lexer::SyntaxHighlighter;

    let line = r#"let s : str = "hi"; // komentarz"#;
    let regions: Vec<(&str, Highlight)> = SyntaxHighlighter
        .highlight(line)
        .into_iter()
        .map(|(range, kind)| (&line[range], kind))
        .collect();
    assert_eq!(
        regions,
        vec![
            ("let", Highlight::Keyword),
            ("str", Highlight::Type),
            ("\"hi\"", Highlight::String),
            ("// komentarz", Highlight::Comment),
        ]
    );
}

#[test]
fn whole_syntax_spec_lexes_without_errors() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../skladnia_v3.xore");
    let source = std::fs::read_to_string(path).expect("brak pliku skladnia_v3.xore");
    let output = tokenize(FileId(0), &source);
    assert!(output.errors.is_empty(), "błędy: {:?}", output.errors);
}
