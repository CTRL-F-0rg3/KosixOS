use eframe::egui;
use servo::{Key, Modifiers, NamedKey};

/// Keys that have no text of their own; text arrives as `egui::Event::Text`.
pub fn named(key: egui::Key) -> Option<Key> {
    use egui::Key as K;
    let named = match key {
        K::Enter => NamedKey::Enter,
        K::Escape => NamedKey::Escape,
        K::Backspace => NamedKey::Backspace,
        K::Tab => NamedKey::Tab,
        K::Insert => NamedKey::Insert,
        K::Delete => NamedKey::Delete,
        K::Home => NamedKey::Home,
        K::End => NamedKey::End,
        K::PageUp => NamedKey::PageUp,
        K::PageDown => NamedKey::PageDown,
        K::ArrowLeft => NamedKey::ArrowLeft,
        K::ArrowRight => NamedKey::ArrowRight,
        K::ArrowUp => NamedKey::ArrowUp,
        K::ArrowDown => NamedKey::ArrowDown,
        _ => return None,
    };
    Some(Key::Named(named))
}

/// Ctrl+letter produces no text event, so the letter is rebuilt for pages
/// (Ctrl+A, Ctrl+C, Ctrl+V in forms).
pub fn letter(key: egui::Key) -> Option<Key> {
    use egui::Key as K;
    const LETTERS: [egui::Key; 26] = [K::A, K::B, K::C, K::D, K::E, K::F, K::G, K::H, K::I, K::J, K::K, K::L, K::M, K::N, K::O, K::P, K::Q, K::R, K::S, K::T, K::U, K::V, K::W, K::X, K::Y, K::Z];
    let i = LETTERS.iter().position(|&k| k == key)?;
    Some(Key::Character(((b'a' + i as u8) as char).to_string()))
}

pub fn modifiers(m: egui::Modifiers) -> Modifiers {
    let mut out = Modifiers::empty();
    out.set(Modifiers::CONTROL, m.ctrl);
    out.set(Modifiers::SHIFT, m.shift);
    out.set(Modifiers::ALT, m.alt);
    out
}
