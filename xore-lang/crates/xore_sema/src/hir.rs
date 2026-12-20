//! HIR — typowane drzewo programu po analizie semantycznej.
//!
//! W odróżnieniu od AST wszystko jest tu już rozstrzygnięte: każda nazwa wskazuje
//! konkretną zmienną (`LocalId`) albo funkcję (`FunctionId`), każde wyrażenie ma typ,
//! a wygodne konstrukcje są rozpisane na prostsze (np. `a |> f(b)` to `f(a, b)`,
//! guardy funkcji to zwykłe `if`). Generator kodu korzysta tylko z HIR.

pub use xore_ast::{BinaryOp, ParamMode, UnaryOp};
use xore_span::Span;

use crate::types::Type;

pub type FunctionId = usize;
pub type StructId = usize;
pub type EnumId = usize;
pub type LocalId = usize;
pub type ModuleId = usize;

pub struct Program {
    pub modules: Vec<ModuleInfo>,
    pub structs: Vec<StructDef>,
    pub enums: Vec<EnumDef>,
    pub functions: Vec<Function>,
    /// Funkcja `main` (brak przy budowaniu biblioteki).
    pub entry: Option<Entry>,
    /// Funkcje biblioteki `std` potrzebne generatorowi kodu (brak bez `std`).
    pub lang: LangItems,
}

pub struct ModuleInfo {
    /// Np. `["app", "models"]`.
    pub path: Vec<String>,
    /// Czy to kod projektu (a nie biblioteki).
    pub is_crate: bool,
    /// Czy moduł ma tylko nagłówek (jego funkcje są zdefiniowane gdzie indziej).
    pub is_header: bool,
}

pub struct StructDef {
    pub name: String,
    /// Nazwa w LLVM, np. `app.Point`.
    pub symbol: String,
    pub fields: Vec<FieldDef>,
}

pub struct EnumDef {
    pub name: String,
    /// Nazwa w LLVM, np. `app.Shape`.
    pub symbol: String,
    pub variants: Vec<VariantDef>,
}

impl EnumDef {
    /// Czy żaden wariant nie niesie danych (wtedy enum można porównywać `==`).
    pub fn is_fieldless(&self) -> bool {
        self.variants
            .iter()
            .all(|variant| variant.fields.is_empty())
    }
}

/// Wariant enuma: `Circle(f64)` ma jedno pole, `Empty` — żadnego.
pub struct VariantDef {
    pub name: String,
    pub fields: Vec<Type>,
}

pub struct FieldDef {
    pub name: String,
    pub ty: Type,
}

pub struct Function {
    pub name: String,
    /// Nazwa symbolu w pliku obiektowym, np. `app.models.User.new`, a dla `extern fn` — nazwa z C.
    pub symbol: String,
    pub module: ModuleId,
    pub parameters: Vec<Type>,
    /// Tryb każdego parametru (ta sama długość co `parameters`):
    /// zwykły (pożyczony do odczytu), `mut` (wskaźnik na miejsce wywołującego) albo `own`.
    pub modes: Vec<ParamMode>,
    pub returns: Type,
    /// Typ błędu dla funkcji `-> T ! E`.
    pub error: Option<Type>,
    /// Ciało; `None` dla `extern fn` i deklaracji z nagłówków.
    pub body: Option<Body>,
    pub is_extern: bool,
    pub is_variadic: bool,
    pub is_inline: bool,
    pub is_pure: bool,
    pub is_public: bool,
    pub span: Span,
}

impl Function {
    /// Typ wyniku wywołania: `T` albo `T ! E`.
    pub fn call_type(&self) -> Type {
        match &self.error {
            Some(error) => Type::Fallible(Box::new(self.returns.clone()), Box::new(error.clone())),
            None => self.returns.clone(),
        }
    }
}

pub struct Body {
    /// Wszystkie zmienne funkcji (parametry, `let`, zmienne pętli, dopasowań).
    pub locals: Vec<Local>,
    /// Zmienne parametrów, w kolejności.
    pub parameters: Vec<LocalId>,
    pub block: Block,
    /// `ensures (|wynik| warunek)` — sprawdzane przy każdym poprawnym wyjściu z funkcji.
    pub ensures: Option<Ensures>,
}

pub struct Local {
    pub name: String,
    pub ty: Type,
    pub mutable: bool,
    pub ownership: Ownership,
}

/// Czy zmienna jest właścicielem swojej wartości.
///
/// Ma to znaczenie tylko dla typów z listą `[T]` (`Type::is_owned`): wartość właściciela
/// można przenieść (`let b = a`), a na końcu zasięgu jest zwalniana. Pożyczona wartość należy
/// do kogoś innego — nie wolno jej przenieść ani zwolnić (trzeba ją skopiować: `.clone()`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ownership {
    /// `let`, `where`, parametr `own`
    Owned,
    /// zwykły parametr, zmienna pętli `for`, nazwa z wzorca w `match`
    Borrowed,
    /// parametr `mut` — miejsce wywołującego; można je zmieniać, ale nie przenieść
    MutBorrowed,
    /// zmienna pomocnicza kompilatora (np. `..base` w strukturze), z której pola są
    /// przenoszone po kolei; nie jest zwalniana
    Temporary,
}

pub struct Ensures {
    /// Zmienna, pod którą widoczny jest wynik funkcji.
    pub result: LocalId,
    pub condition: Expr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryReturn {
    /// `fn main() -> unit` — kod wyjścia 0
    Unit,
    /// `fn main() -> i32` — wynik to kod wyjścia
    ExitCode,
}

pub struct Entry {
    pub function: FunctionId,
    pub returns: EntryReturn,
    /// `main` z `! str`: błąd jest wypisywany, a program kończy się kodem 1.
    pub fallible: bool,
}

#[derive(Default)]
pub struct LangItems {
    /// `std::rt::panic(message : str)` — błąd w czasie działania (np. indeks poza tablicą).
    pub panic: Option<FunctionId>,
    /// `std::rt::main_failed(message : str) -> i32` — obsługa błędu zwróconego z `main`.
    pub main_failed: Option<FunctionId>,
}

// ---------- wyrażenia ----------

#[derive(Debug, Clone)]
pub struct Expr {
    pub kind: ExprKind,
    pub ty: Type,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub enum ExprKind {
    /// Liczba całkowita (wartość bezwzględna; minus to osobny `Unary`).
    Int(u128),
    Float(f64),
    Bool(bool),
    Char(char),
    Str(String),
    /// `f"..."` — sklejenie kawałków (każdy to już `str`) w nowy napis.
    Format(Vec<Expr>),
    Unit,

    Local(LocalId),
    /// Przeniesienie wartości zmiennej (ustawia analiza własności zamiast `Local`):
    /// zmienna przestaje być właścicielem i nie zostanie zwolniona na końcu zasięgu.
    Move(LocalId),
    Call {
        function: FunctionId,
        arguments: Vec<Expr>,
    },
    Unary {
        op: UnaryOp,
        operand: Box<Expr>,
    },
    /// Bez `|>`, `??` i `catch` — te są rozpisane inaczej.
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    /// Konwersja `as` do typu tego wyrażenia.
    Cast(Box<Expr>),

    /// Wartość struktury; pola w kolejności z definicji.
    Struct {
        id: StructId,
        fields: Vec<Expr>,
    },
    /// Wariant enuma, np. `Shape::Circle(2.0)`.
    Variant {
        id: EnumId,
        variant: usize,
        fields: Vec<Expr>,
    },
    Field {
        object: Box<Expr>,
        index: usize,
    },
    Array(Vec<Expr>),
    ArrayRepeat {
        value: Box<Expr>,
        count: u64,
    },
    /// Element tablicy `[T; N]` albo listy `[T]`.
    Index {
        array: Box<Expr>,
        index: Box<Expr>,
    },
    /// `[a, b, c]` jako lista `[T]` (nowa pamięć na stercie).
    List(Vec<Expr>),
    /// `lista.len()`
    ListLen(Box<Expr>),
    /// `lista.push(x)` — `list` to miejsce (zmienna `mut`, pole...).
    ListPush {
        list: Box<Expr>,
        value: Box<Expr>,
    },
    /// `lista.pop()` — ostatni element (`T?`), `none` dla pustej listy.
    ListPop(Box<Expr>),
    /// Nowa wartość z listami, której nikt nie przejmuje, bo jest tylko czytana
    /// (np. `make().len()`, `f(make())` dla zwykłego parametru). Ustawia analiza własności;
    /// wartość jest zwalniana na końcu instrukcji.
    Temporary(Box<Expr>),
    /// `x.clone()` — głęboka kopia (nowe listy z kopiami elementów).
    Clone(Box<Expr>),
    /// `some(x)`
    Some(Box<Expr>),
    /// `none` (typ z otoczenia)
    None,
    /// `opcja ?? zastępcza`
    OrElse {
        value: Box<Expr>,
        fallback: Box<Expr>,
    },
    /// `napis.len()`
    StrLen(Box<Expr>),
    /// `napis[i]` — bajt (`u8`) UTF-8 pod indeksem `i`.
    StrByte {
        text: Box<Expr>,
        index: Box<Expr>,
    },
    /// `napis[start..end]` — fragment napisu (bez kopiowania), indeksy w bajtach.
    StrSlice {
        text: Box<Expr>,
        start: Box<Expr>,
        end: Box<Expr>,
        inclusive: bool,
    },

    Block(Block),
    If {
        condition: Box<Expr>,
        then_block: Block,
        else_block: Option<Block>,
    },
    /// Dopasowanie kilku wartości naraz (zwykły `match` ma jedną; funkcje wieloklauzulowe — kilka).
    Match {
        scrutinees: Vec<Expr>,
        arms: Vec<MatchArm>,
    },
    While {
        condition: Box<Expr>,
        body: Block,
    },
    /// `for i in a..b` / `a..=b`
    ForRange {
        variable: LocalId,
        start: Box<Expr>,
        end: Box<Expr>,
        inclusive: bool,
        body: Block,
    },
    /// `for x in tablica` (tablica `[T; N]` albo lista `[T]`)
    ForArray {
        variable: LocalId,
        array: Box<Expr>,
        body: Block,
    },
    Break,
    Continue,
    Return(Option<Box<Expr>>),
    Fail(Box<Expr>),
    /// `wynik?` — przy błędzie kończy funkcję tym samym błędem.
    Try(Box<Expr>),
    /// `wynik catch zastępcza`
    Catch {
        value: Box<Expr>,
        fallback: Box<Expr>,
    },
    /// `x = v`, `x += v` (`op` dla przypisań złożonych).
    Assign {
        target: Place,
        op: Option<BinaryOp>,
        value: Box<Expr>,
    },
    /// Sprawdzenie w czasie działania (np. `requires`); przy `false` — panika z komunikatem.
    Assert {
        condition: Box<Expr>,
        message: String,
    },
}

#[derive(Debug, Clone)]
pub struct MatchArm {
    /// Po jednym wzorcu na każdą dopasowywaną wartość.
    pub patterns: Vec<Pattern>,
    pub guard: Option<Expr>,
    pub body: Expr,
}

#[derive(Debug, Clone)]
pub enum Pattern {
    Wildcard,
    Binding(LocalId),
    /// Porównanie z wartością stałą.
    Literal(Expr),
    Range {
        start: Box<Expr>,
        end: Box<Expr>,
        inclusive: bool,
    },
    /// `Shape::Circle(r)` — wariant enuma i wzorce jego pól.
    Variant {
        id: EnumId,
        variant: usize,
        fields: Vec<Pattern>,
    },
    /// `some(wzorzec)`
    Some(Box<Pattern>),
    /// `none`
    None,
    Or(Vec<Pattern>),
}

/// Miejsce w pamięci, do którego można przypisać.
#[derive(Debug, Clone)]
pub struct Place {
    pub kind: PlaceKind,
    pub ty: Type,
}

#[derive(Debug, Clone)]
pub enum PlaceKind {
    Local(LocalId),
    Field { base: Box<Place>, index: usize },
    Index { base: Box<Place>, index: Box<Expr> },
}

#[derive(Debug, Clone)]
pub struct Block {
    pub statements: Vec<Stmt>,
    pub tail: Option<Box<Expr>>,
    pub ty: Type,
    /// Zmienne-właściciele zadeklarowane w tym bloku, których wartości trzeba zwolnić
    /// przy wyjściu z bloku (jeśli nie zostały przeniesione).
    pub drops: Vec<LocalId>,
}

#[derive(Debug, Clone)]
pub enum Stmt {
    Let {
        local: LocalId,
        value: Expr,
    },
    /// `where x : T = wynik else { ... }` — przy błędzie wykonuje `otherwise` (które musi wyjść z funkcji).
    LetElse {
        local: LocalId,
        value: Expr,
        otherwise: Block,
    },
    Expr(Expr),
}
