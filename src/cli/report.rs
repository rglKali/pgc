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
    /// With `--format json`: what would be printed, kept for one JSON object.
    json: Option<Json>,
}

/// The JSON a command prints: whether it went well, the data it adds, and
/// its messages, each with its level and, if it has one, where.
#[derive(Default)]
struct Json {
    data: serde_json::Map<String, serde_json::Value>,
    messages: Vec<serde_json::Value>,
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
        Reporter { color, failed: false, json: None }
    }

    /// Keeps messages for one JSON object, which `finish_json` prints.
    pub fn use_json(&mut self) {
        self.json = Some(Json::default());
    }

    pub fn is_json(&self) -> bool {
        self.json.is_some()
    }

    /// Adds a field to the JSON object. Does nothing in text mode.
    pub fn set(&mut self, key: &str, value: impl serde::Serialize) {
        if let Some(json) = &mut self.json {
            let value = serde_json::to_value(value).expect("values are plain data");
            json.data.insert(key.to_string(), value);
        }
    }

    /// The JSON object: `ok`, the command's fields, then `messages`.
    pub fn finish_json(&mut self) -> Option<String> {
        let json = self.json.take()?;
        let mut object = serde_json::Map::new();
        object.insert("ok".into(), (!self.failed).into());
        object.extend(json.data);
        object.insert("messages".into(), json.messages.into());
        let text = serde_json::to_string_pretty(&serde_json::Value::Object(object)).expect("plain data");
        Some(format!("{text}\n"))
    }

    fn keep(&mut self, level: &str, message: &str, at: Option<(&Source, Span)>, rule: Option<&str>) -> bool {
        let Some(json) = &mut self.json else { return false };
        let mut entry = serde_json::json!({ "level": level, "message": message });
        if let Some(rule) = rule {
            entry["rule"] = rule.into();
        }
        if let Some((source, span)) = at {
            let (line, column) = position(&source.text, span.start);
            let (end_line, end_column) = position(&source.text, span.end.max(span.start));
            entry["file"] = source.name.clone().into();
            entry["line"] = line.into();
            entry["column"] = column.into();
            entry["end_line"] = end_line.into();
            entry["end_column"] = end_column.into();
        }
        json.messages.push(entry);
        true
    }

    pub fn failed(&self) -> bool {
        self.failed
    }

    /// Starts a step of a command afresh: returns whether it had failed so
    /// far, and clears that until `restore`.
    pub fn take_failed(&mut self) -> bool {
        std::mem::take(&mut self.failed)
    }

    pub fn restore_failed(&mut self, failed: bool) {
        self.failed |= failed;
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
        if self.keep(level.label(), message, None, None) {
            return;
        }
        eprintln!("{}", self.heading(level, message));
    }

    /// A message about a whole file: in JSON, the file is a field of its own.
    pub fn in_file(&mut self, label: &str, file: &str, message: &str) {
        let level = match label {
            "error" => Level::Error,
            "warning" => Level::Warning,
            _ => Level::Note,
        };
        self.failed |= matches!(level, Level::Error);
        if let Some(json) = &mut self.json {
            json.messages
                .push(serde_json::json!({ "level": level.label(), "message": message, "file": file }));
            return;
        }
        eprintln!("{}", self.heading(level, &format!("{file}: {message}")));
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
    pub fn info(&mut self, message: &str) {
        if self.keep("info", message, None, None) {
            return;
        }
        eprintln!("{message}");
    }

    /// A lint finding: a warning that names its rule.
    pub fn finding(&mut self, source: &Source, rule: &str, message: &str, span: Span) {
        if self.keep("warning", message, Some((source, span)), Some(rule)) {
            return;
        }
        self.located(Level::Warning, source, &format!("{message} [{rule}]"), span);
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
        if self.keep(level.label(), message, Some((source, span)), None) {
            return;
        }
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

/// The line and column, from 1, of a byte offset in a text.
fn position(text: &str, offset: usize) -> (usize, usize) {
    let offset = offset.min(text.len());
    let line_start = text[..offset].rfind('\n').map_or(0, |i| i + 1);
    (text[..offset].matches('\n').count() + 1, text[line_start..offset].chars().count() + 1)
}

/// "s" for a count other than one, for messages such as "2 files".
pub fn plural(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}
