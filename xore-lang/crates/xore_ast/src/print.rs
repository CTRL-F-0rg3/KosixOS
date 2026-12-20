//! Zwarty zapis tekstowy drzewa składni (styl S-wyrażeń).
//!
//! Każdy operator jest w nawiasie razem z argumentami, więc od razu widać,
//! jak parser zrozumiał kolejność działań:
//!
//! `1 + 2 * 3`  →  `(+ 1 (* 2 3))`
//! `x.f(1)?`    →  `(? (.f x 1))`
//!
//! Cały plik wypisuje `dump_module` (polecenie `xore ast`): każdy element w osobnej linii,
//! elementy `impl` i `trait` wcięte pod nim. Ten sam zapis tworzy parser w xore (selfhost),
//! więc oba parsery można porównać zwykłym `diff`. Dlatego zapis nie zależy od Rust:
//! liczby zmiennoprzecinkowe to ich tekst z kodu (bez `_`), a napisy używają tych samych
//! sekwencji ucieczki co `xore tokens`.

use std::fmt::{self, Display, Formatter, Write};

use crate::*;

/// Wypisuje cały plik: jeden element w linii. `source` to tekst pliku (stąd tekst liczb).
pub fn dump_module(module: &Module, source: &str) -> String {
    let mut printer = Printer {
        source: Some(source),
        out: String::new(),
    };
    for item in &module.items {
        printer.item(item, 0);
    }
    printer.out
}

/// Zapisuje napis tak jak `xore tokens`: `\n \t \r \0 \\` i cudzysłów `quote` z ukośnikiem,
/// inne znaki sterujące jako `\u{1b}`, reszta bez zmian.
pub fn escape(text: &str, quote: char) -> String {
    let mut escaped = String::new();
    for c in text.chars() {
        match c {
            '\n' => escaped.push_str("\\n"),
            '\t' => escaped.push_str("\\t"),
            '\r' => escaped.push_str("\\r"),
            '\0' => escaped.push_str("\\0"),
            '\\' => escaped.push_str("\\\\"),
            c if c == quote => {
                escaped.push('\\');
                escaped.push(c);
            }
            c if (c as u32) < 0x20 || c as u32 == 0x7F => {
                let _ = write!(escaped, "\\u{{{:x}}}", c as u32);
            }
            c => escaped.push(c),
        }
    }
    escaped
}

/// Pisze drzewo do `out`. Bez tekstu pliku (`source == None`, np. w `Display`) liczby
/// zmiennoprzecinkowe wypisuje sam Rust.
struct Printer<'a> {
    source: Option<&'a str>,
    out: String,
}

impl Printer<'_> {
    fn text(&mut self, text: &str) {
        self.out.push_str(text);
    }

    /// Elementy oddzielone `separator`, każdy wypisany przez `write`.
    fn list<T>(&mut self, items: &[T], separator: &str, mut write: impl FnMut(&mut Self, &T)) {
        for (index, item) in items.iter().enumerate() {
            if index > 0 {
                self.text(separator);
            }
            write(self, item);
        }
    }

    // ---------- elementy pliku ----------

    fn item(&mut self, item: &Item, depth: usize) {
        self.text(&"    ".repeat(depth));
        match &item.kind {
            ItemKind::Use(declaration) => {
                self.text("(use ");
                self.visibility(item.visibility);
                self.text(match declaration.source {
                    UseSource::Crate => "crate ",
                    UseSource::Library => "import ",
                });
                self.use_tree(&declaration.tree);
                self.text(")");
            }
            ItemKind::Include(include) => {
                self.text("(include");
                for target in &include.targets {
                    self.text(" ");
                    match target {
                        IncludeTarget::File { path, .. } => self.string(path),
                        IncludeTarget::Module(path) => self.path(path),
                    }
                }
                self.text(")");
            }
            ItemKind::Function(function) => self.function(function, item.visibility),
            ItemKind::Struct(definition) => {
                self.text("(struct ");
                self.visibility(item.visibility);
                self.text(&definition.name.name);
                self.generics(&definition.generics);
                for field in &definition.fields {
                    self.text(" ");
                    self.field(field);
                }
                self.text(")");
            }
            ItemKind::Enum(definition) => {
                self.text("(enum ");
                self.visibility(item.visibility);
                self.text(&definition.name.name);
                self.generics(&definition.generics);
                for variant in &definition.variants {
                    self.text(" ");
                    self.variant(variant);
                }
                self.text(")");
            }
            ItemKind::Trait(definition) => {
                self.text("(trait ");
                self.visibility(item.visibility);
                self.text(&definition.name.name);
                self.generics(&definition.generics);
                self.members(&definition.items, depth);
            }
            ItemKind::Impl(definition) => {
                self.text("(impl");
                self.generics(&definition.generics);
                if let Some(trait_path) = &definition.trait_path {
                    self.text(" ");
                    self.path(trait_path);
                    self.text(" for");
                }
                self.text(" ");
                self.ty(&definition.self_type);
                self.members(&definition.items, depth);
            }
            ItemKind::TypeAlias(alias) => {
                self.text("(type ");
                self.visibility(item.visibility);
                self.text(&alias.name.name);
                self.generics(&alias.generics);
                self.text(" ");
                self.ty(&alias.ty);
                self.text(")");
            }
            ItemKind::Const(constant) => {
                self.text("(const ");
                self.visibility(item.visibility);
                self.constant(constant);
                self.text(")");
            }
            ItemKind::Statement(statement) => self.statement(statement),
        }
        self.text("\n");
    }

    fn visibility(&mut self, visibility: Visibility) {
        if visibility == Visibility::Public {
            self.text("public ");
        }
    }

    /// Elementy `impl`/`trait`: każdy w osobnej linii, wcięty; `)` w linii za nimi.
    fn members(&mut self, items: &[Item], depth: usize) {
        if items.is_empty() {
            self.text(")");
            return;
        }
        self.text("\n");
        for item in items {
            self.item(item, depth + 1);
        }
        self.text(&"    ".repeat(depth));
        self.text(")");
    }

    fn use_tree(&mut self, tree: &UseTree) {
        for (index, name) in tree.prefix.iter().enumerate() {
            if index > 0 {
                self.text("::");
            }
            self.text(&name.name);
        }
        match &tree.kind {
            UseTreeKind::Single { alias: Some(alias) } => {
                self.text(" as ");
                self.text(&alias.name);
            }
            UseTreeKind::Single { alias: None } => {}
            UseTreeKind::Group(trees) => {
                if !tree.prefix.is_empty() {
                    self.text("::");
                }
                self.text("{");
                self.list(trees, ", ", Self::use_tree);
                self.text("}");
            }
        }
    }

    fn function(&mut self, function: &Function, visibility: Visibility) {
        self.text("(fn ");
        self.visibility(visibility);
        let modifiers = function.modifiers;
        let names = [
            (modifiers.is_pure, "pure "),
            (modifiers.is_const, "const "),
            (modifiers.is_inline, "inline "),
            (modifiers.is_async, "async "),
            (modifiers.is_extern, "extern "),
        ];
        for (present, name) in names {
            if present {
                self.text(name);
            }
        }
        self.text(&function.name.name);
        self.generics(&function.generics);
        match &function.form {
            FunctionForm::Single(definition) => {
                for parameters in &definition.parameter_lists {
                    self.text(" (");
                    self.list(parameters, ", ", Self::param);
                    self.text(")");
                }
                if definition.variadic {
                    self.text(" ...");
                }
                for clause in &definition.header {
                    self.text(" ");
                    self.header_clause(clause);
                }
                self.return_type(&definition.returns);
                self.function_body(&definition.body);
            }
            FunctionForm::Clauses(clauses) => {
                for clause in clauses {
                    self.text(" (| (");
                    self.list(&clause.parameters, ", ", Self::param);
                    self.text(")");
                    self.return_type(&clause.returns);
                    self.function_body(&clause.body);
                    self.text(")");
                }
            }
        }
        self.text(")");
    }

    fn return_type(&mut self, returns: &ReturnType) {
        self.text(" -> ");
        self.ty(&returns.ty);
        if let Some(error) = &returns.error {
            self.text(" ! ");
            self.ty(error);
        }
    }

    fn function_body(&mut self, body: &FunctionBody) {
        match body {
            FunctionBody::Block(block) => {
                self.text(" ");
                self.block(block);
            }
            FunctionBody::Expr(expr) => {
                self.text(" = ");
                self.expr(expr);
            }
            FunctionBody::None => self.text(" ;"),
        }
    }

    fn header_clause(&mut self, clause: &HeaderClause) {
        match clause {
            HeaderClause::Guard { condition, body } => {
                self.text("(guard ");
                self.expr(condition);
                self.text(" ");
                self.block(body);
            }
            HeaderClause::Requires(condition) => {
                self.text("(requires ");
                self.expr(condition);
            }
            HeaderClause::Ensures(condition) => {
                self.text("(ensures ");
                self.expr(condition);
            }
            HeaderClause::WhereValue {
                name,
                ty,
                value,
                otherwise,
            } => {
                self.text("(where ");
                self.text(&name.name);
                self.text(" : ");
                self.ty(ty);
                self.text(" ");
                self.expr(value);
                if let Some(otherwise) = otherwise {
                    self.text(" else ");
                    self.block(otherwise);
                }
            }
            HeaderClause::WhereBound { parameter, bounds } => {
                self.text("(where ");
                self.text(&parameter.name);
                self.text(" : ");
                self.list(bounds, " + ", Self::path);
            }
        }
        self.text(")");
    }

    /// `<T, U : Ord + Eq>`; nic, gdy brak parametrów.
    fn generics(&mut self, generics: &[GenericParam]) {
        if generics.is_empty() {
            return;
        }
        self.text(" <");
        self.list(generics, ", ", |printer, parameter| {
            printer.text(&parameter.name.name);
            if !parameter.bounds.is_empty() {
                printer.text(" : ");
                printer.list(&parameter.bounds, " + ", Self::path);
            }
        });
        self.text(">");
    }

    fn field(&mut self, field: &Field) {
        self.text("(");
        self.visibility(field.visibility);
        self.text(&field.name.name);
        self.text(" : ");
        self.ty(&field.ty);
        self.text(")");
    }

    fn variant(&mut self, variant: &Variant) {
        match &variant.kind {
            VariantKind::Unit => self.text(&variant.name.name),
            VariantKind::Tuple(types) => {
                self.text("(");
                self.text(&variant.name.name);
                for ty in types {
                    self.text(" ");
                    self.ty(ty);
                }
                self.text(")");
            }
            VariantKind::Struct(fields) => {
                self.text("(");
                self.text(&variant.name.name);
                self.text(" {");
                for field in fields {
                    self.text(" ");
                    self.field(field);
                }
                self.text(" })");
            }
        }
    }

    fn constant(&mut self, constant: &Const) {
        self.text(&constant.name.name);
        if let Some(ty) = &constant.ty {
            self.text(" : ");
            self.ty(ty);
        }
        self.text(" ");
        self.expr(&constant.value);
    }

    fn param(&mut self, param: &Param) {
        match param.mode {
            ParamMode::Borrow => {}
            ParamMode::Mut => self.text("mut "),
            ParamMode::Own => self.text("own "),
        }
        self.pattern(&param.pattern);
        if let Some(ty) = &param.ty {
            self.text(" : ");
            self.ty(ty);
        }
        if let Some(default) = &param.default {
            self.text(" = ");
            self.expr(default);
        }
    }

    // ---------- ścieżki, typy, wzorce ----------

    fn path(&mut self, path: &Path) {
        for (index, segment) in path.segments.iter().enumerate() {
            if index > 0 {
                self.text("::");
            }
            self.text(&segment.ident.name);
            if !segment.generics.is_empty() {
                self.text("<");
                self.list(&segment.generics, ", ", Self::ty);
                self.text(">");
            }
        }
    }

    fn ty(&mut self, ty: &Type) {
        match &ty.kind {
            TypeKind::Path(path) => self.path(path),
            TypeKind::Array { element, size } => {
                self.text("[");
                self.ty(element);
                if let Some(size) = size {
                    self.text("; ");
                    self.expr(size);
                }
                self.text("]");
            }
            TypeKind::Tuple(elements) => {
                self.text("(");
                self.list(elements, ", ", Self::ty);
                self.text(")");
            }
            TypeKind::Function {
                parameters,
                returns,
            } => {
                self.text("fn(");
                self.list(parameters, ", ", Self::ty);
                self.text(") -> ");
                self.ty(returns);
            }
            TypeKind::Optional(inner) => {
                self.ty(inner);
                self.text("?");
            }
        }
    }

    fn pattern(&mut self, pattern: &Pattern) {
        match &pattern.kind {
            PatternKind::Wildcard => self.text("_"),
            PatternKind::Binding { name, mutable } => {
                if *mutable {
                    self.text("mut ");
                }
                self.text(&name.name);
            }
            PatternKind::Literal(value) => self.expr(value),
            PatternKind::Range {
                start,
                end,
                inclusive,
            } => {
                self.expr(start);
                self.text(if *inclusive { "..=" } else { ".." });
                self.expr(end);
            }
            PatternKind::Tuple(elements) => {
                self.text("(");
                self.list(elements, ", ", Self::pattern);
                self.text(")");
            }
            PatternKind::TupleStruct { path, fields } => {
                self.path(path);
                self.text("(");
                self.list(fields, ", ", Self::pattern);
                self.text(")");
            }
            PatternKind::Struct {
                path,
                fields,
                has_rest,
            } => {
                self.path(path);
                self.text(" { ");
                self.list(fields, ", ", |printer, field| {
                    printer.text(&field.name.name);
                    if let Some(pattern) = &field.pattern {
                        printer.text(": ");
                        printer.pattern(pattern);
                    }
                });
                if *has_rest {
                    self.text(if fields.is_empty() { ".." } else { ", .." });
                }
                self.text(" }");
            }
            PatternKind::Path(path) => self.path(path),
            PatternKind::Or(alternatives) => self.list(alternatives, " | ", Self::pattern),
        }
    }

    // ---------- bloki i instrukcje ----------

    fn block(&mut self, block: &Block) {
        self.text("{");
        for statement in &block.statements {
            self.text(" ");
            self.statement(statement);
        }
        if let Some(tail) = &block.tail {
            self.text(" ");
            self.expr(tail);
        }
        self.text(" }");
    }

    fn statement(&mut self, statement: &Stmt) {
        match &statement.kind {
            StmtKind::Let(binding) => {
                self.text("(let ");
                if binding.mutable {
                    self.text("mut ");
                }
                self.pattern(&binding.pattern);
                if let Some(ty) = &binding.ty {
                    self.text(" : ");
                    self.ty(ty);
                }
                self.text(" ");
                self.expr(&binding.value);
                self.text(")");
            }
            StmtKind::Const(constant) => {
                self.text("(const ");
                self.constant(constant);
                self.text(")");
            }
            StmtKind::Assign { target, op, value } => {
                self.text("(");
                self.text(op.symbol());
                self.text(" ");
                self.expr(target);
                self.text(" ");
                self.expr(value);
                self.text(")");
            }
            StmtKind::Expr(expr) => self.expr(expr),
        }
        self.text(";");
    }

    // ---------- wyrażenia ----------

    fn string(&mut self, text: &str) {
        self.text("\"");
        self.text(&escape(text, '"'));
        self.text("\"");
    }

    fn float(&mut self, value: f64, expr: &Expr) {
        match self.source {
            Some(source) => {
                let text = &source[expr.span.start as usize..expr.span.end as usize];
                self.text(&text.replace('_', ""));
            }
            None => self.text(&format!("{value:?}")),
        }
    }

    /// `name: value` albo samo `value`, poprzedzone spacją.
    fn arguments(&mut self, arguments: &[Argument]) {
        for argument in arguments {
            self.text(" ");
            if let Some(name) = &argument.name {
                self.text(&name.name);
                self.text(": ");
            }
            self.expr(&argument.value);
        }
    }

    /// Wyrażenia, każde poprzedzone spacją.
    fn spaced(&mut self, exprs: &[Expr]) {
        for expr in exprs {
            self.text(" ");
            self.expr(expr);
        }
    }

    fn expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Int(value) => self.text(&value.to_string()),
            ExprKind::Float(value) => self.float(*value, expr),
            ExprKind::Str(text) => self.string(text),
            ExprKind::Format(parts) => {
                self.text("(f");
                for part in parts {
                    self.text(" ");
                    match part {
                        FormatPart::Text(text) => self.string(text),
                        FormatPart::Value(value) => self.expr(value),
                    }
                }
                self.text(")");
            }
            ExprKind::Char(c) => {
                self.text("'");
                self.text(&escape(&c.to_string(), '\''));
                self.text("'");
            }
            ExprKind::Bool(value) => self.text(if *value { "true" } else { "false" }),
            ExprKind::Unit => self.text("()"),
            ExprKind::Path(path) => self.path(path),
            ExprKind::Tuple(elements) => {
                self.text("(tuple");
                self.spaced(elements);
                self.text(")");
            }
            ExprKind::Array(elements) => {
                self.text("[");
                self.list(elements, " ", Self::expr);
                self.text("]");
            }
            ExprKind::ArrayRepeat { value, count } => {
                self.text("[");
                self.expr(value);
                self.text("; ");
                self.expr(count);
                self.text("]");
            }
            ExprKind::Map(entries) => {
                self.text("(map");
                for entry in entries {
                    self.text(" (");
                    self.expr(&entry.key);
                    self.text(" ");
                    self.expr(&entry.value);
                    self.text(")");
                }
                self.text(")");
            }
            ExprKind::StructLiteral { path, fields, base } => {
                self.text("(new ");
                self.path(path);
                for field in fields {
                    self.text(" ");
                    match &field.value {
                        Some(value) => {
                            self.text("(");
                            self.text(&field.name.name);
                            self.text(" ");
                            self.expr(value);
                            self.text(")");
                        }
                        None => self.text(&field.name.name),
                    }
                }
                if let Some(base) = base {
                    self.text(" ..");
                    self.expr(base);
                }
                self.text(")");
            }
            ExprKind::Block(block) => self.block(block),
            ExprKind::Unary { op, operand } => {
                self.text(match op {
                    UnaryOp::Negate => "(- ",
                    UnaryOp::Not => "(not ",
                    UnaryOp::BitNot => "(~ ",
                });
                self.expr(operand);
                self.text(")");
            }
            ExprKind::Binary { op, left, right } => {
                self.text("(");
                self.text(op.symbol());
                self.text(" ");
                self.expr(left);
                self.text(" ");
                self.expr(right);
                self.text(")");
            }
            ExprKind::Range {
                start,
                end,
                inclusive,
            } => {
                self.text(if *inclusive { "(..= " } else { "(.. " });
                self.expr(start);
                self.text(" ");
                self.expr(end);
                self.text(")");
            }
            ExprKind::Cast { value, ty } => {
                self.text("(as ");
                self.expr(value);
                self.text(" ");
                self.ty(ty);
                self.text(")");
            }
            ExprKind::Call { callee, arguments } => {
                self.text("(call ");
                self.expr(callee);
                self.arguments(arguments);
                self.text(")");
            }
            ExprKind::MethodCall {
                receiver,
                method,
                generics,
                arguments,
                optional,
            } => {
                self.text(if *optional { "(?." } else { "(." });
                self.text(&method.name);
                if !generics.is_empty() {
                    self.text("<");
                    self.list(generics, ", ", Self::ty);
                    self.text(">");
                }
                self.text(" ");
                self.expr(receiver);
                self.arguments(arguments);
                self.text(")");
            }
            ExprKind::Field {
                object,
                field,
                optional,
            } => {
                self.text(if *optional { "(?. " } else { "(. " });
                self.expr(object);
                self.text(" ");
                self.text(&field.name);
                self.text(")");
            }
            ExprKind::TupleField { object, index } => {
                self.text("(. ");
                self.expr(object);
                self.text(&format!(" {index})"));
            }
            ExprKind::Index { object, index } => {
                self.text("(index ");
                self.expr(object);
                self.text(" ");
                self.expr(index);
                self.text(")");
            }
            ExprKind::Try(inner) => {
                self.text("(? ");
                self.expr(inner);
                self.text(")");
            }
            ExprKind::Await(inner) => {
                self.text("(await ");
                self.expr(inner);
                self.text(")");
            }
            ExprKind::If {
                branches,
                else_block,
            } => {
                self.text("(if");
                for branch in branches {
                    self.text(" (");
                    self.expr(&branch.condition);
                    self.text(" ");
                    self.block(&branch.body);
                    self.text(")");
                }
                if let Some(else_block) = else_block {
                    self.text(" (else ");
                    self.block(else_block);
                    self.text(")");
                }
                self.text(")");
            }
            ExprKind::Match { scrutinee, arms } => {
                self.text("(match ");
                self.expr(scrutinee);
                for arm in arms {
                    self.text(" (");
                    self.pattern(&arm.pattern);
                    if let Some(guard) = &arm.guard {
                        self.text(" if ");
                        self.expr(guard);
                    }
                    self.text(" => ");
                    self.expr(&arm.body);
                    self.text(")");
                }
                self.text(")");
            }
            ExprKind::For {
                pattern,
                iterable,
                body,
            } => {
                self.text("(for ");
                self.pattern(pattern);
                self.text(" ");
                self.expr(iterable);
                self.text(" ");
                self.block(body);
                self.text(")");
            }
            ExprKind::While { condition, body } => {
                self.text("(while ");
                self.expr(condition);
                self.text(" ");
                self.block(body);
                self.text(")");
            }
            ExprKind::Closure {
                parameters,
                returns,
                body,
            } => {
                self.text("(|");
                self.list(parameters, ", ", Self::param);
                self.text("|");
                if let Some(returns) = returns {
                    self.text(" -> ");
                    self.ty(returns);
                }
                self.text(" ");
                self.expr(body);
                self.text(")");
            }
            ExprKind::Return(value) => {
                self.text("(return");
                if let Some(value) = value {
                    self.text(" ");
                    self.expr(value);
                }
                self.text(")");
            }
            ExprKind::Fail(value) => {
                self.text("(fail ");
                self.expr(value);
                self.text(")");
            }
            ExprKind::Break => self.text("break"),
            ExprKind::Continue => self.text("continue"),
        }
    }
}

// ---------- `Display` (np. `expr.to_string()` w testach parsera) ----------

/// Wypisuje jedną część drzewa bez tekstu pliku.
fn show(f: &mut Formatter<'_>, write: impl FnOnce(&mut Printer)) -> fmt::Result {
    let mut printer = Printer {
        source: None,
        out: String::new(),
    };
    write(&mut printer);
    f.write_str(&printer.out)
}

impl Display for Ident {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)
    }
}

impl Display for Path {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        show(f, |printer| printer.path(self))
    }
}

impl Display for Type {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        show(f, |printer| printer.ty(self))
    }
}

impl Display for Pattern {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        show(f, |printer| printer.pattern(self))
    }
}

impl Display for Param {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        show(f, |printer| printer.param(self))
    }
}

impl Display for Block {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        show(f, |printer| printer.block(self))
    }
}

impl Display for Stmt {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        show(f, |printer| printer.statement(self))
    }
}

impl Display for Expr {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        show(f, |printer| printer.expr(self))
    }
}
