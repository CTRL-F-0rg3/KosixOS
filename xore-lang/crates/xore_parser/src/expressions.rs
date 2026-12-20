//! Wyrażenia.
//!
//! Priorytety operatorów, od najsłabiej do najmocniej wiążącego:
//!
//! | poziom | operatory                       | przykład                      |
//! |--------|---------------------------------|-------------------------------|
//! | 1      | `\|>`                           | `xs \|> map(f) \|> sum()`     |
//! | 2      | `catch`                         | `divide(a, b) catch 0.0`      |
//! | 3      | `..` `..=`                      | `0..n + 1`                    |
//! | 4      | `??`                            | `maybe ?? 42`                 |
//! | 5      | `or`                            |                               |
//! | 6      | `and`                           |                               |
//! | 7      | `not` (przedrostek)             | `not a == b` → `not (a == b)` |
//! | 8      | `==` `!=` `<` `<=` `>` `>=`     |                               |
//! | 9      | `\|` (bitowe)                   |                               |
//! | 10     | `^`                             |                               |
//! | 11     | `&`                             |                               |
//! | 12     | `<<` `>>`                       |                               |
//! | 13     | `+` `-`                         |                               |
//! | 14     | `*` `/` `%`                     |                               |
//! | 15     | `as`                            | `a * b as f64` → `a * (b as f64)` |
//! | 16     | `-x` `~x`                       |                               |
//! | 17     | `**` (prawostronnie łączne)     | `-2 ** 2` → `-(2 ** 2)`       |
//! | 18     | `f()` `a[i]` `.x` `.m()` `?` `?.` `await` |                     |
//!
//! Operatory dwuargumentowe są łączne lewostronnie: `a - b - c` to `(a - b) - c`.

use xore_ast::{
    Argument, BinaryOp, Block, Expr, ExprKind, FieldInit, IfBranch, MapEntry, MatchArm, Param,
    ParamMode, Path, Type, UnaryOp,
};
use xore_lexer::{Keyword, TokenKind};
use xore_span::Span;

use crate::parser::{ParseResult, Parser};

const PIPE: u8 = 1;
const CATCH: u8 = 2;
const RANGE: u8 = 3;
const COALESCE: u8 = 4;
const OR: u8 = 5;
const AND: u8 = 6;
const COMPARISON: u8 = 8;
const BIT_OR: u8 = 9;
const BIT_XOR: u8 = 10;
const BIT_AND: u8 = 11;
const SHIFT: u8 = 12;
const ADDITION: u8 = 13;
const MULTIPLICATION: u8 = 14;

/// Operator stojący między dwoma wyrażeniami.
enum Infix {
    Binary(BinaryOp),
    Range { inclusive: bool },
}

/// Rozpoznaje operator dwuargumentowy i zwraca go razem z priorytetem.
fn infix_operator(kind: &TokenKind) -> Option<(Infix, u8)> {
    use BinaryOp::*;
    let binary = |op, precedence| Some((Infix::Binary(op), precedence));
    match kind {
        TokenKind::PipeGt => binary(Pipe, PIPE),
        TokenKind::Keyword(Keyword::Catch) => binary(Catch, CATCH),
        TokenKind::DotDot => Some((Infix::Range { inclusive: false }, RANGE)),
        TokenKind::DotDotEq => Some((Infix::Range { inclusive: true }, RANGE)),
        TokenKind::QuestionQuestion => binary(Coalesce, COALESCE),
        TokenKind::Keyword(Keyword::Or) => binary(Or, OR),
        TokenKind::Keyword(Keyword::And) => binary(And, AND),
        TokenKind::EqEq => binary(Equal, COMPARISON),
        TokenKind::NotEq => binary(NotEqual, COMPARISON),
        TokenKind::Lt => binary(Less, COMPARISON),
        TokenKind::Le => binary(LessEqual, COMPARISON),
        TokenKind::Gt => binary(Greater, COMPARISON),
        TokenKind::Ge => binary(GreaterEqual, COMPARISON),
        TokenKind::Pipe => binary(BitOr, BIT_OR),
        TokenKind::Caret => binary(BitXor, BIT_XOR),
        TokenKind::Amp => binary(BitAnd, BIT_AND),
        TokenKind::Shl => binary(ShiftLeft, SHIFT),
        TokenKind::Shr => binary(ShiftRight, SHIFT),
        TokenKind::Plus => binary(Add, ADDITION),
        TokenKind::Minus => binary(Subtract, ADDITION),
        TokenKind::Star => binary(Multiply, MULTIPLICATION),
        TokenKind::Slash => binary(Divide, MULTIPLICATION),
        TokenKind::Percent => binary(Remainder, MULTIPLICATION),
        _ => None,
    }
}

impl Parser {
    /// Dowolne wyrażenie.
    pub(crate) fn parse_expr(&mut self) -> ParseResult<Expr> {
        self.parse_binary(0)
    }

    /// Wyrażenie w warunku `if`/`while`/`match`/`for`: bez literałów struktur,
    /// bo `{` po warunku zaczyna blok.
    pub(crate) fn parse_condition(&mut self) -> ParseResult<Expr> {
        self.with_struct_literals(false, Self::parse_expr)
    }

    // ---------- operatory dwuargumentowe ----------

    /// Wyrażenie, w którym wszystkie operatory mają priorytet co najmniej `min_precedence`.
    fn parse_binary(&mut self, min_precedence: u8) -> ParseResult<Expr> {
        let left = self.parse_operand()?;
        self.parse_binary_rest(left, min_precedence)
    }

    /// Dokleja kolejne operatory do już sparsowanej lewej strony.
    pub(crate) fn parse_binary_rest(
        &mut self,
        mut left: Expr,
        min_precedence: u8,
    ) -> ParseResult<Expr> {
        while let Some((operator, precedence)) = infix_operator(self.kind()) {
            if precedence < min_precedence {
                break;
            }
            self.bump();
            // `precedence + 1`: prawa strona wiąże mocniej, więc `a - b - c` == `(a - b) - c`.
            let right = self.parse_binary(precedence + 1)?;
            let span = left.span.to(right.span);
            let kind = match operator {
                Infix::Binary(op) => ExprKind::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                Infix::Range { inclusive } => ExprKind::Range {
                    start: Box::new(left),
                    end: Box::new(right),
                    inclusive,
                },
            };
            left = Expr { kind, span };
        }
        Ok(left)
    }

    /// Argument operatora: `not x` albo wyrażenie z rzutowaniem.
    fn parse_operand(&mut self) -> ParseResult<Expr> {
        if self.at_keyword(Keyword::Not) {
            let start = self.bump().span;
            // `not` obejmuje porównanie: `not a == b` to `not (a == b)`.
            let operand = self.parse_binary(COMPARISON)?;
            return Ok(unary(UnaryOp::Not, operand, start));
        }
        let value = self.parse_unary()?;
        self.parse_cast_rest(value)
    }

    /// `x as f64` (można łączyć: `x as i64 as f64`).
    pub(crate) fn parse_cast_rest(&mut self, mut value: Expr) -> ParseResult<Expr> {
        while self.eat_keyword(Keyword::As) {
            let ty: Type = self.parse_type()?;
            let span = value.span.to(ty.span);
            value = Expr {
                kind: ExprKind::Cast {
                    value: Box::new(value),
                    ty,
                },
                span,
            };
        }
        Ok(value)
    }

    /// `-x`, `~x`.
    fn parse_unary(&mut self) -> ParseResult<Expr> {
        let op = match self.kind() {
            TokenKind::Minus => UnaryOp::Negate,
            TokenKind::Tilde => UnaryOp::BitNot,
            _ => return self.parse_power(),
        };
        let start = self.bump().span;
        let operand = self.parse_unary()?;
        Ok(unary(op, operand, start))
    }

    /// `a ** b`. Prawa strona to znowu `parse_unary`, więc `2 ** 3 ** 2` == `2 ** (3 ** 2)`
    /// i można pisać `2 ** -1`.
    fn parse_power(&mut self) -> ParseResult<Expr> {
        let base = self.parse_postfix()?;
        if !self.eat(&TokenKind::StarStar) {
            return Ok(base);
        }
        let exponent = self.parse_unary()?;
        let span = base.span.to(exponent.span);
        Ok(Expr {
            kind: ExprKind::Binary {
                op: BinaryOp::Power,
                left: Box::new(base),
                right: Box::new(exponent),
            },
            span,
        })
    }

    // ---------- przyrostki: wywołania, pola, indeksy, `?` ----------

    fn parse_postfix(&mut self) -> ParseResult<Expr> {
        if self.at_keyword(Keyword::Await) {
            let start = self.bump().span;
            let primary = self.parse_primary()?;
            // `await` obejmuje całe wywołanie, ale nie końcowe `?`:
            // `await get(url)?` znaczy `(await get(url))?`.
            let awaited = self.parse_postfix_operators(primary, false)?;
            let span = start.to(awaited.span);
            let expr = Expr {
                kind: ExprKind::Await(Box::new(awaited)),
                span,
            };
            return self.parse_postfix_operators(expr, true);
        }
        let primary = self.parse_primary()?;
        self.parse_postfix_operators(primary, true)
    }

    /// Dokleja `(...)`, `[...]`, `.pole`, `.metoda()`, `?.`, `?` do wyrażenia.
    pub(crate) fn parse_postfix_operators(
        &mut self,
        mut expr: Expr,
        allow_try: bool,
    ) -> ParseResult<Expr> {
        loop {
            let start = expr.span;
            let kind = match self.kind() {
                TokenKind::LParen => {
                    let arguments = self.parse_call_arguments()?;
                    ExprKind::Call {
                        callee: Box::new(expr),
                        arguments,
                    }
                }
                TokenKind::LBracket => {
                    let open = self.bump().span;
                    let index = self.with_struct_literals(true, Self::parse_expr)?;
                    self.expect_closing(&TokenKind::RBracket, open)?;
                    ExprKind::Index {
                        object: Box::new(expr),
                        index: Box::new(index),
                    }
                }
                TokenKind::Dot => {
                    self.bump();
                    self.parse_member(expr, false)?
                }
                TokenKind::QuestionDot => {
                    self.bump();
                    self.parse_member(expr, true)?
                }
                TokenKind::Question if allow_try => {
                    self.bump();
                    ExprKind::Try(Box::new(expr))
                }
                _ => return Ok(expr),
            };
            expr = Expr {
                kind,
                span: self.span_since(start),
            };
        }
    }

    /// Po kropce: `.0`, `.pole`, `.metoda(...)`, `.metoda<T>(...)`.
    fn parse_member(&mut self, object: Expr, optional: bool) -> ParseResult<ExprKind> {
        if let TokenKind::Int(index) = *self.kind() {
            self.bump();
            return Ok(ExprKind::TupleField {
                object: Box::new(object),
                index: index as u32,
            });
        }

        let name = self.expect_ident("a field or method name")?;
        let generics = self.try_generic_arguments_before_call().unwrap_or_default();

        if self.at(&TokenKind::LParen) {
            let arguments = self.parse_call_arguments()?;
            return Ok(ExprKind::MethodCall {
                receiver: Box::new(object),
                method: name,
                generics,
                arguments,
                optional,
            });
        }
        Ok(ExprKind::Field {
            object: Box::new(object),
            field: name,
            optional,
        })
    }

    /// `<T>` przed wywołaniem, np. `"1".parse<i32>()`. Bez `::` nie da się z góry odróżnić
    /// generyków od porównania (`a < b`), więc próbujemy: udaje się tylko wtedy,
    /// gdy po `>` stoi `(` albo `::`.
    fn try_generic_arguments_before_call(&mut self) -> Option<Vec<Type>> {
        if !self.at(&TokenKind::Lt) {
            return None;
        }
        self.try_parse(|parser| {
            let arguments = parser.parse_generic_arguments()?;
            if parser.at(&TokenKind::LParen) || parser.at(&TokenKind::ColonColon) {
                Ok(arguments)
            } else {
                Err(crate::parser::Reported)
            }
        })
    }

    /// `(a, b, nazwa: c)`
    fn parse_call_arguments(&mut self) -> ParseResult<Vec<Argument>> {
        self.parse_delimited(TokenKind::LParen, TokenKind::RParen, |parser| {
            let is_named = matches!(parser.kind(), TokenKind::Ident(_))
                && parser.nth_kind(1) == &TokenKind::Colon;
            let name = if is_named {
                let name = parser.expect_ident("an argument name")?;
                parser.bump(); // `:`
                Some(name)
            } else {
                None
            };
            let value = parser.parse_expr()?;
            Ok(Argument { name, value })
        })
    }

    // ---------- wyrażenia podstawowe ----------

    fn parse_primary(&mut self) -> ParseResult<Expr> {
        let start = self.span();

        let kind = match self.kind() {
            TokenKind::Int(_)
            | TokenKind::Float(_)
            | TokenKind::Str(_)
            | TokenKind::Char(_)
            | TokenKind::Keyword(Keyword::True | Keyword::False) => return self.parse_literal(),

            _ if self.at_path_start() => return self.parse_path_expression(),

            TokenKind::FormatStr(_) => return self.parse_format_string(),
            TokenKind::LParen => return self.parse_parenthesized(),
            TokenKind::LBracket => return self.parse_array(),
            TokenKind::LBrace => return self.parse_map_or_block(),
            TokenKind::Pipe => return self.parse_closure(),

            TokenKind::Keyword(Keyword::If) => return self.parse_if(),
            TokenKind::Keyword(Keyword::Match) => return self.parse_match(),
            TokenKind::Keyword(Keyword::For) => return self.parse_for(),
            TokenKind::Keyword(Keyword::While) => return self.parse_while(),

            TokenKind::Keyword(Keyword::Return) => {
                self.bump();
                let value = if self.can_start_expression() {
                    Some(Box::new(self.parse_expr()?))
                } else {
                    None
                };
                ExprKind::Return(value)
            }
            TokenKind::Keyword(Keyword::Fail) => {
                self.bump();
                ExprKind::Fail(Box::new(self.parse_expr()?))
            }
            TokenKind::Keyword(Keyword::Break) => {
                self.bump();
                ExprKind::Break
            }
            TokenKind::Keyword(Keyword::Continue) => {
                self.bump();
                ExprKind::Continue
            }
            _ => return Err(self.unexpected("an expression")),
        };

        Ok(Expr {
            kind,
            span: self.span_since(start),
        })
    }

    /// Literał: liczba, napis, znak, `true`, `false`.
    pub(crate) fn parse_literal(&mut self) -> ParseResult<Expr> {
        let kind = match self.kind() {
            TokenKind::Int(value) => ExprKind::Int(*value),
            TokenKind::Float(value) => ExprKind::Float(*value),
            TokenKind::Str(text) => ExprKind::Str(text.clone()),
            TokenKind::Char(c) => ExprKind::Char(*c),
            TokenKind::Keyword(Keyword::True) => ExprKind::Bool(true),
            TokenKind::Keyword(Keyword::False) => ExprKind::Bool(false),
            _ => return Err(self.unexpected("a literal")),
        };
        let span = self.bump().span;
        Ok(Expr { kind, span })
    }

    /// Czy bieżący token może zaczynać wyrażenie? (np. czy `return` ma wartość)
    fn can_start_expression(&self) -> bool {
        !matches!(
            self.kind(),
            TokenKind::Semicolon
                | TokenKind::RBrace
                | TokenKind::RParen
                | TokenKind::RBracket
                | TokenKind::Comma
                | TokenKind::FatArrow
                | TokenKind::Eof
        )
    }

    /// `x`, `json::parse`, `max_of<i32>`, a także literał struktury `Point { x: 1.0 }`.
    fn parse_path_expression(&mut self) -> ParseResult<Expr> {
        let start = self.span();
        let mut segments = Vec::new();
        loop {
            let ident = self.parse_path_segment_name()?;
            let generics = self.try_generic_arguments_before_call().unwrap_or_default();
            segments.push(xore_ast::PathSegment { ident, generics });
            if !self.eat(&TokenKind::ColonColon) {
                break;
            }
        }
        let path = Path {
            segments,
            span: self.span_since(start),
        };

        if self.struct_literals_allowed && self.looks_like_struct_literal() {
            return self.parse_struct_literal(path);
        }
        Ok(Expr {
            span: path.span,
            kind: ExprKind::Path(path),
        })
    }

    /// Po nazwie stoi `{`: czy to literał struktury? Sprawdzamy, czy w środku jest
    /// `}`, `..`, albo `pole:`, `pole,`, `pole }`.
    fn looks_like_struct_literal(&self) -> bool {
        if !self.at(&TokenKind::LBrace) {
            return false;
        }
        matches!(
            (self.nth_kind(1), self.nth_kind(2)),
            (TokenKind::RBrace | TokenKind::DotDot, _)
                | (
                    TokenKind::Ident(_),
                    TokenKind::Colon | TokenKind::Comma | TokenKind::RBrace
                )
        )
    }

    /// `Point { x: 1.0, y }`, `Point { x: 5.0, ..p }`
    fn parse_struct_literal(&mut self, path: Path) -> ParseResult<Expr> {
        let start = path.span;
        let open = self.expect(&TokenKind::LBrace)?;
        let (fields, base) = self.with_struct_literals(true, |parser| {
            let mut fields = Vec::new();
            let mut base = None;
            while !parser.at(&TokenKind::RBrace) && !parser.at_eof() {
                if parser.eat(&TokenKind::DotDot) {
                    base = Some(Box::new(parser.parse_expr()?)); // `..baza` musi być ostatnie
                    break;
                }
                let name = parser.expect_ident("a field name")?;
                let value = if parser.eat(&TokenKind::Colon) {
                    Some(parser.parse_expr()?)
                } else {
                    None
                };
                fields.push(FieldInit { name, value });
                if !parser.eat(&TokenKind::Comma) {
                    break;
                }
            }
            parser.expect_closing(&TokenKind::RBrace, open)?;
            Ok((fields, base))
        })?;
        Ok(Expr {
            kind: ExprKind::StructLiteral { path, fields, base },
            span: self.span_since(start),
        })
    }

    /// `()`, `(x)`, `(a, b)`.
    fn parse_parenthesized(&mut self) -> ParseResult<Expr> {
        let open = self.expect(&TokenKind::LParen)?;
        if self.eat(&TokenKind::RParen) {
            return Ok(Expr {
                kind: ExprKind::Unit,
                span: self.span_since(open),
            });
        }

        self.with_struct_literals(true, |parser| {
            let first = parser.parse_expr()?;
            if parser.eat(&TokenKind::RParen) {
                return Ok(first); // zwykły nawias, tylko grupuje
            }

            let mut elements = vec![first];
            while parser.eat(&TokenKind::Comma) {
                if parser.at(&TokenKind::RParen) {
                    break; // przecinek na końcu
                }
                elements.push(parser.parse_expr()?);
            }
            parser.expect_closing(&TokenKind::RParen, open)?;
            Ok(Expr {
                kind: ExprKind::Tuple(elements),
                span: parser.span_since(open),
            })
        })
    }

    /// `[1, 2, 3]`, `[0; 8]`, `[]`.
    fn parse_array(&mut self) -> ParseResult<Expr> {
        let open = self.expect(&TokenKind::LBracket)?;
        self.with_struct_literals(true, |parser| {
            if parser.eat(&TokenKind::RBracket) {
                return Ok(Expr {
                    kind: ExprKind::Array(Vec::new()),
                    span: parser.span_since(open),
                });
            }

            let first = parser.parse_expr()?;
            if parser.eat(&TokenKind::Semicolon) {
                let count = parser.parse_expr()?;
                parser.expect_closing(&TokenKind::RBracket, open)?;
                let kind = ExprKind::ArrayRepeat {
                    value: Box::new(first),
                    count: Box::new(count),
                };
                return Ok(Expr {
                    kind,
                    span: parser.span_since(open),
                });
            }

            let mut elements = vec![first];
            while parser.eat(&TokenKind::Comma) {
                if parser.at(&TokenKind::RBracket) {
                    break;
                }
                elements.push(parser.parse_expr()?);
            }
            parser.expect_closing(&TokenKind::RBracket, open)?;
            Ok(Expr {
                kind: ExprKind::Array(elements),
                span: parser.span_since(open),
            })
        })
    }

    /// `{` w miejscu wyrażenia: mapa `{ "a": 1 }` albo blok `{ ... }`.
    fn parse_map_or_block(&mut self) -> ParseResult<Expr> {
        if self.looks_like_map() {
            return self.parse_map();
        }
        let block = self.parse_block()?;
        Ok(Expr {
            span: block.span,
            kind: ExprKind::Block(block),
        })
    }

    /// Czy `{` zaczyna mapę `{ klucz: wartość }`, a nie blok? Sprawdzamy, czy po
    /// pierwszym wyrażeniu stoi `:`.
    fn looks_like_map(&mut self) -> bool {
        self.lookahead(|parser| {
            parser.bump(); // `{`
            parser.with_struct_literals(true, Self::parse_expr)?;
            if parser.at(&TokenKind::Colon) {
                Ok(())
            } else {
                Err(crate::parser::Reported)
            }
        })
    }

    /// `{ "a": 1, "b": 2 }`
    fn parse_map(&mut self) -> ParseResult<Expr> {
        let start = self.span();
        let entries = self.parse_delimited(TokenKind::LBrace, TokenKind::RBrace, |parser| {
            let key = parser.parse_expr()?;
            parser.expect(&TokenKind::Colon)?;
            let value = parser.parse_expr()?;
            Ok(MapEntry { key, value })
        })?;
        Ok(Expr {
            kind: ExprKind::Map(entries),
            span: self.span_since(start),
        })
    }

    /// `|a, b| a + b`, `|n : i32| -> i32 { n * 2 }`, `|| 42`.
    fn parse_closure(&mut self) -> ParseResult<Expr> {
        let open = self.expect(&TokenKind::Pipe)?;
        let mut parameters = Vec::new();
        while !self.at(&TokenKind::Pipe) && !self.at_eof() {
            let start = self.span();
            let pattern = self.parse_single_pattern()?;
            let ty = if self.eat(&TokenKind::Colon) {
                Some(self.parse_type()?)
            } else {
                None
            };
            parameters.push(Param {
                pattern,
                mode: ParamMode::Borrow,
                ty,
                default: None,
                span: self.span_since(start),
            });
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect_closing(&TokenKind::Pipe, open)?;

        // Z typem zwracanym ciało musi być blokiem: `|n| -> i32 { ... }`.
        let (returns, body) = if self.eat_arrow() {
            let returns = self.parse_type()?;
            let block = self.parse_block()?;
            (
                Some(returns),
                Expr {
                    span: block.span,
                    kind: ExprKind::Block(block),
                },
            )
        } else {
            (None, self.parse_expr()?)
        };

        let kind = ExprKind::Closure {
            parameters,
            returns,
            body: Box::new(body),
        };
        Ok(Expr {
            kind,
            span: self.span_since(open),
        })
    }

    // ---------- sterowanie ----------

    /// Samo `if`/`match`/`for`/`while`, bez operatorów za nim (dla instrukcji w bloku).
    pub(crate) fn parse_control_flow(&mut self) -> ParseResult<Expr> {
        match self.kind() {
            TokenKind::Keyword(Keyword::If) => self.parse_if(),
            TokenKind::Keyword(Keyword::Match) => self.parse_match(),
            TokenKind::Keyword(Keyword::For) => self.parse_for(),
            TokenKind::Keyword(Keyword::While) => self.parse_while(),
            _ => Err(self.unexpected("`if`, `match`, `for` or `while`")),
        }
    }

    /// `if a { } elif b { } else if c { } else { }`
    fn parse_if(&mut self) -> ParseResult<Expr> {
        let start = self.expect_keyword(Keyword::If)?;
        let mut branches = Vec::new();

        loop {
            let condition = self.parse_condition()?;
            let body = self.parse_block()?;
            branches.push(IfBranch { condition, body });

            if self.eat_keyword(Keyword::Elif) {
                continue;
            }
            if self.at_keyword(Keyword::Else)
                && self.nth_kind(1) == &TokenKind::Keyword(Keyword::If)
            {
                self.bump(); // `else`
                self.bump(); // `if`
                continue;
            }
            break;
        }

        let else_block = if self.eat_keyword(Keyword::Else) {
            Some(self.parse_block()?)
        } else {
            None
        };
        Ok(Expr {
            kind: ExprKind::If {
                branches,
                else_block,
            },
            span: self.span_since(start),
        })
    }

    /// `match x { wzorzec [if warunek] => wartość, ... }`
    fn parse_match(&mut self) -> ParseResult<Expr> {
        let start = self.expect_keyword(Keyword::Match)?;
        let scrutinee = Box::new(self.parse_condition()?);
        let open = self.expect(&TokenKind::LBrace)?;

        let arms = self.with_struct_literals(true, |parser| {
            let mut arms = Vec::new();
            while !parser.at(&TokenKind::RBrace) && !parser.at_eof() {
                let arm = parser.parse_match_arm()?;
                let body_is_block = matches!(arm.body.kind, ExprKind::Block(_));
                arms.push(arm);

                // Przecinek oddziela ramiona; po bloku `{ ... }` można go pominąć.
                if !parser.eat(&TokenKind::Comma)
                    && !body_is_block
                    && !parser.at(&TokenKind::RBrace)
                {
                    return Err(parser.unexpected("`,` between match arms"));
                }
            }
            parser.expect_closing(&TokenKind::RBrace, open)?;
            Ok(arms)
        })?;

        Ok(Expr {
            kind: ExprKind::Match { scrutinee, arms },
            span: self.span_since(start),
        })
    }

    fn parse_match_arm(&mut self) -> ParseResult<MatchArm> {
        let start = self.span();
        let pattern = self.parse_pattern()?;
        let guard = if self.eat_keyword(Keyword::If) {
            Some(self.parse_expr()?)
        } else {
            None
        };
        self.expect_arrow()?; // `=>` albo `->`
        let body = self.parse_expr()?;
        Ok(MatchArm {
            pattern,
            guard,
            body,
            span: self.span_since(start),
        })
    }

    /// `for wzorzec in kolekcja { ... }`
    fn parse_for(&mut self) -> ParseResult<Expr> {
        let start = self.expect_keyword(Keyword::For)?;
        let pattern = self.parse_single_pattern()?;
        self.expect_keyword(Keyword::In)?;
        let iterable = Box::new(self.parse_condition()?);
        let body: Block = self.parse_block()?;
        Ok(Expr {
            kind: ExprKind::For {
                pattern,
                iterable,
                body,
            },
            span: self.span_since(start),
        })
    }

    /// `while warunek { ... }`
    fn parse_while(&mut self) -> ParseResult<Expr> {
        let start = self.expect_keyword(Keyword::While)?;
        let condition = Box::new(self.parse_condition()?);
        let body = self.parse_block()?;
        Ok(Expr {
            kind: ExprKind::While { condition, body },
            span: self.span_since(start),
        })
    }
}

fn unary(op: UnaryOp, operand: Expr, start: Span) -> Expr {
    let span = start.to(operand.span);
    Expr {
        kind: ExprKind::Unary {
            op,
            operand: Box::new(operand),
        },
        span,
    }
}
