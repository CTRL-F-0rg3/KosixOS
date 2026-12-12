use servo::{Key, NamedKey};
use sys_app::wire;

pub fn translate(key: &wire::Key) -> Option<Key> {
    let named = match key.usage {
        0x28 | 0x58 => NamedKey::Enter,
        0x29 => NamedKey::Escape,
        0x2A => NamedKey::Backspace,
        0x2B => NamedKey::Tab,
        0x4A => NamedKey::Home,
        0x4B => NamedKey::PageUp,
        0x4C => NamedKey::Delete,
        0x4D => NamedKey::End,
        0x4E => NamedKey::PageDown,
        0x4F => NamedKey::ArrowRight,
        0x50 => NamedKey::ArrowLeft,
        0x51 => NamedKey::ArrowDown,
        0x52 => NamedKey::ArrowUp,
        _ => return key.text.filter(|c| !c.is_control()).map(|c| Key::Character(c.to_string())),
    };
    Some(Key::Named(named))
}
