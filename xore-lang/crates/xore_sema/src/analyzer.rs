//! Wspólny stan analizy: zakresy modułów, tablice funkcji, struktur i stałych,
//! oraz rozwiązywanie nazw (`a::b::c`) i typów.

use std::collections::HashMap;

use xore_ast as ast;
use xore_diagnostics::{Diagnostic, E0203, E0205, E0302, E0409};
use xore_loader::{ModuleKind, Origin, Program};
use xore_span::Span;

use crate::AnalyzeOptions;
use crate::hir::{self, EnumId, FunctionId, ModuleId, StructId};
use crate::types::{FloatType, Type};

pub(crate) type ConstId = usize;
pub(crate) type AliasId = usize;

/// Na co wskazuje nazwa na poziomie modułu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Binding {
    Function(FunctionId),
    Struct(StructId),
    Enum(EnumId),
    /// Wariant enuma: `Shape::Circle`.
    Variant(EnumId, usize),
    Const(ConstId),
    Alias(AliasId),
    Module(ModuleId),
}

pub(crate) struct ModuleScope {
    pub path: Vec<String>,
    /// Elementy zdefiniowane w tym module.
    pub items: HashMap<String, Binding>,
    /// Nazwy dodane przez `use` i `#included`.
    pub imports: HashMap<String, Binding>,
    pub is_crate: bool,
    pub is_header: bool,
}

pub(crate) struct StructInfo<'a> {
    pub ast: &'a ast::Struct,
    pub module: ModuleId,
    pub is_public: bool,
    /// Metody z bloków `impl`.
    pub methods: HashMap<String, FunctionId>,
}

pub(crate) struct EnumInfo<'a> {
    pub ast: &'a ast::Enum,
    pub module: ModuleId,
    pub is_public: bool,
    pub methods: HashMap<String, FunctionId>,
}

pub(crate) struct FunctionInfo<'a> {
    pub ast: &'a ast::Function,
    pub module: ModuleId,
    /// Typ, w którego `impl` zdefiniowano metodę (struktura albo enum).
    pub self_type: Option<Type>,
    /// Nazwy parametrów (do argumentów nazwanych).
    pub parameter_names: Vec<String>,
    /// Wartości domyślne parametrów.
    pub defaults: Vec<Option<&'a ast::Expr>>,
    /// Czy pierwszy parametr to `self` (metoda wywoływana przez `x.metoda()`).
    pub takes_self: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConstState {
    NotChecked,
    Checking,
    Done,
}

pub(crate) struct ConstInfo<'a> {
    pub ast: &'a ast::Const,
    pub module: ModuleId,
    pub is_public: bool,
    pub ty: Type,
    pub value: Option<hir::Expr>,
    pub state: ConstState,
}

pub(crate) struct AliasInfo<'a> {
    pub ast: &'a ast::TypeAlias,
    pub module: ModuleId,
    pub is_public: bool,
    pub resolved: Option<Type>,
}

pub(crate) struct Analyzer<'a> {
    pub loaded: &'a Program,
    pub options: &'a AnalyzeOptions,
    pub errors: Vec<Diagnostic>,

    pub modules: Vec<ModuleScope>,
    /// Moduł o danej ścieżce (plik źródłowy ma pierwszeństwo przed nagłówkiem).
    pub module_by_path: HashMap<Vec<String>, ModuleId>,

    pub structs: Vec<hir::StructDef>,
    pub struct_info: Vec<StructInfo<'a>>,
    pub enums: Vec<hir::EnumDef>,
    pub enum_info: Vec<EnumInfo<'a>>,
    pub functions: Vec<hir::Function>,
    pub function_info: Vec<FunctionInfo<'a>>,
    pub consts: Vec<ConstInfo<'a>>,
    pub aliases: Vec<AliasInfo<'a>>,

    pub entry: Option<hir::Entry>,
    pub lang: hir::LangItems,
}

impl<'a> Analyzer<'a> {
    pub fn new(loaded: &'a Program, options: &'a AnalyzeOptions) -> Self {
        Analyzer {
            loaded,
            options,
            errors: Vec::new(),
            modules: Vec::new(),
            module_by_path: HashMap::new(),
            structs: Vec::new(),
            struct_info: Vec::new(),
            enums: Vec::new(),
            enum_info: Vec::new(),
            functions: Vec::new(),
            function_info: Vec::new(),
            consts: Vec::new(),
            aliases: Vec::new(),
            entry: None,
            lang: hir::LangItems::default(),
        }
    }

    pub fn finish(self) -> (hir::Program, Vec<Diagnostic>) {
        let modules = self
            .modules
            .into_iter()
            .map(|scope| hir::ModuleInfo {
                path: scope.path,
                is_crate: scope.is_crate,
                is_header: scope.is_header,
            })
            .collect();
        let program = hir::Program {
            modules,
            structs: self.structs,
            enums: self.enums,
            functions: self.functions,
            entry: self.entry,
            lang: self.lang,
        };
        (program, self.errors)
    }

    pub fn report(&mut self, diagnostic: Diagnostic) {
        self.errors.push(diagnostic);
    }

    /// Zgłasza „to jeszcze nie działa” dla konstrukcji, której generator kodu nie obsługuje.
    pub fn unsupported(&mut self, span: Span, what: &str) {
        let error = Diagnostic::error(&E0409, span)
            .label(format!("{what} are not supported by the compiler yet"))
            .note("the parser understands the whole language, but code generation is still being built");
        self.report(error);
    }

    // ---------- moduły ----------

    pub fn add_module(&mut self, index: usize) -> ModuleId {
        let loaded = &self.loaded.modules[index];
        let id = self.modules.len();
        self.modules.push(ModuleScope {
            path: loaded.path.clone(),
            items: HashMap::new(),
            imports: HashMap::new(),
            is_crate: loaded.origin == Origin::Crate,
            is_header: loaded.kind == ModuleKind::Header,
        });
        let is_source = loaded.kind == ModuleKind::Source;
        let path = loaded.path.clone();
        // Plik źródłowy ma pierwszeństwo przed nagłówkiem o tej samej ścieżce.
        if is_source || !self.module_by_path.contains_key(&path) {
            self.module_by_path.insert(path, id);
        }
        id
    }

    /// Nazwa modułu do komunikatów, np. `app::models`.
    pub fn module_name(&self, module: ModuleId) -> String {
        self.modules[module].path.join("::")
    }

    /// Szuka nazwy w module: najpierw jego elementy, potem importy.
    pub fn lookup_in_module(&self, module: ModuleId, name: &str) -> Option<Binding> {
        let scope = &self.modules[module];
        scope
            .items
            .get(name)
            .or_else(|| scope.imports.get(name))
            .copied()
    }

    /// Podmoduł `parent::name`, jeśli istnieje.
    pub fn child_module(&self, parent: ModuleId, name: &str) -> Option<ModuleId> {
        let mut path = self.modules[parent].path.clone();
        path.push(name.to_string());
        self.module_by_path.get(&path).copied()
    }

    // ---------- ścieżki ----------

    /// Rozwiązuje ścieżkę `a::b::c` widzianą z modułu `from`. Zgłasza błąd, jeśli się nie da.
    pub fn resolve_path(&mut self, segments: &[ast::Ident], from: ModuleId) -> Option<Binding> {
        let first = &segments[0];
        let mut current = if first.name == "crate" {
            let root = vec![self.modules[from].path[0].clone()];
            Binding::Module(*self.module_by_path.get(&root)?)
        } else if let Some(binding) = self.lookup_in_module(from, &first.name) {
            binding
        } else if let Some(module) = self.module_by_path.get(&vec![first.name.clone()]) {
            // Pełna ścieżka do biblioteki, np. `core::math::sqrt` bez `use`.
            Binding::Module(*module)
        } else {
            self.report_unknown_name(first, from);
            return None;
        };

        for segment in &segments[1..] {
            current = match current {
                Binding::Module(module) => self.member_of_module(module, segment, from)?,
                Binding::Struct(id) => match self.struct_info[id].methods.get(&segment.name) {
                    Some(&function) => Binding::Function(function),
                    None => {
                        let name = &self.structs[id].name;
                        let error = Diagnostic::error(&E0203, segment.span)
                            .label(format!("`{name}` has no function `{}`", segment.name));
                        self.report(error);
                        return None;
                    }
                },
                Binding::Enum(id) => {
                    let variant = self.enums[id]
                        .variants
                        .iter()
                        .position(|variant| variant.name == segment.name);
                    match (variant, self.enum_info[id].methods.get(&segment.name)) {
                        (Some(variant), _) => Binding::Variant(id, variant),
                        (None, Some(&function)) => Binding::Function(function),
                        (None, None) => {
                            let name = self.enums[id].name.clone();
                            let names: Vec<&str> = self.enums[id]
                                .variants
                                .iter()
                                .map(|variant| variant.name.as_str())
                                .collect();
                            let mut error = Diagnostic::error(&E0203, segment.span).label(format!(
                                "`{name}` has no variant or function `{}`",
                                segment.name
                            ));
                            if let Some(similar) = most_similar(&segment.name, names) {
                                error = error.suggestion(
                                    "a variant with a similar name exists:",
                                    format!("{name}::{similar}"),
                                );
                            }
                            self.report(error);
                            return None;
                        }
                    }
                }
                _ => {
                    let error = Diagnostic::error(&E0203, segment.span)
                        .label(format!("`{}` is not a module or a type", segments[0].name));
                    self.report(error);
                    return None;
                }
            };
        }
        Some(current)
    }

    /// Element `name` modułu `module`, widziany z modułu `from` (sprawdza `public`).
    pub fn member_of_module(
        &mut self,
        module: ModuleId,
        name: &ast::Ident,
        from: ModuleId,
    ) -> Option<Binding> {
        if let Some(binding) = self.modules[module].items.get(&name.name).copied() {
            if module != from && !self.is_public(binding) {
                let module_name = self.module_name(module);
                let error = Diagnostic::error(&E0205, name.span)
                    .label(format!("`{}` is private to `{module_name}`", name.name))
                    .help(format!("mark it `public` in `{module_name}`"));
                self.report(error);
            }
            return Some(binding);
        }
        if let Some(child) = self.child_module(module, &name.name) {
            return Some(Binding::Module(child));
        }
        let module_name = self.module_name(module);
        let error = Diagnostic::error(&E0203, name.span)
            .label(format!("cannot find `{}` in `{module_name}`", name.name));
        self.report(error);
        None
    }

    pub fn is_public(&self, binding: Binding) -> bool {
        match binding {
            Binding::Function(id) => self.functions[id].is_public,
            Binding::Struct(id) => self.struct_info[id].is_public,
            Binding::Enum(id) | Binding::Variant(id, _) => self.enum_info[id].is_public,
            Binding::Const(id) => self.consts[id].is_public,
            Binding::Alias(id) => self.aliases[id].is_public,
            Binding::Module(_) => true,
        }
    }

    /// Błąd „nie ma takiej nazwy”, z podpowiedzią podobnej nazwy, jeśli jest.
    pub fn report_unknown_name(&mut self, name: &ast::Ident, module: ModuleId) {
        let scope = &self.modules[module];
        let names: Vec<String> = scope
            .items
            .keys()
            .chain(scope.imports.keys())
            .cloned()
            .collect();
        self.report_unknown_among(name, names.iter().map(String::as_str).collect());
    }

    pub fn report_unknown_among(&mut self, name: &ast::Ident, candidates: Vec<&str>) {
        let mut error = Diagnostic::error(&E0203, name.span)
            .label(format!("cannot find `{}` in this scope", name.name));
        if let Some(similar) = most_similar(&name.name, candidates) {
            error = error.suggestion("a name with a similar spelling exists:", similar);
        }
        self.report(error);
    }

    // ---------- typy ----------

    /// Zamienia typ z AST na typ analizy. `self_type` to typ z `impl` (dla `Self`).
    pub fn resolve_type(
        &mut self,
        ty: &ast::Type,
        module: ModuleId,
        self_type: Option<&Type>,
    ) -> Type {
        match &ty.kind {
            ast::TypeKind::Path(path) => self.resolve_type_path(path, module, self_type),
            ast::TypeKind::Array { element, size } => {
                let element = self.resolve_type(element, module, self_type);
                match size.as_deref() {
                    Some(ast::Expr {
                        kind: ast::ExprKind::Int(length),
                        ..
                    }) => Type::Array(Box::new(element), *length as u64),
                    Some(other) => {
                        let error = Diagnostic::error(&E0409, other.span)
                            .label("array sizes must be integer literals for now");
                        self.report(error);
                        Type::Error
                    }
                    None => Type::List(Box::new(element)),
                }
            }
            ast::TypeKind::Tuple(elements) if elements.is_empty() => Type::Unit,
            ast::TypeKind::Tuple(_) => {
                self.unsupported(ty.span, "tuples");
                Type::Error
            }
            ast::TypeKind::Function { .. } => {
                self.unsupported(ty.span, "function types");
                Type::Error
            }
            ast::TypeKind::Optional(value) => {
                let value = self.resolve_type(value, module, self_type);
                Type::Optional(Box::new(value))
            }
        }
    }

    fn resolve_type_path(
        &mut self,
        path: &ast::Path,
        module: ModuleId,
        self_type: Option<&Type>,
    ) -> Type {
        if path
            .segments
            .iter()
            .any(|segment| !segment.generics.is_empty())
        {
            self.unsupported(path.span, "generic types");
            return Type::Error;
        }

        if let [segment] = path.segments.as_slice() {
            let name = &segment.ident.name;
            if name == "Self" {
                return match self_type {
                    Some(ty) => ty.clone(),
                    None => {
                        let error = Diagnostic::error(&E0302, path.span)
                            .label("`Self` can only be used inside `impl`");
                        self.report(error);
                        Type::Error
                    }
                };
            }
            if let Some(builtin) = Type::builtin(name) {
                return builtin;
            }
        }

        let segments: Vec<ast::Ident> = path
            .segments
            .iter()
            .map(|segment| segment.ident.clone())
            .collect();
        let errors_before = self.errors.len();
        match self.resolve_path(&segments, module) {
            Some(Binding::Struct(id)) => Type::Struct(id),
            Some(Binding::Enum(id)) => Type::Enum(id),
            Some(Binding::Alias(id)) => self.resolve_alias(id),
            Some(_) => {
                let error =
                    Diagnostic::error(&E0302, path.span).label(format!("`{path}` is not a type"));
                self.report(error);
                Type::Error
            }
            None => {
                // Zamieniamy ogólny błąd „nie ma nazwy” na bardziej konkretny „nieznany typ”.
                self.errors.truncate(errors_before);
                let mut error =
                    Diagnostic::error(&E0302, path.span).label(format!("unknown type `{path}`"));
                if let Some(similar) = most_similar(&path.to_string(), BUILTIN_TYPE_NAMES.to_vec())
                {
                    error = error.suggestion("did you mean", similar);
                }
                self.report(error);
                Type::Error
            }
        }
    }

    pub fn resolve_alias(&mut self, id: AliasId) -> Type {
        if let Some(resolved) = &self.aliases[id].resolved {
            return resolved.clone();
        }
        // Tymczasowo `Error`, żeby alias odwołujący się do siebie nie zapętlił analizy.
        self.aliases[id].resolved = Some(Type::Error);
        let (ty, module) = (&self.aliases[id].ast.ty, self.aliases[id].module);
        let resolved = self.resolve_type(ty, module, None);
        self.aliases[id].resolved = Some(resolved.clone());
        resolved
    }

    /// Nazwa typu do komunikatów, np. `i32`, `Point`, `[u8; 4]`.
    pub fn type_name(&self, ty: &Type) -> String {
        type_name_with_enums(ty, &self.structs, &self.enums)
    }

    /// Czy wartości typu mają właściciela (zawierają listę `[T]`)? Zobacz `Type::is_owned`.
    pub fn is_owned(&self, ty: &Type) -> bool {
        ty.is_owned(&self.structs, &self.enums)
    }

    /// Metody typu z bloków `impl` (struktury i enumy).
    pub fn methods_of(&self, ty: &Type) -> Option<&HashMap<String, FunctionId>> {
        match ty {
            Type::Struct(id) => Some(&self.struct_info[*id].methods),
            Type::Enum(id) => Some(&self.enum_info[*id].methods),
            _ => None,
        }
    }
}

const BUILTIN_TYPE_NAMES: &[&str] = &[
    "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64", "u128", "usize", "f32",
    "f64", "bool", "char", "str", "unit",
];

/// Nazwa typu do komunikatów (bez dostępu do enumów — patrz `type_name_with_enums`).
pub fn type_name(ty: &Type, structs: &[hir::StructDef]) -> String {
    type_name_with_enums(ty, structs, &[])
}

/// Nazwa typu do komunikatów.
pub fn type_name_with_enums(
    ty: &Type,
    structs: &[hir::StructDef],
    enums: &[hir::EnumDef],
) -> String {
    let type_name =
        |ty: &Type, structs: &[hir::StructDef]| type_name_with_enums(ty, structs, enums);
    match ty {
        Type::Int(int) => format!("{}{}", if int.signed { "i" } else { "u" }, int.bits),
        Type::Float(FloatType::F32) => "f32".to_string(),
        Type::Float(FloatType::F64) => "f64".to_string(),
        Type::Bool => "bool".to_string(),
        Type::Char => "char".to_string(),
        Type::Str => "str".to_string(),
        Type::Unit => "unit".to_string(),
        Type::Never => "never".to_string(),
        Type::Struct(id) => structs
            .get(*id)
            .map_or_else(|| "?".to_string(), |s| s.name.clone()),
        Type::Enum(id) => enums
            .get(*id)
            .map_or_else(|| "?".to_string(), |e| e.name.clone()),
        Type::Array(element, length) => format!("[{}; {length}]", type_name(element, structs)),
        Type::List(element) => format!("[{}]", type_name(element, structs)),
        Type::Optional(value) => format!("{}?", type_name(value, structs)),
        Type::Fallible(value, error) => {
            format!(
                "{} ! {}",
                type_name(value, structs),
                type_name(error, structs)
            )
        }
        Type::Error => "{unknown}".to_string(),
    }
}

/// Najbardziej podobna nazwa (odległość edycyjna ≤ 2), do podpowiedzi przy literówkach.
pub(crate) fn most_similar<'n>(name: &str, candidates: Vec<&'n str>) -> Option<&'n str> {
    candidates
        .into_iter()
        .filter(|candidate| *candidate != name)
        .map(|candidate| (edit_distance(name, candidate), candidate))
        .filter(|(distance, _)| *distance <= 2.min(name.len() / 2 + 1))
        .min()
        .map(|(_, candidate)| candidate)
}

/// Odległość Levenshteina: ile pojedynczych zmian liter zamienia `a` w `b`.
fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut current = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let substitution = previous[j] + usize::from(ca != cb);
            current.push(substitution.min(previous[j + 1] + 1).min(current[j] + 1));
        }
        previous = current;
    }
    previous[b.len()]
}
