//! Kursor: czyta tekst znak po znaku i pamięta bieżącą pozycję (w bajtach).

pub(crate) struct Cursor<'a> {
    text: &'a str,
    pos: usize,
}

impl<'a> Cursor<'a> {
    pub fn new(text: &'a str) -> Self {
        Cursor { text, pos: 0 }
    }

    /// Bieżąca pozycja w bajtach od początku pliku.
    pub fn pos(&self) -> usize {
        self.pos
    }

    /// Tekst od bieżącej pozycji do końca pliku.
    pub fn rest(&self) -> &'a str {
        &self.text[self.pos..]
    }

    /// Tekst od pozycji `start` do bieżącej.
    pub fn slice_from(&self, start: usize) -> &'a str {
        &self.text[start..self.pos]
    }

    /// Bieżący znak, bez przesuwania kursora.
    pub fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    /// Znak `n` pozycji dalej (`peek_nth(0)` to to samo co `peek()`).
    pub fn peek_nth(&self, n: usize) -> Option<char> {
        self.rest().chars().nth(n)
    }

    /// Zwraca bieżący znak i przesuwa kursor za niego.
    pub fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    /// Jeśli bieżący znak to `expected`, pobiera go i zwraca `true`.
    pub fn eat(&mut self, expected: char) -> bool {
        self.eat_str(expected.encode_utf8(&mut [0; 4]))
    }

    /// Jeśli tekst w tym miejscu zaczyna się od `expected`, pobiera go i zwraca `true`.
    pub fn eat_str(&mut self, expected: &str) -> bool {
        if self.rest().starts_with(expected) {
            self.pos += expected.len();
            true
        } else {
            false
        }
    }

    /// Pobiera kolejne znaki, dopóki spełniają warunek.
    pub fn eat_while(&mut self, mut condition: impl FnMut(char) -> bool) {
        while let Some(c) = self.peek() {
            if !condition(c) {
                break;
            }
            self.pos += c.len_utf8();
        }
    }
}
