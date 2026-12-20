//! Generowanie jednego modułu LLVM z jednego modułu xore.

use std::collections::HashMap;

use xore_sema::hir::{self, FunctionId, ModuleId};

use crate::function::FunctionGen;
use crate::llvm::{Context, Llvm, Value};
use crate::types::Types;

/// Czy dostępna jest biblioteka `std` (od tego zależy, czym jest panika).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Runtime {
    /// Program dla systemu operacyjnego: panika wywołuje `std::rt::panic`.
    Hosted,
    /// Bez systemu (`.elf`, `.bin`): panika zatrzymuje procesor (`llvm.trap`).
    Freestanding,
}

pub struct ModuleGen<'p> {
    pub llvm: Llvm,
    pub program: &'p hir::Program,
    pub types: &'p Types,
    pub runtime: Runtime,
    /// Napisy już umieszczone w module — każdy tekst zapisujemy raz.
    strings: HashMap<String, Value>,
}

impl<'p> ModuleGen<'p> {
    pub fn new(
        context: &Context,
        name: &str,
        program: &'p hir::Program,
        types: &'p Types,
        runtime: Runtime,
    ) -> Self {
        ModuleGen {
            llvm: Llvm::new(context, name),
            program,
            types,
            runtime,
            strings: HashMap::new(),
        }
    }

    /// Generuje wszystkie funkcje z ciałem należące do modułu `module`.
    pub fn generate_module(&mut self, module: ModuleId) {
        for (id, function) in self.program.functions.iter().enumerate() {
            if function.module == module && function.body.is_some() {
                FunctionGen::generate(self, id);
            }
        }
    }

    /// Funkcja o podanym id: zdefiniowana tutaj albo zadeklarowana (definicja jest w innym module).
    pub fn function_value(&mut self, id: FunctionId) -> Value {
        let function = &self.program.functions[id];
        if let Some(existing) = self.llvm.get_function(&function.symbol) {
            return existing;
        }
        let ty = self.types.function(&self.llvm, function);
        let value = self.llvm.add_function(&function.symbol, ty);
        if function.is_inline {
            self.llvm.add_function_attribute(value, "alwaysinline");
        }
        value
    }

    /// Stała napisu `{ ptr, i64 }`. Bajty kończą się zerem (dodaje je `global_string`),
    /// żeby napis działał też w funkcjach z C; zero nie wlicza się do długości.
    pub fn string(&mut self, text: &str) -> Value {
        if let Some(&value) = self.strings.get(text) {
            return value;
        }
        let global = self.llvm.global_string(text);
        let length = self.llvm.const_i64(text.len() as i64);
        let value = self.llvm.const_struct(&[global, length]);
        self.strings.insert(text.to_string(), value);
        value
    }
}
