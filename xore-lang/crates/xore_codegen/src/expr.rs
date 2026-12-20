//! Wyrażenia: stałe, zmienne, wywołania, operatory, konwersje, struktury i tablice.

use xore_sema::hir::{BinaryOp, Expr, ExprKind, FunctionId, ParamMode, Place, PlaceKind, UnaryOp};
use xore_sema::types::{IntType, Type};

use crate::function::FunctionGen;
use crate::llvm::{FloatPredicate, IntPredicate, Value};
use crate::types::{
    ENUM_PAYLOAD, ENUM_TAG, LIST_CAPACITY, LIST_DATA, LIST_LENGTH, OPTIONAL_PRESENT,
    OPTIONAL_VALUE, STR_LENGTH, STR_POINTER,
};

/// Do tylu elementów `[x; N]` może być zwykłą wartością; większe tablice budujemy w pamięci.
const ARRAY_REPEAT_UNROLL_LIMIT: u64 = 16;

impl FunctionGen<'_, '_> {
    pub fn expr(&mut self, expr: &Expr) -> Option<Value> {
        let value = match &expr.kind {
            ExprKind::Int(value) => self.llvm().const_int(self.ty(&expr.ty), *value),
            ExprKind::Float(value) => self.llvm().const_float(self.ty(&expr.ty), *value),
            ExprKind::Bool(value) => self.llvm().const_bool(*value),
            ExprKind::Char(value) => self
                .llvm()
                .const_int(self.ty(&Type::Char), u128::from(*value as u32)),
            ExprKind::Str(text) => self.module.string(text),
            ExprKind::Format(pieces) => return self.format(pieces),
            ExprKind::Unit => self.llvm().unit_value(),

            ExprKind::Local(local) => {
                let ty = self.ty(&self.body.locals[*local].ty);
                self.llvm().load(ty, self.locals[*local])
            }
            ExprKind::Move(local) => {
                let ty = self.ty(&self.body.locals[*local].ty);
                let value = self.llvm().load(ty, self.locals[*local]);
                self.set_alive(*local, false); // wartość ma teraz nowego właściciela
                value
            }
            ExprKind::Call {
                function,
                arguments,
            } => return self.call(*function, arguments),
            ExprKind::Unary { op, operand } => {
                let value = self.expr(operand)?;
                self.unary(*op, value, &operand.ty)
            }
            ExprKind::Binary {
                op: BinaryOp::And,
                left,
                right,
            } => return self.short_circuit(true, left, right),
            ExprKind::Binary {
                op: BinaryOp::Or,
                left,
                right,
            } => return self.short_circuit(false, left, right),
            ExprKind::Binary { op, left, right } => {
                let left_value = self.expr(left)?;
                let right_value = self.expr(right)?;
                self.binary(*op, left_value, right_value, &left.ty, &right.ty)
            }
            ExprKind::Cast(value) => {
                let converted = self.expr(value)?;
                self.cast(converted, &value.ty, &expr.ty)
            }

            ExprKind::Variant { .. } => {
                let slot = self.expr_pointer(expr)?;
                self.llvm().load(self.ty(&expr.ty), slot)
            }
            ExprKind::Struct { fields, .. } => {
                let mut result = self.llvm().poison(self.ty(&expr.ty));
                for (index, field) in fields.iter().enumerate() {
                    let value = self.expr(field)?;
                    result = self.llvm().insert_value(result, value, index as u32);
                }
                result
            }
            ExprKind::Field { object, .. } if is_place(object) => {
                let pointer = self.expr_pointer(expr)?;
                self.llvm().load(self.ty(&expr.ty), pointer)
            }
            ExprKind::Field { object, index } => {
                let object = self.expr(object)?;
                self.llvm().extract_value(object, *index as u32)
            }
            ExprKind::Array(elements) => {
                let mut result = self.llvm().poison(self.ty(&expr.ty));
                for (index, element) in elements.iter().enumerate() {
                    let value = self.expr(element)?;
                    result = self.llvm().insert_value(result, value, index as u32);
                }
                result
            }
            ExprKind::ArrayRepeat { value, count } if *count <= ARRAY_REPEAT_UNROLL_LIMIT => {
                let value = self.expr(value)?;
                self.array_repeat(value, *count, &expr.ty)
            }
            ExprKind::ArrayRepeat { .. } => {
                let slot = self.expr_pointer(expr)?;
                self.llvm().load(self.ty(&expr.ty), slot)
            }
            ExprKind::Index { .. } => {
                let element = self.expr_pointer(expr)?;
                self.llvm().load(self.ty(&expr.ty), element)
            }
            ExprKind::List(elements) => return self.list_literal(elements, &expr.ty),
            ExprKind::Temporary(_) => {
                let slot = self.expr_pointer(expr)?;
                self.llvm().load(self.ty(&expr.ty), slot)
            }
            ExprKind::ListLen(list) => {
                let list = self.expr(list)?;
                self.llvm().extract_value(list, LIST_LENGTH)
            }
            ExprKind::ListPush { list, value } => {
                self.list_push(list, value)?;
                self.llvm().unit_value()
            }
            ExprKind::ListPop(list) => return self.list_pop(list, &expr.ty),
            ExprKind::Clone(value) => {
                if !self.module.is_owned(&value.ty) {
                    return self.expr(value);
                }
                let source = self.expr_pointer(value)?;
                let destination = self.temporary(self.ty(&value.ty), "clone");
                self.module.clone_value(&value.ty, destination, source);
                self.llvm().load(self.ty(&expr.ty), destination)
            }
            ExprKind::Some(value) => {
                let optional_type = self.ty(&expr.ty);
                let slot = self.temporary(optional_type, "some");
                let llvm = self.llvm();
                llvm.store(
                    llvm.const_bool(true),
                    llvm.struct_field_pointer(optional_type, slot, OPTIONAL_PRESENT),
                );
                let value_pointer = llvm.struct_field_pointer(optional_type, slot, OPTIONAL_VALUE);
                self.store_expr(value, value_pointer)?;
                self.llvm().load(optional_type, slot)
            }
            ExprKind::None => self.llvm().const_zero(self.ty(&expr.ty)),
            ExprKind::OrElse { value, fallback } => return self.or_else(value, fallback, &expr.ty),
            ExprKind::StrLen(text) => {
                let text = self.expr(text)?;
                self.llvm().extract_value(text, STR_LENGTH)
            }
            ExprKind::StrByte { text, index } => {
                let text = self.expr(text)?;
                let index = self.expr(index)?;
                self.str_byte(text, index)
            }
            ExprKind::StrSlice {
                text,
                start,
                end,
                inclusive,
            } => {
                let text = self.expr(text)?;
                let start = self.expr(start)?;
                let end = self.expr(end)?;
                self.str_slice(text, start, end, *inclusive)
            }

            ExprKind::Block(block) => return self.block(block),
            ExprKind::If {
                condition,
                then_block,
                else_block,
            } => {
                return self.if_expr(condition, then_block, else_block.as_ref(), &expr.ty);
            }
            ExprKind::Match { scrutinees, arms } => {
                return self.match_expr(scrutinees, arms, &expr.ty);
            }
            ExprKind::While { condition, body } => return self.while_loop(condition, body),
            ExprKind::ForRange {
                variable,
                start,
                end,
                inclusive,
                body,
            } => {
                return self.for_range(*variable, start, end, *inclusive, body);
            }
            ExprKind::ForArray {
                variable,
                array,
                body,
            } => return self.for_array(*variable, array, body),
            ExprKind::Break => {
                let current = self.loops.last().expect("`break` poza pętlą");
                let (target, depth, temporaries) = (
                    current.break_to,
                    current.scope_depth,
                    current.temporaries_depth,
                );
                self.drop_temporaries_from(temporaries);
                self.drop_scopes_from(depth);
                self.llvm().branch(target);
                return None;
            }
            ExprKind::Continue => {
                let current = self.loops.last().expect("`continue` poza pętlą");
                let (target, depth, temporaries) = (
                    current.continue_to,
                    current.scope_depth,
                    current.temporaries_depth,
                );
                self.drop_temporaries_from(temporaries);
                self.drop_scopes_from(depth);
                self.llvm().branch(target);
                return None;
            }
            ExprKind::Return(value) => {
                let value = match value {
                    Some(value) => self.expr(value)?,
                    None => self.llvm().unit_value(),
                };
                self.return_success(value);
                return None;
            }
            ExprKind::Fail(error) => {
                let error = self.expr(error)?;
                self.return_error(error);
                return None;
            }
            ExprKind::Try(value) => return self.try_expr(value),
            ExprKind::Catch { value, fallback } => {
                return self.catch_expr(value, fallback, &expr.ty);
            }
            ExprKind::Assign { target, op, value } => {
                self.assign(target, *op, value)?;
                self.llvm().unit_value()
            }
            ExprKind::Assert { condition, message } => {
                let condition = self.expr(condition)?;
                self.assert(condition, message);
                self.llvm().unit_value()
            }
        };
        Some(value)
    }

    // ---------- wywołania ----------

    fn call(&mut self, id: FunctionId, arguments: &[Expr]) -> Option<Value> {
        let program = self.module.program;
        let function = &program.functions[id];

        let mut values = Vec::with_capacity(arguments.len());
        for (index, argument) in arguments.iter().enumerate() {
            // Do parametru `mut` przekazujemy adres miejsca (sema sprawdziła, że to miejsce).
            if function.modes.get(index) == Some(&ParamMode::Mut) {
                values.push(self.expr_pointer(argument)?);
                continue;
            }
            let value = self.expr(argument)?;
            let value = if function.is_extern {
                let is_variadic_extra = index >= function.parameters.len();
                self.c_argument(value, &argument.ty, is_variadic_extra)
            } else {
                value
            };
            values.push(value);
        }

        let callee = self.module.function_value(id);
        let ty = self.module.types.function(self.llvm(), function);
        let result = self.llvm().call(ty, callee, &values);

        let return_type = self.module.types.return_type(self.llvm(), function);
        if self.llvm().is_void(return_type) {
            return Some(self.llvm().unit_value());
        }
        if function.is_extern && function.returns == Type::Str && function.error.is_none() {
            return Some(self.c_string(result));
        }
        Some(result)
    }

    /// Wartość przekazywana do funkcji z C. Dodatkowe argumenty funkcji `...` (np. `printf`)
    /// C rozszerza: `float` do `double`, małe liczby całkowite do `int`.
    fn c_argument(&mut self, value: Value, ty: &Type, is_variadic_extra: bool) -> Value {
        let llvm = self.llvm();
        match ty {
            Type::Str => llvm.extract_value(value, STR_POINTER),
            Type::Float(_) if is_variadic_extra => llvm.float_cast(value, llvm.f64_type()),
            Type::Bool if is_variadic_extra => llvm.zero_extend(value, llvm.int_type(32)),
            Type::Int(int) if is_variadic_extra && int.bits < 32 => {
                llvm.int_cast(value, llvm.int_type(32), int.signed)
            }
            _ => value,
        }
    }

    /// Napis zwrócony z C (`const char*`): długość liczymy funkcją `strlen`.
    fn c_string(&mut self, pointer: Value) -> Value {
        let llvm = self.llvm();
        let strlen_type = llvm.function_type(llvm.int_type(64), &[llvm.pointer_type()], false);
        let strlen = llvm
            .get_function("strlen")
            .unwrap_or_else(|| llvm.add_function("strlen", strlen_type));
        let length = llvm.call(strlen_type, strlen, &[pointer]);
        let text = llvm.poison(self.module.types.str_type(llvm));
        let text = llvm.insert_value(text, pointer, STR_POINTER);
        llvm.insert_value(text, length, STR_LENGTH)
    }

    // ---------- operatory ----------

    fn unary(&mut self, op: UnaryOp, value: Value, ty: &Type) -> Value {
        match (op, ty) {
            (UnaryOp::Negate, Type::Float(_)) => self.llvm().float_neg(value),
            (UnaryOp::Negate, _) => self.llvm().neg(value),
            (UnaryOp::Not | UnaryOp::BitNot, _) => self.llvm().not(value),
        }
    }

    /// `a and b` / `a or b` — prawa strona liczona tylko w razie potrzeby.
    fn short_circuit(&mut self, is_and: bool, left: &Expr, right: &Expr) -> Option<Value> {
        let left = self.expr(left)?;
        let left_block = self.llvm().current_block();
        let right_block = self.new_block(if is_and { "and.right" } else { "or.right" });
        let end_block = self.new_block(if is_and { "and.end" } else { "or.end" });
        if is_and {
            self.llvm().conditional_branch(left, right_block, end_block);
        } else {
            self.llvm().conditional_branch(left, end_block, right_block);
        }

        self.llvm().position_at_end(right_block);
        let right = self.expr(right);
        let right_end = self.llvm().current_block();
        if right.is_some() {
            self.llvm().branch(end_block);
        }

        self.llvm().position_at_end(end_block);
        let mut incoming = vec![(self.llvm().const_bool(!is_and), left_block)];
        if let Some(right) = right {
            incoming.push((right, right_end));
        }
        Some(self.llvm().phi(self.llvm().bool_type(), &incoming))
    }

    /// Operator dwuargumentowy dla gotowych wartości (używany też przez `+=` itp.).
    pub fn binary(
        &mut self,
        op: BinaryOp,
        left: Value,
        right: Value,
        left_ty: &Type,
        right_ty: &Type,
    ) -> Value {
        match left_ty {
            Type::Int(int) => self.int_binary(op, left, right, *int, right_ty),
            Type::Float(_) => self.float_binary(op, left, right, right_ty),
            Type::Str => {
                let equal = self.str_equals(left, right);
                if op == BinaryOp::NotEqual {
                    self.llvm().not(equal)
                } else {
                    equal
                }
            }
            // Struktury, enumy z danymi, listy, tablice i `T?`: pole po polu (`xore.eq.<typ>`).
            Type::Struct(_) | Type::List(_) | Type::Array(..) | Type::Optional(_) => {
                self.compound_equal(op, left, right, left_ty)
            }
            Type::Enum(id) if !self.module.program.enums[*id].is_fieldless() => {
                self.compound_equal(op, left, right, left_ty)
            }
            // Enumy bez danych: porównujemy numery wariantów.
            Type::Enum(_) => {
                let left_tag = self.llvm().extract_value(left, ENUM_TAG);
                let right_tag = self.llvm().extract_value(right, ENUM_TAG);
                self.int_compare(op, left_tag, right_tag, false)
            }
            // bool i char: porównania i operacje bitowe
            _ => match op {
                BinaryOp::BitAnd => self.llvm().and(left, right),
                BinaryOp::BitOr => self.llvm().or(left, right),
                BinaryOp::BitXor => self.llvm().xor(left, right),
                _ => self.int_compare(op, left, right, false),
            },
        }
    }

    /// `==` / `!=` dla złożonych wartości: zapisujemy je do pamięci i wołamy `xore.eq.<typ>`.
    fn compound_equal(&mut self, op: BinaryOp, left: Value, right: Value, ty: &Type) -> Value {
        let llvm_type = self.ty(ty);
        let left_slot = self.temporary(llvm_type, "left");
        let right_slot = self.temporary(llvm_type, "right");
        self.llvm().store(left, left_slot);
        self.llvm().store(right, right_slot);
        let equal = self.module.equal_values(ty, left_slot, right_slot);
        if op == BinaryOp::NotEqual {
            self.llvm().not(equal)
        } else {
            equal
        }
    }

    fn int_binary(
        &mut self,
        op: BinaryOp,
        left: Value,
        right: Value,
        int: IntType,
        right_ty: &Type,
    ) -> Value {
        let llvm = self.llvm();
        match op {
            BinaryOp::Add => llvm.add(left, right),
            BinaryOp::Subtract => llvm.sub(left, right),
            BinaryOp::Multiply => llvm.mul(left, right),
            BinaryOp::Divide | BinaryOp::Remainder => self.checked_division(op, left, right, int),
            BinaryOp::Power => {
                let Type::Int(exponent_type) = right_ty else {
                    unreachable!("wykładnik jest liczbą całkowitą")
                };
                self.int_power(left, right, *exponent_type)
            }
            BinaryOp::BitAnd => llvm.and(left, right),
            BinaryOp::BitOr => llvm.or(left, right),
            BinaryOp::BitXor => llvm.xor(left, right),
            BinaryOp::ShiftLeft | BinaryOp::ShiftRight => {
                // Przesunięcie o więcej bitów niż ma typ liczymy modulo szerokość (bez niezdefiniowanego zachowania).
                let ty = self.llvm().type_of(left);
                let amount = llvm.int_cast(right, ty, false);
                let amount = llvm.and(amount, llvm.const_int(ty, u128::from(int.bits - 1)));
                match op {
                    BinaryOp::ShiftLeft => llvm.shift_left(left, amount),
                    _ if int.signed => llvm.arithmetic_shift_right(left, amount),
                    _ => llvm.logical_shift_right(left, amount),
                }
            }
            _ => self.int_compare(op, left, right, int.signed),
        }
    }

    fn int_compare(&self, op: BinaryOp, left: Value, right: Value, signed: bool) -> Value {
        use IntPredicate::*;
        let predicate = match (op, signed) {
            (BinaryOp::Equal, _) => LLVMIntEQ,
            (BinaryOp::NotEqual, _) => LLVMIntNE,
            (BinaryOp::Less, true) => LLVMIntSLT,
            (BinaryOp::Less, false) => LLVMIntULT,
            (BinaryOp::LessEqual, true) => LLVMIntSLE,
            (BinaryOp::LessEqual, false) => LLVMIntULE,
            (BinaryOp::Greater, true) => LLVMIntSGT,
            (BinaryOp::Greater, false) => LLVMIntUGT,
            (BinaryOp::GreaterEqual, true) => LLVMIntSGE,
            (BinaryOp::GreaterEqual, false) => LLVMIntUGE,
            _ => unreachable!("operator {op:?} nie jest porównaniem"),
        };
        self.llvm().int_compare(predicate, left, right)
    }

    /// Dzielenie z panikami zamiast niezdefiniowanego zachowania: przez zero i `MIN / -1`.
    fn checked_division(&mut self, op: BinaryOp, left: Value, right: Value, int: IntType) -> Value {
        let ty = self.llvm().type_of(left);
        let zero = self.llvm().const_zero(ty);
        let not_zero = self
            .llvm()
            .int_compare(IntPredicate::LLVMIntNE, right, zero);
        self.assert(not_zero, "attempt to divide by zero");

        if int.signed {
            let min = self.llvm().const_int(ty, 1u128 << (int.bits - 1));
            let minus_one = self.llvm().const_all_ones(ty);
            let llvm = self.llvm();
            let is_min = llvm.int_compare(IntPredicate::LLVMIntEQ, left, min);
            let is_minus_one = llvm.int_compare(IntPredicate::LLVMIntEQ, right, minus_one);
            let overflows = llvm.and(is_min, is_minus_one);
            let fits = llvm.not(overflows);
            self.assert(fits, "attempt to divide with overflow");
        }

        let llvm = self.llvm();
        match (op, int.signed) {
            (BinaryOp::Divide, true) => llvm.signed_div(left, right),
            (BinaryOp::Divide, false) => llvm.unsigned_div(left, right),
            (_, true) => llvm.signed_rem(left, right),
            (_, false) => llvm.unsigned_rem(left, right),
        }
    }

    /// `a ** n` dla liczb całkowitych: potęgowanie przez podnoszenie do kwadratu.
    ///
    /// ```text
    /// wynik = 1
    /// while n != 0 { if n & 1 { wynik *= a }; a *= a; n >>= 1 }
    /// ```
    fn int_power(&mut self, base: Value, exponent: Value, exponent_type: IntType) -> Value {
        let ty = self.llvm().type_of(base);
        let i64_type = self.llvm().int_type(64);
        let exponent = self
            .llvm()
            .int_cast(exponent, i64_type, exponent_type.signed);
        if exponent_type.signed {
            let zero = self.llvm().const_i64(0);
            let not_negative = self
                .llvm()
                .int_compare(IntPredicate::LLVMIntSGE, exponent, zero);
            self.assert(not_negative, "negative exponent in integer `**`");
        }

        let result_slot = self.temporary(ty, "pow.result");
        let base_slot = self.temporary(ty, "pow.base");
        let exponent_slot = self.temporary(i64_type, "pow.exponent");
        let llvm = self.llvm();
        llvm.store(llvm.const_int(ty, 1), result_slot);
        llvm.store(base, base_slot);
        llvm.store(exponent, exponent_slot);

        let check_block = self.new_block("pow.check");
        let step_block = self.new_block("pow.step");
        let multiply_block = self.new_block("pow.multiply");
        let square_block = self.new_block("pow.square");
        let end_block = self.new_block("pow.end");
        let llvm = self.llvm();
        llvm.branch(check_block);

        llvm.position_at_end(check_block);
        let n = llvm.load(i64_type, exponent_slot);
        let more = llvm.int_compare(IntPredicate::LLVMIntNE, n, llvm.const_i64(0));
        llvm.conditional_branch(more, step_block, end_block);

        llvm.position_at_end(step_block);
        let odd = llvm.and(n, llvm.const_i64(1));
        let is_odd = llvm.int_compare(IntPredicate::LLVMIntNE, odd, llvm.const_i64(0));
        llvm.conditional_branch(is_odd, multiply_block, square_block);

        llvm.position_at_end(multiply_block);
        let result = llvm.load(ty, result_slot);
        let a = llvm.load(ty, base_slot);
        llvm.store(llvm.mul(result, a), result_slot);
        llvm.branch(square_block);

        llvm.position_at_end(square_block);
        let a = llvm.load(ty, base_slot);
        llvm.store(llvm.mul(a, a), base_slot);
        let n = llvm.load(i64_type, exponent_slot);
        llvm.store(
            llvm.logical_shift_right(n, llvm.const_i64(1)),
            exponent_slot,
        );
        llvm.branch(check_block);

        llvm.position_at_end(end_block);
        llvm.load(ty, result_slot)
    }

    fn float_binary(&mut self, op: BinaryOp, left: Value, right: Value, right_ty: &Type) -> Value {
        use FloatPredicate::*;
        let llvm = self.llvm();
        let compare = |predicate| llvm.float_compare(predicate, left, right);
        match op {
            BinaryOp::Add => llvm.float_add(left, right),
            BinaryOp::Subtract => llvm.float_sub(left, right),
            BinaryOp::Multiply => llvm.float_mul(left, right),
            BinaryOp::Divide => llvm.float_div(left, right),
            BinaryOp::Remainder => llvm.float_rem(left, right),
            BinaryOp::Power => {
                // `x ** n` z całkowitym `n`: wbudowane `llvm.powi`.
                let Type::Int(exponent_type) = right_ty else {
                    unreachable!("wykładnik jest liczbą całkowitą")
                };
                let i32_type = llvm.int_type(32);
                let exponent = llvm.int_cast(right, i32_type, exponent_type.signed);
                llvm.call_intrinsic(
                    "llvm.powi",
                    &[llvm.type_of(left), i32_type],
                    &[left, exponent],
                )
            }
            BinaryOp::Equal => compare(LLVMRealOEQ),
            BinaryOp::NotEqual => compare(LLVMRealUNE),
            BinaryOp::Less => compare(LLVMRealOLT),
            BinaryOp::LessEqual => compare(LLVMRealOLE),
            BinaryOp::Greater => compare(LLVMRealOGT),
            BinaryOp::GreaterEqual => compare(LLVMRealOGE),
            _ => unreachable!("operator {op:?} nie działa na liczbach zmiennoprzecinkowych"),
        }
    }

    // ---------- napisy ----------

    /// `napis[i]` — bajt pod indeksem, ze sprawdzeniem zakresu.
    fn str_byte(&mut self, text: Value, index: Value) -> Value {
        let index = self.index_to_i64(index);
        let length = self.llvm().extract_value(text, STR_LENGTH);
        let in_bounds = self
            .llvm()
            .int_compare(IntPredicate::LLVMIntULT, index, length);
        self.assert(in_bounds, "string index out of bounds");
        let llvm = self.llvm();
        let bytes = llvm.extract_value(text, STR_POINTER);
        let pointer = llvm.byte_offset(bytes, index);
        llvm.load(llvm.int_type(8), pointer)
    }

    /// `napis[start..end]` — nowy napis wskazujący na te same bajty.
    fn str_slice(&mut self, text: Value, start: Value, end: Value, inclusive: bool) -> Value {
        let start = self.index_to_i64(start);
        let mut end = self.index_to_i64(end);
        if inclusive {
            end = self.llvm().add(end, self.llvm().const_i64(1));
        }
        let length = self.llvm().extract_value(text, STR_LENGTH);
        let llvm = self.llvm();
        let ordered = llvm.int_compare(IntPredicate::LLVMIntULE, start, end);
        let inside = llvm.int_compare(IntPredicate::LLVMIntULE, end, length);
        let valid = llvm.and(ordered, inside);
        self.assert(valid, "string slice out of bounds");

        let llvm = self.llvm();
        let bytes = llvm.extract_value(text, STR_POINTER);
        let pointer = llvm.byte_offset(bytes, start);
        let slice = llvm.poison(self.module.types.str_type(llvm));
        let slice = llvm.insert_value(slice, pointer, STR_POINTER);
        llvm.insert_value(slice, llvm.sub(end, start), STR_LENGTH)
    }

    /// Równość napisów: ta sama długość i te same bajty (`memcmp`).
    pub fn str_equals(&mut self, left: Value, right: Value) -> Value {
        let llvm = self.llvm();
        let left_length = llvm.extract_value(left, STR_LENGTH);
        let right_length = llvm.extract_value(right, STR_LENGTH);
        let same_length = llvm.int_compare(IntPredicate::LLVMIntEQ, left_length, right_length);
        let start_block = llvm.current_block();
        let compare_block = self.new_block("str.compare");
        let end_block = self.new_block("str.end");
        let llvm = self.llvm();
        llvm.conditional_branch(same_length, compare_block, end_block);

        llvm.position_at_end(compare_block);
        let pointer = llvm.pointer_type();
        let memcmp_type = llvm.function_type(
            llvm.int_type(32),
            &[pointer, pointer, llvm.int_type(64)],
            false,
        );
        let memcmp = llvm
            .get_function("memcmp")
            .unwrap_or_else(|| llvm.add_function("memcmp", memcmp_type));
        let left_bytes = llvm.extract_value(left, STR_POINTER);
        let right_bytes = llvm.extract_value(right, STR_POINTER);
        let difference = llvm.call(memcmp_type, memcmp, &[left_bytes, right_bytes, left_length]);
        let same_bytes = llvm.int_compare(
            IntPredicate::LLVMIntEQ,
            difference,
            llvm.const_int(llvm.int_type(32), 0),
        );
        llvm.branch(end_block);

        llvm.position_at_end(end_block);
        llvm.phi(
            llvm.bool_type(),
            &[
                (llvm.const_bool(false), start_block),
                (same_bytes, compare_block),
            ],
        )
    }

    // ---------- `as` ----------

    fn cast(&mut self, value: Value, from: &Type, to: &Type) -> Value {
        let target = self.ty(to);
        let llvm = self.llvm();
        match (from, to) {
            _ if from == to => value,
            (Type::Int(from), Type::Int(_)) => llvm.int_cast(value, target, from.signed),
            (Type::Int(from), Type::Float(_)) if from.signed => llvm.signed_to_float(value, target),
            (Type::Int(_), Type::Float(_)) => llvm.unsigned_to_float(value, target),
            (Type::Float(_), Type::Float(_)) => llvm.float_cast(value, target),
            // Liczby spoza zakresu są przycinane do min/max, NaN daje 0 (bez niezdefiniowanego zachowania).
            (Type::Float(_), Type::Int(int)) => {
                let name = if int.signed {
                    "llvm.fptosi.sat"
                } else {
                    "llvm.fptoui.sat"
                };
                llvm.call_intrinsic(name, &[target, llvm.type_of(value)], &[value])
            }
            (Type::Bool, _) => llvm.zero_extend(value, target),
            (Type::Char, Type::Int(_)) | (Type::Int(_), Type::Char) => {
                llvm.int_cast(value, target, false)
            }
            _ => unreachable!("niedozwolona konwersja {from:?} -> {to:?}"),
        }
    }

    // ---------- tablice i miejsca w pamięci ----------

    fn array_repeat(&mut self, value: Value, count: u64, ty: &Type) -> Value {
        let array_type = self.ty(ty);
        let mut result = self.llvm().poison(array_type);
        for index in 0..count {
            result = self.llvm().insert_value(result, value, index as u32);
        }
        result
    }

    /// Pętla `for index in 0..count` (licznik `i64`) z ciałem generowanym przez `body`.
    pub fn count_loop(
        &mut self,
        count: u64,
        name: &str,
        mut body: impl FnMut(&mut Self, Value) -> Option<()>,
    ) {
        let i64_type = self.llvm().int_type(64);
        let counter = self.temporary(i64_type, &format!("{name}.index"));
        self.llvm().store(self.llvm().const_i64(0), counter);

        let check_block = self.new_block(&format!("{name}.check"));
        let body_block = self.new_block(&format!("{name}.body"));
        let next_block = self.new_block(&format!("{name}.next"));
        let end_block = self.new_block(&format!("{name}.end"));
        self.llvm().branch(check_block);

        self.llvm().position_at_end(check_block);
        let index = self.llvm().load(i64_type, counter);
        let more = self.llvm().int_compare(
            IntPredicate::LLVMIntULT,
            index,
            self.llvm().const_i64(count as i64),
        );
        self.llvm().conditional_branch(more, body_block, end_block);

        self.llvm().position_at_end(body_block);
        let (scope_depth, temporaries_depth) = (self.scope_depth(), self.temporaries_depth());
        self.loops.push(crate::function::Loop {
            continue_to: next_block,
            break_to: end_block,
            scope_depth,
            temporaries_depth,
        });
        let finished = body(self, index);
        self.loops.pop();
        if finished.is_some() {
            self.llvm().branch(next_block);
        }

        self.llvm().position_at_end(next_block);
        let index = self.llvm().load(i64_type, counter);
        let next = self.llvm().add(index, self.llvm().const_i64(1));
        self.llvm().store(next, counter);
        self.llvm().branch(check_block);

        self.llvm().position_at_end(end_block);
    }

    /// Adres elementu tablicy albo listy (`array` to adres tablicy/listy), ze sprawdzeniem zakresu.
    pub fn element_pointer(&mut self, array_ty: &Type, array: Value, index: Value) -> Value {
        if let Type::List(element) = array_ty {
            let index = self.index_to_i64(index);
            let list_type = self.module.types.list_type(self.llvm());
            let element_type = self.ty(element);
            let llvm = self.llvm();
            let length = llvm.load(
                llvm.int_type(64),
                llvm.struct_field_pointer(list_type, array, LIST_LENGTH),
            );
            let in_bounds = llvm.int_compare(IntPredicate::LLVMIntULT, index, length);
            self.assert(in_bounds, "list index out of bounds");
            let llvm = self.llvm();
            let data = llvm.load(
                llvm.pointer_type(),
                llvm.struct_field_pointer(list_type, array, LIST_DATA),
            );
            return llvm.array_element_pointer_raw(element_type, data, index);
        }
        let Type::Array(_, length) = array_ty else {
            unreachable!("indeksowanie tylko tablic i list")
        };
        let index = self.index_to_i64(index);
        let length = self.llvm().const_i64(*length as i64);
        // Porównanie bez znaku łapie też indeksy ujemne (stają się bardzo duże).
        let in_bounds = self
            .llvm()
            .int_compare(IntPredicate::LLVMIntULT, index, length);
        self.assert(in_bounds, "index out of bounds");
        self.llvm()
            .array_element_pointer(self.ty(array_ty), array, index)
    }

    /// Indeks dowolnego typu całkowitego jako `i64`. Węższe typy rozszerzamy znakiem,
    /// więc `-1 as i32` staje się ogromną liczbą bez znaku i nie przejdzie sprawdzenia zakresu.
    pub fn index_to_i64(&self, index: Value) -> Value {
        let llvm = self.llvm();
        let width = llvm.int_width(llvm.type_of(index));
        llvm.int_cast(index, llvm.int_type(64), width < 64)
    }

    /// Adres wartości wyrażenia. Zmienne, ich pola i elementy (`a`, `p.x`, `grid[i][j]`) mają adres
    /// od razu — bez kopiowania całej tablicy czy struktury. Inne wartości trafiają do zmiennej tymczasowej.
    pub fn expr_pointer(&mut self, expr: &Expr) -> Option<Value> {
        match &expr.kind {
            ExprKind::Local(local) => Some(self.locals[*local]),
            ExprKind::Move(local) => {
                self.set_alive(*local, false);
                Some(self.locals[*local])
            }
            ExprKind::Temporary(value) => {
                let slot = self.owned_temporary(&value.ty);
                self.store_expr(value, slot)?;
                Some(slot)
            }
            ExprKind::Field { object, index } if is_place(object) => {
                let base = self.expr_pointer(object)?;
                Some(
                    self.llvm()
                        .struct_field_pointer(self.ty(&object.ty), base, *index as u32),
                )
            }
            ExprKind::Index { array, index } => {
                let base = self.expr_pointer(array)?;
                let index = self.expr(index)?;
                Some(self.element_pointer(&array.ty, base, index))
            }
            _ => {
                let slot = self.temporary(self.ty(&expr.ty), "tmp");
                self.store_expr(expr, slot)?;
                Some(slot)
            }
        }
    }

    /// Zapisuje wartość wyrażenia pod adres `destination`.
    ///
    /// Tablice i struktury budujemy wprost w pamięci docelowej: LLVM bardzo źle radzi sobie
    /// z dużymi wartościami "w całości" (np. `[false; 2000000]` jako jedna wartość
    /// to dwa miliony osobnych instrukcji). Zera wypełniamy `memset`, kopie robimy `memmove`.
    pub fn store_expr(&mut self, expr: &Expr, destination: Value) -> Option<()> {
        if !is_aggregate(&expr.ty) {
            let value = self.expr(expr)?;
            self.llvm().store(value, destination);
            return Some(());
        }
        let ty = self.ty(&expr.ty);
        if is_zero(expr) {
            self.llvm()
                .zero_memory(destination, self.llvm().size_of(ty));
            return Some(());
        }
        match &expr.kind {
            ExprKind::Array(elements) => {
                for (index, element) in elements.iter().enumerate() {
                    let index = self.llvm().const_i64(index as i64);
                    let pointer = self.llvm().array_element_pointer(ty, destination, index);
                    self.store_expr(element, pointer)?;
                }
            }
            ExprKind::Struct { fields, .. } => {
                for (index, field) in fields.iter().enumerate() {
                    let pointer = self
                        .llvm()
                        .struct_field_pointer(ty, destination, index as u32);
                    self.store_expr(field, pointer)?;
                }
            }
            ExprKind::ArrayRepeat { value, count } => {
                self.fill_array(value, *count, ty, destination)?
            }
            ExprKind::Variant {
                id,
                variant,
                fields,
            } => {
                let variant_type = self.module.types.enum_layout(*id).variants[*variant];
                let llvm = self.llvm();
                let tag = llvm.const_int(llvm.int_type(32), *variant as u128);
                llvm.store(tag, llvm.struct_field_pointer(ty, destination, ENUM_TAG));
                let payload = llvm.struct_field_pointer(ty, destination, ENUM_PAYLOAD);
                for (index, field) in fields.iter().enumerate() {
                    let pointer =
                        self.llvm()
                            .struct_field_pointer(variant_type, payload, index as u32);
                    self.store_expr(field, pointer)?;
                }
            }
            _ if is_place(expr) => {
                let source = self.expr_pointer(expr)?;
                self.llvm()
                    .copy_memory(destination, source, self.llvm().size_of(ty));
            }
            _ => {
                let value = self.expr(expr)?;
                self.llvm().store(value, destination);
            }
        }
        Some(())
    }

    /// `[wartość; count]` w pamięci: wartość liczymy raz (do pierwszego elementu), potem kopiujemy.
    fn fill_array(
        &mut self,
        value: &Expr,
        count: u64,
        array_type: crate::llvm::Type,
        destination: Value,
    ) -> Option<()> {
        if count == 0 {
            return Some(());
        }
        let first =
            self.llvm()
                .array_element_pointer(array_type, destination, self.llvm().const_i64(0));
        self.store_expr(value, first)?;
        let element_type = self.ty(&value.ty);
        let scalar = !is_aggregate(&value.ty);
        let element = if scalar {
            Some(self.llvm().load(element_type, first))
        } else {
            None
        };

        self.count_loop(count - 1, "fill", |generator, index| {
            let llvm = generator.llvm();
            let position = llvm.add(index, llvm.const_i64(1));
            let pointer = llvm.array_element_pointer(array_type, destination, position);
            match element {
                Some(element) => llvm.store(element, pointer),
                None => llvm.copy_memory(pointer, first, llvm.size_of(element_type)),
            }
            Some(())
        });
        Some(())
    }

    pub fn place_pointer(&mut self, place: &Place) -> Option<Value> {
        match &place.kind {
            PlaceKind::Local(local) => Some(self.locals[*local]),
            PlaceKind::Field { base, index } => {
                let pointer = self.place_pointer(base)?;
                Some(
                    self.llvm()
                        .struct_field_pointer(self.ty(&base.ty), pointer, *index as u32),
                )
            }
            PlaceKind::Index { base, index } => {
                let pointer = self.place_pointer(base)?;
                let index_value = self.expr(index)?;
                Some(self.element_pointer(&base.ty, pointer, index_value))
            }
        }
    }

    /// `miejsce = wartość` albo `miejsce += wartość`.
    fn assign(&mut self, target: &Place, op: Option<BinaryOp>, value: &Expr) -> Option<()> {
        if self.module.is_owned(&target.ty) {
            return self.assign_owned(target, value);
        }
        if op.is_none() && is_aggregate(&target.ty) {
            // Najpierw cała nowa wartość, potem kopia: `a = [a[1], a[0]]` czyta stare `a`.
            let size = self.llvm().size_of(self.ty(&target.ty));
            let new_value = if is_place(value) || is_zero(value) {
                None
            } else {
                let slot = self.temporary(self.ty(&value.ty), "new");
                self.store_expr(value, slot)?;
                Some(slot)
            };
            let pointer = self.place_pointer(target)?;
            match new_value {
                Some(slot) => self.llvm().copy_memory(pointer, slot, size),
                None => self.store_expr(value, pointer)?,
            }
            return Some(());
        }
        let new_value = self.expr(value)?;
        let pointer = self.place_pointer(target)?;
        let stored = match op {
            Some(op) => {
                let old = self.llvm().load(self.ty(&target.ty), pointer);
                self.binary(op, old, new_value, &target.ty, &value.ty)
            }
            None => new_value,
        };
        self.llvm().store(stored, pointer);
        Some(())
    }
}

impl FunctionGen<'_, '_> {
    /// Przypisanie wartości z listami: nowa wartość powstaje najpierw (może używać starej,
    /// np. `wynik = Expr { lewa: [wynik] }`), potem stara jest zwalniana, a nowa wpisywana.
    fn assign_owned(&mut self, target: &Place, value: &Expr) -> Option<()> {
        let ty = self.ty(&target.ty);
        let new_value = self.temporary(ty, "new");
        self.store_expr(value, new_value)?;
        let pointer = self.place_pointer(target)?;
        match target.kind {
            PlaceKind::Local(local) if self.has_drop_flag(local) => self.drop_old_value(local),
            _ => self.module.drop_value(&target.ty, pointer),
        }
        self.llvm()
            .copy_memory(pointer, new_value, self.llvm().size_of(ty));
        if let PlaceKind::Local(local) = target.kind {
            self.set_alive(local, true);
        }
        Some(())
    }

    // ---------- napisy f"..." ----------

    /// Skleja kawałki w nowy napis: suma długości, `malloc`, kopie bajtów, zero na końcu
    /// (żeby napis działał też w funkcjach z C).
    fn format(&mut self, pieces: &[Expr]) -> Option<Value> {
        let mut texts = Vec::with_capacity(pieces.len());
        for piece in pieces {
            texts.push(self.expr(piece)?);
        }
        let llvm = self.llvm();
        let mut length = llvm.const_i64(0);
        for &text in &texts {
            length = llvm.add(length, llvm.extract_value(text, STR_LENGTH));
        }
        let size = llvm.add(length, llvm.const_i64(1));
        let buffer = self.module.allocate(size);
        let llvm = self.llvm();
        let mut offset = llvm.const_i64(0);
        for &text in &texts {
            let piece_length = llvm.extract_value(text, STR_LENGTH);
            let destination = llvm.byte_offset(buffer, offset);
            llvm.copy_memory(
                destination,
                llvm.extract_value(text, STR_POINTER),
                piece_length,
            );
            offset = llvm.add(offset, piece_length);
        }
        llvm.store(
            llvm.const_int(llvm.int_type(8), 0),
            llvm.byte_offset(buffer, length),
        );
        let result = llvm.poison(self.module.types.str_type(llvm));
        let result = llvm.insert_value(result, buffer, STR_POINTER);
        Some(llvm.insert_value(result, length, STR_LENGTH))
    }

    // ---------- listy ----------

    /// `[a, b, c]` jako lista: elementy w nowej pamięci z `malloc`.
    fn list_literal(&mut self, elements: &[Expr], ty: &Type) -> Option<Value> {
        let Type::List(element) = ty else {
            unreachable!("literał listy ma typ listy")
        };
        let element_type = self.ty(element);
        let llvm = self.llvm();
        let count = llvm.const_i64(elements.len() as i64);
        let data = if elements.is_empty() {
            llvm.const_zero(llvm.pointer_type())
        } else {
            let size = llvm.mul(count, llvm.size_of(element_type));
            self.module.allocate(size)
        };
        for (index, value) in elements.iter().enumerate() {
            let pointer = self.llvm().array_element_pointer_raw(
                element_type,
                data,
                self.llvm().const_i64(index as i64),
            );
            self.store_expr(value, pointer)?;
        }
        let llvm = self.llvm();
        let list = llvm.poison(self.module.types.list_type(llvm));
        let list = llvm.insert_value(list, data, LIST_DATA);
        let list = llvm.insert_value(list, count, LIST_LENGTH);
        Some(llvm.insert_value(list, count, LIST_CAPACITY))
    }

    /// `lista.push(x)`: gdy brakuje miejsca, pamięć rośnie dwa razy (co najmniej do 4 elementów).
    fn list_push(&mut self, list: &Expr, value: &Expr) -> Option<()> {
        let Type::List(element) = &list.ty else {
            unreachable!("push na liście")
        };
        let element_type = self.ty(element);
        // Wartość najpierw: może czytać tę samą listę (`l.push(l[0])`).
        let new_element = self.temporary(element_type, "push.value");
        self.store_expr(value, new_element)?;
        let list_pointer = self.expr_pointer(list)?;

        let list_type = self.module.types.list_type(self.llvm());
        let llvm = self.llvm();
        let i64_type = llvm.int_type(64);
        let length_pointer = llvm.struct_field_pointer(list_type, list_pointer, LIST_LENGTH);
        let capacity_pointer = llvm.struct_field_pointer(list_type, list_pointer, LIST_CAPACITY);
        let data_pointer = llvm.struct_field_pointer(list_type, list_pointer, LIST_DATA);
        let length = llvm.load(i64_type, length_pointer);
        let capacity = llvm.load(i64_type, capacity_pointer);
        let full = llvm.int_compare(IntPredicate::LLVMIntEQ, length, capacity);
        let grow_block = self.new_block("push.grow");
        let store_block = self.new_block("push.store");
        self.llvm()
            .conditional_branch(full, grow_block, store_block);

        self.llvm().position_at_end(grow_block);
        let llvm = self.llvm();
        let doubled = llvm.mul(capacity, llvm.const_i64(2));
        let small = llvm.int_compare(IntPredicate::LLVMIntULT, doubled, llvm.const_i64(4));
        let new_capacity = llvm.select(small, llvm.const_i64(4), doubled);
        let bytes = llvm.mul(new_capacity, llvm.size_of(element_type));
        let old_data = llvm.load(llvm.pointer_type(), data_pointer);
        let (realloc, realloc_type) = self.module.c_function(
            "realloc",
            llvm.pointer_type(),
            &[llvm.pointer_type(), i64_type],
        );
        let llvm = self.llvm();
        let new_data = llvm.call(realloc_type, realloc, &[old_data, bytes]);
        llvm.store(new_data, data_pointer);
        llvm.store(new_capacity, capacity_pointer);
        llvm.branch(store_block);

        self.llvm().position_at_end(store_block);
        let llvm = self.llvm();
        let data = llvm.load(llvm.pointer_type(), data_pointer);
        let slot = llvm.array_element_pointer_raw(element_type, data, length);
        llvm.copy_memory(slot, new_element, llvm.size_of(element_type));
        llvm.store(llvm.add(length, llvm.const_i64(1)), length_pointer);
        Some(())
    }

    /// `lista.pop()`: ostatni element (przeniesiony z listy) albo `none`.
    fn list_pop(&mut self, list: &Expr, ty: &Type) -> Option<Value> {
        let Type::List(element) = &list.ty else {
            unreachable!("pop na liście")
        };
        let element_type = self.ty(element);
        let optional_type = self.ty(ty);
        let list_pointer = self.expr_pointer(list)?;
        let list_type = self.module.types.list_type(self.llvm());
        let llvm = self.llvm();
        let i64_type = llvm.int_type(64);
        let length_pointer = llvm.struct_field_pointer(list_type, list_pointer, LIST_LENGTH);
        let length = llvm.load(i64_type, length_pointer);
        let empty = llvm.int_compare(IntPredicate::LLVMIntEQ, length, llvm.const_i64(0));
        let empty_block = llvm.current_block();
        let take_block = self.new_block("pop.take");
        let end_block = self.new_block("pop.end");
        self.llvm().conditional_branch(empty, end_block, take_block);

        self.llvm().position_at_end(take_block);
        let llvm = self.llvm();
        let last = llvm.sub(length, llvm.const_i64(1));
        llvm.store(last, length_pointer);
        let data = llvm.load(
            llvm.pointer_type(),
            llvm.struct_field_pointer(list_type, list_pointer, LIST_DATA),
        );
        let value = llvm.load(
            element_type,
            llvm.array_element_pointer_raw(element_type, data, last),
        );
        let some = llvm.insert_value(
            llvm.const_zero(optional_type),
            llvm.const_bool(true),
            OPTIONAL_PRESENT,
        );
        let some = llvm.insert_value(some, value, OPTIONAL_VALUE);
        llvm.branch(end_block);

        self.llvm().position_at_end(end_block);
        let llvm = self.llvm();
        Some(llvm.phi(
            optional_type,
            &[
                (llvm.const_zero(optional_type), empty_block),
                (some, take_block),
            ],
        ))
    }
}

/// Wyrażenie wskazujące miejsce w pamięci: zmienna, jej pole albo element.
fn is_place(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Local(_) | ExprKind::Move(_) | ExprKind::Temporary(_) => true,
        ExprKind::Field { object, .. } | ExprKind::Index { array: object, .. } => is_place(object),
        _ => false,
    }
}

fn is_aggregate(ty: &Type) -> bool {
    matches!(ty, Type::Array(..) | Type::Struct(_) | Type::Enum(_))
}

/// Stała złożona z samych zer (`[0.0; 200]`, `[[false; 8]; 8]`, `Point { x: 0, y: 0 }`).
fn is_zero(expr: &Expr) -> bool {
    match &expr.kind {
        ExprKind::Int(value) => *value == 0,
        ExprKind::Float(value) => value.to_bits() == 0,
        ExprKind::Bool(value) => !value,
        ExprKind::Char(value) => *value == '\0',
        ExprKind::Unit => true,
        ExprKind::ArrayRepeat { value, .. } => is_zero(value),
        ExprKind::Array(elements)
        | ExprKind::Struct {
            fields: elements, ..
        } => elements.iter().all(is_zero),
        _ => false,
    }
}
