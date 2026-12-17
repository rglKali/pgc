//! `pgc query`: typed code from SQL queries, without a database.

mod go;
mod names;
mod py;
mod source;

use std::path::{Path, PathBuf};

use pgc::ast::Span;
use pgc::query::{Analysis, Type};

use crate::config::Config;
use crate::input::{self, Source};
use crate::report::Reporter;
use crate::report::plural;
use source::{Kind, Query};

/// The queries of the query files, analysed against the schema files.
struct Analysed {
    sources: Vec<Source>,
    queries: Vec<Query>,
    analyses: Vec<Analysis>,
}

fn analyse(config: &Config, verbose: bool, reporter: &mut Reporter) -> Option<Analysed> {
    let catalog = crate::schema::schema_catalog(config, verbose, reporter)?;
    if !config.queries.exists() {
        reporter.error(&format!(
            "no query files: {} does not exist\n  \
             Write queries there, or point to it with --queries, PGC_QUERIES or [query] dir in pgc.toml. \
             `pgc query new` starts a file.",
            config.queries.display()
        ));
        return None;
    }
    let sources =
        input::read_paths(std::slice::from_ref(&config.queries)).map_err(|e| reporter.io_error(&e)).ok()?;
    let mut queries: Vec<Query> = Vec::new();
    for (index, source) in sources.iter().enumerate() {
        match source::queries(index, source) {
            Ok(found) => queries.extend(found),
            Err(error) => reporter.error_at(source, &error.message, error.span),
        }
    }
    for (i, query) in queries.iter().enumerate() {
        if let Some(first) = queries[..i].iter().find(|q| names::snake(&q.name) == names::snake(&query.name))
        {
            let message =
                format!("query {} is named like {} in {}", query.name, first.name, sources[first.file].name);
            reporter.error_at(&sources[query.file], &message, query.name_span);
        }
    }
    if reporter.failed() {
        return None;
    }
    if queries.is_empty() {
        reporter.error(&format!("no queries in {}; `pgc query new` writes one", config.queries.display()));
        return None;
    }
    let mut analyses = Vec::new();
    for query in &queries {
        let source = &sources[query.file];
        let located =
            |offset: usize| Span { start: query.file_offset(offset), end: query.file_offset(offset) };
        let statements = match pgc::parse(&query.sql) {
            Ok(statements) => statements,
            Err(error) => {
                reporter.error_at(source, &query.with_names(&error.message), located(error.offset));
                continue;
            }
        };
        if query.doc.first().is_some_and(|line| line.ends_with(PLACEHOLDER)) {
            let message = format!(
                "the documentation of {} is still the placeholder from `pgc query new`: say what it does",
                query.name
            );
            reporter.warning(source, &message, query.name_span);
        }
        let [statement] = &statements[..] else {
            let message = format!("query {} must be one statement, not {}", query.name, statements.len());
            reporter.error_at(source, &message, query.name_span);
            continue;
        };
        match pgc::query::analyze(&catalog, statement) {
            Ok(analysis) => {
                // One column needs no name: it is returned as a plain value.
                let unnamed: Vec<String> = analysis
                    .columns
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| analysis.columns.len() > 1 && c.name == pgc::query::UNNAMED)
                    .map(|(i, _)| (i + 1).to_string())
                    .collect();
                if !unnamed.is_empty() {
                    let message = format!(
                        "{} {} of {} {} no name: give {} one with `as`, such as `count(*) + 1 as total`",
                        if unnamed.len() == 1 { "column" } else { "columns" },
                        unnamed.join(", "),
                        query.name,
                        if unnamed.len() == 1 { "has" } else { "have" },
                        if unnamed.len() == 1 { "it" } else { "each" },
                    );
                    reporter.error_at(source, &message, query.name_span);
                    continue;
                }
                analyses.push(analysis)
            }
            Err(error) => {
                let span = Span {
                    start: query.file_offset(error.span.start),
                    end: query.file_offset(error.span.end),
                };
                reporter.error_at(source, &query.with_names(&error.message), span);
            }
        }
    }
    if reporter.failed() {
        return None;
    }
    Some(Analysed { sources, queries, analyses })
}

fn describe(ty: &Type, nullable: bool) -> String {
    format!("{ty}{}", if nullable { "?" } else { "" })
}

/// The signature of each query, as `check` prints it.
fn signatures(analysed: &Analysed) -> String {
    let mut out = String::new();
    for (query, analysis) in analysed.queries.iter().zip(&analysed.analyses) {
        let params: Vec<String> = analysis
            .params
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let name = query
                    .named_params
                    .get(i)
                    .map(|n| format!("@{n}"))
                    .unwrap_or_else(|| format!("${}", i + 1));
                format!("{name} {}", describe(&p.ty, p.nullable))
            })
            .collect();
        let columns: Vec<String> =
            analysis.columns.iter().map(|c| format!("{} {}", c.name, describe(&c.ty, c.nullable))).collect();
        out.push_str(&format!("{} {}({})", query.name, query.kind.as_str(), params.join(", ")));
        if !columns.is_empty() {
            out.push_str(&format!(" -> {}", columns.join(", ")));
        }
        out.push('\n');
    }
    out
}

/// Each query as `check --format json` gives it.
fn queries_json(analysed: &Analysed) -> serde_json::Value {
    let typed = |name: String, ty: &Type, nullable: bool| serde_json::json!({ "name": name, "type": ty.to_string(), "nullable": nullable });
    analysed
        .queries
        .iter()
        .zip(&analysed.analyses)
        .map(|(query, analysis)| {
            let source = &analysed.sources[query.file];
            let line = source.text[..query.name_span.start.min(source.text.len())].matches('\n').count() + 1;
            serde_json::json!({
                "name": query.name,
                "kind": query.kind.as_str().trim_start_matches(':'),
                "file": source.name,
                "line": line,
                "params": analysis.params.iter().enumerate().map(|(i, p)| {
                    let name = query.named_params.get(i).cloned().unwrap_or_else(|| format!("${}", i + 1));
                    typed(name, &p.ty, p.nullable)
                }).collect::<Vec<_>>(),
                "columns": analysis.columns.iter().map(|c| typed(c.name.clone(), &c.ty, c.nullable)).collect::<Vec<_>>(),
                "one_row": analysis.one_row,
            })
        })
        .collect()
}

pub fn check(config: &Config, verbose: bool, reporter: &mut Reporter) -> Option<String> {
    let analysed = analyse(config, verbose, reporter)?;
    reporter.set("queries", queries_json(&analysed));
    let files = analysed.sources.len();
    reporter.info(&format!(
        "ok: {} quer{} in {} file{}",
        analysed.queries.len(),
        if analysed.queries.len() == 1 { "y" } else { "ies" },
        files,
        plural(files)
    ));
    Some(signatures(&analysed))
}

/// Writes a generated file, and says where.
fn write(path: &Path, text: &str, reporter: &mut Reporter) -> Option<String> {
    if let Some(dir) = path.parent()
        && !dir.as_os_str().is_empty()
    {
        std::fs::create_dir_all(dir).map_err(|e| reporter.error(&format!("{}: {e}", dir.display()))).ok()?;
    }
    std::fs::write(path, text).map_err(|e| reporter.error(&format!("{}: {e}", path.display()))).ok()?;
    Some(format!("{}\n", path.display()))
}

fn generated(
    analysed: &Analysed,
    reporter: &mut Reporter,
    generate: impl Fn(&[(&Query, &Analysis)]) -> Result<String, (usize, String)>,
) -> Option<String> {
    let pairs: Vec<(&Query, &Analysis)> = analysed.queries.iter().zip(&analysed.analyses).collect();
    match generate(&pairs) {
        Ok(text) => Some(text),
        Err((index, message)) => {
            let query = &analysed.queries[index];
            reporter.error_at(
                &analysed.sources[query.file],
                &format!("query {}: {message}", query.name),
                query.name_span,
            );
            None
        }
    }
}

pub fn go(
    config: &Config,
    out: Option<PathBuf>,
    package: Option<String>,
    verbose: bool,
    reporter: &mut Reporter,
) -> Option<String> {
    let analysed = analyse(config, verbose, reporter)?;
    let dir = out.unwrap_or_else(|| config.go_out.clone());
    let package = match package.or_else(|| config.go_package.clone()) {
        Some(package) if names::go_package(&package) => package,
        Some(package) => {
            reporter
                .error(&format!("`{package}` is not a Go package name: use lower case letters and digits"));
            return None;
        }
        // The directory's name, if it makes one.
        None => std::path::absolute(&dir)
            .ok()
            .and_then(|d| d.file_name().map(|n| n.to_string_lossy().to_lowercase()))
            .map(|n| n.chars().filter(char::is_ascii_alphanumeric).collect::<String>())
            .filter(|n| names::go_package(n))
            .unwrap_or_else(|| "db".into()),
    };
    let text = generated(&analysed, reporter, |pairs| go::generate(&package, pairs))?;
    let path = dir.join("queries.go");
    let written = write(&path, &text, reporter)?;
    reporter.info(&format!(
        "wrote {} queries to {} (package {package})",
        analysed.queries.len(),
        path.display()
    ));
    Some(written)
}

pub fn py(config: &Config, out: Option<PathBuf>, verbose: bool, reporter: &mut Reporter) -> Option<String> {
    let analysed = analyse(config, verbose, reporter)?;
    let dir = out.unwrap_or_else(|| config.py_out.clone());
    let text = generated(&analysed, reporter, py::generate)?;
    let path = dir.join("queries.py");
    let written = write(&path, &text, reporter)?;
    reporter.info(&format!("wrote {} queries to {}", analysed.queries.len(), path.display()));
    Some(written)
}

/// The template `new` writes.
/// The documentation that `pgc query new` writes, for the person to replace.
const PLACEHOLDER: &str = "says what it does here; this comment becomes the function's documentation.";

fn template(name: &str, kind: Kind) -> String {
    let sql = match kind {
        Kind::One => "select id, name from users where id = @id",
        Kind::Many => "select id, name from users order by id limit @limit",
        Kind::Exec => "delete from users where id = @id",
        Kind::ExecRows => "update users set name = @name where id = @id",
    };
    format!(
        "-- name: {name} {}\n\
         -- {name} {PLACEHOLDER}\n\
         {sql};\n",
        kind.as_str()
    )
}

pub fn new(
    config: &Config,
    name: &str,
    kind: Kind,
    file: Option<PathBuf>,
    reporter: &mut Reporter,
) -> Option<String> {
    let valid = name.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !valid {
        reporter.error(&format!(
            "`{name}` is not a query name: use letters, digits and underscores, starting with a letter"
        ));
        return None;
    }
    let name = names::pascal(name);
    let path = file.unwrap_or_else(|| config.queries.join(format!("{}.sql", names::snake(&name))));
    let existing = std::fs::read_to_string(&path).unwrap_or_default();
    if existing.lines().any(|line| {
        line.trim_start().strip_prefix("-- name:").and_then(|rest| rest.split_whitespace().next())
            == Some(name.as_str())
    }) {
        reporter.error(&format!("{} already has a query named {name}", path.display()));
        return None;
    }
    let mut text = existing.clone();
    if !text.is_empty() {
        text.push_str(if text.ends_with("\n\n") {
            ""
        } else if text.ends_with('\n') {
            "\n"
        } else {
            "\n\n"
        });
    }
    text.push_str(&template(&name, kind));
    let written = write(&path, &text, reporter)?;
    reporter.info(&format!(
        "{} {name} in {}: replace its SQL, then run `pgc query check` to see the types pgc works out",
        if existing.is_empty() { "created" } else { "added" },
        path.display()
    ));
    Some(written)
}

pub use source::Kind as QueryKind;
