//! Platforma docelowa (np. `x86_64-pc-linux-gnu`) i to, co od niej zależy:
//! optymalizacja, zapis pliku obiektowego, bitcode `.xrb`.

use std::ffi::{CStr, CString};
use std::path::Path;
use std::sync::Once;

use llvm_sys::core::{
    LLVMCreateMemoryBufferWithContentsOfFile, LLVMDisposeMemoryBuffer, LLVMDisposeMessage,
};
use llvm_sys::target::*;
use llvm_sys::target_machine::*;

use crate::llvm::{Context, Llvm};

/// Poziom optymalizacji (`-O0` ... `-O3`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptLevel {
    None,
    Less,
    Default,
    Aggressive,
}

impl OptLevel {
    fn pass_pipeline(self) -> &'static CStr {
        match self {
            OptLevel::None => c"default<O0>",
            OptLevel::Less => c"default<O1>",
            OptLevel::Default => c"default<O2>",
            OptLevel::Aggressive => c"default<O3>",
        }
    }

    fn codegen_level(self) -> LLVMCodeGenOptLevel {
        match self {
            OptLevel::None => LLVMCodeGenOptLevel::LLVMCodeGenLevelNone,
            OptLevel::Less => LLVMCodeGenOptLevel::LLVMCodeGenLevelLess,
            OptLevel::Default => LLVMCodeGenOptLevel::LLVMCodeGenLevelDefault,
            OptLevel::Aggressive => LLVMCodeGenOptLevel::LLVMCodeGenLevelAggressive,
        }
    }
}

pub struct Target {
    machine: LLVMTargetMachineRef,
    pub triple: String,
    pub data_layout: String,
}

/// Rodzina procesorów — potrzebna do napisania punktu wejścia `_start` w asemblerze.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Architecture {
    X86_64,
    AArch64,
    RiscV64,
    Other,
}

fn initialize_llvm() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        LLVM_InitializeAllTargetInfos();
        LLVM_InitializeAllTargets();
        LLVM_InitializeAllTargetMCs();
        LLVM_InitializeAllAsmPrinters();
        LLVM_InitializeAllAsmParsers();
    });
}

/// Zamienia napis od LLVM na `String` i zwalnia go.
unsafe fn take_message(message: *mut libc_char) -> String {
    if message.is_null() {
        return String::new();
    }
    let text = unsafe { CStr::from_ptr(message) }
        .to_string_lossy()
        .trim_end()
        .to_string();
    unsafe { LLVMDisposeMessage(message) };
    text
}

#[allow(non_camel_case_types)]
type libc_char = std::ffi::c_char;

/// Platforma, na której działa kompilator (np. `x86_64-pc-linux-gnu`).
pub fn host_triple() -> String {
    initialize_llvm();
    unsafe { take_message(LLVMGetDefaultTargetTriple()) }
}

impl Target {
    /// `triple` — platforma docelowa, domyślnie ta, na której działa kompilator.
    /// `for_this_machine` — program uruchomi się tutaj, więc może używać wszystkich możliwości
    /// procesora (inaczej: ogólny model procesora). Kod jest zawsze relokowalny (PIC).
    pub fn new(
        triple: Option<&str>,
        optimization: OptLevel,
        for_this_machine: bool,
    ) -> Result<Target, String> {
        initialize_llvm();
        let host = host_triple();
        let requested = triple.unwrap_or(&host);
        let normalized = unsafe {
            take_message(LLVMNormalizeTargetTriple(
                CString::new(requested).unwrap().as_ptr(),
            ))
        };
        let triple_c = CString::new(normalized.clone()).unwrap();

        let mut target = std::ptr::null_mut();
        let mut error = std::ptr::null_mut();
        if unsafe { LLVMGetTargetFromTriple(triple_c.as_ptr(), &mut target, &mut error) } != 0 {
            let message = unsafe { take_message(error) };
            return Err(format!("unknown target `{requested}`: {message}"));
        }

        // Dla własnej maszyny korzystamy ze wszystkich możliwości procesora; dla innych — ogólny model.
        let (cpu, features) = if normalized == host && for_this_machine {
            unsafe {
                (
                    take_message(LLVMGetHostCPUName()),
                    take_message(LLVMGetHostCPUFeatures()),
                )
            }
        } else {
            ("generic".to_string(), String::new())
        };
        let cpu = CString::new(cpu).unwrap();
        let features = CString::new(features).unwrap();
        let relocation = LLVMRelocMode::LLVMRelocPIC;

        let machine = unsafe {
            LLVMCreateTargetMachine(
                target,
                triple_c.as_ptr(),
                cpu.as_ptr(),
                features.as_ptr(),
                optimization.codegen_level(),
                relocation,
                LLVMCodeModel::LLVMCodeModelDefault,
            )
        };
        if machine.is_null() {
            return Err(format!("LLVM cannot generate code for `{normalized}`"));
        }
        let data_layout = unsafe {
            let data = LLVMCreateTargetDataLayout(machine);
            let text = take_message(LLVMCopyStringRepOfTargetData(data));
            LLVMDisposeTargetData(data);
            text
        };
        Ok(Target {
            machine,
            triple: normalized,
            data_layout,
        })
    }

    pub fn architecture(&self) -> Architecture {
        let arch = self.triple.split('-').next().unwrap_or("");
        match arch {
            "x86_64" => Architecture::X86_64,
            "aarch64" | "arm64" => Architecture::AArch64,
            "riscv64" => Architecture::RiscV64,
            _ => Architecture::Other,
        }
    }

    pub fn is_linux(&self) -> bool {
        self.triple.contains("-linux")
    }

    pub fn is_windows(&self) -> bool {
        self.triple.contains("-windows")
    }

    /// Ustawia platformę w module (potrzebne przed optymalizacją i emisją).
    pub fn configure(&self, llvm: &Llvm) {
        llvm.set_target(&self.triple, &self.data_layout);
    }

    /// Optymalizuje moduł standardowym zestawem przebiegów LLVM.
    pub fn optimize(&self, llvm: &Llvm, level: OptLevel) -> Result<(), String> {
        use llvm_sys::error::{LLVMDisposeErrorMessage, LLVMGetErrorMessage};
        use llvm_sys::transforms::pass_builder::*;
        unsafe {
            let options = LLVMCreatePassBuilderOptions();
            let error = LLVMRunPasses(
                llvm.module,
                level.pass_pipeline().as_ptr(),
                self.machine,
                options,
            );
            LLVMDisposePassBuilderOptions(options);
            if error.is_null() {
                return Ok(());
            }
            let message = LLVMGetErrorMessage(error);
            let text = CStr::from_ptr(message).to_string_lossy().into_owned();
            LLVMDisposeErrorMessage(message);
            Err(text)
        }
    }

    /// Zapisuje plik obiektowy (`.o`) albo asembler (`.s`).
    pub fn emit(&self, llvm: &Llvm, path: &Path, assembly: bool) -> Result<(), String> {
        let path_c =
            CString::new(path.to_string_lossy().as_bytes()).map_err(|error| error.to_string())?;
        let kind = if assembly {
            LLVMCodeGenFileType::LLVMAssemblyFile
        } else {
            LLVMCodeGenFileType::LLVMObjectFile
        };
        let mut error = std::ptr::null_mut();
        // LLVM przyjmuje `char*`, ale nie zmienia napisu.
        let failed = unsafe {
            LLVMTargetMachineEmitToFile(
                self.machine,
                llvm.module,
                path_c.as_ptr().cast_mut(),
                kind,
                &mut error,
            )
        };
        if failed != 0 {
            return Err(unsafe { take_message(error) });
        }
        Ok(())
    }
}

impl Drop for Target {
    fn drop(&mut self) {
        unsafe { LLVMDisposeTargetMachine(self.machine) }
    }
}

// ---------- pliki `.xrb` (bitcode LLVM) i `.ll` ----------

pub fn write_bitcode(llvm: &Llvm, path: &Path) -> Result<(), String> {
    let path_c =
        CString::new(path.to_string_lossy().as_bytes()).map_err(|error| error.to_string())?;
    let failed =
        unsafe { llvm_sys::bit_writer::LLVMWriteBitcodeToFile(llvm.module, path_c.as_ptr()) };
    if failed != 0 {
        return Err(format!("cannot write `{}`", path.display()));
    }
    Ok(())
}

/// Wczytuje moduł z pliku `.xrb`.
pub fn read_bitcode(context: &Context, path: &Path) -> Result<Llvm, String> {
    let path_c =
        CString::new(path.to_string_lossy().as_bytes()).map_err(|error| error.to_string())?;
    unsafe {
        let mut buffer = std::ptr::null_mut();
        let mut message = std::ptr::null_mut();
        if LLVMCreateMemoryBufferWithContentsOfFile(path_c.as_ptr(), &mut buffer, &mut message) != 0
        {
            return Err(format!(
                "cannot read `{}`: {}",
                path.display(),
                take_message(message)
            ));
        }
        let mut module = std::ptr::null_mut();
        let failed =
            llvm_sys::bit_reader::LLVMParseBitcodeInContext2(context.raw, buffer, &mut module);
        LLVMDisposeMemoryBuffer(buffer);
        if failed != 0 {
            return Err(format!(
                "`{}` is not a valid .xrb (LLVM bitcode) file",
                path.display()
            ));
        }
        Ok(Llvm::from_module(context, module))
    }
}

/// Wczytuje moduł z tekstowego IR LLVM (np. z wbudowanych fragmentów runtime).
pub fn parse_ir(context: &Context, name: &str, text: &str) -> Result<Llvm, String> {
    use llvm_sys::core::LLVMCreateMemoryBufferWithMemoryRangeCopy;
    unsafe {
        let name_c = CString::new(name).unwrap();
        let buffer = LLVMCreateMemoryBufferWithMemoryRangeCopy(
            text.as_ptr().cast(),
            text.len(),
            name_c.as_ptr(),
        );
        let mut module = std::ptr::null_mut();
        let mut message = std::ptr::null_mut();
        let failed = llvm_sys::ir_reader::LLVMParseIRInContext2(
            context.raw,
            buffer,
            &mut module,
            &mut message,
        );
        LLVMDisposeMemoryBuffer(buffer);
        if failed != 0 {
            return Err(take_message(message));
        }
        Ok(Llvm::from_module(context, module))
    }
}

/// Dołącza moduł `source` do `destination` (`source` przestaje istnieć).
pub fn link_into(destination: &Llvm, mut source: Llvm) -> Result<(), String> {
    let module = source.take_module();
    let failed = unsafe { llvm_sys::linker::LLVMLinkModules2(destination.module, module) };
    if failed != 0 {
        return Err("modules could not be linked (a symbol is probably defined twice)".to_string());
    }
    Ok(())
}
