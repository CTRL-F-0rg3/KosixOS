//! Generowanie jednej funkcji.
//!
//! Każda funkcja ma ten sam układ bloków:
//!
//! ```text
//! entry:    alloca dla wszystkich zmiennych, zapis parametrów
//! body:     kod funkcji ...
//! success:  wynik poprawny — sprawdzenie `ensures`, zapis wyniku
//! exit:     ret
//! ```
//!
//! `return x` zapisuje `x` i skacze do `success`; `fail e` zapisuje błąd i skacze prosto do `exit`.
//! Zmienne lokalne żyją w pamięci (`alloca`); optymalizator LLVM zamienia je na rejestry.
//!
//! Zmienne-właściciele wartości z listami mają flagę "ma wartość" (`i1`): ustawia ją `let`
//! i przypisanie, kasuje przeniesienie (`Move`). Przy wyjściu z bloku (także przez `return`,
//! `?`, `break`...) wartości z ustawioną flagą są zwalniane. Dzięki fladze wartość przeniesiona
//! tylko w jednej gałęzi `if` zostanie zwolniona dokładnie raz.
//!
//! Generowanie wyrażenia zwraca `Option<Value>`: `None` znaczy, że wykonanie nigdy nie dochodzi
//! do końca wyrażenia (`return`, `break`, `fail`...). Dzięki `?` dalszy, martwy kod nie powstaje.

use xore_sema::hir::{self, Block, FunctionId, LocalId, Ownership, ParamMode, Stmt};
use xore_sema::types::Type;

use crate::llvm::{self, Llvm, Value};
use crate::module::{ModuleGen, Runtime};
use crate::types::{
    FALLIBLE_ERROR, FALLIBLE_IS_ERROR, FALLIBLE_VALUE, OPTIONAL_PRESENT, OPTIONAL_VALUE,
};

pub struct FunctionGen<'m, 'p> {
    pub module: &'m mut ModuleGen<'p>,
    pub function: &'p hir::Function,
    pub body: &'p hir::Body,
    pub value: Value,
    /// Adresy zmiennych lokalnych (`alloca`), według `LocalId`.
    pub locals: Vec<Value>,
    /// Otwarte pętle, od najbardziej zewnętrznej.
    pub loops: Vec<Loop>,
    /// Flaga "ma wartość" dla zmiennych, które trzeba zwalniać (według `LocalId`).
    drop_flags: Vec<Option<Value>>,
    /// Otwarte bloki i ich zmienne do zwolnienia, od najbardziej zewnętrznego.
    scopes: Vec<Vec<LocalId>>,
    /// Wartości tymczasowe z listami (`make().len()`) bieżącej instrukcji: adres i typ.
    /// Leżą w wyzerowanej pamięci, więc zwolnienie takiej, która nie powstała, nic nie robi.
    temporaries: Vec<(Value, Type)>,
    /// Miejsce na poprawny wynik (przed sprawdzeniem `ensures`).
    success_value: Value,
    success_block: llvm::Block,
    /// Miejsce na ostateczny wynik funkcji (brak dla `void`).
    result: Option<Value>,
    exit_block: llvm::Block,
}

pub struct Loop {
    pub continue_to: llvm::Block,
    pub break_to: llvm::Block,
    /// Ile bloków było otwartych przed pętlą (`break`/`continue` zwalniają te w środku).
    pub scope_depth: usize,
    /// Ile wartości tymczasowych było przed pętlą.
    pub temporaries_depth: usize,
}

impl<'m, 'p> FunctionGen<'m, 'p> {
    pub fn generate(module: &'m mut ModuleGen<'p>, id: FunctionId) {
        let program = module.program;
        let function = &program.functions[id];
        let body = function
            .body
            .as_ref()
            .expect("generujemy tylko funkcje z ciałem");
        let value = module.function_value(id);

        let llvm = &module.llvm;
        let entry = llvm.append_block(value, "entry");
        llvm.position_at_end(entry);

        let locals = body
            .locals
            .iter()
            .map(|local| llvm.alloca(module.types.value(llvm, &local.ty), &local.name))
            .collect();
        let success_value = llvm.alloca(module.types.value(llvm, &function.returns), "result");
        let return_type = module.types.return_type(llvm, function);
        let result = (!llvm.is_void(return_type)).then(|| llvm.alloca(return_type, "return"));

        let success_block = llvm.append_block(value, "success");
        let exit_block = llvm.append_block(value, "exit");

        let drop_flags = body
            .locals
            .iter()
            .map(|local| {
                let needs_flag = local.ownership == Ownership::Owned
                    && local.ty.is_owned(&program.structs, &program.enums);
                needs_flag.then(|| {
                    let flag = llvm.alloca(llvm.bool_type(), &format!("{}.alive", local.name));
                    llvm.store(llvm.const_bool(false), flag);
                    flag
                })
            })
            .collect();

        let mut generator = FunctionGen {
            module,
            function,
            body,
            value,
            locals,
            loops: Vec::new(),
            drop_flags,
            scopes: Vec::new(),
            temporaries: Vec::new(),
            success_value,
            success_block,
            result,
            exit_block,
        };
        generator.generate_body();
    }

    pub fn llvm(&self) -> &Llvm {
        &self.module.llvm
    }

    /// Typ LLVM dla typu xore.
    pub fn ty(&self, ty: &Type) -> llvm::Type {
        self.module.types.value(&self.module.llvm, ty)
    }

    fn generate_body(&mut self) {
        // Parametry kopiujemy do ich zmiennych. Parametr `mut` to adres zmiennej wywołującego,
        // więc sam staje się adresem zmiennej (jej `alloca` zostaje nieużyta).
        for (index, &local) in self.body.parameters.iter().enumerate() {
            let parameter = self.llvm().parameter(self.value, index as u32);
            if self.function.modes[index] == ParamMode::Mut {
                self.locals[local] = parameter;
            } else {
                self.llvm().store(parameter, self.locals[local]);
                self.set_alive(local, true); // parametr `own` należy teraz do funkcji
            }
        }
        let body_block = self.new_block("body");
        self.llvm().branch(body_block);
        self.llvm().position_at_end(body_block);

        if let Some(value) = self.block(&self.body.block) {
            self.return_success(value);
        }

        self.generate_success_block();
        self.generate_exit_block();
        self.close_open_blocks();
    }

    /// `success`: sprawdza `ensures` i zapisuje wynik.
    fn generate_success_block(&mut self) {
        self.llvm().position_at_end(self.success_block);
        let returns_type = self.ty(&self.function.returns);
        let value = self.llvm().load(returns_type, self.success_value);

        if let Some(ensures) = &self.body.ensures {
            self.llvm().store(value, self.locals[ensures.result]);
            if let Some(condition) = self.expr(&ensures.condition) {
                let message = format!("`ensures` of `{}` failed", self.function.name);
                self.assert(condition, &message);
            }
        }

        if let Some(result) = self.result {
            let stored = match &self.function.error {
                Some(error) => self.fallible_value(value, error),
                None => value,
            };
            self.llvm().store(stored, result);
        }
        self.llvm().branch(self.exit_block);
    }

    fn generate_exit_block(&mut self) {
        self.llvm().position_at_end(self.exit_block);
        match self.result {
            Some(result) => {
                let return_type = self.module.types.return_type(self.llvm(), self.function);
                let value = self.llvm().load(return_type, result);
                self.llvm().ret(value);
            }
            None => self.llvm().ret_void(),
        }
    }

    /// Bloki bez instrukcji kończącej (np. po `return` w obu gałęziach `if`) są nieosiągalne.
    fn close_open_blocks(&mut self) {
        for block in self.llvm().blocks(self.value) {
            if !self.llvm().has_terminator(block) {
                self.llvm().position_at_end(block);
                self.llvm().unreachable();
            }
        }
    }

    // ---------- wyjście z funkcji ----------

    /// Poprawny wynik: `return x` albo ostatnie wyrażenie ciała.
    pub fn return_success(&mut self, value: Value) {
        self.llvm().store(value, self.success_value);
        self.drop_temporaries_from(0);
        self.drop_scopes_from(0);
        self.llvm().branch(self.success_block);
    }

    /// `fail e` i `?`: funkcja kończy się błędem (bez sprawdzania `ensures`).
    pub fn return_error(&mut self, error: Value) {
        let returns = &self.function.returns;
        let error_type = self
            .function
            .error
            .as_ref()
            .expect("`fail` tylko w funkcjach z błędem");
        let ty = self.module.types.fallible(self.llvm(), returns, error_type);
        let llvm = self.llvm();
        let mut result = llvm.poison(ty);
        result = llvm.insert_value(result, llvm.const_bool(true), FALLIBLE_IS_ERROR);
        result = llvm.insert_value(result, error, FALLIBLE_ERROR);
        llvm.store(result, self.result.expect("funkcja z błędem coś zwraca"));
        self.drop_temporaries_from(0);
        self.drop_scopes_from(0);
        self.llvm().branch(self.exit_block);
    }

    /// `{ false, value, poison }` — poprawny wynik funkcji z błędem.
    fn fallible_value(&self, value: Value, error: &Type) -> Value {
        let ty = self
            .module
            .types
            .fallible(self.llvm(), &self.function.returns, error);
        let llvm = self.llvm();
        let result = llvm.insert_value(llvm.poison(ty), llvm.const_bool(false), FALLIBLE_IS_ERROR);
        llvm.insert_value(result, value, FALLIBLE_VALUE)
    }

    // ---------- bloki i instrukcje ----------

    pub fn new_block(&self, name: &str) -> llvm::Block {
        self.llvm().append_block(self.value, name)
    }

    /// Zmienna tymczasowa w bloku `entry` (tam LLVM najlepiej optymalizuje `alloca`).
    pub fn temporary(&self, ty: llvm::Type, name: &str) -> Value {
        let current = self.llvm().current_block();
        self.llvm()
            .position_at_start(self.llvm().entry_block(self.value));
        let slot = self.llvm().alloca(ty, name);
        self.llvm().position_at_end(current);
        slot
    }

    pub fn block(&mut self, block: &Block) -> Option<Value> {
        self.scopes.push(block.drops.clone());
        let value = self.block_contents(block);
        // Wartość bloku jest już policzona (i ewentualnie przeniesiona), więc można zwalniać.
        if value.is_some() {
            self.drop_scopes_from(self.scopes.len() - 1);
        }
        self.scopes.pop();
        value
    }

    fn block_contents(&mut self, block: &Block) -> Option<Value> {
        for statement in &block.statements {
            let depth = self.temporaries.len();
            let finished = self.statement(statement);
            self.end_temporaries(depth, finished.is_some());
            finished?;
        }
        match &block.tail {
            Some(tail) => {
                let depth = self.temporaries.len();
                let value = self.expr(tail);
                self.end_temporaries(depth, value.is_some());
                value
            }
            None => Some(self.llvm().unit_value()),
        }
    }

    // ---------- wartości tymczasowe ----------

    /// Miejsce na wartość tymczasową typu `ty`, zwalnianą na końcu bieżącej instrukcji.
    pub fn owned_temporary(&mut self, ty: &Type) -> Value {
        let llvm_type = self.ty(ty);
        let current = self.llvm().current_block();
        self.llvm()
            .position_at_start(self.llvm().entry_block(self.value));
        let slot = self.llvm().alloca(llvm_type, "temporary");
        self.llvm()
            .zero_memory(slot, self.llvm().size_of(llvm_type));
        self.llvm().position_at_end(current);
        self.temporaries.push((slot, ty.clone()));
        slot
    }

    pub fn temporaries_depth(&self) -> usize {
        self.temporaries.len()
    }

    /// Zwalnia wartości tymczasowe od `depth` i zeruje ich miejsca (instrukcja może się
    /// wykonać jeszcze raz, np. w pętli, i nie każda droga tworzy każdą wartość).
    pub fn drop_temporaries_from(&mut self, depth: usize) {
        let pending: Vec<(Value, Type)> = self.temporaries[depth..].iter().rev().cloned().collect();
        for (slot, ty) in pending {
            self.module.drop_value(&ty, slot);
            let size = self.llvm().size_of(self.ty(&ty));
            self.llvm().zero_memory(slot, size);
        }
    }

    /// Koniec instrukcji: zwalnia jej wartości tymczasowe (jeśli kod tu dochodzi) i zapomina je.
    pub fn end_temporaries(&mut self, depth: usize, reachable: bool) {
        if reachable {
            self.drop_temporaries_from(depth);
        }
        self.temporaries.truncate(depth);
    }

    // ---------- zwalnianie ----------

    /// Liczba otwartych bloków (zapamiętywana przez pętle).
    pub fn scope_depth(&self) -> usize {
        self.scopes.len()
    }

    /// Zwalnia zmienne bloków od `depth` w górę (od najbardziej wewnętrznego), które mają wartość.
    /// Same bloki zostają otwarte — używane przed skokiem (`return`, `break`...) i na końcu bloku.
    pub fn drop_scopes_from(&mut self, depth: usize) {
        let locals: Vec<LocalId> = self.scopes[depth..]
            .iter()
            .rev()
            .flat_map(|scope| scope.iter().rev().copied())
            .collect();
        for local in locals {
            self.drop_local(local);
        }
    }

    fn drop_local(&mut self, local: LocalId) {
        let Some(flag) = self.drop_flags[local] else {
            return;
        };
        let alive = self.llvm().load(self.llvm().bool_type(), flag);
        let drop_block = self.new_block("drop");
        let after_block = self.new_block("drop.end");
        self.llvm()
            .conditional_branch(alive, drop_block, after_block);
        self.llvm().position_at_end(drop_block);
        let ty = self.body.locals[local].ty.clone();
        let pointer = self.locals[local];
        self.module.drop_value(&ty, pointer);
        self.llvm().store(self.llvm().const_bool(false), flag);
        self.llvm().branch(after_block);
        self.llvm().position_at_end(after_block);
    }

    /// Ustawia flagę "ma wartość" zmiennej (dla zmiennych bez flagi — nic).
    pub fn set_alive(&self, local: LocalId, alive: bool) {
        if let Some(flag) = self.drop_flags[local] {
            self.llvm().store(self.llvm().const_bool(alive), flag);
        }
    }

    /// Czy zmienna ma flagę (jest właścicielem wartości, którą trzeba zwolnić)?
    pub fn has_drop_flag(&self, local: LocalId) -> bool {
        self.drop_flags[local].is_some()
    }

    /// Przed nadpisaniem zmiennej-właściciela: zwalnia starą wartość, jeśli jeszcze ją ma.
    pub fn drop_old_value(&mut self, local: LocalId) {
        self.drop_local(local);
    }

    fn statement(&mut self, statement: &Stmt) -> Option<()> {
        match statement {
            Stmt::Let { local, value } => {
                self.store_expr(value, self.locals[*local])?;
                self.set_alive(*local, true);
            }
            Stmt::LetElse {
                local,
                value,
                otherwise,
            } => {
                let result = self.expr(value)?;
                // `T ! E`: błąd, gdy flaga jest ustawiona; `T?`: brak wartości, gdy flaga jest pusta.
                let (is_error, value_index) = match &value.ty {
                    Type::Optional(_) => {
                        let present = self.llvm().extract_value(result, OPTIONAL_PRESENT);
                        (self.llvm().not(present), OPTIONAL_VALUE)
                    }
                    _ => (
                        self.llvm().extract_value(result, FALLIBLE_IS_ERROR),
                        FALLIBLE_VALUE,
                    ),
                };
                let error_block = self.new_block("where.else");
                let ok_block = self.new_block("where.ok");
                self.llvm()
                    .conditional_branch(is_error, error_block, ok_block);

                // `else` musi wyjść z funkcji (sprawdza to analiza), więc nie wraca do `ok`.
                self.llvm().position_at_end(error_block);
                if self.block(otherwise).is_some() {
                    self.llvm().unreachable();
                }

                self.llvm().position_at_end(ok_block);
                let value = self.llvm().extract_value(result, value_index);
                self.store_local(*local, value);
                self.set_alive(*local, true);
            }
            Stmt::Expr(expr) => {
                self.expr(expr)?;
            }
        }
        Some(())
    }

    pub fn store_local(&self, local: LocalId, value: Value) {
        self.llvm().store(value, self.locals[local]);
    }

    // ---------- sprawdzenia w czasie działania ----------

    /// Gdy `condition` jest fałszem — panika z komunikatem.
    pub fn assert(&mut self, condition: Value, message: &str) {
        let ok_block = self.new_block("assert.ok");
        let fail_block = self.new_block("assert.fail");
        self.llvm()
            .conditional_branch(condition, ok_block, fail_block);
        self.llvm().position_at_end(fail_block);
        self.panic(message);
        self.llvm().position_at_end(ok_block);
    }

    /// Błąd w czasie działania: `std::rt::panic` albo, bez systemu, zatrzymanie procesora.
    pub fn panic(&mut self, message: &str) {
        let panic = self
            .module
            .program
            .lang
            .panic
            .filter(|_| self.module.runtime == Runtime::Hosted);
        match panic {
            Some(panic) => {
                let text = self.module.string(message);
                let function = self.module.function_value(panic);
                let ty = self
                    .module
                    .types
                    .function(self.llvm(), &self.module.program.functions[panic]);
                self.llvm().call(ty, function, &[text]);
            }
            None => {
                self.llvm().call_intrinsic("llvm.trap", &[], &[]);
            }
        }
        self.llvm().unreachable();
    }
}
