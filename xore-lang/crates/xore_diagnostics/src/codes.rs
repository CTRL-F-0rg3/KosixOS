//! Rejestr kodów błędów.
//!
//! Każdy błąd jest opisany tutaj dokładnie raz. Z tego opisu powstają automatycznie:
//! - nagłówek komunikatu: `error[E0101]: missing semicolon`,
//! - odnośnik: `= docs: run xore explain E0101 ...`,
//! - pełne wyjaśnienie wyświetlane przez `xore explain E0101`.
//!
//! Numeracja: E00xx lekser, E01xx parser, E02xx moduły i nazwy, E03xx typy,
//! E04xx instrukcje i program, E05xx budowanie i linkowanie.
//! Przykłady kodu można wcinać dowolnie: wspólne wcięcie jest usuwane przy wyświetlaniu.

/// Kod błędu wraz z opisem.
#[derive(Debug)]
pub struct ErrorCode {
    /// Np. "E0101".
    pub code: &'static str,
    /// Krótki tytuł w nagłówku komunikatu, np. "missing semicolon".
    pub title: &'static str,
    pub explanation: Explanation,
}

/// Treść dla `xore explain`.
#[derive(Debug)]
pub struct Explanation {
    /// Co się stało, w jednym-dwóch zdaniach.
    pub summary: &'static str,
    /// Przykład kodu z tym błędem.
    pub erroneous: &'static str,
    /// Dlaczego to jest błąd.
    pub why: &'static str,
    /// Poprawione przykłady.
    pub fix: &'static str,
    /// Powiązane kody błędów.
    pub see_also: &'static [&'static str],
}

/// Szuka kodu błędu, np. `"E0101"`, `"e0101"` albo `"0101"`.
pub fn lookup(code: &str) -> Option<&'static ErrorCode> {
    let code = code.trim().to_ascii_uppercase();
    let code = if code.starts_with('E') {
        code
    } else {
        format!("E{code}")
    };
    ALL.iter().copied().find(|error| error.code == code)
}

/// Definiuje stałe `E0001`, `E0002`... oraz listę `ALL` ze wszystkimi kodami.
macro_rules! error_codes {
    ($(
        $code:ident {
            title: $title:expr,
            summary: $summary:expr,
            erroneous: $erroneous:expr,
            why: $why:expr,
            fix: $fix:expr,
            see_also: [$($see_also:ident),* $(,)?] $(,)?
        }
    )*) => {
        $(
            pub static $code: ErrorCode = ErrorCode {
                code: stringify!($code),
                title: $title,
                explanation: Explanation {
                    summary: $summary,
                    erroneous: $erroneous,
                    why: $why,
                    fix: $fix,
                    see_also: &[$(stringify!($see_also)),*],
                },
            };
        )*

        /// Wszystkie kody błędów, w kolejności definicji.
        pub static ALL: &[&ErrorCode] = &[$(&$code),*];
    };
}

error_codes! {
    // ======================= lekser =======================

    E0001 {
        title: "unknown character",
        summary: "The source code contains a character that is not part of xore's syntax.",
        erroneous: r#"
            let price : f64 = $9.99;
        "#,
        why: "Outside of strings, characters and comments, xore only accepts letters, digits, `_`, \
              operators and punctuation. Symbols such as `$`, `@` or a backtick have no meaning \
              in the language.",
        fix: r#"
            let price : f64 = 9.99;      // remove the character
            let label : str = "$9.99";   // or put it inside a string
        "#,
        see_also: [E0002],
    }

    E0002 {
        title: "unterminated string",
        summary: "A string literal was opened with `\"` but the file ended before the closing `\"`.",
        erroneous: r#"
            let name : str = "xore;
        "#,
        why: "A string lasts until the next `\"` that is not preceded by `\\`, even across lines. \
              When the closing quote is missing, the rest of the file becomes part of the string.",
        fix: r#"
            let name : str = "xore";
            let quote : str = "she said \"hi\"";   // escape quotes inside a string
        "#,
        see_also: [E0003, E0005],
    }

    E0003 {
        title: "unterminated character literal",
        summary: "A character literal was opened with `'` but not closed on the same line.",
        erroneous: r#"
            let c : char = 'x;
        "#,
        why: "A character literal is exactly one character between two apostrophes, \
              and the closing `'` must be on the same line.",
        fix: r#"
            let c : char = 'x';
        "#,
        see_also: [E0004, E0002],
    }

    E0004 {
        title: "invalid character literal",
        summary: "A character literal must contain exactly one character.",
        erroneous: r#"
            let empty : char = '';     // no character
            let two : char = 'ab';     // two characters
        "#,
        why: "The type `char` holds a single Unicode character. Text of any other length \
              is a string and is written in double quotes.",
        fix: r#"
            let c : char = 'a';
            let s : str = "ab";        // use a string for longer text
        "#,
        see_also: [E0003],
    }

    E0005 {
        title: "invalid escape sequence",
        summary: "A backslash in a string or character literal starts an escape sequence, \
                  and this one is not recognized.",
        erroneous: r#"
            let path : str = "C:\data";     // `\d` is not an escape sequence
        "#,
        why: "xore recognizes these escapes: `\\n` (new line), `\\t` (tab), `\\r`, `\\0`, `\\\\`, \
              `\\\"`, `\\'`, `\\{`, `\\}` and `\\u{...}` with a hexadecimal Unicode code point \
              (at most 10FFFF). Any other character after a backslash is an error, \
              so typos are never silently accepted.",
        fix: r#"
            let path : str = "C:\\data";    // double the backslash
            let smile : str = "\u{1F600}";
        "#,
        see_also: [E0002],
    }

    E0006 {
        title: "invalid number literal",
        summary: "A number literal is malformed: it has no digits, a digit that does not fit \
                  its base, or letters attached to it.",
        erroneous: r#"
            let a : u8 = 0x;       // no digits after the prefix
            let b : u8 = 0b102;    // `2` is not a binary digit
            let c : u8 = 10u8;     // xore has no number suffixes
        "#,
        why: "Integers can be written in decimal (`255`), hexadecimal (`0xFF`), binary \
              (`0b1111_1111`) or octal (`0o377`), and `_` may separate digits. \
              The type of a number always comes from the type annotation, never from a suffix.",
        fix: r#"
            let a : u8 = 0xFF;
            let b : u8 = 0b101;
            let c : u8 = 10;
        "#,
        see_also: [E0007],
    }

    E0007 {
        title: "number literal too large",
        summary: "An integer literal does not fit in 128 bits.",
        erroneous: r#"
            let big : u128 = 999_999_999_999_999_999_999_999_999_999_999_999_999;
        "#,
        why: "Integer literals are read as unsigned 128-bit numbers, so the largest literal \
              is 2^128 - 1 (340282366920938463463374607431768211455). No integer type can hold \
              a larger value.",
        fix: r#"
            let big : f64 = 1.0e39;    // use a floating point number for huge values
        "#,
        see_also: [E0006],
    }

    E0008 {
        title: "unterminated block comment",
        summary: "A `/*` comment was never closed with `*/`.",
        erroneous: r#"
            /* the end of this comment is missing
            fn main() -> unit {}
        "#,
        why: "Block comments can be nested, so every `/*` needs its own `*/`. Until all of them \
              are closed, the rest of the file is treated as a comment.",
        fix: r#"
            /* a comment */
            /* outer /* inner */ still outer */
            fn main() -> unit {}
        "#,
        see_also: [],
    }

    E0009 {
        title: "invalid directive",
        summary: "A `#` must be followed directly by the name of a directive.",
        erroneous: r#"
            # included <"math.xrh">;     // space after `#`
        "#,
        why: "Directives such as `#included` give instructions to the compiler. \
              Their name must follow `#` without a space.",
        fix: r#"
            #included <"math.xrh">;
        "#,
        see_also: [E0106],
    }

    // ======================= parser =======================

    E0100 {
        title: "unexpected token",
        summary: "The parser found a token that cannot appear at this point in the program.",
        erroneous: r#"
            let x : i32 = (1 + 2;      // expected `)`, found `;`
        "#,
        why: "Every construct in xore has a fixed shape. When the next token does not fit \
              the shape the parser expects, it reports what it was looking for. \
              The real mistake is often just before the reported position.",
        fix: r#"
            let x : i32 = (1 + 2);
        "#,
        see_also: [E0101, E0105],
    }

    E0101 {
        title: "missing semicolon",
        summary: "A statement is not terminated with `;`.",
        erroneous: r#"
            let a : i32 = 1
            let b : i32 = 2;
        "#,
        why: "Statements end with `;`. Only the last expression of a block may omit it: \
              that expression becomes the value of the block. `if`, `match`, `for`, `while` \
              and plain blocks used as statements do not need `;` either.",
        fix: r#"
            let a : i32 = 1;
            let b : i32 = 2;
        "#,
        see_also: [E0100],
    }

    E0102 {
        title: "missing return type",
        summary: "A function has no return type after its parameters.",
        erroneous: r#"
            fn log(message : str) {
                print(message);
            }
        "#,
        why: "xore never guesses types: every function states what it returns after `->`. \
              A function that returns nothing returns `unit`. \
              A function that can fail adds its error type after `!`.",
        fix: r#"
            fn log(message : str) -> unit {
                print(message);
            }
            fn port(text : str) -> u16 ! str = text.parse<u16>()?;
        "#,
        see_also: [E0103],
    }

    E0103 {
        title: "missing parameter type",
        summary: "A function parameter has no type.",
        erroneous: r#"
            fn add(a, b : i32) -> i32 = a + b;
        "#,
        why: "Every parameter declares its type as `name : Type`. \
              Only `self` in methods has an implicit type.",
        fix: r#"
            fn add(a : i32, b : i32) -> i32 = a + b;
        "#,
        see_also: [E0102],
    }

    E0104 {
        title: "function header clauses out of order",
        summary: "The clauses between a function's parameters and its return type \
                  are in the wrong order.",
        erroneous: r#"
            fn half(x : i32)
                where y : i32 = x / 2
                if (x < 0) { return 0; }     // guard after `where`
                -> i32
            {
                y
            }
        "#,
        why: "A function header is read from top to bottom in a fixed order: guards \
              (`if` / `else if`), then contracts (`requires` / `ensures`), then `where` \
              bindings and type bounds, and finally `-> Type`. Guards run first, \
              so they cannot use values defined by `where`.",
        fix: r#"
            fn half(x : i32)
                if (x < 0) { return 0; }
                where y : i32 = x / 2
                -> i32
            {
                y
            }
        "#,
        see_also: [],
    }

    E0105 {
        title: "unclosed delimiter",
        summary: "An opening `(`, `[` or `{` has no matching closing delimiter.",
        erroneous: r#"
            fn main() -> unit {
                print("hi");
        "#,
        why: "Delimiters must be balanced. The file ended while the parser was still \
              looking for the closing delimiter, so the error points at the opening one.",
        fix: r#"
            fn main() -> unit {
                print("hi");
            }
        "#,
        see_also: [E0100],
    }

    E0106 {
        title: "unknown directive",
        summary: "A `#` directive has a name the compiler does not know.",
        erroneous: r#"
            #include <"math.xrh">;      // the directive is called `#included`
        "#,
        why: "xore currently has one directive: `#included`, which includes header files \
              (`.xrh`). It takes a single file in angle brackets or a list in braces.",
        fix: r#"
            #included <"math.xrh">;
            #included { "math.xrh", "strings.xrh" };
        "#,
        see_also: [E0009],
    }

    E0107 {
        title: "invalid format string",
        summary: "The `{...}` parts of an `f\"...\"` string are not balanced or are empty.",
        erroneous: r#"
            print(f"x = {x");       // `{` is never closed
            print(f"set: {}");      // nothing inside `{}`
        "#,
        why: "In `f\"...\"` every `{` starts a value that is written into the text and must be \
              closed with `}`. To write the braces themselves, escape them: `\\{` and `\\}`.",
        fix: r#"
            print(f"x = {x}");
            print(f"set: \\{\\}");
        "#,
        see_also: [E0100],
    }
    // ======================= moduły i nazwy =======================

    E0200 {
        title: "module not found",
        summary: "A `use crate::...` path points to a module that has no source file.",
        erroneous: r#"
            use crate::models::User;     // there is no models.xro next to main.xore
        "#,
        why: "Modules of a project are files. `use crate::models` looks for `models.xro`, \
              `models.xore` or `models.xrh` in the directory of the main file, and \
              `crate::a::b` looks in the subdirectory `a/`.",
        fix: r#"
            // create models.xro next to main.xore, then:
            use crate::models::User;
        "#,
        see_also: [E0201, E0203],
    }

    E0201 {
        title: "library not found",
        summary: "A `use import ...` names a library that is not in any library directory.",
        erroneous: r#"
            use import json;     // no lib/json/ directory
        "#,
        why: "Libraries are looked up in the `lib/` directory of the project and then in the \
              libraries shipped with xore (`core` and `std`). A library is a directory with \
              `lib.xro` (sources) or `lib.xrh` with `lib.xrb` (header and compiled bitcode).",
        fix: r#"
            use import std::io;     // a library shipped with xore
            use import json;        // after adding lib/json/lib.xro
        "#,
        see_also: [E0200],
    }

    E0202 {
        title: "header file not found",
        summary: "An `#included` header file does not exist.",
        erroneous: r#"
            #included <"mathx.xrh">;
        "#,
        why: "Header paths are relative to the file that includes them; when the file \
              is not there, the library directories are searched too.",
        fix: r#"
            #included <"math.xrh">;
        "#,
        see_also: [E0200],
    }

    E0203 {
        title: "cannot find name",
        summary: "A name is used that is not defined in this scope.",
        erroneous: r#"
            fn main() -> unit {
                print(cuont);
            }
        "#,
        why: "A name must be defined before it can be used: as a local variable, \
              a parameter, an item of the module, or imported with `use`. \
              Items of other modules need `use` or a path such as `io::write_str`.",
        fix: r#"
            fn main() -> unit {
                let count : i32 = 1;
                print(count);
            }
        "#,
        see_also: [E0200, E0205],
    }

    E0204 {
        title: "duplicate definition",
        summary: "The same name is defined twice in one module.",
        erroneous: r#"
            fn area() -> f64 = 1.0;
            fn area() -> f64 = 2.0;
        "#,
        why: "Every item of a module has a unique name; otherwise it would be unclear \
              which one a use of the name refers to.",
        fix: r#"
            fn area() -> f64 = 1.0;
            fn area_of_square() -> f64 = 2.0;
        "#,
        see_also: [],
    }

    E0205 {
        title: "item is private",
        summary: "An item of another module is used, but it is not `public`.",
        erroneous: r#"
            // models.xro
            fn helper() -> i32 = 1;
            // main.xore
            use crate::models::helper;
        "#,
        why: "Items are private by default and visible only inside their own module. \
              Mark the item `public` to use it elsewhere.",
        fix: r#"
            // models.xro
            public fn helper() -> i32 = 1;
        "#,
        see_also: [E0203],
    }

    // ======================= typy =======================

    E0300 {
        title: "mismatched types",
        summary: "A value was used where a different type was expected, and xore has no \
                  implicit conversion between the two.",
        erroneous: r#"
            let x : i32 = "123";      // expected `i32`, found `str`
            let y : f64 = 1;          // expected `f64`, found an integer
        "#,
        why: "xore never converts types implicitly. Every conversion is written in the code, \
              so it can be read, searched for and reviewed.",
        fix: r#"
            let x : i32 = 123;
            let y : f64 = 1.0;
            let z : f64 = x as f64;   // explicit conversion
        "#,
        see_also: [E0304, E0301],
    }

    E0301 {
        title: "missing type annotation",
        summary: "A variable or constant is declared without a type.",
        erroneous: r#"
            let count = 42;
        "#,
        why: "In xore every type is written explicitly: the type of a value is always visible \
              where it is declared, and the compiler never has to guess.",
        fix: r#"
            let count : i32 = 42;
        "#,
        see_also: [E0300],
    }

    E0302 {
        title: "unknown type",
        summary: "A type name does not refer to any type.",
        erroneous: r#"
            let x : int = 1;
        "#,
        why: "Built-in types are `i8`-`i128`, `u8`-`u128`, `isize`, `usize`, `f32`, `f64`, \
              `bool`, `char`, `str` and `unit`. Other types are structs defined in the \
              program or imported with `use`.",
        fix: r#"
            let x : i32 = 1;
        "#,
        see_also: [E0203],
    }

    E0303 {
        title: "invalid operator for type",
        summary: "An operator is used with operand types it does not support.",
        erroneous: r#"
            let a : bool = true + false;
            let b : i32 = 1 + 2.0;
        "#,
        why: "Arithmetic works on numbers of the same type, `and`/`or`/`not` on `bool`, \
              bit operators on integers. Both sides of an operator must have the same type: \
              convert one of them with `as`.",
        fix: r#"
            let a : bool = true or false;
            let b : f64 = 1 as f64 + 2.0;
        "#,
        see_also: [E0300, E0304],
    }

    E0304 {
        title: "invalid cast",
        summary: "`as` cannot convert between these two types.",
        erroneous: r#"
            let s : i32 = "12" as i32;
        "#,
        why: "`as` converts between numeric types, from `bool` and `char` to integers \
              and from `u8` to `char`. Text is converted with methods such as `parse`.",
        fix: r#"
            let n : i32 = 12;
            let f : f64 = n as f64;
            let c : char = 65 as u8 as char;
        "#,
        see_also: [E0300],
    }

    E0305 {
        title: "literal out of range",
        summary: "An integer literal does not fit in its type.",
        erroneous: r#"
            let small : u8 = 300;
        "#,
        why: "Each integer type has a fixed range, e.g. `u8` holds 0 to 255 and `i8` \
              holds -128 to 127. A literal outside the range would silently change its value.",
        fix: r#"
            let small : u16 = 300;
        "#,
        see_also: [E0300],
    }

    E0306 {
        title: "wrong number of arguments",
        summary: "A function is called with too many or too few arguments.",
        erroneous: r#"
            fn add(a : i32, b : i32) -> i32 = a + b;
            let x : i32 = add(1);
        "#,
        why: "Every parameter without a default value needs an argument. \
              Parameters with defaults (`b : i32 = 0`) may be left out.",
        fix: r#"
            let x : i32 = add(1, 2);
        "#,
        see_also: [E0311],
    }

    E0307 {
        title: "no such field",
        summary: "A struct has no field with this name.",
        erroneous: r#"
            struct Point { x : f64, y : f64 }
            let z : f64 = p.z;
        "#,
        why: "Only the fields listed in the struct definition exist.",
        fix: r#"
            let x : f64 = p.x;
        "#,
        see_also: [E0308, E0309],
    }

    E0308 {
        title: "no such method",
        summary: "A type has no method with this name.",
        erroneous: r#"
            let n : i64 = p.length();
        "#,
        why: "Methods are functions defined in an `impl` block of the type \
              and taking `self` as the first parameter.",
        fix: r#"
            impl Point {
                fn length(self) -> f64 = core::math::sqrt(self.x * self.x + self.y * self.y);
            }
        "#,
        see_also: [E0307],
    }

    E0309 {
        title: "missing struct fields",
        summary: "A struct literal does not give a value to every field.",
        erroneous: r#"
            let p : Point = Point { x: 1.0 };
        "#,
        why: "A struct value must be complete. Give every field a value, \
              or copy the rest from another value with `..other`.",
        fix: r#"
            let p : Point = Point { x: 1.0, y: 2.0 };
            let q : Point = Point { x: 5.0, ..p };
        "#,
        see_also: [E0307],
    }

    E0310 {
        title: "unhandled error",
        summary: "A function that can fail was called, but its error is not handled.",
        erroneous: r#"
            fn divide(a : f64, b : f64) -> f64 ! str { ... }
            let x : f64 = divide(1.0, 0.0);
        "#,
        why: "The result of a function with `! Error` is either a value or an error. \
              Before the value can be used, decide what happens on error: pass it on \
              with `?`, replace it with `catch`, or handle it with `where ... else`.",
        fix: r#"
            let x : f64 = divide(1.0, 0.0)?;           // pass the error on
            let y : f64 = divide(1.0, 0.0) catch 0.0;  // or use a fallback value
        "#,
        see_also: [E0311],
    }

    E0311 {
        title: "error used in a function that cannot fail",
        summary: "`?` or `fail` is used in a function without an error type, \
                  or with a different error type.",
        erroneous: r#"
            fn half(x : i32) -> i32 {
                fail "negative";
            }
        "#,
        why: "Only functions declared with `-> Type ! Error` can fail, and `?` can only \
              pass on an error of the same type.",
        fix: r#"
            fn half(x : i32) -> i32 ! str {
                if x < 0 { fail "negative"; }
                x / 2
            }
        "#,
        see_also: [E0310],
    }

    E0312 {
        title: "header does not match definition",
        summary: "A function is declared in a header (`.xrh`) with a different signature \
                  than its definition.",
        erroneous: r#"
            // math.xrh
            public fn add(a : i32, b : i32) -> i32;
            // math.xro
            public fn add(a : i64, b : i64) -> i64 = a + b;
        "#,
        why: "Code that includes the header is compiled against the declaration. \
              If the definition differs, the program would call the function \
              with the wrong types.",
        fix: r#"
            // math.xrh
            public fn add(a : i64, b : i64) -> i64;
        "#,
        see_also: [E0202],
    }

    // ======================= instrukcje i program =======================

    E0400 {
        title: "assignment to immutable variable",
        summary: "A variable declared without `mut` is assigned a new value.",
        erroneous: r#"
            let count : i32 = 0;
            count += 1;
        "#,
        why: "Variables are immutable by default, so a value cannot change unexpectedly. \
              Declare the variable with `let mut` if it really needs to change.",
        fix: r#"
            let mut count : i32 = 0;
            count += 1;
        "#,
        see_also: [E0401],
    }

    E0401 {
        title: "invalid assignment target",
        summary: "The left side of `=` is not something that can be assigned to.",
        erroneous: r#"
            1 = x;
            f() = 2;
        "#,
        why: "Only variables, their fields (`p.x`) and array elements (`a[i]`) can be assigned.",
        fix: r#"
            x = 1;
        "#,
        see_also: [E0400],
    }

    E0402 {
        title: "`break` or `continue` outside a loop",
        summary: "`break` or `continue` is used where there is no loop to leave or continue.",
        erroneous: r#"
            fn f() -> unit {
                break;
            }
        "#,
        why: "`break` ends the innermost `for` or `while` loop and `continue` starts its next \
              iteration. Outside a loop they have no meaning; use `return` to leave a function.",
        fix: r#"
            fn f() -> unit {
                return;
            }
        "#,
        see_also: [],
    }

    E0403 {
        title: "statement outside a function",
        summary: "A statement such as `let` or a function call appears at the top level of a file.",
        erroneous: r#"
            let x : i32 = 1;
            fn main() -> unit {}
        "#,
        why: "Code runs only inside functions, starting from `main`. At the top level of a file \
              only items are allowed: functions, structs, `impl`, `const`, `use`, `#included`.",
        fix: r#"
            const X : i32 = 1;
            fn main() -> unit {
                let x : i32 = 1;
            }
        "#,
        see_also: [E0407],
    }

    E0404 {
        title: "non-exhaustive match",
        summary: "A `match` does not cover every possible value.",
        erroneous: r#"
            let name : str = match n {
                0 => "zero",
                1 => "one",
            };
        "#,
        why: "A `match` must produce a value for every input. Add a last arm with `_` \
              (or a variable name) that catches all remaining values.",
        fix: r#"
            let name : str = match n {
                0 => "zero",
                1 => "one",
                _ => "many",
            };
        "#,
        see_also: [],
    }

    E0405 {
        title: "`else` block does not leave the function",
        summary: "The `else` block of `where ... else` can finish normally.",
        erroneous: r#"
            fn port(text : str)
                where n : u16 = parse_port(text) else { print("bad"); }
                -> u16
            { n }
        "#,
        why: "The `else` block runs when the value is missing, so there is nothing to bind \
              to the name afterwards. The block must leave the function with `return` or `fail`.",
        fix: r#"
            fn port(text : str)
                where n : u16 = parse_port(text) else { return 80; }
                -> u16
            { n }
        "#,
        see_also: [E0310],
    }

    E0406 {
        title: "impure call in a pure function",
        summary: "A `pure` function calls a function that is not `pure`.",
        erroneous: r#"
            pure fn double(x : i32) -> i32 {
                print(x);
                x * 2
            }
        "#,
        why: "A `pure` function has no side effects: its result depends only on its arguments. \
              It may therefore only call other `pure` functions.",
        fix: r#"
            pure fn double(x : i32) -> i32 = x * 2;
        "#,
        see_also: [],
    }

    E0407 {
        title: "missing `main` function",
        summary: "A program has no `main` function in its main file.",
        erroneous: r#"
            // main.xore
            fn start() -> unit {}
        "#,
        why: "Execution starts at `main` in the file passed to `xore build`. \
              To build a library without `main`, use `xore build --lib`.",
        fix: r#"
            fn main() -> unit {}
        "#,
        see_also: [E0408],
    }

    E0408 {
        title: "invalid `main` signature",
        summary: "`main` has parameters or an unsupported return type.",
        erroneous: r#"
            fn main(args : str) -> f64 {}
        "#,
        why: "`main` takes no parameters and returns `unit` or `i32` (the exit code), \
              optionally with an error type: `-> unit ! str`. An error returned from \
              `main` is printed and the program exits with code 1.",
        fix: r#"
            fn main() -> unit ! str {}
        "#,
        see_also: [E0407],
    }

    E0409 {
        title: "feature not supported yet",
        summary: "The program uses a part of the language that the compiler cannot translate yet.",
        erroneous: r#"
            fn first_of<T>(items : [T]) -> T? { ... }    // generics are not compiled yet
        "#,
        why: "The xore syntax is larger than what the code generator supports today. \
              The parser accepts the whole language, but generics, traits, closures, enums, \
              optionals, tuples, maps, async and currying are not translated to machine code yet.",
        fix: r#"
            fn first_i32(items : [i32; 3]) -> i32 = items[0];
        "#,
        see_also: [],
    }

    E0410 {
        title: "`std` is not available",
        summary: "Code that needs the standard library is built for a target without an \
                  operating system (`.elf` or `.bin`).",
        erroneous: r#"
            // xore build main.xore --emit bin
            fn main() -> i32 {
                print("hi");      // printing needs an operating system
                0
            }
        "#,
        why: "Freestanding outputs (`.elf`, `.bin`) run without an operating system, so only \
              `core` is available. `std` (printing, files, process exit) needs the operating \
              system and is available only in normal executables.",
        fix: r#"
            // xore build main.xore --emit exe
            fn main() -> i32 {
                print("hi");
                0
            }
        "#,
        see_also: [],
    }

    E0411 {
        title: "invalid argument name",
        summary: "A named argument does not match any parameter, or a parameter is given twice.",
        erroneous: r#"
            fn greet(name : str, greeting : str = "Hej") -> unit {}
            greet("Ala", greting: "Cześć");
        "#,
        why: "Named arguments are matched to parameters by name, so the name must be \
              exactly a parameter's name, and every parameter gets at most one value.",
        fix: r#"
            greet("Ala", greeting: "Cześć");
        "#,
        see_also: [E0306],
    }

    E0412 {
        title: "invalid `mut` argument",
        summary: "A `mut` parameter gets something that is not a mutable variable, or the same variable twice.",
        erroneous: r#"
            fn bump(mut counter : i32) -> unit { counter += 1; }
            let count : i32 = 0;
            bump(count);
            bump(5);
        "#,
        why: "A `mut` parameter borrows a place of the caller and may change it, so the \
              caller must pass a variable (or its field or element) declared with `mut`. \
              While a function changes that variable, no other argument may see it too.",
        fix: r#"
            let mut count : i32 = 0;
            bump(count);
        "#,
        see_also: [E0400],
    }

    E0413 {
        title: "use of a moved value",
        summary: "A variable is used after its value was moved somewhere else.",
        erroneous: r#"
            let names : [str] = ["Ala", "Ola"];
            let copy : [str] = names;   // the list moves to `copy`
            print(names.len());         // `names` has no value now
        "#,
        why: "A value that owns a list has exactly one owner. Assigning it to another variable, \
              returning it or passing it to an `own` parameter moves it: the old variable no \
              longer has a value, so the list is freed exactly once.",
        fix: r#"
            let names : [str] = ["Ala", "Ola"];
            let copy : [str] = names.clone();
            print(names.len());
        "#,
        see_also: [E0414],
    }

    E0414 {
        title: "cannot move this value",
        summary: "A value is moved out of a place that does not own it alone.",
        erroneous: r#"
            fn first(items : [[i32]]) -> [i32] {
                items[0]    // the element belongs to `items`
            }
        "#,
        why: "Only a variable that owns a value can give it away. A borrowed parameter, a field \
              or an element of a list still belong to someone else, so moving them would leave \
              a hole there.",
        fix: r#"
            fn first(items : [[i32]]) -> [i32] {
                items[0].clone()
            }
        "#,
        see_also: [E0413],
    }

    E0415 {
        title: "value changed while borrowed",
        summary: "A list is changed while a loop or `match` reads it, or through a borrowed parameter.",
        erroneous: r#"
            for item in items {
                items.push(item);
            }
        "#,
        why: "`for` and `match` read the elements of the list in place. Changing the list at the \
              same time could free the memory they are reading.",
        fix: r#"
            let mut more : [i32] = [];
            for item in items {
                more.push(item);
            }
        "#,
        see_also: [E0413],
    }

    // ======================= budowanie =======================

    E0500 {
        title: "linking failed",
        summary: "The system linker could not create the executable.",
        erroneous: r#"
            extern fn missing_function() -> i32;     // no library defines it
        "#,
        why: "After compiling, xore links the object file into an executable with the system \
              linker (`cc` for normal executables, `ld.lld` for `.elf` and `.bin`). The linker \
              output above shows what went wrong; usually an `extern fn` has no definition.",
        fix: r#"
            // link only functions that exist in the C library or in your own code
            extern fn abs(n : i32) -> i32;
        "#,
        see_also: [E0501],
    }

    E0501 {
        title: "code generation failed",
        summary: "LLVM could not generate machine code for the requested target.",
        erroneous: r#"
            // xore build main.xore --target unknown-cpu-none
        "#,
        why: "The target triple must name an architecture LLVM was built with, \
              e.g. `x86_64-linux-gnu`, `aarch64-linux-gnu` or `riscv64-unknown-elf`.",
        fix: r#"
            // xore build main.xore --target aarch64-linux-gnu
        "#,
        see_also: [E0500],
    }

}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_unique() {
        for (index, error) in ALL.iter().enumerate() {
            assert!(
                ALL[index + 1..]
                    .iter()
                    .all(|other| other.code != error.code),
                "duplicate {}",
                error.code
            );
        }
    }

    #[test]
    fn see_also_points_to_existing_codes() {
        for error in ALL {
            for other in error.explanation.see_also {
                assert!(
                    lookup(other).is_some(),
                    "{} refers to unknown {other}",
                    error.code
                );
            }
        }
    }

    #[test]
    fn lookup_accepts_different_spellings() {
        assert_eq!(lookup("E0101").unwrap().code, "E0101");
        assert_eq!(lookup("e0101").unwrap().code, "E0101");
        assert_eq!(lookup("0101").unwrap().code, "E0101");
        assert!(lookup("E9999").is_none());
    }
}
