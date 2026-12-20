//! Testy parsera. Wyrażenia porównujemy w zapisie S-wyrażeń (`(+ 1 (* 2 3))`),
//! dzięki czemu od razu widać kolejność działań.

use xore_ast::{
    FunctionBody, FunctionForm, HeaderClause, ItemKind, Module, StmtKind, UseSource, UseTreeKind,
    VariantKind, Visibility,
};
use xore_parser::parse_source;
use xore_span::FileId;

/// Parsuje kod; test nie przechodzi, jeśli są błędy.
fn parse_ok(source: &str) -> Module {
    let output = parse_source(FileId(0), source);
    let messages: Vec<String> = output
        .errors
        .iter()
        .map(|e| format!("{} {}", e.code.code, e.labels[0].message))
        .collect();
    assert!(
        messages.is_empty(),
        "nieoczekiwane błędy w {source:?}: {messages:#?}"
    );
    output.module
}

/// Wyrażenie `source` w zapisie S-wyrażeń.
fn expr(source: &str) -> String {
    let module = parse_ok(&format!("let __ = {source};"));
    match &module.items[0].kind {
        ItemKind::Statement(statement) => match &statement.kind {
            StmtKind::Let(binding) => binding.value.to_string(),
            other => panic!("oczekiwano let, jest {other:?}"),
        },
        other => panic!("oczekiwano instrukcji, jest {other:?}"),
    }
}

/// Kody błędów i opisy głównych podkreśleń.
fn errors(source: &str) -> Vec<(&'static str, String)> {
    parse_source(FileId(0), source)
        .errors
        .into_iter()
        .map(|e| (e.code.code, e.labels[0].message.clone()))
        .collect()
}

fn error_codes(source: &str) -> Vec<&'static str> {
    errors(source).into_iter().map(|(code, _)| code).collect()
}

// ======================= priorytety operatorów =======================

#[test]
fn arithmetic_precedence() {
    assert_eq!(expr("1 + 2 * 3"), "(+ 1 (* 2 3))");
    assert_eq!(expr("(1 + 2) * 3"), "(* (+ 1 2) 3)");
    assert_eq!(expr("a - b - c"), "(- (- a b) c)");
    assert_eq!(expr("2 ** 8 + 17 % 5"), "(+ (** 2 8) (% 17 5))");
}

#[test]
fn power_is_right_associative_and_binds_tighter_than_minus() {
    assert_eq!(expr("2 ** 3 ** 2"), "(** 2 (** 3 2))");
    assert_eq!(expr("-2 ** 2"), "(- (** 2 2))");
    assert_eq!(expr("pi * r ** 2"), "(* pi (** r 2))");
}

#[test]
fn logic_and_not() {
    assert_eq!(
        expr("x > 3 and not flag or false"),
        "(or (and (> x 3) (not flag)) false)"
    );
    assert_eq!(expr("not a == b"), "(not (== a b))");
}

#[test]
fn bitwise_operators() {
    assert_eq!(
        expr("(0b1010 & 0b0110) | (1 << 4) ^ ~a"),
        "(| (& 10 6) (^ (<< 1 4) (~ a)))"
    );
}

#[test]
fn cast_binds_tighter_than_arithmetic() {
    assert_eq!(expr("a * b as f64"), "(* a (as b f64))");
    assert_eq!(expr("x as i64 as f64"), "(as (as x i64) f64)");
}

#[test]
fn ranges_coalesce_catch_pipe() {
    assert_eq!(expr("0..n + 1"), "(.. 0 (+ n 1))");
    assert_eq!(expr("0..=10"), "(..= 0 10)");
    assert_eq!(expr("maybe ?? 42"), "(?? maybe 42)");
    assert_eq!(
        expr("divide(1.0, 0.0) catch 0.0"),
        "(catch (call divide 1.0 0.0) 0.0)"
    );
    assert_eq!(
        expr("xs |> map(f) |> sum()"),
        "(|> (|> xs (call map f)) (call sum))"
    );
}

// ======================= przyrostki =======================

#[test]
fn calls_fields_methods_and_try() {
    assert_eq!(expr("x.to_str()"), "(.to_str x)");
    assert_eq!(expr("p.x"), "(. p x)");
    assert_eq!(expr("tup.0"), "(. tup 0)");
    assert_eq!(expr("arr[1..4]"), "(index arr (.. 1 4))");
    assert_eq!(expr("json::parse(text)?"), "(? (call json::parse text))");
    assert_eq!(expr("maybe?.abs()"), "(?.abs maybe)");
    assert_eq!(
        expr("load(\"a\", mode: Strict)"),
        "(call load \"a\" mode: Strict)"
    );
}

#[test]
fn generic_method_calls_vs_comparisons() {
    assert_eq!(expr("\"123\".parse<i32>()?"), "(? (.parse<i32> \"123\"))");
    assert_eq!(expr("300.try_as<u8>()"), "(.try_as<u8> 300)");
    assert_eq!(expr("max_of<i32>(a, b)"), "(call max_of<i32> a b)");
    // bez `(` po `>` to zwykłe porównania
    assert_eq!(expr("a < b and c > d"), "(and (< a b) (> c d))");
}

#[test]
fn await_wraps_call_but_not_question_mark() {
    assert_eq!(
        expr("await client::get(url)?"),
        "(? (await (call client::get url)))"
    );
}

// ======================= literały złożone =======================

#[test]
fn tuples_arrays_maps() {
    assert_eq!(expr("()"), "()");
    assert_eq!(expr("(1, \"dwa\", 3.0)"), "(tuple 1 \"dwa\" 3.0)");
    assert_eq!(expr("[1, 2, 3]"), "[1 2 3]");
    assert_eq!(expr("[0; 8]"), "[0; 8]");
    assert_eq!(expr("{ \"a\": 1, \"b\": 2 }"), "(map (\"a\" 1) (\"b\" 2))");
    assert_eq!(expr("{ 1 }"), "{ 1 }");
}

#[test]
fn struct_literals() {
    assert_eq!(
        expr("Point { x: 1.0, y: 2.0 }"),
        "(new Point (x 1.0) (y 2.0))"
    );
    assert_eq!(expr("Point { x: 5.0, ..p }"), "(new Point (x 5.0) ..p)");
    assert_eq!(expr("Point { x, y }"), "(new Point x y)");
}

#[test]
fn no_struct_literal_in_conditions() {
    assert_eq!(
        expr("if x == y { 1 } else { 2 }"),
        "(if ((== x y) { 1 }) (else { 2 }))"
    );
}

#[test]
fn closures() {
    assert_eq!(expr("|n| n + 1"), "(|n| (+ n 1))");
    assert_eq!(
        expr("|n : i32| -> i32 { n * 2 }"),
        "(|n : i32| -> i32 { (* n 2) })"
    );
    assert_eq!(expr("|acc, n| acc + n"), "(|acc, n| (+ acc n))");
    assert_eq!(expr("|| 42"), "(|| 42)");
}

// ======================= sterowanie =======================

#[test]
fn if_elif_else() {
    assert_eq!(
        expr("if x > 100 { \"duże\" } elif x > 10 { \"średnie\" } else { \"małe\" }"),
        "(if ((> x 100) { \"duże\" }) ((> x 10) { \"średnie\" }) (else { \"małe\" }))"
    );
    assert_eq!(
        expr("if a { 1 } else if b { 2 }"),
        "(if (a { 1 }) (b { 2 }))"
    );
}

#[test]
fn match_with_ranges_guards_and_or_patterns() {
    assert_eq!(
        expr(
            "match x { 0 => \"zero\", 1..=9 => \"cyfra\", n if n < 0 => \"ujemna\", 10 | 20 => \"okrągła\", _ => \"inne\" }"
        ),
        "(match x (0 => \"zero\") (1..=9 => \"cyfra\") (n if (< n 0) => \"ujemna\") (10 | 20 => \"okrągła\") (_ => \"inne\"))"
    );
    assert_eq!(
        expr("match s { Shape::Circle(r) => r, Shape::Empty => 0.0, Point { x, .. } => x }"),
        "(match s (Shape::Circle(r) => r) (Shape::Empty => 0.0) (Point { x, .. } => x))"
    );
}

#[test]
fn block_with_statements_and_tail() {
    assert_eq!(
        expr("{ let a : i32 = 1; a += 2; print(a); a }"),
        "{ (let a : i32 1); (+= a 2); (call print a); a }"
    );
}

#[test]
fn block_like_statements_need_no_semicolon() {
    assert_eq!(
        expr("{ for i in 0..10 { if i == 3 { continue; } print(i); } while c < 10 { c += 1; } c }"),
        "{ (for i (.. 0 10) { (if ((== i 3) { continue; })); (call print i); }); (while (< c 10) { (+= c 1); }); c }"
    );
}

// ======================= elementy pliku =======================

#[test]
fn use_declarations() {
    let module = parse_ok("use crate::utils::{math, strings}; use import mathlib as ml;");
    let ItemKind::Use(first) = &module.items[0].kind else {
        panic!()
    };
    assert_eq!(first.source, UseSource::Crate);
    assert_eq!(first.tree.prefix[0].name, "utils");
    assert!(matches!(&first.tree.kind, UseTreeKind::Group(group) if group.len() == 2));

    let ItemKind::Use(second) = &module.items[1].kind else {
        panic!()
    };
    assert_eq!(second.source, UseSource::Library);
    assert!(
        matches!(&second.tree.kind, UseTreeKind::Single { alias: Some(alias) } if alias.name == "ml")
    );
}

#[test]
fn included_directive() {
    parse_ok(r#"#included <"math.xrh">;"#);
    parse_ok(r#"#included { "math.xrh", strings::utf8 };"#);
}

#[test]
fn functions_with_modifiers_and_bodies() {
    let module = parse_ok(
        "public pure fn sum(a : i32, b : i32) -> i32 = a + b;
         extern fn c_abs(n : i32) -> i32;
         async fn fetch(url : str) -> str ! HttpError { await client::get(url)? }
         const fn size() -> usize = 64;",
    );
    let ItemKind::Function(sum) = &module.items[0].kind else {
        panic!()
    };
    assert_eq!(module.items[0].visibility, Visibility::Public);
    assert!(sum.modifiers.is_pure);

    let ItemKind::Function(c_abs) = &module.items[1].kind else {
        panic!()
    };
    let FunctionForm::Single(definition) = &c_abs.form else {
        panic!()
    };
    assert!(c_abs.modifiers.is_extern && matches!(definition.body, FunctionBody::None));

    let ItemKind::Function(fetch) = &module.items[2].kind else {
        panic!()
    };
    let FunctionForm::Single(definition) = &fetch.form else {
        panic!()
    };
    assert_eq!(
        definition.returns.error.as_ref().unwrap().to_string(),
        "HttpError"
    );

    let ItemKind::Function(size) = &module.items[3].kind else {
        panic!()
    };
    assert!(size.modifiers.is_const);
}

#[test]
fn function_header_clauses() {
    let module = parse_ok(
        "public pure fn parse_port(input : str)
            if (input.is_empty()) { fail \"pusty napis\"; }
            else if (input.len() > 5) { fail \"za długi\"; }
            requires (true)
            where n : u32 = input.parse<u32>() else { fail \"to nie liczba\"; }
            where T : Ord + Eq
            -> u16 ! str
        { port }",
    );
    let ItemKind::Function(function) = &module.items[0].kind else {
        panic!()
    };
    let FunctionForm::Single(definition) = &function.form else {
        panic!()
    };
    let kinds: Vec<&str> = definition
        .header
        .iter()
        .map(|clause| match clause {
            HeaderClause::Guard { .. } => "guard",
            HeaderClause::Requires(_) => "requires",
            HeaderClause::Ensures(_) => "ensures",
            HeaderClause::WhereValue {
                otherwise: Some(_), ..
            } => "where-else",
            HeaderClause::WhereValue { .. } => "where",
            HeaderClause::WhereBound { bounds, .. } if bounds.len() == 2 => "bound",
            HeaderClause::WhereBound { .. } => "bound?",
        })
        .collect();
    assert_eq!(
        kinds,
        vec!["guard", "guard", "requires", "where-else", "bound"]
    );
}

#[test]
fn curried_and_multi_clause_functions() {
    let module = parse_ok(
        "fn mul(a : i32)(b : i32) -> i32 = a * b;
         fn fib
             | (0)       -> u64 = 0;
             | (1)       -> u64 = 1;
             | (n : u64) -> u64 = fib(n - 1) + fib(n - 2);",
    );
    let ItemKind::Function(mul) = &module.items[0].kind else {
        panic!()
    };
    let FunctionForm::Single(definition) = &mul.form else {
        panic!()
    };
    assert_eq!(definition.parameter_lists.len(), 2);

    let ItemKind::Function(fib) = &module.items[1].kind else {
        panic!()
    };
    let FunctionForm::Clauses(clauses) = &fib.form else {
        panic!()
    };
    let patterns: Vec<String> = clauses
        .iter()
        .map(|clause| clause.parameters[0].to_string())
        .collect();
    assert_eq!(patterns, vec!["0", "1", "n : u64"]);
}

#[test]
fn types() {
    let module = parse_ok(
        "let a : [[i32; 3]; 3] = x; let b : Map<str, Vec<i32>> = y; let c : fn(i32) -> i32? = z; let d : (i32, str) = w;",
    );
    let types: Vec<String> = module
        .items
        .iter()
        .map(|item| match &item.kind {
            ItemKind::Statement(statement) => match &statement.kind {
                StmtKind::Let(binding) => binding.ty.as_ref().unwrap().to_string(),
                _ => panic!(),
            },
            _ => panic!(),
        })
        .collect();
    assert_eq!(
        types,
        vec![
            "[[i32; 3]; 3]",
            "Map<str, Vec<i32>>",
            "fn(i32) -> i32?",
            "(i32, str)"
        ]
    );
}

#[test]
fn structs_enums_traits_impls() {
    let module = parse_ok(
        "struct Point { x : f64, y : f64 }
         enum Shape { Circle(f64), Rect(f64, f64), Empty }
         trait Describe { fn describe(self) -> str; }
         impl Describe for Point { fn describe(self) -> str = \"Point\"; }
         impl Point { public fn new(x : f64, y : f64) -> Point = Point { x, y }; }
         type Id = u64;",
    );
    let ItemKind::Enum(shape) = &module.items[1].kind else {
        panic!()
    };
    assert!(matches!(&shape.variants[1].kind, VariantKind::Tuple(fields) if fields.len() == 2));
    assert!(matches!(shape.variants[2].kind, VariantKind::Unit));
    let ItemKind::Impl(implementation) = &module.items[3].kind else {
        panic!()
    };
    assert_eq!(
        implementation.trait_path.as_ref().unwrap().to_string(),
        "Describe"
    );
    assert_eq!(implementation.self_type.to_string(), "Point");
}

#[test]
fn whole_syntax_spec_parses_without_errors() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../skladnia_v3.xore");
    let source = std::fs::read_to_string(path).expect("brak pliku skladnia_v3.xore");
    let module = parse_ok(&source);
    assert!(module.items.len() > 50);
}

// ======================= błędy =======================

#[test]
fn missing_semicolon() {
    assert_eq!(
        errors("let a : i32 = 1\nlet b : i32 = 2;"),
        vec![("E0101", "expected `;` here".to_string())]
    );
}

#[test]
fn missing_return_type_and_parameter_type() {
    assert_eq!(
        error_codes("fn log(message : str) { print(message); }"),
        vec!["E0102"]
    );
    assert_eq!(
        error_codes("fn add(a, b : i32) -> i32 = a + b;"),
        vec!["E0103"]
    );
}

#[test]
fn header_clauses_out_of_order() {
    let source = "fn half(x : i32) where y : i32 = x / 2 if (x < 0) { return 0; } -> i32 { y }";
    assert_eq!(
        errors(source),
        vec![("E0104", "`if` guards must come before `where`".to_string())]
    );
}

#[test]
fn unclosed_and_mismatched_delimiters() {
    assert_eq!(
        errors("fn main() -> unit {\n print(1);\n"),
        vec![("E0105", "this `{` is never closed".to_string())]
    );
    assert_eq!(
        errors("let x : i32 = (1 + 2;"),
        vec![("E0100", "expected `)`, found `;`".to_string())]
    );
}

#[test]
fn unknown_directive_and_bad_use() {
    assert_eq!(error_codes("#include <\"a.xrh\">;"), vec!["E0106"]);
    assert_eq!(error_codes("use models::User;"), vec!["E0100"]);
}

#[test]
fn reports_several_errors_and_recovers() {
    let source = "fn main() -> unit {
        let a : i32 = ;
        let b : i32 = 2
        print(b);
    }
    fn ok() -> i32 = 1;
    fn broken( -> i32 = 2;
    fn also_ok() -> i32 = 3;";
    let output = parse_source(FileId(0), source);
    let codes: Vec<&str> = output.errors.iter().map(|e| e.code.code).collect();
    assert_eq!(codes, vec!["E0100", "E0101", "E0100"]);

    // Poprawne funkcje po błędach nadal są w drzewie.
    let names: Vec<String> = output
        .module
        .items
        .iter()
        .filter_map(|item| match &item.kind {
            ItemKind::Function(function) => Some(function.name.name.clone()),
            _ => None,
        })
        .collect();
    assert!(
        names.contains(&"ok".to_string()) && names.contains(&"also_ok".to_string()),
        "{names:?}"
    );
}

// ======================= `->` i `=>` zamiennie, `...` =======================

#[test]
fn both_arrows_work_everywhere() {
    assert_eq!(
        expr("match x { 0 -> \"zero\", _ => \"inne\" }"),
        "(match x (0 => \"zero\") (_ => \"inne\"))"
    );
    parse_ok("fn a() => i32 = 1; fn b() -> i32 = 2; let f : fn(i32) => i32 = g;");
    parse_ok("fn fib | (0) => u64 = 0; | (n : u64) -> u64 = n;");
}

#[test]
fn variadic_extern() {
    let module = parse_ok("extern fn printf(format : str, ...) -> i32;");
    let ItemKind::Function(function) = &module.items[0].kind else {
        panic!()
    };
    let FunctionForm::Single(definition) = &function.form else {
        panic!()
    };
    assert!(definition.variadic);
    assert_eq!(definition.parameter_lists[0].len(), 1);
}
