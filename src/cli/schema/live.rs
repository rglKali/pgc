//! The schema of a live database, read with `pg_dump --schema-only` and
//! parsed like any SQL file, so that it goes through the same model as the
//! schema files and the migrations.

use std::process::Command;

use pgc::schema::Catalog;

use super::migrations::redact;
use crate::input::Source;
use crate::report::Reporter;

/// The pg_dump to run: `PGC_PG_DUMP`, or `pg_dump` on the PATH.
fn pg_dump() -> String {
    std::env::var("PGC_PG_DUMP").ok().filter(|p| !p.is_empty()).unwrap_or_else(|| "pg_dump".into())
}

/// Whether pg_dump can be run, for commands that only use it if it can.
pub fn available() -> bool {
    Command::new(pg_dump()).arg("--version").output().is_ok_and(|o| o.status.success())
}

/// The database's schema as pg_dump writes it, without pgc's own records,
/// owners and privileges.
pub fn dump(url: &str, reporter: &mut Reporter) -> Option<Source> {
    let program = pg_dump();
    let output = Command::new(&program)
        .args(["--schema-only", "--no-owner", "--exclude-schema=pgc", "--dbname", url])
        .output();
    let output = match output {
        Ok(output) => output,
        Err(error) => {
            reporter.error(&format!(
                "cannot run {program}: {error}\n  \
                 pgc reads a live database's schema with pg_dump, from PostgreSQL's client tools. \
                 Install them, or point PGC_PG_DUMP to pg_dump."
            ));
            return None;
        }
    };
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        reporter.error(&format!(
            "{program} could not read the database at {}:\n  {}",
            redact(url),
            stderr.trim().replace('\n', "\n  ")
        ));
        return None;
    }
    // Without what makes equal dumps differ: psql's meta-commands, such as
    // \restrict with its random key, and the versions of the server and of
    // pg_dump.
    let text = String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|line| {
            !line.starts_with('\\')
                && !line.starts_with("-- Dumped from database version")
                && !line.starts_with("-- Dumped by pg_dump version")
        })
        .collect::<Vec<_>>()
        .join("\n");
    Some(Source { name: format!("<pg_dump of {}>", redact(url)), text })
}

/// A dump in the model.
/// pg_dump's `select pg_catalog.set_config('search_path', '', false)`, or a `set search_path`.
fn is_search_path(statement: &pgc::ast::Statement) -> bool {
    match &statement.kind {
        pgc::ast::StatementKind::Set(set) => set.name.name() == "search_path",
        pgc::ast::StatementKind::Query(_) => {
            pgc::to_sql(std::slice::from_ref(statement)).to_lowercase().contains("set_config('search_path'")
        }
        _ => false,
    }
}

pub fn model(source: &Source, reporter: &mut Reporter) -> Option<Catalog> {
    let statements = pgc::parse(&source.text).map_err(|error| reporter.parse_error(source, &error)).ok()?;
    let mut catalog = Catalog::new();
    for statement in &statements {
        // pg_dump empties the search path, as it qualifies every name. The
        // default path means the same for such SQL, as pg_catalog comes
        // first anyway, and spares the SQL pgc writes from this model a
        // `set search_path = ''` before each object.
        if is_search_path(statement) {
            continue;
        }
        // Notes are about what the model leaves out, which the files leave
        // out the same way.
        if let Err(error) = catalog.apply(statement) {
            reporter.schema_error(source, &error);
            return None;
        }
    }
    Some(catalog)
}
