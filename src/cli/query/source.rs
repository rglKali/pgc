//! Query files: SQL statements, each after a line that names it.
//!
//! ```sql
//! -- name: GetUser :one
//! -- Finds a user by e-mail.
//! select id, name from users where email = @email;
//! ```

use pgc::ast::Span;

use crate::input::Source;

/// What a query returns, and so what the generated function returns.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    /// At most one row.
    One,
    /// Any number of rows.
    Many,
    /// Nothing.
    Exec,
    /// The number of rows changed.
    ExecRows,
    /// Notifications on a channel: `listen channel`.
    Listen,
}

impl Kind {
    pub fn parse(text: &str) -> Option<Kind> {
        match text {
            ":one" => Some(Kind::One),
            ":many" => Some(Kind::Many),
            ":exec" => Some(Kind::Exec),
            ":execrows" => Some(Kind::ExecRows),
            ":listen" => Some(Kind::Listen),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Kind::One => ":one",
            Kind::Many => ":many",
            Kind::Exec => ":exec",
            Kind::ExecRows => ":execrows",
            Kind::Listen => ":listen",
        }
    }
}

pub struct Query {
    /// The index of the file in the list of sources.
    pub file: usize,
    /// As written, such as `GetUser`.
    pub name: String,
    pub kind: Kind,
    /// The comment lines after the name line.
    pub doc: Vec<String>,
    /// The SQL as written, without the trailing `;`.
    pub text: String,
    /// The SQL with `@name` parameters replaced by `$1`, `$2` and so on.
    pub sql: String,
    /// Where `text` starts in the file.
    pub offset: usize,
    /// The names of `@name` parameters, in number order.
    pub named_params: Vec<String>,
    /// The channel of a `:listen` query, once analysed.
    pub channel: Option<String>,
    /// Positions in `sql` and `text` that match, at each replaced parameter.
    shifts: Vec<(usize, usize)>,
    /// Where the name line is, for errors about the query as a whole.
    pub name_span: Span,
}

impl Query {
    /// The position in the file of a position in `sql`.
    pub fn file_offset(&self, position: usize) -> usize {
        let (sql, text) =
            self.shifts.iter().rev().find(|(sql, _)| *sql <= position).copied().unwrap_or((0, 0));
        self.offset + (text + position - sql).min(self.text.len())
    }

    /// A message about `$1` and so on, with the names the query uses.
    pub fn with_names(&self, message: &str) -> String {
        let mut message = message.to_string();
        for (i, name) in self.named_params.iter().enumerate().rev() {
            message = message.replace(&format!("${}", i + 1), &format!("@{name}"));
        }
        message
    }
}

pub struct Error {
    pub message: String,
    pub span: Span,
}

/// The queries of a file, and an error for each one that is not right,
/// which is left out: one mistake does not hide the others.
pub fn queries(file: usize, source: &Source) -> (Vec<Query>, Vec<Error>) {
    let text = &source.text;
    let error = |message: String, start: usize, end: usize| Error { message, span: Span { start, end } };
    // The start of each name line.
    let mut starts = Vec::new();
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        if line.trim_start().starts_with("-- name:") {
            starts.push(offset);
        }
        offset += line.len();
    }
    if starts.is_empty() && !text.trim().is_empty() {
        let first = text.len() - text.trim_start().len();
        let message = "queries need a name line before them, such as `-- name: GetUser :one`";
        return (vec![], vec![error(message.into(), first, first)]);
    }
    let mut queries = Vec::new();
    let mut errors = Vec::new();
    for (i, &start) in starts.iter().enumerate() {
        let end = starts.get(i + 1).copied().unwrap_or(text.len());
        let block = &text[start..end];
        let line_end = block.find('\n').unwrap_or(block.len());
        let line = block[..line_end].trim();
        let words: Vec<&str> = line["-- name:".len()..].split_whitespace().collect();
        let name_span = Span { start, end: start + line_end };
        let [name, kind] = words[..] else {
            errors.push(error(
                "a name line is `-- name: <Name> <:one|:many|:exec|:execrows|:listen>`".into(),
                start,
                start + line_end,
            ));
            continue;
        };
        let Some(kind) = Kind::parse(kind) else {
            errors.push(error(
                format!("`{kind}` is not a query kind: use :one, :many, :exec, :execrows or :listen"),
                start,
                start + line_end,
            ));
            continue;
        };
        if !name.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
            || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            errors.push(error(
                format!(
                    "`{name}` is not a query name: use letters, digits and underscores, starting with a letter"
                ),
                start,
                start + line_end,
            ));
            continue;
        }
        // Comment lines right after the name line document the query.
        let mut doc = Vec::new();
        let mut body_start = start + line_end;
        for line in text[body_start..end].split_inclusive('\n') {
            let trimmed = line.trim();
            if let Some(comment) = trimmed.strip_prefix("--") {
                if !doc.is_empty() || !comment.trim().is_empty() {
                    doc.push(comment.trim().to_string());
                }
            } else if !trimmed.is_empty() {
                break;
            }
            body_start += line.len();
        }
        while doc.last().is_some_and(|line| line.is_empty()) {
            doc.pop();
        }
        let body = &text[body_start..end];
        let leading = body.len() - body.trim_start().len();
        let sql_text = body.trim().trim_end_matches(';').trim_end();
        if sql_text.is_empty() {
            errors.push(error(format!("query {name} has no SQL"), start, start + line_end));
            continue;
        }
        let offset = body_start + leading;
        let (sql, named_params, shifts) = match named_parameters(sql_text) {
            Ok(rewritten) => rewritten,
            Err((message, at)) => {
                errors.push(error(message, offset + at, offset + at + 1));
                continue;
            }
        };
        queries.push(Query {
            file,
            name: name.to_string(),
            kind,
            doc,
            text: sql_text.to_string(),
            sql,
            offset,
            named_params,
            channel: None,
            shifts,
            name_span,
        });
    }
    (queries, errors)
}

/// Replaces `@name` with `$1`, `$2` and so on, the same number for the same
/// name. Strings, quoted names and comments are left alone. Returns an
/// error, with its byte offset, when `@name` and `$1` are mixed.
/// The SQL with `$n` for each `@name`, the names, and the matching positions
/// at each replacement.
type Rewritten = (String, Vec<String>, Vec<(usize, usize)>);

fn named_parameters(sql: &str) -> Result<Rewritten, (String, usize)> {
    let mut shifts = Vec::new();
    let bytes = sql.as_bytes();
    let mut out = String::with_capacity(sql.len());
    let mut names: Vec<String> = Vec::new();
    let mut numbered = None;
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        let rest = &sql[i..];
        // Skip what cannot hold parameters.
        let skip = if c == b'\'' {
            quoted(rest, b'\'')
        } else if c == b'"' {
            quoted(rest, b'"')
        } else if rest.starts_with("--") {
            rest.find('\n').unwrap_or(rest.len())
        } else if rest.starts_with("/*") {
            rest.find("*/").map_or(rest.len(), |end| end + 2)
        } else if c == b'$' {
            match dollar_quote(rest) {
                Some(len) => len,
                None => {
                    if rest[1..].starts_with(|c: char| c.is_ascii_digit()) {
                        numbered.get_or_insert(i);
                    }
                    1
                }
            }
        } else {
            0
        };
        if skip > 0 {
            out.push_str(&sql[i..i + skip]);
            i += skip;
            continue;
        }
        let previous = sql[..i].chars().next_back();
        let is_operator = |c: char| "+-*/<>=~!@#%^&|`?".contains(c);
        let starts_name = rest[1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '_');
        if c == b'@' && starts_name && !previous.is_some_and(is_operator) {
            let len =
                rest[1..].find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(rest.len() - 1);
            let name = rest[1..1 + len].to_string();
            let number = match names.iter().position(|n| *n == name) {
                Some(index) => index + 1,
                None => {
                    names.push(name);
                    names.len()
                }
            };
            shifts.push((out.len(), i));
            out.push_str(&format!("${number}"));
            i += 1 + len;
            shifts.push((out.len(), i));
            continue;
        }
        let len = rest.chars().next().map_or(1, char::len_utf8);
        out.push_str(&rest[..len]);
        i += len;
    }
    if let Some(at) = numbered
        && !names.is_empty()
    {
        return Err(("use either @name or $1 parameters in a query, not both".into(), at));
    }
    Ok((out, names, shifts))
}

/// The length of a quoted string or name, doubled quotes included.
fn quoted(text: &str, quote: u8) -> usize {
    let bytes = text.as_bytes();
    let mut i = 1;
    while i < bytes.len() {
        if bytes[i] == quote {
            if bytes.get(i + 1) == Some(&quote) {
                i += 2;
                continue;
            }
            return i + 1;
        }
        i += 1;
    }
    text.len()
}

/// The length of a dollar-quoted string, such as `$$...$$` or `$x$...$x$`.
fn dollar_quote(text: &str) -> Option<usize> {
    let tag_end = text[1..].find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))? + 1;
    if text.as_bytes().get(tag_end) != Some(&b'$')
        || text[1..tag_end].starts_with(|c: char| c.is_ascii_digit())
    {
        return None;
    }
    let tag = &text[..=tag_end];
    let body = &text[tag.len()..];
    Some(body.find(tag).map_or(text.len(), |end| tag.len() + end + tag.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_parameters_are_numbered() {
        let (sql, names, _) = named_parameters(
            "SELECT '@no', \"@no\", a @> b FROM t WHERE x = @x AND y = @y -- @no\n AND z = @x AND w = $$@no$$",
        )
        .unwrap();
        assert_eq!(names, ["x", "y"]);
        assert_eq!(
            sql,
            "SELECT '@no', \"@no\", a @> b FROM t WHERE x = $1 AND y = $2 -- @no\n AND z = $1 AND w = $$@no$$"
        );
        assert!(named_parameters("SELECT $1, @x").is_err());
        assert_eq!(named_parameters("SELECT $1, $2").unwrap().1, Vec::<String>::new());
    }
}
