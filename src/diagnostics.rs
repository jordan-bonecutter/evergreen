use std::fmt::Write;

use crate::source::{SourceMap, Span};

#[derive(Debug, Clone)]
pub struct Diagnostic {
    pub span: Option<Span>,
    pub message: String,
    pub notes: Vec<Note>,
}

#[derive(Debug, Clone)]
pub struct Note {
    pub span: Option<Span>,
    pub message: String,
}

impl Diagnostic {
    pub fn new(span: Span, message: impl Into<String>) -> Self {
        Self { span: Some(span), message: message.into(), notes: Vec::new() }
    }

    pub fn unlocated(message: impl Into<String>) -> Self {
        Self { span: None, message: message.into(), notes: Vec::new() }
    }

    pub fn note(mut self, message: impl Into<String>) -> Self {
        self.notes.push(Note { span: None, message: message.into() });
        self
    }

    pub fn note_at(mut self, span: Span, message: impl Into<String>) -> Self {
        self.notes.push(Note { span: Some(span), message: message.into() });
        self
    }

    pub fn render(&self, sources: &SourceMap) -> String {
        let mut out = String::new();
        match self.span {
            Some(span) => render_span(&mut out, sources, span, "error", &self.message),
            None => writeln!(out, "error: {}", self.message).unwrap(),
        }
        for note in &self.notes {
            match note.span {
                Some(span) => render_span(&mut out, sources, span, "note", &note.message),
                None => writeln!(out, "  note: {}", note.message).unwrap(),
            }
        }
        out
    }
}

fn render_span(out: &mut String, sources: &SourceMap, span: Span, level: &str, message: &str) {
    let location = sources.location(span);
    let path = sources.file(span.file).path.display();
    writeln!(out, "{level}: {message}").unwrap();
    writeln!(out, "  --> {path}:{}:{}", location.line, location.column).unwrap();
    let line = sources.line_text(span);
    writeln!(out, "   | {line}").unwrap();
    let width = sources.text(span).chars().count().clamp(1, line.len().saturating_sub(location.column - 1).max(1));
    writeln!(out, "   | {}{}", " ".repeat(location.column - 1), "^".repeat(width)).unwrap();
}

pub type Result<T> = std::result::Result<T, Diagnostic>;
