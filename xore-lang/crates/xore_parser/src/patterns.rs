//! Wzorce: `_`, `x`, `0`, `1..=9`, `(a, b)`, `Shape::Circle(r)`, `Point { x, .. }`, `a | b`.

use xore_ast::{Expr, ExprKind, FieldPattern, Ident, Pattern, PatternKind, UnaryOp};
use xore_lexer::{Keyword, TokenKind};

use crate::parser::{ParseResult, Parser};

impl Parser {
    /// Wzorzec z alternatywami `a | b` (w ramionach `match`).
    pub(crate) fn parse_pattern(&mut self) -> ParseResult<Pattern> {
        let first = self.parse_single_pattern()?;
        if !self.at(&TokenKind::Pipe) {
            return Ok(first);
        }
        let start = first.span;
        let mut alternatives = vec![first];
        while self.eat(&TokenKind::Pipe) {
            alternatives.push(self.parse_single_pattern()?);
        }
        Ok(Pattern {
            kind: PatternKind::Or(alternatives),
            span: self.span_since(start),
        })
    }

    /// Wzorzec bez `|` — w parametrach, `let` i `for`, gdzie `|` znaczy co innego.
    pub(crate) fn parse_single_pattern(&mut self) -> ParseResult<Pattern> {
        let start = self.span();

        let kind = match self.kind() {
            TokenKind::Underscore => {
                self.bump();
                PatternKind::Wildcard
            }
            TokenKind::Int(_)
            | TokenKind::Float(_)
            | TokenKind::Str(_)
            | TokenKind::Char(_)
            | TokenKind::Minus
            | TokenKind::Keyword(Keyword::True | Keyword::False) => {
                self.parse_literal_or_range_pattern()?
            }
            TokenKind::LParen => {
                let mut elements = self.parse_delimited(
                    TokenKind::LParen,
                    TokenKind::RParen,
                    Self::parse_pattern,
                )?;
                if elements.len() == 1 {
                    elements.pop().expect("sprawdzona długość").kind // `(x)` to po prostu `x`
                } else {
                    PatternKind::Tuple(elements)
                }
            }
            TokenKind::Keyword(Keyword::Mut) => {
                self.bump();
                let name = self.expect_ident("a variable name after `mut`")?;
                PatternKind::Binding {
                    name,
                    mutable: true,
                }
            }
            _ if self.at_path_start() => self.parse_path_pattern()?,
            _ => return Err(self.unexpected("a pattern")),
        };

        Ok(Pattern {
            kind,
            span: self.span_since(start),
        })
    }

    /// `0`, `-1`, `"a"`, `'c'`, `true`, a także zakresy `1..=9`.
    fn parse_literal_or_range_pattern(&mut self) -> ParseResult<PatternKind> {
        let start = self.parse_pattern_literal()?;
        let inclusive = match self.kind() {
            TokenKind::DotDotEq => true,
            TokenKind::DotDot => false,
            _ => return Ok(PatternKind::Literal(Box::new(start))),
        };
        self.bump();
        let end = self.parse_pattern_literal()?;
        Ok(PatternKind::Range {
            start: Box::new(start),
            end: Box::new(end),
            inclusive,
        })
    }

    /// Pojedynczy literał we wzorcu, opcjonalnie z minusem.
    fn parse_pattern_literal(&mut self) -> ParseResult<Expr> {
        let start = self.span();
        if self.eat(&TokenKind::Minus) {
            let number = self.parse_literal()?;
            let kind = ExprKind::Unary {
                op: UnaryOp::Negate,
                operand: Box::new(number),
            };
            return Ok(Expr {
                kind,
                span: self.span_since(start),
            });
        }
        self.parse_literal()
    }

    /// Wzorce zaczynające się od nazwy: `x`, `self`, `Shape::Empty`, `some(x)`, `Point { x, .. }`.
    fn parse_path_pattern(&mut self) -> ParseResult<PatternKind> {
        let path = self.parse_simple_path()?;

        if self.at(&TokenKind::LParen) {
            let fields =
                self.parse_delimited(TokenKind::LParen, TokenKind::RParen, Self::parse_pattern)?;
            return Ok(PatternKind::TupleStruct { path, fields });
        }
        if self.at(&TokenKind::LBrace) {
            return self.parse_struct_pattern(path);
        }
        match path.as_single_name() {
            Some(name) => Ok(PatternKind::Binding {
                name: name.clone(),
                mutable: false,
            }),
            None => Ok(PatternKind::Path(path)),
        }
    }

    /// `Point { x: px, y, .. }`
    fn parse_struct_pattern(&mut self, path: xore_ast::Path) -> ParseResult<PatternKind> {
        let open = self.expect(&TokenKind::LBrace)?;
        let mut fields = Vec::new();
        let mut has_rest = false;

        while !self.at(&TokenKind::RBrace) && !self.at_eof() {
            if self.eat(&TokenKind::DotDot) {
                has_rest = true; // `..` musi być ostatnie
                break;
            }
            let name: Ident = self.expect_ident("a field name")?;
            let pattern = if self.eat(&TokenKind::Colon) {
                Some(self.parse_pattern()?)
            } else {
                None
            };
            fields.push(FieldPattern { name, pattern });
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect_closing(&TokenKind::RBrace, open)?;
        Ok(PatternKind::Struct {
            path,
            fields,
            has_rest,
        })
    }
}
