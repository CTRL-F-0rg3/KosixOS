//! Typy (`i32`, `[T; 3]`, `(A, B)`, `fn(A) -> B`, `T?`), ścieżki i parametry generyczne.

use xore_ast::{GenericParam, Ident, Path, PathSegment, Type, TypeKind};
use xore_diagnostics::{Diagnostic, E0100};
use xore_lexer::{Keyword, TokenKind};

use crate::parser::{ParseResult, Parser};

impl Parser {
    pub(crate) fn parse_type(&mut self) -> ParseResult<Type> {
        let start = self.span();

        let kind = match self.kind() {
            TokenKind::LBracket => self.parse_array_type()?,
            TokenKind::LParen => {
                let mut elements =
                    self.parse_delimited(TokenKind::LParen, TokenKind::RParen, Self::parse_type)?;
                // `(T)` to po prostu `T` w nawiasie, a nie krotka.
                if elements.len() == 1 {
                    elements.pop().expect("sprawdzona długość").kind
                } else {
                    TypeKind::Tuple(elements)
                }
            }
            TokenKind::Keyword(Keyword::Fn) => {
                self.bump();
                let parameters =
                    self.parse_delimited(TokenKind::LParen, TokenKind::RParen, Self::parse_type)?;
                self.expect_arrow()?;
                let returns = Box::new(self.parse_type()?);
                TypeKind::Function {
                    parameters,
                    returns,
                }
            }
            _ if self.at_path_start() => TypeKind::Path(self.parse_type_path()?),
            _ => return Err(self.unexpected("a type")),
        };

        let mut ty = Type {
            kind,
            span: self.span_since(start),
        };

        // `T?` — typ opcjonalny (można zagnieżdżać: `T??`).
        while self.eat(&TokenKind::Question) {
            ty = Type {
                kind: TypeKind::Optional(Box::new(ty)),
                span: self.span_since(start),
            };
        }
        Ok(ty)
    }

    /// `[T; N]` albo `[T]`.
    fn parse_array_type(&mut self) -> ParseResult<TypeKind> {
        let open = self.expect(&TokenKind::LBracket)?;
        let element = Box::new(self.parse_type()?);
        let size = if self.eat(&TokenKind::Semicolon) {
            Some(Box::new(self.parse_expr()?))
        } else {
            None
        };
        self.expect_closing(&TokenKind::RBracket, open)?;
        Ok(TypeKind::Array { element, size })
    }

    /// Ścieżka typu: `Map<str, i32>`, `crate::models::User`, `Self`.
    pub(crate) fn parse_type_path(&mut self) -> ParseResult<Path> {
        let start = self.span();
        let mut segments = Vec::new();
        loop {
            let ident = self.parse_path_segment_name()?;
            let generics = if self.at(&TokenKind::Lt) {
                self.parse_generic_arguments()?
            } else {
                Vec::new()
            };
            segments.push(PathSegment { ident, generics });
            if !self.eat(&TokenKind::ColonColon) {
                break;
            }
        }
        Ok(Path {
            segments,
            span: self.span_since(start),
        })
    }

    /// Ścieżka bez generyków, np. `Shape::Circle` we wzorcach albo `Ord` w ograniczeniach.
    pub(crate) fn parse_simple_path(&mut self) -> ParseResult<Path> {
        let start = self.span();
        let mut segments = Vec::new();
        loop {
            let ident = self.parse_path_segment_name()?;
            segments.push(PathSegment {
                ident,
                generics: Vec::new(),
            });
            if !self.eat(&TokenKind::ColonColon) {
                break;
            }
        }
        Ok(Path {
            segments,
            span: self.span_since(start),
        })
    }

    /// Czy bieżący token może zaczynać ścieżkę?
    pub(crate) fn at_path_start(&self) -> bool {
        matches!(
            self.kind(),
            TokenKind::Ident(_)
                | TokenKind::Keyword(Keyword::SelfType | Keyword::SelfValue | Keyword::Crate)
        )
    }

    /// Jeden segment ścieżki: nazwa albo `Self`, `self`, `crate`.
    pub(crate) fn parse_path_segment_name(&mut self) -> ParseResult<Ident> {
        let name = match self.kind() {
            TokenKind::Ident(name) => name.clone(),
            TokenKind::Keyword(
                keyword @ (Keyword::SelfType | Keyword::SelfValue | Keyword::Crate),
            ) => keyword.as_str().to_string(),
            _ => return Err(self.unexpected("a name")),
        };
        let span = self.bump().span;
        Ok(Ident { name, span })
    }

    /// Argumenty generyczne: `<str, i32>`.
    pub(crate) fn parse_generic_arguments(&mut self) -> ParseResult<Vec<xore_ast::Type>> {
        let open = self.expect(&TokenKind::Lt)?;
        let mut arguments = Vec::new();
        while !self.at_closing_angle() && !self.at_eof() {
            arguments.push(self.parse_type()?);
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect_closing_angle(open)?;
        Ok(arguments)
    }

    /// Parametry generyczne w deklaracji: `<T>`, `<A, B : Ord>`. Bez `<` zwraca pustą listę.
    pub(crate) fn parse_generic_params(&mut self) -> ParseResult<Vec<GenericParam>> {
        if !self.at(&TokenKind::Lt) {
            return Ok(Vec::new());
        }
        let open = self.bump().span;
        let mut params = Vec::new();
        while !self.at_closing_angle() && !self.at_eof() {
            let name = self.expect_ident("a generic parameter name")?;
            let bounds = if self.eat(&TokenKind::Colon) {
                self.parse_bounds()?
            } else {
                Vec::new()
            };
            params.push(GenericParam { name, bounds });
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect_closing_angle(open)?;
        Ok(params)
    }

    /// Ograniczenia typu: `Ord + Eq`.
    pub(crate) fn parse_bounds(&mut self) -> ParseResult<Vec<Path>> {
        let mut bounds = vec![self.parse_type_path()?];
        while self.eat(&TokenKind::Plus) {
            bounds.push(self.parse_type_path()?);
        }
        Ok(bounds)
    }

    fn expect_closing_angle(&mut self, open: xore_span::Span) -> ParseResult<()> {
        if self.eat_closing_angle() {
            return Ok(());
        }
        let found = crate::parser::describe(self.kind());
        let error = Diagnostic::error(&E0100, self.span())
            .label(format!("expected `>`, found {found}"))
            .secondary(open, "to close this `<`");
        Err(self.report(error))
    }
}
