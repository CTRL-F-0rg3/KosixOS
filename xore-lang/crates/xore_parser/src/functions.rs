//! Funkcje.
//!
//! ```text
//! [modyfikatory] fn nazwa[<T>](parametry)[(parametry)...]
//!     [if (...) { ... } else if (...) { ... }]     guardy
//!     [requires (...)] [ensures (...)]               kontrakty
//!     [where x : T = ... [else { ... }]]             wiązania
//!     [where T : Ord]                                ograniczenia typów
//!     -> Typ [! TypBłędu]
//! { ciało }   albo   = wyrażenie;   albo   ;
//! ```
//!
//! oraz funkcje wieloklauzulowe:
//!
//! ```text
//! fn fib
//!     | (0)       -> u64 = 0;
//!     | (n : u64) -> u64 = fib(n - 1) + fib(n - 2);
//! ```

use std::fmt;

use xore_ast::{
    Function, FunctionBody, FunctionClause, FunctionDefinition, FunctionForm, FunctionModifiers,
    HeaderClause, Ident, Param, ParamMode, Path, PathSegment, Pattern, PatternKind, ReturnType,
    Type, TypeKind,
};
use xore_diagnostics::{Diagnostic, E0100, E0102, E0103, E0104};
use xore_lexer::{Keyword, TokenKind};
use xore_span::Span;

use crate::parser::{ParseResult, Parser};

/// Grupy klauzul nagłówka, w kolejności, w jakiej muszą wystąpić.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum ClauseGroup {
    Guards,
    Contracts,
    Where,
}

impl fmt::Display for ClauseGroup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            ClauseGroup::Guards => "`if` guards",
            ClauseGroup::Contracts => "`requires`/`ensures`",
            ClauseGroup::Where => "`where`",
        };
        write!(f, "{text}")
    }
}

impl Parser {
    /// Modyfikatory przed `fn`: `pure`, `inline`, `async`, `extern`, `const`.
    /// `const` jest modyfikatorem tylko przed `fn` (inaczej zaczyna stałą: `const X : i32 = 1;`).
    pub(crate) fn parse_function_modifiers(&mut self) -> FunctionModifiers {
        let mut modifiers = FunctionModifiers::default();
        loop {
            match self.kind() {
                TokenKind::Keyword(Keyword::Pure) => modifiers.is_pure = true,
                TokenKind::Keyword(Keyword::Inline) => modifiers.is_inline = true,
                TokenKind::Keyword(Keyword::Async) => modifiers.is_async = true,
                TokenKind::Keyword(Keyword::Extern) => modifiers.is_extern = true,
                TokenKind::Keyword(Keyword::Const) if self.const_is_modifier() => {
                    modifiers.is_const = true
                }
                _ => return modifiers,
            }
            self.bump();
        }
    }

    fn const_is_modifier(&self) -> bool {
        matches!(
            self.nth_kind(1),
            TokenKind::Keyword(
                Keyword::Fn | Keyword::Pure | Keyword::Inline | Keyword::Async | Keyword::Extern
            )
        )
    }

    pub(crate) fn parse_function(&mut self, modifiers: FunctionModifiers) -> ParseResult<Function> {
        self.expect_keyword(Keyword::Fn)?;
        let name = self.expect_ident("a function name")?;
        let generics = self.parse_generic_params()?;

        let form = if self.at(&TokenKind::Pipe) {
            FunctionForm::Clauses(self.parse_function_clauses(&name)?)
        } else {
            FunctionForm::Single(self.parse_function_definition(&name)?)
        };
        Ok(Function {
            modifiers,
            name,
            generics,
            form,
        })
    }

    fn parse_function_definition(&mut self, name: &Ident) -> ParseResult<FunctionDefinition> {
        let mut parameter_lists = Vec::new();
        let mut variadic = false;
        while self.at(&TokenKind::LParen) {
            let (list, has_ellipsis) = self.parse_parameter_list()?;
            parameter_lists.push(list);
            variadic |= has_ellipsis;
        }
        if parameter_lists.is_empty() {
            return Err(self.unexpected("`(` with the parameters"));
        }

        let header = self.parse_header_clauses()?;
        let returns = self.parse_return_type(name);
        let body = self.parse_function_body()?;
        Ok(FunctionDefinition {
            parameter_lists,
            variadic,
            header,
            returns,
            body,
        })
    }

    /// `(a : i32, b : str = "x")`, ewentualnie z `...` na końcu: `(format : str, ...)`.
    fn parse_parameter_list(&mut self) -> ParseResult<(Vec<Param>, bool)> {
        let open = self.expect(&TokenKind::LParen)?;
        let mut parameters = Vec::new();
        let mut variadic = false;
        while !self.at(&TokenKind::RParen) && !self.at_eof() {
            if self.eat(&TokenKind::Ellipsis) {
                variadic = true; // `...` musi być ostatnie
                break;
            }
            parameters.push(self.parse_parameter()?);
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect_closing(&TokenKind::RParen, open)?;
        Ok((parameters, variadic))
    }

    /// `nazwa : Typ [= domyślna]` albo `self`.
    fn parse_parameter(&mut self) -> ParseResult<Param> {
        let start = self.span();
        let mode = self.parse_parameter_mode();

        if self.at_keyword(Keyword::SelfValue) {
            let span = self.bump().span;
            let pattern = binding("self", span);
            let ty = if self.eat(&TokenKind::Colon) {
                Some(self.parse_type()?)
            } else {
                None
            };
            return Ok(Param {
                pattern,
                mode,
                ty,
                default: None,
                span: self.span_since(start),
            });
        }

        let name = self.expect_ident("a parameter name")?;
        let ty = if self.eat(&TokenKind::Colon) {
            Some(self.parse_type()?)
        } else {
            // Błąd zgłaszamy, ale czytamy dalej — reszta funkcji może być poprawna.
            let error = Diagnostic::error(&E0103, name.span)
                .label(format!("parameter `{}` has no type", name.name))
                .suggestion("declare its type:", format!("{} : Type", name.name));
            self.report(error);
            None
        };
        let default = if self.eat(&TokenKind::Eq) {
            Some(self.parse_expr()?)
        } else {
            None
        };

        let pattern = Pattern {
            span: name.span,
            kind: PatternKind::Binding {
                name,
                mutable: false,
            },
        };
        Ok(Param {
            pattern,
            mode,
            ty,
            default,
            span: self.span_since(start),
        })
    }

    /// `mut` albo `own` przed nazwą parametru. `own` nie jest słowem kluczowym: znaczy coś
    /// tylko tutaj, przed nazwą (więc `own` może dalej być zwykłą nazwą zmiennej).
    fn parse_parameter_mode(&mut self) -> ParamMode {
        if self.eat_keyword(Keyword::Mut) {
            return ParamMode::Mut;
        }
        let is_own = matches!(self.kind(), TokenKind::Ident(name) if name == "own")
            && matches!(
                self.nth_kind(1),
                TokenKind::Ident(_) | TokenKind::Keyword(Keyword::SelfValue)
            );
        if is_own {
            self.bump();
            return ParamMode::Own;
        }
        ParamMode::Borrow
    }

    // ---------- klauzule nagłówka ----------

    fn parse_header_clauses(&mut self) -> ParseResult<Vec<HeaderClause>> {
        let mut clauses = Vec::new();
        // Najpóźniejsza grupa, jaka dotąd wystąpiła, i gdzie.
        let mut latest: Option<(ClauseGroup, Span)> = None;

        loop {
            let start = self.span();
            let (group, mut parsed) = match self.kind() {
                TokenKind::Keyword(Keyword::If) => (ClauseGroup::Guards, self.parse_guards()?),
                TokenKind::Keyword(Keyword::Requires | Keyword::Ensures) => {
                    (ClauseGroup::Contracts, vec![self.parse_contract()?])
                }
                TokenKind::Keyword(Keyword::Where) => {
                    (ClauseGroup::Where, vec![self.parse_where()?])
                }
                _ => break,
            };
            let span = self.span_since(start);

            match latest {
                Some((previous, previous_span)) if group < previous => {
                    let error = Diagnostic::error(&E0104, span)
                        .label(format!("{group} must come before {previous}"))
                        .secondary(previous_span, format!("{previous} here"))
                        .note("the order is: `if` guards, then `requires`/`ensures`, then `where`, then `-> Type`");
                    self.report(error);
                }
                Some((previous, _)) if group == previous => {}
                _ => latest = Some((group, span)),
            }
            clauses.append(&mut parsed);
        }
        Ok(clauses)
    }

    /// `if (warunek) { ... } else if (warunek) { ... }` — bez końcowego `else`.
    fn parse_guards(&mut self) -> ParseResult<Vec<HeaderClause>> {
        let mut guards = vec![self.parse_guard()?];
        while self.at_keyword(Keyword::Else) && self.nth_kind(1) == &TokenKind::Keyword(Keyword::If)
        {
            self.bump(); // `else`
            guards.push(self.parse_guard()?);
        }

        if self.at_keyword(Keyword::Else) {
            let error = Diagnostic::error(&E0100, self.span())
                .label("guards cannot end with a plain `else`")
                .help("the function body runs when no guard matches; move that code into the body");
            return Err(self.report(error));
        }
        Ok(guards)
    }

    fn parse_guard(&mut self) -> ParseResult<HeaderClause> {
        self.expect_keyword(Keyword::If)?;
        let condition = self.parse_condition()?;
        let body = self.parse_block()?;
        Ok(HeaderClause::Guard { condition, body })
    }

    /// `requires (warunek)` albo `ensures (|wynik| warunek)`.
    fn parse_contract(&mut self) -> ParseResult<HeaderClause> {
        if self.eat_keyword(Keyword::Requires) {
            return Ok(HeaderClause::Requires(self.parse_condition()?));
        }
        self.expect_keyword(Keyword::Ensures)?;
        Ok(HeaderClause::Ensures(self.parse_condition()?))
    }

    /// `where x : T = wartość [else { ... }]` albo `where T : Ord + Eq`.
    /// Rozróżniamy po tym, czy po typie stoi `=`.
    fn parse_where(&mut self) -> ParseResult<HeaderClause> {
        self.expect_keyword(Keyword::Where)?;
        let name = self.expect_ident("a name after `where`")?;
        self.expect(&TokenKind::Colon)?;
        let ty = self.parse_type()?;

        if self.eat(&TokenKind::Eq) {
            let value = self.parse_condition()?;
            let otherwise = if self.eat_keyword(Keyword::Else) {
                Some(self.parse_block()?)
            } else {
                None
            };
            return Ok(HeaderClause::WhereValue {
                name,
                ty,
                value,
                otherwise,
            });
        }

        let mut bounds = vec![self.type_into_bound(ty)?];
        while self.eat(&TokenKind::Plus) {
            bounds.push(self.parse_type_path()?);
        }
        Ok(HeaderClause::WhereBound {
            parameter: name,
            bounds,
        })
    }

    fn type_into_bound(&mut self, ty: Type) -> ParseResult<Path> {
        match ty.kind {
            TypeKind::Path(path) => Ok(path),
            _ => {
                let error = Diagnostic::error(&E0100, ty.span)
                    .label("expected a trait name, like `Ord`")
                    .help("a value binding needs `= value`: `where x : i32 = 1`");
                Err(self.report(error))
            }
        }
    }

    // ---------- typ zwracany i ciało ----------

    /// `-> Typ [! TypBłędu]` (zamiast `->` można pisać `=>`). Gdy brakuje strzałki, zgłasza błąd i przyjmuje `unit`,
    /// żeby dalej sprawdzić ciało funkcji.
    fn parse_return_type(&mut self, function: &Ident) -> ReturnType {
        if self.eat_arrow() {
            if let Ok(ty) = self.parse_type() {
                let error = if self.eat(&TokenKind::Bang) {
                    self.parse_type().ok()
                } else {
                    None
                };
                return ReturnType { ty, error };
            }
        } else {
            let missing_at = self.previous_span().after();
            let error = Diagnostic::error(&E0102, missing_at)
                .label("expected `-> Type` here")
                .secondary(
                    function.span,
                    format!("function `{}` has no return type", function.name),
                )
                .suggestion("if it returns nothing, write:", "-> unit");
            self.report(error);
        }
        ReturnType {
            ty: unit_type(self.previous_span()),
            error: None,
        }
    }

    /// `{ ... }`, `= wyrażenie;` albo `;`.
    fn parse_function_body(&mut self) -> ParseResult<FunctionBody> {
        match self.kind() {
            TokenKind::LBrace => Ok(FunctionBody::Block(self.parse_block()?)),
            TokenKind::Eq => {
                self.bump();
                let value = self.parse_expr()?;
                self.expect_semicolon()?;
                Ok(FunctionBody::Expr(value))
            }
            TokenKind::Semicolon => {
                self.bump();
                Ok(FunctionBody::None)
            }
            _ => Err(self.unexpected("the function body: `{`, `=` or `;`")),
        }
    }

    // ---------- funkcje wieloklauzulowe ----------

    fn parse_function_clauses(&mut self, name: &Ident) -> ParseResult<Vec<FunctionClause>> {
        let mut clauses = Vec::new();
        while self.at(&TokenKind::Pipe) {
            let start = self.bump().span;
            let parameters = self.parse_delimited(
                TokenKind::LParen,
                TokenKind::RParen,
                Self::parse_clause_parameter,
            )?;
            let returns = self.parse_return_type(name);
            let body = match self.kind() {
                TokenKind::Eq | TokenKind::LBrace => self.parse_function_body()?,
                _ => return Err(self.unexpected("`=` or `{` with the clause body")),
            };
            clauses.push(FunctionClause {
                parameters,
                returns,
                body,
                span: self.span_since(start),
            });
        }
        Ok(clauses)
    }

    /// Parametr klauzuli: dowolny wzorzec, opcjonalnie z typem (`0`, `n : u64`).
    fn parse_clause_parameter(&mut self) -> ParseResult<Param> {
        let start = self.span();
        let pattern = self.parse_single_pattern()?;
        let ty = if self.eat(&TokenKind::Colon) {
            Some(self.parse_type()?)
        } else {
            None
        };
        Ok(Param {
            pattern,
            mode: ParamMode::Borrow,
            ty,
            default: None,
            span: self.span_since(start),
        })
    }
}

fn binding(name: &str, span: Span) -> Pattern {
    let name = Ident {
        name: name.to_string(),
        span,
    };
    Pattern {
        span,
        kind: PatternKind::Binding {
            name,
            mutable: false,
        },
    }
}

/// Typ `unit` wstawiany, gdy w kodzie go brakuje (po zgłoszeniu błędu).
fn unit_type(span: Span) -> Type {
    let ident = Ident {
        name: "unit".to_string(),
        span,
    };
    let path = Path {
        segments: vec![PathSegment {
            ident,
            generics: Vec::new(),
        }],
        span,
    };
    Type {
        kind: TypeKind::Path(path),
        span,
    }
}
