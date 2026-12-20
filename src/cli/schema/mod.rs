//! `pgc schema`: the schema files, the migrations made from them, and the
//! databases they are applied to.

use std::path::{Path, PathBuf};

use pgc::ast::{ObjectName, ObjectRef, Statement, StatementKind};
use pgc::schema::{Catalog, Migration as Changes, NoteKind};

mod live;
mod migrations;
mod summary;

use crate::config::Config;
use crate::input::{self, Source};
use crate::report::{Reporter, plural};
use migrations::Migration;

/// Builds a catalog from SQL files, reporting errors and warnings. Ignored
/// statements are counted, or listed when `verbose`.
pub fn load(sources: &[Source], verbose: bool, quiet: bool, reporter: &mut Reporter) -> Option<Catalog> {
    let mut catalog = Catalog::new();
    let mut ignored: Vec<(String, usize)> = Vec::new();
    let mut parsed = Vec::new();
    for source in sources {
        let statements =
            pgc::parse(&source.text).map_err(|error| reporter.parse_error(source, &error)).ok()?;
        parsed.push((source, statements));
        let statements = &parsed.last().unwrap().1;
        for statement in statements {
            let notes = match catalog.apply(statement) {
                Ok(notes) => notes,
                Err(error) => {
                    reporter.schema_error(source, &error);
                    return None;
                }
            };
            for note in notes {
                match note.kind {
                    NoteKind::Warning => reporter.warning(source, &note.message, note.span),
                    NoteKind::Ignored if verbose => reporter.note(source, &note.message, note.span),
                    NoteKind::Ignored => match ignored.iter_mut().find(|(reason, _)| *reason == note.message)
                    {
                        Some((_, count)) => *count += 1,
                        None => ignored.push((note.message, 1)),
                    },
                }
            }
        }
    }
    if !ignored.is_empty() && !quiet {
        let total: usize = ignored.iter().map(|(_, count)| count).sum();
        let mut message = format!("ignored {total} statement{} (-v lists them):", plural(total));
        for (reason, count) in &ignored {
            message.push_str(&format!("\n  {count:>4}  {reason}"));
        }
        reporter.message("note", &message);
    }
    if !functions_valid(&catalog, &parsed, reporter) {
        return None;
    }
    Some(catalog)
}

/// Whether the PL/pgSQL functions and `do` blocks of the pending
/// migrations can work; reports those that cannot. Each is checked with the
/// schema as it is once its migration has run.
fn pending_functions_valid(all: &[Migration], pending: &[&Migration], reporter: &mut Reporter) -> bool {
    let mut catalog = Catalog::new();
    let mut valid = true;
    for migration in all {
        let Ok(statements) = pgc::parse(&migration.source.text) else { return false };
        for statement in &statements {
            let _ = catalog.apply(statement);
        }
        if pending.iter().any(|p| std::ptr::eq(*p, migration)) {
            valid &= functions_valid(&catalog, &[(&migration.source, statements)], reporter);
        }
    }
    valid
}

use pgc::plpgsql::Severity;

/// Reports PL/pgSQL functions that cannot work: what PostgreSQL would
/// reject when it creates them, which migrations do not let it check (`set
/// check_function_bodies = false`), and what fails every time it runs, such
/// as a field of `new` that the table does not have. Returns whether there
/// was none. What may fail, such as a table that does not exist, is for
/// `pgc lint`: the function may make it.
fn functions_valid(
    catalog: &Catalog,
    parsed: &[(&Source, Vec<pgc::ast::Statement>)],
    reporter: &mut Reporter,
) -> bool {
    let mut valid = true;
    for (source, statements) in parsed {
        for statement in statements {
            for finding in pgc::plpgsql::check_in_file(catalog, &source.text, statement) {
                // What fails every time it runs is an error too, unless its
                // line says `-- noqa: plpgsql`; what PostgreSQL rejects is
                // one whatever the line says.
                let error = match finding.severity {
                    Severity::Rejected => true,
                    Severity::Fails => !pgc::lint::noqa(&source.text, finding.span, "plpgsql"),
                    Severity::May => false,
                };
                if error {
                    reporter.error_at(source, &finding.message, finding.span);
                    valid = false;
                }
            }
        }
    }
    valid
}

/// The schema the schema files describe, for generating code: statements
/// the model leaves out are not counted.
pub fn schema_catalog(config: &Config, verbose: bool, reporter: &mut Reporter) -> Option<Catalog> {
    desired_with(config, verbose, !verbose, reporter).map(|(catalog, _)| catalog)
}

fn desired(config: &Config, verbose: bool, reporter: &mut Reporter) -> Option<(Catalog, usize)> {
    desired_with(config, verbose, false, reporter)
}

fn desired_with(
    config: &Config,
    verbose: bool,
    quiet: bool,
    reporter: &mut Reporter,
) -> Option<(Catalog, usize)> {
    if !config.schema.exists() {
        reporter.error(&format!(
            "no schema: {} does not exist\n  \
             Put the SQL that creates your schema there, or point to it with --schema, \
             PGC_SCHEMA or [schema] path in pgc.toml. `pgc init` sets up a project.",
            config.schema.display()
        ));
        return None;
    }
    let sources =
        input::read_paths(std::slice::from_ref(&config.schema)).map_err(|e| reporter.io_error(&e)).ok()?;
    if sources.is_empty() {
        reporter.error(&format!("no .sql files in {}", config.schema.display()));
        return None;
    }
    let catalog = load(&sources, verbose, quiet, reporter)?;
    Some((catalog, sources.len()))
}

fn list_migrations(config: &Config, reporter: &mut Reporter) -> Option<Vec<Migration>> {
    migrations::list(&config.migrations).map_err(|e| reporter.error(&e)).ok()
}

/// The schema the migrations make, run one after the other.
fn replay<'a>(
    migrations: impl IntoIterator<Item = &'a Migration>,
    reporter: &mut Reporter,
) -> Option<Catalog> {
    let sources: Vec<&Source> = migrations.into_iter().map(|m| &m.source).collect();
    let mut catalog = Catalog::new();
    for source in sources {
        let statements =
            pgc::parse(&source.text).map_err(|error| reporter.parse_error(source, &error)).ok()?;
        if let Err((message, span)) = migrations::mode(&source.text) {
            reporter.error_at(source, &message, span);
            return None;
        }
        for statement in &statements {
            if let Err(error) = catalog.apply(statement) {
                reporter.schema_error(source, &error);
                return None;
            }
        }
    }
    Some(catalog)
}

/// What the migrations are missing to make the schema.
struct Plan {
    migrations: Vec<Migration>,
    /// The schema the migrations make.
    current: Catalog,
    changes: Changes,
    schema_files: usize,
}

fn plan(config: &Config, verbose: bool, reporter: &mut Reporter) -> Option<Plan> {
    let (target, schema_files) = desired(config, verbose, reporter)?;
    let migrations = list_migrations(config, reporter)?;
    let current = replay(&migrations, reporter)?;
    let changes = current.diff(&target);
    Some(Plan { migrations, current, changes, schema_files })
}

fn show_warnings(changes: &Changes, reporter: &mut Reporter) {
    for warning in &changes.warnings {
        reporter.warn(warning);
    }
}

// --------------------------------------------------------------- commands

pub fn show(
    config: &Config,
    paths: &[PathBuf],
    sql: bool,
    verbose: bool,
    reporter: &mut Reporter,
) -> Option<String> {
    let catalog = if paths.is_empty() {
        desired(config, verbose, reporter)?.0
    } else {
        let sources = input::read_paths(paths).map_err(|e| reporter.io_error(&e)).ok()?;
        if sources.is_empty() {
            reporter.error("no .sql files found");
            return None;
        }
        load(&sources, verbose, false, reporter)?
    };
    Some(if sql { catalog.to_sql() } else { summary::summary(&catalog) })
}

pub fn diff(config: &Config, verbose: bool, reporter: &mut Reporter) -> Option<String> {
    let plan = plan(config, verbose, reporter)?;
    show_warnings(&plan.changes, reporter);
    let sql = if plan.changes.statements.is_empty() {
        String::new()
    } else {
        with_lock_notes(config, &plan.current, &plan.changes)
    };
    let notes: Vec<serde_json::Value> =
        pgc::schema::locks::lock_notes(&plan.current, &plan.changes.statements)
            .into_iter()
            .map(|(index, note)| serde_json::json!({ "statement": index + 1, "note": note }))
            .collect();
    reporter.set("statements", statement_count(&plan.changes));
    reporter.set("sql", &sql);
    reporter.set("lock_notes", notes);
    if plan.changes.statements.is_empty() {
        reporter.info(&format!(
            "no changes: {} makes the schema in {}",
            describe_migrations(config, &plan.migrations),
            config.schema.display()
        ));
        return Some(String::new());
    }
    Some(sql)
}

/// The SQL of changes, formatted as `pgc fmt` would.
fn styled(config: &Config, changes: &Changes) -> String {
    styled_sql(config, changes.to_sql())
}

/// SQL in the project's style, if formatting keeps its statements.
fn styled_sql(config: &Config, sql: String) -> String {
    match pgc::format::format(&sql, &config.format) {
        // Only if it is sure to be the same statements.
        Ok(out)
            if pgc::parse(&out).is_ok_and(|after| {
                pgc::parse(&sql).is_ok_and(|before| pgc::to_sql(&before) == pgc::to_sql(&after))
            }) =>
        {
            out
        }
        _ => sql,
    }
}

fn describe_migrations(config: &Config, migrations: &[Migration]) -> String {
    match migrations.len() {
        0 => format!("{} (no migrations yet)", config.migrations.display()),
        n if migrations[0].baseline => {
            format!("{} ({n} migration{}, from a baseline)", config.migrations.display(), plural(n))
        }
        n => format!("{} ({n} migration{})", config.migrations.display(), plural(n)),
    }
}

/// The SQL of changes to `before`, with a note above each statement that
/// locks a table of it for longer than a moment.
fn with_lock_notes(config: &Config, before: &Catalog, changes: &Changes) -> String {
    let notes = pgc::schema::locks::lock_notes(before, &changes.statements);
    if notes.is_empty() {
        return styled(config, changes);
    }
    let mut sql = String::new();
    for (index, statement) in changes.statements.iter().enumerate() {
        if let Some((_, note)) = notes.iter().find(|(i, _)| *i == index) {
            // A blank line sets the note and its statement apart.
            if index > 0 {
                sql.push('\n');
            }
            sql.push_str(&comment_lines("note: ", note, config.format.width));
        }
        sql.push_str(pgc::to_sql(std::slice::from_ref(statement)).trim_end());
        sql.push('\n');
    }
    styled_sql(config, sql)
}

/// `text` as `--` lines within `width`, the first starting with `label`.
fn comment_lines(label: &str, text: &str, width: usize) -> String {
    let indent = " ".repeat(label.len());
    let mut out = String::new();
    let mut line = format!("-- {label}");
    for word in text.split_whitespace() {
        if line.len() + 1 + word.len() > width && line.len() > 3 + label.len() {
            out.push_str(&line);
            out.push('\n');
            line = format!("-- {indent}");
        } else if !line.ends_with(' ') {
            line.push(' ');
        }
        line.push_str(word);
    }
    out.push_str(&line);
    out.push('\n');
    out
}

/// A migration file's text: a header, the warnings as comments, the SQL,
/// with notes on locks if `before` is given.
fn migration_text(
    config: &Config,
    header: &str,
    changes: &Changes,
    review: bool,
    before: Option<&Catalog>,
) -> String {
    let mut text = String::new();
    if review && !changes.warnings.is_empty() {
        text.push_str(&format!(
            "{} Delete this line once the warnings below are read and dealt with: until then, nothing applies this migration.\n",
            migrations::REVIEW
        ));
    }
    text.push_str(&format!("{header}\n"));
    for warning in &changes.warnings {
        for (i, line) in warning.lines().enumerate() {
            text.push_str(if i == 0 { "-- warning: " } else { "--          " });
            text.push_str(line);
            text.push('\n');
        }
    }
    text.push('\n');
    match before {
        Some(before) => text.push_str(&with_lock_notes(config, before, changes)),
        None => text.push_str(&styled(config, changes)),
    }
    text
}

/// The migration that undoes `changes`, made in the model: apply them, then
/// diff back. Comes with a warning if the model cannot get back exactly.
fn undo(current: &Catalog, changes: &Changes) -> Changes {
    let mut after = current.clone();
    for statement in &changes.statements {
        let _ = after.apply(statement);
    }
    let mut down = after.diff(current);
    let mut reverted = after.clone();
    for statement in &down.statements {
        let _ = reverted.apply(statement);
    }
    if !reverted.diff(current).statements.is_empty() {
        down.warnings.push("pgc could not work out all of this undo: check it against the up file".into());
    }
    down
}

/// Writes the changes to a new migration, its up and down files, and returns
/// the path of the up file.
/// The version of a new migration: the UTC time, or after every migration
/// there is: two in the same second, as from a script, or one whose version
/// is ahead of the clock.
fn next_version(config: &Config) -> String {
    let mut version = migrations::new_version();
    let existing = migrations::list(&config.migrations).unwrap_or_default();
    if let Some(latest) = existing.iter().map(|m| &m.version).max_by(|a, b| migrations::version_order(a, b))
        && migrations::version_order(latest, &version) != std::cmp::Ordering::Less
        && let Ok(number) = latest.parse::<u64>()
    {
        version = (number + 1).to_string();
    }
    version
}

fn write_migration(
    config: &Config,
    name: Option<&str>,
    current: &Catalog,
    changes: &Changes,
    reporter: &mut Reporter,
) -> Option<PathBuf> {
    let name = match name {
        Some(name) => migrations::slug(name),
        None => name_for(&changes.statements),
    };
    let name = if name.is_empty() { "schema".to_string() } else { name };
    std::fs::create_dir_all(&config.migrations)
        .map_err(|e| reporter.error(&format!("{}: {e}", config.migrations.display())))
        .ok()?;
    let version = next_version(config);
    let up = config.migrations.join(format!("{version}_{name}.up.sql"));
    let down = config.migrations.join(format!("{version}_{name}.down.sql"));
    let up_text = migration_text(
        config,
        "-- Generated by `pgc schema gen`. Edit it as needed before it is applied.",
        changes,
        true,
        Some(current),
    );
    let down_text = migration_text(
        config,
        "-- Undoes the up file, for `pgc schema down`. Generated by `pgc schema gen`; edit it as needed.",
        &undo(current, changes),
        false,
        None,
    );
    for (path, text) in [(&up, up_text), (&down, down_text)] {
        std::fs::write(path, text).map_err(|e| reporter.error(&format!("{}: {e}", path.display()))).ok()?;
    }
    Some(up)
}

pub fn generate(
    config: &Config,
    name: Option<&str>,
    verbose: bool,
    reporter: &mut Reporter,
) -> Option<String> {
    let plan = plan(config, verbose, reporter)?;
    show_warnings(&plan.changes, reporter);
    reporter.set("statements", statement_count(&plan.changes));
    reporter.set("file", None::<String>);
    if plan.changes.statements.is_empty() {
        reporter.info(&format!(
            "nothing to generate: {} already makes the schema",
            describe_migrations(config, &plan.migrations)
        ));
        return Some(String::new());
    }
    let path = write_migration(config, name, &plan.current, &plan.changes, reporter)?;
    reporter.set("file", path.display().to_string());
    let count = statement_count(&plan.changes);
    let review = if plan.changes.warnings.is_empty() {
        "Review it"
    } else {
        "Read the warnings above, deal with them in the file, delete its `-- pgc:review` line"
    };
    reporter.info(&format!(
        "created {} ({count} statement{}). {review}, then run `pgc schema apply`.",
        path.display(),
        plural(count)
    ));
    Some(format!("{}\n", path.display()))
}

const NEW_UP: &str = "\
-- Written by `pgc schema new`, for a change to data: filling a new column, fixing rows
-- before a constraint, or rows of a lookup table. The schema files do not describe data.
-- A change to the schema belongs in the schema files: `pgc schema gen` writes its migration.
-- The file runs in a transaction. `pgc schema apply` checks its `do` blocks as PL/pgSQL.

";

const NEW_DOWN: &str = "\
-- Undoes the up file, for `pgc schema down`. If the change to data cannot be undone,
-- leave this as it is: `pgc schema down` then runs nothing for it.
";

/// Writes an empty migration, for changes to data.
pub fn new_migration(config: &Config, name: &str, verbose: bool, reporter: &mut Reporter) -> Option<String> {
    let plan = plan(config, verbose, reporter)?;
    reporter.set("file", None::<String>);
    let count = statement_count(&plan.changes);
    if count > 0 {
        reporter.error(&format!(
            "the schema in {} has {count} change{} that no migration makes: run `pgc schema gen` first, so \
             that this migration comes after {} and sees the schema {} make{}",
            config.schema.display(),
            plural(count),
            if count == 1 { "it" } else { "them" },
            if count == 1 { "it" } else { "they" },
            if count == 1 { "s" } else { "" },
        ));
        return None;
    }
    let name = migrations::slug(name);
    if name.is_empty() {
        reporter.error("the name has no letters or digits: give one such as backfill_emails");
        return None;
    }
    std::fs::create_dir_all(&config.migrations)
        .map_err(|e| reporter.error(&format!("{}: {e}", config.migrations.display())))
        .ok()?;
    let version = next_version(config);
    let up = config.migrations.join(format!("{version}_{name}.up.sql"));
    let down = config.migrations.join(format!("{version}_{name}.down.sql"));
    for (path, text) in [(&up, NEW_UP), (&down, NEW_DOWN)] {
        std::fs::write(path, text).map_err(|e| reporter.error(&format!("{}: {e}", path.display()))).ok()?;
    }
    reporter.set("file", up.display().to_string());
    reporter.info(&format!(
        "created {}: write the change to data in it, then run `pgc schema apply`",
        up.display()
    ));
    Some(format!("{}\n", up.display()))
}

/// Checks, in the model, that each down file undoes its up file.
fn check_downs(config: &Config, migrations: &[Migration], reporter: &mut Reporter) -> bool {
    let mut before = Catalog::new();
    let mut ok = true;
    for migration in migrations {
        let mut after = before.clone();
        for statement in pgc::parse(&migration.source.text).unwrap_or_default() {
            let _ = after.apply(&statement);
        }
        if let Some(down) = &migration.down {
            let statements = match pgc::parse(&down.source.text) {
                Ok(statements) => statements,
                Err(error) => {
                    reporter.parse_error(&down.source, &error);
                    ok = false;
                    before = after;
                    continue;
                }
            };
            if let Err((message, span)) = migrations::mode(&down.source.text) {
                reporter.error_at(&down.source, &message, span);
                ok = false;
            }
            let mut reverted = after.clone();
            for statement in &statements {
                if let Err(error) = reverted.apply(statement) {
                    reporter.schema_error(&down.source, &error);
                    ok = false;
                }
            }
            let rest = reverted.diff(&before);
            if !rest.statements.is_empty() {
                reporter.error(&format!(
                    "{} does not undo {}; after both, this is still to do:\n{}",
                    down.path.display(),
                    migration.path.display(),
                    styled(config, &rest).trim_end()
                ));
                ok = false;
            }
        }
        before = after;
    }
    ok
}

pub fn check(config: &Config, verbose: bool, reporter: &mut Reporter) -> Option<String> {
    let plan = plan(config, verbose, reporter)?;
    if !check_downs(config, &plan.migrations, reporter) {
        return None;
    }
    for migration in plan.migrations.iter().filter(|m| m.review) {
        reporter.in_file(
            "error",
            &migration.path.display().to_string(),
            "waits for a review: read its warnings, deal with them, and delete its `-- pgc:review` line",
        );
    }
    if reporter.failed() {
        return None;
    }
    if plan.changes.statements.is_empty() {
        for warning in &plan.changes.warnings {
            reporter.error(&format!("the migrations cannot make the schema: {warning}"));
        }
        if !plan.changes.warnings.is_empty() {
            return None;
        }
        reporter.info(&format!(
            "ok: {} makes the schema in {} ({} file{})",
            describe_migrations(config, &plan.migrations),
            config.schema.display(),
            plan.schema_files,
            plural(plan.schema_files)
        ));
        return Some(String::new());
    }
    reporter.error(&format!(
        "the schema in {} has changes that no migration makes; `pgc schema gen` writes one. The changes:",
        config.schema.display()
    ));
    show_warnings(&plan.changes, reporter);
    let sql = styled(config, &plan.changes);
    reporter.set("sql", &sql);
    Some(sql)
}

/// The migrations the database has run, checked against the files.
struct DatabaseState {
    client: postgres::Client,
    pending: Vec<usize>,
    applied: usize,
    /// Migrations changed after the database ran them.
    edited: Vec<usize>,
}

/// Connects, and works out which migrations the database has run. Stops if
/// a migration it ran was edited or removed since, unless `lenient`, which
/// reports those and goes on, for `status`.
fn database_state(
    config: &Config,
    migrations: &[Migration],
    reporter: &mut Reporter,
) -> Option<DatabaseState> {
    database_state_with(config, migrations, false, reporter)
}

fn database_state_with(
    config: &Config,
    migrations: &[Migration],
    lenient: bool,
    reporter: &mut Reporter,
) -> Option<DatabaseState> {
    let Some(url) = &config.database_url else {
        reporter.error(
            "no database to connect to: give one with --db, PGC_DATABASE_URL, DATABASE_URL \
             or [database] url in pgc.toml",
        );
        return None;
    };
    let mut client = migrations::connect(url).map_err(|e| reporter.error(&e)).ok()?;
    let applied = migrations::applied(&mut client).map_err(|e| reporter.error(&e)).ok()?;
    // A baseline stands for every migration up to its version: a database
    // has run either it, or those migrations.
    let baseline = migrations.first().filter(|m| m.baseline);
    let covered = |version: &str| {
        baseline
            .is_some_and(|b| migrations::version_order(version, &b.version) != std::cmp::Ordering::Greater)
    };
    let mut problems: Vec<String> = Vec::new();
    let mut edited: Vec<usize> = Vec::new();
    for done in &applied {
        if let Some(baseline) = baseline
            && covered(&done.version)
        {
            if done.version == baseline.version
                && done.name == baseline.name
                && done.checksum != baseline.checksum()
            {
                edited.push(0);
                problems.push(format!(
                    "{} was changed after the database ran it. Put it back as it was, \
                     and make the change in a new migration.",
                    baseline.path.display()
                ));
            }
            continue;
        }
        match migrations.iter().find(|m| m.version == done.version) {
            None => {
                problems.push(format!(
                    "the database has run migration {}_{}, which is not in {}",
                    done.version,
                    done.name,
                    config.migrations.display()
                ));
            }
            Some(file) if file.checksum() != done.checksum => {
                edited.extend(migrations.iter().position(|m| m.version == file.version));
                problems.push(format!(
                    "{} was changed after the database ran it. Put it back as it was, \
                     and make the change in a new migration.",
                    file.path.display()
                ));
            }
            Some(_) => {}
        }
    }
    if let Some(baseline) = baseline
        && !applied.iter().any(|a| a.version == baseline.version)
        && let Some(last) = applied.iter().rfind(|a| covered(&a.version))
    {
        problems.push(format!(
            "{} stands for every migration up to {}, but the database has only run those up to {}_{}. \
             Run the rest with the migration files from before the squash, which version control has, \
             then use the baseline.",
            baseline.path.display(),
            baseline.version,
            last.version,
            last.name
        ));
    }
    for problem in &problems {
        reporter.error(problem);
    }
    if !problems.is_empty() && !lenient {
        return None;
    }
    let pending: Vec<usize> = (0..migrations.len())
        .filter(|&i| !applied.iter().any(|a| a.version == migrations[i].version))
        .collect();
    let applied = migrations.len() - pending.len();
    Some(DatabaseState { client, pending, applied, edited })
}

/// What `pgc schema apply` should do.
pub struct ApplyOptions<'a> {
    pub name: Option<&'a str>,
    pub dry_run: bool,
    /// With `dry_run`, print the SQL rather than the names.
    pub sql: bool,
    /// Generate a migration for changes that no migration makes.
    pub generate: bool,
    pub verbose: bool,
}

pub fn apply(config: &Config, options: &ApplyOptions, reporter: &mut Reporter) -> Option<String> {
    let ApplyOptions { name, dry_run, sql, generate, verbose } = *options;
    let plan = plan(config, verbose, reporter)?;
    let mut output = String::new();
    let mut migrations = plan.migrations;
    let url = config.database_url.as_deref().unwrap_or_default();
    // Everything that can stop apply is checked before it writes a migration:
    // a database that drifted, roles that the server does not have, indexes
    // a failed `concurrently` left, and functions that cannot work.
    let mut checked = None;
    if !dry_run && (generate || plan.changes.statements.is_empty()) {
        let mut state = database_state(config, &migrations, reporter)?;
        let invalid = migrations::invalid_indexes(&mut state.client).map_err(|e| reporter.error(&e)).ok()?;
        if !invalid.is_empty() {
            reporter.error(&format!(
                "stopped: nothing was applied, as {}",
                migrations::invalid_message(&invalid)
            ));
            return None;
        }
        let pending: Vec<&Migration> = state.pending.iter().map(|&i| &migrations[i]).collect();
        if !pending_functions_valid(&migrations, &pending, reporter) {
            reporter.error("stopped: nothing was applied, as a migration has a function that cannot work");
            return None;
        }
        let mut statements: Vec<_> = state
            .pending
            .iter()
            .flat_map(|&i| pgc::parse(&migrations[i].source.text).unwrap_or_default())
            .collect();
        statements.extend(plan.changes.statements.iter().cloned());
        check_roles(&mut state.client, &statements, reporter)?;
        refuse_drift(url, &migrations, &mut state, reporter)?;
        checked = Some(state);
    }
    if !plan.changes.statements.is_empty() {
        show_warnings(&plan.changes, reporter);
        if !generate {
            let count = statement_count(&plan.changes);
            reporter.error(&format!(
                "stopped: the schema in {} has {count} change{} that no migration makes, and apply does \
                 not generate one {}. Generate it with `pgc schema gen`, review it and commit it.",
                config.schema.display(),
                plural(count),
                if std::env::var_os("CI").is_some() { "when CI is set" } else { "with --no-generate" }
            ));
            return None;
        }
        if dry_run && sql {
            output.push_str("-- A new migration, which `pgc schema apply` would generate:\n");
            output.push_str(&styled(config, &plan.changes));
            output.push('\n');
        } else if dry_run {
            let count = statement_count(&plan.changes);
            output.push_str(&format!("new migration ({count} statement{}), to generate\n", plural(count)));
        } else {
            let path = write_migration(config, name, &plan.current, &plan.changes, reporter)?;
            if !plan.changes.warnings.is_empty() {
                reporter.error(&format!(
                    "stopped: generated {}, which needs a review for the warnings above. \
                     Edit it as needed, delete its `-- pgc:review` line, then run `pgc schema apply` again.",
                    path.display()
                ));
                return None;
            }
            reporter.info(&format!("generated {}", path.display()));
            migrations = list_migrations(config, reporter)?;
        }
    } else if !plan.changes.warnings.is_empty() {
        show_warnings(&plan.changes, reporter);
    }

    // With a new migration, the database's state is read again, to include it.
    let mut state = match checked {
        Some(state) if plan.changes.statements.is_empty() => state,
        _ => database_state(config, &migrations, reporter)?,
    };
    if state.pending.is_empty() {
        if output.is_empty() {
            reporter.info(&format!(
                "the database is up to date ({} migration{})",
                state.applied,
                plural(state.applied)
            ));
        }
        return Some(output);
    }
    let waiting: Vec<String> = state
        .pending
        .iter()
        .filter(|&&i| migrations[i].review)
        .map(|&i| migrations[i].path.display().to_string())
        .collect();
    if !waiting.is_empty() && !dry_run {
        for path in &waiting {
            reporter.in_file(
                "error",
                path,
                "waits for a review: read its warnings, deal with them, and delete its `-- pgc:review` line",
            );
        }
        reporter.error(&format!(
            "stopped: nothing was applied, as {} for a review",
            if waiting.len() == 1 { "a migration waits" } else { "migrations wait" },
        ));
        return None;
    }
    // Function bodies that PostgreSQL would reject: migrations turn its
    // check off. Only migrations still to run are checked, as applied ones
    // cannot change. Checked again for --dry-run, and for a new migration.
    let pending: Vec<&Migration> = state.pending.iter().map(|&i| &migrations[i]).collect();
    if !pending_functions_valid(&migrations, &pending, reporter) {
        reporter.error("stopped: nothing was applied, as a migration has a function that cannot work");
        return None;
    }
    if dry_run {
        for &i in &state.pending {
            let migration = &migrations[i];
            if sql {
                output.push_str(&format!(
                    "-- {}\n{}\n\n",
                    migration.path.display(),
                    migration.source.text.trim_end()
                ));
            } else {
                let mark = if migration.review { "  (waits for a review: -- pgc:review)" } else { "" };
                output.push_str(&format!("{}{mark}\n", migration.path.display()));
            }
        }
        reporter.info(&format!(
            "{} migration{} to apply; nothing was changed (--dry-run)",
            state.pending.len(),
            plural(state.pending.len())
        ));
        return Some(output);
    }
    for &i in &state.pending {
        let migration = &migrations[i];
        let started = std::time::Instant::now();
        if let Err((message, offset)) = migrations::run(&mut state.client, migration) {
            match offset {
                Some(offset) => {
                    let span = pgc::ast::Span { start: offset, end: offset };
                    reporter.error_at(&migration.source, &message, span);
                }
                None => reporter.error(&format!("{}: {message}", migration.path.display())),
            }
            reporter.info(&format!(
                "{} {}; the migrations before it stay applied.",
                migration.id(),
                match migrations::mode(&migration.source.text) {
                    Ok(migrations::Mode::Statements(_)) => "is not recorded as run",
                    _ => "was rolled back",
                }
            ));
            record_snapshot(url, &mut state.client, reporter);
            return None;
        }
        reporter.info(&format!("applied {} ({} ms)", migration.id(), started.elapsed().as_millis()));
    }
    record_snapshot(url, &mut state.client, reporter);
    let total = state.applied + state.pending.len();
    reporter.info(&format!("the database is up to date ({total} migration{})", plural(total)));
    Some(output)
}

/// The schema a database has, and the one it should have: as pgc recorded
/// it after the last `apply` or `down`, or else as its applied migrations
/// make it.
struct Drift {
    expected: Catalog,
    live: Catalog,
    /// Compared with a snapshot: both are pg_dump's, so equal schemas compare
    /// equal. Without one, PostgreSQL's rewriting of expressions can show as
    /// changes.
    exact: bool,
}

impl Drift {
    /// What was changed outside the migrations.
    fn changes(&self) -> Changes {
        self.expected.diff(&self.live)
    }
}

fn find_drift(
    url: &str,
    migrations: &[Migration],
    state: &mut DatabaseState,
    reporter: &mut Reporter,
) -> Option<Drift> {
    let dump = live::dump(url, reporter)?;
    let snapshot =
        migrations::snapshot(&mut state.client, "migrations").map_err(|e| reporter.error(&e)).ok()?;
    let live = live::model(&dump, reporter)?;
    match snapshot {
        Some(snapshot) if snapshot.dump == dump.text => {
            Some(Drift { expected: live.clone(), live, exact: true })
        }
        Some(snapshot) => {
            let source = Source { name: "<the schema pgc recorded>".into(), text: snapshot.dump };
            let expected = live::model(&source, reporter)?;
            Some(Drift { expected, live, exact: true })
        }
        None => {
            let applied =
                migrations.iter().enumerate().filter(|(i, _)| !state.pending.contains(i)).map(|(_, m)| m);
            let expected = replay(applied, reporter)?;
            Some(Drift { expected, live, exact: false })
        }
    }
}

/// Stops before anything runs if statements name roles that the server does
/// not have: pgc does not create roles, which belong to the server.
fn check_roles(
    client: &mut postgres::Client,
    statements: &[pgc::ast::Statement],
    reporter: &mut Reporter,
) -> Option<()> {
    let roles = migrations::named_roles(statements);
    let missing = migrations::missing_roles(client, &roles).map_err(|e| reporter.error(&e)).ok()?;
    if missing.is_empty() {
        return Some(());
    }
    let ident = |name: &str| pgc::ast::Ident { name: name.to_string(), span: Default::default() }.to_string();
    let creates: Vec<String> =
        missing.iter().map(|role| format!("  create role {} nologin;", ident(role))).collect();
    reporter.error(&format!(
        "stopped: nothing was changed, as the schema grants to {} that the server does not have: {}.\n  \
         Roles belong to the server, not to the schema, so pgc does not create them. Create them with your \
         infrastructure tooling, or for development:\n{}",
        if missing.len() == 1 { "a role" } else { "roles" },
        missing.join(", "),
        creates.join("\n")
    ));
    None
}

/// Records the database's schema, after `apply` or `down` changed it.
fn record_snapshot(url: &str, client: &mut postgres::Client, reporter: &mut Reporter) {
    if !live::available() {
        reporter.info("pg_dump was not found, so pgc did not record the schema, and cannot check for drift");
        return;
    }
    let Some(dump) = live::dump(url, reporter) else { return };
    let snapshot = migrations::Snapshot { dump: dump.text, schema: None };
    if let Err(error) = migrations::save_snapshot(client, "migrations", &snapshot) {
        reporter.error(&format!("could not record the schema: {error}"));
    }
}

/// Before `apply` or `down` change the database: stops if it was changed
/// outside its migrations since pgc recorded it.
fn refuse_drift(
    url: &str,
    migrations: &[Migration],
    state: &mut DatabaseState,
    reporter: &mut Reporter,
) -> Option<()> {
    if !live::available() {
        return Some(());
    }
    let has_snapshot =
        migrations::snapshot(&mut state.client, "migrations").map_err(|e| reporter.error(&e)).ok()?;
    if has_snapshot.is_none() {
        return Some(());
    }
    let drift = find_drift(url, migrations, state, reporter)?;
    let count = statement_count(&drift.changes());
    if count > 0 {
        reporter.error(&format!(
            "stopped: the database has {count} change{} made outside its migrations since pgc recorded it. \
             `pgc schema drift` shows them; undo them, or keep them with `pgc schema drift --accept`.",
            plural(count)
        ));
        return None;
    }
    Some(())
}

fn statement_count(changes: &Changes) -> usize {
    changes.statements.iter().filter(|s| !matches!(s.kind, StatementKind::Set(_))).count()
}

fn database_url<'a>(config: &'a Config, reporter: &mut Reporter) -> Option<&'a str> {
    let url = config.database_url.as_deref();
    if url.is_none() {
        reporter.error(
            "no database to connect to: give one with --db, PGC_DATABASE_URL, DATABASE_URL \
             or [database] url in pgc.toml",
        );
    }
    url
}

/// What `pgc schema drift` should do.
pub struct DriftOptions {
    pub revert: bool,
    pub accept: bool,
}

pub fn drift(config: &Config, options: &DriftOptions, reporter: &mut Reporter) -> Option<String> {
    let url = database_url(config, reporter)?;
    let migrations = list_migrations(config, reporter)?;
    let mut state = database_state(config, &migrations, reporter)?;
    if options.accept {
        let dump = live::dump(url, reporter)?;
        let snapshot = migrations::Snapshot { dump: dump.text, schema: None };
        migrations::save_snapshot(&mut state.client, "migrations", &snapshot)
            .map_err(|e| reporter.error(&e))
            .ok()?;
        reporter.info("recorded the database's schema as it is: drift is now counted from here");
        return Some(String::new());
    }
    let invalid = migrations::invalid_indexes(&mut state.client).map_err(|e| reporter.error(&e)).ok()?;
    reporter.set("invalid_indexes", &invalid);
    if !invalid.is_empty() {
        reporter.error(&migrations::invalid_message(&invalid));
    }
    let drift = find_drift(url, &migrations, &mut state, reporter)?;
    let changes = drift.changes();
    let count = statement_count(&changes);
    reporter.set("changes", count);
    reporter.set("exact", drift.exact);
    let compared = if drift.exact {
        "the schema pgc recorded when it last changed it"
    } else {
        "the schema its applied migrations make (pgc has no record of it yet)"
    };
    if count == 0 {
        if invalid.is_empty() {
            reporter.info(&format!("no drift: the database matches {compared}"));
        }
        return Some(String::new());
    }
    let mut message = format!("the database has {count} change{} compared with {compared}.", plural(count));
    if !drift.exact {
        message.push_str(
            "\n  Without a record, PostgreSQL's own rewriting of expressions, such as casts it adds to \
             defaults, can show as changes too. Once you have checked them, \
             `pgc schema drift --accept` records the database as it is.",
        );
    }
    if options.revert {
        message.push_str("\n  The SQL that undoes them follows: review it, and run it by hand.");
        reporter.error(&message);
        let undo = drift.live.diff(&drift.expected);
        show_warnings(&undo, reporter);
        let sql = styled(config, &undo);
        reporter.set("sql", &sql);
        return Some(sql);
    }
    message.push_str(
        "\n  The SQL of the changes follows. To keep them: add them to the schema files, generate a \
         migration, and make it not fail on this database; or, if they are wanted only here, \
         `pgc schema drift --accept`. To undo them, `pgc schema drift --revert` prints the SQL.",
    );
    reporter.error(&message);
    let sql = styled(config, &changes);
    reporter.set("sql", &sql);
    Some(sql)
}

/// What `pgc schema dev` should do.
pub struct DevOptions {
    pub dry_run: bool,
    pub force: bool,
    pub verbose: bool,
}

pub fn dev(config: &Config, options: &DevOptions, reporter: &mut Reporter) -> Option<String> {
    let url = database_url(config, reporter)?;
    let (target, _) = desired(config, options.verbose, reporter)?;
    let (mut client, created) = migrations::connect_or_create(url).map_err(|e| reporter.error(&e)).ok()?;
    if created {
        reporter.info(&format!("created the database {}, which did not exist", migrations::redact(url)));
    }
    let applied = migrations::applied(&mut client).map_err(|e| reporter.error(&e)).ok()?;
    if !applied.is_empty() {
        reporter.error(&format!(
            "the database at {} is managed by migrations ({} applied), so `pgc schema dev` leaves it alone. \
             Use a database of its own for development, such as app_dev: `pgc schema dev` creates it.",
            migrations::redact(url),
            applied.len()
        ));
        return None;
    }
    // What the database has: the schema dev ran last, if nothing changed
    // it since, which compares exactly with the files; else its live schema.
    let dump = live::dump(url, reporter)?;
    let snapshot = migrations::snapshot(&mut client, "dev").map_err(|e| reporter.error(&e)).ok()?;
    let current = match snapshot {
        Some(migrations::Snapshot { dump: recorded, schema: Some(schema) }) if recorded == dump.text => {
            live::model(
                &Source { name: "<the schema pgc schema dev ran last>".into(), text: schema },
                reporter,
            )?
        }
        _ => live::model(&dump, reporter)?,
    };
    let changes = current.diff(&target);
    let record = |client: &mut postgres::Client, reporter: &mut Reporter| {
        let Some(dump) = live::dump(url, reporter) else { return };
        let snapshot = migrations::Snapshot { dump: dump.text, schema: Some(target.to_sql()) };
        if let Err(error) = migrations::save_snapshot(client, "dev", &snapshot) {
            reporter.error(&format!("could not record the schema: {error}"));
        }
    };
    if changes.statements.is_empty() {
        record(&mut client, reporter);
        reporter.info(&format!("the database is up to date with {}", config.schema.display()));
        return Some(String::new());
    }
    show_warnings(&changes, reporter);
    let sql = styled(config, &changes);
    if options.dry_run {
        reporter.info("nothing was changed (--dry-run)");
        return Some(sql);
    }
    check_roles(&mut client, &changes.statements, reporter)?;
    if !changes.warnings.is_empty() && !options.force {
        reporter
            .error("stopped: this loses data, as the warnings above say. Run again with --force to go on.");
        return None;
    }
    let started = std::time::Instant::now();
    let result = client.transaction().and_then(|mut transaction| {
        transaction.batch_execute(&sql)?;
        transaction.commit()
    });
    if let Err(error) = result {
        reporter.error(&format!(
            "{}\n  nothing was changed. The SQL it ran (`pgc schema dev --dry-run` prints it):\n{}",
            migrations::error_text(&error),
            sql.trim_end()
        ));
        return None;
    }
    record(&mut client, reporter);
    let count = statement_count(&changes);
    reporter.info(&format!(
        "updated the database to {} ({count} statement{}, {} ms)",
        config.schema.display(),
        plural(count),
        started.elapsed().as_millis()
    ));
    Some(String::new())
}

/// What `pgc schema squash` should do.
pub struct SquashOptions<'a> {
    /// The last migration to squash: its version, or its file name.
    pub through: Option<&'a str>,
    pub dry_run: bool,
}

pub fn squash(config: &Config, options: &SquashOptions, reporter: &mut Reporter) -> Option<String> {
    let migrations = list_migrations(config, reporter)?;
    let last = match options.through {
        None => migrations.len().checked_sub(1),
        Some(through) => {
            let through = through.trim_end_matches(".sql").trim_end_matches(".up");
            migrations.iter().position(|m| m.version == through || m.id() == through)
        }
    };
    let Some(last) = last else {
        match options.through {
            None => reporter.error(&format!("no migrations to squash in {}", config.migrations.display())),
            Some(through) => reporter.error(&format!(
                "no migration {through} in {}: give a version, such as {}",
                config.migrations.display(),
                migrations.last().map_or("20260101120000".into(), |m| m.version.clone())
            )),
        }
        return None;
    };
    let squashed = &migrations[..=last];
    if squashed.len() == 1 && squashed[0].baseline {
        reporter.info(&format!("nothing to squash: {} is the baseline already", squashed[0].path.display()));
        return Some(String::new());
    }
    let through = &migrations[last];

    // The schema they make, and what in them is not part of it.
    let mut catalog = Catalog::new();
    let mut left_out: Vec<(usize, &Source, pgc::ast::Span, String)> = Vec::new();
    for (index, migration) in squashed.iter().enumerate() {
        let source = &migration.source;
        let statements =
            pgc::parse(&source.text).map_err(|error| reporter.parse_error(source, &error)).ok()?;
        for statement in &statements {
            match catalog.apply(statement) {
                Ok(notes) => {
                    for note in notes.into_iter().filter(|n| n.kind == NoteKind::Ignored) {
                        left_out.push((index, source, note.span, note.message));
                    }
                }
                Err(error) => {
                    reporter.schema_error(source, &error);
                    return None;
                }
            }
        }
    }
    // Session settings, such as those pgc writes, are not missed.
    left_out.retain(|(_, _, _, message)| !message.starts_with("session settings"));

    // A database it knows of must have run them all.
    if let Some(url) = &config.database_url {
        let mut client = migrations::connect(url).map_err(|e| reporter.error(&e)).ok()?;
        let applied = migrations::applied(&mut client).map_err(|e| reporter.error(&e)).ok()?;
        if !applied.iter().any(|a| a.version == through.version) {
            reporter.error(&format!(
                "the database at {} has not run {} yet. Squash only migrations that every database has run: \
                 run `pgc schema apply` first, or squash fewer with --through.",
                migrations::redact(url),
                through.id()
            ));
            return None;
        }
    }

    // A baseline being squashed again: count what it stood for, and keep its
    // list of what was left out.
    let (before, mut earlier) = match squashed.first().filter(|m| m.baseline) {
        Some(baseline) => {
            let first = baseline.source.text.lines().next().unwrap_or_default();
            let count = first
                .strip_prefix(migrations::BASELINE)
                .and_then(|rest| rest.split_whitespace().next().and_then(|n| n.parse::<usize>().ok()));
            let list: Vec<&str> = baseline
                .source
                .text
                .lines()
                .skip_while(|line| !line.starts_with("-- Left out:"))
                .filter(|line| line.starts_with("--   "))
                .collect();
            (count.unwrap_or(1).saturating_sub(1), list.join("\n"))
        }
        None => (0, String::new()),
    };
    if !earlier.is_empty() {
        earlier.push('\n');
    }
    let total = before + squashed.len();
    let changes = Catalog::new().diff(&catalog);
    let header = format!(
        "{} {} migration{}, through {}\n\
         -- Made by `pgc schema squash`: the schema that the migrations up to this version\n\
         -- made. Databases that ran them skip it; new databases run it instead of them.",
        migrations::BASELINE,
        total,
        plural(total),
        through.id()
    );
    let mut up_text = migration_text(config, &header, &changes, false, None);
    if !left_out.is_empty() || !earlier.is_empty() {
        let mut list = String::from(
            "\n-- Left out: statements in the squashed migrations that are not part of the schema, such as\n\
             -- data. Add any that a new database needs below.\n",
        );
        for (_, source, span, message) in &left_out {
            let line = source.text[..span.start].matches('\n').count() + 1;
            let text: String =
                source.text[span.start..span.end].split_whitespace().collect::<Vec<_>>().join(" ");
            let short: String = text.chars().take(60).collect();
            let more = if text.chars().count() > 60 { "..." } else { "" };
            list.push_str(&format!("--   {}:{line}: {short}{more} ({message})\n", source.name));
        }
        list.push_str(&earlier);
        up_text.push_str(&list);
    }
    let down_text = migration_text(
        config,
        "-- Undoes the baseline, for `pgc schema down`: drops everything it makes.",
        &undo(&Catalog::new(), &changes),
        false,
        None,
    );

    // The baseline must make exactly the same schema.
    let mut check = Catalog::new();
    for statement in pgc::parse(&up_text).unwrap_or_default() {
        let _ = check.apply(&statement);
    }
    if !check.diff(&catalog).statements.is_empty() {
        reporter.error("the baseline would not make the same schema as the migrations; nothing was changed");
        return None;
    }

    let up = config.migrations.join(format!("{}_baseline.up.sql", through.version));
    let down = config.migrations.join(format!("{}_baseline.down.sql", through.version));
    let mut removed: Vec<&Path> = Vec::new();
    for migration in squashed {
        removed.push(&migration.path);
        if let Some(down) = &migration.down {
            removed.push(&down.path);
        }
    }
    for (_, source, span, message) in &left_out {
        reporter.warning(source, &format!("left out of the baseline: {message}"), *span);
    }
    if options.dry_run {
        let mut output = format!("-- {}\n{up_text}", up.display());
        output.push_str("\n-- Would remove:\n");
        for path in &removed {
            output.push_str(&format!("--   {}\n", path.display()));
        }
        reporter.info(&format!(
            "{} migration{} would become one baseline; nothing was changed (--dry-run)",
            squashed.len(),
            plural(squashed.len())
        ));
        return Some(output);
    }
    for (path, text) in [(&up, &up_text), (&down, &down_text)] {
        std::fs::write(path, text).map_err(|e| reporter.error(&format!("{}: {e}", path.display()))).ok()?;
    }
    for path in removed.iter().filter(|p| **p != up && **p != down) {
        std::fs::remove_file(path).map_err(|e| reporter.error(&format!("{}: {e}", path.display()))).ok()?;
    }
    let checked = match &config.database_url {
        Some(url) => format!("The database at {} has run them all. ", migrations::redact(url)),
        None => String::new(),
    };
    let data = if left_out.is_empty() {
        String::new()
    } else {
        format!(
            " {} statement{} left out, listed at its end: add back what a new database needs.",
            left_out.len(),
            plural(left_out.len())
        )
    };
    reporter.info(&format!(
        "squashed {} migration{} into {}.{data} {checked}Every other database must have run them too: \
         one that ran only some of them cannot use the baseline. Version control keeps the old files.",
        squashed.len(),
        plural(squashed.len()),
        up.display()
    ));
    Some(format!("{}\n", up.display()))
}

/// What `pgc schema down` should do.
pub struct DownOptions {
    pub steps: usize,
    pub dry_run: bool,
    pub discard: bool,
    pub force: bool,
}

pub fn down(config: &Config, options: &DownOptions, reporter: &mut Reporter) -> Option<String> {
    let migrations = list_migrations(config, reporter)?;
    let mut state = database_state(config, &migrations, reporter)?;
    if options.steps == 0 {
        reporter.error("--steps must be at least 1");
        return None;
    }
    let applied: Vec<usize> = (0..migrations.len()).filter(|i| !state.pending.contains(i)).collect();
    if applied.is_empty() {
        reporter.error("the database has run no migrations, so there is nothing to undo");
        return None;
    }
    if options.steps > applied.len() {
        reporter.error(&format!(
            "the database has run {} migration{}, so it cannot undo {}",
            applied.len(),
            plural(applied.len()),
            options.steps
        ));
        return None;
    }
    // Newest first.
    let targets: Vec<usize> = applied.iter().rev().take(options.steps).copied().collect();
    let mut ok = true;
    for &i in &targets {
        if migrations[i].down.is_none() {
            reporter.error(&format!(
                "{} has no down file: write {}_{}.down.sql to undo it",
                migrations[i].path.display(),
                migrations[i].version,
                migrations[i].name
            ));
            ok = false;
        }
    }
    let oldest = *targets.last().expect("at least one step");
    if options.discard && oldest + targets.len() != migrations.len() {
        reporter.error(&format!(
            "--discard deletes the files of the migrations it undoes, so they must be the newest ones, \
             and {} comes after them",
            migrations.last().expect("at least one").id()
        ));
        ok = false;
    }
    if !ok {
        return None;
    }
    let warnings: Vec<(String, String)> = targets
        .iter()
        .flat_map(|&i| {
            let down = migrations[i].down.as_ref().expect("checked above");
            down.warnings().into_iter().map(move |w| (down.path.display().to_string(), w))
        })
        .collect();
    for (path, warning) in &warnings {
        reporter.warn(&format!("{path}: {warning}"));
    }
    if options.dry_run {
        let mut output = String::new();
        for &i in &targets {
            let down = migrations[i].down.as_ref().expect("checked above");
            output.push_str(&format!("-- {}\n{}\n\n", down.path.display(), down.source.text.trim_end()));
        }
        reporter.info(&format!(
            "{} migration{} to undo; nothing was changed (--dry-run)",
            targets.len(),
            plural(targets.len())
        ));
        return Some(output);
    }
    if !warnings.is_empty() && !options.force {
        reporter.error(
            "stopped: undoing this loses data, as the warnings above say. Run again with --force to go on.",
        );
        return None;
    }
    let url = config.database_url.as_deref().unwrap_or_default();
    refuse_drift(url, &migrations, &mut state, reporter)?;
    for &i in &targets {
        let migration = &migrations[i];
        let down = migration.down.as_ref().expect("checked above");
        let started = std::time::Instant::now();
        if let Err((message, offset)) = migrations::revert(&mut state.client, migration, down) {
            match offset {
                Some(offset) => {
                    let span = pgc::ast::Span { start: offset, end: offset };
                    reporter.error_at(&down.source, &message, span);
                }
                None => reporter.error(&format!("{}: {message}", down.path.display())),
            }
            let outcome = match migrations::mode(&down.source.text) {
                Ok(migrations::Mode::Statements(_)) => "did not finish",
                _ => "was rolled back",
            };
            reporter.info(&format!("undoing {} {outcome}; it stays applied.", migration.id()));
            record_snapshot(url, &mut state.client, reporter);
            return None;
        }
        reporter.info(&format!("undid {} ({} ms)", migration.id(), started.elapsed().as_millis()));
        if options.discard {
            for path in [&migration.path, &down.path] {
                if let Err(e) = std::fs::remove_file(path) {
                    reporter.error(&format!("{}: {e}", path.display()));
                }
            }
            reporter.info(&format!("removed {} and its down file", migration.path.display()));
        }
    }
    record_snapshot(url, &mut state.client, reporter);
    let left = applied.len() - targets.len();
    reporter.info(&match left {
        0 => "the database has run no migrations now".to_string(),
        _ => format!(
            "the database is at {} ({left} migration{})",
            migrations[applied[left - 1]].id(),
            plural(left)
        ),
    });
    Some(String::new())
}

pub fn status(config: &Config, verbose: bool, reporter: &mut Reporter) -> Option<String> {
    let plan = plan(config, verbose, reporter)?;
    let mut out = String::new();
    let line = |out: &mut String, label: &str, text: &str| out.push_str(&format!("{label:<11}{text}\n"));
    line(
        &mut out,
        "schema",
        &format!("{} ({} file{})", config.schema.display(), plan.schema_files, plural(plan.schema_files)),
    );
    line(&mut out, "migrations", &describe_migrations(config, &plan.migrations));
    let without_down = plan.migrations.iter().filter(|m| m.down.is_none()).count();
    if without_down > 0 {
        line(
            &mut out,
            "",
            &format!("{without_down} without a down file, so `pgc schema down` cannot undo them"),
        );
    }
    let changes = statement_count(&plan.changes);
    reporter.set(
        "schema",
        serde_json::json!({ "path": config.schema.display().to_string(), "files": plan.schema_files }),
    );
    reporter.set(
        "migrations",
        serde_json::json!({
            "path": config.migrations.display().to_string(),
            "files": plan.migrations.iter().map(|m| m.id()).collect::<Vec<_>>(),
            "baseline": plan.migrations.first().is_some_and(|m| m.baseline),
            "without_down": without_down,
            "missing_changes": changes,
        }),
    );
    reporter.set("database", None::<String>);
    if changes == 0 {
        line(&mut out, "", "the migrations make the schema");
    } else {
        line(
            &mut out,
            "",
            &format!("{changes} change{} not in a migration: run `pgc schema gen`", plural(changes)),
        );
    }
    match &config.database_url {
        None => line(&mut out, "database", "none set (--db, PGC_DATABASE_URL or DATABASE_URL)"),
        Some(url) => {
            line(&mut out, "database", &migrations::redact(url));
            let state = database_state_with(config, &plan.migrations, true, reporter)?;
            line(&mut out, "", &format!("{} migration{} applied", state.applied, plural(state.applied)));
            for &i in &state.edited {
                line(
                    &mut out,
                    "",
                    &format!("  {}  (edited after the database ran it)", plan.migrations[i].id()),
                );
            }
            let mut state = state;
            let has_snapshot = migrations::snapshot(&mut state.client, "migrations").ok().flatten().is_some();
            let mut drift_count = None;
            if !live::available() {
                line(&mut out, "", "drift not checked: pg_dump not found (PGC_PG_DUMP)");
            } else if !has_snapshot {
                line(&mut out, "", "drift not checked: no record of the schema yet (`pgc schema drift`)");
            } else if let Some(drift) = find_drift(url, &plan.migrations, &mut state, reporter) {
                let count = statement_count(&drift.changes());
                drift_count = Some(count);
                if count == 0 {
                    line(&mut out, "", "no drift");
                } else {
                    line(
                        &mut out,
                        "",
                        &format!(
                            "{count} change{} made outside the migrations: `pgc schema drift`",
                            plural(count)
                        ),
                    );
                }
            }
            let invalid = migrations::invalid_indexes(&mut state.client).unwrap_or_default();
            for index in &invalid {
                line(
                    &mut out,
                    "",
                    &format!("index {index} is invalid: a `create index concurrently` did not finish"),
                );
            }
            if !invalid.is_empty() {
                reporter.error(&migrations::invalid_message(&invalid));
            }
            let partly: Vec<(usize, Vec<String>)> = state
                .pending
                .iter()
                .map(|&i| (i, migrations::partly_run(&mut state.client, &plan.migrations[i])))
                .filter(|(_, done)| !done.is_empty())
                .collect();
            reporter.set(
                "database",
                serde_json::json!({
                    "url": migrations::redact(url),
                    "invalid_indexes": invalid,
                    "partly_run": partly.iter().map(|(i, done)| (plan.migrations[*i].id(), done))
                        .collect::<std::collections::BTreeMap<_, _>>(),
                    "applied": state.applied,
                    "pending": state.pending.iter().map(|&i| plan.migrations[i].id()).collect::<Vec<_>>(),
                    "edited": state.edited.iter().map(|&i| plan.migrations[i].id()).collect::<Vec<_>>(),
                    "waiting_for_review": state.pending.iter().filter(|&&i| plan.migrations[i].review)
                        .map(|&i| plan.migrations[i].id()).collect::<Vec<_>>(),
                    // null when it could not be checked.
                    "drift": drift_count,
                }),
            );
            if state.pending.is_empty() {
                line(&mut out, "", "up to date");
            } else {
                line(&mut out, "", &format!("{} to apply (`pgc schema apply`):", state.pending.len()));
                for &i in &state.pending {
                    let migration = &plan.migrations[i];
                    let mark = if migration.review { "  (waits for a review: -- pgc:review)" } else { "" };
                    line(&mut out, "", &format!("  {}{mark}", migration.id()));
                    if let Some((_, done)) = partly.iter().find(|(p, _)| *p == i) {
                        line(
                            &mut out,
                            "",
                            &format!(
                                "    partly run: {}; with `if not exists` and `if exists`, it runs again",
                                done.join(", ")
                            ),
                        );
                    }
                }
            }
        }
    }
    Some(out)
}

const SCHEMA_TEMPLATE: &str = "\
-- The schema as it should be: the create statements for your tables, views,
-- types and functions. `pgc schema gen` writes the migrations that get a
-- database there.
";

pub fn init(config: &Config, reporter: &mut Reporter) -> Option<String> {
    let mut created = Vec::new();
    let config_path = Path::new(crate::config::FILE_NAME);
    if config.file.is_none() {
        std::fs::write(config_path, crate::config::TEMPLATE).map_err(|e| reporter.io_error(&e)).ok()?;
        created.push(config_path.display().to_string());
    } else if let Some(file) = &config.file {
        reporter.info(&format!("using {}", file.display()));
    }
    // The schema is one file unless the setting names a directory.
    let schema_file = config.schema.extension().is_some_and(|e| e == "sql");
    if schema_file && !config.schema.exists() {
        if let Some(parent) = config.schema.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).map_err(|e| reporter.io_error(&e)).ok()?;
        }
        std::fs::write(&config.schema, SCHEMA_TEMPLATE).map_err(|e| reporter.io_error(&e)).ok()?;
        created.push(config.schema.display().to_string());
    }
    let dirs = [(!schema_file).then_some(&config.schema), Some(&config.migrations), Some(&config.queries)];
    for dir in dirs.into_iter().flatten() {
        if !dir.exists() {
            std::fs::create_dir_all(dir).map_err(|e| reporter.io_error(&e)).ok()?;
            created.push(format!("{}/", dir.display()));
        }
    }
    if created.is_empty() {
        reporter.info("nothing to do: the project is set up");
    } else {
        reporter.info(&format!("created {}", created.join(", ")));
        reporter.info(&format!(
            "next: write the schema in {}, run `pgc schema gen` to make the first migration, \
                 and `pgc schema apply` to run it.",
            config.schema.display()
        ));
        reporter.info("for AI agents: `pgc skill --write` adds a skill that says how to work with pgc.");
    }
    Some(String::new())
}

// ------------------------------------------------------------ file names

fn last(name: &ObjectName) -> String {
    name.0.last().map(|i| i.name.clone()).unwrap_or_default()
}

/// A file name for a migration, from what it changes first, such as
/// `create_users` or `alter_orders_and_more`.
fn name_for(statements: &[Statement]) -> String {
    let mut names: Vec<String> = Vec::new();
    for statement in statements {
        let name = match &statement.kind {
            StatementKind::CreateTable(t) => format!("create_{}", last(&t.name)),
            StatementKind::AlterTable(t) => format!("alter_{}", last(&t.name)),
            StatementKind::CreateType(t) => format!("create_{}", last(&t.name)),
            StatementKind::AlterType(t) => format!("alter_{}", last(&t.name)),
            StatementKind::CreateDomain(d) => format!("create_{}", last(&d.name)),
            StatementKind::CreateView(v) => format!("create_{}", last(&v.name)),
            StatementKind::CreateMaterializedView(v) => format!("create_{}", last(&v.name)),
            StatementKind::CreateSequence(s) => format!("create_{}", last(&s.name)),
            StatementKind::CreateIndex(i) => match &i.name {
                Some(name) => format!("create_{}", name.name),
                None => "create_index".into(),
            },
            StatementKind::CreateFunction(f) => format!("create_{}", last(&f.name)),
            StatementKind::Drop(d) => match d.objects.first() {
                Some(ObjectRef::Named { name, .. }) => format!("drop_{}", last(name)),
                Some(ObjectRef::Routine { signature, .. }) => format!("drop_{}", last(&signature.name)),
                _ => "drop".into(),
            },
            StatementKind::Set(_) | StatementKind::Comment(_) => continue,
            _ => "schema".into(),
        };
        if !names.contains(&name) {
            names.push(name);
        }
    }
    // Tables say the most about a migration.
    let tables = ["create_", "alter_", "drop_"].map(|prefix| {
        statements.iter().find_map(|s| match &s.kind {
            StatementKind::CreateTable(t) if prefix == "create_" => Some(format!("create_{}", last(&t.name))),
            StatementKind::AlterTable(t) if prefix == "alter_" => Some(format!("alter_{}", last(&t.name))),
            _ => None,
        })
    });
    let first = tables.into_iter().flatten().next().or_else(|| names.first().cloned()).unwrap_or_default();
    let name = if names.len() > 1 { format!("{first}_and_more") } else { first };
    migrations::slug(&name)
}
