//! Testy całego kompilatora: budujemy przykłady z `examples/`, uruchamiamy je
//! i porównujemy wynik.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

/// Osobny katalog na artefakty każdego testu (testy działają równolegle).
fn out_dir(test: &str) -> PathBuf {
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join(test);
    let _ = std::fs::remove_dir_all(&directory);
    directory
}

fn xore(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_xore"))
        .args(args)
        .env("NO_COLOR", "1")
        .output()
        .unwrap()
}

fn build(example: &str, out: &Path, extra: &[&str]) -> Output {
    let main = repository()
        .join("examples")
        .join(example)
        .join("main.xore");
    let mut args = vec![
        "build",
        main.to_str().unwrap(),
        "--out-dir",
        out.to_str().unwrap(),
    ];
    args.extend(extra);
    let output = xore(&args);
    assert!(
        output.status.success(),
        "build failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

fn run(program: &Path) -> (String, Option<i32>) {
    let output = Command::new(program).output().unwrap();
    (
        String::from_utf8_lossy(&output.stdout).into_owned(),
        output.status.code(),
    )
}

#[test]
fn hello_runs_and_reports_error_from_main() {
    let out = out_dir("hello");
    build("hello", &out, &[]);
    let (stdout, code) = run(&out.join("main"));
    let expected = "Witaj w xore!\n0.3\n1.41421356237309\n3.14159265358979\n5.0\n\
                    0\n1\n1\n2\n3\n5\n8\n13\n21\n34\n2.5\n-1.0\nż\n1024\n";
    assert_eq!(stdout, expected);
    assert_eq!(code, Some(1), "main returned an error");
}

#[test]
fn features_produce_expected_output() {
    let out = out_dir("features");
    build("features", &out, &[]);
    let (stdout, code) = run(&out.join("main"));
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(
        &lines[..5],
        ["zero", "small", "medium", "negative", "large"]
    );
    assert!(stdout.contains("Siema, xore\n16\n42\n10000\n"));
    assert_eq!(
        code,
        Some(101),
        "the last line indexes out of bounds and panics"
    );
}

#[test]
fn freestanding_elf_and_bin() {
    let out = out_dir("bare");
    build("bare", &out, &["--emit", "elf,bin"]);
    let (_, code) = run(&out.join("main.elf"));
    assert_eq!(code, Some(250));

    let bin = std::fs::read(out.join("main.bin")).unwrap();
    assert!(
        !bin.is_empty() && !bin.starts_with(b"\x7fELF"),
        "a .bin is a raw image, not an ELF file"
    );
}

#[test]
fn intermediate_artifacts() {
    let out = out_dir("artifacts");
    build("bare", &out, &["--emit", "ll,asm,obj,xrb"]);
    for file in [
        "main.ll",
        "main.s",
        "main.o",
        "main.xrb",
        "exe/xrb/main.xrb",
        "exe/xrb/core.math.xrb",
    ] {
        assert!(out.join(file).is_file(), "missing {file}");
    }
    let ir = std::fs::read_to_string(out.join("main.ll")).unwrap();
    assert!(ir.contains("define") && ir.contains("@main"));
}

#[test]
fn compile_errors_are_reported() {
    let out = out_dir("errors");
    let source = out.join("broken.xore");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(
        &source,
        "fn main() -> unit {\n    let x : u8 = \"text\";\n}\n",
    )
    .unwrap();
    let output = xore(&["build", source.to_str().unwrap()]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(
        stderr.contains("error[E0301]") || stderr.contains("error[E0300]"),
        "{stderr}"
    );
    assert!(
        stderr.contains("could not compile `broken` due to 1 previous error"),
        "{stderr}"
    );
}

/// Duże tablice budujemy w pamięci (memset/memmove), a nie jako jedną wartość LLVM:
/// wcześniej `[false; 2000000]` zawieszało kompilację. Sprawdzamy też przypisanie, które czyta
/// swój własny cel (`a = [a[1], a[0]]`) — nowa wartość musi powstać przed nadpisaniem.
#[test]
fn large_arrays_and_self_referencing_assignment() {
    let out = out_dir("arrays");
    std::fs::create_dir_all(&out).unwrap();
    let source = out.join("main.xore");
    std::fs::write(
        &source,
        "fn main() -> i32 {
             let mut big : [bool; 2000000] = [false; 2000000];
             big[1999999] = true;
             let mut grid : [[i32; 300]; 300] = [[7; 300]; 300];
             grid[299][299] = 1;
             let mut pair : [i32; 2] = [1, 2];
             pair = [pair[1], pair[0]];
             if big[1999999] and not big[0] and grid[5][5] == 7 and grid[299][299] == 1 { pair[0] * 10 + pair[1] } else { 0 }
         }\n",
    )
    .unwrap();
    let started = std::time::Instant::now();
    let output = xore(&[
        "build",
        source.to_str().unwrap(),
        "--out-dir",
        out.to_str().unwrap(),
    ]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        started.elapsed().as_secs() < 20,
        "compiling large arrays must be fast"
    );
    assert_eq!(run(&out.join("main")).1, Some(21));
}

/// Buduje program z jednego pliku źródłowego w katalogu testu i zwraca ścieżkę do pliku wykonywalnego.
fn build_source(test: &str, source: &str) -> PathBuf {
    let out = out_dir(test);
    std::fs::create_dir_all(&out).unwrap();
    let path = out.join("main.xore");
    std::fs::write(&path, source).unwrap();
    let output = xore(&[
        "build",
        path.to_str().unwrap(),
        "--out-dir",
        out.to_str().unwrap(),
    ]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    out.join("main")
}

/// `mut` pożycza miejsce wywołującego (zmienną, pole, element tablicy), także jako `mut self`.
#[test]
fn mut_parameters_change_the_callers_place() {
    let program = build_source(
        "mut_parameters",
        "struct Counter { value : i64 }
         impl Counter {
             fn bump(mut self, by : i64) -> unit { self.value += by; }
         }
         fn twice(mut c : Counter) -> unit { c.bump(2); c.bump(3); }
         fn swap(mut a : i32, mut b : i32) -> unit { let t : i32 = a; a = b; b = t; }
         fn take(own c : Counter) -> i64 { c.value += 100; c.value }
         fn main() -> unit {
             let mut c : Counter = Counter { value: 1 };
             c.bump(10);
             twice(c);
             print(c.value);
             let mut xs : [i32; 2] = [5, 7];
             let mut y : i32 = 9;
             swap(xs[0], y);
             print(xs[0]);
             print(y);
             print(take(c));
         }\n",
    );
    assert_eq!(run(&program).0, "16\n9\n5\n116\n");
}

#[test]
fn invalid_mut_arguments_are_reported() {
    let out = out_dir("mut_errors");
    std::fs::create_dir_all(&out).unwrap();
    let source = out.join("bad.xore");
    std::fs::write(
        &source,
        "fn bump(mut counter : i32) -> unit { counter += 1; }
         fn pair(mut a : i32, b : i32) -> unit { a += b; }
         fn main() -> unit {
             let count : i32 = 0;
             bump(count);
             bump(5);
             let mut n : i32 = 1;
             pair(n, n);
         }\n",
    )
    .unwrap();
    let output = xore(&[
        "build",
        source.to_str().unwrap(),
        "--out-dir",
        out.to_str().unwrap(),
    ]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert_eq!(stderr.matches("error[E0412]").count(), 3, "{stderr}");
    assert!(stderr.contains("`count` is not `mut`"), "{stderr}");
    assert!(
        stderr.contains("needs a variable, not a temporary value"),
        "{stderr}"
    );
    assert!(stderr.contains("`n` is used here too"), "{stderr}");
}

/// `std::env` i `std::fs`: program czyta plik podany w argumentach.
#[test]
fn program_reads_arguments_and_files() {
    let program = build_source(
        "env_fs",
        "use import std::env;
         use import std::fs;
         fn main() -> unit ! str {
             print(env::arg_count());
             let text : str = fs::read_file(env::arg(1))?;
             print(text.len());
             let missing : str = fs::read_file(\"/nie/ma/takiego/pliku\")?;
         }\n",
    );
    let data = program.with_file_name("data.txt");
    std::fs::write(&data, "zażółć\n").unwrap();
    let output = Command::new(&program).arg(&data).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&output.stdout), "2\n11\n");
    assert!(String::from_utf8_lossy(&output.stderr).contains("error: cannot open the file"));
    assert_eq!(output.status.code(), Some(1));
}

/// Lekser napisany w xore (`selfhost/`) musi dawać dokładnie te same tokeny co lekser w Rust.
/// Lekser i parser w xore (selfhost) dają to samo co `xore tokens` i `xore ast`.
#[test]
fn selfhost_matches_rust_front_end() {
    let out = out_dir("selfhost");
    let main = repository().join("selfhost").join("main.xore");
    let output = xore(&[
        "build",
        main.to_str().unwrap(),
        "--out-dir",
        out.to_str().unwrap(),
    ]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let files = [
        "skladnia_v3.xore",
        "selfhost/lexer/token.xro",
        "selfhost/lexer/literals.xro",
        "selfhost/parser/expressions.xro",
        "selfhost/syntax/printer.xro",
        "lib/std/io.xro",
        "examples/lists/main.xore",
        "selfhost/tests/errors/lexer.xore",
        "selfhost/tests/errors/parser.xore",
        "selfhost/tests/errors/format.xore",
        "selfhost/tests/errors/recovery.xore",
        "selfhost/tests/errors/no_newline.xro",
    ];
    for command in ["tokens", "ast"] {
        for file in files {
            let path = repository().join(file);
            let rust = xore(&[command, path.to_str().unwrap()]);
            let selfhost = Command::new(out.join("main"))
                .arg(command)
                .arg(&path)
                .env("NO_COLOR", "1")
                .output()
                .unwrap();
            assert!(!rust.stdout.is_empty());
            assert!(
                rust.stdout == selfhost.stdout,
                "different `{command}` output for {file}"
            );
            assert_eq!(
                String::from_utf8_lossy(&rust.stderr),
                String::from_utf8_lossy(&selfhost.stderr),
                "different `{command}` errors for {file}"
            );
            assert_eq!(
                rust.status.code(),
                selfhost.status.code(),
                "different `{command}` exit code for {file}"
            );
        }
    }
    // Loader: te same moduły, pliki, nagłówki i błędy co `xore modules`.
    let library = repository().join("lib");
    for file in [
        "selfhost/main.xore",
        "selfhost/tests/loader/main.xore",
        "selfhost/tests/loader_errors/main.xore",
        "examples/bare/main.xore",
    ] {
        let path = repository().join(file);
        let rust = Command::new(env!("CARGO_BIN_EXE_xore"))
            .args(["modules", path.to_str().unwrap()])
            .env("NO_COLOR", "1")
            .env("XORE_LIB", &library)
            .output()
            .unwrap();
        let selfhost = Command::new(out.join("main"))
            .args(["modules", path.to_str().unwrap()])
            .env("NO_COLOR", "1")
            .env("XORE_LIB", &library)
            .output()
            .unwrap();
        assert!(!rust.stdout.is_empty());
        assert_eq!(
            String::from_utf8_lossy(&rust.stdout),
            String::from_utf8_lossy(&selfhost.stdout),
            "different `modules` output for {file}"
        );
        assert_eq!(
            String::from_utf8_lossy(&rust.stderr),
            String::from_utf8_lossy(&selfhost.stderr),
            "different `modules` errors for {file}"
        );
        assert_eq!(
            rust.status.code(),
            selfhost.status.code(),
            "different `modules` exit code for {file}"
        );
    }

    // Analiza: te same błędy co `xore build` (stdout `build` to postęp, więc go pomijamy).
    for file in [
        "selfhost/main.xore",
        "examples/features/main.xore",
        "selfhost/tests/sema/names.xore",
        "selfhost/tests/sema/types.xore",
        "selfhost/tests/sema/calls.xore",
        "selfhost/tests/sema/control.xore",
        "selfhost/tests/sema/ownership.xore",
        "selfhost/tests/sema/items.xore",
        "selfhost/tests/sema/main_signature.xore",
        "selfhost/tests/sema/modules/main.xore",
    ] {
        let path = repository().join(file);
        let rust = Command::new(env!("CARGO_BIN_EXE_xore"))
            .args(["build", path.to_str().unwrap(), "--out-dir"])
            .arg(out.join("analyze"))
            .env("NO_COLOR", "1")
            .env("XORE_LIB", &library)
            .output()
            .unwrap();
        let selfhost = Command::new(out.join("main"))
            .args(["analyze", path.to_str().unwrap()])
            .env("NO_COLOR", "1")
            .env("XORE_LIB", &library)
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&rust.stderr),
            String::from_utf8_lossy(&selfhost.stderr),
            "different `analyze` errors for {file}"
        );
        assert_eq!(
            rust.status.code(),
            selfhost.status.code(),
            "different `analyze` exit code for {file}"
        );
        if file.starts_with("selfhost/tests/sema/") {
            assert!(!rust.status.success(), "{file} should not compile");
        }
    }

    // Pliki z błędami muszą faktycznie dawać błędy, inaczej test niczego nie sprawdza.
    let broken = repository().join("selfhost/tests/errors/parser.xore");
    assert!(!xore(&["ast", broken.to_str().unwrap()]).stderr.is_empty());
}

/// Wszystkie pliki w katalogu (rekurencyjnie), ścieżki względem niego, posortowane.
fn files_in(directory: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut pending = vec![directory.to_path_buf()];
    while let Some(current) = pending.pop() {
        for entry in std::fs::read_dir(&current).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                files.push(path.strip_prefix(directory).unwrap().to_path_buf());
            }
        }
    }
    files.sort();
    files
}

/// `build` w selfhost daje to samo co `xore build`: te same komunikaty i te same bajty
/// w każdym pliku (moduły `.xrb`, `.o`, `.ll`, program, `.elf`, `.bin`, nagłówek `--lib`).
/// Na końcu selfhost kompiluje sam siebie — wynik musi być identyczny z wersją z Rust.
#[test]
fn selfhost_builds_the_same_files_as_rust() {
    let out = out_dir("selfhost_build");
    let main = repository().join("selfhost").join("main.xore");
    let compiler = out.join("compiler");
    let output = xore(&[
        "build",
        main.to_str().unwrap(),
        "--out-dir",
        compiler.to_str().unwrap(),
    ]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let selfhost = compiler.join("main");
    let library = repository().join("lib");

    let library_source = out.join("mathx.xro");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(
        &library_source,
        "public const LIMIT : i32 = 10;\n\
         public struct Point { public x : i32, public y : i32 }\n\
         public fn add(a : i32, b : i32 = 2) -> i32 = a + b;\n\
         public fn fib | (0) -> u64 = 0;\n\
                      | (n : u64) -> u64 = n + fib(n - 1);\n\
         impl Point { public fn sum(self) -> i32 = self.x + self.y; }\n",
    )
    .unwrap();

    let kernel = repository().join("kernel");
    let script = kernel.join("linker.ld");
    let mut cases: Vec<(String, PathBuf, Vec<&str>)> = vec![
        (
            "hello".into(),
            repository().join("examples/hello/main.xore"),
            vec!["--emit", "exe,ll,obj"],
        ),
        (
            "features".into(),
            repository().join("examples/features/main.xore"),
            vec!["--emit", "exe,asm,xrb", "-O0"],
        ),
        (
            "lists".into(),
            repository().join("examples/lists/main.xore"),
            vec!["-O3"],
        ),
        (
            "enums".into(),
            repository().join("examples/enums/main.xore"),
            vec!["--name", "app"],
        ),
        (
            "bare".into(),
            repository().join("examples/bare/main.xore"),
            vec!["--emit", "exe,elf,bin"],
        ),
        ("library".into(), library_source.clone(), vec!["--lib"]),
    ];
    // Jądro potrzebuje `kernel/lib/limine/lib.xrb` z kernel/build.sh (nie ma go w repozytorium).
    if kernel.join("lib/limine/lib.xrb").is_file() {
        cases.push((
            "kernel".into(),
            kernel.join("main.xore"),
            vec!["--emit", "elf", "--linker-script", script.to_str().unwrap()],
        ));
    }
    // Czas w `Finished in 0.05s` jest jedyną dozwoloną różnicą.
    let normalize = |text: &[u8], directory: &Path| -> String {
        String::from_utf8_lossy(text)
            .replace(directory.to_str().unwrap(), "OUT")
            .lines()
            .map(|line| match line.find("Finished in") {
                Some(at) => line[..at].to_string() + "Finished",
                None => line.to_string(),
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    for (name, input, extra) in &cases {
        let mut results = Vec::new();
        for (who, program) in [
            ("rust", Path::new(env!("CARGO_BIN_EXE_xore"))),
            ("selfhost", &selfhost),
        ] {
            let directory = out.join(format!("{name}-{who}"));
            let output = Command::new(program)
                .arg("build")
                .arg(input)
                .arg("--out-dir")
                .arg(&directory)
                .args(extra)
                .env("NO_COLOR", "1")
                .env("XORE_LIB", &library)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{who} {name}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            results.push((normalize(&output.stdout, &directory), directory));
        }
        let (rust_stdout, rust_dir) = &results[0];
        let (selfhost_stdout, selfhost_dir) = &results[1];
        assert_eq!(
            rust_stdout, selfhost_stdout,
            "different `build` messages for {name}"
        );
        let files = files_in(rust_dir);
        assert!(!files.is_empty());
        assert_eq!(files, files_in(selfhost_dir), "different files for {name}");
        for file in files {
            assert!(
                std::fs::read(rust_dir.join(&file)).unwrap()
                    == std::fs::read(selfhost_dir.join(&file)).unwrap(),
                "{name}: {} differs",
                file.display()
            );
        }
    }

    // Błąd w kodzie: te same komunikaty i kod wyjścia.
    let broken = repository().join("selfhost/tests/sema/types.xore");
    let rust = xore(&[
        "build",
        broken.to_str().unwrap(),
        "--out-dir",
        out.join("broken").to_str().unwrap(),
    ]);
    let from_selfhost = Command::new(&selfhost)
        .args([
            "build",
            broken.to_str().unwrap(),
            "--out-dir",
            out.join("broken").to_str().unwrap(),
        ])
        .env("NO_COLOR", "1")
        .env("XORE_LIB", &library)
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&rust.stderr),
        String::from_utf8_lossy(&from_selfhost.stderr)
    );
    assert_eq!(rust.status.code(), from_selfhost.status.code());

    // Selfhost kompiluje sam siebie: ten sam program co z kompilatora w Rust.
    let stage2 = out.join("stage2");
    let output = Command::new(&selfhost)
        .args([
            "build",
            main.to_str().unwrap(),
            "--out-dir",
            stage2.to_str().unwrap(),
        ])
        .env("XORE_LIB", &library)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        std::fs::read(&selfhost).unwrap() == std::fs::read(stage2.join("main")).unwrap(),
        "the selfhost compiled by itself differs from the one compiled by Rust"
    );
}

#[test]
fn enums_and_matching() {
    let out = out_dir("enums");
    build("enums", &out, &[]);
    let (stdout, code) = run(&out.join("main"));
    assert_eq!(stdout, "3.14159\n7.0\n0.0\ngreen\ntrue\ntrue\n1.0\n42\n");
    assert_eq!(code, Some(0));
}

/// Listy `[T]`, `T?` z `??` i `some`/`none`, rekurencyjny enum z listą i napisy `f"..."`.
#[test]
fn lists_optionals_and_format_strings() {
    let out = out_dir("lists");
    build("lists", &out, &[]);
    let program = out.join("main");
    assert_eq!(
        run(&program).0,
        "10\n81\n100\n0\n81\n9\n9\n7\n-1\n4\n10\nAla ma 30 lat, 1.5, true, {ok}\n"
    );
}

/// Błędy własności: użycie po przeniesieniu, przeniesienie pola, zmiana listy w `for`
/// i przeniesienie w pętli.
#[test]
fn ownership_errors_are_reported() {
    let out = out_dir("ownership_errors");
    std::fs::create_dir_all(&out).unwrap();
    let source = out.join("bad.xore");
    std::fs::write(
        &source,
        r#"struct Bag { items : [i64] }

fn keep(own values : [i64]) -> i64 { values.len() as i64 }

fn main() -> unit {
    let first : [i64] = [1, 2, 3];
    let second : [i64] = first;
    print(first.len());

    let bag : Bag = Bag { items: [4, 5] };
    let stolen : [i64] = bag.items;

    let mut grow : [i64] = [1];
    for value in grow {
        grow.push(value);
    }

    let looped : [i64] = [7];
    for i in 0..3 {
        keep(looped);
    }
}
"#,
    )
    .unwrap();
    let output = xore(&[
        "build",
        source.to_str().unwrap(),
        "--out-dir",
        out.to_str().unwrap(),
    ]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert_eq!(stderr.matches("error[E0413]").count(), 2, "{stderr}");
    assert_eq!(stderr.matches("error[E0414]").count(), 1, "{stderr}");
    assert_eq!(stderr.matches("error[E0415]").count(), 1, "{stderr}");
    assert!(
        stderr.contains("`first` is used here after it was moved"),
        "{stderr}"
    );
    assert!(
        stderr.contains("in the previous turn of the loop"),
        "{stderr}"
    );
}

/// `==` na enumach z danymi, strukturach, listach, drzewach i `T?` (pole po polu).
#[test]
fn structural_equality() {
    let program = build_source(
        "equality",
        r#"enum Keyword { Let, Fn }
enum Kind { Comma, Ident(str), Keyword(Keyword), Pair(i64, f64) }
struct Point { x : i64, name : str, tags : [str] }
enum Tree { Leaf(i64), Node([Tree]) }

fn main() -> unit {
    let a : Kind = Kind::Keyword(Keyword::Let);
    print(a == Kind::Keyword(Keyword::Let));
    print(a == Kind::Keyword(Keyword::Fn));
    print(a != Kind::Comma);
    print(Kind::Comma == Kind::Comma);
    print(Kind::Ident("x") == Kind::Ident("x"));
    print(Kind::Ident("x") == Kind::Ident("xy"));
    print(Kind::Pair(1, 2.5) == Kind::Pair(1, 2.5));
    let p : Point = Point { x: 1, name: "a", tags: ["t", "u"] };
    let q : Point = p.clone();
    print(p == q);
    let r : Point = Point { x: 1, name: "a", tags: ["t"] };
    print(p == r);
    let t1 : Tree = Tree::Node([Tree::Leaf(1), Tree::Node([Tree::Leaf(2)])]);
    let t2 : Tree = Tree::Node([Tree::Leaf(1), Tree::Node([Tree::Leaf(2)])]);
    let t3 : Tree = Tree::Node([Tree::Leaf(1), Tree::Node([Tree::Leaf(3)])]);
    print(t1 == t2);
    print(t1 == t3);
    let o1 : i64? = some(3);
    let o2 : i64? = none;
    print(o1 == some(3));
    print(o1 == o2);
    print(o2 == none);
    let xs : [i64] = [1, 2, 3];
    print(xs == [1, 2, 3]);
    let ys : [i64] = [1, 2];
    print(xs == ys);
    print([1, 2] == [1, 2]);
}
"#,
    );
    let expected = "true false true true true false true true false true false true false true true false true ";
    assert_eq!(run(&program).0.replace('\n', " "), expected);
}
