// Wygenerowane przez KosixOS Studio z projektu aurora/ — zmiany wprowadzaj w projekcie.

#![allow(unused_mut, unused_variables, unused_assignments, unreachable_code, unused_parens, non_snake_case, clippy::all)]

use sys_studio::prelude::*;

pub struct Logic {
    pub dark: Value,
    pub volume: Value,
    pub VOLUME_FILE: Value,
    pub MUTE_FILE: Value,
    pub muted: Value,
    pub sound_ok: Value,
    pub volume_icon: Value,
    pub net_up: Value,
    pub net_icon: Value,
    pub net_text: Value,
    pub net_list: Value,
    pub bt_state: Value,
    pub bt_text: Value,
    pub battery_present: Value,
    pub battery: Value,
    pub battery_text: Value,
    pub BATTERY_STATES: Value,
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
        Logic { dark: Value::None, volume: Value::None, VOLUME_FILE: Value::None, MUTE_FILE: Value::None, muted: Value::None, sound_ok: Value::None, volume_icon: Value::None, net_up: Value::None, net_icon: Value::None, net_text: Value::None, net_list: Value::None, bt_state: Value::None, bt_text: Value::None, battery_present: Value::None, battery: Value::None, battery_text: Value::None, BATTERY_STATES: Value::None, accent: Value::None, mem_used: Value::None, mem_total: Value::None, mem_percent: Value::None, wallpapers: Value::None, wallpaper_index: Value::None, WORKSPACE_COUNT: Value::None }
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

    fn _read_volume(&mut self, h: &mut Host) -> Value {
        let mut level = Value::None;
        let mut mute = Value::None;
        level = { let __args = [self.VOLUME_FILE.clone()]; api::read_file(h, &__args) };
        self.sound_ok = { let __c1 = level.clone(); let __c2 = Value::None; Value::Bool(!__c1.eq(&__c2)) };
        if { let __b3 = level.clone(); if __b3.truthy() { { let __o = { let __o = level.clone(); let __args = []; __o.method("strip", &__args) }; let __args = []; __o.method("isdigit", &__args) } } else { __b3 } }.truthy() {
            self.volume = { let __a0 = builtins::int(&[{ let __o = level.clone(); let __args = []; __o.method("strip", &__args) }]); let __a1 = Value::Int(0); let __a2 = Value::Int(100); self._clamp(h, __a0, __a1, __a2) };
        }
        mute = { let __args = [self.MUTE_FILE.clone()]; api::read_file(h, &__args) };
        self.muted = { let __b8 = { let __c4 = mute.clone(); let __c5 = Value::None; Value::Bool(!__c4.eq(&__c5)) }; if __b8.truthy() { { let __c6 = { let __o = mute.clone(); let __args = []; __o.method("strip", &__args) }; let __c7 = Value::from("1"); Value::Bool(__c6.eq(&__c7)) } } else { __b8 } };
        let _ = self._volume_icon(h);
        Value::None
    }

    fn _volume_icon(&mut self, h: &mut Host) -> Value {
        if { let __b3 = self.muted.clone(); if __b3.truthy() { __b3 } else { { let __c1 = self.volume.clone(); let __c2 = Value::Int(0); Value::Bool(__c1.eq(&__c2)) } } }.truthy() {
            self.volume_icon = Value::from("volume-mute");
        } else if { let __c4 = self.volume.clone(); let __c5 = Value::Int(50); Value::Bool(__c4.lt(&__c5)) }.truthy() {
            self.volume_icon = Value::from("volume-low");
        } else {
            self.volume_icon = Value::from("volume");
        }
        Value::None
    }

    fn _iface(&mut self, h: &mut Host, mut line: Value) -> Value {
        let mut address = Value::None;
        let mut detail = Value::None;
        let mut f = Value::None;
        let mut icon = Value::None;
        let mut link = Value::None;
        let mut name = Value::None;
        let mut title = Value::None;
        f = { let mut __out1 = Vec::new(); for __item2 in { let __o = line.clone(); let __args = [Value::from("  ")]; __o.method("split", &__args) }.iter() { let __x_3 = __item2.clone(); if !{ let __o = __x_3.clone(); let __args = []; __o.method("strip", &__args) }.truthy() { continue; } __out1.push({ let __o = __x_3.clone(); let __args = []; __o.method("strip", &__args) }); } Value::list(__out1) };
        if { let __b8 = { let __c4 = builtins::len(&[f.clone()]); let __c5 = Value::Int(6); Value::Bool(__c4.lt(&__c5)) }; if __b8.truthy() { __b8 } else { { let __c6 = f.clone().index(&Value::Int(0)); let __c7 = Value::from("lo"); Value::Bool(__c6.eq(&__c7)) } } }.truthy() {
            return Value::None;
        }
        name = f.clone().index(&Value::Int(0));
        link = { let __c9 = Value::from("up"); let __c10 = f.clone().index(&Value::Int(4)); Value::Bool(__c10.contains(&__c9)) };
        address = if { let __o = f.clone().index(&Value::Int(5)).slice(&Value::None, &Value::Int(1)); let __args = []; __o.method("isdigit", &__args) }.truthy() { f.clone().index(&Value::Int(5)) } else { Value::from("") };
        if { let __o = name.clone(); let __args = [Value::from("usb")]; __o.method("startswith", &__args) }.truthy() {
            if link.clone().not().truthy() {
                return Value::None;
            }
            icon = Value::from("usb");
            title = Value::from("Tethering USB (").add(&name.clone()).add(&Value::from(")"));
        } else if { let __o = name.clone(); let __args = [Value::from("wlan")]; __o.method("startswith", &__args) }.truthy() {
            icon = Value::from("wifi");
            title = Value::from("Wi-Fi (").add(&name.clone()).add(&Value::from(")"));
        } else {
            icon = Value::from("ethernet");
            title = Value::from("Ethernet (").add(&name.clone()).add(&Value::from(")"));
        }
        if link.clone().not().truthy() {
            detail = Value::from("Kabel odłączony");
        } else if address.clone().truthy() {
            detail = address.clone().add(&Value::from(" · ")).add(&f.clone().index(&Value::Int(2)));
        } else {
            detail = Value::from("Pobieranie adresu…");
        }
        return Value::dict(vec![(Value::from("name"), name.clone()), (Value::from("icon"), icon.clone()), (Value::from("title"), title.clone()), (Value::from("detail"), detail.clone()), (Value::from("up"), { let __b13 = link.clone(); if __b13.truthy() { { let __c11 = address.clone(); let __c12 = Value::from(""); Value::Bool(__c11.ne(&__c12)) } } else { __b13 } })]);
        Value::None
    }

    fn _read_network(&mut self, h: &mut Host) -> Value {
        let mut entry = Value::None;
        let mut found = Value::None;
        let mut line = Value::None;
        let mut online = Value::None;
        let mut text = Value::None;
        text = { let __b1 = { let __args = [Value::from("net:/interfaces")]; api::read_file(h, &__args) }; if __b1.truthy() { __b1 } else { Value::from("") } };
        found = Value::list(vec![]);
        for __item2 in { let __o = text.clone(); let __args = []; __o.method("splitlines", &__args) }.iter() {
            line = __item2;
            if { let __c3 = Value::from("@"); let __c4 = line.clone(); Value::Bool(__c4.contains(&__c3)) }.truthy() {
                continue;
            }
            entry = { let __a0 = line.clone(); self._iface(h, __a0) };
            if entry.clone().truthy() {
                let _ = { let __o = found.clone(); let __args = [entry.clone()]; __o.method("append", &__args) };
            }
        }
        self.net_list = found.clone();
        online = { let mut __out5 = Vec::new(); for __item6 in found.clone().iter() { let __n_7 = __item6.clone(); if !__n_7.clone().index(&Value::from("up")).truthy() { continue; } __out5.push(__n_7.clone()); } Value::list(__out5) };
        self.net_up = { let __c8 = builtins::len(&[online.clone()]); let __c9 = Value::Int(0); Value::Bool(__c8.gt(&__c9)) };
        if self.net_up.clone().truthy() {
            self.net_icon = online.clone().index(&Value::Int(0)).index(&Value::from("icon"));
            self.net_text = online.clone().index(&Value::Int(0)).index(&Value::from("title")).add(&Value::from(" · ")).add(&{ let __o = online.clone().index(&Value::Int(0)).index(&Value::from("detail")); let __args = [Value::from(" · ")]; __o.method("split", &__args) }.index(&Value::Int(0)));
        } else {
            self.net_icon = if found.clone().truthy() { found.clone().index(&Value::Int(0)).index(&Value::from("icon")) } else { Value::from("ethernet") };
            self.net_text = Value::from("Brak połączenia");
        }
        Value::None
    }

    fn _field(&mut self, h: &mut Host, mut text: Value, mut key: Value) -> Value {
        let mut line = Value::None;
        for __item1 in { let __o = text.clone(); let __args = []; __o.method("splitlines", &__args) }.iter() {
            line = __item1;
            if { let __o = line.clone(); let __args = [key.clone().add(&Value::from(":"))]; __o.method("startswith", &__args) }.truthy() {
                return { let __o = line.clone().slice(&builtins::len(&[key.clone()]).add(&Value::Int(1)), &Value::None); let __args = []; __o.method("strip", &__args) };
            }
        }
        return Value::from("");
        Value::None
    }

    fn _read_bluetooth(&mut self, h: &mut Host) -> Value {
        let mut status = Value::None;
        status = { let __b1 = { let __args = [Value::from("bt:/status")]; api::read_file(h, &__args) }; if __b1.truthy() { __b1 } else { Value::from("") } };
        self.bt_state = { let __b2 = { let __a0 = status.clone(); let __a1 = Value::from("state"); self._field(h, __a0, __a1) }; if __b2.truthy() { __b2 } else { Value::from("none") } };
        if { let __c3 = self.bt_state.clone(); let __c4 = Value::from("ready"); Value::Bool(__c3.eq(&__c4)) }.truthy() {
            self.bt_text = Value::from("Włączony · ").add(&{ let __a0 = status.clone(); let __a1 = Value::from("address"); self._field(h, __a0, __a1) });
            if { let __c5 = { let __a0 = status.clone(); let __a1 = Value::from("scanning"); self._field(h, __a0, __a1) }; let __c6 = Value::from("yes"); Value::Bool(__c5.eq(&__c6)) }.truthy() {
                self.bt_text = Value::from("Szukanie urządzeń…");
            }
        } else if { let __c7 = self.bt_state.clone(); let __c8 = Value::from("needs-firmware"); Value::Bool(__c7.eq(&__c8)) }.truthy() {
            self.bt_text = Value::from("Adapter wymaga firmware producenta");
        } else if { let __c9 = self.bt_state.clone(); let __c10 = Value::from("starting"); Value::Bool(__c9.eq(&__c10)) }.truthy() {
            self.bt_text = Value::from("Uruchamianie…");
        } else {
            self.bt_text = Value::from("Adapter nie odpowiada");
        }
        Value::None
    }

    fn _read_battery(&mut self, h: &mut Host) -> Value {
        let mut percent = Value::None;
        let mut state = Value::None;
        let mut text = Value::None;
        text = { let __args = [Value::from("sys:/battery")]; api::read_file(h, &__args) };
        percent = { let __a0 = { let __b1 = text.clone(); if __b1.truthy() { __b1 } else { Value::from("") } }; let __a1 = Value::from("percent"); self._field(h, __a0, __a1) };
        self.battery_present = { let __o = percent.clone(); let __args = []; __o.method("isdigit", &__args) };
        if self.battery_present.clone().truthy() {
            self.battery = { let __a0 = builtins::int(&[percent.clone()]); let __a1 = Value::Int(0); let __a2 = Value::Int(100); self._clamp(h, __a0, __a1, __a2) };
            state = { let __a0 = text.clone(); let __a1 = Value::from("state"); self._field(h, __a0, __a1) };
            self.battery_text = { let __o = self.BATTERY_STATES.clone(); let __args = [state.clone(), Value::from("Bateria")]; __o.method("get", &__args) }.add(&Value::from(" · ")).add(&builtins::str(&[self.battery.clone()])).add(&Value::from("%"));
        }
        Value::None
    }

    fn hello(&mut self, h: &mut Host) -> Value {
        let _ = self._sync_theme(h);
        let _ = self._read_volume(h);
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
        let _ = self._read_volume(h);
        let _ = self._read_network(h);
        let _ = self._read_bluetooth(h);
        let _ = self._read_battery(h);
        Value::None
    }

    fn set_volume(&mut self, h: &mut Host, mut py_value: Value) -> Value {
        self.volume = { let __a0 = builtins::int(&[py_value.clone()]); let __a1 = Value::Int(0); let __a2 = Value::Int(100); self._clamp(h, __a0, __a1, __a2) };
        let _ = { let __args = [self.VOLUME_FILE.clone(), builtins::str(&[self.volume.clone()])]; api::write_file(h, &__args) };
        if { let __b3 = self.muted.clone(); if __b3.truthy() { { let __c1 = self.volume.clone(); let __c2 = Value::Int(0); Value::Bool(__c1.gt(&__c2)) } } else { __b3 } }.truthy() {
            let _ = { let __a0 = Value::Bool(false); self.set_mute(h, __a0) };
        }
        let _ = self._volume_icon(h);
        Value::None
    }

    fn set_mute(&mut self, h: &mut Host, mut py_value: Value) -> Value {
        self.muted = builtins::bool(&[py_value.clone()]);
        let _ = { let __args = [self.MUTE_FILE.clone(), if self.muted.clone().truthy() { Value::from("1") } else { Value::from("0") }]; api::write_file(h, &__args) };
        let _ = self._volume_icon(h);
        Value::None
    }

    fn bt_scan(&mut self, h: &mut Host) -> Value {
        let _ = { let __args = [Value::from("bt:/ctl"), Value::from("scan")]; api::write_file(h, &__args) };
        let _ = self._read_bluetooth(h);
        Value::None
    }

    fn open_settings(&mut self, h: &mut Host, mut page: Value) -> Value {
        let _ = { let __args = [Value::from("network")]; api::hide(h, &__args) };
        let _ = { let __args = [Value::from("power")]; api::hide(h, &__args) };
        let _ = { let __args = [Value::from("ustawienia"), page.clone()]; api::launch(h, &__args) };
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
        self.VOLUME_FILE = Value::from("audio:volume");
        self.MUTE_FILE = Value::from("audio:mute");
        self.muted = Value::Bool(false);
        self.sound_ok = Value::Bool(true);
        self.volume_icon = Value::from("volume");
        self.net_up = Value::Bool(false);
        self.net_icon = Value::from("ethernet");
        self.net_text = Value::from("Brak połączenia");
        self.net_list = Value::list(vec![]);
        self.bt_state = Value::from("none");
        self.bt_text = Value::from("");
        self.battery_present = Value::Bool(false);
        self.battery = Value::Int(0);
        self.battery_text = Value::from("");
        self.BATTERY_STATES = Value::dict(vec![(Value::from("charging"), Value::from("Ładowanie")), (Value::from("discharging"), Value::from("Na baterii")), (Value::from("full"), Value::from("Naładowana"))]);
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
            11 => { let __args = [Value::from("network")]; api::is_open(h, &__args) },
            12 => self.net_text.clone(),
            13 => self.net_icon.clone(),
            14 => self.net_up.clone(),
            15 => self.net_icon.clone(),
            16 => self.net_up.clone().not(),
            17 => { let __c1 = self.bt_state.clone(); let __c2 = Value::from("none"); Value::Bool(__c1.ne(&__c2)) },
            18 => { let __args = [Value::from("network")]; api::is_open(h, &__args) },
            19 => self.bt_text.clone(),
            20 => { let __c1 = self.bt_state.clone(); let __c2 = Value::from("ready"); Value::Bool(__c1.eq(&__c2)) },
            21 => { let __c1 = self.bt_state.clone(); let __c2 = Value::from("ready"); Value::Bool(__c1.ne(&__c2)) },
            22 => { let __args = [Value::from("sound")]; api::is_open(h, &__args) },
            23 => self.volume.clone(),
            24 => if self.muted.clone().truthy() { Value::from(" (wyciszone)") } else { Value::from("") },
            25 => self.volume_icon.clone(),
            26 => self.battery_present.clone(),
            27 => { let __args = [Value::from("battery")]; api::is_open(h, &__args) },
            28 => self.battery_text.clone(),
            29 => self.battery.clone(),
            30 => { let __args = [Value::from("quick")]; api::is_open(h, &__args) },
            31 => { let __args = [Value::from("power")]; api::is_open(h, &__args) },
            32 => { let __c1 = self.accent.clone(); let __c2 = Value::from("#8b5cf6"); Value::Bool(__c1.eq(&__c2)) },
            33 => { let __c1 = self.accent.clone(); let __c2 = Value::from("#ff7a59"); Value::Bool(__c1.eq(&__c2)) },
            34 => { let __c1 = self.accent.clone(); let __c2 = Value::from("#14b8a6"); Value::Bool(__c1.eq(&__c2)) },
            35 => { let __c1 = self.accent.clone(); let __c2 = Value::from("#3b82f6"); Value::Bool(__c1.eq(&__c2)) },
            36 => { let __c1 = self.accent.clone(); let __c2 = Value::from("#f43f5e"); Value::Bool(__c1.eq(&__c2)) },
            37 => self.net_icon.clone(),
            38 => self.net_text.clone(),
            39 => self.net_list.clone(),
            40 => scope[0].clone().index(&Value::from("icon")),
            41 => scope[0].clone().index(&Value::from("title")),
            42 => scope[0].clone().index(&Value::from("detail")),
            43 => scope[0].clone().index(&Value::from("up")),
            44 => scope[0].clone().index(&Value::from("up")).not(),
            45 => { let __c1 = builtins::len(&[self.net_list.clone()]); let __c2 = Value::Int(0); Value::Bool(__c1.eq(&__c2)) },
            46 => { let __c1 = self.bt_state.clone(); let __c2 = Value::from("none"); Value::Bool(__c1.ne(&__c2)) },
            47 => self.bt_text.clone(),
            48 => { let __c1 = self.bt_state.clone(); let __c2 = Value::from("ready"); Value::Bool(__c1.eq(&__c2)) },
            49 => self.volume_icon.clone(),
            50 => self.volume.clone(),
            51 => self.sound_ok.clone().not(),
            52 => self.battery.clone(),
            53 => self.battery.clone(),
            54 => self.battery_text.clone(),
            55 => { let __args = []; api::uptime(h, &__args) },
            56 => { let __args = [Value::from("%H:%M:%S")]; api::time(h, &__args) },
            57 => { let __o = { let __args = [Value::from("%A, %e %B %Y")]; api::time(h, &__args) }; let __args = []; __o.method("capitalize", &__args) },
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
            let _ = { let __args = [Value::from("network")]; api::toggle(h, &__args) };
            }
            11 => {
            let _ = { let __args = [Value::from("network")]; api::toggle(h, &__args) };
            }
            12 => {
            let _ = { let __args = [Value::from("sound")]; api::toggle(h, &__args) };
            }
            13 => {
            let _ = { let __a0 = self.muted.clone().not(); self.set_mute(h, __a0) };
            }
            14 => {
            let _ = { let __args = [Value::from("battery")]; api::toggle(h, &__args) };
            }
            15 => {
            let _ = { let __args = [Value::from("quick")]; api::toggle(h, &__args) };
            }
            16 => {
            let _ = { let __args = [Value::from("power")]; api::toggle(h, &__args) };
            }
            17 => {
            let _ = { let __args = [self.dark.clone()]; api::set_dark(h, &__args) };
            }
            18 => {
            let _ = { let __a0 = Value::from("#8b5cf6"); self.pick(h, __a0) };
            }
            19 => {
            let _ = { let __a0 = Value::from("#ff7a59"); self.pick(h, __a0) };
            }
            20 => {
            let _ = { let __a0 = Value::from("#14b8a6"); self.pick(h, __a0) };
            }
            21 => {
            let _ = { let __a0 = Value::from("#3b82f6"); self.pick(h, __a0) };
            }
            22 => {
            let _ = { let __a0 = Value::from("#f43f5e"); self.pick(h, __a0) };
            }
            23 => {
            let _ = self.next_wallpaper(h);
            }
            24 => {
            let _ = self.bt_scan(h);
            }
            25 => {
            let _ = { let __a0 = Value::from("siec"); self.open_settings(h, __a0) };
            }
            26 => {
            let _ = { let __a0 = self.volume.clone(); self.set_volume(h, __a0) };
            }
            27 => {
            let _ = { let __a0 = self.muted.clone(); self.set_mute(h, __a0) };
            }
            28 => {
            let _ = { let __args = [Value::from("muzyka")]; api::launch(h, &__args) };
            }
            29 => {
            let _ = { let __a0 = Value::from("system"); self.open_settings(h, __a0) };
            }
            30 => {
            let _ = { let __args = [Value::from("reboot")]; api::power(h, &__args) };
            }
            31 => {
            let _ = { let __args = [Value::from("poweroff")]; api::power(h, &__args) };
            }
            _ => {}
        }
    }

    fn get(&self, var: VarId) -> Value {
        match var {
            0 => self.dark.clone(),
            1 => self.volume.clone(),
            2 => self.VOLUME_FILE.clone(),
            3 => self.MUTE_FILE.clone(),
            4 => self.muted.clone(),
            5 => self.sound_ok.clone(),
            6 => self.volume_icon.clone(),
            7 => self.net_up.clone(),
            8 => self.net_icon.clone(),
            9 => self.net_text.clone(),
            10 => self.net_list.clone(),
            11 => self.bt_state.clone(),
            12 => self.bt_text.clone(),
            13 => self.battery_present.clone(),
            14 => self.battery.clone(),
            15 => self.battery_text.clone(),
            16 => self.BATTERY_STATES.clone(),
            17 => self.accent.clone(),
            18 => self.mem_used.clone(),
            19 => self.mem_total.clone(),
            20 => self.mem_percent.clone(),
            21 => self.wallpapers.clone(),
            22 => self.wallpaper_index.clone(),
            23 => self.WORKSPACE_COUNT.clone(),
            _ => Value::None,
        }
    }

    fn set(&mut self, var: VarId, value: Value) {
        match var {
            0 => self.dark = value,
            1 => self.volume = value,
            2 => self.VOLUME_FILE = value,
            3 => self.MUTE_FILE = value,
            4 => self.muted = value,
            5 => self.sound_ok = value,
            6 => self.volume_icon = value,
            7 => self.net_up = value,
            8 => self.net_icon = value,
            9 => self.net_text = value,
            10 => self.net_list = value,
            11 => self.bt_state = value,
            12 => self.bt_text = value,
            13 => self.battery_present = value,
            14 => self.battery = value,
            15 => self.battery_text = value,
            16 => self.BATTERY_STATES = value,
            17 => self.accent = value,
            18 => self.mem_used = value,
            19 => self.mem_total = value,
            20 => self.mem_percent = value,
            21 => self.wallpapers = value,
            22 => self.wallpaper_index = value,
            23 => self.WORKSPACE_COUNT = value,
            _ => {}
        }
    }
}
