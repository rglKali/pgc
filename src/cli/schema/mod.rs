//! `pgc schema`: the schema files, the migrations made from them, and the
//! databases they are applied to.

use std::path::{Path, PathBuf};

use pgc::ast::{ObjectName, ObjectRef, Statement, StatementKind};
use pgc::schema::{Catalog, Migration as Changes, NoteKind};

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
    for source in sources {
        let statements =
            pgc::parse(&source.text).map_err(|error| reporter.parse_error(source, &error)).ok()?;
        for statement in &statements {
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
    Some(catalog)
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
fn replay(migrations: &[Migration], reporter: &mut Reporter) -> Option<Catalog> {
    let sources: Vec<&Source> = migrations.iter().map(|m| &m.source).collect();
    let mut catalog = Catalog::new();
    for source in sources {
        let statements =
            pgc::parse(&source.text).map_err(|error| reporter.parse_error(source, &error)).ok()?;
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
    if plan.changes.statements.is_empty() {
        reporter.info(&format!(
            "no changes: {} makes the schema in {}",
            describe_migrations(config, &plan.migrations),
            config.schema.display()
        ));
        return Some(String::new());
    }
    Some(styled(config, &plan.changes))
}

/// The SQL of changes, formatted as `pgc fmt` would.
fn styled(config: &Config, changes: &Changes) -> String {
    let sql = changes.to_sql();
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
        n => format!("{} ({n} migration{})", config.migrations.display(), plural(n)),
    }
}

/// A migration file's text: a header, the warnings as comments, the SQL.
fn migration_text(config: &Config, header: &str, changes: &Changes) -> String {
    let mut text = format!("{header}\n");
    for warning in &changes.warnings {
        for (i, line) in warning.lines().enumerate() {
            text.push_str(if i == 0 { "-- warning: " } else { "--          " });
            text.push_str(line);
            text.push('\n');
        }
    }
    text.push('\n');
    text.push_str(&styled(config, changes));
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
    let mut version = migrations::new_version();
    // Two in the same second, as from a script.
    let existing = migrations::list(&config.migrations).unwrap_or_default();
    while existing.iter().any(|m| m.version >= version) {
        version = (version.parse::<u64>().unwrap_or(0) + 1).to_string();
    }
    let up = config.migrations.join(format!("{version}_{name}.up.sql"));
    let down = config.migrations.join(format!("{version}_{name}.down.sql"));
    let up_text = migration_text(
        config,
        "-- Generated by `pgc schema gen`. Edit it as needed before it is applied.",
        changes,
    );
    let down_text = migration_text(
        config,
        "-- Undoes the up file, for `pgc schema down`. Generated by `pgc schema gen`; edit it as needed.",
        &undo(current, changes),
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
    if plan.changes.statements.is_empty() {
        reporter.info(&format!(
            "nothing to generate: {} already makes the schema",
            describe_migrations(config, &plan.migrations)
        ));
        return Some(String::new());
    }
    let path = write_migration(config, name, &plan.current, &plan.changes, reporter)?;
    let count = plan.changes.statements.iter().filter(|s| !matches!(s.kind, StatementKind::Set(_))).count();
    let review =
        if plan.changes.warnings.is_empty() { "Review it" } else { "Read the warnings above, review it" };
    reporter.info(&format!(
        "created {} ({count} statement{}). {review}, then run `pgc schema apply`.",
        path.display(),
        plural(count)
    ));
    Some(format!("{}\n", path.display()))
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
    Some(styled(config, &plan.changes))
}

/// The migrations the database has run, checked against the files.
struct DatabaseState {
    client: postgres::Client,
    pending: Vec<usize>,
    applied: usize,
}

fn database_state(
    config: &Config,
    migrations: &[Migration],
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
    let mut ok = true;
    for done in &applied {
        match migrations.iter().find(|m| m.version == done.version) {
            None => {
                reporter.error(&format!(
                    "the database has run migration {}_{}, which is not in {}",
                    done.version,
                    done.name,
                    config.migrations.display()
                ));
                ok = false;
            }
            Some(file) if file.checksum() != done.checksum => {
                reporter.error(&format!(
                    "{} was changed after the database ran it. Put it back as it was, \
                     and make the change in a new migration.",
                    file.path.display()
                ));
                ok = false;
            }
            Some(_) => {}
        }
    }
    if !ok {
        return None;
    }
    let pending = (0..migrations.len())
        .filter(|&i| !applied.iter().any(|a| a.version == migrations[i].version))
        .collect();
    Some(DatabaseState { client, pending, applied: applied.len() })
}

pub fn apply(
    config: &Config,
    name: Option<&str>,
    dry_run: bool,
    verbose: bool,
    reporter: &mut Reporter,
) -> Option<String> {
    let plan = plan(config, verbose, reporter)?;
    let mut output = String::new();
    let mut migrations = plan.migrations;
    if !plan.changes.statements.is_empty() {
        show_warnings(&plan.changes, reporter);
        if dry_run {
            output.push_str("-- A new migration, which `pgc schema apply` would generate:\n");
            output.push_str(&styled(config, &plan.changes));
            output.push('\n');
        } else {
            let path = write_migration(config, name, &plan.current, &plan.changes, reporter)?;
            if !plan.changes.warnings.is_empty() {
                reporter.error(&format!(
                    "stopped: generated {}, which needs a review for the warnings above. \
                     Edit it as needed, then run `pgc schema apply` again.",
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

    let mut state = database_state(config, &migrations, reporter)?;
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
    if dry_run {
        for &i in &state.pending {
            let migration = &migrations[i];
            output.push_str(&format!(
                "-- {}\n{}\n",
                migration.path.display(),
                migration.source.text.trim_end()
            ));
            output.push('\n');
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
            reporter
                .info(&format!("{} was rolled back; the migrations before it stay applied.", migration.id()));
            return None;
        }
        reporter.info(&format!("applied {} ({} ms)", migration.id(), started.elapsed().as_millis()));
    }
    let total = state.applied + state.pending.len();
    reporter.info(&format!("the database is up to date ({total} migration{})", plural(total)));
    Some(output)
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
            reporter.info(&format!("undoing {} was rolled back; it stays applied.", migration.id()));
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
    let changes = plan.changes.statements.iter().filter(|s| !matches!(s.kind, StatementKind::Set(_))).count();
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
            let state = database_state(config, &plan.migrations, reporter)?;
            line(&mut out, "", &format!("{} migration{} applied", state.applied, plural(state.applied)));
            if state.pending.is_empty() {
                line(&mut out, "", "up to date");
            } else {
                line(&mut out, "", &format!("{} to apply (`pgc schema apply`):", state.pending.len()));
                for &i in &state.pending {
                    line(&mut out, "", &format!("  {}", plan.migrations[i].id()));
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
