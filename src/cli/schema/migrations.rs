//! Migration files and the table that records which ones a database has run.
//!
//! A migration is a pair of files in the migrations directory,
//! `<version>_<name>.up.sql` and `<version>_<name>.down.sql`, where the
//! version is the UTC time it was made, such as `20261217093000`. The up file
//! makes the change, the down file undoes it. A single `<version>_<name>.sql`
//! is an up file without a down file. Migrations run in version order, each
//! in its own transaction, unless their statements cannot run in one, such
//! as `create index concurrently`: see [`mode`].

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use postgres::{Client, NoTls};

use crate::input::{self, Source};

/// The first line of a baseline: a migration that `pgc schema squash` made
/// to stand for every migration up to its version.
pub const BASELINE: &str = "-- pgc:baseline";

/// A line that `pgc schema gen` writes into a migration with warnings, such
/// as one that drops a column. Nothing applies the migration until a person
/// has read it and deleted the line.
pub const REVIEW: &str = "-- pgc:review";

pub struct Migration {
    pub version: String,
    pub name: String,
    /// The up file.
    pub path: PathBuf,
    pub source: Source,
    pub down: Option<Down>,
    /// Stands for every migration up to its version, which databases may
    /// have run instead of it.
    pub baseline: bool,
    /// Has a `-- pgc:review` line: waits for a person to read its warnings.
    pub review: bool,
}

pub struct Down {
    pub path: PathBuf,
    pub source: Source,
}

impl Down {
    /// The `-- warning:` comments at the top of the file, as `pgc schema gen`
    /// writes them.
    pub fn warnings(&self) -> Vec<String> {
        let mut warnings: Vec<String> = Vec::new();
        for line in self.source.text.lines() {
            let line = line.trim();
            if let Some(warning) = line.strip_prefix("-- warning: ") {
                warnings.push(warning.to_string());
            } else if let Some(more) = line.strip_prefix("--   ")
                && let Some(last) = warnings.last_mut()
            {
                last.push(' ');
                last.push_str(more.trim());
            } else if !line.is_empty() && !line.starts_with("--") {
                break;
            }
        }
        warnings
    }
}

impl Migration {
    /// The file name without `.up.sql`, as `status` shows it.
    pub fn id(&self) -> String {
        format!("{}_{}", self.version, self.name)
    }

    pub fn checksum(&self) -> String {
        checksum(&self.source.text)
    }
}

/// FNV-1a, 64 bits: enough to notice that an applied file was edited.
pub fn checksum(text: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

/// The migrations in `dir`, in version order. A missing directory has none.
pub fn list(dir: &Path) -> Result<Vec<Migration>, String> {
    if !dir.exists() {
        return Ok(vec![]);
    }
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut paths: Vec<PathBuf> = Vec::new();
    for entry in entries {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().is_some_and(|e| e == "sql") {
            paths.push(path);
        }
    }
    paths.sort();
    let mut migrations: Vec<Migration> = Vec::new();
    let mut downs: Vec<(String, String, PathBuf)> = Vec::new();
    for path in paths {
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
        let (stem, down) = match (stem.strip_suffix(".up"), stem.strip_suffix(".down")) {
            (Some(stem), _) => (stem, false),
            (_, Some(stem)) => (stem, true),
            _ => (stem, false),
        };
        let (version, name) = stem.split_once('_').unwrap_or((stem, ""));
        if version.is_empty() || !version.bytes().all(|b| b.is_ascii_digit()) {
            return Err(format!(
                "{}: migration files are named <version>_<name>.up.sql and <version>_<name>.down.sql, \
                 with a number for a version",
                path.display()
            ));
        }
        if down {
            downs.push((version.to_string(), name.to_string(), path));
            continue;
        }
        if let Some(other) = migrations.iter().find(|m| m.version == version) {
            return Err(format!("{} and {} have the same version", other.path.display(), path.display()));
        }
        let source = input::read(&path).map_err(|e| e.to_string())?;
        migrations.push(Migration {
            version: version.to_string(),
            name: name.to_string(),
            path,
            baseline: source.text.starts_with(BASELINE),
            review: source.text.lines().any(|line| line.starts_with(REVIEW)),
            source,
            down: None,
        });
    }
    for (version, name, path) in downs {
        let Some(migration) = migrations.iter_mut().find(|m| m.version == version && m.name == name) else {
            return Err(format!("{}: there is no {version}_{name}.up.sql for it to undo", path.display()));
        };
        let source = input::read(&path).map_err(|e| e.to_string())?;
        migration.down = Some(Down { path, source });
    }
    migrations.sort_by(|a, b| version_order(&a.version, &b.version));
    if let Some(late) = migrations.iter().skip(1).find(|m| m.baseline) {
        return Err(format!(
            "{}: a baseline must be the first migration, as `pgc schema squash` makes it",
            late.path.display()
        ));
    }
    Ok(migrations)
}

/// Versions in order: as numbers, so a shorter one comes first.
pub fn version_order(a: &str, b: &str) -> std::cmp::Ordering {
    (a.len(), a).cmp(&(b.len(), b))
}

/// The current UTC time as `YYYYMMDDhhmmss`.
pub fn new_version() -> String {
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (days, rest) = (seconds / 86400, seconds % 86400);
    // Civil date from days since 1970-01-01, after Howard Hinnant.
    let z = days as i64 + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}{month:02}{day:02}{:02}{:02}{:02}", rest / 3600, rest % 3600 / 60, rest % 60)
}

/// Lower case letters, digits and underscores, for a file name.
pub fn slug(name: &str) -> String {
    let mut slug = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.ends_with('_') && !slug.is_empty() {
            slug.push('_');
        }
    }
    slug.trim_end_matches('_').chars().take(60).collect()
}

/// The database password replaced by `***`, for messages.
pub fn redact(url: &str) -> String {
    if let Some((scheme, rest)) = url.split_once("://")
        && let Some((userinfo, host)) = rest.split_once('@')
        && let Some((user, _)) = userinfo.split_once(':')
    {
        return format!("{scheme}://{user}:***@{host}");
    }
    url.to_string()
}

pub fn connect(url: &str) -> Result<Client, String> {
    let mut client = Client::connect(url, NoTls)
        .map_err(|e| format!("cannot connect to {}: {}", redact(url), error_text(&e)))?;
    check_format(&mut client, url)?;
    Ok(client)
}

/// The layout of pgc's own tables (`pgc.migrations`, `pgc.snapshots`),
/// recorded in `pgc.meta`. A release that changes them raises it, and
/// changes the tables of a database the first time it connects.
const FORMAT: i32 = 1;

/// `pgc.meta`, with the format, made with pgc's other tables.
const CREATE_META: &str = "CREATE TABLE IF NOT EXISTS pgc.meta (
    one boolean PRIMARY KEY DEFAULT true CHECK (one),
    format integer NOT NULL
);
INSERT INTO pgc.meta (format) VALUES (1) ON CONFLICT DO NOTHING";

/// Refuses a database whose pgc tables a newer pgc made, in a layout this
/// one does not know. A database without `pgc.meta` has none yet, or has
/// them from before 1.0, in the layout of format 1.
fn check_format(client: &mut Client, url: &str) -> Result<(), String> {
    let row =
        client.query_one("SELECT to_regclass('pgc.meta') IS NOT NULL", &[]).map_err(|e| error_text(&e))?;
    if !row.get::<_, bool>(0) {
        return Ok(());
    }
    let format: i32 = client
        .query_opt("SELECT format FROM pgc.meta", &[])
        .map_err(|e| error_text(&e))?
        .map_or(FORMAT, |row| row.get(0));
    if format > FORMAT {
        return Err(format!(
            "{}: its pgc tables have format {format}, from a newer pgc than this one ({}), which knows \
             format {FORMAT}: install the pgc the project pins in pgc.toml",
            redact(url),
            env!("CARGO_PKG_VERSION")
        ));
    }
    Ok(())
}

/// Connects to the database, and creates it first if it does not exist:
/// for development databases, which are disposable. Says whether it created it.
pub fn connect_or_create(url: &str) -> Result<(Client, bool), String> {
    let failed = |e: &postgres::Error| format!("cannot connect to {}: {}", redact(url), error_text(e));
    let error = match Client::connect(url, NoTls) {
        Ok(mut client) => {
            check_format(&mut client, url)?;
            return Ok((client, false));
        }
        Err(error) => error,
    };
    if error.code() != Some(&postgres::error::SqlState::INVALID_CATALOG_NAME) {
        return Err(failed(&error));
    }
    let mut config: postgres::Config = url.parse().map_err(|_| failed(&error))?;
    let Some(name) = config.get_dbname().map(str::to_string) else { return Err(failed(&error)) };
    // Created from the server's own database, as createdb does.
    let mut server = config.dbname("postgres").connect(NoTls).map_err(|e| failed(&e))?;
    let quoted = format!("\"{}\"", name.replace('"', "\"\""));
    server.batch_execute(&format!("create database {quoted}")).map_err(|e| {
        format!("{} does not exist, and pgc could not create it: {}", redact(url), error_text(&e))
    })?;
    Client::connect(url, NoTls).map(|client| (client, true)).map_err(|e| failed(&e))
}

/// The roles that statements grant to, revoke from, or name in policies.
pub fn named_roles(statements: &[pgc::ast::Statement]) -> std::collections::BTreeSet<String> {
    use pgc::ast::{Role, StatementKind};
    let roles: Vec<&Role> = statements
        .iter()
        .flat_map(|statement| match &statement.kind {
            StatementKind::Grant(grant) if grant.target.is_some() => grant.grantees.iter().collect(),
            StatementKind::Revoke(revoke) if revoke.target.is_some() => revoke.grantees.iter().collect(),
            StatementKind::CreatePolicy(policy) => policy.roles.iter().collect(),
            StatementKind::AlterPolicy(policy) => policy.roles.iter().collect(),
            _ => vec![],
        })
        .collect();
    roles
        .into_iter()
        .filter_map(|role| match role {
            Role::Name(name) => Some(name.name.clone()),
            _ => None,
        })
        .collect()
}

/// Those of the roles that the server does not have.
pub fn missing_roles(
    client: &mut Client,
    roles: &std::collections::BTreeSet<String>,
) -> Result<Vec<String>, String> {
    if roles.is_empty() {
        return Ok(vec![]);
    }
    let wanted: Vec<&str> = roles.iter().map(String::as_str).collect();
    let rows = client
        .query(
            "select name from unnest($1::text[]) name where name not in (select rolname from pg_roles)",
            &[&wanted],
        )
        .map_err(|e| format!("cannot read the server's roles: {}", error_text(&e)))?;
    Ok(rows.iter().map(|row| row.get(0)).collect())
}

/// A database error with what PostgreSQL said in full.
pub fn error_text(error: &postgres::Error) -> String {
    match error.as_db_error() {
        Some(db) => {
            let mut text = db.message().to_string();
            if let Some(detail) = db.detail() {
                text.push_str(&format!("\n  detail: {detail}"));
            }
            if let Some(hint) = db.hint() {
                text.push_str(&format!("\n  hint: {hint}"));
            }
            text
        }
        None => {
            let mut text = error.to_string();
            let mut source = std::error::Error::source(error);
            while let Some(inner) = source {
                text.push_str(&format!(": {inner}"));
                source = inner.source();
            }
            text
        }
    }
}

/// A migration the database has run.
pub struct Applied {
    pub version: String,
    pub name: String,
    pub checksum: String,
}

const CREATE_TABLE: &str = "CREATE SCHEMA IF NOT EXISTS pgc;
CREATE TABLE IF NOT EXISTS pgc.migrations (
    version text PRIMARY KEY,
    name text NOT NULL,
    checksum text NOT NULL,
    applied_at timestamptz NOT NULL DEFAULT now()
)";

/// The migrations the database has run, oldest first. None when it has
/// never run any.
pub fn applied(client: &mut Client) -> Result<Vec<Applied>, String> {
    let exists = client
        .query_one("SELECT to_regclass('pgc.migrations') IS NOT NULL", &[])
        .map_err(|e| error_text(&e))?
        .get::<_, bool>(0);
    if !exists {
        return Ok(vec![]);
    }
    let rows = client
        .query("SELECT version, name, checksum FROM pgc.migrations ORDER BY length(version), version", &[])
        .map_err(|e| error_text(&e))?;
    Ok(rows
        .iter()
        .map(|row| Applied { version: row.get(0), name: row.get(1), checksum: row.get(2) })
        .collect())
}

/// The indexes that a `create index concurrently` left invalid, when it
/// failed or was stopped: PostgreSQL does not use them, pg_dump leaves them
/// out, and `if not exists` takes them for done.
pub fn invalid_indexes(client: &mut Client) -> Result<Vec<String>, String> {
    let rows = client
        .query(
            "select format('%I.%I', n.nspname, c.relname) from pg_index i \
             join pg_class c on c.oid = i.indexrelid join pg_namespace n on n.oid = c.relnamespace \
             where not i.indisvalid and n.nspname not in ('pg_catalog', 'information_schema') order by 1",
            &[],
        )
        .map_err(|e| error_text(&e))?;
    Ok(rows.iter().map(|row| row.get(0)).collect())
}

/// What a migration that runs one statement at a time, and is not recorded
/// as run, did already: the indexes it creates `concurrently` that exist,
/// and those it drops that are gone. Empty for one that runs in a
/// transaction, which did all or nothing.
pub fn partly_run(client: &mut Client, migration: &Migration) -> Vec<String> {
    use pgc::ast::{ObjectKind, ObjectRef, StatementKind};
    if !matches!(mode(&migration.source.text), Ok(Mode::Statements(_))) {
        return vec![];
    }
    let Ok(statements) = pgc::parse(&migration.source.text) else { return vec![] };
    // An invalid index, which a failed build left, is not done.
    let mut exists = |name: &str| {
        client
            .query_one(
                "select coalesce((select indisvalid from pg_index where indexrelid = to_regclass($1)), \
                 to_regclass($1) is not null)",
                &[&name],
            )
            .map(|row| row.get::<_, bool>(0))
            .ok()
    };
    let mut done = Vec::new();
    for statement in &statements {
        match &statement.kind {
            StatementKind::CreateIndex(index) if index.concurrently => {
                let Some(name) = &index.name else { continue };
                let name = match index.table.schema() {
                    Some(schema) => format!("{schema}.{}", name.name),
                    None => name.name.clone(),
                };
                if exists(&name) == Some(true) {
                    done.push(format!("index {name} exists"));
                }
            }
            StatementKind::Drop(drop) if drop.concurrently => {
                for object in &drop.objects {
                    if let ObjectRef::Named { kind: ObjectKind::Index, name } = object
                        && exists(&name.to_string()) == Some(false)
                    {
                        done.push(format!("index {name} is gone"));
                    }
                }
            }
            _ => {}
        }
    }
    done
}

/// Says what to do about invalid indexes.
pub fn invalid_message(indexes: &[String]) -> String {
    let list = indexes.join(", ");
    let drops: Vec<String> = indexes.iter().map(|i| format!("drop index concurrently {i};")).collect();
    format!(
        "{} invalid: a `create index concurrently` failed or was stopped, so PostgreSQL does not use {}, \
         pg_dump leaves {} out, and `if not exists` would take {} for done. Drop {} and run its \
         migration again:\n  {}",
        if indexes.len() == 1 { format!("index {list} is") } else { format!("indexes {list} are") },
        if indexes.len() == 1 { "it" } else { "them" },
        if indexes.len() == 1 { "it" } else { "them" },
        if indexes.len() == 1 { "it" } else { "them" },
        if indexes.len() == 1 { "it" } else { "them" },
        drops.join("\n  ")
    )
}

/// What pgc last recorded of a database's schema: the pg_dump of it, and
/// for `pgc schema dev`, the SQL of the schema it ran.
pub struct Snapshot {
    pub dump: String,
    pub schema: Option<String>,
}

/// `migrations` for what `apply` and `down` left, `dev` for `pgc schema dev`.
pub fn snapshot(client: &mut Client, kind: &str) -> Result<Option<Snapshot>, String> {
    let exists = client
        .query_one("SELECT to_regclass('pgc.snapshots') IS NOT NULL", &[])
        .map_err(|e| error_text(&e))?
        .get::<_, bool>(0);
    if !exists {
        return Ok(None);
    }
    let row = client
        .query_opt("SELECT dump, schema FROM pgc.snapshots WHERE kind = $1", &[&kind])
        .map_err(|e| error_text(&e))?;
    Ok(row.map(|row| Snapshot { dump: row.get(0), schema: row.get(1) }))
}

pub fn save_snapshot(client: &mut Client, kind: &str, snapshot: &Snapshot) -> Result<(), String> {
    client
        .batch_execute(
            "CREATE SCHEMA IF NOT EXISTS pgc;
             CREATE TABLE IF NOT EXISTS pgc.snapshots (
                 kind text PRIMARY KEY,
                 dump text NOT NULL,
                 schema text,
                 taken_at timestamptz NOT NULL DEFAULT now()
             )",
        )
        .map_err(|e| error_text(&e))?;
    client.batch_execute(CREATE_META).map_err(|e| error_text(&e))?;
    client
        .execute(
            "INSERT INTO pgc.snapshots (kind, dump, schema) VALUES ($1, $2, $3)
             ON CONFLICT (kind) DO UPDATE SET dump = excluded.dump, schema = excluded.schema, taken_at = now()",
            &[&kind, &snapshot.dump, &snapshot.schema],
        )
        .map_err(|e| error_text(&e))?;
    Ok(())
}

/// Runs a migration's up file and records it, in one transaction unless
/// the file says otherwise. Returns the error and the byte offset in the
/// file it points at.
pub fn run(client: &mut Client, migration: &Migration) -> Result<(), (String, Option<usize>)> {
    let record = "INSERT INTO pgc.migrations (version, name, checksum) VALUES ($1, $2, $3)";
    let checksum = migration.checksum();
    execute(client, &migration.source.text, record, &[&migration.version, &migration.name, &checksum])
}

/// Runs a migration's down file and forgets the migration, the same way.
pub fn revert(
    client: &mut Client,
    migration: &Migration,
    down: &Down,
) -> Result<(), (String, Option<usize>)> {
    // A baseline's down forgets the migrations it stands for, too.
    let forget = if migration.baseline {
        "DELETE FROM pgc.migrations WHERE (length(version), version) <= (length($1), $1)"
    } else {
        "DELETE FROM pgc.migrations WHERE version = $1"
    };
    execute(client, &down.source.text, forget, &[&migration.version])
}

/// How a migration file runs.
pub enum Mode {
    /// In one transaction: all of it, or nothing.
    Transaction,
    /// Outside a transaction, one statement at a time, as its statements
    /// cannot run in one. The byte ranges of the statements.
    Statements(Vec<(usize, usize)>),
}

/// Whether PostgreSQL refuses to run the statement in a transaction.
fn outside_transaction(kind: &pgc::ast::StatementKind) -> bool {
    use pgc::ast::{AlterTableAction, StatementKind};
    match kind {
        StatementKind::CreateIndex(index) => index.concurrently,
        StatementKind::Drop(drop) => drop.concurrently,
        StatementKind::AlterTable(alter) => alter
            .actions
            .iter()
            .any(|action| matches!(action, AlterTableAction::DetachPartition { concurrently: true, .. })),
        _ => false,
    }
}

/// How a migration runs: in a transaction, unless its statements cannot run
/// in one. A file that has both kinds is an error, at the first statement
/// that cannot run in a transaction: such a file would be neither all or
/// nothing, nor plainly one operation that cannot be.
pub fn mode(text: &str) -> Result<Mode, (String, pgc::ast::Span)> {
    use pgc::ast::StatementKind;
    // SQL that does not parse fails elsewhere, with a better message.
    let Ok(statements) = pgc::parse(text) else { return Ok(Mode::Transaction) };
    let outside: Vec<&pgc::ast::Statement> =
        statements.iter().filter(|s| outside_transaction(&s.kind)).collect();
    let Some(first) = outside.first() else { return Ok(Mode::Transaction) };
    // Settings, such as lock_timeout, go with either kind.
    let other =
        statements.iter().find(|s| !outside_transaction(&s.kind) && !matches!(s.kind, StatementKind::Set(_)));
    if let Some(other) = other {
        let what = pgc::to_sql(std::slice::from_ref(*first));
        let what: String = what.split_whitespace().take(3).collect::<Vec<_>>().join(" ").to_lowercase();
        let message = format!(
            "`{what}` cannot run in a transaction, so it cannot share a migration with statements that \
             run in one, such as the one at line {}. Move it to a migration of its own, which pgc runs \
             outside a transaction, one statement at a time.",
            text[..other.span.start].matches('\n').count() + 1
        );
        return Err((message, first.span));
    }
    Ok(Mode::Statements(statements.iter().map(|s| (s.span.start, s.span.end)).collect()))
}

fn execute(
    client: &mut Client,
    text: &str,
    record: &str,
    values: &[&(dyn postgres::types::ToSql + Sync)],
) -> Result<(), (String, Option<usize>)> {
    // Where in the file an error is, from where PostgreSQL says it is in
    // the text it ran, which starts at `start` in the file.
    let at = |e: &postgres::Error, start: usize| {
        e.as_db_error().and_then(|db| match db.position() {
            Some(postgres::error::ErrorPosition::Original(position)) => {
                // PostgreSQL counts characters from 1.
                text[start..].char_indices().nth(*position as usize - 1).map(|(i, _)| start + i)
            }
            _ => None,
        })
    };
    let fail = |e: postgres::Error| (error_text(&e), at(&e, 0));
    let mode = mode(text).map_err(|(message, span)| (message, Some(span.start)))?;
    client.batch_execute(CREATE_TABLE).map_err(fail)?;
    client.batch_execute(CREATE_META).map_err(fail)?;
    // Unqualified names mean `public`, as when pgc reads the files, whatever
    // the user's own search path.
    client.batch_execute("SET search_path = public").map_err(fail)?;
    match mode {
        Mode::Transaction => {
            let mut transaction = client.transaction().map_err(fail)?;
            transaction.batch_execute(text).map_err(fail)?;
            transaction.execute(record, values).map_err(fail)?;
            transaction.commit().map_err(fail)?;
        }
        Mode::Statements(ranges) => {
            // One at a time: PostgreSQL runs several statements sent together
            // in one transaction.
            for (n, &(start, end)) in ranges.iter().enumerate() {
                if let Err(e) = client.batch_execute(&text[start..end]) {
                    let mut message = error_text(&e);
                    message.push_str(&format!(
                        "\n  this migration runs outside a transaction, as its statements cannot run in one: \
                         {}. It is not recorded as run: fix it and run it again, with `if not exists` and \
                         `if exists` so that what was done is skipped.",
                        match n {
                            0 => "nothing of it was run".to_string(),
                            1 => "the statement before this one stays done".to_string(),
                            n => format!("the {n} statements before this one stay done"),
                        }
                    ));
                    if text[start..end].to_lowercase().contains("concurrently") {
                        message.push_str(
                            " A failed `create index concurrently` leaves an invalid index behind: \
                             drop it first.",
                        );
                    }
                    return Err((message, at(&e, start).or(Some(start))));
                }
            }
            client.execute(record, values).map_err(fail)?;
        }
    }
    Ok(())
}
