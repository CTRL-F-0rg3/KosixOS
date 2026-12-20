//! Jak typy xore wyglądają w LLVM.
//!
//! | xore            | LLVM                         |
//! |-----------------|------------------------------|
//! | `i32`, `u8` ... | `i32`, `i8` ...              |
//! | `f32`, `f64`    | `float`, `double`            |
//! | `bool`          | `i1`                         |
//! | `char`          | `i32` (kod Unicode)          |
//! | `str`           | `{ ptr, i64 }` (bajty, długość) |
//! | `unit`          | `{}` (pusta struktura)       |
//! | `Point`         | `%app.Point = { ... }`       |
//! | `[T; N]`        | `[N x T]`                    |
//! | `Shape` (enum)  | `%app.Shape = { i32, [K x i64] }` (numer wariantu, dane) |
//! | `T ! E`         | `{ i1, T, E }` (czy błąd, wartość, błąd) |
//! | `[T]` (lista)   | `{ ptr, i64, i64 }` (elementy na stercie, długość, pojemność) |
//! | `T?`            | `{ i1, T }` (czy jest wartość, wartość) |
//!
//! Dane wariantu enuma to struktura jego pól, np. `{ double }` dla `Circle(f64)`, zapisana w obszarze
//! `[K x i64]`, który mieści największy wariant.
//!
//! Funkcje zwracające `unit` mają w LLVM typ `void`. W `extern fn` (funkcjach z C)
//! `str` przekazujemy jako sam wskaźnik `ptr`, tak jak `const char*` w C.

use xore_sema::hir::{self, ParamMode};
use xore_sema::types::{FloatType, Type};

use crate::llvm::{self, Llvm};

/// Typy struktur i enumów programu, tworzone raz na cały kontekst LLVM.
pub struct Types {
    structs: Vec<llvm::Type>,
    enums: Vec<EnumLayout>,
}

/// Układ enuma w pamięci.
pub struct EnumLayout {
    pub ty: llvm::Type,
    /// Struktura pól każdego wariantu, zapisywana w obszarze danych.
    pub variants: Vec<llvm::Type>,
}

/// Pola enuma `{ i32, [K x i64] }`.
pub const ENUM_TAG: u32 = 0;
pub const ENUM_PAYLOAD: u32 = 1;

/// Pola wyniku funkcji z błędem `{ i1, T, E }`.
pub const FALLIBLE_IS_ERROR: u32 = 0;
pub const FALLIBLE_VALUE: u32 = 1;
pub const FALLIBLE_ERROR: u32 = 2;

/// Pola listy `{ ptr, i64, i64 }`.
pub const LIST_DATA: u32 = 0;
pub const LIST_LENGTH: u32 = 1;
pub const LIST_CAPACITY: u32 = 2;

/// Pola wartości opcjonalnej `{ i1, T }`.
pub const OPTIONAL_PRESENT: u32 = 0;
pub const OPTIONAL_VALUE: u32 = 1;

/// Pola napisu `{ ptr, i64 }`.
pub const STR_POINTER: u32 = 0;
pub const STR_LENGTH: u32 = 1;

impl Types {
    /// `data_layout` — opis platformy docelowej; potrzebny, żeby policzyć rozmiar wariantów enumów.
    pub fn new(llvm: &Llvm, program: &hir::Program, data_layout: &str) -> Self {
        // Najpierw same nazwy, potem pola — typ może zawierać inny, zdefiniowany później.
        let structs = program
            .structs
            .iter()
            .map(|def| llvm.named_struct_type(&def.symbol))
            .collect();
        let enums = program
            .enums
            .iter()
            .map(|def| EnumLayout {
                ty: llvm.named_struct_type(&def.symbol),
                variants: Vec::new(),
            })
            .collect();
        let mut types = Types { structs, enums };
        for (def, &ty) in program.structs.iter().zip(&types.structs) {
            let fields: Vec<llvm::Type> = def
                .fields
                .iter()
                .map(|field| types.value(llvm, &field.ty))
                .collect();
            llvm.set_struct_body(ty, &fields);
        }

        let target = TargetData::new(data_layout);
        let mut state = vec![EnumState::Pending; program.enums.len()];
        for id in 0..program.enums.len() {
            types.complete_enum(llvm, program, &target, &mut state, id);
        }
        types
    }

    pub fn enum_layout(&self, id: usize) -> &EnumLayout {
        &self.enums[id]
    }

    /// Ustala pola enuma. Rozmiar wariantu zależy od typów jego pól, więc najpierw kończymy
    /// enumy, których te pola używają.
    fn complete_enum(
        &mut self,
        llvm: &Llvm,
        program: &hir::Program,
        target: &TargetData,
        state: &mut [EnumState],
        id: usize,
    ) {
        match state[id] {
            EnumState::Done => return,
            // Analiza nie pozwala na enum zawierający sam siebie (miałby nieskończony rozmiar).
            EnumState::InProgress => return,
            EnumState::Pending => state[id] = EnumState::InProgress,
        }
        for variant in &program.enums[id].variants {
            for field in &variant.fields {
                self.complete_types_in(llvm, program, target, state, field);
            }
        }

        let variants: Vec<llvm::Type> = program.enums[id]
            .variants
            .iter()
            .map(|variant| {
                let fields: Vec<llvm::Type> = variant
                    .fields
                    .iter()
                    .map(|ty| self.value(llvm, ty))
                    .collect();
                llvm.struct_type(&fields)
            })
            .collect();
        // Obszar danych z elementów `i64` (albo `i128`, jeśli któreś pole wymaga większego wyrównania).
        let size = variants
            .iter()
            .map(|&ty| target.size_of(ty))
            .max()
            .unwrap_or(0);
        let alignment = variants
            .iter()
            .map(|&ty| target.alignment_of(ty))
            .max()
            .unwrap_or(1);
        let unit_bytes = if alignment > 8 { 16 } else { 8 };
        let units = size.div_ceil(unit_bytes);
        let payload = llvm.array_type(llvm.int_type((unit_bytes * 8) as u32), units);
        llvm.set_struct_body(self.enums[id].ty, &[llvm.int_type(32), payload]);
        self.enums[id].variants = variants;
        state[id] = EnumState::Done;
    }

    fn complete_types_in(
        &mut self,
        llvm: &Llvm,
        program: &hir::Program,
        target: &TargetData,
        state: &mut [EnumState],
        ty: &Type,
    ) {
        match ty {
            Type::Enum(id) => self.complete_enum(llvm, program, target, state, *id),
            Type::Struct(id) => {
                for field in &program.structs[*id].fields {
                    self.complete_types_in(llvm, program, target, state, &field.ty);
                }
            }
            Type::Array(element, _) | Type::Optional(element) => {
                self.complete_types_in(llvm, program, target, state, element)
            }
            Type::Fallible(value, error) => {
                self.complete_types_in(llvm, program, target, state, value);
                self.complete_types_in(llvm, program, target, state, error);
            }
            _ => {}
        }
    }

    /// Typ wartości w pamięci i w rejestrach.
    pub fn value(&self, llvm: &Llvm, ty: &Type) -> llvm::Type {
        match ty {
            Type::Int(int) => llvm.int_type(int.bits),
            Type::Float(FloatType::F32) => llvm.f32_type(),
            Type::Float(FloatType::F64) => llvm.f64_type(),
            Type::Bool => llvm.bool_type(),
            Type::Char => llvm.int_type(32),
            Type::Str => self.str_type(llvm),
            Type::Unit | Type::Never | Type::Error => llvm.unit_type(),
            Type::Struct(id) => self.structs[*id],
            Type::Enum(id) => self.enums[*id].ty,
            Type::Array(element, length) => llvm.array_type(self.value(llvm, element), *length),
            Type::Fallible(value, error) => self.fallible(llvm, value, error),
            Type::List(_) => self.list_type(llvm),
            Type::Optional(value) => llvm.struct_type(&[llvm.bool_type(), self.value(llvm, value)]),
        }
    }

    pub fn list_type(&self, llvm: &Llvm) -> llvm::Type {
        llvm.struct_type(&[llvm.pointer_type(), llvm.int_type(64), llvm.int_type(64)])
    }

    pub fn str_type(&self, llvm: &Llvm) -> llvm::Type {
        llvm.struct_type(&[llvm.pointer_type(), llvm.int_type(64)])
    }

    pub fn fallible(&self, llvm: &Llvm, value: &Type, error: &Type) -> llvm::Type {
        llvm.struct_type(&[
            llvm.bool_type(),
            self.value(llvm, value),
            self.value(llvm, error),
        ])
    }

    /// Typ funkcji w LLVM.
    pub fn function(&self, llvm: &Llvm, function: &hir::Function) -> llvm::Type {
        // Parametr `mut` dostaje adres miejsca wywołującego, a nie samą wartość.
        let parameters: Vec<llvm::Type> = function
            .parameters
            .iter()
            .zip(&function.modes)
            .map(|(ty, mode)| match mode {
                ParamMode::Mut => llvm.pointer_type(),
                _ if function.is_extern => self.c_value(llvm, ty),
                _ => self.value(llvm, ty),
            })
            .collect();
        let returns = self.return_type(llvm, function);
        llvm.function_type(returns, &parameters, function.is_variadic)
    }

    /// Typ wyniku funkcji: `void` dla `unit`, `{ i1, T, E }` dla funkcji z błędem.
    pub fn return_type(&self, llvm: &Llvm, function: &hir::Function) -> llvm::Type {
        match &function.error {
            Some(error) => self.fallible(llvm, &function.returns, error),
            None if matches!(function.returns, Type::Unit | Type::Never) => llvm.void_type(),
            None if function.is_extern => self.c_value(llvm, &function.returns),
            None => self.value(llvm, &function.returns),
        }
    }

    /// Typ wartości przekazywanej do funkcji z C.
    pub fn c_value(&self, llvm: &Llvm, ty: &Type) -> llvm::Type {
        match ty {
            Type::Str => llvm.pointer_type(),
            other => self.value(llvm, other),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EnumState {
    Pending,
    InProgress,
    Done,
}

/// Rozmiary i wyrównania typów na platformie docelowej.
struct TargetData {
    raw: llvm_sys::target::LLVMTargetDataRef,
}

impl TargetData {
    fn new(data_layout: &str) -> Self {
        let text = std::ffi::CString::new(data_layout).expect("opis platformy bez znaków NUL");
        TargetData {
            raw: unsafe { llvm_sys::target::LLVMCreateTargetData(text.as_ptr()) },
        }
    }

    fn size_of(&self, ty: llvm::Type) -> u64 {
        unsafe { llvm_sys::target::LLVMABISizeOfType(self.raw, ty) }
    }

    fn alignment_of(&self, ty: llvm::Type) -> u64 {
        u64::from(unsafe { llvm_sys::target::LLVMABIAlignmentOfType(self.raw, ty) })
    }
}

impl Drop for TargetData {
    fn drop(&mut self) {
        unsafe { llvm_sys::target::LLVMDisposeTargetData(self.raw) }
    }
}
