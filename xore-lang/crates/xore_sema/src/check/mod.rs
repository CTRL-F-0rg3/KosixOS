//! Sprawdzanie ciał funkcji: typy wyrażeń, zmienne, przepływ sterowania. Wynik to HIR.
//!
//! - `mod.rs`     — stan (zmienne, zakresy), ciało funkcji, bloki i instrukcje
//! - `expr.rs`    — wyrażenia: literały, nazwy, operatory, `as`
//! - `call.rs`    — wywołania, metody, `print`, struktury, pola, tablice
//! - `control.rs` — `if`, `match`, pętle, wzorce, `return`/`fail`/`?`/`catch`, przypisania

mod call;
mod control;
mod expr;

use std::collections::HashMap;

use xore_ast as ast;
use xore_diagnostics::{Diagnostic, E0300, E0301, E0310, E0405};
use xore_span::Span;

use crate::analyzer::{Analyzer, ConstState};
use crate::hir::{
    self, Block, Expr, ExprKind, FunctionId, Local, LocalId, ModuleId, Ownership, ParamMode, Stmt,
};
use crate::types::Type;

pub(crate) struct BodyChecker<'b, 'a> {
    pub analyzer: &'b mut Analyzer<'a>,
    pub module: ModuleId,
    /// Sprawdzana funkcja (`None` przy stałych i wartościach domyślnych parametrów).
    pub function: Option<FunctionId>,
    /// Typ z `impl`, w którym jest sprawdzana metoda (dla `Self`).
    pub self_type: Option<Type>,
    pub locals: Vec<Local>,
    /// Zakresy zmiennych: każdy blok dokłada swój. Szukamy od najbardziej wewnętrznego.
    scopes: Vec<Scope>,
    /// Ile pętli otacza bieżące miejsce (`break`/`continue` tylko wewnątrz pętli).
    pub loop_depth: usize,
}

/// Zmienne zadeklarowane w jednym bloku.
#[derive(Default)]
struct Scope {
    /// Widoczne nazwy (późniejsze `let` o tej samej nazwie zasłaniają wcześniejsze).
    names: HashMap<String, LocalId>,
    /// Wszystkie zmienne zakresu, w kolejności deklaracji (także zasłonięte).
    locals: Vec<LocalId>,
}

impl<'b, 'a> BodyChecker<'b, 'a> {
    pub fn new(
        analyzer: &'b mut Analyzer<'a>,
        module: ModuleId,
        function: Option<FunctionId>,
    ) -> Self {
        let self_type = function.and_then(|id| analyzer.function_info[id].self_type.clone());
        BodyChecker {
            analyzer,
            module,
            function,
            self_type,
            locals: Vec::new(),
            scopes: vec![Scope::default()],
            loop_depth: 0,
        }
    }

    // ---------- funkcje ----------

    /// Sprawdza ciało funkcji. `None` dla deklaracji bez ciała (`extern fn`, nagłówki).
    pub fn check_function(
        analyzer: &'b mut Analyzer<'a>,
        id: FunctionId,
        is_declaration: bool,
    ) -> Option<hir::Body> {
        let info = &analyzer.function_info[id];
        let (function, module) = (info.ast, info.module);
        if is_declaration || analyzer.functions[id].is_extern {
            return None;
        }

        let checker = BodyChecker::new(analyzer, module, Some(id));
        let mut body = match &function.form {
            ast::FunctionForm::Single(definition) => checker.check_single(id, definition)?,
            ast::FunctionForm::Clauses(clauses) => checker.check_clauses(id, clauses),
        };
        crate::ownership::check_body(analyzer, &mut body);
        Some(body)
    }

    fn check_single(
        mut self,
        id: FunctionId,
        definition: &ast::FunctionDefinition,
    ) -> Option<hir::Body> {
        let body = match &definition.body {
            ast::FunctionBody::None => return None,
            ast::FunctionBody::Block(block) => Some(block),
            ast::FunctionBody::Expr(_) => None,
        };

        // Parametry to pierwsze zmienne funkcji.
        let names = self.analyzer.function_info[id].parameter_names.clone();
        let types = self.analyzer.functions[id].parameters.clone();
        let modes = self.analyzer.functions[id].modes.clone();
        // Zwykły parametr jest pożyczony tylko do odczytu, `mut` — pożyczony do zmiany,
        // a `own` należy do funkcji (i jest zwalniany na jej końcu).
        let parameters: Vec<LocalId> = names
            .into_iter()
            .zip(types)
            .zip(modes)
            .map(|((name, ty), mode)| {
                let ownership = match mode {
                    ParamMode::Borrow => Ownership::Borrowed,
                    ParamMode::Mut => Ownership::MutBorrowed,
                    ParamMode::Own => Ownership::Owned,
                };
                self.declare_with_ownership(&name, ty, mode != ParamMode::Borrow, ownership)
            })
            .collect();

        // Klauzule nagłówka stają się instrukcjami na początku ciała.
        let mut statements = Vec::new();
        let mut ensures = None;
        for clause in &definition.header {
            match clause {
                ast::HeaderClause::Guard { condition, body } => {
                    let condition = self.check_condition(condition);
                    let then_block = self.check_block(body, Some(&Type::Unit));
                    let span = condition.span;
                    let guard = ExprKind::If {
                        condition: Box::new(condition),
                        then_block,
                        else_block: None,
                    };
                    statements.push(Stmt::Expr(Expr {
                        kind: guard,
                        ty: Type::Unit,
                        span,
                    }));
                }
                ast::HeaderClause::Requires(condition) => {
                    let condition = self.check_condition(condition);
                    let name = self.analyzer.functions[id].name.clone();
                    let span = condition.span;
                    let assert = ExprKind::Assert {
                        condition: Box::new(condition),
                        message: format!("`requires` of `{name}` failed"),
                    };
                    statements.push(Stmt::Expr(Expr {
                        kind: assert,
                        ty: Type::Unit,
                        span,
                    }));
                }
                ast::HeaderClause::Ensures(condition) => {
                    ensures = Some(self.check_ensures(id, condition))
                }
                ast::HeaderClause::WhereValue {
                    name,
                    ty,
                    value,
                    otherwise,
                } => {
                    statements.push(self.check_where(name, ty, value, otherwise.as_ref()));
                }
                ast::HeaderClause::WhereBound { parameter, .. } => {
                    self.analyzer
                        .unsupported(parameter.span, "type bounds (generics)");
                }
            }
        }

        let returns = self.analyzer.functions[id].returns.clone();
        let body_expr = match (body, &definition.body) {
            (Some(block), _) => {
                let block = self.check_block(block, Some(&returns));
                self.require_body_type(&block, &returns, definition);
                let span = block_span(definition);
                Expr {
                    ty: block.ty.clone(),
                    kind: ExprKind::Block(block),
                    span,
                }
            }
            (None, ast::FunctionBody::Expr(expr)) => self.check_expected(expr, &returns),
            _ => unreachable!("FunctionBody::None obsłużone wyżej"),
        };

        // Parametry `own` i zmienne z `where` są w zakresie całej funkcji.
        let drops = self.drops_of(&self.scopes[0]);
        let block = Block {
            ty: body_expr.ty.clone(),
            statements,
            tail: Some(Box::new(body_expr)),
            drops,
        };
        Some(hir::Body {
            locals: self.locals,
            parameters,
            block,
            ensures,
        })
    }

    /// Wartość ciała funkcji musi mieć typ wyniku (albo funkcja musi z niego wyjść wcześniej).
    fn require_body_type(
        &mut self,
        block: &Block,
        returns: &Type,
        definition: &ast::FunctionDefinition,
    ) {
        if block.ty.fits(returns) {
            return;
        }
        let expected = self.analyzer.type_name(returns);
        let found = self.analyzer.type_name(&block.ty);
        let ast::FunctionBody::Block(ast_block) = &definition.body else {
            return;
        };
        let span = match &ast_block.tail {
            Some(tail) => tail.span,
            None => Span {
                start: ast_block.span.end - 1,
                ..ast_block.span
            },
        };
        let mut error = Diagnostic::error(&E0300, span)
            .label(format!("expected `{expected}`, found `{found}`"))
            .secondary(
                definition.returns.ty.span,
                format!("`{expected}` because of the return type"),
            );
        if ast_block.tail.is_none() && *returns != Type::Unit {
            error = error
                .help("the last expression of the block is its value; remove the `;` after it");
        }
        self.analyzer.report(error);
    }

    /// `ensures (|wynik| warunek)` albo `ensures (warunek)`.
    fn check_ensures(&mut self, id: FunctionId, condition: &ast::Expr) -> hir::Ensures {
        let returns = self.analyzer.functions[id].returns.clone();
        self.push_scope();
        let (name, body) = match &condition.kind {
            ast::ExprKind::Closure {
                parameters, body, ..
            } if parameters.len() == 1 => {
                let name = match &parameters[0].pattern.kind {
                    ast::PatternKind::Binding { name, .. } => name.name.clone(),
                    _ => "_".to_string(),
                };
                (name, body.as_ref())
            }
            _ => ("result".to_string(), condition),
        };
        let result = self.declare_borrowed(&name, returns, false);
        let condition = self.check_condition(body);
        self.pop_scope();
        hir::Ensures { result, condition }
    }

    /// `where nazwa : Typ = wartość [else { ... }]`
    fn check_where(
        &mut self,
        name: &ast::Ident,
        ty: &ast::Type,
        value: &ast::Expr,
        otherwise: Option<&ast::Block>,
    ) -> Stmt {
        let ty = self.resolve_type(ty);

        let Some(otherwise) = otherwise else {
            let value = self.check_expected(value, &ty);
            let local = self.declare_local(&name.name, ty, false, name.span);
            return Stmt::Let { local, value };
        };

        // Z `else`: wartość to wynik funkcji, która może się nie udać.
        let checked = self.check_expr(value, None);
        let otherwise_block = self.check_block(otherwise, None);
        if !matches!(otherwise_block.ty, Type::Never | Type::Error) {
            let span = Span {
                start: otherwise.span.end - 1,
                ..otherwise.span
            };
            let error = Diagnostic::error(&E0405, span)
                .label("this block can finish normally")
                .help("end it with `return ...;` or `fail ...;`");
            self.analyzer.report(error);
        }

        match &checked.ty {
            Type::Fallible(inner, _) | Type::Optional(inner) if inner.fits(&ty) => {
                let local = self.declare_local(&name.name, ty, false, name.span);
                Stmt::LetElse {
                    local,
                    value: checked,
                    otherwise: otherwise_block,
                }
            }
            Type::Error => {
                let local = self.declare_local(&name.name, ty, false, name.span);
                Stmt::Let {
                    local,
                    value: checked,
                }
            }
            other => {
                let found = self.analyzer.type_name(other);
                let expected = self.analyzer.type_name(&ty);
                let error = Diagnostic::error(&E0300, checked.span)
                    .label(format!("expected a result that can fail (`{expected} ! ...` or `{expected}?`), found `{found}`"))
                    .note("`where ... else` handles errors; without `else` write `where x : T = value`");
                self.analyzer.report(error);
                let local = self.declare_local(&name.name, ty, false, name.span);
                Stmt::Let {
                    local,
                    value: checked,
                }
            }
        }
    }

    /// Funkcja wieloklauzulowa → jedno dopasowanie wszystkich parametrów naraz.
    fn check_clauses(mut self, id: FunctionId, clauses: &[ast::FunctionClause]) -> hir::Body {
        let types = self.analyzer.functions[id].parameters.clone();
        let returns = self.analyzer.functions[id].returns.clone();
        let span = self.analyzer.functions[id].span;

        let parameters: Vec<LocalId> = types
            .iter()
            .enumerate()
            .map(|(index, ty)| self.declare_borrowed(&format!("_{index}"), ty.clone(), false))
            .collect();
        let scrutinees: Vec<Expr> = parameters
            .iter()
            .zip(&types)
            .map(|(&local, ty)| Expr {
                kind: ExprKind::Local(local),
                ty: ty.clone(),
                span,
            })
            .collect();

        let mut arms = Vec::new();
        for clause in clauses
            .iter()
            .filter(|clause| clause.parameters.len() == types.len())
        {
            self.push_scope();
            let patterns: Vec<hir::Pattern> = clause
                .parameters
                .iter()
                .zip(&types)
                .map(|(parameter, ty)| self.check_pattern(&parameter.pattern, ty))
                .collect();
            let body = match &clause.body {
                ast::FunctionBody::Expr(expr) => self.check_expected(expr, &returns),
                ast::FunctionBody::Block(block) => {
                    let block = self.check_block(block, Some(&returns));
                    Expr {
                        ty: block.ty.clone(),
                        kind: ExprKind::Block(block),
                        span: clause.span,
                    }
                }
                ast::FunctionBody::None => Expr {
                    kind: ExprKind::Unit,
                    ty: Type::Error,
                    span: clause.span,
                },
            };
            self.pop_scope();
            arms.push(hir::MatchArm {
                patterns,
                guard: None,
                body,
            });
        }
        self.require_exhaustive(&arms, &types, span);

        let matched = Expr {
            kind: ExprKind::Match { scrutinees, arms },
            ty: returns.clone(),
            span,
        };
        let block = Block {
            statements: Vec::new(),
            tail: Some(Box::new(matched)),
            ty: returns,
            drops: Vec::new(),
        };
        hir::Body {
            locals: self.locals,
            parameters,
            block,
            ensures: None,
        }
    }

    // ---------- stałe ----------

    /// Sprawdza stałą (raz). Stałe mogą używać innych stałych, więc sprawdzamy je na żądanie.
    pub fn ensure_const_checked(analyzer: &'b mut Analyzer<'a>, id: usize) {
        match analyzer.consts[id].state {
            ConstState::Done => return,
            ConstState::Checking => {
                let span = analyzer.consts[id].ast.name.span;
                let error =
                    Diagnostic::error(&E0300, span).label("this constant depends on itself");
                analyzer.report(error);
                return;
            }
            ConstState::NotChecked => {}
        }
        analyzer.consts[id].state = ConstState::Checking;

        let (constant, module) = (analyzer.consts[id].ast, analyzer.consts[id].module);
        let mut checker = BodyChecker::new(analyzer, module, None);
        let ty = match &constant.ty {
            Some(ty) => checker.resolve_type(ty),
            None => {
                checker.report_missing_type(
                    constant.name.span,
                    &constant.name.name,
                    &constant.value,
                );
                Type::Error
            }
        };
        let value = checker.check_expected(&constant.value, &ty);

        let info = &mut checker.analyzer.consts[id];
        info.ty = ty;
        info.value = Some(value);
        info.state = ConstState::Done;
    }

    // ---------- bloki i instrukcje ----------

    pub fn check_block(&mut self, block: &ast::Block, expected: Option<&Type>) -> Block {
        self.push_scope();
        let mut statements = Vec::new();
        let mut diverges = false;

        for statement in &block.statements {
            let checked = self.check_statement(statement);
            if let Some(checked) = checked {
                diverges |= statement_diverges(&checked);
                statements.push(checked);
            }
        }

        let tail = block
            .tail
            .as_ref()
            .map(|tail| Box::new(self.check_expr(tail, expected)));
        let drops = self.pop_scope();

        let ty = match &tail {
            _ if diverges => Type::Never,
            Some(tail) => tail.ty.clone(),
            None => Type::Unit,
        };
        Block {
            statements,
            tail,
            ty,
            drops,
        }
    }

    fn check_statement(&mut self, statement: &ast::Stmt) -> Option<Stmt> {
        match &statement.kind {
            ast::StmtKind::Let(binding) => Some(self.check_let(binding)),
            ast::StmtKind::Const(constant) => {
                let ty = match &constant.ty {
                    Some(ty) => self.resolve_type(ty),
                    None => {
                        self.report_missing_type(
                            constant.name.span,
                            &constant.name.name,
                            &constant.value,
                        );
                        Type::Error
                    }
                };
                let value = self.check_expected(&constant.value, &ty);
                let local = self.declare_local(&constant.name.name, ty, false, constant.name.span);
                Some(Stmt::Let { local, value })
            }
            ast::StmtKind::Assign { target, op, value } => Some(Stmt::Expr(self.check_assign(
                target,
                *op,
                value,
                statement.span,
            ))),
            ast::StmtKind::Expr(expr) => {
                let checked = self.check_expr(expr, None);
                if let Type::Fallible(..) = checked.ty {
                    let error = Diagnostic::error(&E0310, expr.span)
                        .label("the error of this call is ignored")
                        .suggestion("pass it on with `?`:", "call()?;");
                    self.analyzer.report(error);
                }
                Some(Stmt::Expr(checked))
            }
        }
    }

    fn check_let(&mut self, binding: &ast::Let) -> Stmt {
        let (name, span) = match &binding.pattern.kind {
            ast::PatternKind::Binding { name, .. } => (name.name.clone(), name.span),
            ast::PatternKind::Wildcard => ("_".to_string(), binding.pattern.span),
            _ => {
                self.analyzer
                    .unsupported(binding.pattern.span, "destructuring patterns in `let`");
                ("_".to_string(), binding.pattern.span)
            }
        };

        let (ty, value) = match &binding.ty {
            Some(ty) => {
                let ty = self.resolve_type(ty);
                let value = self.check_expected(&binding.value, &ty);
                (ty, value)
            }
            None => {
                self.report_missing_type(span, &name, &binding.value);
                let value = self.check_expr(&binding.value, None);
                (value.ty.clone(), value)
            }
        };

        let mutable = binding.mutable
            || matches!(
                binding.pattern.kind,
                ast::PatternKind::Binding { mutable: true, .. }
            );
        let local = self.declare_local(&name, ty, mutable, span);
        Stmt::Let { local, value }
    }

    /// E0301 z podpowiedzią typu, jeśli wartość to prosty literał.
    fn report_missing_type(&mut self, span: Span, name: &str, value: &ast::Expr) {
        let guess = match &value.kind {
            ast::ExprKind::Int(_) => Some("i32"),
            ast::ExprKind::Float(_) => Some("f64"),
            ast::ExprKind::Str(_) => Some("str"),
            ast::ExprKind::Bool(_) => Some("bool"),
            ast::ExprKind::Char(_) => Some("char"),
            _ => None,
        };
        let mut error = Diagnostic::error(&E0301, span).label(format!("`{name}` has no type"));
        error = match guess {
            Some(ty) => error.suggestion("write the type:", format!("{name} : {ty}")),
            None => error.help(format!("write the type: `{name} : Type`")),
        };
        self.analyzer.report(error);
    }

    // ---------- zmienne i zakresy ----------

    pub fn push_scope(&mut self) {
        self.scopes.push(Scope::default());
    }

    /// Zamyka zakres i zwraca zmienne, które trzeba na jego końcu zwolnić.
    pub fn pop_scope(&mut self) -> Vec<LocalId> {
        let scope = self
            .scopes
            .pop()
            .expect("push_scope i pop_scope idą parami");
        self.drops_of(&scope)
    }

    /// Zmienna, która jest właścicielem swojej wartości (`let`, `where`).
    pub fn declare_local(&mut self, name: &str, ty: Type, mutable: bool, _span: Span) -> LocalId {
        self.declare_with_ownership(name, ty, mutable, Ownership::Owned)
    }

    /// Zmienna, która tylko pożycza wartość (zmienna pętli, nazwa z wzorca).
    pub fn declare_borrowed(&mut self, name: &str, ty: Type, mutable: bool) -> LocalId {
        self.declare_with_ownership(name, ty, mutable, Ownership::Borrowed)
    }

    pub fn declare_with_ownership(
        &mut self,
        name: &str,
        ty: Type,
        mutable: bool,
        ownership: Ownership,
    ) -> LocalId {
        let id = self.locals.len();
        self.locals.push(Local {
            name: name.to_string(),
            ty,
            mutable,
            ownership,
        });
        let scope = self
            .scopes
            .last_mut()
            .expect("zawsze jest co najmniej jeden zakres");
        if name != "_" {
            scope.names.insert(name.to_string(), id);
        }
        scope.locals.push(id);
        id
    }

    /// Zmienne zakresu `scope`, których wartość trzeba zwolnić na jego końcu.
    fn drops_of(&self, scope: &Scope) -> Vec<LocalId> {
        scope
            .locals
            .iter()
            .copied()
            .filter(|&local| {
                self.locals[local].ownership == Ownership::Owned
                    && self.analyzer.is_owned(&self.locals[local].ty)
            })
            .collect()
    }

    pub fn lookup_local(&self, name: &str) -> Option<LocalId> {
        self.scopes
            .iter()
            .rev()
            .find_map(|scope| scope.names.get(name).copied())
    }

    /// Nazwy zmiennych widocznych w tym miejscu (do podpowiedzi przy literówkach).
    pub fn visible_local_names(&self) -> Vec<String> {
        self.scopes
            .iter()
            .flat_map(|scope| scope.names.keys().cloned())
            .collect()
    }

    pub fn resolve_type(&mut self, ty: &ast::Type) -> Type {
        let module = self.module;
        let self_type = self.self_type.clone();
        self.analyzer.resolve_type(ty, module, self_type.as_ref())
    }

    // ---------- zgodność typów ----------

    /// Sprawdza wyrażenie i wymaga, żeby miało typ `expected`.
    pub fn check_expected(&mut self, expr: &ast::Expr, expected: &Type) -> Expr {
        let checked = self.check_expr(expr, Some(expected));
        self.require_type(checked, expected)
    }

    /// Zgłasza E0300 (albo E0310 dla nieobsłużonego błędu), jeśli typ się nie zgadza.
    pub fn require_type(&mut self, expr: Expr, expected: &Type) -> Expr {
        if expr.ty.fits(expected) {
            return expr;
        }
        let expected_name = self.analyzer.type_name(expected);
        let found_name = self.analyzer.type_name(&expr.ty);

        let error = match (&expr.ty, expected) {
            (Type::Fallible(inner, _), _) if inner.fits(expected) => {
                Diagnostic::error(&E0310, expr.span)
                    .label(format!(
                        "this can fail: it is `{found_name}`, not `{expected_name}`"
                    ))
                    .help("pass the error on with `?`, or give a fallback value with `catch`")
            }
            (Type::Int(_), Type::Float(_)) if matches!(expr.kind, ExprKind::Int(_)) => {
                Diagnostic::error(&E0300, expr.span)
                    .label(format!("expected `{expected_name}`, found an integer"))
                    .help("floating point literals need a decimal point, e.g. `1.0`")
            }
            (from, to) if from.is_numeric() && to.is_numeric() => {
                Diagnostic::error(&E0300, expr.span)
                    .label(format!("expected `{expected_name}`, found `{found_name}`"))
                    .help(format!("convert it explicitly: `... as {expected_name}`"))
            }
            (Type::Str, to) if to.is_numeric() => Diagnostic::error(&E0300, expr.span)
                .label(format!("expected `{expected_name}`, found `{found_name}`"))
                .note("text is never converted to a number implicitly"),
            _ => Diagnostic::error(&E0300, expr.span)
                .label(format!("expected `{expected_name}`, found `{found_name}`")),
        };
        self.analyzer.report(error);
        Expr {
            ty: Type::Error,
            ..expr
        }
    }

    /// Warunek `if`/`while`/`requires`: musi być `bool`.
    pub fn check_condition(&mut self, expr: &ast::Expr) -> Expr {
        self.check_expected(expr, &Type::Bool)
    }
}

/// Czy instrukcja na pewno kończy przepływ (np. `return x;`)?
fn statement_diverges(statement: &Stmt) -> bool {
    match statement {
        Stmt::Expr(expr) => expr.ty == Type::Never,
        Stmt::Let { value, .. } => value.ty == Type::Never,
        Stmt::LetElse { .. } => false,
    }
}

fn block_span(definition: &ast::FunctionDefinition) -> Span {
    match &definition.body {
        ast::FunctionBody::Block(block) => block.span,
        ast::FunctionBody::Expr(expr) => expr.span,
        ast::FunctionBody::None => definition.returns.ty.span,
    }
}
