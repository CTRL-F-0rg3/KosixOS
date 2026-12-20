//! Wyrażenia: literały, nazwy, operatory jedno- i dwuargumentowe, `as`.
//!
//! Typ literału liczbowego bierze się z miejsca, w którym stoi (`let x : u8 = 3` → `u8`).
//! Gdy nic go nie narzuca, liczba całkowita ma typ `i32`, a zmiennoprzecinkowa `f64`.

use xore_ast as ast;
use xore_diagnostics::{Diagnostic, E0300, E0303, E0304, E0305, E0306, E0410};
use xore_span::Span;

use super::BodyChecker;
use crate::analyzer::Binding;
use crate::hir::{BinaryOp, Expr, ExprKind, UnaryOp};
use crate::types::{FloatType, IntType, Type};

impl BodyChecker<'_, '_> {
    /// Sprawdza wyrażenie. `expected` to typ, którego oczekuje otoczenie (podpowiedź dla literałów);
    /// zgodność wymusza dopiero `check_expected`/`require_type`.
    pub fn check_expr(&mut self, expr: &ast::Expr, expected: Option<&Type>) -> Expr {
        let span = expr.span;
        match &expr.kind {
            ast::ExprKind::Int(value) => self.check_int_literal(*value, false, expected, span),
            ast::ExprKind::Float(value) => {
                let ty = match expected {
                    Some(Type::Float(FloatType::F32)) => Type::Float(FloatType::F32),
                    _ => Type::Float(FloatType::F64),
                };
                Expr {
                    kind: ExprKind::Float(*value),
                    ty,
                    span,
                }
            }
            ast::ExprKind::Str(text) => Expr {
                kind: ExprKind::Str(text.clone()),
                ty: Type::Str,
                span,
            },
            ast::ExprKind::Format(parts) => self.check_format(parts, span),
            ast::ExprKind::Char(c) => Expr {
                kind: ExprKind::Char(*c),
                ty: Type::Char,
                span,
            },
            ast::ExprKind::Bool(value) => Expr {
                kind: ExprKind::Bool(*value),
                ty: Type::Bool,
                span,
            },
            ast::ExprKind::Unit => Expr {
                kind: ExprKind::Unit,
                ty: Type::Unit,
                span,
            },

            ast::ExprKind::Path(path) => self.check_path(path, expected, span),
            ast::ExprKind::Unary { op, operand } => self.check_unary(*op, operand, expected, span),
            ast::ExprKind::Binary { op, left, right } => {
                self.check_binary(*op, left, right, expected, span)
            }
            ast::ExprKind::Cast { value, ty } => self.check_cast(value, ty, span),

            ast::ExprKind::Call { callee, arguments } => {
                self.check_call(callee, arguments, expected, span)
            }
            ast::ExprKind::MethodCall {
                receiver,
                method,
                generics,
                arguments,
                optional,
            } => {
                if *optional {
                    return self.unsupported_expr(span, "optional values (`?.`)");
                }
                if !generics.is_empty() {
                    return self.unsupported_expr(span, "generic methods");
                }
                self.check_method_call(receiver, method, arguments, span)
            }
            ast::ExprKind::Field {
                object,
                field,
                optional,
            } => {
                if *optional {
                    return self.unsupported_expr(span, "optional values (`?.`)");
                }
                self.check_field(object, field, span)
            }
            ast::ExprKind::Index { object, index } => self.check_index(object, index, span),
            ast::ExprKind::StructLiteral { path, fields, base } => {
                self.check_struct_literal(path, fields, base.as_deref(), span)
            }
            ast::ExprKind::Array(elements) => self.check_array(elements, expected, span),
            ast::ExprKind::ArrayRepeat { value, count } => {
                self.check_array_repeat(value, count, expected, span)
            }

            ast::ExprKind::Block(block) => {
                let block = self.check_block(block, expected);
                Expr {
                    ty: block.ty.clone(),
                    kind: ExprKind::Block(block),
                    span,
                }
            }
            ast::ExprKind::If {
                branches,
                else_block,
            } => self.check_if(branches, else_block.as_ref(), expected, span),
            ast::ExprKind::Match { scrutinee, arms } => {
                self.check_match(scrutinee, arms, expected, span)
            }
            ast::ExprKind::For {
                pattern,
                iterable,
                body,
            } => self.check_for(pattern, iterable, body, span),
            ast::ExprKind::While { condition, body } => self.check_while(condition, body, span),
            ast::ExprKind::Break | ast::ExprKind::Continue => self.check_loop_jump(expr),
            ast::ExprKind::Return(value) => self.check_return(value.as_deref(), span),
            ast::ExprKind::Fail(value) => self.check_fail(value, span),
            ast::ExprKind::Try(inner) => self.check_try(inner, span),

            ast::ExprKind::Range { .. } => {
                self.unsupported_expr(span, "ranges outside `for` loops and patterns")
            }
            ast::ExprKind::TupleField { .. } | ast::ExprKind::Tuple(_) => {
                self.unsupported_expr(span, "tuples")
            }
            ast::ExprKind::Map(_) => self.unsupported_expr(span, "maps"),
            ast::ExprKind::Closure { .. } => self.unsupported_expr(span, "closures"),
            ast::ExprKind::Await(_) => self.unsupported_expr(span, "`await`"),
        }
    }

    /// Zgłasza E0409 i zwraca wyrażenie typu `Error` (nie generuje kolejnych błędów).
    pub fn unsupported_expr(&mut self, span: Span, what: &str) -> Expr {
        self.analyzer.unsupported(span, what);
        error_expr(span)
    }

    // ---------- literały ----------

    fn check_int_literal(
        &mut self,
        value: u128,
        negative: bool,
        expected: Option<&Type>,
        span: Span,
    ) -> Expr {
        let int = match expected {
            Some(Type::Int(int)) => *int,
            _ => IntType::I32,
        };
        let limit = if negative {
            int.max_negative()
        } else {
            int.max_value()
        };
        if value > limit {
            let name = self.analyzer.type_name(&Type::Int(int));
            let sign = if negative { "-" } else { "" };
            let minimum = if int.signed {
                format!("-{}", int.max_negative())
            } else {
                "0".to_string()
            };
            let error = Diagnostic::error(&E0305, span)
                .label(format!("`{sign}{value}` does not fit in `{name}`"))
                .note(format!(
                    "`{name}` holds values from {minimum} to {}",
                    int.max_value()
                ));
            self.analyzer.report(error);
            return Expr {
                kind: ExprKind::Int(value),
                ty: Type::Error,
                span,
            };
        }
        Expr {
            kind: ExprKind::Int(value),
            ty: Type::Int(int),
            span,
        }
    }

    // ---------- nazwy ----------

    fn check_path(&mut self, path: &ast::Path, expected: Option<&Type>, span: Span) -> Expr {
        if path
            .segments
            .iter()
            .any(|segment| !segment.generics.is_empty())
        {
            return self.unsupported_expr(span, "generic functions");
        }

        if let Some(name) = path.as_single_name() {
            if let Some(local) = self.lookup_local(&name.name) {
                let ty = self.locals[local].ty.clone();
                return Expr {
                    kind: ExprKind::Local(local),
                    ty,
                    span,
                };
            }
            if name.name == "none"
                && self
                    .analyzer
                    .lookup_in_module(self.module, "none")
                    .is_none()
            {
                return self.check_none(expected, span);
            }
            if self
                .analyzer
                .lookup_in_module(self.module, &name.name)
                .is_none()
                && name.name != "crate"
                && !self
                    .analyzer
                    .module_by_path
                    .contains_key(&vec![name.name.clone()])
            {
                self.report_unknown_value(name);
                return error_expr(span);
            }
        }

        let segments: Vec<ast::Ident> = path
            .segments
            .iter()
            .map(|segment| segment.ident.clone())
            .collect();
        match self.analyzer.resolve_path(&segments, self.module) {
            Some(Binding::Const(id)) => {
                BodyChecker::ensure_const_checked(self.analyzer, id);
                match &self.analyzer.consts[id].value {
                    Some(value) => Expr {
                        span,
                        ..value.clone()
                    },
                    None => error_expr(span),
                }
            }
            Some(Binding::Function(_)) => {
                self.unsupported_expr(span, "functions used as values (without a call)")
            }
            Some(Binding::Variant(id, variant)) => self.check_variant(id, variant, None, span),
            Some(Binding::Enum(_)) => {
                let error = Diagnostic::error(&E0300, span)
                    .label(format!("`{path}` is a type, not a value"))
                    .help(format!("pick a variant, e.g. `{path}::...`"));
                self.analyzer.report(error);
                error_expr(span)
            }
            Some(Binding::Struct(_) | Binding::Alias(_)) => {
                let error = Diagnostic::error(&E0300, span)
                    .label(format!("`{path}` is a type, not a value"))
                    .help(format!("create a value with `{path} {{ field: value }}`"));
                self.analyzer.report(error);
                error_expr(span)
            }
            Some(Binding::Module(_)) => {
                let error = Diagnostic::error(&E0300, span)
                    .label(format!("`{path}` is a module, not a value"));
                self.analyzer.report(error);
                error_expr(span)
            }
            None => error_expr(span),
        }
    }

    // ---------- napisy f"..." ----------

    /// `f"x = {x}"`: każda wartość zamienia się na tekst funkcją z `std::fmt`.
    fn check_format(&mut self, parts: &[ast::FormatPart], span: Span) -> Expr {
        if !self.analyzer.options.std_available {
            let error = Diagnostic::error(&E0410, span)
                .label("`f\"...\"` needs `std`, which is not available for `.elf`/`.bin`");
            self.analyzer.report(error);
            return error_expr(span);
        }
        let mut pieces = Vec::new();
        for part in parts {
            let piece = match part {
                ast::FormatPart::Text(text) => Expr {
                    kind: ExprKind::Str(text.clone()),
                    ty: Type::Str,
                    span,
                },
                ast::FormatPart::Value(value) => {
                    let value = self.check_expr(value, None);
                    match self.convert_to_text(value) {
                        Some(piece) => piece,
                        None => return error_expr(span),
                    }
                }
            };
            pieces.push(piece);
        }
        Expr {
            kind: ExprKind::Format(pieces),
            ty: Type::Str,
            span,
        }
    }

    /// Wartość jako `str`: napis bez zmian, inne typy przez `std::fmt::..._text`.
    fn convert_to_text(&mut self, value: Expr) -> Option<Expr> {
        let (function, wanted) = match &value.ty {
            Type::Str => return Some(value),
            Type::Int(int) if int.signed => ("int_text", Type::Int(IntType::I64)),
            Type::Int(_) => ("uint_text", Type::Int(IntType::U64)),
            Type::Float(_) => ("float_text", Type::Float(FloatType::F64)),
            Type::Bool => ("bool_text", Type::Bool),
            Type::Char => ("char_text", Type::Char),
            Type::Error => return None,
            other => {
                let name = self.analyzer.type_name(other);
                let error = Diagnostic::error(&E0303, value.span)
                    .label(format!("`{name}` cannot be written into a string"))
                    .note("`f\"...\"` supports numbers, `bool`, `char` and `str`");
                self.analyzer.report(error);
                return None;
            }
        };
        let fmt = vec!["std".to_string(), "fmt".to_string()];
        let found = self
            .analyzer
            .module_by_path
            .get(&fmt)
            .and_then(|&module| self.analyzer.modules[module].items.get(function));
        let Some(&Binding::Function(id)) = found else {
            let error = Diagnostic::error(&E0410, value.span)
                .label(format!("`std::fmt::{function}` is missing"));
            self.analyzer.report(error);
            return None;
        };
        let span = value.span;
        let value = if value.ty == wanted {
            value
        } else {
            Expr {
                kind: ExprKind::Cast(Box::new(value)),
                ty: wanted,
                span,
            }
        };
        Some(Expr {
            kind: ExprKind::Call {
                function: id,
                arguments: vec![value],
            },
            ty: Type::Str,
            span,
        })
    }

    // ---------- wartości opcjonalne ----------

    /// `none` — typ (`T?`) bierze się z otoczenia, np. `let x : i32? = none`.
    fn check_none(&mut self, expected: Option<&Type>, span: Span) -> Expr {
        match expected {
            Some(ty @ Type::Optional(_)) => Expr {
                kind: ExprKind::None,
                ty: ty.clone(),
                span,
            },
            _ => {
                let error = Diagnostic::error(&E0300, span)
                    .label("the type of `none` is unknown here")
                    .help("use it where an optional type is expected, e.g. `let x : i32? = none;`");
                self.analyzer.report(error);
                error_expr(span)
            }
        }
    }

    /// `some(x)` — wartość opcjonalna, która jest.
    pub fn check_some(
        &mut self,
        arguments: &[ast::Argument],
        expected: Option<&Type>,
        span: Span,
    ) -> Expr {
        if arguments.len() != 1 || arguments[0].name.is_some() {
            let error = Diagnostic::error(&E0306, span).label("`some` takes exactly one value");
            self.analyzer.report(error);
            return error_expr(span);
        }
        let value = match expected {
            Some(Type::Optional(inner)) => self.check_expected(&arguments[0].value, inner),
            _ => self.check_expr(&arguments[0].value, None),
        };
        let ty = Type::Optional(Box::new(value.ty.clone()));
        Expr {
            kind: ExprKind::Some(Box::new(value)),
            ty,
            span,
        }
    }

    /// `opcja ?? zastępcza` — wartość z `some`, a dla `none` — `zastępcza`.
    fn check_or_else(
        &mut self,
        value: &ast::Expr,
        fallback: &ast::Expr,
        expected: Option<&Type>,
        span: Span,
    ) -> Expr {
        let hint = expected.map(|ty| Type::Optional(Box::new(ty.clone())));
        let value = self.check_expr(value, hint.as_ref());
        let inner = match &value.ty {
            Type::Optional(inner) => inner.as_ref().clone(),
            Type::Error => return error_expr(span),
            other => {
                let name = self.analyzer.type_name(other);
                let error = Diagnostic::error(&E0300, value.span).label(format!(
                    "`??` needs an optional value (`T?`), found `{name}`"
                ));
                self.analyzer.report(error);
                return error_expr(span);
            }
        };
        let fallback = self.check_expected(fallback, &inner);
        Expr {
            kind: ExprKind::OrElse {
                value: Box::new(value),
                fallback: Box::new(fallback),
            },
            ty: inner,
            span,
        }
    }

    /// „Nie ma takiej nazwy” — z podpowiedzią spośród zmiennych i elementów modułu.
    pub fn report_unknown_value(&mut self, name: &ast::Ident) {
        let locals = self.visible_local_names();
        let scope = &self.analyzer.modules[self.module];
        let items: Vec<String> = scope
            .items
            .keys()
            .chain(scope.imports.keys())
            .cloned()
            .collect();
        let mut candidates: Vec<&str> = locals.iter().map(String::as_str).collect();
        candidates.extend(items.iter().map(String::as_str));
        if self.analyzer.options.std_available {
            candidates.push("print");
        }
        self.analyzer.report_unknown_among(name, candidates);
    }

    // ---------- operatory ----------

    fn check_unary(
        &mut self,
        op: UnaryOp,
        operand: &ast::Expr,
        expected: Option<&Type>,
        span: Span,
    ) -> Expr {
        // `-128` jako literał: zakres sprawdzamy razem ze znakiem.
        let operand = match (&op, &operand.kind) {
            (UnaryOp::Negate, ast::ExprKind::Int(value)) => {
                self.check_int_literal(*value, true, expected, operand.span)
            }
            _ => self.check_expr(operand, expected),
        };
        let ty = operand.ty.clone();

        let valid = match op {
            UnaryOp::Negate => {
                matches!(ty, Type::Float(_)) || matches!(ty, Type::Int(int) if int.signed)
            }
            UnaryOp::Not => ty == Type::Bool,
            UnaryOp::BitNot => ty.is_integer(),
        };
        if !valid && ty != Type::Error {
            let name = self.analyzer.type_name(&ty);
            let (symbol, hint) = match op {
                UnaryOp::Negate => (
                    "-",
                    "only signed integers and floating point numbers can be negated",
                ),
                UnaryOp::Not => ("not", "`not` works on `bool`; for integers use `~`"),
                UnaryOp::BitNot => ("~", "`~` works on integers; for `bool` use `not`"),
            };
            let error = Diagnostic::error(&E0303, span)
                .label(format!("cannot apply `{symbol}` to `{name}`"))
                .note(hint);
            self.analyzer.report(error);
            return error_expr(span);
        }
        Expr {
            kind: ExprKind::Unary {
                op,
                operand: Box::new(operand),
            },
            ty,
            span,
        }
    }

    fn check_binary(
        &mut self,
        op: BinaryOp,
        left: &ast::Expr,
        right: &ast::Expr,
        expected: Option<&Type>,
        span: Span,
    ) -> Expr {
        match op {
            BinaryOp::Pipe => return self.check_pipe(left, right, span),
            BinaryOp::Catch => return self.check_catch(left, right, expected, span),
            BinaryOp::Coalesce => return self.check_or_else(left, right, expected, span),
            BinaryOp::And | BinaryOp::Or => {
                let left = self.check_condition(left);
                let right = self.check_condition(right);
                return binary(op, left, right, Type::Bool, span);
            }
            BinaryOp::Power | BinaryOp::ShiftLeft | BinaryOp::ShiftRight => {
                // Prawa strona to dowolna liczba całkowita, niezależnie od typu lewej.
                let left = self.check_expr(left, expected);
                let right = self.check_expr(right, None);
                return self.finish_power_or_shift(op, left, right, span);
            }
            _ => {}
        }

        let is_comparison = matches!(
            op,
            BinaryOp::Equal
                | BinaryOp::NotEqual
                | BinaryOp::Less
                | BinaryOp::LessEqual
                | BinaryOp::Greater
                | BinaryOp::GreaterEqual
        );
        let hint = if is_comparison { None } else { expected };
        let (left, right) = self.check_operands(left, right, hint);
        let (left_ty, right_ty) = (left.ty.clone(), right.ty.clone());

        if matches!(left_ty, Type::Error) || matches!(right_ty, Type::Error) {
            return binary(
                op,
                left,
                right,
                if is_comparison {
                    Type::Bool
                } else {
                    Type::Error
                },
                span,
            );
        }

        let operand_ok = match op {
            // Napisy, enumy, struktury, listy, tablice i `T?` porównujemy tylko `==` i `!=`
            // (napisy bajt po bajcie, reszta pole po polu).
            BinaryOp::Equal | BinaryOp::NotEqual
                if left_ty.is_comparable(&self.analyzer.structs, &self.analyzer.enums) =>
            {
                true
            }
            _ if is_comparison => matches!(
                left_ty,
                Type::Int(_) | Type::Float(_) | Type::Bool | Type::Char
            ),
            BinaryOp::BitAnd | BinaryOp::BitOr | BinaryOp::BitXor => {
                matches!(left_ty, Type::Int(_) | Type::Bool)
            }
            _ => left_ty.is_numeric(),
        };
        if !operand_ok {
            let name = self.analyzer.type_name(&left_ty);
            let mut error = Diagnostic::error(&E0303, span)
                .label(format!("cannot use `{}` with `{name}`", op.symbol()));
            if left_ty == Type::Str {
                error = error.note("operations on strings are not supported yet");
            }
            self.analyzer.report(error);
            return error_expr(span);
        }
        if !right_ty.fits(&left_ty) {
            let left_name = self.analyzer.type_name(&left_ty);
            let right_name = self.analyzer.type_name(&right_ty);
            let error = Diagnostic::error(&E0303, right.span)
                .label(format!("expected `{left_name}`, found `{right_name}`"))
                .secondary(left.span, format!("this is `{left_name}`"))
                .note(format!(
                    "both sides of `{}` must have the same type",
                    op.symbol()
                ))
                .help(format!(
                    "convert one side with `as`, e.g. `... as {left_name}`"
                ));
            self.analyzer.report(error);
            return error_expr(span);
        }

        let ty = if is_comparison { Type::Bool } else { left_ty };
        binary(op, left, right, ty, span)
    }

    /// Sprawdza obie strony operatora. Jeśli tylko lewa jest literałem (`1 + x`),
    /// najpierw sprawdzamy prawą, żeby literał dostał jej typ.
    pub fn check_operands(
        &mut self,
        left: &ast::Expr,
        right: &ast::Expr,
        hint: Option<&Type>,
    ) -> (Expr, Expr) {
        if is_plain_literal(left) && !is_plain_literal(right) {
            let right = self.check_expr(right, hint);
            let left = self.check_expr(left, Some(&right.ty));
            (left, right)
        } else {
            let left = self.check_expr(left, hint);
            let right = self.check_expr(right, Some(&left.ty));
            (left, right)
        }
    }

    fn finish_power_or_shift(&mut self, op: BinaryOp, left: Expr, right: Expr, span: Span) -> Expr {
        if matches!(left.ty, Type::Error) || matches!(right.ty, Type::Error) {
            return error_expr(span);
        }
        let left_ok = if op == BinaryOp::Power {
            left.ty.is_numeric()
        } else {
            left.ty.is_integer()
        };
        if !left_ok {
            let name = self.analyzer.type_name(&left.ty);
            let error = Diagnostic::error(&E0303, left.span)
                .label(format!("cannot use `{}` with `{name}`", op.symbol()));
            self.analyzer.report(error);
            return error_expr(span);
        }
        if !right.ty.is_integer() {
            let name = self.analyzer.type_name(&right.ty);
            let error = Diagnostic::error(&E0303, right.span)
                .label(format!("expected an integer, found `{name}`"))
                .note(format!(
                    "the right side of `{}` must be an integer",
                    op.symbol()
                ));
            self.analyzer.report(error);
            return error_expr(span);
        }
        let ty = left.ty.clone();
        binary(op, left, right, ty, span)
    }

    /// `a |> f(b)` to `f(a, b)`, a `a |> f` to `f(a)`.
    fn check_pipe(&mut self, value: &ast::Expr, function: &ast::Expr, span: Span) -> Expr {
        let first = ast::Argument {
            name: None,
            value: value.clone(),
        };
        match &function.kind {
            ast::ExprKind::Call { callee, arguments } => {
                let mut all = vec![first];
                all.extend(arguments.iter().cloned());
                self.check_call(callee, &all, None, span)
            }
            ast::ExprKind::Path(_) => self.check_call(function, &[first], None, span),
            _ => {
                let error = Diagnostic::error(&E0303, function.span)
                    .label("expected a function call after `|>`")
                    .suggestion("for example:", "value |> process(1)");
                self.analyzer.report(error);
                error_expr(span)
            }
        }
    }

    // ---------- as ----------

    fn check_cast(&mut self, value: &ast::Expr, ty: &ast::Type, span: Span) -> Expr {
        let target = self.resolve_type(ty);
        let value = self.check_expr(value, None);
        let from = value.ty.clone();

        let allowed = from == target
            || matches!((&from, &target), (Type::Error, _) | (_, Type::Error))
            || (from.is_numeric() && target.is_numeric())
            || (matches!(from, Type::Bool | Type::Char) && target.is_integer())
            // Liczba → znak: `u8` zawsze, `u32` jako kod Unicode (np. przy dekodowaniu UTF-8).
            || (matches!(from, Type::Int(IntType { bits: 8 | 32, signed: false })) && target == Type::Char);

        if !allowed {
            let from_name = self.analyzer.type_name(&from);
            let to_name = self.analyzer.type_name(&target);
            let mut error = Diagnostic::error(&E0304, span).label(format!(
                "cannot convert `{from_name}` to `{to_name}` with `as`"
            ));
            if target == Type::Char && from.is_integer() {
                error = error.help("only `u8` and `u32` convert to `char`: `value as u32 as char`");
            }
            self.analyzer.report(error);
            return error_expr(span);
        }
        Expr {
            kind: ExprKind::Cast(Box::new(value)),
            ty: target,
            span,
        }
    }
}

pub(crate) fn error_expr(span: Span) -> Expr {
    Expr {
        kind: ExprKind::Unit,
        ty: Type::Error,
        span,
    }
}

fn binary(op: BinaryOp, left: Expr, right: Expr, ty: Type, span: Span) -> Expr {
    Expr {
        kind: ExprKind::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
        },
        ty,
        span,
    }
}

/// Literał liczbowy bez narzuconego typu (`1`, `-2`, `3.5`).
fn is_plain_literal(expr: &ast::Expr) -> bool {
    match &expr.kind {
        ast::ExprKind::Int(_) | ast::ExprKind::Float(_) => true,
        ast::ExprKind::Unary {
            op: UnaryOp::Negate,
            operand,
        } => is_plain_literal(operand),
        _ => false,
    }
}
