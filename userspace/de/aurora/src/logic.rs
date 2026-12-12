// Wygenerowane przez KosixOS Studio z projektu aurora/ — zmiany wprowadzaj w projekcie.

#![allow(unused_mut, unused_variables, unused_assignments, unreachable_code, unused_parens, non_snake_case, clippy::all)]

use sys_studio::prelude::*;

pub struct Logic {
    pub dark: Value,
    pub volume: Value,
    pub draft: Value,
    pub notes: Value,
    pub accent: Value,
    pub mem_used: Value,
    pub mem_total: Value,
    pub mem_percent: Value,
    pub wallpapers: Value,
    pub wallpaper_index: Value,
    pub WORKSPACE_COUNT: Value,
}

impl Logic {
    pub fn new() -> Logic {
        Logic { dark: Value::None, volume: Value::None, draft: Value::None, notes: Value::None, accent: Value::None, mem_used: Value::None, mem_total: Value::None, mem_percent: Value::None, wallpapers: Value::None, wallpaper_index: Value::None, WORKSPACE_COUNT: Value::None }
    }

    fn _clamp(&mut self, h: &mut Host, mut py_value: Value, mut low: Value, mut high: Value) -> Value {
        return builtins::max(&[low.clone(), builtins::min(&[high.clone(), py_value.clone()])]);
        Value::None
    }

    fn _sync_theme(&mut self, h: &mut Host) -> Value {
        let _ = { let __args = [self.dark.clone()]; api::set_dark(h, &__args) };
        let _ = { let __args = [self.accent.clone()]; api::set_accent(h, &__args) };
        let _ = { let __args = [self.wallpapers.clone().index(&self.wallpaper_index.clone())]; api::set_wallpaper(h, &__args) };
        Value::None
    }

    fn hello(&mut self, h: &mut Host) -> Value {
        let _ = self._sync_theme(h);
        let _ = self.refresh(h);
        let _ = { let __args = [Value::from("Welcome"), Value::from("Aurora — KosixOS Studio desktop"), Value::from("home")]; api::notify(h, &__args) };
        Value::None
    }

    fn refresh(&mut self, h: &mut Host) -> Value {
        let mut total = Value::None;
        let mut used = Value::None;
        let __tuple1 = { let __args = []; api::memory(h, &__args) };
        used = __tuple1.index(&Value::Int(0));
        total = __tuple1.index(&Value::Int(1));
        total = builtins::max(&[builtins::int(&[{ let __b2 = total.clone(); if __b2.truthy() { __b2 } else { Value::Int(0) } }]), Value::Int(1)]);
        used = { let __a0 = builtins::int(&[{ let __b3 = used.clone(); if __b3.truthy() { __b3 } else { Value::Int(0) } }]); let __a1 = Value::Int(0); let __a2 = total.clone(); self._clamp(h, __a0, __a1, __a2) };
        self.mem_used = used.clone();
        self.mem_total = total.clone();
        self.mem_percent = used.clone().mul(&Value::Int(100)).floordiv(&total.clone());
        Value::None
    }

    fn set_volume(&mut self, h: &mut Host, mut py_value: Value) -> Value {
        self.volume = { let __a0 = builtins::int(&[py_value.clone()]); let __a1 = Value::Int(0); let __a2 = Value::Int(100); self._clamp(h, __a0, __a1, __a2) };
        Value::None
    }

    fn toggle_dark(&mut self, h: &mut Host, mut py_value: Value) -> Value {
        self.dark = if { let __c1 = py_value.clone(); let __c2 = Value::None; Value::Bool(__c1.eq(&__c2)) }.truthy() { self.dark.clone().not() } else { builtins::bool(&[py_value.clone()]) };
        let _ = { let __args = [self.dark.clone()]; api::set_dark(h, &__args) };
        Value::None
    }

    fn add_note(&mut self, h: &mut Host) -> Value {
        let mut cleaned = Value::None;
        cleaned = { let __o = self.draft.clone(); let __args = []; __o.method("strip", &__args) };
        if cleaned.clone().truthy() {
            let _ = { let __o = self.notes.clone(); let __args = [cleaned.clone()]; __o.method("append", &__args) };
            self.draft = Value::from("");
        }
        Value::None
    }

    fn remove_note(&mut self, h: &mut Host, mut note: Value) -> Value {
        if { let __c1 = note.clone(); let __c2 = self.notes.clone(); Value::Bool(__c2.contains(&__c1)) }.truthy() {
            let _ = { let __o = self.notes.clone(); let __args = [note.clone()]; __o.method("remove", &__args) };
        }
        Value::None
    }

    fn pick(&mut self, h: &mut Host, mut color: Value) -> Value {
        self.accent = color.clone();
        let _ = { let __args = [color.clone()]; api::set_accent(h, &__args) };
        Value::None
    }

    fn next_wallpaper(&mut self, h: &mut Host) -> Value {
        self.wallpaper_index = self.wallpaper_index.clone().add(&Value::Int(1)).rem(&builtins::len(&[self.wallpapers.clone()]));
        let _ = { let __args = [self.wallpapers.clone().index(&self.wallpaper_index.clone())]; api::set_wallpaper(h, &__args) };
        Value::None
    }

    fn close(&mut self, h: &mut Host) -> Value {
        let _ = { let __args = []; api::close_window(h, &__args) };
        Value::None
    }

    fn first(&mut self, h: &mut Host) -> Value {
        let _ = { let __args = [Value::Int(0)]; api::switch_workspace(h, &__args) };
        Value::None
    }

    fn second(&mut self, h: &mut Host) -> Value {
        let _ = { let __args = [Value::Int(1)]; api::switch_workspace(h, &__args) };
        Value::None
    }

    fn third(&mut self, h: &mut Host) -> Value {
        let _ = { let __args = [Value::Int(2)]; api::switch_workspace(h, &__args) };
        Value::None
    }

    fn fourth(&mut self, h: &mut Host) -> Value {
        let _ = { let __args = [Value::Int(3)]; api::switch_workspace(h, &__args) };
        Value::None
    }
}

impl Script for Logic {
    fn init(&mut self, h: &mut Host) {
        self.dark = Value::Bool(true);
        self.volume = Value::Int(40);
        self.draft = Value::from("");
        self.notes = Value::list(vec![Value::from("Build ISO"), Value::from("Test on laptop")]);
        self.accent = Value::from("#3b82f6");
        self.mem_used = Value::Int(0);
        self.mem_total = Value::Int(0);
        self.mem_percent = Value::Int(0);
        self.wallpapers = Value::list(vec![Value::from("nebula: 3"), Value::from("night: 7"), Value::from("mesh: #1b1035 #3b1d6e #0e3b4a #120b24"), Value::from("linear: #0f2027 #2c5364 160"), Value::from("night: 21")]);
        self.wallpaper_index = Value::Int(0);
        self.WORKSPACE_COUNT = Value::Int(4);
    }

    fn eval(&mut self, expr: ExprId, h: &mut Host, scope: &[Value]) -> Value {
        match expr {
            0 => builtins::range(&[{ let __args = []; api::workspaces(h, &__args) }]),
            1 => { let __c1 = { let __args = []; api::workspace(h, &__args) }; let __c2 = scope[0].clone(); Value::Bool(__c1.eq(&__c2)) },
            2 => scope[0].clone().add(&Value::Int(1)),
            3 => { let __args = []; api::focused_title(h, &__args) },
            4 => { let __args = [Value::from("%H:%M")]; api::time(h, &__args) },
            5 => { let __args = []; api::date(h, &__args) },
            6 => self.mem_used.clone(),
            7 => self.mem_total.clone(),
            8 => { let __args = []; api::uptime(h, &__args) },
            9 => self.mem_percent.clone(),
            10 => self.mem_percent.clone(),
            11 => { let __args = [Value::from("quick")]; api::is_open(h, &__args) },
            12 => { let __args = [Value::from("power")]; api::is_open(h, &__args) },
            13 => self.volume.clone(),
            14 => { let __c1 = self.accent.clone(); let __c2 = Value::from("#8b5cf6"); Value::Bool(__c1.eq(&__c2)) },
            15 => { let __c1 = self.accent.clone(); let __c2 = Value::from("#ff7a59"); Value::Bool(__c1.eq(&__c2)) },
            16 => { let __c1 = self.accent.clone(); let __c2 = Value::from("#14b8a6"); Value::Bool(__c1.eq(&__c2)) },
            17 => { let __c1 = self.accent.clone(); let __c2 = Value::from("#3b82f6"); Value::Bool(__c1.eq(&__c2)) },
            18 => { let __c1 = self.accent.clone(); let __c2 = Value::from("#f43f5e"); Value::Bool(__c1.eq(&__c2)) },
            19 => { let __args = [Value::from("%H:%M:%S")]; api::time(h, &__args) },
            20 => { let __o = { let __args = [Value::from("%A, %e %B %Y")]; api::time(h, &__args) }; let __args = []; __o.method("capitalize", &__args) },
            _ => Value::None,
        }
    }

    fn run(&mut self, handler: HandlerId, h: &mut Host, scope: &[Value]) {
        match handler {
            0 => {
                self.hello(h);
            }
            1 => {
                self.refresh(h);
            }
            2 => {
                self.close(h);
            }
            3 => {
                self.first(h);
            }
            4 => {
                self.second(h);
            }
            5 => {
                self.third(h);
            }
            6 => {
                self.fourth(h);
            }
            7 => {
            let _ = { let __args = [Value::from("launcher")]; api::toggle(h, &__args) };
            }
            8 => {
            let _ = { let __args = [scope[0].clone()]; api::switch_workspace(h, &__args) };
            }
            9 => {
            let _ = { let __args = [Value::from("calendar")]; api::toggle(h, &__args) };
            }
            10 => {
            let _ = { let __args = [Value::from("quick")]; api::toggle(h, &__args) };
            }
            11 => {
            let _ = { let __args = [Value::from("power")]; api::toggle(h, &__args) };
            }
            12 => {
            let _ = { let __args = [self.dark.clone()]; api::set_dark(h, &__args) };
            }
            13 => {
            let _ = { let __a0 = Value::from("#8b5cf6"); self.pick(h, __a0) };
            }
            14 => {
            let _ = { let __a0 = Value::from("#ff7a59"); self.pick(h, __a0) };
            }
            15 => {
            let _ = { let __a0 = Value::from("#14b8a6"); self.pick(h, __a0) };
            }
            16 => {
            let _ = { let __a0 = Value::from("#3b82f6"); self.pick(h, __a0) };
            }
            17 => {
            let _ = { let __a0 = Value::from("#f43f5e"); self.pick(h, __a0) };
            }
            18 => {
            let _ = self.next_wallpaper(h);
            }
            19 => {
            let _ = { let __args = [Value::from("reboot")]; api::power(h, &__args) };
            }
            20 => {
            let _ = { let __args = [Value::from("poweroff")]; api::power(h, &__args) };
            }
            _ => {}
        }
    }

    fn get(&self, var: VarId) -> Value {
        match var {
            0 => self.dark.clone(),
            1 => self.volume.clone(),
            2 => self.draft.clone(),
            3 => self.notes.clone(),
            4 => self.accent.clone(),
            5 => self.mem_used.clone(),
            6 => self.mem_total.clone(),
            7 => self.mem_percent.clone(),
            8 => self.wallpapers.clone(),
            9 => self.wallpaper_index.clone(),
            10 => self.WORKSPACE_COUNT.clone(),
            _ => Value::None,
        }
    }

    fn set(&mut self, var: VarId, value: Value) {
        match var {
            0 => self.dark = value,
            1 => self.volume = value,
            2 => self.draft = value,
            3 => self.notes = value,
            4 => self.accent = value,
            5 => self.mem_used = value,
            6 => self.mem_total = value,
            7 => self.mem_percent = value,
            8 => self.wallpapers = value,
            9 => self.wallpaper_index = value,
            10 => self.WORKSPACE_COUNT = value,
            _ => {}
        }
    }
}
