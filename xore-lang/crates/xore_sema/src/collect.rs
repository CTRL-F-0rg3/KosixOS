//! Etapy analizy przed sprawdzaniem ciał funkcji: rejestracja elementów, importy,
//! sygnatury, metody z `impl`, a na końcu `main` i funkcje specjalne `std`.

use std::collections::HashMap;

use xore_ast as ast;
use xore_diagnostics::{Diagnostic, E0203, E0204, E0300, E0312, E0403, E0407, E0408};
use xore_loader::ModuleKind;
use xore_span::Span;

use crate::analyzer::{
    AliasInfo, Analyzer, Binding, ConstInfo, ConstState, EnumInfo, FunctionInfo, StructInfo,
};
use crate::check::BodyChecker;
use crate::hir::{self, EntryReturn, FunctionId, ModuleId};
use crate::types::{IntType, Type};

impl<'a> Analyzer<'a> {
    pub fn run(&mut self) {
        let module_count = self.loaded.modules.len();
        for index in 0..module_count {
            self.add_module(index);
        }
        for module in 0..module_count {
            self.register_items(module);
        }
        for module in 0..module_count {
            self.resolve_imports(module);
        }
        for module in 0..module_count {
            self.register_impls(module);
        }
        self.resolve_struct_fields();
        self.resolve_enum_variants();
        self.resolve_signatures();
        self.check_headers_match_definitions();
        self.check_constants();
        self.check_bodies();
        self.find_lang_items();
        if self.options.require_main {
            self.find_entry();
        }
    }

    // ---------- 1. elementy modułów ----------

    fn register_items(&mut self, module: ModuleId) {
        let loaded = self.loaded;
        for item in &loaded.modules[module].ast.items {
            let is_public = item.visibility == ast::Visibility::Public;
            match &item.kind {
                ast::ItemKind::Function(function) => {
                    let id = self.add_function(function, module, None, is_public);
                    self.define(module, &function.name, Binding::Function(id));
                }
                ast::ItemKind::Struct(definition) => {
                    let id = self.structs.len();
                    let symbol = format!(
                        "{}.{}",
                        self.modules[module].path.join("."),
                        definition.name.name
                    );
                    self.structs.push(hir::StructDef {
                        name: definition.name.name.clone(),
                        symbol,
                        fields: Vec::new(),
                    });
                    self.struct_info.push(StructInfo {
                        ast: definition,
                        module,
                        is_public,
                        methods: HashMap::new(),
                    });
                    if !definition.generics.is_empty() {
                        self.unsupported(definition.name.span, "generic structs");
                    }
                    self.define(module, &definition.name, Binding::Struct(id));
                }
                ast::ItemKind::Const(constant) => {
                    let id = self.consts.len();
                    self.consts.push(ConstInfo {
                        ast: constant,
                        module,
                        is_public,
                        ty: Type::Error,
                        value: None,
                        state: ConstState::NotChecked,
                    });
                    self.define(module, &constant.name, Binding::Const(id));
                }
                ast::ItemKind::TypeAlias(alias) => {
                    let id = self.aliases.len();
                    self.aliases.push(AliasInfo {
                        ast: alias,
                        module,
                        is_public,
                        resolved: None,
                    });
                    self.define(module, &alias.name, Binding::Alias(id));
                }
                ast::ItemKind::Statement(statement) => {
                    let error = Diagnostic::error(&E0403, statement.span)
                        .label("statements must be inside a function")
                        .help("move it into `main`, or use `const` for a constant value");
                    self.report(error);
                }
                ast::ItemKind::Enum(definition) => {
                    let id = self.enums.len();
                    let symbol = format!(
                        "{}.{}",
                        self.modules[module].path.join("."),
                        definition.name.name
                    );
                    self.enums.push(hir::EnumDef {
                        name: definition.name.name.clone(),
                        symbol,
                        variants: Vec::new(),
                    });
                    self.enum_info.push(EnumInfo {
                        ast: definition,
                        module,
                        is_public,
                        methods: HashMap::new(),
                    });
                    if !definition.generics.is_empty() {
                        self.unsupported(definition.name.span, "generic enums");
                    }
                    self.define(module, &definition.name, Binding::Enum(id));
                }
                ast::ItemKind::Trait(definition) => {
                    self.unsupported(definition.name.span, "traits")
                }
                // `use`, `#included` i `impl` — w kolejnych etapach.
                ast::ItemKind::Use(_) | ast::ItemKind::Include(_) | ast::ItemKind::Impl(_) => {}
            }
        }
    }

    /// Dodaje nazwę do modułu; zgłasza błąd, jeśli już jest.
    fn define(&mut self, module: ModuleId, name: &ast::Ident, binding: Binding) {
        if self.modules[module].items.contains_key(&name.name) {
            let error = Diagnostic::error(&E0204, name.span).label(format!(
                "`{}` is defined more than once in this module",
                name.name
            ));
            self.report(error);
            return;
        }
        self.modules[module]
            .items
            .insert(name.name.clone(), binding);
    }

    /// Rejestruje funkcję (bez typów — te ustala `resolve_signatures`).
    fn add_function(
        &mut self,
        function: &'a ast::Function,
        module: ModuleId,
        self_type: Option<Type>,
        is_public: bool,
    ) -> FunctionId {
        let modifiers = function.modifiers;
        let symbol = if modifiers.is_extern {
            function.name.name.clone() // funkcja z C — nazwa bez zmian
        } else {
            let mut parts = self.modules[module].path.clone();
            if let Some(ty) = &self_type {
                parts.push(self.type_name(ty));
            }
            parts.push(function.name.name.clone());
            parts.join(".")
        };

        let id = self.functions.len();
        self.functions.push(hir::Function {
            name: function.name.name.clone(),
            symbol,
            module,
            parameters: Vec::new(),
            modes: Vec::new(),
            returns: Type::Unit,
            error: None,
            body: None,
            is_extern: modifiers.is_extern,
            is_variadic: false,
            is_inline: modifiers.is_inline,
            is_pure: modifiers.is_pure,
            is_public,
            span: function.name.span,
        });
        self.function_info.push(FunctionInfo {
            ast: function,
            module,
            self_type,
            parameter_names: Vec::new(),
            defaults: Vec::new(),
            takes_self: false,
        });

        if modifiers.is_async {
            self.unsupported(function.name.span, "`async` functions");
        }
        if !function.generics.is_empty() {
            self.unsupported(function.name.span, "generic functions");
        }
        id
    }

    // ---------- 2. importy ----------

    fn resolve_imports(&mut self, module: ModuleId) {
        let loaded = self.loaded;
        for item in &loaded.modules[module].ast.items {
            if let ast::ItemKind::Use(declaration) = &item.kind {
                let mut prefix = match declaration.source {
                    ast::UseSource::Crate => vec![self.modules[module].path[0].clone()],
                    ast::UseSource::Library => Vec::new(),
                };
                if declaration.source == ast::UseSource::Crate && !self.modules[module].is_crate {
                    // `use crate::...` w bibliotece wskazuje na tę bibliotekę.
                    prefix = vec![self.modules[module].path[0].clone()];
                }
                self.import_tree(module, &declaration.tree, &prefix);
            }
        }

        // `#included` — wszystkie elementy nagłówka stają się widoczne w module.
        let includes: Vec<usize> = self
            .loaded
            .includes
            .iter()
            .filter(|(includer, _)| *includer == module)
            .map(|(_, header)| *header)
            .collect();
        for header in includes {
            let items: Vec<(String, Binding)> = self.modules[header]
                .items
                .iter()
                .map(|(name, binding)| (name.clone(), *binding))
                .collect();
            for (name, binding) in items {
                self.modules[module].imports.insert(name, binding);
            }
        }
    }

    fn import_tree(&mut self, module: ModuleId, tree: &ast::UseTree, prefix: &[String]) {
        let mut path = prefix.to_vec();
        path.extend(tree.prefix.iter().map(|ident| ident.name.clone()));

        match &tree.kind {
            ast::UseTreeKind::Group(children) => {
                for child in children {
                    self.import_tree(module, child, &path);
                }
            }
            ast::UseTreeKind::Single { alias } => {
                let Some(last) = tree.prefix.last() else {
                    return;
                };
                let Some(binding) = self.resolve_import(&path, last, module) else {
                    return;
                };
                let name = alias.as_ref().unwrap_or(last).name.clone();
                self.modules[module].imports.insert(name, binding);
            }
        }
    }

    /// Ścieżka z `use`: cały moduł albo element modułu.
    fn resolve_import(
        &mut self,
        path: &[String],
        last: &ast::Ident,
        from: ModuleId,
    ) -> Option<Binding> {
        if let Some(&module) = self.module_by_path.get(path) {
            return Some(Binding::Module(module));
        }
        let parent = &path[..path.len() - 1];
        let Some(&parent_module) = self.module_by_path.get(parent) else {
            // Brak pliku został już zgłoszony przy wczytywaniu (E0200/E0201).
            return None;
        };
        self.member_of_module(parent_module, last, from)
    }

    // ---------- 3. metody z `impl` ----------

    fn register_impls(&mut self, module: ModuleId) {
        let loaded = self.loaded;
        for item in &loaded.modules[module].ast.items {
            let ast::ItemKind::Impl(implementation) = &item.kind else {
                continue;
            };
            if implementation.trait_path.is_some() {
                self.unsupported(implementation.self_type.span, "trait implementations");
                continue;
            }
            let self_type = self.resolve_type(&implementation.self_type, module, None);
            if !matches!(self_type, Type::Struct(_) | Type::Enum(_)) {
                if self_type != Type::Error {
                    let error = Diagnostic::error(&E0300, implementation.self_type.span)
                        .label("`impl` blocks are only supported for structs and enums");
                    self.report(error);
                }
                continue;
            }

            for method in &implementation.items {
                let ast::ItemKind::Function(function) = &method.kind else {
                    self.unsupported(method.span, "items other than functions in `impl`");
                    continue;
                };
                let is_public = method.visibility == ast::Visibility::Public;
                let id = self.add_function(function, module, Some(self_type.clone()), is_public);
                let methods = match &self_type {
                    Type::Struct(struct_id) => &mut self.struct_info[*struct_id].methods,
                    Type::Enum(enum_id) => &mut self.enum_info[*enum_id].methods,
                    _ => unreachable!("sprawdzone wyżej"),
                };
                if methods.insert(function.name.name.clone(), id).is_some() {
                    let error = Diagnostic::error(&E0204, function.name.span).label(format!(
                        "method `{}` is defined more than once",
                        function.name.name
                    ));
                    self.report(error);
                }
            }
        }
    }

    // ---------- 4. pola struktur i sygnatury funkcji ----------

    fn resolve_struct_fields(&mut self) {
        for id in 0..self.structs.len() {
            let (definition, module) = (self.struct_info[id].ast, self.struct_info[id].module);
            let mut fields: Vec<hir::FieldDef> = Vec::new();
            for field in &definition.fields {
                if fields
                    .iter()
                    .any(|existing| existing.name == field.name.name)
                {
                    let error = Diagnostic::error(&E0204, field.name.span)
                        .label(format!("field `{}` is declared twice", field.name.name));
                    self.report(error);
                    continue;
                }
                let ty = self.resolve_type(&field.ty, module, Some(&Type::Struct(id)));
                fields.push(hir::FieldDef {
                    name: field.name.name.clone(),
                    ty,
                });
            }
            self.structs[id].fields = fields;
        }
    }

    fn resolve_enum_variants(&mut self) {
        for id in 0..self.enums.len() {
            let (definition, module) = (self.enum_info[id].ast, self.enum_info[id].module);
            let mut variants: Vec<hir::VariantDef> = Vec::new();
            for variant in &definition.variants {
                if variants
                    .iter()
                    .any(|existing| existing.name == variant.name.name)
                {
                    let error = Diagnostic::error(&E0204, variant.name.span)
                        .label(format!("variant `{}` is declared twice", variant.name.name));
                    self.report(error);
                    continue;
                }
                let fields = match &variant.kind {
                    ast::VariantKind::Unit => Vec::new(),
                    ast::VariantKind::Tuple(types) => types
                        .iter()
                        .map(|ty| self.resolve_type(ty, module, Some(&Type::Enum(id))))
                        .collect(),
                    ast::VariantKind::Struct(_) => {
                        self.unsupported(variant.span, "enum variants with named fields");
                        Vec::new()
                    }
                };
                variants.push(hir::VariantDef {
                    name: variant.name.name.clone(),
                    fields,
                });
            }
            self.enums[id].variants = variants;
        }
    }

    fn resolve_signatures(&mut self) {
        for id in 0..self.functions.len() {
            let info = &self.function_info[id];
            let (function, module, self_type) = (info.ast, info.module, info.self_type.clone());

            match &function.form {
                ast::FunctionForm::Single(definition) => {
                    self.resolve_single_signature(id, definition, module, self_type.as_ref());
                }
                ast::FunctionForm::Clauses(clauses) => {
                    self.resolve_clauses_signature(id, clauses, module)
                }
            }
        }
    }

    fn resolve_single_signature(
        &mut self,
        id: FunctionId,
        definition: &'a ast::FunctionDefinition,
        module: ModuleId,
        self_type: Option<&Type>,
    ) {
        if definition.parameter_lists.len() > 1 {
            self.unsupported(self.functions[id].span, "curried functions");
        }
        let parameters = definition
            .parameter_lists
            .first()
            .map(Vec::as_slice)
            .unwrap_or_default();

        let mut types = Vec::new();
        let mut modes = Vec::new();
        let mut names = Vec::new();
        let mut defaults = Vec::new();
        let mut takes_self = false;
        for (index, parameter) in parameters.iter().enumerate() {
            let name = match &parameter.pattern.kind {
                ast::PatternKind::Binding { name, .. } => name.name.clone(),
                _ => String::from("_"),
            };
            let ty = if name == "self" && parameter.ty.is_none() {
                takes_self = index == 0;
                match self_type {
                    Some(ty) => ty.clone(),
                    None => {
                        let error = Diagnostic::error(&E0203, parameter.span)
                            .label("`self` can only be used in methods inside `impl`");
                        self.report(error);
                        Type::Error
                    }
                }
            } else {
                match &parameter.ty {
                    Some(ty) => self.resolve_type(ty, module, self_type),
                    None => Type::Error, // brak typu zgłosił już parser (E0103)
                }
            };
            if parameter.mode == ast::ParamMode::Mut && parameter.default.is_some() {
                let error = Diagnostic::error(&E0300, parameter.span)
                    .label("a `mut` parameter cannot have a default value")
                    .note("`mut` borrows a variable of the caller, so the caller must always pass one");
                self.report(error);
            }
            types.push(ty);
            modes.push(parameter.mode);
            names.push(name);
            defaults.push(parameter.default.as_ref());
        }

        let returns = self.resolve_type(&definition.returns.ty, module, self_type);
        let error = definition
            .returns
            .error
            .as_ref()
            .map(|ty| self.resolve_type(ty, module, self_type));

        let function = &mut self.functions[id];
        function.parameters = types;
        function.modes = modes;
        function.returns = returns;
        function.error = error;
        function.is_variadic = definition.variadic;

        let info = &mut self.function_info[id];
        info.parameter_names = names;
        info.defaults = defaults;
        info.takes_self = takes_self;
    }

    /// Funkcja wieloklauzulowa: typ parametru na danej pozycji bierzemy z pierwszej
    /// klauzuli, która go podaje; typ wyniku — z pierwszej klauzuli.
    fn resolve_clauses_signature(
        &mut self,
        id: FunctionId,
        clauses: &'a [ast::FunctionClause],
        module: ModuleId,
    ) {
        let Some(first) = clauses.first() else { return };
        let count = first.parameters.len();
        let mut types = vec![None; count];

        for clause in clauses {
            if clause.parameters.len() != count {
                let error = Diagnostic::error(&E0300, clause.span).label(format!(
                    "expected {count} parameter(s), like the first clause"
                ));
                self.report(error);
                continue;
            }
            for (position, parameter) in clause.parameters.iter().enumerate() {
                if parameter.mode != ast::ParamMode::Borrow {
                    self.unsupported(
                        parameter.span,
                        "`mut`/`own` parameters in functions with clauses",
                    );
                }
                let Some(ty) = &parameter.ty else { continue };
                let resolved = self.resolve_type(ty, module, None);
                match &types[position] {
                    None => types[position] = Some(resolved),
                    Some(existing) if existing.fits(&resolved) || resolved.fits(existing) => {}
                    Some(existing) => {
                        let expected = self.type_name(existing);
                        let found = self.type_name(&resolved);
                        let error = Diagnostic::error(&E0300, ty.span)
                            .label(format!("expected `{expected}`, found `{found}`"))
                            .note("all clauses must use the same parameter types");
                        self.report(error);
                    }
                }
            }
        }

        let parameters: Vec<Type> = types
            .into_iter()
            .enumerate()
            .map(|(position, ty)| {
                ty.unwrap_or_else(|| {
                    let span = first.parameters[position].span;
                    let error = Diagnostic::error(&E0300, span)
                        .label("no clause gives this parameter a type")
                        .help("write the type in at least one clause, e.g. `(n : u64)`");
                    self.report(error);
                    Type::Error
                })
            })
            .collect();

        let returns = self.resolve_type(&first.returns.ty, module, None);
        let error = first
            .returns
            .error
            .as_ref()
            .map(|ty| self.resolve_type(ty, module, None));

        let function = &mut self.functions[id];
        function.modes = vec![ast::ParamMode::Borrow; parameters.len()];
        function.parameters = parameters;
        function.returns = returns;
        function.error = error;
        let info = &mut self.function_info[id];
        info.parameter_names = (0..count).map(|index| format!("_{index}")).collect();
        info.defaults = vec![None; count];
    }

    /// Deklaracja z nagłówka i definicja z pliku źródłowego muszą mieć te same typy.
    fn check_headers_match_definitions(&mut self) {
        let mut definitions: HashMap<&str, FunctionId> = HashMap::new();
        for (id, function) in self.functions.iter().enumerate() {
            if !self.modules[function.module].is_header {
                definitions.insert(&function.symbol, id);
            }
        }

        let mut errors = Vec::new();
        for declaration in self
            .functions
            .iter()
            .filter(|function| self.modules[function.module].is_header)
        {
            let Some(&definition_id) = definitions.get(declaration.symbol.as_str()) else {
                continue;
            };
            let definition = &self.functions[definition_id];
            if declaration.parameters != definition.parameters
                || declaration.modes != definition.modes
                || declaration.returns != definition.returns
                || declaration.error != definition.error
            {
                errors.push(
                    Diagnostic::error(&E0312, declaration.span)
                        .label(format!(
                            "`{}` is declared with different types here",
                            declaration.name
                        ))
                        .secondary(definition.span, "than in its definition here"),
                );
            }
        }
        self.errors.extend(errors);
    }

    // ---------- 5. stałe i ciała funkcji ----------

    fn check_constants(&mut self) {
        for id in 0..self.consts.len() {
            BodyChecker::ensure_const_checked(self, id);
        }
    }

    fn check_bodies(&mut self) {
        for id in 0..self.functions.len() {
            let module = self.function_info[id].module;
            let is_declaration = self.loaded.modules[module].kind == ModuleKind::Header;
            let body = BodyChecker::check_function(self, id, is_declaration);
            self.functions[id].body = body;
        }
    }

    // ---------- 6. main i funkcje specjalne ----------

    fn find_entry(&mut self) {
        let root = self.loaded.root;
        let Some(Binding::Function(id)) = self.modules[root].items.get("main").copied() else {
            let file = self.loaded.modules[root].file;
            let span = Span::new(file, 0, 0);
            let error = Diagnostic::error(&E0407, span)
                .label("this file has no `main` function")
                .suggestion("add:", "fn main() -> unit {}");
            self.report(error);
            return;
        };

        let function = &self.functions[id];
        let returns = match function.returns {
            Type::Unit => Some(EntryReturn::Unit),
            Type::Int(IntType::I32) => Some(EntryReturn::ExitCode),
            _ => None,
        };
        let error_ok = matches!(function.error, None | Some(Type::Str));
        match returns {
            Some(returns) if function.parameters.is_empty() && error_ok => {
                let fallible = function.error.is_some();
                self.entry = Some(hir::Entry {
                    function: id,
                    returns,
                    fallible,
                });
            }
            _ => {
                let span = function.span;
                let error = Diagnostic::error(&E0408, span)
                    .label("`main` must take no parameters and return `unit` or `i32`")
                    .note("an error type is allowed too: `fn main() -> unit ! str`");
                self.report(error);
            }
        }
    }

    fn find_lang_items(&mut self) {
        if !self.options.std_available {
            return;
        }
        let runtime = vec!["std".to_string(), "rt".to_string()];
        let Some(&module) = self.module_by_path.get(&runtime) else {
            return;
        };
        let function = |name: &str| match self.modules[module].items.get(name) {
            Some(Binding::Function(id)) => Some(*id),
            _ => None,
        };
        self.lang.panic = function("panic");
        self.lang.main_failed = function("main_failed");
    }
}
