//! Wywołania funkcji i metod, wbudowany `print`, struktury, pola i tablice.

use xore_ast as ast;
use xore_diagnostics::{
    Diagnostic, E0204, E0205, E0300, E0303, E0306, E0307, E0308, E0309, E0406, E0409, E0410, E0411,
    E0412,
};
use xore_span::Span;

use super::BodyChecker;
use super::expr::error_expr;
use crate::analyzer::{Binding, most_similar};
use crate::hir::{Block, Expr, ExprKind, FunctionId, LocalId, Ownership, ParamMode, Stmt};
use crate::types::{FloatType, IntType, POINTER_BITS, Type};

/// Typ wyniku `len()`.
const USIZE: Type = Type::Int(IntType {
    bits: POINTER_BITS,
    signed: false,
});

impl BodyChecker<'_, '_> {
    // ---------- wywołania ----------

    pub fn check_call(
        &mut self,
        callee: &ast::Expr,
        arguments: &[ast::Argument],
        expected: Option<&Type>,
        span: Span,
    ) -> Expr {
        let ast::ExprKind::Path(path) = &callee.kind else {
            return self.unsupported_expr(callee.span, "calls of computed values (closures)");
        };

        if let Some(name) = path.as_single_name() {
            if self.lookup_local(&name.name).is_some() {
                return self.unsupported_expr(callee.span, "closures and function values");
            }
            let shadowed = self
                .analyzer
                .lookup_in_module(self.module, &name.name)
                .is_some();
            if name.name == "print" && !shadowed {
                return self.check_print(arguments, span);
            }
            if name.name == "some" && !shadowed {
                return self.check_some(arguments, expected, span);
            }
            if !shadowed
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
            Some(Binding::Function(id)) => self.call_function(id, None, arguments, span),
            Some(Binding::Variant(id, variant)) => {
                self.check_variant(id, variant, Some(arguments), span)
            }
            Some(Binding::Struct(_)) => {
                let error = Diagnostic::error(&E0300, callee.span)
                    .label(format!("`{path}` is a struct, not a function"))
                    .suggestion("create it with:", format!("{path} {{ field: value }}"));
                self.analyzer.report(error);
                error_expr(span)
            }
            Some(_) => {
                let error = Diagnostic::error(&E0300, callee.span)
                    .label(format!("`{path}` is not a function"));
                self.analyzer.report(error);
                error_expr(span)
            }
            None => error_expr(span),
        }
    }

    /// Wywołanie funkcji `id`. `receiver` to wartość przed kropką w `x.metoda(...)` (pierwszy argument).
    pub fn call_function(
        &mut self,
        id: FunctionId,
        receiver: Option<Expr>,
        arguments: &[ast::Argument],
        span: Span,
    ) -> Expr {
        let function = &self.analyzer.functions[id];
        let (parameters, name, is_variadic, is_pure) = (
            function.parameters.clone(),
            function.name.clone(),
            function.is_variadic,
            function.is_pure,
        );
        let names = self.analyzer.function_info[id].parameter_names.clone();
        let defaults = self.analyzer.function_info[id].defaults.clone();
        let callee_module = self.analyzer.function_info[id].module;

        self.check_purity(&name, is_pure, span);

        // Każdy parametr dostaje dokładnie jedną wartość: z receivera, pozycyjnie, po nazwie albo domyślną.
        let mut slots: Vec<Option<Expr>> = vec![None; parameters.len()];
        let mut extra = Vec::new(); // dodatkowe argumenty funkcji z `...`
        let mut next_position = 0;
        if let Some(receiver) = receiver {
            slots[0] = Some(receiver);
            next_position = 1;
        }

        for argument in arguments {
            match &argument.name {
                Some(argument_name) => {
                    let Some(position) = names.iter().position(|name| *name == argument_name.name)
                    else {
                        let candidates: Vec<&str> = names.iter().map(String::as_str).collect();
                        let mut error = Diagnostic::error(&E0411, argument_name.span).label(
                            format!("`{name}` has no parameter `{}`", argument_name.name),
                        );
                        if let Some(similar) = most_similar(&argument_name.name, candidates) {
                            error = error.suggestion("did you mean", similar.to_string());
                        }
                        self.analyzer.report(error);
                        continue;
                    };
                    if slots[position].is_some() {
                        let error = Diagnostic::error(&E0411, argument_name.span).label(format!(
                            "parameter `{}` already has a value",
                            argument_name.name
                        ));
                        self.analyzer.report(error);
                        continue;
                    }
                    slots[position] =
                        Some(self.check_expected(&argument.value, &parameters[position]));
                }
                None => {
                    while next_position < slots.len() && slots[next_position].is_some() {
                        next_position += 1;
                    }
                    if next_position < slots.len() {
                        slots[next_position] =
                            Some(self.check_expected(&argument.value, &parameters[next_position]));
                        next_position += 1;
                    } else if is_variadic {
                        extra.push(self.check_variadic_argument(&argument.value));
                    } else {
                        let error = Diagnostic::error(&E0306, argument.value.span).label(format!(
                            "`{name}` takes {} argument(s), this one is extra",
                            parameters.len()
                        ));
                        self.analyzer.report(error);
                    }
                }
            }
        }

        // Brakujące argumenty: wartość domyślna albo błąd.
        let mut values = Vec::new();
        for (position, slot) in slots.into_iter().enumerate() {
            match slot {
                Some(value) => values.push(value),
                None => match defaults[position] {
                    Some(default) => {
                        // Wartość domyślną sprawdzamy w module funkcji, bez zmiennych wywołującego.
                        let mut checker = BodyChecker::new(self.analyzer, callee_module, None);
                        values.push(checker.check_expected(default, &parameters[position]));
                    }
                    None => {
                        let error = Diagnostic::error(&E0306, span).label(format!(
                            "missing argument for parameter `{}` of `{name}`",
                            names[position]
                        ));
                        self.analyzer.report(error);
                        values.push(error_expr(span));
                    }
                },
            }
        }
        let modes = self.analyzer.functions[id].modes.clone();
        self.check_mut_arguments(&values, &modes, &names);
        values.extend(extra);

        let ty = self.analyzer.functions[id].call_type();
        Expr {
            kind: ExprKind::Call {
                function: id,
                arguments: values,
            },
            ty,
            span,
        }
    }

    /// Argument parametru `mut` musi być miejscem, które wolno zmieniać: zmienną `mut`
    /// (albo jej polem czy elementem). Ta sama zmienna nie może trafić do wywołania drugi raz,
    /// bo funkcja widziałaby ją jednocześnie jako zmienianą i jako inną wartość.
    fn check_mut_arguments(&mut self, values: &[Expr], modes: &[ParamMode], names: &[String]) {
        for (position, value) in values.iter().enumerate() {
            if modes.get(position) != Some(&ParamMode::Mut) || value.ty == Type::Error {
                continue;
            }
            let Some(root) = place_root(value) else {
                let error = Diagnostic::error(&E0412, value.span)
                    .label(format!(
                        "`mut {}` needs a variable, not a temporary value",
                        names[position]
                    ))
                    .help("store the value in a `let mut` variable first and pass that variable");
                self.analyzer.report(error);
                continue;
            };
            if !self.locals[root].mutable {
                let name = self.locals[root].name.clone();
                let error = Diagnostic::error(&E0412, value.span)
                    .label(format!(
                        "`{name}` is not `mut`, so it cannot be passed to `mut {}`",
                        names[position]
                    ))
                    .suggestion("declare it as mutable:", format!("let mut {name} : ..."));
                self.analyzer.report(error);
                continue;
            }
            for (other_position, other) in values.iter().enumerate() {
                if other_position != position && place_root(other) == Some(root) {
                    let name = self.locals[root].name.clone();
                    let error = Diagnostic::error(&E0412, other.span)
                        .label(format!("`{name}` is used here too"))
                        .secondary(
                            value.span,
                            format!("while `mut {}` may change it here", names[position]),
                        );
                    self.analyzer.report(error);
                    break;
                }
            }
        }
    }

    /// Argument przekazywany przez `...` (np. do `printf`): typ bierze się z samej wartości.
    fn check_variadic_argument(&mut self, value: &ast::Expr) -> Expr {
        let checked = self.check_expr(value, None);
        let allowed = matches!(
            checked.ty,
            Type::Int(_) | Type::Float(_) | Type::Bool | Type::Char | Type::Str | Type::Error
        );
        if !allowed {
            let name = self.analyzer.type_name(&checked.ty);
            let error = Diagnostic::error(&E0303, checked.span)
                .label(format!("`{name}` cannot be passed through `...`"))
                .note("only numbers, `bool`, `char` and `str` can be passed to C functions");
            self.analyzer.report(error);
        }
        checked
    }

    /// Funkcja `pure` może wywoływać tylko funkcje `pure`.
    fn check_purity(&mut self, callee: &str, callee_is_pure: bool, span: Span) {
        let Some(current) = self.function else { return };
        let caller = &self.analyzer.functions[current];
        if caller.is_pure && !callee_is_pure {
            let (caller_name, caller_span) = (caller.name.clone(), caller.span);
            let error = Diagnostic::error(&E0406, span)
                .label(format!("`{callee}` is not `pure`"))
                .secondary(
                    caller_span,
                    format!("`{caller_name}` is declared `pure` here"),
                );
            self.analyzer.report(error);
        }
    }

    // ---------- print ----------

    /// `print(wartość)` — wypisuje wartość i znak nowej linii. Zamienia się na wywołanie
    /// odpowiedniej funkcji z `std::io` (np. `print_int`).
    fn check_print(&mut self, arguments: &[ast::Argument], span: Span) -> Expr {
        if !self.analyzer.options.std_available {
            let error = Diagnostic::error(&E0410, span)
                .label("`print` needs `std`, which is not available for `.elf`/`.bin`")
                .help(
                    "build a normal executable with `--emit exe`, or return the value from `main`",
                );
            self.analyzer.report(error);
            return error_expr(span);
        }
        let [argument] = arguments else {
            let error = Diagnostic::error(&E0306, span).label("`print` takes exactly one value");
            self.analyzer.report(error);
            return error_expr(span);
        };

        self.check_purity("print", false, span);
        let value = self.check_expr(&argument.value, None);
        let (function, wanted) = match &value.ty {
            Type::Str => ("print_str", Type::Str),
            Type::Int(int) if int.signed => ("print_int", Type::Int(IntType::I64)),
            Type::Int(_) => ("print_uint", Type::Int(IntType::U64)),
            Type::Float(_) => ("print_float", Type::Float(FloatType::F64)),
            Type::Bool => ("print_bool", Type::Bool),
            Type::Char => ("print_char", Type::Char),
            Type::Error => return error_expr(span),
            other => {
                let name = self.analyzer.type_name(other);
                let error = Diagnostic::error(&E0303, value.span)
                    .label(format!("cannot print `{name}`"))
                    .note("`print` supports numbers, `bool`, `char` and `str`");
                self.analyzer.report(error);
                return error_expr(span);
            }
        };

        let io = vec!["std".to_string(), "io".to_string()];
        let found = self
            .analyzer
            .module_by_path
            .get(&io)
            .and_then(|&module| self.analyzer.modules[module].items.get(function));
        let Some(&Binding::Function(id)) = found else {
            let error =
                Diagnostic::error(&E0410, span).label(format!("`std::io::{function}` is missing"));
            self.analyzer.report(error);
            return error_expr(span);
        };

        let value_span = value.span;
        let value = if value.ty == wanted {
            value
        } else {
            Expr {
                kind: ExprKind::Cast(Box::new(value)),
                ty: wanted,
                span: value_span,
            }
        };
        Expr {
            kind: ExprKind::Call {
                function: id,
                arguments: vec![value],
            },
            ty: Type::Unit,
            span,
        }
    }

    // ---------- warianty enumów ----------

    /// `Shape::Circle(2.0)` albo `Shape::Empty` (`arguments == None` — bez nawiasów).
    pub fn check_variant(
        &mut self,
        id: crate::hir::EnumId,
        variant: usize,
        arguments: Option<&[ast::Argument]>,
        span: Span,
    ) -> Expr {
        let enum_name = self.analyzer.enums[id].name.clone();
        let definition = &self.analyzer.enums[id].variants[variant];
        let (variant_name, field_types) = (definition.name.clone(), definition.fields.clone());
        let arguments = arguments.unwrap_or_default();

        if arguments.len() != field_types.len() {
            let expected = match field_types.len() {
                0 => format!(
                    "`{enum_name}::{variant_name}` holds no values; write it without parentheses"
                ),
                1 => format!("`{enum_name}::{variant_name}` holds 1 value"),
                count => format!("`{enum_name}::{variant_name}` holds {count} values"),
            };
            let error = Diagnostic::error(&E0306, span)
                .label(format!("{} given", arguments.len()))
                .note(expected);
            self.analyzer.report(error);
            return error_expr(span);
        }
        let mut fields = Vec::with_capacity(arguments.len());
        for (argument, ty) in arguments.iter().zip(&field_types) {
            if let Some(name) = &argument.name {
                let error = Diagnostic::error(&E0411, name.span)
                    .label("enum variants take values by position");
                self.analyzer.report(error);
            }
            fields.push(self.check_expected(&argument.value, ty));
        }
        Expr {
            kind: ExprKind::Variant {
                id,
                variant,
                fields,
            },
            ty: Type::Enum(id),
            span,
        }
    }

    // ---------- metody i pola ----------

    pub fn check_method_call(
        &mut self,
        receiver: &ast::Expr,
        method: &ast::Ident,
        arguments: &[ast::Argument],
        span: Span,
    ) -> Expr {
        let receiver = self.check_expr(receiver, None);

        match &receiver.ty {
            Type::Str if method.name == "len" && arguments.is_empty() => Expr {
                kind: ExprKind::StrLen(Box::new(receiver)),
                ty: USIZE,
                span,
            },
            Type::Array(_, length) if method.name == "len" && arguments.is_empty() => Expr {
                kind: ExprKind::Int(*length as u128),
                ty: USIZE,
                span,
            },
            Type::List(element) => {
                let element = element.as_ref().clone();
                self.check_list_method(receiver, element, method, arguments, span)
            }
            ty if method.name == "clone"
                && arguments.is_empty()
                && self
                    .analyzer
                    .methods_of(ty)
                    .is_none_or(|methods| !methods.contains_key("clone")) =>
            {
                let ty = receiver.ty.clone();
                Expr {
                    kind: ExprKind::Clone(Box::new(receiver)),
                    ty,
                    span,
                }
            }
            Type::Struct(_) | Type::Enum(_) => {
                let ty = receiver.ty.clone();
                let found = self
                    .analyzer
                    .methods_of(&ty)
                    .and_then(|methods| methods.get(&method.name))
                    .copied();
                let Some(function) = found else {
                    let type_name = self.analyzer.type_name(&ty);
                    let methods: Vec<String> = self
                        .analyzer
                        .methods_of(&ty)
                        .map(|methods| methods.keys().cloned().collect())
                        .unwrap_or_default();
                    let mut error = Diagnostic::error(&E0308, method.span)
                        .label(format!("`{type_name}` has no method `{}`", method.name));
                    if let Some(similar) =
                        most_similar(&method.name, methods.iter().map(String::as_str).collect())
                    {
                        error = error.suggestion("did you mean", similar.to_string());
                    }
                    self.analyzer.report(error);
                    return error_expr(span);
                };
                if !self.analyzer.function_info[function].takes_self {
                    let type_name = self.analyzer.type_name(&ty);
                    let error = Diagnostic::error(&E0308, method.span)
                        .label(format!("`{}` does not take `self`", method.name))
                        .suggestion(
                            "call it on the type:",
                            format!("{type_name}::{}(...)", method.name),
                        );
                    self.analyzer.report(error);
                    return error_expr(span);
                }
                self.call_function(function, Some(receiver), arguments, span)
            }
            Type::Error => error_expr(span),
            other => {
                let name = self.analyzer.type_name(other);
                let error = Diagnostic::error(&E0308, method.span)
                    .label(format!("`{name}` has no method `{}`", method.name));
                self.analyzer.report(error);
                error_expr(span)
            }
        }
    }

    /// Metody listy `[T]`: `len()`, `push(x)`, `pop()`, `clone()`.
    fn check_list_method(
        &mut self,
        list: Expr,
        element: Type,
        method: &ast::Ident,
        arguments: &[ast::Argument],
        span: Span,
    ) -> Expr {
        let expected_arguments = if method.name == "push" { 1 } else { 0 };
        let known = matches!(method.name.as_str(), "len" | "push" | "pop" | "clone");
        if !known {
            let error = Diagnostic::error(&E0308, method.span)
                .label(format!("lists have no method `{}`", method.name))
                .note("list methods: `len()`, `push(x)`, `pop()`, `clone()`");
            self.analyzer.report(error);
            return error_expr(span);
        }
        if arguments.len() != expected_arguments {
            let error = Diagnostic::error(&E0306, span).label(format!(
                "`{}` takes {expected_arguments} argument(s), found {}",
                method.name,
                arguments.len()
            ));
            self.analyzer.report(error);
            return error_expr(span);
        }

        let list_type = list.ty.clone();
        match method.name.as_str() {
            "len" => Expr {
                kind: ExprKind::ListLen(Box::new(list)),
                ty: USIZE,
                span,
            },
            "clone" => Expr {
                kind: ExprKind::Clone(Box::new(list)),
                ty: list_type,
                span,
            },
            "push" => {
                self.require_mutable_place(&list, "push");
                let value = self.check_expected(&arguments[0].value, &element);
                Expr {
                    kind: ExprKind::ListPush {
                        list: Box::new(list),
                        value: Box::new(value),
                    },
                    ty: Type::Unit,
                    span,
                }
            }
            _ => {
                self.require_mutable_place(&list, "pop");
                Expr {
                    kind: ExprKind::ListPop(Box::new(list)),
                    ty: Type::Optional(Box::new(element)),
                    span,
                }
            }
        }
    }

    /// `lista.push(x)` zmienia listę, więc lista musi być zmienną `mut` (albo jej polem...).
    fn require_mutable_place(&mut self, value: &Expr, method: &str) {
        if value.ty == Type::Error {
            return;
        }
        let Some(root) = place_root(value) else {
            let error = Diagnostic::error(&E0412, value.span)
                .label(format!(
                    "`{method}` changes the list, but this is a temporary value"
                ))
                .help("store the list in a `let mut` variable first");
            self.analyzer.report(error);
            return;
        };
        if !self.locals[root].mutable {
            let name = self.locals[root].name.clone();
            let error = Diagnostic::error(&E0412, value.span)
                .label(format!("`{method}` changes `{name}`, but it is not `mut`"))
                .suggestion("declare it as mutable:", format!("let mut {name} : ..."));
            self.analyzer.report(error);
        }
    }

    pub fn check_field(&mut self, object: &ast::Expr, field: &ast::Ident, span: Span) -> Expr {
        let object = self.check_expr(object, None);
        match &object.ty {
            Type::Struct(id) => match self.field_index(*id, field) {
                Some((index, ty)) => Expr {
                    kind: ExprKind::Field {
                        object: Box::new(object),
                        index,
                    },
                    ty,
                    span,
                },
                None => error_expr(span),
            },
            Type::Error => error_expr(span),
            other => {
                let name = self.analyzer.type_name(other);
                let error =
                    Diagnostic::error(&E0307, field.span).label(format!("`{name}` has no fields"));
                self.analyzer.report(error);
                error_expr(span)
            }
        }
    }

    /// Indeks i typ pola; zgłasza błąd, gdy pola nie ma albo jest prywatne.
    pub fn field_index(&mut self, id: usize, field: &ast::Ident) -> Option<(usize, Type)> {
        let fields = &self.analyzer.structs[id].fields;
        let Some(index) = fields
            .iter()
            .position(|candidate| candidate.name == field.name)
        else {
            let struct_name = self.analyzer.structs[id].name.clone();
            let names: Vec<String> = fields.iter().map(|f| f.name.clone()).collect();
            let mut error = Diagnostic::error(&E0307, field.span)
                .label(format!("`{struct_name}` has no field `{}`", field.name));
            if let Some(similar) =
                most_similar(&field.name, names.iter().map(String::as_str).collect())
            {
                error = error.suggestion("did you mean", similar.to_string());
            }
            error = error.note(format!("available fields: {}", names.join(", ")));
            self.analyzer.report(error);
            return None;
        };

        let info = &self.analyzer.struct_info[id];
        let is_public = info
            .ast
            .fields
            .get(index)
            .is_some_and(|f| f.visibility == ast::Visibility::Public);
        if info.module != self.module && !is_public {
            let struct_name = self.analyzer.structs[id].name.clone();
            let error = Diagnostic::error(&E0205, field.span)
                .label(format!(
                    "field `{}` of `{struct_name}` is private",
                    field.name
                ))
                .help("mark the field `public` in the struct definition");
            self.analyzer.report(error);
        }
        Some((index, self.analyzer.structs[id].fields[index].ty.clone()))
    }

    // ---------- struktury ----------

    pub fn check_struct_literal(
        &mut self,
        path: &ast::Path,
        fields: &[ast::FieldInit],
        base: Option<&ast::Expr>,
        span: Span,
    ) -> Expr {
        let id = if path
            .as_single_name()
            .is_some_and(|name| name.name == "Self")
        {
            match &self.self_type {
                Some(Type::Struct(id)) => Some(*id),
                _ => None,
            }
        } else {
            let segments: Vec<ast::Ident> = path
                .segments
                .iter()
                .map(|segment| segment.ident.clone())
                .collect();
            match self.analyzer.resolve_path(&segments, self.module) {
                Some(Binding::Struct(id)) => Some(id),
                Some(_) => {
                    let error = Diagnostic::error(&E0300, path.span)
                        .label(format!("`{path}` is not a struct"));
                    self.analyzer.report(error);
                    None
                }
                None => None,
            }
        };
        let Some(id) = id else {
            return error_expr(span);
        };

        let field_count = self.analyzer.structs[id].fields.len();
        let mut values: Vec<Option<Expr>> = vec![None; field_count];
        for field in fields {
            let Some((index, ty)) = self.field_index(id, &field.name) else {
                continue;
            };
            if values[index].is_some() {
                let error = Diagnostic::error(&E0204, field.name.span)
                    .label(format!("field `{}` is given twice", field.name.name));
                self.analyzer.report(error);
                continue;
            }
            let value = match &field.value {
                Some(value) => self.check_expected(value, &ty),
                None => {
                    // Skrót `Point { x }` znaczy `Point { x: x }`.
                    let as_path = ast::Expr {
                        kind: ast::ExprKind::Path(ast::Path {
                            segments: vec![ast::PathSegment {
                                ident: field.name.clone(),
                                generics: Vec::new(),
                            }],
                            span: field.name.span,
                        }),
                        span: field.name.span,
                    };
                    self.check_expected(&as_path, &ty)
                }
            };
            values[index] = Some(value);
        }

        let struct_type = Type::Struct(id);

        // `..base` — brakujące pola kopiujemy z innej wartości (obliczonej raz).
        if let Some(base) = base {
            let base = self.check_expected(base, &struct_type);
            // Pola bazy są przenoszone do nowej struktury po kolei, więc sama baza nie jest zwalniana.
            let temporary = self.declare_with_ownership(
                "_base",
                struct_type.clone(),
                false,
                Ownership::Temporary,
            );
            let base_value = Expr {
                kind: ExprKind::Local(temporary),
                ty: struct_type.clone(),
                span,
            };
            let field_types: Vec<Type> = self.analyzer.structs[id]
                .fields
                .iter()
                .map(|f| f.ty.clone())
                .collect();
            let fields: Vec<Expr> = values
                .into_iter()
                .enumerate()
                .map(|(index, value)| {
                    value.unwrap_or_else(|| Expr {
                        kind: ExprKind::Field {
                            object: Box::new(base_value.clone()),
                            index,
                        },
                        ty: field_types[index].clone(),
                        span,
                    })
                })
                .collect();
            let literal = Expr {
                kind: ExprKind::Struct { id, fields },
                ty: struct_type.clone(),
                span,
            };
            let block = Block {
                statements: vec![Stmt::Let {
                    local: temporary,
                    value: base,
                }],
                tail: Some(Box::new(literal)),
                ty: struct_type.clone(),
                drops: Vec::new(),
            };
            return Expr {
                kind: ExprKind::Block(block),
                ty: struct_type,
                span,
            };
        }

        let missing: Vec<String> = values
            .iter()
            .enumerate()
            .filter(|(_, value)| value.is_none())
            .map(|(index, _)| format!("`{}`", self.analyzer.structs[id].fields[index].name))
            .collect();
        if !missing.is_empty() {
            let error = Diagnostic::error(&E0309, span)
                .label(format!("missing {}", missing.join(", ")))
                .help("give every field a value, or copy the rest with `..other`");
            self.analyzer.report(error);
            return error_expr(span);
        }

        let fields = values
            .into_iter()
            .map(|value| value.expect("sprawdzone powyżej"))
            .collect();
        Expr {
            kind: ExprKind::Struct { id, fields },
            ty: struct_type,
            span,
        }
    }

    // ---------- tablice ----------

    pub fn check_array(
        &mut self,
        elements: &[ast::Expr],
        expected: Option<&Type>,
        span: Span,
    ) -> Expr {
        // Gdy otoczenie oczekuje listy (`let l : [i32] = [1, 2]`), te same nawiasy tworzą listę.
        if let Some(Type::List(element)) = expected {
            let values = elements
                .iter()
                .map(|value| self.check_expected(value, element))
                .collect();
            return Expr {
                kind: ExprKind::List(values),
                ty: Type::List(element.clone()),
                span,
            };
        }
        let mut element_type = match expected {
            Some(Type::Array(element, _)) => Some(element.as_ref().clone()),
            _ => None,
        };
        let mut values = Vec::new();
        for element in elements {
            let value = match &element_type {
                Some(ty) => self.check_expected(element, &ty.clone()),
                None => {
                    let value = self.check_expr(element, None);
                    element_type = Some(value.ty.clone());
                    value
                }
            };
            values.push(value);
        }
        let Some(element_type) = element_type else {
            let error = Diagnostic::error(&E0300, span)
                .label("the type of an empty array is unknown")
                .help("write the type: `let a : [i32; 0] = [];`");
            self.analyzer.report(error);
            return error_expr(span);
        };
        let ty = Type::Array(Box::new(element_type), values.len() as u64);
        Expr {
            kind: ExprKind::Array(values),
            ty,
            span,
        }
    }

    pub fn check_array_repeat(
        &mut self,
        value: &ast::Expr,
        count: &ast::Expr,
        expected: Option<&Type>,
        span: Span,
    ) -> Expr {
        let ast::ExprKind::Int(count) = count.kind else {
            return self.unsupported_expr(count.span, "array lengths other than integer literals");
        };
        let value = match expected {
            Some(Type::Array(element, _)) => self.check_expected(value, element),
            _ => self.check_expr(value, None),
        };
        let ty = Type::Array(Box::new(value.ty.clone()), count as u64);
        Expr {
            kind: ExprKind::ArrayRepeat {
                value: Box::new(value),
                count: count as u64,
            },
            ty,
            span,
        }
    }

    pub fn check_index(&mut self, object: &ast::Expr, index: &ast::Expr, span: Span) -> Expr {
        let array = self.check_expr(object, None);
        if let ast::ExprKind::Range {
            start,
            end,
            inclusive,
        } = &index.kind
        {
            return self.check_slice(array, Some(start), Some(end), *inclusive, index.span, span);
        }
        let index = self.check_expr(index, Some(&USIZE));
        if !index.ty.is_integer() && index.ty != Type::Error {
            let name = self.analyzer.type_name(&index.ty);
            let error = Diagnostic::error(&E0300, index.span)
                .label(format!("expected an integer index, found `{name}`"));
            self.analyzer.report(error);
        }
        match &array.ty {
            Type::Array(element, _) | Type::List(element) => {
                let ty = element.as_ref().clone();
                Expr {
                    kind: ExprKind::Index {
                        array: Box::new(array),
                        index: Box::new(index),
                    },
                    ty,
                    span,
                }
            }
            Type::Str => {
                let kind = ExprKind::StrByte {
                    text: Box::new(array),
                    index: Box::new(index),
                };
                Expr {
                    kind,
                    ty: Type::Int(IntType {
                        bits: 8,
                        signed: false,
                    }),
                    span,
                }
            }
            Type::Error => error_expr(span),
            other => {
                let name = self.analyzer.type_name(other);
                let error = Diagnostic::error(&E0303, array.span)
                    .label(format!("`{name}` cannot be indexed"));
                self.analyzer.report(error);
                error_expr(span)
            }
        }
    }

    /// `napis[start..end]`, `napis[start..]`, `napis[..end]`.
    fn check_slice(
        &mut self,
        text: Expr,
        start: Option<&ast::Expr>,
        end: Option<&ast::Expr>,
        inclusive: bool,
        range_span: Span,
        span: Span,
    ) -> Expr {
        if text.ty != Type::Str {
            if text.ty != Type::Error {
                let name = self.analyzer.type_name(&text.ty);
                let error = Diagnostic::error(&E0409, range_span).label(format!(
                    "slices of `{name}` are not supported yet; only `str` can be sliced"
                ));
                self.analyzer.report(error);
            }
            return error_expr(span);
        }
        let start = match start {
            Some(start) => self.check_expected(start, &USIZE),
            None => Expr {
                kind: ExprKind::Int(0),
                ty: USIZE,
                span: range_span,
            },
        };
        let end = match end {
            Some(end) => self.check_expected(end, &USIZE),
            None => Expr {
                kind: ExprKind::StrLen(Box::new(text.clone())),
                ty: USIZE,
                span: range_span,
            },
        };
        let kind = ExprKind::StrSlice {
            text: Box::new(text),
            start: Box::new(start),
            end: Box::new(end),
            inclusive,
        };
        Expr {
            kind,
            ty: Type::Str,
            span,
        }
    }
}

/// Zmienna, w której leży miejsce `x`, `x.pole` albo `x[i]` (dla innych wyrażeń `None`).
fn place_root(expr: &Expr) -> Option<LocalId> {
    match &expr.kind {
        ExprKind::Local(local) => Some(*local),
        ExprKind::Field { object, .. } => place_root(object),
        ExprKind::Index { array, .. } => place_root(array),
        _ => None,
    }
}
