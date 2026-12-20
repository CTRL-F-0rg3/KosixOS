//! Elementy najwyższego poziomu: funkcje, struktury, enumy, traity, `use`, `#included`...

use xore_span::Span;

use crate::{Block, Expr, Ident, Path, Pattern, Stmt, Type};

/// Cały plik źródłowy.
#[derive(Debug, Clone, PartialEq)]
pub struct Module {
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub kind: ItemKind,
    pub visibility: Visibility,
    pub span: Span,
}

/// Domyślnie wszystko jest prywatne; `public` udostępnia na zewnątrz modułu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Visibility {
    #[default]
    Private,
    Public,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ItemKind {
    Use(Use),
    Include(Include),
    Function(Function),
    Struct(Struct),
    Enum(Enum),
    Trait(Trait),
    Impl(Impl),
    TypeAlias(TypeAlias),
    Const(Const),
    /// Instrukcja poza funkcją (np. `let` na poziomie pliku). Analiza semantyczna zdecyduje,
    /// gdzie jest dozwolona.
    Statement(Stmt),
}

// ---------- moduły ----------

/// `use crate::models::User;` albo `use import json;`
#[derive(Debug, Clone, PartialEq)]
pub struct Use {
    pub source: UseSource,
    pub tree: UseTree,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UseSource {
    /// `use crate::...` — kod tego projektu
    Crate,
    /// `use import ...` — biblioteka z katalogu `lib/`
    Library,
}

/// `models::User`, `utils::{math, strings}`, `config as cfg`
#[derive(Debug, Clone, PartialEq)]
pub struct UseTree {
    pub prefix: Vec<Ident>,
    pub kind: UseTreeKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum UseTreeKind {
    /// Pojedynczy element, opcjonalnie pod inną nazwą (`as`).
    Single { alias: Option<Ident> },
    /// `{ a, b::c, d as e }`
    Group(Vec<UseTree>),
}

/// `#included <"plik.xrh">;` albo `#included { ... };` — dołączenie nagłówków.
#[derive(Debug, Clone, PartialEq)]
pub struct Include {
    pub targets: Vec<IncludeTarget>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum IncludeTarget {
    /// Ścieżka do pliku w cudzysłowie: `"math.xrh"`.
    File { path: String, span: Span },
    /// Ścieżka modułu: `math::vector`.
    Module(Path),
}

// ---------- funkcje ----------

#[derive(Debug, Clone, PartialEq)]
pub struct Function {
    pub modifiers: FunctionModifiers,
    pub name: Ident,
    pub generics: Vec<GenericParam>,
    pub form: FunctionForm,
}

/// Modyfikatory przed `fn`, np. `public pure fn`, `const fn`, `extern fn`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FunctionModifiers {
    pub is_pure: bool,
    pub is_const: bool,
    pub is_inline: bool,
    pub is_async: bool,
    pub is_extern: bool,
}

impl FunctionModifiers {
    pub fn any(self) -> bool {
        self != FunctionModifiers::default()
    }
}

// Różnica rozmiarów wariantów nie ma znaczenia: każda funkcja ma tylko jeden taki obiekt.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum FunctionForm {
    /// Zwykła funkcja: `fn nazwa(parametry) [klauzule] -> Typ { ciało }`.
    Single(FunctionDefinition),
    /// Funkcja wieloklauzulowa: `fn fib | (0) -> u64 = 0; | (n : u64) -> u64 = ...;`
    Clauses(Vec<FunctionClause>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct FunctionDefinition {
    /// Listy parametrów. Zwykle jedna; więcej przy curryingu: `fn mul(a : i32)(b : i32)`.
    pub parameter_lists: Vec<Vec<Param>>,
    /// `...` na końcu parametrów: dalsze argumenty dowolnego typu (tylko `extern fn`, np. `printf`).
    pub variadic: bool,
    /// Klauzule między parametrami a `->`: guardy, kontrakty, `where`.
    pub header: Vec<HeaderClause>,
    pub returns: ReturnType,
    pub body: FunctionBody,
}

/// Jedna klauzula funkcji wieloklauzulowej: `| (wzorce) -> Typ = wartość;`
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionClause {
    pub parameters: Vec<Param>,
    pub returns: ReturnType,
    pub body: FunctionBody,
    pub span: Span,
}

/// Parametr funkcji albo domknięcia.
#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    /// Zwykle nazwa (`Binding`); w funkcjach wieloklauzulowych dowolny wzorzec, np. `0`.
    pub pattern: Pattern,
    /// Jak funkcja dostaje wartość: pożycza ją, pożycza do zmiany (`mut`) albo przejmuje (`own`).
    pub mode: ParamMode,
    pub ty: Option<Type>,
    /// Wartość domyślna: `greeting : str = "Hej"`.
    pub default: Option<Expr>,
    pub span: Span,
}

/// Tryb parametru — kto jest właścicielem przekazanej wartości.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ParamMode {
    /// `x : T` — funkcja pożycza wartość tylko do odczytu; po wywołaniu wywołujący ma ją dalej.
    #[default]
    Borrow,
    /// `mut x : T` — funkcja pożycza miejsce wywołującego i może je zmienić.
    Mut,
    /// `own x : T` — funkcja przejmuje wartość; wywołujący nie może jej już użyć.
    Own,
}

/// `-> Typ` albo `-> Typ ! TypBłędu`.
#[derive(Debug, Clone, PartialEq)]
pub struct ReturnType {
    pub ty: Type,
    pub error: Option<Type>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FunctionBody {
    /// `{ ... }`
    Block(Block),
    /// `= wyrażenie;`
    Expr(Expr),
    /// `;` — tylko deklaracja (`extern fn`, metoda w traicie, nagłówek `.xrh`).
    None,
}

/// Klauzula nagłówka funkcji. Kolejność w kodzie: guardy → kontrakty → `where`.
#[derive(Debug, Clone, PartialEq)]
pub enum HeaderClause {
    /// `if (warunek) { ... }` albo `else if (warunek) { ... }` — wczesne wyjście przed ciałem.
    Guard { condition: Expr, body: Block },
    /// `requires (warunek)` — warunek na wejściu.
    Requires(Expr),
    /// `ensures (|wynik| warunek)` — warunek na wyjściu.
    Ensures(Expr),
    /// `where nazwa : Typ = wartość [else { ... }]`
    WhereValue {
        name: Ident,
        ty: Type,
        value: Expr,
        otherwise: Option<Block>,
    },
    /// `where T : Ord + Eq`
    WhereBound { parameter: Ident, bounds: Vec<Path> },
}

/// `T` albo `T : Ord` w `<...>`.
#[derive(Debug, Clone, PartialEq)]
pub struct GenericParam {
    pub name: Ident,
    pub bounds: Vec<Path>,
}

// ---------- typy danych ----------

#[derive(Debug, Clone, PartialEq)]
pub struct Struct {
    pub name: Ident,
    pub generics: Vec<GenericParam>,
    pub fields: Vec<Field>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub visibility: Visibility,
    pub name: Ident,
    pub ty: Type,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Enum {
    pub name: Ident,
    pub generics: Vec<GenericParam>,
    pub variants: Vec<Variant>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Variant {
    pub name: Ident,
    pub kind: VariantKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum VariantKind {
    /// `Empty`
    Unit,
    /// `Rect(f64, f64)`
    Tuple(Vec<Type>),
    /// `Move { x : i32, y : i32 }`
    Struct(Vec<Field>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Trait {
    pub name: Ident,
    pub generics: Vec<GenericParam>,
    pub items: Vec<Item>,
}

/// `impl Typ { ... }` albo `impl Trait for Typ { ... }`
#[derive(Debug, Clone, PartialEq)]
pub struct Impl {
    pub generics: Vec<GenericParam>,
    pub trait_path: Option<Path>,
    pub self_type: Type,
    pub items: Vec<Item>,
}

/// `type Id = u64;`
#[derive(Debug, Clone, PartialEq)]
pub struct TypeAlias {
    pub name: Ident,
    pub generics: Vec<GenericParam>,
    pub ty: Type,
}

/// `const MAX_SIZE : usize = 1024;`
#[derive(Debug, Clone, PartialEq)]
pub struct Const {
    pub name: Ident,
    pub ty: Option<Type>,
    pub value: Expr,
}
