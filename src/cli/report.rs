//! Error messages, with the source line and the problem underlined:
//!
//! ```text
//! error: relation public.users already exists
//!   --> schema/users.sql:12:14
//!    |
//! 12 | CREATE TABLE users (
//!    |              ^^^^^
//! ```

use std::io::IsTerminal;

use pgc::ParseError;
use pgc::ast::Span;
use pgc::schema::SchemaError;

use crate::input::Source;

pub struct Reporter {
    color: bool,
    failed: bool,
}

#[derive(Clone, Copy)]
enum Level {
    Error,
    Warning,
    Note,
}

impl Level {
    fn label(self) -> &'static str {
        match self {
            Level::Error => "error",
            Level::Warning => "warning",
            Level::Note => "note",
        }
    }

    /// ANSI color code.
    fn color(self) -> &'static str {
        match self {
            Level::Error => "31",
            Level::Warning => "33",
            Level::Note => "36",
        }
    }
}

impl Reporter {
    pub fn new() -> Self {
        let color =
            std::io::stderr().is_terminal() && std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty());
        Reporter { color, failed: false }
    }

    pub fn failed(&self) -> bool {
        self.failed
    }

    /// Makes the command fail without a message of its own.
    pub fn fail(&mut self) {
        self.failed = true;
    }

    fn paint(&self, code: &str, text: &str) -> String {
        if self.color { format!("\x1b[{code}m{text}\x1b[0m") } else { text.to_string() }
    }

    fn heading(&self, level: Level, message: &str) -> String {
        let label = self.paint(&format!("1;{}", level.color()), level.label());
        format!("{label}{} {message}", self.paint("1", ":"))
    }

    /// A message with no location.
    pub fn message(&mut self, label: &str, message: &str) {
        let level = match label {
            "error" => Level::Error,
            "warning" => Level::Warning,
            _ => Level::Note,
        };
        self.failed |= matches!(level, Level::Error);
        eprintln!("{}", self.heading(level, message));
    }

    pub fn io_error(&mut self, error: &std::io::Error) {
        self.message("error", &error.to_string());
    }

    pub fn error(&mut self, message: &str) {
        self.message("error", message);
    }

    pub fn warn(&mut self, message: &str) {
        self.message("warning", message);
    }

    /// Something that went well, or what to do next, on standard error.
    pub fn info(&self, message: &str) {
        eprintln!("{message}");
    }

    pub fn parse_error(&mut self, source: &Source, error: &ParseError) {
        let span = Span { start: error.offset, end: error.offset };
        self.located(Level::Error, source, &error.message, span);
    }

    pub fn schema_error(&mut self, source: &Source, error: &SchemaError) {
        self.located(Level::Error, source, &error.message, error.span);
    }

    pub fn error_at(&mut self, source: &Source, message: &str, span: Span) {
        self.located(Level::Error, source, message, span);
    }

    pub fn warning(&mut self, source: &Source, message: &str, span: Span) {
        self.located(Level::Warning, source, message, span);
    }

    pub fn note(&mut self, source: &Source, message: &str, span: Span) {
        self.located(Level::Note, source, message, span);
    }

    fn located(&mut self, level: Level, source: &Source, message: &str, span: Span) {
        self.failed |= matches!(level, Level::Error);
        let text = &source.text;
        let start = span.start.min(text.len());
        let line_start = text[..start].rfind('\n').map_or(0, |i| i + 1);
        let line_end = text[start..].find('\n').map_or(text.len(), |i| start + i);
        let line_number = text[..start].matches('\n').count() + 1;
        let line = &text[line_start..line_end];
        let column = text[line_start..start].chars().count() + 1;

        // Underline to the end of the span, or of the line if it goes on.
        let end = span.end.clamp(start, line_end);
        let width = text[start..end].chars().count().max(1);
        let indent: String =
            text[line_start..start].chars().map(|c| if c == '\t' { '\t' } else { ' ' }).collect();

        let gutter = " ".repeat(line_number.to_string().len());
        let bar = self.paint("1;34", "|");
        let arrow = self.paint("1;34", "-->");
        let number = self.paint("1;34", &line_number.to_string());
        let carets = self.paint(&format!("1;{}", level.color()), &"^".repeat(width));
        eprintln!("{}", self.heading(level, message));
        eprintln!("{gutter}{arrow} {}:{line_number}:{column}", source.name);
        eprintln!("{gutter} {bar}");
        eprintln!("{number} {bar} {line}");
        eprintln!("{gutter} {bar} {indent}{carets}");
    }
}

/// "s" for a count other than one, for messages such as "2 files".
pub fn plural(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}
