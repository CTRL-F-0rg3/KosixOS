//! Pojedynczy komunikat o błędzie.

use xore_span::Span;

use crate::codes::ErrorCode;

/// Błąd znaleziony w kodzie.
///
/// Tworzy się go z kodu błędu i miejsca, a potem dokłada szczegóły:
///
/// ```
/// # use xore_diagnostics::{Diagnostic, E0101};
/// # use xore_span::{FileId, Span};
/// # let span = Span::new(FileId(0), 0, 1);
/// let error = Diagnostic::error(&E0101, span)
///     .label("expected `;` here")
///     .help("end the statement with `;`");
/// ```
#[derive(Debug, Clone)]
pub struct Diagnostic {
    pub code: &'static ErrorCode,
    /// Podkreślone miejsca w kodzie. Pierwsze jest zawsze główne (`^^^`).
    pub labels: Vec<Label>,
    /// Dodatkowe wyjaśnienia (`= note: ...`).
    pub notes: Vec<String>,
    /// Podpowiedzi, jak naprawić błąd (`= help: ...`).
    pub helps: Vec<Help>,
}

/// Podkreślony fragment kodu z opisem.
#[derive(Debug, Clone)]
pub struct Label {
    pub span: Span,
    pub message: String,
    /// Główne miejsce błędu (`^^^`, czerwone) albo pomocnicze (`---`, niebieskie).
    pub primary: bool,
}

/// Podpowiedź, opcjonalnie z gotowym kodem do wpisania.
#[derive(Debug, Clone)]
pub struct Help {
    pub message: String,
    pub code: Option<String>,
}

impl Diagnostic {
    /// Nowy błąd o kodzie `code` w miejscu `span`.
    pub fn error(code: &'static ErrorCode, span: Span) -> Self {
        let primary = Label {
            span,
            message: String::new(),
            primary: true,
        };
        Diagnostic {
            code,
            labels: vec![primary],
            notes: Vec::new(),
            helps: Vec::new(),
        }
    }

    /// Błąd niezwiązany z miejscem w kodzie (np. linkowanie). Wyświetla się bez fragmentu kodu.
    pub fn global(code: &'static ErrorCode) -> Self {
        Diagnostic {
            code,
            labels: Vec::new(),
            notes: Vec::new(),
            helps: Vec::new(),
        }
    }

    /// Opis przy głównym podkreśleniu, np. "expected `u8`, found `str`".
    pub fn label(mut self, message: impl Into<String>) -> Self {
        self.labels[0].message = message.into();
        self
    }

    /// Dodatkowe podkreślenie innego miejsca, np. "to close this `(`".
    pub fn secondary(mut self, span: Span, message: impl Into<String>) -> Self {
        self.labels.push(Label {
            span,
            message: message.into(),
            primary: false,
        });
        self
    }

    pub fn note(mut self, message: impl Into<String>) -> Self {
        self.notes.push(message.into());
        self
    }

    pub fn help(mut self, message: impl Into<String>) -> Self {
        self.helps.push(Help {
            message: message.into(),
            code: None,
        });
        self
    }

    /// Podpowiedź z kodem, który wyświetli się na zielono, np. `"3".parse<u8>()?`.
    pub fn suggestion(mut self, message: impl Into<String>, code: impl Into<String>) -> Self {
        self.helps.push(Help {
            message: message.into(),
            code: Some(code.into()),
        });
        self
    }

    /// Główne miejsce błędu. Nie wywołuj dla błędów z `global` — użyj `location`.
    pub fn span(&self) -> Span {
        self.labels[0].span
    }

    /// Główne miejsce błędu, jeśli błąd jakieś ma.
    pub fn location(&self) -> Option<Span> {
        self.labels.first().map(|label| label.span)
    }

    /// Tytuł z rejestru, np. "missing semicolon".
    pub fn title(&self) -> &'static str {
        self.code.title
    }
}
