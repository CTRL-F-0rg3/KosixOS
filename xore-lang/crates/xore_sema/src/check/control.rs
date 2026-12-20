//! Przepływ sterowania: `if`, `match`, wzorce, pętle, `return`, `fail`, `?`, `catch`, przypisania.

use xore_ast as ast;
use xore_diagnostics::{Diagnostic, E0300, E0303, E0306, E0310, E0311, E0400, E0401, E0402, E0404};
use xore_span::Span;

use super::BodyChecker;
use super::expr::error_expr;
use crate::analyzer::Binding;
use crate::hir::{BinaryOp, Block, Expr, ExprKind, MatchArm, Pattern, Place, PlaceKind};
use crate::types::Type;

impl BodyChecker<'_, '_> {
    // ---------- if ----------

    pub fn check_if(
        &mut self,
        branches: &[ast::IfBranch],
        else_block: Option<&ast::Block>,
        expected: Option<&Type>,
        span: Span,
    ) -> Expr {
        // Bez `else` całe `if` ma typ `unit`, więc gałęzie nie mogą zwracać wartości.
        let has_else = else_block.is_some();
        let mut result_type: Option<Type> = if has_else {
            expected.cloned()
        } else {
            Some(Type::Unit)
        };

        let mut checked = Vec::new();
        for branch in branches {
            let condition = self.check_condition(&branch.condition);
            let body = self.check_block(&branch.body, result_type.as_ref());
            let body = self.require_block(body, &mut result_type, &branch.body, has_else);
            checked.push((condition, body));
        }
        let mut else_checked = else_block.map(|block| {
            let body = self.check_block(block, result_type.as_ref());
            self.require_block(body, &mut result_type, block, true)
        });

        let ty = match (&result_type, has_else) {
            (_, false) => Type::Unit,
            (Some(ty), true) => ty.clone(),
            (None, true) => Type::Never, // wszystkie gałęzie kończą funkcję/pętlę
        };

        // `if a {} elif b {} else {}` → `if a {} else { if b {} else {} }`
        let mut result: Option<Expr> = None;
        for (condition, then_block) in checked.into_iter().rev() {
            let else_part = match result.take() {
                Some(inner) => Some(Block {
                    ty: inner.ty.clone(),
                    statements: Vec::new(),
                    tail: Some(Box::new(inner)),
                    drops: Vec::new(),
                }),
                None => else_checked.take(),
            };
            let kind = ExprKind::If {
                condition: Box::new(condition),
                then_block,
                else_block: else_part,
            };
            result = Some(Expr {
                kind,
                ty: ty.clone(),
                span,
            });
        }
        result.unwrap_or_else(|| error_expr(span))
    }

    /// Wszystkie gałęzie muszą mieć ten sam typ. Pierwsza gałąź, która nie jest `Never`, ustala go.
    fn require_block(
        &mut self,
        block: Block,
        result_type: &mut Option<Type>,
        ast_block: &ast::Block,
        has_else: bool,
    ) -> Block {
        if block.ty == Type::Never {
            return block;
        }
        match result_type {
            None => *result_type = Some(block.ty.clone()),
            Some(expected) if !block.ty.fits(expected) => {
                let expected_name = self.analyzer.type_name(expected);
                let found_name = self.analyzer.type_name(&block.ty);
                let span = ast_block
                    .tail
                    .as_ref()
                    .map_or(ast_block.span, |tail| tail.span);
                let mut error = Diagnostic::error(&E0300, span)
                    .label(format!("expected `{expected_name}`, found `{found_name}`"));
                if !has_else {
                    error = error.help("an `if` without `else` has no value; add an `else` branch");
                } else {
                    error = error.note("all branches must have the same type");
                }
                self.analyzer.report(error);
            }
            Some(_) => {}
        }
        block
    }

    // ---------- match ----------

    pub fn check_match(
        &mut self,
        scrutinee: &ast::Expr,
        arms: &[ast::MatchArm],
        expected: Option<&Type>,
        span: Span,
    ) -> Expr {
        let scrutinee = self.check_expr(scrutinee, None);
        let scrutinee_type = scrutinee.ty.clone();
        if let Type::Fallible(..) = scrutinee_type {
            let error = Diagnostic::error(&E0310, scrutinee.span)
                .label("this can fail; handle the error first with `?` or `catch`");
            self.analyzer.report(error);
        }

        let mut result_type: Option<Type> = expected.cloned();
        let mut checked = Vec::new();
        for arm in arms {
            self.push_scope();
            let pattern = self.check_pattern(&arm.pattern, &scrutinee_type);
            let guard = arm.guard.as_ref().map(|guard| self.check_condition(guard));
            let body = match &result_type {
                Some(ty) => {
                    let ty = ty.clone();
                    let body = self.check_expr(&arm.body, Some(&ty));
                    self.require_type(body, &ty)
                }
                None => self.check_expr(&arm.body, None),
            };
            if result_type.is_none() && body.ty != Type::Never {
                result_type = Some(body.ty.clone());
            }
            self.pop_scope();
            checked.push(MatchArm {
                patterns: vec![pattern],
                guard,
                body,
            });
        }

        self.require_exhaustive(&checked, &[scrutinee_type], span);
        let ty = result_type.unwrap_or(Type::Never);
        Expr {
            kind: ExprKind::Match {
                scrutinees: vec![scrutinee],
                arms: checked,
            },
            ty,
            span,
        }
    }

    /// Dopasowanie musi obsłużyć każdą wartość: potrzebne jest ramię bez warunku, które pasuje
    /// do wszystkiego (`_` albo nazwa), albo — dla `bool` — ramiona dla `true` i `false`.
    ///
    /// Dla enuma wystarczy, że każdy wariant ma ramię, którego wzorce pól pasują do wszystkiego
    /// (np. `Shape::Circle(r)`). Wzorce z konkretnymi wartościami w polach nie liczą się do pokrycia.
    pub fn require_exhaustive(&mut self, arms: &[MatchArm], types: &[Type], span: Span) {
        let unguarded = || arms.iter().filter(|arm| arm.guard.is_none());
        let catch_all = unguarded().any(|arm| arm.patterns.iter().all(is_irrefutable));
        let covers_bool = types == [Type::Bool]
            && [true, false]
                .iter()
                .all(|value| unguarded().any(|arm| matches_bool(&arm.patterns[0], *value)));
        if catch_all || covers_bool || types.contains(&Type::Error) {
            return;
        }

        if let [Type::Optional(_)] = types {
            let has_some = unguarded().any(|arm| covers_optional(&arm.patterns[0], true));
            let has_none = unguarded().any(|arm| covers_optional(&arm.patterns[0], false));
            if has_some && has_none {
                return;
            }
            let missing = if has_some { "none" } else { "some(...)" };
            let error = Diagnostic::error(&E0404, span)
                .label(format!("not handled: {missing}"))
                .suggestion(
                    "add an arm for it, or a last arm that catches the rest:",
                    "_ => ...",
                );
            self.analyzer.report(error);
            return;
        }

        if let [Type::Enum(id)] = types {
            let definition = &self.analyzer.enums[*id];
            let missing: Vec<String> = (0..definition.variants.len())
                .filter(|&variant| {
                    !unguarded().any(|arm| covers_variant(&arm.patterns[0], variant))
                })
                .map(|variant| {
                    format!("{}::{}", definition.name, definition.variants[variant].name)
                })
                .collect();
            if missing.is_empty() {
                return;
            }
            let error = Diagnostic::error(&E0404, span)
                .label(format!("not handled: {}", missing.join(", ")))
                .suggestion(
                    "add the missing variants, or a last arm that catches the rest:",
                    "_ => ...",
                );
            self.analyzer.report(error);
            return;
        }

        let error = Diagnostic::error(&E0404, span)
            .label("not every value is handled")
            .suggestion("add a last arm that catches the rest:", "_ => ...");
        self.analyzer.report(error);
    }

    // ---------- wzorce ----------

    pub fn check_pattern(&mut self, pattern: &ast::Pattern, ty: &Type) -> Pattern {
        match &pattern.kind {
            ast::PatternKind::Wildcard => Pattern::Wildcard,
            // `none` i `some(x)` przy wartości opcjonalnej (zwykła nazwa `none` nie miałaby sensu).
            ast::PatternKind::Binding {
                name,
                mutable: false,
            } if name.name == "none" && matches!(ty, Type::Optional(_)) => Pattern::None,
            ast::PatternKind::TupleStruct { path, fields }
                if is_some_path(path) && matches!(ty, Type::Optional(_)) =>
            {
                let Type::Optional(value_type) = ty else {
                    unreachable!()
                };
                if fields.len() != 1 {
                    let error = Diagnostic::error(&E0306, pattern.span)
                        .label("`some` holds exactly one value");
                    self.analyzer.report(error);
                    return Pattern::Wildcard;
                }
                Pattern::Some(Box::new(self.check_pattern(&fields[0], value_type)))
            }
            ast::PatternKind::Binding { name, mutable } => {
                Pattern::Binding(self.declare_borrowed(&name.name, ty.clone(), *mutable))
            }
            ast::PatternKind::Literal(value) => Pattern::Literal(self.check_expected(value, ty)),
            ast::PatternKind::Range {
                start,
                end,
                inclusive,
            } => {
                if !matches!(ty, Type::Int(_) | Type::Char | Type::Error) {
                    let name = self.analyzer.type_name(ty);
                    let error = Diagnostic::error(&E0303, pattern.span)
                        .label(format!("ranges cannot match `{name}`"));
                    self.analyzer.report(error);
                }
                let start = self.check_expected(start, ty);
                let end = self.check_expected(end, ty);
                Pattern::Range {
                    start: Box::new(start),
                    end: Box::new(end),
                    inclusive: *inclusive,
                }
            }
            ast::PatternKind::Or(alternatives) => {
                let checked: Vec<Pattern> = alternatives
                    .iter()
                    .map(|alternative| self.check_pattern(alternative, ty))
                    .collect();
                if checked
                    .iter()
                    .any(|alternative| matches!(alternative, Pattern::Binding(_)))
                {
                    self.analyzer
                        .unsupported(pattern.span, "variables inside `|` patterns");
                }
                Pattern::Or(checked)
            }
            ast::PatternKind::Tuple(_) => {
                self.analyzer.unsupported(pattern.span, "tuple patterns");
                Pattern::Wildcard
            }
            ast::PatternKind::Path(path) => {
                self.check_variant_pattern(path, None, ty, pattern.span)
            }
            ast::PatternKind::TupleStruct { path, fields } => {
                self.check_variant_pattern(path, Some(fields), ty, pattern.span)
            }
            ast::PatternKind::Struct { .. } => {
                self.analyzer.unsupported(pattern.span, "struct patterns");
                Pattern::Wildcard
            }
        }
    }

    /// `Shape::Circle(r)` / `Shape::Empty` — wariant enuma dopasowywanego typu.
    fn check_variant_pattern(
        &mut self,
        path: &ast::Path,
        fields: Option<&[ast::Pattern]>,
        ty: &Type,
        span: Span,
    ) -> Pattern {
        let segments: Vec<ast::Ident> = path
            .segments
            .iter()
            .map(|segment| segment.ident.clone())
            .collect();
        let Some(Binding::Variant(id, variant)) =
            self.analyzer.resolve_path(&segments, self.module)
        else {
            if self.analyzer.errors.is_empty() || !matches!(ty, Type::Error) {
                let error = Diagnostic::error(&E0303, span)
                    .label(format!("`{path}` is not an enum variant"));
                self.analyzer.report(error);
            }
            return Pattern::Wildcard;
        };
        if *ty != Type::Enum(id) {
            if *ty != Type::Error {
                let expected = self.analyzer.type_name(ty);
                let found = self.analyzer.enums[id].name.clone();
                let error = Diagnostic::error(&E0300, span)
                    .label(format!("expected a `{expected}` pattern, found `{found}`"));
                self.analyzer.report(error);
            }
            return Pattern::Wildcard;
        }

        let field_types = self.analyzer.enums[id].variants[variant].fields.clone();
        let given = fields.unwrap_or_default();
        if given.len() != field_types.len() {
            let name = format!(
                "{}::{}",
                self.analyzer.enums[id].name, self.analyzer.enums[id].variants[variant].name
            );
            let error = Diagnostic::error(&E0306, span).label(format!(
                "`{name}` holds {} value(s), the pattern has {}",
                field_types.len(),
                given.len()
            ));
            self.analyzer.report(error);
            return Pattern::Wildcard;
        }
        let fields = given
            .iter()
            .zip(&field_types)
            .map(|(pattern, ty)| self.check_pattern(pattern, ty))
            .collect();
        Pattern::Variant {
            id,
            variant,
            fields,
        }
    }

    // ---------- pętle ----------

    pub fn check_for(
        &mut self,
        pattern: &ast::Pattern,
        iterable: &ast::Expr,
        body: &ast::Block,
        span: Span,
    ) -> Expr {
        let name = match &pattern.kind {
            ast::PatternKind::Binding { name, .. } => name.name.clone(),
            ast::PatternKind::Wildcard => "_".to_string(),
            _ => {
                self.analyzer
                    .unsupported(pattern.span, "destructuring in `for`");
                "_".to_string()
            }
        };

        if let ast::ExprKind::Range {
            start,
            end,
            inclusive,
        } = &iterable.kind
        {
            let (start, end) = self.check_operands(start, end, None);
            let ty = start.ty.clone();
            if !ty.is_integer() && ty != Type::Error {
                let name = self.analyzer.type_name(&ty);
                let error = Diagnostic::error(&E0303, iterable.span)
                    .label(format!("cannot iterate over a range of `{name}`"));
                self.analyzer.report(error);
            }
            let end = self.require_type(end, &ty);
            self.push_scope();
            let variable = self.declare_borrowed(&name, ty, false);
            let body = self.check_loop_body(body);
            self.pop_scope();
            let kind = ExprKind::ForRange {
                variable,
                start: Box::new(start),
                end: Box::new(end),
                inclusive: *inclusive,
                body,
            };
            return Expr {
                kind,
                ty: Type::Unit,
                span,
            };
        }

        let array = self.check_expr(iterable, None);
        let element = match &array.ty {
            Type::Array(element, _) | Type::List(element) => element.as_ref().clone(),
            Type::Error => Type::Error,
            other => {
                let type_name = self.analyzer.type_name(other);
                let error = Diagnostic::error(&E0303, iterable.span)
                    .label(format!("cannot iterate over `{type_name}`"))
                    .note("`for` works with ranges (`0..10`), arrays and lists");
                self.analyzer.report(error);
                Type::Error
            }
        };
        self.push_scope();
        let variable = self.declare_borrowed(&name, element, false);
        let body = self.check_loop_body(body);
        self.pop_scope();
        Expr {
            kind: ExprKind::ForArray {
                variable,
                array: Box::new(array),
                body,
            },
            ty: Type::Unit,
            span,
        }
    }

    pub fn check_while(&mut self, condition: &ast::Expr, body: &ast::Block, span: Span) -> Expr {
        let condition = self.check_condition(condition);
        let body = self.check_loop_body(body);
        Expr {
            kind: ExprKind::While {
                condition: Box::new(condition),
                body,
            },
            ty: Type::Unit,
            span,
        }
    }

    fn check_loop_body(&mut self, body: &ast::Block) -> Block {
        self.loop_depth += 1;
        let block = self.check_block(body, Some(&Type::Unit));
        self.loop_depth -= 1;
        let mut unit = Some(Type::Unit);
        self.require_block(block, &mut unit, body, false)
    }

    pub fn check_loop_jump(&mut self, expr: &ast::Expr) -> Expr {
        let is_break = matches!(expr.kind, ast::ExprKind::Break);
        if self.loop_depth == 0 {
            let word = if is_break { "break" } else { "continue" };
            let error =
                Diagnostic::error(&E0402, expr.span).label(format!("`{word}` outside of a loop"));
            self.analyzer.report(error);
        }
        let kind = if is_break {
            ExprKind::Break
        } else {
            ExprKind::Continue
        };
        Expr {
            kind,
            ty: Type::Never,
            span: expr.span,
        }
    }

    // ---------- return, fail, ?, catch ----------

    pub fn check_return(&mut self, value: Option<&ast::Expr>, span: Span) -> Expr {
        let Some(function) = self.function else {
            let error = Diagnostic::error(&E0300, span).label("`return` outside of a function");
            self.analyzer.report(error);
            return error_expr(span);
        };
        let returns = self.analyzer.functions[function].returns.clone();
        let value = match value {
            Some(value) => Some(Box::new(self.check_expected(value, &returns))),
            None => {
                if !Type::Unit.fits(&returns) {
                    let name = self.analyzer.type_name(&returns);
                    let error = Diagnostic::error(&E0300, span).label(format!(
                        "this `return` has no value, but the function returns `{name}`"
                    ));
                    self.analyzer.report(error);
                }
                None
            }
        };
        Expr {
            kind: ExprKind::Return(value),
            ty: Type::Never,
            span,
        }
    }

    pub fn check_fail(&mut self, value: &ast::Expr, span: Span) -> Expr {
        let error_type = self
            .function
            .and_then(|function| self.analyzer.functions[function].error.clone());
        let Some(error_type) = error_type else {
            self.report_cannot_fail(span, "`fail`");
            let value = self.check_expr(value, None);
            return Expr {
                kind: ExprKind::Fail(Box::new(value)),
                ty: Type::Never,
                span,
            };
        };
        let value = self.check_expected(value, &error_type);
        Expr {
            kind: ExprKind::Fail(Box::new(value)),
            ty: Type::Never,
            span,
        }
    }

    pub fn check_try(&mut self, inner: &ast::Expr, span: Span) -> Expr {
        let value = self.check_expr(inner, None);
        let (ok, error) = match &value.ty {
            Type::Fallible(ok, error) => (ok.as_ref().clone(), error.as_ref().clone()),
            Type::Error => return error_expr(span),
            other => {
                let name = self.analyzer.type_name(other);
                let error = Diagnostic::error(&E0300, value.span)
                    .label(format!("`?` needs a result that can fail, found `{name}`"))
                    .note("only calls of functions with `-> T ! Error` can fail");
                self.analyzer.report(error);
                return error_expr(span);
            }
        };

        let function_error = self
            .function
            .and_then(|function| self.analyzer.functions[function].error.clone());
        match function_error {
            None => self.report_cannot_fail(span, "`?`"),
            Some(function_error) if !error.fits(&function_error) => {
                let expected = self.analyzer.type_name(&function_error);
                let found = self.analyzer.type_name(&error);
                let diagnostic = Diagnostic::error(&E0311, span)
                    .label(format!(
                        "this fails with `{found}`, but the function fails with `{expected}`"
                    ))
                    .help("handle the error here with `catch` instead");
                self.analyzer.report(diagnostic);
            }
            Some(_) => {}
        }
        Expr {
            kind: ExprKind::Try(Box::new(value)),
            ty: ok,
            span,
        }
    }

    fn report_cannot_fail(&mut self, span: Span, what: &str) {
        let mut error = Diagnostic::error(&E0311, span).label(format!(
            "{what} can only be used in a function that can fail"
        ));
        if let Some(function) = self.function {
            let (name, function_span) = (
                self.analyzer.functions[function].name.clone(),
                self.analyzer.functions[function].span,
            );
            error = error
                .secondary(function_span, format!("`{name}` has no error type"))
                .help("add an error type to the function: `-> T ! str`");
        }
        self.analyzer.report(error);
    }

    pub fn check_catch(
        &mut self,
        value: &ast::Expr,
        fallback: &ast::Expr,
        _expected: Option<&Type>,
        span: Span,
    ) -> Expr {
        let value = self.check_expr(value, None);
        let ok = match &value.ty {
            Type::Fallible(ok, _) => ok.as_ref().clone(),
            Type::Error => return error_expr(span),
            other => {
                let name = self.analyzer.type_name(other);
                let error = Diagnostic::error(&E0300, value.span).label(format!(
                    "`catch` needs a result that can fail, found `{name}`"
                ));
                self.analyzer.report(error);
                return error_expr(span);
            }
        };
        let fallback = self.check_expected(fallback, &ok);
        Expr {
            kind: ExprKind::Catch {
                value: Box::new(value),
                fallback: Box::new(fallback),
            },
            ty: ok,
            span,
        }
    }

    // ---------- przypisania ----------

    pub fn check_assign(
        &mut self,
        target: &ast::Expr,
        op: ast::AssignOp,
        value: &ast::Expr,
        span: Span,
    ) -> Expr {
        let Some(place) = self.check_place(target) else {
            self.check_expr(value, None);
            return error_expr(span);
        };

        let op = compound_operator(op);
        let value = match op {
            Some(BinaryOp::ShiftLeft | BinaryOp::ShiftRight) => self.check_expr(value, None),
            _ => self.check_expected(value, &place.ty),
        };

        if let Some(op) = op {
            let valid = match op {
                BinaryOp::BitAnd | BinaryOp::BitOr | BinaryOp::BitXor => {
                    matches!(place.ty, Type::Int(_) | Type::Bool)
                }
                BinaryOp::ShiftLeft | BinaryOp::ShiftRight => {
                    place.ty.is_integer() && value.ty.is_integer()
                }
                _ => place.ty.is_numeric(),
            };
            if !valid && place.ty != Type::Error && value.ty != Type::Error {
                let name = self.analyzer.type_name(&place.ty);
                let error = Diagnostic::error(&E0303, span)
                    .label(format!("cannot use `{}=` with `{name}`", op.symbol()));
                self.analyzer.report(error);
            }
        }

        Expr {
            kind: ExprKind::Assign {
                target: place,
                op,
                value: Box::new(value),
            },
            ty: Type::Unit,
            span,
        }
    }

    /// Lewa strona przypisania: zmienna (`mut`), jej pole albo element tablicy.
    fn check_place(&mut self, target: &ast::Expr) -> Option<Place> {
        match &target.kind {
            ast::ExprKind::Path(path) => {
                let name = path
                    .as_single_name()
                    .filter(|name| self.lookup_local(&name.name).is_some());
                let Some(name) = name else {
                    let error = Diagnostic::error(&E0401, target.span)
                        .label("only variables can be assigned");
                    self.analyzer.report(error);
                    return None;
                };
                let local = self.lookup_local(&name.name).expect("sprawdzone powyżej");
                if !self.locals[local].mutable {
                    let error = Diagnostic::error(&E0400, target.span)
                        .label(format!("cannot assign to `{}`, it is not `mut`", name.name))
                        .suggestion(
                            "declare it as mutable:",
                            format!("let mut {} : ...", name.name),
                        );
                    self.analyzer.report(error);
                }
                Some(Place {
                    kind: PlaceKind::Local(local),
                    ty: self.locals[local].ty.clone(),
                })
            }
            ast::ExprKind::Field {
                object,
                field,
                optional: false,
            } => {
                let base = self.check_place(object)?;
                let Type::Struct(id) = base.ty else {
                    let error = Diagnostic::error(&E0401, target.span)
                        .label("only struct fields can be assigned");
                    self.analyzer.report(error);
                    return None;
                };
                let (index, ty) = self.field_index(id, field)?;
                Some(Place {
                    kind: PlaceKind::Field {
                        base: Box::new(base),
                        index,
                    },
                    ty,
                })
            }
            ast::ExprKind::Index { object, index } => {
                let base = self.check_place(object)?;
                let (Type::Array(element, _) | Type::List(element)) = &base.ty else {
                    let error = Diagnostic::error(&E0401, target.span)
                        .label("only array elements can be assigned with `[...]`");
                    self.analyzer.report(error);
                    return None;
                };
                let ty = element.as_ref().clone();
                let index = self.check_expr(index, None);
                Some(Place {
                    kind: PlaceKind::Index {
                        base: Box::new(base),
                        index: Box::new(index),
                    },
                    ty,
                })
            }
            _ => {
                let error = Diagnostic::error(&E0401, target.span)
                    .label("this cannot be assigned to")
                    .note("only variables, fields (`p.x`) and array elements (`a[i]`) can be assigned");
                self.analyzer.report(error);
                None
            }
        }
    }
}

fn compound_operator(op: ast::AssignOp) -> Option<BinaryOp> {
    Some(match op {
        ast::AssignOp::Assign => return None,
        ast::AssignOp::Add => BinaryOp::Add,
        ast::AssignOp::Subtract => BinaryOp::Subtract,
        ast::AssignOp::Multiply => BinaryOp::Multiply,
        ast::AssignOp::Divide => BinaryOp::Divide,
        ast::AssignOp::Remainder => BinaryOp::Remainder,
        ast::AssignOp::BitAnd => BinaryOp::BitAnd,
        ast::AssignOp::BitOr => BinaryOp::BitOr,
        ast::AssignOp::BitXor => BinaryOp::BitXor,
        ast::AssignOp::ShiftLeft => BinaryOp::ShiftLeft,
        ast::AssignOp::ShiftRight => BinaryOp::ShiftRight,
    })
}

/// Wzorzec pasujący do każdej wartości.
fn is_irrefutable(pattern: &Pattern) -> bool {
    match pattern {
        Pattern::Wildcard | Pattern::Binding(_) => true,
        Pattern::Or(alternatives) => alternatives.iter().any(is_irrefutable),
        _ => false,
    }
}

fn matches_bool(pattern: &Pattern, value: bool) -> bool {
    match pattern {
        Pattern::Literal(Expr {
            kind: ExprKind::Bool(literal),
            ..
        }) => *literal == value,
        Pattern::Or(alternatives) => alternatives
            .iter()
            .any(|alternative| matches_bool(alternative, value)),
        other => is_irrefutable(other),
    }
}

/// Czy wzorzec pasuje do każdej wartości wariantu `variant`.
fn covers_variant(pattern: &Pattern, variant: usize) -> bool {
    match pattern {
        Pattern::Wildcard | Pattern::Binding(_) => true,
        Pattern::Variant {
            variant: matched,
            fields,
            ..
        } => *matched == variant && fields.iter().all(is_irrefutable),
        Pattern::Or(alternatives) => alternatives
            .iter()
            .any(|alternative| covers_variant(alternative, variant)),
        Pattern::Literal(_) | Pattern::Range { .. } | Pattern::Some(_) | Pattern::None => false,
    }
}

/// Czy wzorzec pasuje do każdej wartości `some(...)` (`some == true`) albo do `none`.
fn covers_optional(pattern: &Pattern, some: bool) -> bool {
    match pattern {
        Pattern::Wildcard | Pattern::Binding(_) => true,
        Pattern::Some(inner) => some && is_irrefutable(inner),
        Pattern::None => !some,
        Pattern::Or(alternatives) => alternatives
            .iter()
            .any(|alternative| covers_optional(alternative, some)),
        _ => false,
    }
}

/// Ścieżka `some` (jedna nazwa).
fn is_some_path(path: &ast::Path) -> bool {
    path.as_single_name()
        .is_some_and(|name| name.name == "some")
}
