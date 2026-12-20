//! Tekst dla `xore explain E0101`: pełne wyjaśnienie błędu z przykładami.

use crate::codes::{ErrorCode, lookup};
use crate::highlight::Highlight;
use crate::render::Renderer;
use crate::style::Style;
use crate::text::{dedent, wrap};

/// Szerokość, do której łamany jest tekst wyjaśnień.
const TEXT_WIDTH: usize = 76;
const INDENT: &str = "    ";

impl Renderer<'_> {
    pub fn render_explanation(&self, code: &ErrorCode) -> String {
        let explanation = &code.explanation;
        let mut out = String::new();

        // E0101: missing semicolon
        out += &self
            .painter
            .paint(&format!("{}: {}", code.code, code.title), Style::Bold);
        out += "\n\n";

        for line in wrap(explanation.summary, TEXT_WIDTH) {
            out += &format!("{line}\n");
        }

        out += &self.section("Erroneous code");
        for line in dedent(explanation.erroneous) {
            // Błędny kod jest przygaszony, a napisy w nim czerwone.
            let painted = self
                .painter
                .paint_code(line, self.highlighter, |kind| match kind {
                    Some(Highlight::String) => Style::BadString,
                    _ => Style::Dim,
                });
            out += &format!("{INDENT}{painted}\n");
        }

        out += &self.section("Why this happens");
        for line in wrap(explanation.why, TEXT_WIDTH - INDENT.len()) {
            out += &format!("{INDENT}{line}\n");
        }

        out += &self.section("How to fix");
        for line in dedent(explanation.fix) {
            // Poprawiony kod jest zielony, komentarze przygaszone.
            let painted = self
                .painter
                .paint_code(line, self.highlighter, |kind| match kind {
                    Some(Highlight::Comment) => Style::Dim,
                    _ => Style::Suggestion,
                });
            out += &format!("{INDENT}{painted}\n");
        }

        if !explanation.see_also.is_empty() {
            out += &self.section("See also");
            let references: Vec<String> = explanation
                .see_also
                .iter()
                .map(|other| {
                    let title = lookup(other).map_or("", |code| code.title);
                    format!("{} ({title})", self.painter.paint(other, Style::Code))
                })
                .collect();
            out += &format!("{INDENT}{}\n", references.join(", "));
        }

        out
    }

    fn section(&self, title: &str) -> String {
        format!("\n{}\n", self.painter.paint(title, Style::Bold))
    }
}
