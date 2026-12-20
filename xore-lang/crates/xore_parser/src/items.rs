//! Elementy pliku: `use`, `#included`, funkcje, struktury, enumy, traity, `impl`, `type`, `const`.

use xore_ast::{
    Enum, Field, Impl, Include, IncludeTarget, Item, ItemKind, Module, Path, Struct, Trait, Type,
    TypeAlias, TypeKind, Use, UseSource, UseTree, UseTreeKind, Variant, VariantKind, Visibility,
};
use xore_diagnostics::{Diagnostic, E0100, E0106};
use xore_lexer::{Keyword, TokenKind};
use xore_span::Span;

use crate::parser::{ParseResult, Parser};
use crate::statements::Parsed;

impl Parser {
    /// Cały plik.
    pub(crate) fn parse_module(&mut self) -> Module {
        let mut items = Vec::new();
        while !self.at_eof() {
            let before = self.span();
            match self.parse_item() {
                Ok(item) => items.push(item),
                Err(_) => {
                    self.skip_to_next_item();
                    // Gwarancja postępu: jeśli nic nie zostało pominięte, zjadamy jeden token.
                    if self.span() == before {
                        self.bump();
                    }
                }
            }
        }
        Module { items }
    }

    fn parse_item(&mut self) -> ParseResult<Item> {
        let start = self.span();

        if matches!(self.kind(), TokenKind::Directive(_)) {
            let include = self.parse_include()?;
            return Ok(Item {
                kind: ItemKind::Include(include),
                visibility: Visibility::Private,
                span: self.span_since(start),
            });
        }

        let visibility = self.parse_visibility();
        let modifiers = self.parse_function_modifiers();

        let kind = match self.kind() {
            TokenKind::Keyword(Keyword::Fn) => ItemKind::Function(self.parse_function(modifiers)?),
            _ if modifiers.any() => {
                return Err(self.unexpected("`fn` after the function modifiers"));
            }

            TokenKind::Keyword(Keyword::Use) => ItemKind::Use(self.parse_use()?),
            TokenKind::Keyword(Keyword::Struct) => ItemKind::Struct(self.parse_struct()?),
            TokenKind::Keyword(Keyword::Enum) => ItemKind::Enum(self.parse_enum()?),
            TokenKind::Keyword(Keyword::Trait) => ItemKind::Trait(self.parse_trait()?),
            TokenKind::Keyword(Keyword::Impl) => ItemKind::Impl(self.parse_impl()?),
            TokenKind::Keyword(Keyword::Type) => ItemKind::TypeAlias(self.parse_type_alias()?),
            TokenKind::Keyword(Keyword::Const) => ItemKind::Const(self.parse_const()?),

            _ if visibility.is_some() => {
                return Err(self.unexpected("an item after `public`/`private`"));
            }
            _ => match self.parse_statement(true)? {
                Parsed::Statement(statement) => ItemKind::Statement(statement),
                Parsed::Tail(_) => unreachable!("na poziomie pliku nie ma wartości bloku"),
            },
        };

        Ok(Item {
            kind,
            visibility: visibility.unwrap_or_default(),
            span: self.span_since(start),
        })
    }

    /// `public` albo `private`; `None`, gdy nie podano.
    fn parse_visibility(&mut self) -> Option<Visibility> {
        if self.eat_keyword(Keyword::Public) {
            Some(Visibility::Public)
        } else if self.eat_keyword(Keyword::Private) {
            Some(Visibility::Private)
        } else {
            None
        }
    }

    // ---------- use i #included ----------

    /// `use crate::models::User;`, `use import json;`
    fn parse_use(&mut self) -> ParseResult<Use> {
        self.expect_keyword(Keyword::Use)?;

        let source = if self.eat_keyword(Keyword::Crate) {
            self.expect(&TokenKind::ColonColon)?;
            UseSource::Crate
        } else if self.eat_keyword(Keyword::Import) {
            UseSource::Library
        } else {
            let found = crate::parser::describe(self.kind());
            let error = Diagnostic::error(&E0100, self.span())
                .label(format!("expected `crate` or `import`, found {found}"))
                .note("`use crate::...` refers to this project, `use import ...` to a library in `lib/`")
                .suggestion("for example:", "use crate::models::User;");
            return Err(self.report(error));
        };

        let tree = self.parse_use_tree()?;
        self.expect_semicolon()?;
        Ok(Use { source, tree })
    }

    /// `models::User`, `utils::{math, strings}`, `config as cfg`
    fn parse_use_tree(&mut self) -> ParseResult<UseTree> {
        let start = self.span();
        let mut prefix = Vec::new();

        let kind = loop {
            if self.at(&TokenKind::LBrace) {
                let group = self.parse_delimited(
                    TokenKind::LBrace,
                    TokenKind::RBrace,
                    Self::parse_use_tree,
                )?;
                break UseTreeKind::Group(group);
            }
            prefix.push(self.expect_ident("a module or item name")?);
            if !self.eat(&TokenKind::ColonColon) {
                let alias = if self.eat_keyword(Keyword::As) {
                    Some(self.expect_ident("a new name after `as`")?)
                } else {
                    None
                };
                break UseTreeKind::Single { alias };
            }
        };

        Ok(UseTree {
            prefix,
            kind,
            span: self.span_since(start),
        })
    }

    /// `#included <"plik.xrh">;` albo `#included { "a.xrh", modul::b };`
    fn parse_include(&mut self) -> ParseResult<Include> {
        let directive = self.bump();
        let TokenKind::Directive(name) = directive.kind else {
            unreachable!("parse_include wywoływane tylko na dyrektywie")
        };
        if name != "included" {
            let error = Diagnostic::error(&E0106, directive.span)
                .label(format!("unknown directive `#{name}`"))
                .suggestion("to include a header, write:", "#included <\"file.xrh\">;");
            return Err(self.report(error));
        }

        let targets = match self.kind() {
            TokenKind::Lt => {
                let open = self.bump().span;
                let target = self.parse_include_target()?;
                if !self.eat_closing_angle() {
                    let found = crate::parser::describe(self.kind());
                    let error = Diagnostic::error(&E0100, self.span())
                        .label(format!("expected `>`, found {found}"))
                        .secondary(open, "to close this `<`");
                    return Err(self.report(error));
                }
                vec![target]
            }
            TokenKind::LBrace => self.parse_delimited(
                TokenKind::LBrace,
                TokenKind::RBrace,
                Self::parse_include_target,
            )?,
            _ => return Err(self.unexpected("`<\"file.xrh\">` or `{ ... }` after `#included`")),
        };

        self.expect_semicolon()?;
        Ok(Include { targets })
    }

    fn parse_include_target(&mut self) -> ParseResult<IncludeTarget> {
        if let TokenKind::Str(path) = self.kind() {
            let path = path.clone();
            let span = self.bump().span;
            return Ok(IncludeTarget::File { path, span });
        }
        if self.at_path_start() {
            return Ok(IncludeTarget::Module(self.parse_simple_path()?));
        }
        Err(self.unexpected("a header file like `\"math.xrh\"`"))
    }

    // ---------- typy danych ----------

    /// `struct Point { x : f64, y : f64 }`
    fn parse_struct(&mut self) -> ParseResult<Struct> {
        self.expect_keyword(Keyword::Struct)?;
        let name = self.expect_ident("a struct name")?;
        let generics = self.parse_generic_params()?;
        let fields =
            self.parse_delimited(TokenKind::LBrace, TokenKind::RBrace, Self::parse_field)?;
        Ok(Struct {
            name,
            generics,
            fields,
        })
    }

    /// `[public] nazwa : Typ`
    fn parse_field(&mut self) -> ParseResult<Field> {
        let start = self.span();
        let visibility = self.parse_visibility().unwrap_or_default();
        let name = self.expect_ident("a field name")?;
        self.expect(&TokenKind::Colon)?;
        let ty = self.parse_type()?;
        Ok(Field {
            visibility,
            name,
            ty,
            span: self.span_since(start),
        })
    }

    /// `enum Shape { Circle(f64), Rect(f64, f64), Empty }`
    fn parse_enum(&mut self) -> ParseResult<Enum> {
        self.expect_keyword(Keyword::Enum)?;
        let name = self.expect_ident("an enum name")?;
        let generics = self.parse_generic_params()?;
        let variants =
            self.parse_delimited(TokenKind::LBrace, TokenKind::RBrace, Self::parse_variant)?;
        Ok(Enum {
            name,
            generics,
            variants,
        })
    }

    fn parse_variant(&mut self) -> ParseResult<Variant> {
        let start = self.span();
        let name = self.expect_ident("a variant name")?;
        let kind = match self.kind() {
            TokenKind::LParen => VariantKind::Tuple(self.parse_delimited(
                TokenKind::LParen,
                TokenKind::RParen,
                Self::parse_type,
            )?),
            TokenKind::LBrace => VariantKind::Struct(self.parse_delimited(
                TokenKind::LBrace,
                TokenKind::RBrace,
                Self::parse_field,
            )?),
            _ => VariantKind::Unit,
        };
        Ok(Variant {
            name,
            kind,
            span: self.span_since(start),
        })
    }

    /// `trait Describe { fn describe(self) -> str; }`
    fn parse_trait(&mut self) -> ParseResult<Trait> {
        self.expect_keyword(Keyword::Trait)?;
        let name = self.expect_ident("a trait name")?;
        let generics = self.parse_generic_params()?;
        let items = self.parse_item_block()?;
        Ok(Trait {
            name,
            generics,
            items,
        })
    }

    /// `impl Point { ... }` albo `impl Describe for Point { ... }`
    fn parse_impl(&mut self) -> ParseResult<Impl> {
        self.expect_keyword(Keyword::Impl)?;
        let generics = self.parse_generic_params()?;
        let first = self.parse_type()?;

        let (trait_path, self_type) = if self.eat_keyword(Keyword::For) {
            let trait_path = self.type_into_trait(first)?;
            (Some(trait_path), self.parse_type()?)
        } else {
            (None, first)
        };

        let items = self.parse_item_block()?;
        Ok(Impl {
            generics,
            trait_path,
            self_type,
            items,
        })
    }

    fn type_into_trait(&mut self, ty: Type) -> ParseResult<Path> {
        match ty.kind {
            TypeKind::Path(path) => Ok(path),
            _ => {
                let error =
                    Diagnostic::error(&E0100, ty.span).label("expected a trait name before `for`");
                Err(self.report(error))
            }
        }
    }

    /// `{ elementy }` w `trait` i `impl`.
    fn parse_item_block(&mut self) -> ParseResult<Vec<Item>> {
        let open: Span = self.expect(&TokenKind::LBrace)?;
        let mut items = Vec::new();
        while !self.at(&TokenKind::RBrace) && !self.at_eof() {
            let before = self.span();
            match self.parse_item() {
                Ok(item) => items.push(item),
                Err(_) => {
                    self.skip_to_next_item();
                    if self.span() == before && !self.at(&TokenKind::RBrace) {
                        self.bump();
                    }
                }
            }
        }
        self.expect_closing(&TokenKind::RBrace, open)?;
        Ok(items)
    }

    /// `type Id = u64;`
    fn parse_type_alias(&mut self) -> ParseResult<TypeAlias> {
        self.expect_keyword(Keyword::Type)?;
        let name = self.expect_ident("a type name")?;
        let generics = self.parse_generic_params()?;
        self.expect(&TokenKind::Eq)?;
        let ty = self.parse_type()?;
        self.expect_semicolon()?;
        Ok(TypeAlias { name, generics, ty })
    }
}
