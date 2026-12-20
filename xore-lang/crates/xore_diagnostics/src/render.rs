//! Wyświetlanie błędów w terminalu, np.:
//!
//! ```text
//! error[E0101]: missing semicolon
//!   --> src/main.xore:3:16
//!     |
//!   2> fn main() -> unit {
//!   3> let a : i32 = 1
//!     |               ^ expected `;` here
//!   4> let b : i32 = 2;
//!     |
//!   = help: end the statement with `;`
//!   = docs: run xore explain E0101 for a detailed explanation
//! ```

use std::collections::BTreeSet;
use std::io::IsTerminal;

use xore_span::{SourceFile, SourceMap};

use crate::diagnostic::{Diagnostic, Label};
use crate::highlight::Highlighter;
use crate::style::{Painter, Style, syntax_palette};

/// Najmniejsza szerokość kolumny z numerami linii, żeby `-->` i `=` miały gdzie się zmieścić.
const MIN_GUTTER_WIDTH: usize = 3;

pub struct Renderer<'a> {
    sources: &'a SourceMap,
    pub(crate) painter: Painter,
    pub(crate) highlighter: Option<&'a dyn Highlighter>,
}

impl<'a> Renderer<'a> {
    /// Renderer bez kolorów. Kolory włącza `colors(true)`.
    pub fn new(sources: &'a SourceMap) -> Self {
        Renderer {
            sources,
            painter: Painter { enabled: false },
            highlighter: None,
        }
    }

    pub fn colors(mut self, enabled: bool) -> Self {
        self.painter.enabled = enabled;
        self
    }

    /// Kolorowanie składni w pokazywanych liniach kodu.
    pub fn highlighter(mut self, highlighter: &'a dyn Highlighter) -> Self {
        self.highlighter = Some(highlighter);
        self
    }

    /// Czy używać kolorów: tylko gdy błędy trafiają do terminala i nie ustawiono `NO_COLOR`.
    pub fn should_use_colors() -> bool {
        std::io::stderr().is_terminal() && std::env::var_os("NO_COLOR").is_none()
    }

    /// Cały komunikat o błędzie, zakończony pustą linią.
    pub fn render(&self, diagnostic: &Diagnostic) -> String {
        let Some(primary) = diagnostic.location() else {
            // Błąd bez miejsca w kodzie: sam nagłówek i opisy.
            return self.header(diagnostic) + &self.footer(diagnostic, MIN_GUTTER_WIDTH);
        };
        let file = self.sources.get(primary.file);
        let location = file.line_col(primary.start);

        let lines = lines_to_show(diagnostic, file);
        let last_line = lines.last().copied().unwrap_or(location.line);
        let width = last_line.to_string().len().max(MIN_GUTTER_WIDTH);

        let mut out = self.header(diagnostic);

        //   --> src/main.xore:3:16
        out += &format!(
            "{}{} {}:{}:{}\n",
            " ".repeat(width - 3),
            self.painter.paint("-->", Style::Accent),
            file.path.display(),
            location.line,
            location.col
        );
        out += &self.empty_gutter(width);

        // linie kodu z podkreśleniami
        let mut previous_line: Option<usize> = None;
        for &line in &lines {
            if previous_line.is_some_and(|previous| line > previous + 1) {
                out += &format!("{}\n", self.painter.paint("...", Style::Accent));
            }
            out += &self.source_line(file, line, width);
            for label in labels_on_line(diagnostic, file, line) {
                out += &self.label_line(file, label, width);
            }
            previous_line = Some(line);
        }
        out += &self.empty_gutter(width);
        out += &self.footer(diagnostic, width);
        out
    }

    /// `error[E0101]: missing semicolon`
    fn header(&self, diagnostic: &Diagnostic) -> String {
        let mut out = self
            .painter
            .paint(&format!("error[{}]", diagnostic.code.code), Style::Error);
        out += &self
            .painter
            .paint(&format!(": {}", diagnostic.title()), Style::Bold);
        out += "\n";
        out
    }

    /// `= note: ...`, `= help: ...`, `= docs: ...`
    fn footer(&self, diagnostic: &Diagnostic, width: usize) -> String {
        let mut out = String::new();
        let indent = " ".repeat(width - 3);
        let equals = self.painter.paint("=", Style::Accent);
        for note in &diagnostic.notes {
            out += &format!(
                "{indent}{equals} {} {note}\n",
                self.painter.paint("note:", Style::Bold)
            );
        }
        for help in &diagnostic.helps {
            out += &format!(
                "{indent}{equals} {} {}",
                self.painter.paint("help:", Style::Bold),
                help.message
            );
            if let Some(code) = &help.code {
                out += &format!(" {}", self.painter.paint(code, Style::Suggestion));
            }
            out += "\n";
        }
        out += &format!(
            "{indent}{equals} {} run xore explain {} for a detailed explanation\n\n",
            self.painter.paint("docs:", Style::Bold),
            self.painter.paint(diagnostic.code.code, Style::Code)
        );

        out
    }

    /// Podsumowanie na końcu kompilacji, np. "error: could not compile `app` due to 2 previous errors".
    pub fn render_summary(&self, error_count: usize, target: &str) -> String {
        let plural = if error_count == 1 { "error" } else { "errors" };
        format!(
            "{}{}\n",
            self.painter.paint("error", Style::Error),
            self.painter.paint(
                &format!(": could not compile `{target}` due to {error_count} previous {plural}"),
                Style::Bold
            )
        )
    }

    // ---------- części komunikatu ----------

    /// `     |`
    fn empty_gutter(&self, width: usize) -> String {
        format!(
            "{}{}\n",
            " ".repeat(width + 1),
            self.painter.paint("|", Style::Accent)
        )
    }

    /// `  12> let x : i32 = 1;`
    fn source_line(&self, file: &SourceFile, line: usize, width: usize) -> String {
        let number = self
            .painter
            .paint(&format!("{line:>width$}>"), Style::Accent);
        let code = self
            .painter
            .paint_code(file.line_text(line), self.highlighter, syntax_palette);
        format!("{number} {code}\n").replace(" \n", "\n")
    }

    /// `     |         ^^^ expected `u8`, found `str``
    fn label_line(&self, file: &SourceFile, label: &Label, width: usize) -> String {
        let start = file.line_col(label.span.start);
        let line = file.line_text(start.line);

        // Wcięcie do kolumny błędu. Tabulatory kopiujemy, żeby znacznik trafił we właściwe miejsce.
        let indent: String = line
            .chars()
            .take(start.col - 1)
            .map(|c| if c == '\t' { '\t' } else { ' ' })
            .collect();

        // Podkreślamy tylko pierwszą linię zakresu, zawsze co najmniej jeden znak.
        let span_text = file.slice(label.span);
        let underline_width = span_text
            .lines()
            .next()
            .unwrap_or("")
            .chars()
            .count()
            .max(1);

        let (marker, style) = if label.primary {
            ("^", Style::Error)
        } else {
            ("-", Style::Accent)
        };
        let mut marks = marker.repeat(underline_width);
        if !label.message.is_empty() {
            marks = format!("{marks} {}", label.message);
        }

        format!(
            "{}{} {indent}{}\n",
            " ".repeat(width + 1),
            self.painter.paint("|", Style::Accent),
            self.painter.paint(&marks, style)
        )
    }
}

/// Numery linii do pokazania: każda podkreślona linia oraz jedna linia przed nią i po niej.
fn lines_to_show(diagnostic: &Diagnostic, file: &SourceFile) -> Vec<usize> {
    let mut lines = BTreeSet::new();
    for label in diagnostic
        .labels
        .iter()
        .filter(|label| label.span.file == file.id)
    {
        let line = file.line_col(label.span.start).line;
        lines.insert(line);
        if line > 1 {
            lines.insert(line - 1);
        }
        if line < file.line_count() {
            lines.insert(line + 1);
        }
    }
    lines.into_iter().collect()
}

/// Podpisy w danej linii, od lewej do prawej.
fn labels_on_line<'d>(
    diagnostic: &'d Diagnostic,
    file: &SourceFile,
    line: usize,
) -> Vec<&'d Label> {
    let mut labels: Vec<&Label> = diagnostic
        .labels
        .iter()
        .filter(|label| label.span.file == file.id && file.line_col(label.span.start).line == line)
        .collect();
    labels.sort_by_key(|label| label.span.start);
    labels
}
