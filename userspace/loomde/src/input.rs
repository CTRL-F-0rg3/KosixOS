pub use term::keys::{Key, KeyEvent, Mods};

pub fn from_wire(k: &wire::Key) -> KeyEvent {
    let m = k.mods;
    let mods = Mods {
        shift: m & wire::MOD_SHIFT != 0,
        ctrl: m & wire::MOD_CTRL != 0,
        alt: m & wire::MOD_ALT != 0,
        altgr: m & wire::MOD_ALTGR != 0,
        logo: m & wire::MOD_LOGO != 0,
        caps: m & wire::MOD_CAPS != 0,
    };
    KeyEvent { key: Key::from_usage(k.usage), usage: k.usage, pressed: k.pressed, repeat: k.repeat, text: k.text, mods }
}

pub fn usage_of(name: &str) -> Option<u16> {
    (0u16..=0xE7).find(|&u| Key::from_usage(u).name() == name)
}
