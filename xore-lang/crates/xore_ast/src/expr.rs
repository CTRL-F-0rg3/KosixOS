//! Wyrażenia, bloki i instrukcje. W xore prawie wszystko jest wyrażeniem.

use xore_span::Span;

use crate::{Const, Ident, Param, Path, Pattern, Type};

#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    // ----- literały -----
    Int(u128),
    Float(f64),
    Str(String),
    /// `f"Witaj, {name}!"` — kawałki tekstu i wartości, które trafią do napisu.
    Format(Vec<FormatPart>),
    Char(char),
    Bool(bool),
    /// `()`
    Unit,

    // ----- nazwy i złożone wartości -----
    /// `x`, `json::parse`, `Shape::Circle`, `max_of<i32>`.
    Path(Path),
    /// `(1, "dwa", 3.0)`
    Tuple(Vec<Expr>),
    /// `[1, 2, 3]`
    Array(Vec<Expr>),
    /// `[0; 8]`
    ArrayRepeat {
        value: Box<Expr>,
        count: Box<Expr>,
    },
    /// `{ "a": 1, "b": 2 }`
    Map(Vec<MapEntry>),
    /// `Point { x: 1.0, y }` albo `Point { x: 5.0, ..p }`
    StructLiteral {
        path: Path,
        fields: Vec<FieldInit>,
        base: Option<Box<Expr>>,
    },
    /// `{ ... }`
    Block(Block),

    // ----- operatory -----
    Unary {
        op: UnaryOp,
        operand: Box<Expr>,
    },
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    /// `a..b` albo `a..=b`
    Range {
        start: Box<Expr>,
        end: Box<Expr>,
        inclusive: bool,
    },
    /// `x as f64`
    Cast {
        value: Box<Expr>,
        ty: Type,
    },

    // ----- wywołania i dostęp -----
    /// `f(a, b)`, także z nazwanymi argumentami: `load(path, mode: Strict)`
    Call {
        callee: Box<Expr>,
        arguments: Vec<Argument>,
    },
    /// `x.to_str()`, `"1".parse<i32>()`, `maybe?.abs()` (`optional == true`)
    MethodCall {
        receiver: Box<Expr>,
        method: Ident,
        generics: Vec<Type>,
        arguments: Vec<Argument>,
        optional: bool,
    },
    /// `p.x`, `maybe?.x` (`optional == true`)
    Field {
        object: Box<Expr>,
        field: Ident,
        optional: bool,
    },
    /// `tup.0`
    TupleField {
        object: Box<Expr>,
        index: u32,
    },
    /// `arr[0]`, `arr[1..4]`
    Index {
        object: Box<Expr>,
        index: Box<Expr>,
    },
    /// `wynik?` — przekaż błąd albo `none` dalej
    Try(Box<Expr>),
    /// `await zadanie`
    Await(Box<Expr>),

    // ----- sterowanie -----
    /// `if a { } elif b { } else { }` — `else if` i `elif` znaczą to samo
    If {
        branches: Vec<IfBranch>,
        else_block: Option<Block>,
    },
    Match {
        scrutinee: Box<Expr>,
        arms: Vec<MatchArm>,
    },
    For {
        pattern: Pattern,
        iterable: Box<Expr>,
        body: Block,
    },
    While {
        condition: Box<Expr>,
        body: Block,
    },
    /// `|n : i32| -> i32 { n * 2 }`, `|n| n + 1`
    Closure {
        parameters: Vec<Param>,
        returns: Option<Type>,
        body: Box<Expr>,
    },
    Return(Option<Box<Expr>>),
    /// `fail "komunikat"` — zakończ funkcję błędem
    Fail(Box<Expr>),
    Break,
    Continue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    /// `-x`
    Negate,
    /// `not x`
    Not,
    /// `~x`
    BitNot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
    /// `**`
    Power,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    /// `and`
    And,
    /// `or`
    Or,
    BitAnd,
    BitOr,
    BitXor,
    ShiftLeft,
    ShiftRight,
    /// `??` — wartość domyślna dla `none`
    Coalesce,
    /// `|>`
    Pipe,
    /// `catch` — wartość zastępcza przy błędzie
    Catch,
}

impl BinaryOp {
    pub fn symbol(self) -> &'static str {
        match self {
            BinaryOp::Add => "+",
            BinaryOp::Subtract => "-",
            BinaryOp::Multiply => "*",
            BinaryOp::Divide => "/",
            BinaryOp::Remainder => "%",
            BinaryOp::Power => "**",
            BinaryOp::Equal => "==",
            BinaryOp::NotEqual => "!=",
            BinaryOp::Less => "<",
            BinaryOp::LessEqual => "<=",
            BinaryOp::Greater => ">",
            BinaryOp::GreaterEqual => ">=",
            BinaryOp::And => "and",
            BinaryOp::Or => "or",
            BinaryOp::BitAnd => "&",
            BinaryOp::BitOr => "|",
            BinaryOp::BitXor => "^",
            BinaryOp::ShiftLeft => "<<",
            BinaryOp::ShiftRight => ">>",
            BinaryOp::Coalesce => "??",
            BinaryOp::Pipe => "|>",
            BinaryOp::Catch => "catch",
        }
    }
}

/// Argument wywołania; `name` jest ustawione dla nazwanych argumentów (`mode: Strict`).
#[derive(Debug, Clone, PartialEq)]
pub struct Argument {
    pub name: Option<Ident>,
    pub value: Expr,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MapEntry {
    pub key: Expr,
    pub value: Expr,
}

/// Pole w literale struktury: `x: 1.0` albo skrót `x` (gdy `value == None`).
#[derive(Debug, Clone, PartialEq)]
pub struct FieldInit {
    pub name: Ident,
    pub value: Option<Expr>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IfBranch {
    pub condition: Expr,
    pub body: Block,
}

/// `wzorzec if warunek => wartość`
#[derive(Debug, Clone, PartialEq)]
pub struct MatchArm {
    pub pattern: Pattern,
    pub guard: Option<Expr>,
    pub body: Expr,
    pub span: Span,
}

/// Blok `{ instrukcje; wartość }`. Ostatnie wyrażenie bez `;` (`tail`) jest wartością bloku.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub statements: Vec<Stmt>,
    pub tail: Option<Box<Expr>>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StmtKind {
    Let(Let),
    Const(Const),
    /// `x = 1;`, `counter += 1;`
    Assign {
        target: Expr,
        op: AssignOp,
        value: Expr,
    },
    /// Wyrażenie użyte jako instrukcja, np. `print(x);` albo `if ... { }`.
    Expr(Expr),
}

/// `let [mut] wzorzec [: Typ] = wartość;`
#[derive(Debug, Clone, PartialEq)]
pub struct Let {
    pub mutable: bool,
    pub pattern: Pattern,
    /// Brak typu przepuszcza parser; analiza semantyczna wymaga go (wszystkie typy jawne).
    pub ty: Option<Type>,
    pub value: Expr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssignOp {
    Assign,
    Add,
    Subtract,
    Multiply,
    Divide,
    Remainder,
    BitAnd,
    BitOr,
    BitXor,
    ShiftLeft,
    ShiftRight,
}

impl AssignOp {
    pub fn symbol(self) -> &'static str {
        match self {
            AssignOp::Assign => "=",
            AssignOp::Add => "+=",
            AssignOp::Subtract => "-=",
            AssignOp::Multiply => "*=",
            AssignOp::Divide => "/=",
            AssignOp::Remainder => "%=",
            AssignOp::BitAnd => "&=",
            AssignOp::BitOr => "|=",
            AssignOp::BitXor => "^=",
            AssignOp::ShiftLeft => "<<=",
            AssignOp::ShiftRight => ">>=",
        }
    }
}

/// Kawałek napisu `f"..."`.
#[derive(Debug, Clone, PartialEq)]
pub enum FormatPart {
    /// Zwykły tekst (sekwencje ucieczki już rozwinięte).
    Text(String),
    /// Wartość z `{...}`.
    Value(Expr),
}
