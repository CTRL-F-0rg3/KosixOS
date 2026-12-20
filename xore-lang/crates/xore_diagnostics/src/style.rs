//! Kolory w terminalu (kody ANSI).

use crate::highlight::{Highlight, Highlighter};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Style {
    Plain,
    Bold,
    Dim,
    /// `error`, `^^^` i opis głównego błędu
    Error,
    /// `-->`, `|`, numery linii, `---` przy pomocniczych podkreśleniach
    Accent,
    /// kod w podpowiedziach
    Suggestion,
    /// kody błędów, np. `E0012`
    Code,
    // kolorowanie składni
    Keyword,
    Type,
    String,
    Number,
    Comment,
    /// napisy w błędnym przykładzie w `xore explain`
    BadString,
}

impl Style {
    fn ansi(self) -> &'static str {
        match self {
            Style::Plain => "",
            Style::Bold => "1",
            Style::Dim => "2",
            Style::Error => "1;31",
            Style::Accent => "1;34",
            Style::Suggestion => "32",
            Style::Code => "33",
            Style::Keyword => "35",
            Style::Type => "36",
            Style::String => "32",
            Style::Number => "33",
            Style::Comment => "2",
            Style::BadString => "31",
        }
    }
}

/// Nakłada kolory na tekst, jeśli są włączone.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Painter {
    pub enabled: bool,
}

impl Painter {
    pub fn paint(&self, text: &str, style: Style) -> String {
        if !self.enabled || style == Style::Plain || text.is_empty() {
            return text.to_string();
        }
        format!("\x1b[{}m{text}\x1b[0m", style.ansi())
    }

    /// Koloruje linię kodu. `palette` mówi, jakiego stylu użyć dla każdego rodzaju fragmentu
    /// (`None` = zwykły tekst między wyróżnionymi fragmentami).
    pub fn paint_code(
        &self,
        line: &str,
        highlighter: Option<&dyn Highlighter>,
        palette: impl Fn(Option<Highlight>) -> Style,
    ) -> String {
        let regions = match highlighter {
            Some(highlighter) if self.enabled => highlighter.highlight(line),
            _ => Vec::new(),
        };

        let mut output = String::new();
        let mut position = 0;
        for (range, kind) in regions {
            if range.start < position || range.end > line.len() {
                continue; // zabezpieczenie przed nakładającymi się fragmentami
            }
            output += &self.paint(&line[position..range.start], palette(None));
            output += &self.paint(&line[range.clone()], palette(Some(kind)));
            position = range.end;
        }
        output += &self.paint(&line[position..], palette(None));
        output
    }
}

/// Zwykłe kolory składni, używane w liniach kodu przy błędach.
pub(crate) fn syntax_palette(kind: Option<Highlight>) -> Style {
    match kind {
        None => Style::Plain,
        Some(Highlight::Keyword) => Style::Keyword,
        Some(Highlight::Type) => Style::Type,
        Some(Highlight::String) => Style::String,
        Some(Highlight::Number) => Style::Number,
        Some(Highlight::Comment) => Style::Comment,
    }
}
