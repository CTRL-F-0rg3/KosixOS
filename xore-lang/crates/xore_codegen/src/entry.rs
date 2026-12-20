//! Punkt wejścia programu — kod, który system (albo sprzęt) uruchamia jako pierwszy.
//!
//! Program dla systemu (`--emit exe`):
//! ```text
//! int main(argc, argv) { zapamiętaj argumenty; wywołaj app.main; zamień wynik na kod wyjścia }
//! ```
//!
//! Program bez systemu (`--emit elf` / `bin`), bez biblioteki C:
//! ```text
//! _start:      (asembler) wyrównaj stos, wywołaj xore.start, zakończ proces syscallem exit
//! xore.start:  jak main wyżej
//! memcpy ...:  funkcje, których LLVM może użyć do kopiowania pamięci
//! ```

use xore_sema::hir::{self, EntryReturn};

use crate::llvm::{Context, Llvm};
use crate::module::{ModuleGen, Runtime};
use crate::target::{self, Architecture, Target};
use crate::types::{FALLIBLE_ERROR, FALLIBLE_IS_ERROR, FALLIBLE_VALUE, Types};

/// Funkcja wywoływana przez `_start` w programach bez systemu.
pub const FREESTANDING_START: &str = "xore.start";

/// Symbole, które muszą zostać widoczne po połączeniu modułów (reszta staje się wewnętrzna).
pub const EXPORTED_SYMBOLS: &[&str] = &[
    "main",
    "_start",
    FREESTANDING_START,
    "memcpy",
    "memmove",
    "memset",
    "memcmp",
];

/// `int main(argc, argv)` dla programu uruchamianego przez system i funkcje,
/// przez które `std::env` czyta argumenty programu.
pub fn hosted(
    context: &Context,
    program: &hir::Program,
    types: &Types,
    entry: &hir::Entry,
) -> Result<Vec<Llvm>, String> {
    let mut module = ModuleGen::new(context, "xore.entry", program, types, Runtime::Hosted);
    generate_start_function(&mut module, entry, "main");
    let runtime = target::parse_ir(context, "xore.runtime", RUNTIME_FUNCTIONS)?;
    Ok(vec![module.llvm, runtime])
}

/// `_start` i pomocnicze funkcje pamięci dla programu bez systemu.
pub fn freestanding(
    context: &Context,
    program: &hir::Program,
    types: &Types,
    entry: &hir::Entry,
    target: &Target,
) -> Result<Vec<Llvm>, String> {
    let mut module = ModuleGen::new(context, "xore.entry", program, types, Runtime::Freestanding);
    generate_start_function(&mut module, entry, FREESTANDING_START);
    module.llvm.set_module_asm(&start_assembly(target)?);

    let memory = target::parse_ir(context, "xore.memory", MEMORY_FUNCTIONS)?;
    Ok(vec![module.llvm, memory])
}

/// Wywołuje `main` programu i zamienia jego wynik na kod wyjścia (`i32`).
fn generate_start_function(module: &mut ModuleGen, entry: &hir::Entry, name: &str) {
    let program = module.program;
    let main = &program.functions[entry.function];
    let main_value = module.function_value(entry.function);
    let main_type = module.types.function(&module.llvm, main);

    let llvm = &module.llvm;
    let i32_type = llvm.int_type(32);
    let hosted = module.runtime == Runtime::Hosted;
    let parameters = if hosted {
        vec![i32_type, llvm.pointer_type()]
    } else {
        Vec::new()
    };
    let function = llvm.add_function(name, llvm.function_type(i32_type, &parameters, false));
    llvm.position_at_end(llvm.append_block(function, "entry"));

    // W systemie zapamiętujemy argumenty programu (`argc`, `argv`) dla `std::env`.
    if hosted {
        let save_type = llvm.function_type(llvm.void_type(), &parameters, false);
        let save = llvm.add_function(SAVE_ARGUMENTS, save_type);
        let arguments = [llvm.parameter(function, 0), llvm.parameter(function, 1)];
        llvm.call(save_type, save, &arguments);
    }
    let result = llvm.call(main_type, main_value, &[]);

    // `main -> unit` kończy się kodem 0, `main -> i32` — swoim wynikiem.
    let exit_code = |value| match entry.returns {
        EntryReturn::Unit => llvm.const_int(i32_type, 0),
        EntryReturn::ExitCode => value,
    };

    if !entry.fallible {
        llvm.ret(exit_code(result));
        return;
    }

    let ok_block = llvm.append_block(function, "ok");
    let error_block = llvm.append_block(function, "error");
    let is_error = llvm.extract_value(result, FALLIBLE_IS_ERROR);
    llvm.conditional_branch(is_error, error_block, ok_block);

    llvm.position_at_end(ok_block);
    let value = llvm.extract_value(result, FALLIBLE_VALUE);
    llvm.ret(exit_code(value));

    // Błąd z `main`: z `std` wypisujemy go (`std::rt::main_failed`), bez `std` — kod 1.
    llvm.position_at_end(error_block);
    let main_failed = program
        .lang
        .main_failed
        .filter(|_| module.runtime == Runtime::Hosted);
    match main_failed {
        Some(main_failed) => {
            let error = module.llvm.extract_value(result, FALLIBLE_ERROR);
            let handler = module.function_value(main_failed);
            let handler_type = module
                .types
                .function(&module.llvm, &program.functions[main_failed]);
            let code = module.llvm.call(handler_type, handler, &[error]);
            module.llvm.ret(code);
        }
        None => module.llvm.ret(module.llvm.const_int(i32_type, 1)),
    }
}

/// `_start` w asemblerze. Na Linuksie kończy proces wywołaniem systemowym `exit`,
/// bez systemu zatrzymuje procesor w pętli.
fn start_assembly(target: &Target) -> Result<String, String> {
    let call_and_exit = match (target.architecture(), target.is_linux()) {
        (Architecture::X86_64, true) => {
            "
    xorl %ebp, %ebp
    andq $-16, %rsp
    callq xore.start
    movl %eax, %edi
    movl $60, %eax
    syscall
    hlt"
        }
        (Architecture::X86_64, false) => {
            "
    xorl %ebp, %ebp
    andq $-16, %rsp
    callq xore.start
1:  hlt
    jmp 1b"
        }
        (Architecture::AArch64, true) => {
            "
    mov x29, #0
    mov x30, #0
    bl xore.start
    mov x8, #93
    svc #0"
        }
        (Architecture::AArch64, false) => {
            "
    bl xore.start
1:  wfi
    b 1b"
        }
        (Architecture::RiscV64, true) => {
            "
    call xore.start
    li a7, 93
    ecall"
        }
        (Architecture::RiscV64, false) => {
            "
    call xore.start
1:  wfi
    j 1b"
        }
        (Architecture::Other, _) => {
            return Err(format!(
                "`.elf`/`.bin` output is not supported for `{}` yet",
                target.triple
            ));
        }
    };
    Ok(format!(
        "    .text\n    .globl _start\n    .type _start, @function\n_start:{call_and_exit}\n"
    ))
}

/// Funkcja zapamiętująca `argc` i `argv` (wywoływana na początku `main`).
const SAVE_ARGUMENTS: &str = "xore.save_arguments";

/// Pomocnicze funkcje biblioteki `std` w czystym IR (program dla systemu).
///
/// Argumenty programu — `std::env` deklaruje je jako
/// `extern fn xore_argument_count() -> usize` i `extern fn xore_argument(index : usize) -> str`.
///
/// Wskaźniki z C — xore trzyma je jako `usize` (np. `FILE*` w `std::fs`):
/// `xore_c_string(text, length) -> usize` kopiuje napis do nowej pamięci i dopisuje bajt zero,
/// `xore_pointer_text(pointer) -> str` traktuje wskaźnik jako tekst zakończony zerem.
const RUNTIME_FUNCTIONS: &str = r#"
declare ptr @malloc(i64)
declare void @llvm.memcpy.p0.p0.i64(ptr, ptr, i64, i1)

define i64 @xore_c_string(ptr %text, i64 %length) {
entry:
  %size = add i64 %length, 1
  %copy = call ptr @malloc(i64 %size)
  call void @llvm.memcpy.p0.p0.i64(ptr %copy, ptr %text, i64 %length, i1 false)
  %end = getelementptr i8, ptr %copy, i64 %length
  store i8 0, ptr %end
  %address = ptrtoint ptr %copy to i64
  ret i64 %address
}

define ptr @xore_pointer_text(i64 %address) {
entry:
  %pointer = inttoptr i64 %address to ptr
  ret ptr %pointer
}

@xore.argc = internal global i32 0
@xore.argv = internal global ptr null

define void @xore.save_arguments(i32 %count, ptr %values) {
entry:
  store i32 %count, ptr @xore.argc
  store ptr %values, ptr @xore.argv
  ret void
}

define i64 @xore_argument_count() {
entry:
  %count = load i32, ptr @xore.argc
  %wide = sext i32 %count to i64
  ret i64 %wide
}

define ptr @xore_argument(i64 %index) {
entry:
  %values = load ptr, ptr @xore.argv
  %slot = getelementptr ptr, ptr %values, i64 %index
  %value = load ptr, ptr %slot
  ret ptr %value
}
"#;

/// Funkcje kopiowania pamięci w czystym IR. LLVM zakłada, że istnieją, i wywołuje je np. przy
/// kopiowaniu dużych struktur; bez biblioteki C musimy je dostarczyć sami.
/// `"no-builtins"` nie pozwala optymalizatorowi zamienić tych pętli z powrotem na wywołanie `memcpy`.
const MEMORY_FUNCTIONS: &str = r#"
define weak ptr @memcpy(ptr %destination, ptr %source, i64 %count) #0 {
entry:
  br label %check
check:
  %i = phi i64 [ 0, %entry ], [ %next, %copy ]
  %done = icmp eq i64 %i, %count
  br i1 %done, label %end, label %copy
copy:
  %from = getelementptr i8, ptr %source, i64 %i
  %to = getelementptr i8, ptr %destination, i64 %i
  %byte = load i8, ptr %from
  store i8 %byte, ptr %to
  %next = add i64 %i, 1
  br label %check
end:
  ret ptr %destination
}

define weak ptr @memmove(ptr %destination, ptr %source, i64 %count) #0 {
entry:
  %forward = icmp ult ptr %destination, %source
  br i1 %forward, label %copy_forward, label %backward_check
copy_forward:
  %unused = call ptr @memcpy(ptr %destination, ptr %source, i64 %count)
  ret ptr %destination
backward_check:
  %i = phi i64 [ %count, %entry ], [ %previous, %backward ]
  %done = icmp eq i64 %i, 0
  br i1 %done, label %end, label %backward
backward:
  %previous = sub i64 %i, 1
  %from = getelementptr i8, ptr %source, i64 %previous
  %to = getelementptr i8, ptr %destination, i64 %previous
  %byte = load i8, ptr %from
  store i8 %byte, ptr %to
  br label %backward_check
end:
  ret ptr %destination
}

define weak ptr @memset(ptr %destination, i32 %value, i64 %count) #0 {
entry:
  %byte = trunc i32 %value to i8
  br label %check
check:
  %i = phi i64 [ 0, %entry ], [ %next, %fill ]
  %done = icmp eq i64 %i, %count
  br i1 %done, label %end, label %fill
fill:
  %to = getelementptr i8, ptr %destination, i64 %i
  store i8 %byte, ptr %to
  %next = add i64 %i, 1
  br label %check
end:
  ret ptr %destination
}

define weak i32 @memcmp(ptr %left, ptr %right, i64 %count) #0 {
entry:
  br label %check
check:
  %i = phi i64 [ 0, %entry ], [ %next, %same ]
  %done = icmp eq i64 %i, %count
  br i1 %done, label %equal, label %compare
compare:
  %left_byte_pointer = getelementptr i8, ptr %left, i64 %i
  %right_byte_pointer = getelementptr i8, ptr %right, i64 %i
  %left_byte = load i8, ptr %left_byte_pointer
  %right_byte = load i8, ptr %right_byte_pointer
  %differs = icmp ne i8 %left_byte, %right_byte
  br i1 %differs, label %different, label %same
same:
  %next = add i64 %i, 1
  br label %check
different:
  %a = zext i8 %left_byte to i32
  %b = zext i8 %right_byte to i32
  %difference = sub i32 %a, %b
  ret i32 %difference
equal:
  ret i32 0
}

attributes #0 = { nobuiltin "no-builtins" }
"#;
