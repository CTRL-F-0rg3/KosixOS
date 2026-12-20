//! Cienka warstwa nad C API LLVM (llvm-sys).
//!
//! Zbiera wszystkie wywołania `unsafe` w jednym miejscu, żeby reszta generatora
//! kodu czytała się jak zwykły Rust: `llvm.add(a, b)`, `llvm.branch(block)`...
//! Instrukcje są bez nazw (LLVM nada im numery `%1`, `%2`), poza zmiennymi lokalnymi.

use std::ffi::{CStr, CString};

use llvm_sys::core::*;
use llvm_sys::prelude::*;
use llvm_sys::{LLVMIntPredicate, LLVMLinkage, LLVMRealPredicate, LLVMTypeKind};

pub type Value = LLVMValueRef;
pub type Type = LLVMTypeRef;
pub type Block = LLVMBasicBlockRef;

pub use llvm_sys::LLVMIntPredicate as IntPredicate;
pub use llvm_sys::LLVMRealPredicate as FloatPredicate;

/// Pusty napis — nazwa dla instrukcji bez nazwy.
const NO_NAME: &CStr = c"";

fn cstring(text: &str) -> CString {
    CString::new(text.replace('\0', "")).expect("bez znaków NUL")
}

/// Kontekst LLVM — wspólny dla wszystkich modułów jednej kompilacji
/// (moduły można łączyć tylko w obrębie jednego kontekstu).
pub struct Context {
    pub raw: LLVMContextRef,
}

impl Context {
    pub fn new() -> Self {
        Context {
            raw: unsafe { LLVMContextCreate() },
        }
    }
}

impl Default for Context {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        unsafe { LLVMContextDispose(self.raw) }
    }
}

/// Moduł LLVM razem z builderem instrukcji.
pub struct Llvm {
    pub context: LLVMContextRef,
    pub module: LLVMModuleRef,
    builder: LLVMBuilderRef,
}

impl Llvm {
    pub fn new(context: &Context, module_name: &str) -> Self {
        unsafe {
            let name = cstring(module_name);
            let module = LLVMModuleCreateWithNameInContext(name.as_ptr(), context.raw);
            Self::from_module(context, module)
        }
    }

    /// Opakowuje istniejący moduł (np. wczytany z pliku `.xrb`).
    pub fn from_module(context: &Context, module: LLVMModuleRef) -> Self {
        let builder = unsafe { LLVMCreateBuilderInContext(context.raw) };
        Llvm {
            context: context.raw,
            module,
            builder,
        }
    }

    /// Oddaje moduł (np. do połączenia z innym); po tym `Llvm` już go nie zwalnia.
    pub fn take_module(&mut self) -> LLVMModuleRef {
        std::mem::replace(&mut self.module, std::ptr::null_mut())
    }

    /// Tekstowa postać modułu (`.ll`).
    pub fn to_ir_text(&self) -> String {
        unsafe {
            let text = LLVMPrintModuleToString(self.module);
            let result = CStr::from_ptr(text).to_string_lossy().into_owned();
            LLVMDisposeMessage(text);
            result
        }
    }

    /// Sprawdza poprawność modułu; przy błędzie zwraca opis od LLVM.
    pub fn verify(&self) -> Result<(), String> {
        use llvm_sys::analysis::{LLVMVerifierFailureAction, LLVMVerifyModule};
        unsafe {
            let mut message = std::ptr::null_mut();
            let failed = LLVMVerifyModule(
                self.module,
                LLVMVerifierFailureAction::LLVMReturnStatusAction,
                &mut message,
            );
            let text = if message.is_null() {
                String::new()
            } else {
                CStr::from_ptr(message).to_string_lossy().into_owned()
            };
            if !message.is_null() {
                LLVMDisposeMessage(message);
            }
            if failed != 0 { Err(text) } else { Ok(()) }
        }
    }

    pub fn set_target(&self, triple: &str, data_layout: &str) {
        let triple = cstring(triple);
        let data_layout = cstring(data_layout);
        unsafe {
            LLVMSetTarget(self.module, triple.as_ptr());
            LLVMSetDataLayout(self.module, data_layout.as_ptr());
        }
    }

    /// Asembler na poziomie modułu (np. punkt wejścia `_start`).
    pub fn set_module_asm(&self, code: &str) {
        unsafe { LLVMSetModuleInlineAsm2(self.module, code.as_ptr().cast(), code.len()) }
    }

    /// Wszystkie funkcje modułu.
    pub fn functions(&self) -> Vec<Value> {
        let mut functions = Vec::new();
        unsafe {
            let mut function = LLVMGetFirstFunction(self.module);
            while !function.is_null() {
                functions.push(function);
                function = LLVMGetNextFunction(function);
            }
        }
        functions
    }

    pub fn value_name(&self, value: Value) -> String {
        unsafe {
            let mut length = 0;
            let name = LLVMGetValueName2(value, &mut length);
            let bytes = std::slice::from_raw_parts(name.cast::<u8>(), length);
            String::from_utf8_lossy(bytes).into_owned()
        }
    }

    pub fn is_declaration(&self, function: Value) -> bool {
        unsafe { LLVMIsDeclaration(function) != 0 }
    }

    // ---------- typy ----------

    pub fn int_type(&self, bits: u32) -> Type {
        unsafe { LLVMIntTypeInContext(self.context, bits) }
    }

    pub fn bool_type(&self) -> Type {
        self.int_type(1)
    }

    pub fn f32_type(&self) -> Type {
        unsafe { LLVMFloatTypeInContext(self.context) }
    }

    pub fn f64_type(&self) -> Type {
        unsafe { LLVMDoubleTypeInContext(self.context) }
    }

    pub fn pointer_type(&self) -> Type {
        unsafe { LLVMPointerTypeInContext(self.context, 0) }
    }

    pub fn void_type(&self) -> Type {
        unsafe { LLVMVoidTypeInContext(self.context) }
    }

    /// Struktura bez nazwy, np. `{ ptr, i64 }`.
    pub fn struct_type(&self, fields: &[Type]) -> Type {
        let mut fields = fields.to_vec();
        unsafe {
            LLVMStructTypeInContext(self.context, fields.as_mut_ptr(), fields.len() as u32, 0)
        }
    }

    /// Struktura z nazwą (np. `app.Point`); pola ustawia `set_struct_body`.
    pub fn named_struct_type(&self, name: &str) -> Type {
        let name = cstring(name);
        unsafe { LLVMStructCreateNamed(self.context, name.as_ptr()) }
    }

    pub fn set_struct_body(&self, ty: Type, fields: &[Type]) {
        let mut fields = fields.to_vec();
        unsafe { LLVMStructSetBody(ty, fields.as_mut_ptr(), fields.len() as u32, 0) }
    }

    pub fn array_type(&self, element: Type, length: u64) -> Type {
        unsafe { LLVMArrayType2(element, length) }
    }

    pub fn function_type(&self, returns: Type, parameters: &[Type], variadic: bool) -> Type {
        let mut parameters = parameters.to_vec();
        unsafe {
            LLVMFunctionType(
                returns,
                parameters.as_mut_ptr(),
                parameters.len() as u32,
                i32::from(variadic),
            )
        }
    }

    pub fn type_of(&self, value: Value) -> Type {
        unsafe { LLVMTypeOf(value) }
    }

    pub fn is_void(&self, ty: Type) -> bool {
        unsafe { LLVMGetTypeKind(ty) == LLVMTypeKind::LLVMVoidTypeKind }
    }

    pub fn int_width(&self, ty: Type) -> u32 {
        unsafe { LLVMGetIntTypeWidth(ty) }
    }

    // ---------- stałe ----------

    /// Liczba całkowita dowolnej szerokości (do 128 bitów).
    pub fn const_int(&self, ty: Type, value: u128) -> Value {
        let words = [value as u64, (value >> 64) as u64];
        unsafe { LLVMConstIntOfArbitraryPrecision(ty, 2, words.as_ptr()) }
    }

    pub fn const_i64(&self, value: i64) -> Value {
        self.const_int(self.int_type(64), value as u64 as u128)
    }

    pub fn const_bool(&self, value: bool) -> Value {
        self.const_int(self.bool_type(), u128::from(value))
    }

    pub fn const_float(&self, ty: Type, value: f64) -> Value {
        unsafe { LLVMConstReal(ty, value) }
    }

    pub fn const_zero(&self, ty: Type) -> Value {
        unsafe { LLVMConstNull(ty) }
    }

    pub fn const_all_ones(&self, ty: Type) -> Value {
        unsafe { LLVMConstAllOnes(ty) }
    }

    pub fn poison(&self, ty: Type) -> Value {
        unsafe { LLVMGetPoison(ty) }
    }

    /// Stała struktura bez nazwy, np. `{ ptr @napis, i64 5 }`.
    pub fn unit_type(&self) -> Type {
        self.struct_type(&[])
    }

    pub fn unit_value(&self) -> Value {
        self.const_struct(&[])
    }

    pub fn const_struct(&self, values: &[Value]) -> Value {
        let mut values = values.to_vec();
        unsafe {
            LLVMConstStructInContext(self.context, values.as_mut_ptr(), values.len() as u32, 0)
        }
    }

    /// Prywatna stała globalna z bajtami napisu; LLVM dopisuje na końcu bajt zero.
    pub fn global_string(&self, text: &str) -> Value {
        unsafe {
            let bytes =
                LLVMConstStringInContext2(self.context, text.as_ptr().cast(), text.len(), 0);
            let global = LLVMAddGlobal(self.module, self.type_of(bytes), c"str".as_ptr());
            LLVMSetInitializer(global, bytes);
            LLVMSetGlobalConstant(global, 1);
            LLVMSetLinkage(global, LLVMLinkage::LLVMPrivateLinkage);
            LLVMSetUnnamedAddress(global, llvm_sys::LLVMUnnamedAddr::LLVMGlobalUnnamedAddr);
            global
        }
    }

    // ---------- funkcje i bloki ----------

    pub fn get_function(&self, name: &str) -> Option<Value> {
        let name = cstring(name);
        let function = unsafe { LLVMGetNamedFunction(self.module, name.as_ptr()) };
        (!function.is_null()).then_some(function)
    }

    pub fn add_function(&self, name: &str, ty: Type) -> Value {
        let name = cstring(name);
        unsafe { LLVMAddFunction(self.module, name.as_ptr(), ty) }
    }

    pub fn parameter(&self, function: Value, index: u32) -> Value {
        unsafe { LLVMGetParam(function, index) }
    }

    pub fn set_internal(&self, function: Value) {
        unsafe { LLVMSetLinkage(function, LLVMLinkage::LLVMInternalLinkage) }
    }

    /// Funkcja, którą może zawierać kilka modułów (np. zwalnianie typu `[i32]`):
    /// przy łączeniu zostaje jedna kopia.
    pub fn set_link_once(&self, function: Value) {
        unsafe { LLVMSetLinkage(function, LLVMLinkage::LLVMLinkOnceODRLinkage) }
    }

    /// Atrybut funkcji bez wartości, np. `alwaysinline`, `noreturn`.
    pub fn add_function_attribute(&self, function: Value, name: &str) {
        unsafe {
            let kind = LLVMGetEnumAttributeKindForName(name.as_ptr().cast(), name.len());
            let attribute = LLVMCreateEnumAttribute(self.context, kind, 0);
            LLVMAddAttributeAtIndex(function, llvm_sys::LLVMAttributeFunctionIndex, attribute);
        }
    }

    pub fn append_block(&self, function: Value, name: &str) -> Block {
        let name = cstring(name);
        unsafe { LLVMAppendBasicBlockInContext(self.context, function, name.as_ptr()) }
    }

    pub fn position_at_end(&self, block: Block) {
        unsafe { LLVMPositionBuilderAtEnd(self.builder, block) }
    }

    /// Ustawia builder przed pierwszą instrukcją bloku (np. dla `alloca` w bloku wejściowym).
    pub fn position_at_start(&self, block: Block) {
        unsafe {
            let first = LLVMGetFirstInstruction(block);
            if first.is_null() {
                LLVMPositionBuilderAtEnd(self.builder, block);
            } else {
                LLVMPositionBuilderBefore(self.builder, first);
            }
        }
    }

    pub fn current_block(&self) -> Block {
        unsafe { LLVMGetInsertBlock(self.builder) }
    }

    pub fn has_terminator(&self, block: Block) -> bool {
        unsafe { !LLVMGetBasicBlockTerminator(block).is_null() }
    }

    /// Wszystkie bloki funkcji.
    pub fn blocks(&self, function: Value) -> Vec<Block> {
        let mut blocks = Vec::new();
        unsafe {
            let mut block = LLVMGetFirstBasicBlock(function);
            while !block.is_null() {
                blocks.push(block);
                block = LLVMGetNextBasicBlock(block);
            }
        }
        blocks
    }

    pub fn entry_block(&self, function: Value) -> Block {
        unsafe { LLVMGetEntryBasicBlock(function) }
    }

    // ---------- pamięć ----------

    pub fn alloca(&self, ty: Type, name: &str) -> Value {
        let name = cstring(name);
        unsafe { LLVMBuildAlloca(self.builder, ty, name.as_ptr()) }
    }

    pub fn load(&self, ty: Type, pointer: Value) -> Value {
        unsafe { LLVMBuildLoad2(self.builder, ty, pointer, NO_NAME.as_ptr()) }
    }

    pub fn store(&self, value: Value, pointer: Value) {
        unsafe {
            LLVMBuildStore(self.builder, value, pointer);
        }
    }

    /// Wskaźnik na pole struktury.
    pub fn struct_field_pointer(&self, struct_type: Type, pointer: Value, index: u32) -> Value {
        unsafe { LLVMBuildStructGEP2(self.builder, struct_type, pointer, index, NO_NAME.as_ptr()) }
    }

    /// Wskaźnik na element tablicy `[N x T]`.
    pub fn array_element_pointer(&self, array_type: Type, pointer: Value, index: Value) -> Value {
        let mut indices = [self.const_i64(0), index];
        unsafe {
            LLVMBuildInBoundsGEP2(
                self.builder,
                array_type,
                pointer,
                indices.as_mut_ptr(),
                2,
                NO_NAME.as_ptr(),
            )
        }
    }

    /// Wskaźnik na element `index` ciągu wartości typu `element_type` (np. danych listy).
    pub fn array_element_pointer_raw(
        &self,
        element_type: Type,
        pointer: Value,
        index: Value,
    ) -> Value {
        let mut indices = [index];
        unsafe {
            LLVMBuildInBoundsGEP2(
                self.builder,
                element_type,
                pointer,
                indices.as_mut_ptr(),
                1,
                NO_NAME.as_ptr(),
            )
        }
    }

    /// Wskaźnik przesunięty o `offset` bajtów.
    pub fn byte_offset(&self, pointer: Value, offset: Value) -> Value {
        let mut indices = [offset];
        unsafe {
            LLVMBuildInBoundsGEP2(
                self.builder,
                self.int_type(8),
                pointer,
                indices.as_mut_ptr(),
                1,
                NO_NAME.as_ptr(),
            )
        }
    }

    pub fn extract_value(&self, aggregate: Value, index: u32) -> Value {
        unsafe { LLVMBuildExtractValue(self.builder, aggregate, index, NO_NAME.as_ptr()) }
    }

    pub fn insert_value(&self, aggregate: Value, value: Value, index: u32) -> Value {
        unsafe { LLVMBuildInsertValue(self.builder, aggregate, value, index, NO_NAME.as_ptr()) }
    }

    /// Rozmiar typu w bajtach (stała `i64`).
    pub fn size_of(&self, ty: Type) -> Value {
        unsafe { LLVMSizeOf(ty) }
    }

    /// Kopiuje `size` bajtów; obszary mogą na siebie zachodzić.
    pub fn copy_memory(&self, destination: Value, source: Value, size: Value) {
        let pointer = self.pointer_type();
        let types = [pointer, pointer, self.int_type(64)];
        self.call_intrinsic(
            "llvm.memmove",
            &types,
            &[destination, source, size, self.const_bool(false)],
        );
    }

    /// Wypełnia `size` bajtów zerami.
    pub fn zero_memory(&self, destination: Value, size: Value) {
        let types = [self.pointer_type(), self.int_type(64)];
        let zero = self.const_int(self.int_type(8), 0);
        self.call_intrinsic(
            "llvm.memset",
            &types,
            &[destination, zero, size, self.const_bool(false)],
        );
    }

    // ---------- arytmetyka ----------

    pub fn add(&self, a: Value, b: Value) -> Value {
        unsafe { LLVMBuildAdd(self.builder, a, b, NO_NAME.as_ptr()) }
    }
    pub fn sub(&self, a: Value, b: Value) -> Value {
        unsafe { LLVMBuildSub(self.builder, a, b, NO_NAME.as_ptr()) }
    }
    pub fn mul(&self, a: Value, b: Value) -> Value {
        unsafe { LLVMBuildMul(self.builder, a, b, NO_NAME.as_ptr()) }
    }
    pub fn signed_div(&self, a: Value, b: Value) -> Value {
        unsafe { LLVMBuildSDiv(self.builder, a, b, NO_NAME.as_ptr()) }
    }
    pub fn unsigned_div(&self, a: Value, b: Value) -> Value {
        unsafe { LLVMBuildUDiv(self.builder, a, b, NO_NAME.as_ptr()) }
    }
    pub fn signed_rem(&self, a: Value, b: Value) -> Value {
        unsafe { LLVMBuildSRem(self.builder, a, b, NO_NAME.as_ptr()) }
    }
    pub fn unsigned_rem(&self, a: Value, b: Value) -> Value {
        unsafe { LLVMBuildURem(self.builder, a, b, NO_NAME.as_ptr()) }
    }
    pub fn neg(&self, a: Value) -> Value {
        unsafe { LLVMBuildNeg(self.builder, a, NO_NAME.as_ptr()) }
    }
    pub fn not(&self, a: Value) -> Value {
        unsafe { LLVMBuildNot(self.builder, a, NO_NAME.as_ptr()) }
    }
    pub fn and(&self, a: Value, b: Value) -> Value {
        unsafe { LLVMBuildAnd(self.builder, a, b, NO_NAME.as_ptr()) }
    }
    pub fn or(&self, a: Value, b: Value) -> Value {
        unsafe { LLVMBuildOr(self.builder, a, b, NO_NAME.as_ptr()) }
    }
    pub fn xor(&self, a: Value, b: Value) -> Value {
        unsafe { LLVMBuildXor(self.builder, a, b, NO_NAME.as_ptr()) }
    }
    pub fn shift_left(&self, a: Value, b: Value) -> Value {
        unsafe { LLVMBuildShl(self.builder, a, b, NO_NAME.as_ptr()) }
    }
    pub fn arithmetic_shift_right(&self, a: Value, b: Value) -> Value {
        unsafe { LLVMBuildAShr(self.builder, a, b, NO_NAME.as_ptr()) }
    }
    pub fn logical_shift_right(&self, a: Value, b: Value) -> Value {
        unsafe { LLVMBuildLShr(self.builder, a, b, NO_NAME.as_ptr()) }
    }

    pub fn float_add(&self, a: Value, b: Value) -> Value {
        unsafe { LLVMBuildFAdd(self.builder, a, b, NO_NAME.as_ptr()) }
    }
    pub fn float_sub(&self, a: Value, b: Value) -> Value {
        unsafe { LLVMBuildFSub(self.builder, a, b, NO_NAME.as_ptr()) }
    }
    pub fn float_mul(&self, a: Value, b: Value) -> Value {
        unsafe { LLVMBuildFMul(self.builder, a, b, NO_NAME.as_ptr()) }
    }
    pub fn float_div(&self, a: Value, b: Value) -> Value {
        unsafe { LLVMBuildFDiv(self.builder, a, b, NO_NAME.as_ptr()) }
    }
    pub fn float_rem(&self, a: Value, b: Value) -> Value {
        unsafe { LLVMBuildFRem(self.builder, a, b, NO_NAME.as_ptr()) }
    }
    pub fn float_neg(&self, a: Value) -> Value {
        unsafe { LLVMBuildFNeg(self.builder, a, NO_NAME.as_ptr()) }
    }

    pub fn int_compare(&self, predicate: LLVMIntPredicate, a: Value, b: Value) -> Value {
        unsafe { LLVMBuildICmp(self.builder, predicate, a, b, NO_NAME.as_ptr()) }
    }

    pub fn float_compare(&self, predicate: LLVMRealPredicate, a: Value, b: Value) -> Value {
        unsafe { LLVMBuildFCmp(self.builder, predicate, a, b, NO_NAME.as_ptr()) }
    }

    // ---------- konwersje ----------

    /// Zmiana szerokości liczby całkowitej (`signed` decyduje o rozszerzaniu znakiem).
    pub fn int_cast(&self, value: Value, to: Type, signed: bool) -> Value {
        unsafe { LLVMBuildIntCast2(self.builder, value, to, i32::from(signed), NO_NAME.as_ptr()) }
    }
    pub fn signed_to_float(&self, value: Value, to: Type) -> Value {
        unsafe { LLVMBuildSIToFP(self.builder, value, to, NO_NAME.as_ptr()) }
    }
    pub fn unsigned_to_float(&self, value: Value, to: Type) -> Value {
        unsafe { LLVMBuildUIToFP(self.builder, value, to, NO_NAME.as_ptr()) }
    }
    pub fn float_cast(&self, value: Value, to: Type) -> Value {
        unsafe { LLVMBuildFPCast(self.builder, value, to, NO_NAME.as_ptr()) }
    }
    pub fn zero_extend(&self, value: Value, to: Type) -> Value {
        unsafe { LLVMBuildZExt(self.builder, value, to, NO_NAME.as_ptr()) }
    }

    // ---------- skoki i wywołania ----------

    pub fn branch(&self, target: Block) {
        unsafe {
            LLVMBuildBr(self.builder, target);
        }
    }

    pub fn conditional_branch(&self, condition: Value, then_block: Block, else_block: Block) {
        unsafe {
            LLVMBuildCondBr(self.builder, condition, then_block, else_block);
        }
    }

    pub fn ret(&self, value: Value) {
        unsafe {
            LLVMBuildRet(self.builder, value);
        }
    }

    pub fn ret_void(&self) {
        unsafe {
            LLVMBuildRetVoid(self.builder);
        }
    }

    pub fn unreachable(&self) {
        unsafe {
            LLVMBuildUnreachable(self.builder);
        }
    }

    pub fn call(&self, function_type: Type, function: Value, arguments: &[Value]) -> Value {
        let mut arguments = arguments.to_vec();
        unsafe {
            LLVMBuildCall2(
                self.builder,
                function_type,
                function,
                arguments.as_mut_ptr(),
                arguments.len() as u32,
                NO_NAME.as_ptr(),
            )
        }
    }

    /// `condition ? a : b`
    pub fn select(&self, condition: Value, a: Value, b: Value) -> Value {
        unsafe { LLVMBuildSelect(self.builder, condition, a, b, NO_NAME.as_ptr()) }
    }

    pub fn phi(&self, ty: Type, incoming: &[(Value, Block)]) -> Value {
        unsafe {
            let phi = LLVMBuildPhi(self.builder, ty, NO_NAME.as_ptr());
            let mut values: Vec<Value> = incoming.iter().map(|(value, _)| *value).collect();
            let mut blocks: Vec<Block> = incoming.iter().map(|(_, block)| *block).collect();
            LLVMAddIncoming(
                phi,
                values.as_mut_ptr(),
                blocks.as_mut_ptr(),
                incoming.len() as u32,
            );
            phi
        }
    }

    /// Dodaje kolejne wejścia do istniejącego `phi` (np. z końca ciała pętli).
    pub fn add_incoming(&self, phi: Value, incoming: &[(Value, Block)]) {
        unsafe {
            let mut values: Vec<Value> = incoming.iter().map(|(value, _)| *value).collect();
            let mut blocks: Vec<Block> = incoming.iter().map(|(_, block)| *block).collect();
            LLVMAddIncoming(
                phi,
                values.as_mut_ptr(),
                blocks.as_mut_ptr(),
                incoming.len() as u32,
            );
        }
    }

    /// Wywołanie funkcji wbudowanej LLVM (np. `llvm.trap`, `llvm.fptosi.sat`).
    pub fn call_intrinsic(
        &self,
        name: &str,
        overloaded_types: &[Type],
        arguments: &[Value],
    ) -> Value {
        unsafe {
            let id = LLVMLookupIntrinsicID(name.as_ptr().cast(), name.len());
            let mut types = overloaded_types.to_vec();
            let function =
                LLVMGetIntrinsicDeclaration(self.module, id, types.as_mut_ptr(), types.len());
            let function_type =
                LLVMIntrinsicGetType(self.context, id, types.as_mut_ptr(), types.len());
            self.call(function_type, function, arguments)
        }
    }
}

impl Drop for Llvm {
    fn drop(&mut self) {
        unsafe {
            LLVMDisposeBuilder(self.builder);
            if !self.module.is_null() {
                LLVMDisposeModule(self.module);
            }
        }
    }
}
