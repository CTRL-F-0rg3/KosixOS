//! Funkcje pomocnicze dla złożonych wartości: zwalnianie, kopiowanie i porównanie.
//!
//! Dla każdego typu, który ma właściciela (`Type::is_owned`), tworzymy w razie potrzeby:
//!
//! ```text
//! void xore.drop.<typ>(ptr wartość)              — zwalnia listy w wartości
//! void xore.clone.<typ>(ptr cel, ptr źródło)     — głęboka kopia (`x.clone()`)
//! ```
//!
//! a dla `==` na napisach, strukturach, enumach, listach, tablicach i `T?`:
//!
//! ```text
//! i1 xore.eq.<typ>(ptr lewa, ptr prawa)          — równość pole po polu, element po elemencie
//! ```
//!
//! Funkcje są rekurencyjne tak jak typy: `xore.drop.app.Expr` woła `xore.drop.list.app.Expr`,
//! a ta z powrotem `xore.drop.app.Expr` dla każdego elementu. Każdy moduł tworzy własne kopie
//! (`linkonce_odr`), przy łączeniu zostaje jedna.
//!
//! Lista `{ ptr dane, i64 długość, i64 pojemność }` trzyma elementy w pamięci z `malloc`.

use xore_sema::types::{FloatType, Type};

use crate::llvm::{Block, FloatPredicate, IntPredicate, Value};
use crate::module::ModuleGen;
use crate::types::{
    ENUM_PAYLOAD, ENUM_TAG, FALLIBLE_ERROR, FALLIBLE_IS_ERROR, FALLIBLE_VALUE, LIST_CAPACITY,
    LIST_DATA, LIST_LENGTH, OPTIONAL_PRESENT, OPTIONAL_VALUE, STR_LENGTH, STR_POINTER,
};

impl ModuleGen<'_> {
    /// Czy wartości typu mają właściciela (trzeba je zwalniać, a kopia to `.clone()`)?
    pub fn is_owned(&self, ty: &Type) -> bool {
        ty.is_owned(&self.program.structs, &self.program.enums)
    }

    /// Zwalnia wartość typu `ty` leżącą pod adresem `pointer` (dla typów bez list — nic).
    pub fn drop_value(&mut self, ty: &Type, pointer: Value) {
        if !self.is_owned(ty) {
            return;
        }
        let function = self.drop_function(ty);
        let function_type = self.drop_function_type();
        self.llvm.call(function_type, function, &[pointer]);
    }

    /// Kopiuje wartość spod `source` do `destination` (listy dostają własną pamięć).
    pub fn clone_value(&mut self, ty: &Type, destination: Value, source: Value) {
        if !self.is_owned(ty) {
            let llvm_type = self.types.value(&self.llvm, ty);
            let value = self.llvm.load(llvm_type, source);
            self.llvm.store(value, destination);
            return;
        }
        let function = self.clone_function(ty);
        let function_type = self.clone_function_type();
        self.llvm
            .call(function_type, function, &[destination, source]);
    }

    /// Funkcja biblioteki C (`malloc`, `free`...), zadeklarowana w module przy pierwszym użyciu.
    pub fn c_function(
        &self,
        name: &str,
        returns: crate::llvm::Type,
        parameters: &[crate::llvm::Type],
    ) -> (Value, crate::llvm::Type) {
        let ty = self.llvm.function_type(returns, parameters, false);
        let function = self
            .llvm
            .get_function(name)
            .unwrap_or_else(|| self.llvm.add_function(name, ty));
        (function, ty)
    }

    /// `malloc(size)`
    pub fn allocate(&self, size: Value) -> Value {
        let llvm = &self.llvm;
        let (malloc, ty) = self.c_function("malloc", llvm.pointer_type(), &[llvm.int_type(64)]);
        llvm.call(ty, malloc, &[size])
    }

    fn drop_function_type(&self) -> crate::llvm::Type {
        self.llvm
            .function_type(self.llvm.void_type(), &[self.llvm.pointer_type()], false)
    }

    fn clone_function_type(&self) -> crate::llvm::Type {
        let pointer = self.llvm.pointer_type();
        self.llvm
            .function_type(self.llvm.void_type(), &[pointer, pointer], false)
    }

    // ---------- zwalnianie ----------

    fn drop_function(&mut self, ty: &Type) -> Value {
        let name = format!("xore.drop.{}", self.mangle(ty));
        if let Some(existing) = self.llvm.get_function(&name) {
            return existing;
        }
        let function = self.llvm.add_function(&name, self.drop_function_type());
        self.llvm.set_link_once(function);

        // Generujemy ciało i wracamy tam, gdzie byliśmy (zwykle w środku innej funkcji).
        let resume = self.llvm.current_block();
        let entry = self.llvm.append_block(function, "entry");
        self.llvm.position_at_end(entry);
        let value = self.llvm.parameter(function, 0);
        self.generate_drop(function, ty, value);
        self.llvm.ret_void();
        self.llvm.position_at_end(resume);
        function
    }

    fn generate_drop(&mut self, function: Value, ty: &Type, value: Value) {
        let llvm_type = self.types.value(&self.llvm, ty);
        match ty {
            Type::List(element) => {
                let data = self.load_field(llvm_type, value, LIST_DATA, self.llvm.pointer_type());
                if self.is_owned(element) {
                    let length =
                        self.load_field(llvm_type, value, LIST_LENGTH, self.llvm.int_type(64));
                    let element_type = self.types.value(&self.llvm, element);
                    self.repeat(function, length, |module, index| {
                        let pointer =
                            module
                                .llvm
                                .array_element_pointer_raw(element_type, data, index);
                        module.drop_value(element, pointer);
                    });
                }
                let llvm = &self.llvm;
                let (free, free_type) =
                    self.c_function("free", llvm.void_type(), &[llvm.pointer_type()]);
                llvm.call(free_type, free, &[data]);
            }
            Type::Struct(id) => {
                let fields: Vec<Type> = self.program.structs[*id]
                    .fields
                    .iter()
                    .map(|field| field.ty.clone())
                    .collect();
                for (index, field) in fields.iter().enumerate() {
                    let pointer = self
                        .llvm
                        .struct_field_pointer(llvm_type, value, index as u32);
                    self.drop_value(field, pointer);
                }
            }
            Type::Array(element, length) => {
                let element = element.as_ref().clone();
                let count = self.llvm.const_i64(*length as i64);
                self.repeat(function, count, |module, index| {
                    let pointer = module.llvm.array_element_pointer(llvm_type, value, index);
                    module.drop_value(&element, pointer);
                });
            }
            Type::Enum(id) => {
                let id = *id;
                self.for_each_variant(function, id, value, |module, payload, field_types| {
                    for (index, (field, field_type)) in field_types.iter().enumerate() {
                        let pointer =
                            module
                                .llvm
                                .struct_field_pointer(*field_type, payload, index as u32);
                        module.drop_value(field, pointer);
                    }
                });
            }
            Type::Optional(inner) => {
                let inner = inner.as_ref().clone();
                let present =
                    self.load_field(llvm_type, value, OPTIONAL_PRESENT, self.llvm.bool_type());
                self.when(function, present, |module| {
                    let pointer =
                        module
                            .llvm
                            .struct_field_pointer(llvm_type, value, OPTIONAL_VALUE);
                    module.drop_value(&inner, pointer);
                });
            }
            Type::Fallible(ok, error) => {
                let (ok, error) = (ok.as_ref().clone(), error.as_ref().clone());
                let is_error =
                    self.load_field(llvm_type, value, FALLIBLE_IS_ERROR, self.llvm.bool_type());
                self.when(function, is_error, |module| {
                    let pointer =
                        module
                            .llvm
                            .struct_field_pointer(llvm_type, value, FALLIBLE_ERROR);
                    module.drop_value(&error, pointer);
                });
                let is_ok = self.llvm.not(is_error);
                self.when(function, is_ok, |module| {
                    let pointer =
                        module
                            .llvm
                            .struct_field_pointer(llvm_type, value, FALLIBLE_VALUE);
                    module.drop_value(&ok, pointer);
                });
            }
            _ => {}
        }
    }

    // ---------- kopiowanie ----------

    fn clone_function(&mut self, ty: &Type) -> Value {
        let name = format!("xore.clone.{}", self.mangle(ty));
        if let Some(existing) = self.llvm.get_function(&name) {
            return existing;
        }
        let function = self.llvm.add_function(&name, self.clone_function_type());
        self.llvm.set_link_once(function);

        let resume = self.llvm.current_block();
        let entry = self.llvm.append_block(function, "entry");
        self.llvm.position_at_end(entry);
        let destination = self.llvm.parameter(function, 0);
        let source = self.llvm.parameter(function, 1);
        self.generate_clone(function, ty, destination, source);
        self.llvm.ret_void();
        self.llvm.position_at_end(resume);
        function
    }

    fn generate_clone(&mut self, function: Value, ty: &Type, destination: Value, source: Value) {
        let llvm_type = self.types.value(&self.llvm, ty);
        // Najpierw kopia bajt po bajcie; potem części z listami dostają własną pamięć.
        let size = self.llvm.size_of(llvm_type);
        self.llvm.copy_memory(destination, source, size);

        match ty {
            Type::List(element) => {
                let i64_type = self.llvm.int_type(64);
                let length = self.load_field(llvm_type, source, LIST_LENGTH, i64_type);
                let old_data =
                    self.load_field(llvm_type, source, LIST_DATA, self.llvm.pointer_type());
                let element_type = self.types.value(&self.llvm, element);
                let element_size = self.llvm.size_of(element_type);
                let bytes = self.llvm.mul(length, element_size);
                let data = self.allocate(bytes);
                let llvm = &self.llvm;
                llvm.store(
                    data,
                    llvm.struct_field_pointer(llvm_type, destination, LIST_DATA),
                );
                llvm.store(
                    length,
                    llvm.struct_field_pointer(llvm_type, destination, LIST_CAPACITY),
                );
                if self.is_owned(element) {
                    let element = element.as_ref().clone();
                    self.repeat(function, length, |module, index| {
                        let to = module
                            .llvm
                            .array_element_pointer_raw(element_type, data, index);
                        let from =
                            module
                                .llvm
                                .array_element_pointer_raw(element_type, old_data, index);
                        module.clone_value(&element, to, from);
                    });
                } else {
                    self.llvm.copy_memory(data, old_data, bytes);
                }
            }
            Type::Struct(id) => {
                let fields: Vec<Type> = self.program.structs[*id]
                    .fields
                    .iter()
                    .map(|field| field.ty.clone())
                    .collect();
                for (index, field) in fields.iter().enumerate() {
                    if !self.is_owned(field) {
                        continue;
                    }
                    let to = self
                        .llvm
                        .struct_field_pointer(llvm_type, destination, index as u32);
                    let from = self
                        .llvm
                        .struct_field_pointer(llvm_type, source, index as u32);
                    self.clone_value(field, to, from);
                }
            }
            Type::Array(element, length) => {
                let element = element.as_ref().clone();
                let count = self.llvm.const_i64(*length as i64);
                self.repeat(function, count, |module, index| {
                    let to = module
                        .llvm
                        .array_element_pointer(llvm_type, destination, index);
                    let from = module.llvm.array_element_pointer(llvm_type, source, index);
                    module.clone_value(&element, to, from);
                });
            }
            Type::Enum(id) => {
                let id = *id;
                let to_payload =
                    self.llvm
                        .struct_field_pointer(llvm_type, destination, ENUM_PAYLOAD);
                self.for_each_variant(function, id, source, |module, from_payload, field_types| {
                    for (index, (field, field_type)) in field_types.iter().enumerate() {
                        let to =
                            module
                                .llvm
                                .struct_field_pointer(*field_type, to_payload, index as u32);
                        let from = module.llvm.struct_field_pointer(
                            *field_type,
                            from_payload,
                            index as u32,
                        );
                        module.clone_value(field, to, from);
                    }
                });
            }
            Type::Optional(inner) => {
                let inner = inner.as_ref().clone();
                let present =
                    self.load_field(llvm_type, source, OPTIONAL_PRESENT, self.llvm.bool_type());
                self.when(function, present, |module| {
                    let to =
                        module
                            .llvm
                            .struct_field_pointer(llvm_type, destination, OPTIONAL_VALUE);
                    let from = module
                        .llvm
                        .struct_field_pointer(llvm_type, source, OPTIONAL_VALUE);
                    module.clone_value(&inner, to, from);
                });
            }
            Type::Fallible(ok, error) => {
                let (ok, error) = (ok.as_ref().clone(), error.as_ref().clone());
                let is_error =
                    self.load_field(llvm_type, source, FALLIBLE_IS_ERROR, self.llvm.bool_type());
                self.when(function, is_error, |module| {
                    let to =
                        module
                            .llvm
                            .struct_field_pointer(llvm_type, destination, FALLIBLE_ERROR);
                    let from = module
                        .llvm
                        .struct_field_pointer(llvm_type, source, FALLIBLE_ERROR);
                    module.clone_value(&error, to, from);
                });
                let is_ok = self.llvm.not(is_error);
                self.when(function, is_ok, |module| {
                    let to =
                        module
                            .llvm
                            .struct_field_pointer(llvm_type, destination, FALLIBLE_VALUE);
                    let from = module
                        .llvm
                        .struct_field_pointer(llvm_type, source, FALLIBLE_VALUE);
                    module.clone_value(&ok, to, from);
                });
            }
            _ => {}
        }
    }

    // ---------- porównanie ----------

    /// `left == right` dla wartości typu `ty` leżących pod adresami `left` i `right`.
    /// Liczby, `bool` i `char` porównujemy od razu, resztę przez `xore.eq.<typ>`.
    pub fn equal_values(&mut self, ty: &Type, left: Value, right: Value) -> Value {
        let llvm_type = self.types.value(&self.llvm, ty);
        match ty {
            Type::Int(_) | Type::Bool | Type::Char => {
                let (left, right) = (
                    self.llvm.load(llvm_type, left),
                    self.llvm.load(llvm_type, right),
                );
                self.llvm.int_compare(IntPredicate::LLVMIntEQ, left, right)
            }
            Type::Float(_) => {
                let (left, right) = (
                    self.llvm.load(llvm_type, left),
                    self.llvm.load(llvm_type, right),
                );
                self.llvm
                    .float_compare(FloatPredicate::LLVMRealOEQ, left, right)
            }
            Type::Unit | Type::Never | Type::Error => self.llvm.const_bool(true),
            _ => {
                let function = self.equal_function(ty);
                let function_type = self.equal_function_type();
                self.llvm.call(function_type, function, &[left, right])
            }
        }
    }

    fn equal_function_type(&self) -> crate::llvm::Type {
        let pointer = self.llvm.pointer_type();
        self.llvm
            .function_type(self.llvm.bool_type(), &[pointer, pointer], false)
    }

    fn equal_function(&mut self, ty: &Type) -> Value {
        let name = format!("xore.eq.{}", self.mangle(ty));
        if let Some(existing) = self.llvm.get_function(&name) {
            return existing;
        }
        let function = self.llvm.add_function(&name, self.equal_function_type());
        self.llvm.set_link_once(function);

        let resume = self.llvm.current_block();
        let entry = self.llvm.append_block(function, "entry");
        self.llvm.position_at_end(entry);
        // Wynik zaczyna jako `true`; każda znaleziona różnica zapisuje `false`.
        let result = self.llvm.alloca(self.llvm.bool_type(), "equal");
        self.llvm.store(self.llvm.const_bool(true), result);
        let left = self.llvm.parameter(function, 0);
        let right = self.llvm.parameter(function, 1);
        self.generate_equal(function, ty, left, right, result);
        let equal = self.llvm.load(self.llvm.bool_type(), result);
        self.llvm.ret(equal);
        self.llvm.position_at_end(resume);
        function
    }

    /// Dopisuje do `result` (i1 w pamięci) warunek, że części są równe: `result = result and equal`.
    fn require_equal(&mut self, result: Value, equal: Value) {
        let so_far = self.llvm.load(self.llvm.bool_type(), result);
        self.llvm.store(self.llvm.and(so_far, equal), result);
    }

    fn generate_equal(
        &mut self,
        function: Value,
        ty: &Type,
        left: Value,
        right: Value,
        result: Value,
    ) {
        let llvm_type = self.types.value(&self.llvm, ty);
        let i64_type = self.llvm.int_type(64);
        match ty {
            Type::Str => {
                // Ta sama długość i te same bajty.
                let left_length = self.load_field(llvm_type, left, STR_LENGTH, i64_type);
                let right_length = self.load_field(llvm_type, right, STR_LENGTH, i64_type);
                let same_length =
                    self.llvm
                        .int_compare(IntPredicate::LLVMIntEQ, left_length, right_length);
                self.require_equal(result, same_length);
                self.when(function, same_length, |module| {
                    let pointer = module.llvm.pointer_type();
                    let left_bytes = module.load_field(llvm_type, left, STR_POINTER, pointer);
                    let right_bytes = module.load_field(llvm_type, right, STR_POINTER, pointer);
                    let i32_type = module.llvm.int_type(32);
                    let (memcmp, memcmp_type) =
                        module.c_function("memcmp", i32_type, &[pointer, pointer, i64_type]);
                    let difference = module.llvm.call(
                        memcmp_type,
                        memcmp,
                        &[left_bytes, right_bytes, left_length],
                    );
                    let zero = module.llvm.const_int(i32_type, 0);
                    let same_bytes =
                        module
                            .llvm
                            .int_compare(IntPredicate::LLVMIntEQ, difference, zero);
                    module.require_equal(result, same_bytes);
                });
            }
            Type::List(element) => {
                let element = element.as_ref().clone();
                let left_length = self.load_field(llvm_type, left, LIST_LENGTH, i64_type);
                let right_length = self.load_field(llvm_type, right, LIST_LENGTH, i64_type);
                let same_length =
                    self.llvm
                        .int_compare(IntPredicate::LLVMIntEQ, left_length, right_length);
                self.require_equal(result, same_length);
                self.when(function, same_length, |module| {
                    let pointer = module.llvm.pointer_type();
                    let left_data = module.load_field(llvm_type, left, LIST_DATA, pointer);
                    let right_data = module.load_field(llvm_type, right, LIST_DATA, pointer);
                    let element_type = module.types.value(&module.llvm, &element);
                    module.repeat(function, left_length, |module, index| {
                        let left_element =
                            module
                                .llvm
                                .array_element_pointer_raw(element_type, left_data, index);
                        let right_element =
                            module
                                .llvm
                                .array_element_pointer_raw(element_type, right_data, index);
                        let equal = module.equal_values(&element, left_element, right_element);
                        module.require_equal(result, equal);
                    });
                });
            }
            Type::Struct(id) => {
                let fields: Vec<Type> = self.program.structs[*id]
                    .fields
                    .iter()
                    .map(|field| field.ty.clone())
                    .collect();
                for (index, field) in fields.iter().enumerate() {
                    let left_field = self
                        .llvm
                        .struct_field_pointer(llvm_type, left, index as u32);
                    let right_field =
                        self.llvm
                            .struct_field_pointer(llvm_type, right, index as u32);
                    let equal = self.equal_values(field, left_field, right_field);
                    self.require_equal(result, equal);
                }
            }
            Type::Array(element, length) => {
                let element = element.as_ref().clone();
                let count = self.llvm.const_i64(*length as i64);
                self.repeat(function, count, |module, index| {
                    let left_element = module.llvm.array_element_pointer(llvm_type, left, index);
                    let right_element = module.llvm.array_element_pointer(llvm_type, right, index);
                    let equal = module.equal_values(&element, left_element, right_element);
                    module.require_equal(result, equal);
                });
            }
            Type::Enum(id) => {
                // Ten sam wariant, a potem te same dane tego wariantu.
                let id = *id;
                let layout_type = self.types.enum_layout(id).ty;
                let i32_type = self.llvm.int_type(32);
                let left_tag = self.load_field(layout_type, left, ENUM_TAG, i32_type);
                let right_tag = self.load_field(layout_type, right, ENUM_TAG, i32_type);
                let same_variant =
                    self.llvm
                        .int_compare(IntPredicate::LLVMIntEQ, left_tag, right_tag);
                self.require_equal(result, same_variant);
                let left_payload = self
                    .llvm
                    .struct_field_pointer(layout_type, left, ENUM_PAYLOAD);
                let right_payload =
                    self.llvm
                        .struct_field_pointer(layout_type, right, ENUM_PAYLOAD);
                for variant in 0..self.program.enums[id].variants.len() {
                    let fields = self.program.enums[id].variants[variant].fields.clone();
                    if fields.is_empty() {
                        continue;
                    }
                    let variant_type = self.types.enum_layout(id).variants[variant];
                    let is_variant = self.llvm.int_compare(
                        IntPredicate::LLVMIntEQ,
                        left_tag,
                        self.llvm.const_int(i32_type, variant as u128),
                    );
                    let check = self.llvm.and(same_variant, is_variant);
                    self.when(function, check, |module| {
                        for (index, field) in fields.iter().enumerate() {
                            let left_field = module.llvm.struct_field_pointer(
                                variant_type,
                                left_payload,
                                index as u32,
                            );
                            let right_field = module.llvm.struct_field_pointer(
                                variant_type,
                                right_payload,
                                index as u32,
                            );
                            let equal = module.equal_values(field, left_field, right_field);
                            module.require_equal(result, equal);
                        }
                    });
                }
            }
            Type::Optional(inner) => {
                // Obie `none` są równe; `some` porównujemy po wartości.
                let inner = inner.as_ref().clone();
                let bool_type = self.llvm.bool_type();
                let left_present = self.load_field(llvm_type, left, OPTIONAL_PRESENT, bool_type);
                let right_present = self.load_field(llvm_type, right, OPTIONAL_PRESENT, bool_type);
                let same_presence =
                    self.llvm
                        .int_compare(IntPredicate::LLVMIntEQ, left_present, right_present);
                self.require_equal(result, same_presence);
                let both_present = self.llvm.and(left_present, right_present);
                self.when(function, both_present, |module| {
                    let left_value =
                        module
                            .llvm
                            .struct_field_pointer(llvm_type, left, OPTIONAL_VALUE);
                    let right_value =
                        module
                            .llvm
                            .struct_field_pointer(llvm_type, right, OPTIONAL_VALUE);
                    let equal = module.equal_values(&inner, left_value, right_value);
                    module.require_equal(result, equal);
                });
            }
            _ => {
                let equal = self.equal_values(ty, left, right);
                self.require_equal(result, equal);
            }
        }
    }

    // ---------- pomocnicze ----------

    fn load_field(
        &self,
        struct_type: crate::llvm::Type,
        pointer: Value,
        index: u32,
        field_type: crate::llvm::Type,
    ) -> Value {
        let field = self.llvm.struct_field_pointer(struct_type, pointer, index);
        self.llvm.load(field_type, field)
    }

    /// `if condition { body }`
    fn when(&mut self, function: Value, condition: Value, body: impl FnOnce(&mut Self)) {
        let then_block = self.llvm.append_block(function, "then");
        let end_block = self.llvm.append_block(function, "end");
        self.llvm
            .conditional_branch(condition, then_block, end_block);
        self.llvm.position_at_end(then_block);
        body(self);
        self.llvm.branch(end_block);
        self.llvm.position_at_end(end_block);
    }

    /// `for index in 0..count { body(index) }` (licznik `i64`).
    fn repeat(&mut self, function: Value, count: Value, mut body: impl FnMut(&mut Self, Value)) {
        let start_block = self.llvm.current_block();
        let check_block = self.llvm.append_block(function, "loop.check");
        let body_block = self.llvm.append_block(function, "loop.body");
        let end_block = self.llvm.append_block(function, "loop.end");
        self.llvm.branch(check_block);

        self.llvm.position_at_end(check_block);
        let i64_type = self.llvm.int_type(64);
        let index = self
            .llvm
            .phi(i64_type, &[(self.llvm.const_i64(0), start_block)]);
        let more = self
            .llvm
            .int_compare(IntPredicate::LLVMIntULT, index, count);
        self.llvm.conditional_branch(more, body_block, end_block);

        self.llvm.position_at_end(body_block);
        body(self, index);
        let next = self.llvm.add(index, self.llvm.const_i64(1));
        let body_end: Block = self.llvm.current_block();
        self.llvm.add_incoming(index, &[(next, body_end)]);
        self.llvm.branch(check_block);

        self.llvm.position_at_end(end_block);
    }

    /// Dla każdego wariantu enuma z polami z listami: `body(adres danych, [(typ pola, typ LLVM)])`
    /// wykonywane, gdy wartość jest tym wariantem.
    fn for_each_variant(
        &mut self,
        function: Value,
        id: usize,
        value: Value,
        mut body: impl FnMut(&mut Self, Value, &[(Type, crate::llvm::Type)]),
    ) {
        let layout_type = self.types.enum_layout(id).ty;
        let tag = self.load_field(layout_type, value, ENUM_TAG, self.llvm.int_type(32));
        let payload = self
            .llvm
            .struct_field_pointer(layout_type, value, ENUM_PAYLOAD);
        let variants = self.program.enums[id].variants.len();
        for variant in 0..variants {
            let fields = self.program.enums[id].variants[variant].fields.clone();
            if !fields.iter().any(|field| self.is_owned(field)) {
                continue;
            }
            let variant_type = self.types.enum_layout(id).variants[variant];
            let field_types: Vec<(Type, crate::llvm::Type)> = fields
                .iter()
                .map(|field| (field.clone(), variant_type))
                .collect();
            let i32_type = self.llvm.int_type(32);
            let is_variant = self.llvm.int_compare(
                IntPredicate::LLVMIntEQ,
                tag,
                self.llvm.const_int(i32_type, variant as u128),
            );
            self.when(function, is_variant, |module| {
                body(module, payload, &field_types)
            });
        }
    }

    /// Nazwa typu w nazwach funkcji pomocniczych, np. `list.app.Expr`, `opt.i32`.
    pub fn mangle(&self, ty: &Type) -> String {
        match ty {
            Type::Int(int) => format!("{}{}", if int.signed { "i" } else { "u" }, int.bits),
            Type::Float(FloatType::F32) => "f32".to_string(),
            Type::Float(FloatType::F64) => "f64".to_string(),
            Type::Bool => "bool".to_string(),
            Type::Char => "char".to_string(),
            Type::Str => "str".to_string(),
            Type::Unit | Type::Never | Type::Error => "unit".to_string(),
            Type::Struct(id) => self.program.structs[*id].symbol.clone(),
            Type::Enum(id) => self.program.enums[*id].symbol.clone(),
            Type::Array(element, length) => format!("array{length}.{}", self.mangle(element)),
            Type::List(element) => format!("list.{}", self.mangle(element)),
            Type::Optional(inner) => format!("opt.{}", self.mangle(inner)),
            Type::Fallible(ok, error) => {
                format!("result.{}.{}", self.mangle(ok), self.mangle(error))
            }
        }
    }
}
