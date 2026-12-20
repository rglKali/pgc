//! `pgc query`: typed code from SQL queries, without a database.

mod go;
mod names;
mod py;
mod source;
mod ts;

use std::path::{Path, PathBuf};

use pgc::ast::{Span, StatementKind};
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
        let (found, errors) = source::queries(index, source);
        queries.extend(found);
        for error in errors {
            reporter.error_at(source, &error.message, error.span);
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
    // The queries that are right are still analysed, for their errors.
    if queries.is_empty() && !reporter.failed() {
        reporter.error(&format!("no queries in {}; `pgc query new` writes one", config.queries.display()));
        return None;
    }
    let mut analyses = Vec::new();
    let mut unmarked = Vec::new();
    let mut channels = Vec::new();
    for (index, query) in queries.iter().enumerate() {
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
        let channel = match &statement.kind {
            StatementKind::Listen(channel) => Some(channel.name.clone()),
            _ => None,
        };
        let misplaced = match (&statement.kind, query.kind) {
            (StatementKind::Listen(_), Kind::Listen) => None,
            (StatementKind::Listen(_), _) => Some(format!(
                "query {} listens, so it is :listen: its function listens on a connection of its own, \
                 since a pool's connections are shared",
                query.name
            )),
            (_, Kind::Listen) => Some(format!(
                "query {} is :listen, so it is `listen channel`, such as `listen jobs`",
                query.name
            )),
            (StatementKind::Unlisten(_), _) => Some(format!(
                "query {} unlistens, which needs no query: the function of a :listen query returns \
                 one that stops listening",
                query.name
            )),
            _ => None,
        };
        if let Some(message) = misplaced {
            reporter.error_at(source, &message, query.name_span);
            continue;
        }
        match pgc::query::analyze(&catalog, statement) {
            Ok(analysis) => {
                let void = analysis.columns.iter().any(|c| c.ty == Type::builtin("void"));
                if void && matches!(query.kind, Kind::One | Kind::Many) {
                    let message = format!(
                        "query {} returns void, which is no value, as from pg_notify(): make it :exec",
                        query.name
                    );
                    reporter.error_at(source, &message, query.name_span);
                    continue;
                }
                channels.push((index, channel));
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
                // `"total!"` is sent as `total`, with quotes only if the
                // name needs them: a `!` or `?` needs them, so they are there.
                let mut sql = query.sql.clone();
                let mut marks = analysis.marks.clone();
                marks.sort_unstable_by_key(|span| span.start);
                marks.dedup();
                for span in marks.iter().rev() {
                    let alias = &sql[span.start..span.end];
                    let Some(name) = alias
                        .strip_prefix('"')
                        .and_then(|a| a.strip_suffix("!\"").or_else(|| a.strip_suffix("?\"")))
                    else {
                        continue;
                    };
                    let unmarked = if name.contains('"') || pgc::lint::needs_quotes(name) {
                        format!("\"{name}\"")
                    } else {
                        name.to_string()
                    };
                    sql.replace_range(span.start..span.end, &unmarked);
                }
                unmarked.push((index, sql));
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
    for (index, sql) in unmarked {
        queries[index].sql = sql;
    }
    for (index, channel) in channels {
        queries[index].channel = channel;
    }
    unnotified(&catalog, &sources, &queries, reporter);
    Some(Analysed { sources, queries, analyses })
}

/// A name as SQL writes it: quoted if it needs to be.
pub(crate) fn quoted_name(name: &str) -> String {
    if name.contains('"') || pgc::lint::needs_quotes(name) {
        format!("\"{}\"", name.replace('"', "\"\""))
    } else {
        name.to_string()
    }
}

/// Warns about each channel a query listens on that nothing in the schema or
/// the queries notifies, unless something notifies a channel pgc cannot tell.
fn unnotified(
    catalog: &pgc::schema::Catalog,
    sources: &[Source],
    queries: &[Query],
    reporter: &mut Reporter,
) {
    if queries.iter().all(|q| q.channel.is_none()) {
        return;
    }
    let mut notified = pgc::query::Notifications::default();
    for query in queries.iter().filter(|q| q.channel.is_none()) {
        notified.add(&query.sql);
    }
    for function in catalog.schemas.values().flat_map(|s| s.functions.values()) {
        match &function.definition.body {
            Some(pgc::ast::FunctionBody::Source { definition, .. }) => notified.add(definition),
            Some(_) => notified.add(&function.definition.to_string()),
            None => {}
        }
    }
    if notified.dynamic {
        return;
    }
    for query in queries {
        let Some(channel) = &query.channel else { continue };
        if notified.channels.contains(channel) {
            continue;
        }
        let hint = match notified.channels.iter().find(|c| c.to_lowercase() == *channel) {
            Some(other) => format!(
                "; pg_notify() notifies {other}, as written, while `listen` folds a name to lower case \
                 unless it is quoted: `listen \"{other}\"`"
            ),
            None => ". If something else notifies it, this is fine".into(),
        };
        let message = format!(
            "query {} listens on the channel {channel}, which nothing in the schema files or the queries \
             notifies{hint}",
            query.name
        );
        reporter.warning(&sources[query.file], &message, query.name_span);
    }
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
        if let Some(channel) = &query.channel {
            out.push_str(&format!("{} :listen on {channel}\n", query.name));
            continue;
        }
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
                "channel": query.channel,
                // As generated code sends it: $1 for each @name, and no `!` or `?` on aliases.
                "sql": query.sql,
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

/// The start of the first line of each file pgc generates, by which it
/// knows its own, from any release.
const GO_MARK: &str = "// Code generated by pgc";
const PY_MARK: &str = "# Code generated by pgc";
const TS_MARK: &str = "// Code generated by pgc";

/// The first line of a generated file, with the release that made it.
pub(crate) fn generated_line(comment: &str) -> String {
    format!("{comment} Code generated by pgc {}. DO NOT EDIT.\n", crate::config::RELEASE)
}

/// Whether pgc wrote this file: whether it starts with `mark`.
fn ours(path: &Path, mark: &str) -> bool {
    std::fs::read_to_string(path).is_ok_and(|text| text.starts_with(mark))
}

/// The queries of one query file.
struct QueryFile<'a> {
    /// The file's path in the query directory, in parts and without `.sql`:
    /// `["admin", "users"]`.
    parts: Vec<String>,
    /// The file's name, for messages.
    source: String,
    /// Each query, with its index among all of them.
    queries: Vec<(usize, &'a Query, &'a Analysis)>,
}

fn by_file<'a>(config: &Config, analysed: &'a Analysed) -> Vec<QueryFile<'a>> {
    let mut files: Vec<QueryFile> = Vec::new();
    for (index, (query, analysis)) in analysed.queries.iter().zip(&analysed.analyses).enumerate() {
        let name = &analysed.sources[query.file].name;
        match files.last_mut() {
            Some(file) if file.source == *name => file.queries.push((index, query, analysis)),
            _ => {
                let path = Path::new(name);
                let relative = path.strip_prefix(&config.queries).unwrap_or(path).with_extension("");
                let parts =
                    relative.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
                files.push(QueryFile {
                    parts,
                    source: name.clone(),
                    queries: vec![(index, query, analysis)],
                });
            }
        }
    }
    files
}

/// Writes generated files to `dir`, and removes those that pgc wrote there
/// before and that no query file makes any more. Refuses to overwrite a file
/// that pgc did not write.
/// Writes the generated files and removes those no query file makes any
/// more; with `check`, only reports the files that are not as they would be
/// written. Never touches a file that pgc did not write.
fn write_all(
    dir: &Path,
    files: &[(String, String)],
    mark: &str,
    extension: &str,
    recursive: bool,
    check: bool,
    reporter: &mut Reporter,
) -> Option<String> {
    let paths: Vec<PathBuf> = files.iter().map(|(name, _)| dir.join(name)).collect();
    for path in &paths {
        if path.exists() && !ours(path, mark) {
            reporter.error(&format!(
                "{} is not a file pgc wrote, so pgc leaves it alone: rename the query file that \
                 would make it, or move it away",
                path.display()
            ));
        }
    }
    if reporter.failed() {
        return None;
    }
    let mut found = Vec::new();
    find_generated(dir, mark, extension, recursive, &mut found);
    let stale: Vec<PathBuf> = found.into_iter().filter(|p| !paths.contains(p)).collect();
    if check {
        let command = format!("pgc query {extension}");
        for (path, (_, text)) in paths.iter().zip(files) {
            let problem = match std::fs::read_to_string(path) {
                Ok(existing) if existing == *text => continue,
                Ok(_) => "out of date with the query files",
                Err(_) => "missing",
            };
            reporter.in_file("error", &path.display().to_string(), &format!("{problem}: run `{command}`"));
        }
        for path in &stale {
            let message = format!("stale, as its query file is gone: run `{command}`, which removes it");
            reporter.in_file("error", &path.display().to_string(), &message);
        }
        return Some(String::new());
    }
    let mut out = String::new();
    for (path, (_, text)) in paths.iter().zip(files) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| reporter.error(&format!("{}: {e}", parent.display())))
                .ok()?;
        }
        std::fs::write(path, text).map_err(|e| reporter.error(&format!("{}: {e}", path.display()))).ok()?;
        out.push_str(&format!("{}\n", path.display()));
    }
    for path in stale {
        match std::fs::remove_file(&path) {
            Ok(()) => {
                reporter.info(&format!("removed {}, as no query file makes it any more", path.display()))
            }
            Err(e) => reporter.error(&format!("{}: {e}", path.display())),
        }
    }
    Some(out)
}

/// The files under `dir` that pgc generated: those that start with `mark`.
fn find_generated(dir: &Path, mark: &str, extension: &str, recursive: bool, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for path in entries.flatten().map(|e| e.path()) {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if path.is_dir() {
            let skipped = name.starts_with('.') || ["__pycache__", "node_modules"].contains(&name.as_str());
            if recursive && !skipped {
                find_generated(&path, mark, extension, recursive, out);
            }
        } else if path.extension().is_some_and(|e| e == extension) && ours(&path, mark) {
            out.push(path);
        }
    }
}

fn up_to_date(dir: &Path, files: usize, reporter: &mut Reporter) {
    if !reporter.failed() {
        reporter.info(&format!("{files} generated file{} in {} up to date", plural(files), dir.display()));
    }
}

/// Whether `dir` holds code that `pgc query go`, `py` or `ts` generated, which
/// `pgc check` then checks.
pub fn generated_go(config: &Config) -> bool {
    ours(&config.go_out.join("pgc.go"), GO_MARK)
}

pub fn generated_py(config: &Config) -> bool {
    ours(&config.py_out.join("pgc.py"), PY_MARK)
}

pub fn generated_ts(config: &Config) -> bool {
    ours(&config.ts_out.join("pgc.ts"), TS_MARK)
}

/// Writes a file, and says where.
fn write(path: &Path, text: &str, reporter: &mut Reporter) -> Option<String> {
    if let Some(dir) = path.parent()
        && !dir.as_os_str().is_empty()
    {
        std::fs::create_dir_all(dir).map_err(|e| reporter.error(&format!("{}: {e}", dir.display()))).ok()?;
    }
    std::fs::write(path, text).map_err(|e| reporter.error(&format!("{}: {e}", path.display()))).ok()?;
    Some(format!("{}\n", path.display()))
}

/// Reports a query file whose name makes no good output file name.
fn bad_file_name(source: &str, problem: &str, reporter: &mut Reporter) {
    reporter.error(&format!("{source}: {problem}; rename the file"));
}

/// Runs a generator, and reports its error at the query it is about.
fn generated<T>(
    analysed: &Analysed,
    reporter: &mut Reporter,
    generate: impl FnOnce() -> Result<T, (usize, String)>,
) -> Option<T> {
    match generate() {
        Ok(files) => Some(files),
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
    check: bool,
    verbose: bool,
    reporter: &mut Reporter,
) -> Option<String> {
    let analysed = analyse(config, verbose, reporter)?;
    let dir = out.unwrap_or_else(|| config.go_out.clone());
    // The package pgc.go has, unless one is given: as it was generated.
    let existing = std::fs::read_to_string(dir.join("pgc.go"))
        .ok()
        .filter(|text| text.starts_with(GO_MARK))
        .and_then(|text| text.lines().find_map(|l| l.strip_prefix("package ").map(|p| p.trim().to_string())));
    let package = match package.or_else(|| config.go_package.clone()).or(existing) {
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
    let mut files: Vec<go::File> = Vec::new();
    for file in by_file(config, &analysed) {
        // One package: a file in a subdirectory gets the directory in its name.
        let stem = file.parts.iter().map(|p| names::words(p).join("_")).collect::<Vec<_>>().join("_");
        if stem.is_empty() || stem == "pgc" {
            let problem = format!("it would make {stem}.go, which pgc keeps for itself");
            bad_file_name(&file.source, &problem, reporter);
        } else if let Some(problem) = names::go_file_problem(&stem) {
            bad_file_name(&file.source, &format!("it would make {stem}.go, and {problem}"), reporter);
        } else if let Some(other) = files.iter().find(|f| f.stem == stem) {
            let problem = format!("it would make {stem}.go, as {} does", other.source);
            bad_file_name(&file.source, &problem, reporter);
        }
        files.push(go::File { stem, source: file.source, queries: file.queries });
    }
    if reporter.failed() {
        return None;
    }
    let generated = generated(&analysed, reporter, || go::generate(&package, &files))?;
    let written = write_all(&dir, &generated, GO_MARK, "go", false, check, reporter)?;
    if check {
        up_to_date(&dir, generated.len(), reporter);
        return Some(written);
    }
    reporter.info(&format!(
        "wrote {} to {} in {} (package {package})",
        count(analysed.queries.len(), "query", "queries"),
        count(generated.len(), "file", "files"),
        dir.display()
    ));
    Some(written)
}

pub fn py(
    config: &Config,
    out: Option<PathBuf>,
    check: bool,
    verbose: bool,
    reporter: &mut Reporter,
) -> Option<String> {
    let analysed = analyse(config, verbose, reporter)?;
    let dir = out.unwrap_or_else(|| config.py_out.clone());
    let mut files: Vec<py::File> = Vec::new();
    for file in by_file(config, &analysed) {
        let module: Vec<String> = file.parts.iter().map(|p| names::words(p).join("_")).collect();
        let bad = module.iter().find(|m| {
            m.is_empty() || m.starts_with(|c: char| c.is_ascii_digit()) || names::is_python_keyword(m)
        });
        if let Some(bad) = bad {
            bad_file_name(&file.source, &format!("`{bad}` cannot be a Python module name"), reporter);
        } else if module == ["pgc"] {
            bad_file_name(&file.source, "it would make pgc.py, which pgc keeps for itself", reporter);
        } else if files.iter().any(|f| f.module == module) {
            let problem = format!("another query file also makes {}.py", module.join("/"));
            bad_file_name(&file.source, &problem, reporter);
        }
        files.push(py::File { module, queries: file.queries });
    }
    if reporter.failed() {
        return None;
    }
    let generated = generated(&analysed, reporter, || py::generate(&files))?;
    let written = write_all(&dir, &generated, PY_MARK, "py", true, check, reporter)?;
    if check {
        up_to_date(&dir, generated.len(), reporter);
        return Some(written);
    }
    reporter.info(&format!(
        "wrote {} to {} in {}",
        count(analysed.queries.len(), "query", "queries"),
        count(generated.len(), "file", "files"),
        dir.display()
    ));
    Some(written)
}

pub fn ts(
    config: &Config,
    out: Option<PathBuf>,
    check: bool,
    verbose: bool,
    reporter: &mut Reporter,
) -> Option<String> {
    let analysed = analyse(config, verbose, reporter)?;
    let dir = out.unwrap_or_else(|| config.ts_out.clone());
    let mut files: Vec<ts::File> = Vec::new();
    for file in by_file(config, &analysed) {
        let module: Vec<String> = file.parts.iter().map(|p| names::words(p).join("_")).collect();
        if module.iter().any(String::is_empty) {
            bad_file_name(&file.source, "its name has no letters or digits", reporter);
        } else if module == ["pgc"] {
            bad_file_name(&file.source, "it would make pgc.ts, which pgc keeps for itself", reporter);
        } else if files.iter().any(|f| f.module == module) {
            let problem = format!("another query file also makes {}.ts", module.join("/"));
            bad_file_name(&file.source, &problem, reporter);
        }
        files.push(ts::File { module, queries: file.queries });
    }
    if reporter.failed() {
        return None;
    }
    let generated = generated(&analysed, reporter, || ts::generate(&files))?;
    let written = write_all(&dir, &generated, TS_MARK, "ts", true, check, reporter)?;
    if check {
        up_to_date(&dir, generated.len(), reporter);
        return Some(written);
    }
    reporter.info(&format!(
        "wrote {} to {} in {}",
        count(analysed.queries.len(), "query", "queries"),
        count(generated.len(), "file", "files"),
        dir.display()
    ));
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
        Kind::Listen => "listen users",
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

/// `1 query`, `2 queries`.
fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}
