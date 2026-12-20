//! Finds SQL that is wrong, or likely to cause trouble: comparisons with
//! `NULL` that are never true, `NOT IN` with a subquery, schema choices that
//! the PostgreSQL wiki's "Don't Do This" warns about, foreign keys without an
//! index, and so on. See [`RULES`].
//!
//! A finding on a line with `-- noqa` is left out; `-- noqa: rule-a, rule-b`
//! leaves out only those rules.
//!
//! ```
//! let options = pgc::lint::Options::default();
//! let found = pgc::lint::lint(&["SELECT * FROM t WHERE a = NULL;"], &options);
//! let found = found[0].as_ref().unwrap();
//! assert_eq!(found[0].rule, "null-comparison");
//! assert_eq!(pgc::lint::fix("SELECT * FROM t WHERE a = NULL;", found), "SELECT * FROM t WHERE a is null;");
//! ```

mod rules;

use crate::ast::Span;
use crate::error::ParseError;
use crate::format::Case;

pub use rules::{RULES, needs_quotes};

/// A lint rule.
#[derive(Debug)]
pub struct Rule {
    /// Such as `null-comparison`: for `-- noqa` and settings.
    pub name: &'static str,
    /// What it finds, in a line.
    pub summary: &'static str,
    /// Why it matters and what to do instead.
    pub explanation: &'static str,
    /// Whether `pgc lint --fix` can fix what it finds.
    pub fixable: bool,
}

/// A replacement of the text at `span`.
#[derive(Debug, Clone, PartialEq)]
pub struct Edit {
    pub span: Span,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Diagnostic {
    pub rule: &'static str,
    pub message: String,
    pub span: Span,
    /// Edits that fix it; empty if it needs a person.
    pub fix: Vec<Edit>,
}

#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Rules not to check.
    pub ignore: Vec<String>,
    /// The case of keywords that fixes write.
    pub keywords: Case,
}

/// The rule with this name.
pub fn rule(name: &str) -> Option<&'static Rule> {
    RULES.iter().find(|rule| rule.name == name)
}

/// Lints scripts together: rules about the schema, such as indexes for
/// foreign keys, see the tables and indexes of all of them. The result has
/// the findings of each script, in order, or why it could not be parsed.
pub fn lint(sources: &[&str], options: &Options) -> Vec<Result<Vec<Diagnostic>, ParseError>> {
    let parsed: Vec<_> = sources.iter().map(|source| crate::parser::parse_with_roles(source)).collect();
    // The schema all the scripts make, as far as they make one.
    let mut catalog = crate::schema::Catalog::new();
    for (statements, _, _) in parsed.iter().flatten() {
        for statement in statements {
            let _ = catalog.apply(statement);
        }
    }
    parsed
        .into_iter()
        .zip(sources)
        .map(|(parsed, source)| {
            let (statements, tokens, _) = parsed?;
            let mut found = rules::check(source, &statements, &tokens, &catalog, options);
            found.retain(|d| !options.ignore.iter().any(|i| i == d.rule) && !suppressed(source, d));
            found.sort_by_key(|d| (d.span.start, d.rule));
            Ok(found)
        })
        .collect()
}

/// Whether the line of a finding says `-- noqa`, for all rules or its own.
fn suppressed(source: &str, diagnostic: &Diagnostic) -> bool {
    noqa(source, diagnostic.span, diagnostic.rule)
}

/// Whether the line at `span` says `-- noqa`, for all rules or for `rule`.
pub fn noqa(source: &str, span: Span, rule: &str) -> bool {
    let start = span.start.min(source.len());
    let line_start = source[..start].rfind('\n').map_or(0, |i| i + 1);
    let line_end = source[start..].find('\n').map_or(source.len(), |i| start + i);
    let line = &source[line_start..line_end];
    let Some(at) = line.find("-- noqa") else { return false };
    match line[at + "-- noqa".len()..].trim_start().strip_prefix(':') {
        Some(list) => list.split(',').any(|r| r.trim() == rule),
        None => true,
    }
}

/// Applies the fixes of the findings. Fixes that overlap one applied
/// before them are left out; lint again to see what is left.
pub fn fix(source: &str, diagnostics: &[Diagnostic]) -> String {
    let mut edits: Vec<&Edit> = Vec::new();
    for diagnostic in diagnostics {
        let overlaps = diagnostic.fix.iter().any(|edit| {
            edits.iter().any(|e| {
                edit.span.start < e.span.end.max(e.span.start + 1)
                    && e.span.start < edit.span.end.max(edit.span.start + 1)
            })
        });
        if !overlaps {
            edits.extend(&diagnostic.fix);
        }
    }
    edits.sort_by_key(|e| (e.span.start, e.span.end));
    let mut out = String::with_capacity(source.len());
    let mut at = 0;
    for edit in edits {
        out.push_str(&source[at..edit.span.start]);
        out.push_str(&edit.text);
        at = edit.span.end;
    }
    out.push_str(&source[at..]);
    out
}
