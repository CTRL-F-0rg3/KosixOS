use alloc::string::String;
use alloc::vec::Vec;

use cell::Cell;

mod cell {
    use core::cell::UnsafeCell;

    pub struct Cell<T>(UnsafeCell<T>);

    unsafe impl<T> Sync for Cell<T> {}

    impl<T> Cell<T> {
        pub const fn new(v: T) -> Self {
            Cell(UnsafeCell::new(v))
        }

        #[allow(clippy::mut_from_ref)]
        pub fn get(&self) -> &mut T {
            unsafe { &mut *self.0.get() }
        }
    }
}

struct Env {
    args: Vec<String>,
    vars: Vec<(String, String)>,
}

static ENV: Cell<Env> = Cell::new(Env { args: Vec::new(), vars: Vec::new() });

unsafe fn c_str(p: *const u8) -> String {
    let mut n = 0;
    while unsafe { *p.add(n) } != 0 {
        n += 1;
    }
    String::from_utf8_lossy(unsafe { core::slice::from_raw_parts(p, n) }).into_owned()
}

#[allow(clippy::missing_safety_doc)]
pub unsafe fn init(sp: *const u64) {
    if sp.is_null() {
        return;
    }
    let env = ENV.get();
    let argc = unsafe { *sp } as usize;
    if argc == 0 || argc > 4096 {
        return;
    }
    let argv = unsafe { sp.add(1) } as *const *const u8;
    for i in 0..argc {
        let p = unsafe { *argv.add(i) };
        if !p.is_null() {
            env.args.push(unsafe { c_str(p) });
        }
    }
    let mut envp = unsafe { argv.add(argc + 1) };
    loop {
        let p = unsafe { *envp };
        if p.is_null() {
            break;
        }
        let s = unsafe { c_str(p) };
        match s.split_once('=') {
            Some((k, v)) => env.vars.push((k.into(), v.into())),
            None => env.vars.push((s, String::new())),
        }
        envp = unsafe { envp.add(1) };
    }
}

pub fn args() -> &'static [String] {
    &ENV.get().args
}

pub fn var(key: &str) -> Option<&'static str> {
    ENV.get().vars.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

pub fn vars() -> &'static [(String, String)] {
    &ENV.get().vars
}

pub fn set_var(key: &str, value: &str) {
    let vars = &mut ENV.get().vars;
    match vars.iter_mut().find(|(k, _)| k == key) {
        Some(e) => e.1 = value.into(),
        None => vars.push((key.into(), value.into())),
    }
}

pub fn remove_var(key: &str) {
    ENV.get().vars.retain(|(k, _)| k != key);
}

pub fn block() -> Vec<String> {
    ENV.get().vars.iter().map(|(k, v)| alloc::format!("{k}={v}")).collect()
}
