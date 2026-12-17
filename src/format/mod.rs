//! Formats SQL: layout, spacing and the case of words, keeping comments.
//!
//! Each statement goes on one line if it fits. If not, each clause starts a
//! line, and a clause that does not fit puts its items one per line,
//! indented. Parentheses, `CASE` and `AND`/`OR` break the same way, from the
//! outside in. Unquoted names, types and functions are lower case, as
//! PostgreSQL reads them anyway; keywords are lower case too, or upper case
//! with [`Case::Upper`]. Comments stay where they are, and so does one empty
//! line wherever there was at least one.
//!
//! ```
//! let options = pgc::format::Options::default();
//! let sql = "SELECT id,Name FROM Users WHERE id=$1 -- the user\n";
//! assert_eq!(
//!     pgc::format::format(sql, &options).unwrap(),
//!     "select id, name from users where id = $1; -- the user\n"
//! );
//! ```

mod doc;

use std::collections::HashSet;

use crate::ast::{Statement, StatementKind};
use crate::error::ParseError;
use crate::lexer::{Token, TokenKind as T};
use crate::parser::{WordRole, parse_with_roles};
use doc::{Doc, group, text};

/// The case of keywords.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Case {
    #[default]
    Lower,
    Upper,
}

#[derive(Debug, Clone)]
pub struct Options {
    /// The line length to keep within, where line breaks can do it.
    pub width: usize,
    pub keywords: Case,
}

impl Default for Options {
    fn default() -> Self {
        Options { width: 88, keywords: Case::Lower }
    }
}

/// Formats a script. Fails only if it does not parse.
pub fn format(sql: &str, options: &Options) -> Result<String, ParseError> {
    let (statements, tokens, roles) = parse_with_roles(sql)?;
    let formatter = Formatter::new(sql, tokens, roles, options);
    let doc = formatter.script(&statements);
    let rendered = doc::render(&doc, options.width);
    let mut out = String::with_capacity(rendered.len());
    for line in rendered.lines() {
        out.push_str(line.trim_end());
        out.push('\n');
    }
    while out.ends_with("\n\n") {
        out.pop();
    }
    if out.trim().is_empty() {
        out.clear();
    }
    Ok(out)
}

struct Comment {
    text: String,
    /// `--`, which ends the line.
    line: bool,
    blank_before: bool,
}

struct Formatter<'a> {
    source: &'a str,
    tokens: Vec<Token>,
    roles: Vec<WordRole>,
    /// For `(` and `[`, the index of the closing one.
    close: Vec<usize>,
    /// Comments on their own lines before each token.
    leading: Vec<Vec<Comment>>,
    /// Comments after each token on the same line.
    trailing: Vec<Vec<Comment>>,
    blank_before: Vec<bool>,
    space_before: Vec<bool>,
    upper: bool,
    /// `(` that always break: the columns of `CREATE TABLE`.
    forced: HashSet<usize>,
}

/// Keywords that are called like functions: `coalesce(a, b)`.
const CALLED: &[&str] = &[
    "coalesce",
    "nullif",
    "greatest",
    "least",
    "cast",
    "extract",
    "overlay",
    "position",
    "substring",
    "trim",
    "normalize",
    "grouping",
    "row",
    "array",
    "xmlelement",
    "xmlforest",
    "xmlconcat",
    "xmlparse",
    "xmlpi",
    "xmlroot",
    "xmlserialize",
    "xmlexists",
    "json_object",
    "json_array",
    "json_scalar",
    "merge_action",
    "any",
    "some",
];

/// Keywords that are values, after which an operator is binary.
const VALUE_WORDS: &[&str] = &[
    "null",
    "true",
    "false",
    "end",
    "current_date",
    "current_time",
    "current_timestamp",
    "localtime",
    "localtimestamp",
    "current_user",
    "session_user",
    "user",
    "current_role",
    "current_schema",
    "current_catalog",
    "system_user",
];

const QUERY_WORDS: &[&str] = &["select", "with", "values", "table", "insert", "update", "delete"];

#[derive(Clone, Copy, PartialEq)]
enum Style {
    /// Items one per line, indented, if the clause does not fit.
    List,
    /// One item, indented on the next line if it does not fit.
    Single,
    /// Stays on the keyword's line; what follows breaks on its own.
    Inline,
    /// `JOIN t ON ...`, with `ON` on the next line if it does not fit.
    Join,
    /// Common table expressions, one per line.
    With,
}

impl<'a> Formatter<'a> {
    fn new(source: &'a str, tokens: Vec<Token>, roles: Vec<WordRole>, options: &Options) -> Self {
        let n = tokens.len();
        let mut close = vec![usize::MAX; n];
        let mut open = Vec::new();
        for (i, token) in tokens.iter().enumerate() {
            match token.kind {
                T::LParen | T::LBracket => open.push(i),
                T::RParen | T::RBracket => {
                    if let Some(start) = open.pop() {
                        close[start] = i;
                    }
                }
                _ => {}
            }
        }
        let mut formatter = Formatter {
            source,
            tokens,
            roles,
            close,
            leading: (0..n).map(|_| Vec::new()).collect(),
            trailing: (0..n).map(|_| Vec::new()).collect(),
            blank_before: vec![false; n],
            space_before: vec![false; n],
            upper: options.keywords == Case::Upper,
            forced: HashSet::new(),
        };
        formatter.comments();
        formatter.spacing();
        formatter
    }

    /// Finds the comments between tokens.
    fn comments(&mut self) {
        let mut end = 0;
        for i in 0..self.tokens.len() {
            let gap = &self.source[end..self.tokens[i].span.start];
            let mut newlines = 0;
            let mut seen_newline = i == 0;
            let mut rest = gap;
            while !rest.is_empty() {
                if let Some(after) = rest.strip_prefix('\n') {
                    newlines += 1;
                    seen_newline = true;
                    rest = after;
                } else if rest.starts_with("--") {
                    let len = rest.find('\n').unwrap_or(rest.len());
                    let comment = Comment {
                        text: rest[..len].trim_end().to_string(),
                        line: true,
                        blank_before: newlines >= 2,
                    };
                    self.add_comment(i, comment, seen_newline);
                    newlines = 0;
                    rest = &rest[len..];
                } else if rest.starts_with("/*") {
                    let len = block_comment_len(rest);
                    let comment =
                        Comment { text: rest[..len].to_string(), line: false, blank_before: newlines >= 2 };
                    self.add_comment(i, comment, seen_newline);
                    newlines = 0;
                    rest = &rest[len..];
                } else {
                    let c = rest.chars().next().expect("not empty");
                    rest = &rest[c.len_utf8()..];
                }
            }
            self.blank_before[i] = i > 0 && newlines >= 2;
            end = self.tokens[i].span.end;
        }
    }

    fn add_comment(&mut self, token: usize, comment: Comment, own_line: bool) {
        if own_line || token == 0 {
            self.leading[token].push(comment);
        } else {
            self.trailing[token - 1].push(comment);
        }
    }

    fn word(&self, i: usize) -> Option<String> {
        match self.tokens.get(i)?.kind {
            T::Keyword(_) if self.roles[i] == WordRole::Keyword => Some(self.raw(i).to_ascii_lowercase()),
            _ => None,
        }
    }

    fn is(&self, i: usize, word: &str) -> bool {
        self.word(i).is_some_and(|w| w == word)
    }

    fn raw(&self, i: usize) -> &str {
        let span = self.tokens[i].span;
        &self.source[span.start..span.end]
    }

    /// Whether token `i` ends an operand, so that an operator after it is
    /// binary.
    fn ends_operand(&self, i: usize) -> bool {
        match &self.tokens[i].kind {
            T::Ident(_)
            | T::String(_)
            | T::BitString(_)
            | T::HexString(_)
            | T::Integer(_)
            | T::Number(_)
            | T::Param(_)
            | T::RParen
            | T::RBracket => true,
            T::Keyword(_) => {
                self.roles[i] != WordRole::Keyword
                    || VALUE_WORDS.contains(&self.raw(i).to_ascii_lowercase().as_str())
            }
            _ => false,
        }
    }

    fn spacing(&mut self) {
        for i in 1..self.tokens.len() {
            let previous = &self.tokens[i - 1].kind;
            let current = &self.tokens[i].kind;
            let prefix_before = matches!(previous, T::Op(_)) && (i < 2 || !self.ends_operand(i - 2));
            let space = match (previous, current) {
                (_, T::Comma | T::Semicolon | T::RParen | T::RBracket | T::Dot | T::Cast | T::Eof) => false,
                (T::LParen | T::LBracket | T::Dot | T::Cast, _) => false,
                (_, T::Colon) | (T::Colon, _) => false,
                // `@name` and `-1`, but `SELECT * FROM`.
                (T::Op(_), _) if prefix_before => {
                    !(matches!(
                        current,
                        T::Ident(_) | T::Param(_) | T::LParen | T::Integer(_) | T::Number(_) | T::String(_)
                    ) || (matches!(current, T::Keyword(_)) && self.ends_operand(i)))
                }
                (_, T::LParen) => {
                    let role = self.roles[i - 1];
                    let called = self.word(i - 1).is_some_and(|w| CALLED.contains(&w.as_str()));
                    !(role == WordRole::Function || role == WordRole::Type || called)
                }
                (_, T::LBracket) => !(self.ends_operand(i - 1) || self.is(i - 1, "array")),
                _ => true,
            };
            self.space_before[i] = space;
        }
    }

    /// The text of a token, in its case.
    fn token_text(&self, i: usize) -> String {
        let raw = self.raw(i);
        let glued = i > 0
            && matches!(&self.tokens[i - 1].kind, T::Op(op) if op == "@")
            && self.tokens[i - 1].span.end == self.tokens[i].span.start;
        match self.tokens[i].kind {
            T::Keyword(_) if glued => raw.to_string(),
            T::Keyword(_) if self.roles[i] == WordRole::Keyword && self.upper => raw.to_ascii_uppercase(),
            T::Keyword(_) => raw.to_ascii_lowercase(),
            T::Ident(_)
                if glued || raw.starts_with('"') || raw.len() > 2 && raw[..2].eq_ignore_ascii_case("u&") =>
            {
                raw.to_string()
            }
            T::Ident(_) => raw.to_ascii_lowercase(),
            _ => raw.to_string(),
        }
    }

    /// A token with its comments. `after_break` says that a line break (or
    /// its space) comes just before, so no space is needed.
    fn token(&self, i: usize, out: &mut Vec<Doc>, after_break: bool) {
        let leading = &self.leading[i];
        for comment in leading {
            out.push(Doc::HardLine);
            if comment.blank_before {
                out.push(Doc::Blank);
            }
            out.push(Doc::Comment(comment.text.clone()));
            out.push(Doc::HardLine);
        }
        if self.blank_before[i] {
            out.push(Doc::Blank);
        }
        if !matches!(self.tokens[i].kind, T::Eof) {
            if !after_break && leading.is_empty() && self.space_before[i] {
                out.push(text(" "));
            }
            out.push(text(self.token_text(i)));
        }
        self.trailing_comments(i, out);
    }

    fn trailing_comments(&self, i: usize, out: &mut Vec<Doc>) {
        for comment in &self.trailing[i] {
            if comment.line {
                out.push(Doc::LineSuffix(format!(" {}", comment.text)));
            } else {
                out.push(text(" "));
                out.push(text(comment.text.clone()));
            }
        }
    }

    // ------------------------------------------------------------- statements

    fn script(mut self, statements: &[Statement]) -> Doc {
        let mut out = Vec::new();
        let mut i = 0;
        for statement in statements {
            let a = (i..self.tokens.len())
                .find(|&k| self.tokens[k].span.start >= statement.span.start)
                .unwrap_or(i);
            // Semicolons before the statement.
            for k in i..a {
                self.comments_only(k, &mut out);
            }
            let b = (a..self.tokens.len())
                .find(|&k| self.tokens[k].span.start >= statement.span.end)
                .unwrap_or(self.tokens.len() - 1);
            if let StatementKind::CreateTable(_) = statement.kind {
                self.force_columns(a, b);
            }
            out.push(Doc::HardLine);
            out.push(group(self.statement(&statement.kind, a, b)));
            i = b;
            if matches!(self.tokens[i].kind, T::Semicolon) {
                self.token(i, &mut out, false);
                i += 1;
            } else {
                out.push(text(";"));
            }
        }
        for k in i..self.tokens.len() {
            if matches!(self.tokens[k].kind, T::Eof) {
                out.push(Doc::HardLine);
                self.token(k, &mut out, true);
            } else {
                self.comments_only(k, &mut out);
            }
        }
        // The top level: statements one after the other, always broken.
        Doc::Group { force: true, docs: out }
    }

    /// The comments of a token that is left out.
    fn comments_only(&self, i: usize, out: &mut Vec<Doc>) {
        for comment in &self.leading[i] {
            out.push(Doc::HardLine);
            if comment.blank_before {
                out.push(Doc::Blank);
            }
            out.push(Doc::Comment(comment.text.clone()));
            out.push(Doc::HardLine);
        }
        self.trailing_comments(i, out);
    }

    /// Marks the column list of `CREATE TABLE` to always break.
    fn force_columns(&mut self, a: usize, b: usize) {
        let mut i = a;
        while i < b {
            if matches!(self.tokens[i].kind, T::LParen) {
                if i > a && self.roles[i - 1] == WordRole::Name && self.close[i] > i + 1 {
                    self.forced.insert(i);
                }
                return;
            }
            i += 1;
        }
    }

    fn statement(&self, kind: &StatementKind, a: usize, b: usize) -> Vec<Doc> {
        match kind {
            StatementKind::Query(_)
            | StatementKind::Insert(_)
            | StatementKind::Update(_)
            | StatementKind::Delete(_) => self.query(a, b, true),
            StatementKind::CreateView(_)
            | StatementKind::CreateMaterializedView(_)
            | StatementKind::CreateTableAs(_) => {
                let at = self.top_level(a, b).find(|&k| {
                    self.is(k, "as")
                        && (self.query_start(k + 1) || matches!(self.tokens[k + 1].kind, T::LParen))
                });
                match at {
                    Some(at) => {
                        let mut out = Vec::new();
                        self.run(a, at + 1, &mut out, true);
                        out.push(Doc::Line);
                        out.extend(self.query(at + 1, b, true));
                        out
                    }
                    None => self.plain(a, b),
                }
            }
            StatementKind::CreateFunction(_) => {
                let breaks: Vec<usize> = self
                    .top_level(a, b)
                    .filter(|&k| k > a && ["returns", "language", "as"].iter().any(|w| self.is(k, w)))
                    .collect();
                let mut out = Vec::new();
                let mut start = a;
                for &at in breaks.iter().chain(std::iter::once(&b)) {
                    if start > a {
                        out.push(Doc::Line);
                    }
                    let mut part = Vec::new();
                    self.run(start, at, &mut part, true);
                    out.push(group(part));
                    start = at;
                }
                out
            }
            StatementKind::AlterTable(_) => {
                // `ALTER TABLE [IF EXISTS] [ONLY] name`, then the actions.
                let mut head = a;
                while head < b && self.word(head).is_some() {
                    head += 1;
                }
                while head < b
                    && (self.roles[head] == WordRole::Name || matches!(self.tokens[head].kind, T::Dot))
                {
                    head += 1;
                }
                if head >= b {
                    return self.plain(a, b);
                }
                let mut out = Vec::new();
                self.run(a, head, &mut out, true);
                let mut body = vec![Doc::Line];
                body.extend(self.list(head, b));
                out.push(Doc::Nest(body));
                out
            }
            StatementKind::CreateTable(_) if !(a..b).any(|k| self.forced.contains(&k)) => {
                // A partition, or a table without columns of its own.
                self.clauses_of(
                    a,
                    b,
                    &[&["partition", "of"], &["for", "values"], &["default"], &["partition", "by"]],
                )
            }
            StatementKind::CreateIndex(_) => {
                self.clauses_of(a, b, &[&["on"], &["include"], &["with"], &["where"]])
            }
            StatementKind::CreatePolicy(_) => {
                self.clauses_of(a, b, &[&["on"], &["as"], &["for"], &["to"], &["using"], &["with", "check"]])
            }
            StatementKind::CreateTrigger(_) => self.clauses_of(
                a,
                b,
                &[
                    &["before"],
                    &["after"],
                    &["instead", "of"],
                    &["on"],
                    &["from"],
                    &["referencing"],
                    &["for"],
                    &["when"],
                    &["execute"],
                ],
            ),
            StatementKind::Grant(_) | StatementKind::Revoke(_) => {
                self.clauses_of(a, b, &[&["on"], &["to"], &["from"], &["with"], &["granted", "by"]])
            }
            StatementKind::Comment(_) => self.clauses_of(a, b, &[&["is"]]),
            _ => self.plain(a, b),
        }
    }

    /// A statement that, when it does not fit on a line, puts each clause
    /// starting with one of `starts` on a line of its own, indented, before
    /// it breaks any list. Each clause starts at most once.
    fn clauses_of(&self, a: usize, b: usize, starts: &[&[&str]]) -> Vec<Doc> {
        let mut used = vec![false; starts.len()];
        let mut breaks = Vec::new();
        for k in self.top_level(a, b).filter(|&k| k > a) {
            let found = starts
                .iter()
                .position(|words| words.iter().enumerate().all(|(n, word)| self.is(k + n, word)));
            if let Some(found) = found
                && !used[found]
            {
                used[found] = true;
                breaks.push(k);
            }
        }
        if breaks.is_empty() {
            return self.plain(a, b);
        }
        let mut out = Vec::new();
        self.run(a, breaks[0], &mut out, true);
        let mut body = Vec::new();
        for (n, &start) in breaks.iter().enumerate() {
            let end = breaks.get(n + 1).copied().unwrap_or(b);
            body.push(Doc::Line);
            let mut part = Vec::new();
            self.run(start, end, &mut part, true);
            body.push(group(part));
        }
        out.push(Doc::Nest(body));
        out
    }

    /// Breaks only inside parentheses.
    fn plain(&self, a: usize, b: usize) -> Vec<Doc> {
        let mut out = Vec::new();
        self.run(a, b, &mut out, true);
        out
    }

    /// Indexes of the tokens in `a..b` outside parentheses.
    fn top_level(&self, a: usize, b: usize) -> impl Iterator<Item = usize> + '_ {
        let mut i = a;
        std::iter::from_fn(move || {
            if i >= b {
                return None;
            }
            let at = i;
            i = match self.tokens[at].kind {
                T::LParen | T::LBracket if self.close[at] < b => self.close[at] + 1,
                _ => at + 1,
            };
            Some(at)
        })
    }

    /// Splits `a..b` at top-level commas: the ranges include the comma.
    fn split(&self, a: usize, b: usize) -> Vec<(usize, usize)> {
        let mut items = Vec::new();
        let mut start = a;
        let mut case_depth = 0;
        for k in self.top_level(a, b) {
            if self.is(k, "case") {
                case_depth += 1;
            } else if self.is(k, "end") && case_depth > 0 {
                case_depth -= 1;
            } else if matches!(self.tokens[k].kind, T::Comma) && case_depth == 0 {
                items.push((start, k + 1));
                start = k + 1;
            }
        }
        if start < b {
            items.push((start, b));
        }
        items
    }

    /// Items one per line when the group breaks.
    fn list(&self, a: usize, b: usize) -> Vec<Doc> {
        let mut out = Vec::new();
        for (n, (start, end)) in self.split(a, b).into_iter().enumerate() {
            if n > 0 {
                out.push(Doc::Line);
            }
            let mut item = Vec::new();
            self.run_clauses(start, end, &mut item);
            out.push(group(item));
        }
        out
    }

    /// A list item, which breaks before `references` before it breaks its
    /// own lists: a foreign key's target goes on a line of its own.
    fn run_clauses(&self, a: usize, b: usize, out: &mut Vec<Doc>) {
        match self.top_level(a, b).find(|&k| k > a && self.is(k, "references")) {
            Some(at) => {
                self.run(a, at, out, true);
                let mut rest = vec![Doc::Line];
                let mut part = Vec::new();
                self.run(at, b, &mut part, true);
                rest.push(group(part));
                out.push(Doc::Nest(rest));
            }
            None => self.run(a, b, out, true),
        }
    }

    fn query_start(&self, i: usize) -> bool {
        self.word(i).is_some_and(|w| QUERY_WORDS.contains(&w.as_str()))
    }

    // ----------------------------------------------------------------- queries

    /// Where each clause starts, with its style and the number of words
    /// of its keyword.
    fn clauses(&self, a: usize, b: usize) -> Vec<(usize, usize, Style)> {
        let mut clauses: Vec<(usize, usize, Style)> = Vec::new();
        let positions: Vec<usize> = self.top_level(a, b).collect();
        let mut case_depth = 0;
        for (n, &k) in positions.iter().enumerate() {
            let Some(word) = self.word(k) else { continue };
            let previous = n.checked_sub(1).and_then(|p| self.word(positions[p]));
            let previous = previous.as_deref().unwrap_or("");
            let next = self.word(k + 1).unwrap_or_default();
            match word.as_str() {
                "case" => case_depth += 1,
                "end" if case_depth > 0 => case_depth -= 1,
                _ => {}
            }
            if case_depth > 0 {
                continue;
            }
            let in_join = clauses.last().is_some_and(|c| c.2 == Style::Join);
            let clause = match word.as_str() {
                "with" if k == a => Some((if next == "recursive" { 2 } else { 1 }, Style::With)),
                "select" => {
                    let mut len = 1;
                    if self.is(k + 1, "all") {
                        len = 2;
                    } else if self.is(k + 1, "distinct") {
                        len = 2;
                        if self.is(k + 2, "on") && matches!(self.tokens[k + 3].kind, T::LParen) {
                            len = self.close[k + 3] + 1 - k;
                        }
                    }
                    Some((len, Style::List))
                }
                "from" if previous == "distinct" || previous == "delete" => None,
                "from" | "returning" | "window" => Some((1, Style::List)),
                "set" => Some((1, Style::List)),
                "group" | "order" if next == "by" => Some((2, Style::List)),
                "where" | "having" => Some((1, Style::Single)),
                "values" if previous == "default" => None,
                "values" => {
                    let style = if self.split(k + 1, b).len() > 1 && self.values_rows(k + 1, b) {
                        Style::List
                    } else {
                        Style::Inline
                    };
                    Some((1, style))
                }
                "limit" | "offset" | "fetch" => Some((1, Style::Inline)),
                "for" if ["update", "share", "no", "key"].contains(&next.as_str()) => {
                    Some((1, Style::Inline))
                }
                "insert" | "delete" => {
                    Some((if ["into", "from"].contains(&next.as_str()) { 2 } else { 1 }, Style::Inline))
                }
                "update" if !["do", "for", "key", "no"].contains(&previous) => Some((1, Style::Inline)),
                "on" if next == "conflict" => Some((2, Style::Inline)),
                "using" if !in_join => Some((1, Style::Inline)),
                "union" | "intersect" | "except" => {
                    Some((if next == "all" || next == "distinct" { 2 } else { 1 }, Style::Inline))
                }
                "join" => {
                    // Back over NATURAL LEFT OUTER and the like.
                    let mut start = n;
                    while start > 0
                        && self.word(positions[start - 1]).is_some_and(|w| {
                            ["natural", "left", "right", "full", "inner", "outer", "cross"]
                                .contains(&w.as_str())
                        })
                    {
                        start -= 1;
                    }
                    let first = positions[start];
                    if clauses.last().is_some_and(|c| c.0 == first) {
                        None
                    } else {
                        clauses.push((first, k + 1 - first, Style::Join));
                        None
                    }
                }
                _ => None,
            };
            if let Some((len, style)) = clause {
                clauses.push((k, len, style));
            }
        }
        if clauses.first().is_none_or(|c| c.0 != a) {
            clauses.insert(0, (a, 0, Style::Inline));
        }
        clauses
    }

    /// Whether `VALUES` is followed by more than one row in parentheses.
    fn values_rows(&self, a: usize, b: usize) -> bool {
        self.split(a, b).iter().all(|&(start, _)| matches!(self.tokens[start].kind, T::LParen))
    }

    fn query(&self, a: usize, b: usize, first_after_break: bool) -> Vec<Doc> {
        let clauses = self.clauses(a, b);
        let mut out = Vec::new();
        for (n, &(start, head, style)) in clauses.iter().enumerate() {
            let end = clauses.get(n + 1).map_or(b, |c| c.0);
            if n > 0 {
                out.push(Doc::Line);
            }
            let after_break = n > 0 || first_after_break;
            let mut clause = Vec::new();
            self.run(start, start + head, &mut clause, after_break);
            let body = start + head;
            let head_empty = head == 0;
            if body < end {
                match style {
                    Style::List => {
                        let mut nest = vec![Doc::Line];
                        nest.extend(self.list(body, end));
                        clause.push(Doc::Nest(nest));
                    }
                    Style::Single => {
                        let mut item = Vec::new();
                        self.run(body, end, &mut item, true);
                        clause.push(Doc::Nest(vec![Doc::Line, group(item)]));
                    }
                    Style::Inline => self.run(body, end, &mut clause, head_empty && after_break),
                    Style::Join => {
                        let on = self.top_level(body, end).find(|&k| self.is(k, "on") || self.is(k, "using"));
                        match on {
                            Some(on) => {
                                self.run(body, on, &mut clause, false);
                                let mut rest = Vec::new();
                                self.run(on, end, &mut rest, true);
                                clause.push(Doc::Nest(vec![Doc::Line, group(rest)]));
                            }
                            None => self.run(body, end, &mut clause, false),
                        }
                    }
                    Style::With => {
                        for (m, (s, e)) in self.split(body, end).into_iter().enumerate() {
                            if m > 0 {
                                clause.push(Doc::Line);
                            }
                            self.run(s, e, &mut clause, m > 0);
                        }
                    }
                }
            }
            out.push(group(clause));
        }
        out
    }

    // ------------------------------------------------------------ expressions

    /// Tokens inline, with parentheses, `CASE` and `AND`/`OR` as places to
    /// break.
    fn run(&self, a: usize, b: usize, out: &mut Vec<Doc>, first_after_break: bool) {
        let mut i = a;
        let mut between = false;
        while i < b {
            let after_break = first_after_break && i == a;
            match self.tokens[i].kind {
                T::LParen | T::LBracket if self.close[i] < b => {
                    self.parens(i, out, after_break);
                    i = self.close[i] + 1;
                    continue;
                }
                _ => {}
            }
            match self.word(i).as_deref() {
                Some("case") => {
                    let end = self.case_end(i, b);
                    self.case(i, end, out, after_break);
                    i = end + 1;
                    continue;
                }
                Some("between") => between = true,
                Some("and") if between => between = false,
                Some("and" | "or") if i > a => {
                    out.push(Doc::Line);
                    self.token(i, out, true);
                    i += 1;
                    continue;
                }
                _ => {}
            }
            self.token(i, out, after_break);
            i += 1;
        }
    }

    fn parens(&self, open: usize, out: &mut Vec<Doc>, after_break: bool) {
        let close = self.close[open];
        self.token(open, out, after_break);
        if close == open + 1 {
            self.token(close, out, false);
            return;
        }
        let inner = if self.query_start(open + 1) {
            self.query(open + 1, close, true)
        } else {
            self.list(open + 1, close)
        };
        let mut nest = vec![Doc::SoftLine];
        nest.extend(inner);
        let mut docs = vec![Doc::Nest(nest), Doc::SoftLine];
        self.token(close, &mut docs, true);
        out.push(Doc::Group { force: self.forced.contains(&open), docs });
    }

    /// The `END` of the `CASE` at `start`.
    fn case_end(&self, start: usize, b: usize) -> usize {
        let mut depth = 0;
        for k in self.top_level(start, b) {
            if self.is(k, "case") {
                depth += 1;
            } else if self.is(k, "end") {
                depth -= 1;
                if depth == 0 {
                    return k;
                }
            }
        }
        b - 1
    }

    fn case(&self, start: usize, end: usize, out: &mut Vec<Doc>, after_break: bool) {
        let mut branches = Vec::new();
        let mut depth = 0;
        for k in self.top_level(start + 1, end) {
            if self.is(k, "case") {
                depth += 1;
            } else if self.is(k, "end") {
                depth -= 1;
            } else if depth == 0 && (self.is(k, "when") || self.is(k, "else")) {
                branches.push(k);
            }
        }
        let mut docs = Vec::new();
        let first = branches.first().copied().unwrap_or(end);
        self.run(start, first, &mut docs, after_break);
        let mut nest = Vec::new();
        for (n, &branch) in branches.iter().enumerate() {
            let next = branches.get(n + 1).copied().unwrap_or(end);
            nest.push(Doc::Line);
            let mut part = Vec::new();
            self.run(branch, next, &mut part, true);
            nest.push(group(part));
        }
        docs.push(Doc::Nest(nest));
        docs.push(Doc::Line);
        self.token(end, &mut docs, true);
        out.push(group(docs));
    }
}

/// The length of the block comment at the start of `text`, which can nest.
fn block_comment_len(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut depth = 0;
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == b'/' && bytes[i + 1] == b'*' {
            depth += 1;
            i += 2;
        } else if bytes[i] == b'*' && bytes[i + 1] == b'/' {
            depth -= 1;
            i += 2;
            if depth == 0 {
                return i;
            }
        } else {
            i += 1;
        }
    }
    text.len()
}
