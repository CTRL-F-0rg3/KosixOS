//! Sterowanie: `if`, `match`, pętle i obsługa błędów (`?`, `catch`).

use xore_sema::hir::{Block, Expr, LocalId, MatchArm, Pattern};
use xore_sema::types::Type;

use crate::function::{FunctionGen, Loop};
use crate::llvm::{self, FloatPredicate, IntPredicate, Value};
use crate::types::{
    ENUM_PAYLOAD, ENUM_TAG, FALLIBLE_ERROR, FALLIBLE_IS_ERROR, FALLIBLE_VALUE, LIST_DATA,
    LIST_LENGTH, OPTIONAL_PRESENT, OPTIONAL_VALUE,
};

impl FunctionGen<'_, '_> {
    /// Łączy wyniki gałęzi w jedną wartość. `incoming` to pary (wartość, blok, z którego przyszła).
    /// Gdy żadna gałąź nie dochodzi do końca, całe wyrażenie się nie kończy (`None`).
    fn merge(
        &mut self,
        end_block: llvm::Block,
        incoming: &[(Value, llvm::Block)],
        ty: &Type,
    ) -> Option<Value> {
        self.llvm().position_at_end(end_block);
        if incoming.is_empty() {
            self.llvm().unreachable();
            return None;
        }
        if matches!(ty, Type::Unit | Type::Never) {
            return Some(self.llvm().unit_value());
        }
        Some(self.llvm().phi(self.ty(ty), incoming))
    }

    /// Generuje blok w gałęzi; jeśli się kończy normalnie — skok do `end_block`.
    fn branch_body(
        &mut self,
        block: &Block,
        end_block: llvm::Block,
        incoming: &mut Vec<(Value, llvm::Block)>,
    ) {
        if let Some(value) = self.block(block) {
            incoming.push((value, self.llvm().current_block()));
            self.llvm().branch(end_block);
        }
    }

    // ---------- if ----------

    pub fn if_expr(
        &mut self,
        condition: &Expr,
        then_block: &Block,
        else_block: Option<&Block>,
        ty: &Type,
    ) -> Option<Value> {
        let condition = self.expr(condition)?;
        let then_start = self.new_block("if.then");
        let else_start = self.new_block("if.else");
        let end_block = self.new_block("if.end");
        self.llvm()
            .conditional_branch(condition, then_start, else_start);

        let mut incoming = Vec::new();
        self.llvm().position_at_end(then_start);
        self.branch_body(then_block, end_block, &mut incoming);

        self.llvm().position_at_end(else_start);
        match else_block {
            Some(else_block) => self.branch_body(else_block, end_block, &mut incoming),
            None => {
                incoming.push((self.llvm().unit_value(), else_start));
                self.llvm().branch(end_block);
            }
        }
        self.merge(end_block, &incoming, ty)
    }

    // ---------- match ----------

    /// Ramiona sprawdzamy po kolei: wzorce, potem warunek `if`; pierwsze pasujące wygrywa.
    ///
    /// Wartości dopasowywane trzymamy w pamięci, a wzorzec to ciąg skoków: najpierw numer wariantu,
    /// dopiero potem jego pola. (Odczyt pól innego wariantu dałby w LLVM niezdefiniowaną wartość.)
    pub fn match_expr(
        &mut self,
        scrutinees: &[Expr],
        arms: &[MatchArm],
        ty: &Type,
    ) -> Option<Value> {
        let mut places = Vec::with_capacity(scrutinees.len());
        for scrutinee in scrutinees {
            places.push((self.expr_pointer(scrutinee)?, &scrutinee.ty));
        }

        let end_block = self.new_block("match.end");
        let mut incoming = Vec::new();
        for arm in arms {
            let next_block = self.new_block("match.next");
            for (pattern, &(pointer, value_ty)) in arm.patterns.iter().zip(&places) {
                self.pattern_branch(pattern, pointer, value_ty, next_block);
            }
            for (pattern, &(pointer, value_ty)) in arm.patterns.iter().zip(&places) {
                self.bind_pattern(pattern, pointer, value_ty);
            }
            let guard_passed = match &arm.guard {
                Some(guard) => match self.expr(guard) {
                    Some(condition) => {
                        let body_block = self.new_block("match.body");
                        self.llvm()
                            .conditional_branch(condition, body_block, next_block);
                        self.llvm().position_at_end(body_block);
                        true
                    }
                    None => false,
                },
                None => true,
            };
            if guard_passed && let Some(value) = self.expr(&arm.body) {
                incoming.push((value, self.llvm().current_block()));
                self.llvm().branch(end_block);
            }

            self.llvm().position_at_end(next_block);
        }
        // Analiza sprawdziła, że ramiona pokrywają wszystkie wartości.
        self.llvm().unreachable();
        self.merge(end_block, &incoming, ty)
    }

    /// Sprawdza wzorzec dla wartości spod `pointer`: gdy pasuje, wykonanie idzie dalej
    /// w bieżącym bloku, gdy nie — skacze do `on_mismatch`.
    fn pattern_branch(
        &mut self,
        pattern: &Pattern,
        pointer: Value,
        ty: &Type,
        on_mismatch: llvm::Block,
    ) {
        match pattern {
            Pattern::Wildcard | Pattern::Binding(_) => {}
            Pattern::Literal(expected) => {
                let value = self.llvm().load(self.ty(ty), pointer);
                let expected = self.constant(expected);
                let matches = self.equals(value, expected, ty);
                self.continue_if(matches, on_mismatch);
            }
            Pattern::Range {
                start,
                end,
                inclusive,
            } => {
                let value = self.llvm().load(self.ty(ty), pointer);
                let start = self.constant(start);
                let end = self.constant(end);
                let above = self.compare(value, start, ty, Ordering::GreaterEqual);
                let below = self.compare(
                    value,
                    end,
                    ty,
                    if *inclusive {
                        Ordering::LessEqual
                    } else {
                        Ordering::Less
                    },
                );
                let matches = self.llvm().and(above, below);
                self.continue_if(matches, on_mismatch);
            }
            Pattern::Variant {
                id,
                variant,
                fields,
            } => {
                let layout = self.module.types.enum_layout(*id);
                let (enum_type, variant_type) = (layout.ty, layout.variants[*variant]);
                let llvm = self.llvm();
                let tag_pointer = llvm.struct_field_pointer(enum_type, pointer, ENUM_TAG);
                let tag = llvm.load(llvm.int_type(32), tag_pointer);
                let expected = llvm.const_int(llvm.int_type(32), *variant as u128);
                let matches = llvm.int_compare(IntPredicate::LLVMIntEQ, tag, expected);
                self.continue_if(matches, on_mismatch);

                let Type::Enum(_) = ty else {
                    unreachable!("wzorzec wariantu dla enuma")
                };
                let field_types = &self.module.program.enums[*id].variants[*variant].fields;
                let payload = self
                    .llvm()
                    .struct_field_pointer(enum_type, pointer, ENUM_PAYLOAD);
                for (index, (field, field_ty)) in fields.iter().zip(field_types).enumerate() {
                    let field_pointer =
                        self.llvm()
                            .struct_field_pointer(variant_type, payload, index as u32);
                    self.pattern_branch(field, field_pointer, field_ty, on_mismatch);
                }
            }
            Pattern::Some(_) | Pattern::None => {
                let optional_type = self.ty(ty);
                let llvm = self.llvm();
                let present = llvm.load(
                    llvm.bool_type(),
                    llvm.struct_field_pointer(optional_type, pointer, OPTIONAL_PRESENT),
                );
                let matches = if matches!(pattern, Pattern::None) {
                    self.llvm().not(present)
                } else {
                    present
                };
                self.continue_if(matches, on_mismatch);
                if let (Pattern::Some(inner), Type::Optional(inner_ty)) = (pattern, ty) {
                    let value_pointer =
                        self.llvm()
                            .struct_field_pointer(optional_type, pointer, OPTIONAL_VALUE);
                    self.pattern_branch(inner, value_pointer, inner_ty, on_mismatch);
                }
            }
            Pattern::Or(alternatives) => {
                let matched = self.new_block("pattern.matched");
                for alternative in alternatives {
                    let next = self.new_block("pattern.or");
                    self.pattern_branch(alternative, pointer, ty, next);
                    self.llvm().branch(matched);
                    self.llvm().position_at_end(next);
                }
                self.llvm().branch(on_mismatch);
                self.llvm().position_at_end(matched);
            }
        }
    }

    /// Gdy `condition` — dalej w nowym bloku, w przeciwnym razie skok do `otherwise`.
    fn continue_if(&mut self, condition: Value, otherwise: llvm::Block) {
        let next = self.new_block("pattern.ok");
        self.llvm().conditional_branch(condition, next, otherwise);
        self.llvm().position_at_end(next);
    }

    /// Zapisuje dopasowaną wartość (albo jej pola) w zmiennych wzorca.
    fn bind_pattern(&mut self, pattern: &Pattern, pointer: Value, ty: &Type) {
        match pattern {
            Pattern::Binding(local) => {
                let value = self.llvm().load(self.ty(ty), pointer);
                self.store_local(*local, value);
            }
            Pattern::Variant {
                id,
                variant,
                fields,
            } => {
                let layout = self.module.types.enum_layout(*id);
                let (enum_type, variant_type) = (layout.ty, layout.variants[*variant]);
                let field_types = &self.module.program.enums[*id].variants[*variant].fields;
                let payload = self
                    .llvm()
                    .struct_field_pointer(enum_type, pointer, ENUM_PAYLOAD);
                for (index, (field, field_ty)) in fields.iter().zip(field_types).enumerate() {
                    let field_pointer =
                        self.llvm()
                            .struct_field_pointer(variant_type, payload, index as u32);
                    self.bind_pattern(field, field_pointer, field_ty);
                }
            }
            Pattern::Some(inner) => {
                let Type::Optional(inner_ty) = ty else {
                    unreachable!("`some` dla wartości opcjonalnej")
                };
                let value_pointer =
                    self.llvm()
                        .struct_field_pointer(self.ty(ty), pointer, OPTIONAL_VALUE);
                self.bind_pattern(inner, value_pointer, inner_ty);
            }
            Pattern::Or(alternatives) => {
                for alternative in alternatives {
                    self.bind_pattern(alternative, pointer, ty);
                }
            }
            Pattern::Wildcard | Pattern::Literal(_) | Pattern::Range { .. } | Pattern::None => {}
        }
    }

    /// Wartość stała we wzorcu (literał, np. `-5`, `'a'`).
    fn constant(&mut self, expr: &Expr) -> Value {
        self.expr(expr).expect("stała we wzorcu zawsze ma wartość")
    }

    fn equals(&mut self, left: Value, right: Value, ty: &Type) -> Value {
        match ty {
            Type::Str => self.str_equals(left, right),
            Type::Float(_) => self
                .llvm()
                .float_compare(FloatPredicate::LLVMRealOEQ, left, right),
            _ => self
                .llvm()
                .int_compare(IntPredicate::LLVMIntEQ, left, right),
        }
    }

    fn compare(&self, left: Value, right: Value, ty: &Type, ordering: Ordering) -> Value {
        use FloatPredicate::*;
        use IntPredicate::*;
        let llvm = self.llvm();
        match ty {
            Type::Float(_) => {
                let predicate = match ordering {
                    Ordering::Less => LLVMRealOLT,
                    Ordering::LessEqual => LLVMRealOLE,
                    Ordering::GreaterEqual => LLVMRealOGE,
                };
                llvm.float_compare(predicate, left, right)
            }
            _ => {
                let signed = matches!(ty, Type::Int(int) if int.signed);
                let predicate = match (ordering, signed) {
                    (Ordering::Less, true) => LLVMIntSLT,
                    (Ordering::Less, false) => LLVMIntULT,
                    (Ordering::LessEqual, true) => LLVMIntSLE,
                    (Ordering::LessEqual, false) => LLVMIntULE,
                    (Ordering::GreaterEqual, true) => LLVMIntSGE,
                    (Ordering::GreaterEqual, false) => LLVMIntUGE,
                };
                llvm.int_compare(predicate, left, right)
            }
        }
    }

    // ---------- pętle ----------

    pub fn while_loop(&mut self, condition: &Expr, body: &Block) -> Option<Value> {
        let check_block = self.new_block("while.check");
        let body_block = self.new_block("while.body");
        let end_block = self.new_block("while.end");
        self.llvm().branch(check_block);

        self.llvm().position_at_end(check_block);
        // Wartości tymczasowe warunku zwalniamy w każdym obrocie, zaraz po sprawdzeniu.
        let depth = self.temporaries_depth();
        let condition = self.expr(condition);
        self.end_temporaries(depth, condition.is_some());
        if let Some(condition) = condition {
            self.llvm()
                .conditional_branch(condition, body_block, end_block);
        }

        self.llvm().position_at_end(body_block);
        self.loop_body(body, check_block, end_block);

        self.llvm().position_at_end(end_block);
        Some(self.llvm().unit_value())
    }

    fn loop_body(&mut self, body: &Block, continue_to: llvm::Block, break_to: llvm::Block) {
        let (scope_depth, temporaries_depth) = (self.scope_depth(), self.temporaries_depth());
        self.loops.push(Loop {
            continue_to,
            break_to,
            scope_depth,
            temporaries_depth,
        });
        let finished = self.block(body);
        self.loops.pop();
        if finished.is_some() {
            self.llvm().branch(continue_to);
        }
    }

    /// `for i in start..end` / `start..=end`.
    ///
    /// Dla `..=` sprawdzamy koniec przed zwiększeniem licznika, żeby `0..=255` na `u8`
    /// nie przekręciło licznika i nie zapętliło się.
    pub fn for_range(
        &mut self,
        variable: LocalId,
        start: &Expr,
        end: &Expr,
        inclusive: bool,
        body: &Block,
    ) -> Option<Value> {
        let start_value = self.expr(start)?;
        let end_value = self.expr(end)?;
        let ty = &start.ty;
        let llvm_type = self.ty(ty);
        let counter = self.locals[variable];
        self.llvm().store(start_value, counter);

        let check_block = self.new_block("for.check");
        let body_block = self.new_block("for.body");
        let next_block = self.new_block("for.next");
        let increment_block = self.new_block("for.increment");
        let end_block = self.new_block("for.end");
        self.llvm().branch(check_block);

        self.llvm().position_at_end(check_block);
        let current = self.llvm().load(llvm_type, counter);
        let ordering = if inclusive {
            Ordering::LessEqual
        } else {
            Ordering::Less
        };
        let more = self.compare(current, end_value, ty, ordering);
        self.llvm().conditional_branch(more, body_block, end_block);

        self.llvm().position_at_end(body_block);
        self.loop_body(body, next_block, end_block);

        self.llvm().position_at_end(next_block);
        let current = self.llvm().load(llvm_type, counter);
        if inclusive {
            let at_end = self
                .llvm()
                .int_compare(IntPredicate::LLVMIntEQ, current, end_value);
            self.llvm()
                .conditional_branch(at_end, end_block, increment_block);
        } else {
            self.llvm().branch(increment_block);
        }

        self.llvm().position_at_end(increment_block);
        let next = self
            .llvm()
            .add(current, self.llvm().const_int(llvm_type, 1));
        self.llvm().store(next, counter);
        self.llvm().branch(check_block);

        self.llvm().position_at_end(end_block);
        Some(self.llvm().unit_value())
    }

    /// `for x in tablica` — po kopii tablicy, element po elemencie.
    /// `for x in lista` — po elementach listy w miejscu (analiza nie pozwala zmieniać jej w pętli).
    pub fn for_array(&mut self, variable: LocalId, array: &Expr, body: &Block) -> Option<Value> {
        if let Type::List(element_ty) = &array.ty {
            return self.for_list(variable, array, element_ty, body);
        }
        let Type::Array(element_ty, length) = &array.ty else {
            unreachable!("for po tablicy")
        };
        let array_type = self.ty(&array.ty);
        let element_type = self.ty(element_ty);
        let copy = self.temporary(array_type, "for.array");
        self.store_expr(array, copy)?;

        self.count_loop(*length, "for", |generator, index| {
            let pointer = generator
                .llvm()
                .array_element_pointer(array_type, copy, index);
            let element = generator.llvm().load(element_type, pointer);
            generator.store_local(variable, element);
            generator.block(body).map(|_| ())
        });
        Some(self.llvm().unit_value())
    }

    fn for_list(
        &mut self,
        variable: LocalId,
        list: &Expr,
        element_ty: &Type,
        body: &Block,
    ) -> Option<Value> {
        let list_pointer = self.expr_pointer(list)?;
        let list_type = self.module.types.list_type(self.llvm());
        let element_type = self.ty(element_ty);
        let i64_type = self.llvm().int_type(64);
        let counter = self.temporary(i64_type, "for.index");
        self.llvm().store(self.llvm().const_i64(0), counter);

        let check_block = self.new_block("for.check");
        let body_block = self.new_block("for.body");
        let next_block = self.new_block("for.next");
        let end_block = self.new_block("for.end");
        self.llvm().branch(check_block);

        self.llvm().position_at_end(check_block);
        let llvm = self.llvm();
        let index = llvm.load(i64_type, counter);
        let length = llvm.load(
            i64_type,
            llvm.struct_field_pointer(list_type, list_pointer, LIST_LENGTH),
        );
        let more = llvm.int_compare(IntPredicate::LLVMIntULT, index, length);
        llvm.conditional_branch(more, body_block, end_block);

        self.llvm().position_at_end(body_block);
        let llvm = self.llvm();
        let data = llvm.load(
            llvm.pointer_type(),
            llvm.struct_field_pointer(list_type, list_pointer, LIST_DATA),
        );
        let element = llvm.load(
            element_type,
            llvm.array_element_pointer_raw(element_type, data, index),
        );
        self.store_local(variable, element);
        self.loop_body(body, next_block, end_block);

        self.llvm().position_at_end(next_block);
        let llvm = self.llvm();
        let index = llvm.load(i64_type, counter);
        llvm.store(llvm.add(index, llvm.const_i64(1)), counter);
        llvm.branch(check_block);

        self.llvm().position_at_end(end_block);
        Some(self.llvm().unit_value())
    }

    // ---------- błędy ----------

    /// `wynik?` — przy błędzie wychodzimy z funkcji z tym samym błędem.
    pub fn try_expr(&mut self, value: &Expr) -> Option<Value> {
        let result = self.expr(value)?;
        let is_error = self.llvm().extract_value(result, FALLIBLE_IS_ERROR);
        let error_block = self.new_block("try.error");
        let ok_block = self.new_block("try.ok");
        self.llvm()
            .conditional_branch(is_error, error_block, ok_block);

        self.llvm().position_at_end(error_block);
        let error = self.llvm().extract_value(result, FALLIBLE_ERROR);
        self.return_error(error);

        self.llvm().position_at_end(ok_block);
        Some(self.llvm().extract_value(result, FALLIBLE_VALUE))
    }

    /// `wynik catch zastępcza`.
    pub fn catch_expr(&mut self, value: &Expr, fallback: &Expr, ty: &Type) -> Option<Value> {
        let result = self.expr(value)?;
        let is_error = self.llvm().extract_value(result, FALLIBLE_IS_ERROR);
        let ok_block = self.llvm().current_block();
        let fallback_block = self.new_block("catch.fallback");
        let end_block = self.new_block("catch.end");
        let value = self.llvm().extract_value(result, FALLIBLE_VALUE);
        self.llvm()
            .conditional_branch(is_error, fallback_block, end_block);

        let mut incoming = vec![(value, ok_block)];
        self.llvm().position_at_end(fallback_block);
        if let Some(fallback) = self.expr(fallback) {
            incoming.push((fallback, self.llvm().current_block()));
            self.llvm().branch(end_block);
        }
        self.merge(end_block, &incoming, ty)
    }
}

impl FunctionGen<'_, '_> {
    /// `opcja ?? zastępcza`.
    pub fn or_else(&mut self, value: &Expr, fallback: &Expr, ty: &Type) -> Option<Value> {
        let optional = self.expr(value)?;
        let present = self.llvm().extract_value(optional, OPTIONAL_PRESENT);
        let some_block = self.llvm().current_block();
        let fallback_block = self.new_block("or_else.fallback");
        let end_block = self.new_block("or_else.end");
        let inner = self.llvm().extract_value(optional, OPTIONAL_VALUE);
        self.llvm()
            .conditional_branch(present, end_block, fallback_block);

        let mut incoming = vec![(inner, some_block)];
        self.llvm().position_at_end(fallback_block);
        if let Some(fallback) = self.expr(fallback) {
            incoming.push((fallback, self.llvm().current_block()));
            self.llvm().branch(end_block);
        }
        self.merge(end_block, &incoming, ty)
    }
}

#[derive(Clone, Copy)]
enum Ordering {
    Less,
    LessEqual,
    GreaterEqual,
}
