//! `pgc fmt` and `pgc lint`.

use std::path::{Path, PathBuf};

use pgc::format::{self, Options};
use pgc::lint;

use crate::config::Config;
use crate::input::{self, Source};
use crate::report::Reporter;
use crate::report::plural;

/// The files to work on: the paths given, or the schema and query files.
/// Migrations are left out: changing one changes its checksum.
fn sources(config: &Config, paths: &[PathBuf], reporter: &mut Reporter) -> Option<Vec<Source>> {
    let paths: Vec<PathBuf> = if paths.is_empty() {
        let found: Vec<PathBuf> =
            [&config.schema, &config.queries].into_iter().filter(|p| p.exists()).cloned().collect();
        if found.is_empty() {
            reporter.error(&format!(
                "nothing to check: neither {} nor {} exists; give files or directories as arguments",
                config.schema.display(),
                config.queries.display()
            ));
            return None;
        }
        found
    } else {
        paths.to_vec()
    };
    let sources = input::read_paths(&paths).map_err(|e| reporter.io_error(&e)).ok()?;
    let migrations = std::path::absolute(&config.migrations).ok();
    let sources = sources
        .into_iter()
        .filter(|source| {
            let inside = migrations.as_ref().is_some_and(|dir| {
                std::path::absolute(Path::new(&source.name)).is_ok_and(|path| path.starts_with(dir))
            });
            if inside {
                reporter
                    .info(&format!("{}: skipped, as changing a migration changes its checksum", source.name));
            }
            !inside
        })
        .collect();
    Some(sources)
}

fn is_stdin(paths: &[PathBuf]) -> bool {
    paths.len() == 1 && paths[0].as_os_str() == "-"
}

/// Formats `source`, making sure that the statements stay the same.
fn formatted(source: &Source, options: &Options, reporter: &mut Reporter) -> Option<String> {
    let out = format::format(&source.text, options).map_err(|e| reporter.parse_error(source, &e)).ok()?;
    let same = match (pgc::parse(&source.text), pgc::parse(&out)) {
        (Ok(before), Ok(after)) => pgc::to_sql(&before) == pgc::to_sql(&after),
        _ => false,
    };
    if !same {
        reporter.error(&format!(
            "{}: left as is, as formatting would change its statements. This is a bug in pgc fmt.",
            source.name
        ));
        return None;
    }
    Some(out)
}

pub fn fmt(
    config: &Config,
    paths: &[PathBuf],
    check: bool,
    options: &Options,
    reporter: &mut Reporter,
) -> Option<String> {
    if is_stdin(paths) {
        let source = input::read(Path::new("-")).map_err(|e| reporter.io_error(&e)).ok()?;
        let out = formatted(&source, options, reporter)?;
        reporter.set("formatted", &out);
        return Some(out);
    }
    let sources = sources(config, paths, reporter)?;
    let mut changed = Vec::new();
    for source in &sources {
        let Some(out) = formatted(source, options, reporter) else { continue };
        if out == source.text {
            continue;
        }
        if check {
            reporter.in_file("error", &source.name, "not formatted: `pgc fmt` reformats it");
        } else if let Err(e) = std::fs::write(&source.name, &out) {
            reporter.in_file("error", &source.name, &e.to_string());
            continue;
        }
        changed.push(source.name.clone());
    }
    let files = |n: usize| format!("{n} file{}", plural(n));
    if check && !changed.is_empty() {
        reporter.error(&format!(
            "{} of {} would be reformatted; `pgc fmt` reformats them",
            files(changed.len()),
            sources.len()
        ));
    } else if changed.is_empty() {
        reporter.info(&format!("{} already formatted", files(sources.len())));
    } else {
        reporter.info(&format!("reformatted {} of {}", files(changed.len()), sources.len()));
    }
    reporter.set(if check { "unformatted" } else { "reformatted" }, &changed);
    // The files it changed; --check lists them as errors instead.
    if check || reporter.is_json() {
        return Some(String::new());
    }
    Some(changed.iter().map(|name| format!("{name}\n")).collect())
}

/// `pgc lint --rules`.
pub fn rules() -> String {
    let width = lint::RULES.iter().map(|r| r.name.len()).max().unwrap_or(0);
    let mut out = String::new();
    for rule in lint::RULES {
        let fix = if rule.fixable { "fix" } else { "   " };
        out.push_str(&format!("{:width$}  {fix}  {}\n", rule.name, rule.summary));
    }
    out
}

/// `pgc lint --explain`.
pub fn explain(name: &str, reporter: &mut Reporter) -> Option<String> {
    let Some(rule) = lint::rule(name) else {
        reporter.error(&format!("there is no rule {name}{}", rule_hint(name)));
        return None;
    };
    let mut out = format!("{}: {}\n\n", rule.name, rule.summary);
    // Wrapped at 80 columns.
    let mut line = String::new();
    for word in rule.explanation.split_whitespace() {
        if !line.is_empty() && line.len() + 1 + word.len() > 80 {
            out.push_str(&line);
            out.push('\n');
            line.clear();
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    out.push_str(&line);
    out.push('\n');
    if rule.fixable {
        out.push_str("\n`pgc lint --fix` fixes it.\n");
    }
    out.push_str(&format!("\nTo allow it on a line, end the line with `-- noqa: {}`.\n", rule.name));
    Some(out)
}

pub fn lint(
    config: &Config,
    paths: &[PathBuf],
    fix: bool,
    ignore: &[String],
    reporter: &mut Reporter,
) -> Option<String> {
    let mut options = lint::Options { ignore: config.lint_ignore.clone(), keywords: config.format.keywords };
    options.ignore.extend(ignore.iter().flat_map(|i| i.split(',')).map(|i| i.trim().to_string()));
    for name in &options.ignore {
        if lint::rule(name).is_none() {
            reporter.error(&format!("there is no rule {name} to ignore{}", rule_hint(name)));
            return None;
        }
    }
    let mut sources = if is_stdin(paths) {
        vec![input::read(Path::new("-")).map_err(|e| reporter.io_error(&e)).ok()?]
    } else {
        sources(config, paths, reporter)?
    };
    let mut fixed = 0;
    if fix && !is_stdin(paths) {
        let texts: Vec<&str> = sources.iter().map(|s| s.text.as_str()).collect();
        let results = lint::lint(&texts, &options);
        for (source, result) in sources.iter_mut().zip(results) {
            let Ok(found) = result else { continue };
            let with_fix: Vec<_> = found.into_iter().filter(|d| !d.fix.is_empty()).collect();
            if with_fix.is_empty() {
                continue;
            }
            let text = lint::fix(&source.text, &with_fix);
            if pgc::parse(&text).is_err() {
                reporter.error(&format!(
                    "{}: left as is, as the fixes would not parse. This is a bug in pgc lint.",
                    source.name
                ));
                continue;
            }
            if let Err(e) = std::fs::write(&source.name, &text) {
                reporter.error(&format!("{}: {e}", source.name));
                continue;
            }
            fixed += with_fix.len();
            source.text = text;
        }
    }
    let texts: Vec<&str> = sources.iter().map(|s| s.text.as_str()).collect();
    let results = lint::lint(&texts, &options);
    let mut problems = 0;
    let mut fixable = 0;
    for (source, result) in sources.iter().zip(results) {
        match result {
            Err(error) => reporter.parse_error(source, &error),
            Ok(found) => {
                for diagnostic in found {
                    problems += 1;
                    fixable += usize::from(!diagnostic.fix.is_empty());
                    reporter.finding(source, diagnostic.rule, &diagnostic.message, diagnostic.span);
                }
            }
        }
    }
    let mut summary = Vec::new();
    if fixed > 0 {
        summary.push(format!("fixed {fixed} problem{}", plural(fixed)));
    }
    if problems > 0 {
        reporter.fail();
        let hint = if fixable > 0 { format!(", {fixable} fixable with --fix") } else { String::new() };
        summary.push(format!("{problems} problem{} left{hint}", plural(problems)));
        summary.push("`pgc lint --explain RULE` says why each matters".into());
    } else if !reporter.failed() {
        summary.push(format!("no problems in {} file{}", sources.len(), plural(sources.len())));
    }
    if !summary.is_empty() {
        reporter.info(&summary.join("; "));
    }
    Some(String::new())
}

/// The rule a misspelled name likely means, or where the rules are listed.
fn rule_hint(name: &str) -> String {
    match pgc::suggest::closest(name, pgc::lint::RULES.iter().map(|r| r.name)) {
        Some(rule) => format!("; did you mean {rule}?"),
        None => "; `pgc lint --rules` lists them".into(),
    }
}
