//! Bloki i instrukcje.

use xore_ast::{AssignOp, Block, Const, Expr, ExprKind, Let, Stmt, StmtKind};
use xore_lexer::{Keyword, TokenKind};
use xore_span::Span;

use crate::parser::{ParseResult, Parser};

/// Wynik czytania jednej instrukcji w bloku.
pub(crate) enum Parsed {
    Statement(Stmt),
    /// Ostatnie wyrażenie bloku bez `;` — wartość całego bloku.
    Tail(Expr),
}

impl Parser {
    /// `{ instrukcje; wartość }`
    pub(crate) fn parse_block(&mut self) -> ParseResult<Block> {
        let open = self.expect(&TokenKind::LBrace)?;
        self.with_struct_literals(true, |parser| parser.parse_block_contents(open))
    }

    fn parse_block_contents(&mut self, open: Span) -> ParseResult<Block> {
        let mut statements = Vec::new();
        let mut tail = None;

        while !self.at(&TokenKind::RBrace) && !self.at_eof() {
            match self.parse_statement(false) {
                Ok(Parsed::Statement(statement)) => statements.push(statement),
                Ok(Parsed::Tail(expr)) => tail = Some(Box::new(expr)),
                // Błąd już zgłoszony: pomijamy resztę instrukcji i czytamy następną.
                Err(_) => self.skip_to_statement_end(),
            }
        }

        self.expect_closing(&TokenKind::RBrace, open)?;
        Ok(Block {
            statements,
            tail,
            span: self.span_since(open),
        })
    }

    /// Jedna instrukcja. Na poziomie pliku (`top_level`) nie ma wartości bloku,
    /// więc każde wyrażenie musi kończyć się `;`.
    pub(crate) fn parse_statement(&mut self, top_level: bool) -> ParseResult<Parsed> {
        let start = self.span();

        match self.kind() {
            TokenKind::Keyword(Keyword::Let) => {
                let binding = self.parse_let()?;
                return Ok(Parsed::Statement(Stmt {
                    kind: StmtKind::Let(binding),
                    span: self.span_since(start),
                }));
            }
            TokenKind::Keyword(Keyword::Const) => {
                let constant = self.parse_const()?;
                return Ok(Parsed::Statement(Stmt {
                    kind: StmtKind::Const(constant),
                    span: self.span_since(start),
                }));
            }
            _ => {}
        }

        let expr = if self.at_block_like_start() {
            self.parse_block_like_statement()?
        } else {
            self.parse_expr()?
        };

        // Przypisanie: `x = 1;`, `counter += 1;`
        if let Some(op) = assign_operator(self.kind()) {
            self.bump();
            let value = self.parse_expr()?;
            self.expect_semicolon()?;
            let kind = StmtKind::Assign {
                target: expr,
                op,
                value,
            };
            return Ok(Parsed::Statement(Stmt {
                kind,
                span: self.span_since(start),
            }));
        }

        if self.eat(&TokenKind::Semicolon) {
            return Ok(Parsed::Statement(Stmt {
                kind: StmtKind::Expr(expr),
                span: self.span_since(start),
            }));
        }
        if !top_level && self.at(&TokenKind::RBrace) {
            return Ok(Parsed::Tail(expr));
        }
        // `if`, `match`, `for`, `while` i bloki nie potrzebują `;` po sobie.
        if is_block_like(&expr) {
            return Ok(Parsed::Statement(Stmt {
                span: expr.span,
                kind: StmtKind::Expr(expr),
            }));
        }

        self.expect_semicolon()?;
        unreachable!("expect_semicolon zawsze zwraca błąd, gdy nie ma `;`")
    }

    /// `let [mut] wzorzec [: Typ] = wartość;`
    fn parse_let(&mut self) -> ParseResult<Let> {
        self.expect_keyword(Keyword::Let)?;
        let mutable = self.eat_keyword(Keyword::Mut);
        let pattern = self.parse_single_pattern()?;
        let ty = if self.eat(&TokenKind::Colon) {
            Some(self.parse_type()?)
        } else {
            None
        };
        self.expect(&TokenKind::Eq)?;
        let value = self.parse_expr()?;
        self.expect_semicolon()?;
        Ok(Let {
            mutable,
            pattern,
            ty,
            value,
        })
    }

    /// `const NAZWA [: Typ] = wartość;`
    pub(crate) fn parse_const(&mut self) -> ParseResult<Const> {
        self.expect_keyword(Keyword::Const)?;
        let name = self.expect_ident("a constant name")?;
        let ty = if self.eat(&TokenKind::Colon) {
            Some(self.parse_type()?)
        } else {
            None
        };
        self.expect(&TokenKind::Eq)?;
        let value = self.parse_expr()?;
        self.expect_semicolon()?;
        Ok(Const { name, ty, value })
    }

    fn at_block_like_start(&self) -> bool {
        matches!(
            self.kind(),
            TokenKind::LBrace
                | TokenKind::Keyword(Keyword::If | Keyword::Match | Keyword::For | Keyword::While)
        )
    }

    /// Instrukcja zaczynająca się od `if`/`match`/`for`/`while`/`{`.
    ///
    /// Taka instrukcja kończy się na swoim `}`, więc w
    /// ```text
    /// if a { x } else { y }
    /// -1
    /// ```
    /// `-1` to już osobne wyrażenie, a nie odejmowanie. Kontynuujemy tylko przy
    /// operatorach, które nie mogą zaczynać nowej instrukcji: `.metoda()`, `?`, `|>`, `catch`, `??`.
    fn parse_block_like_statement(&mut self) -> ParseResult<Expr> {
        let expr = if self.at(&TokenKind::LBrace) {
            let block = self.parse_block()?;
            Expr {
                span: block.span,
                kind: ExprKind::Block(block),
            }
        } else {
            self.parse_control_flow()?
        };

        let continues = matches!(
            self.kind(),
            TokenKind::Dot
                | TokenKind::QuestionDot
                | TokenKind::Question
                | TokenKind::PipeGt
                | TokenKind::QuestionQuestion
                | TokenKind::Keyword(Keyword::Catch | Keyword::As)
        );
        if !continues {
            return Ok(expr);
        }
        let expr = self.parse_postfix_operators(expr, true)?;
        let expr = self.parse_cast_rest(expr)?;
        self.parse_binary_rest(expr, 0)
    }
}

/// Czy wyrażenie kończy się blokiem i może stać jako instrukcja bez `;`?
fn is_block_like(expr: &Expr) -> bool {
    matches!(
        expr.kind,
        ExprKind::Block(_)
            | ExprKind::If { .. }
            | ExprKind::Match { .. }
            | ExprKind::For { .. }
            | ExprKind::While { .. }
    )
}

fn assign_operator(kind: &TokenKind) -> Option<AssignOp> {
    let op = match kind {
        TokenKind::Eq => AssignOp::Assign,
        TokenKind::PlusEq => AssignOp::Add,
        TokenKind::MinusEq => AssignOp::Subtract,
        TokenKind::StarEq => AssignOp::Multiply,
        TokenKind::SlashEq => AssignOp::Divide,
        TokenKind::PercentEq => AssignOp::Remainder,
        TokenKind::AmpEq => AssignOp::BitAnd,
        TokenKind::PipeEq => AssignOp::BitOr,
        TokenKind::CaretEq => AssignOp::BitXor,
        TokenKind::ShlEq => AssignOp::ShiftLeft,
        TokenKind::ShrEq => AssignOp::ShiftRight,
        _ => return None,
    };
    Some(op)
}
