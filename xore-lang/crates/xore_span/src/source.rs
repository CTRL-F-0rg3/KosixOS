//! Pliki źródłowe: tekst, ścieżka i informacja, gdzie zaczynają się linie.

use std::path::PathBuf;

use crate::{FileId, Span};

/// Numer linii i kolumny, oba liczone od 1 (tak jak w edytorach).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineCol {
    pub line: usize,
    pub col: usize,
}

pub struct SourceFile {
    pub id: FileId,
    pub path: PathBuf,
    pub text: String,
    /// Pozycja (w bajtach) początku każdej linii. Pierwsza linia zaczyna się od 0.
    line_starts: Vec<usize>,
}

impl SourceFile {
    pub fn new(id: FileId, path: impl Into<PathBuf>, text: String) -> Self {
        let line_starts = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(index, _)| index + 1))
            .collect();
        SourceFile {
            id,
            path: path.into(),
            text,
            line_starts,
        }
    }

    /// Zamienia pozycję w bajtach na linię i kolumnę.
    pub fn line_col(&self, offset: u32) -> LineCol {
        let offset = (offset as usize).min(self.text.len());
        let line_index = self.line_starts.partition_point(|&start| start <= offset) - 1;
        let line_start = self.line_starts[line_index];
        let col = self.text[line_start..offset].chars().count() + 1;
        LineCol {
            line: line_index + 1,
            col,
        }
    }

    /// Liczba linii w pliku.
    pub fn line_count(&self) -> usize {
        self.line_starts.len()
    }

    /// Treść linii o numerze `line` (od 1), bez znaku nowej linii.
    pub fn line_text(&self, line: usize) -> &str {
        let start = self.line_starts[line - 1];
        let end = self
            .line_starts
            .get(line)
            .copied()
            .unwrap_or(self.text.len());
        self.text[start..end].trim_end_matches(['\n', '\r'])
    }

    /// Tekst objęty zakresem `span`.
    pub fn slice(&self, span: Span) -> &str {
        &self.text[span.start as usize..span.end as usize]
    }
}

/// Wszystkie wczytane pliki źródłowe. `FileId` to indeks na tej liście.
#[derive(Default)]
pub struct SourceMap {
    files: Vec<SourceFile>,
}

impl SourceMap {
    pub fn new() -> Self {
        SourceMap::default()
    }

    /// Dodaje plik i zwraca jego identyfikator.
    pub fn add(&mut self, path: impl Into<PathBuf>, text: String) -> FileId {
        let id = FileId(self.files.len() as u32);
        self.files.push(SourceFile::new(id, path, text));
        id
    }

    pub fn get(&self, id: FileId) -> &SourceFile {
        &self.files[id.0 as usize]
    }

    pub fn files(&self) -> &[SourceFile] {
        &self.files
    }
}
