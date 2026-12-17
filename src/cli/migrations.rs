//! Migration files and the table that records which ones a database has run.
//!
//! A migration is a `.sql` file in the migrations directory named
//! `<version>_<name>.sql`, where the version is the UTC time it was made,
//! such as `20261217093000_create_users.sql`. They run in version order, each
//! in its own transaction, unless its first line is `-- pgc:no-transaction`.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use postgres::{Client, NoTls};

use crate::input::{self, Source};

pub const NO_TRANSACTION: &str = "-- pgc:no-transaction";

pub struct Migration {
    pub version: String,
    pub name: String,
    pub path: PathBuf,
    pub source: Source,
}

impl Migration {
    /// The file name without `.sql`, as `status` shows it.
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
    let mut migrations = Vec::new();
    for entry in entries {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().is_none_or(|e| e != "sql") {
            continue;
        }
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
        let (version, name) = stem.split_once('_').unwrap_or((stem, ""));
        if version.is_empty() || !version.bytes().all(|b| b.is_ascii_digit()) {
            return Err(format!(
                "{}: migration files are named <version>_<name>.sql, with a number for a version",
                path.display()
            ));
        }
        let source = input::read(&path).map_err(|e| e.to_string())?;
        migrations.push(Migration { version: version.to_string(), name: name.to_string(), path, source });
    }
    migrations.sort_by(|a, b| (a.version.len(), &a.version).cmp(&(b.version.len(), &b.version)));
    for pair in migrations.windows(2) {
        if pair[0].version == pair[1].version {
            return Err(format!(
                "{} and {} have the same version",
                pair[0].path.display(),
                pair[1].path.display()
            ));
        }
    }
    Ok(migrations)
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
    Client::connect(url, NoTls).map_err(|e| format!("cannot connect to {}: {}", redact(url), error_text(&e)))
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

/// Runs a migration and records it, in one transaction unless the file says
/// otherwise. Returns the error and the byte offset in the file it points at.
pub fn run(client: &mut Client, migration: &Migration) -> Result<(), (String, Option<usize>)> {
    let text = &migration.source.text;
    let fail = |e: postgres::Error| {
        let offset = e.as_db_error().and_then(|db| match db.position() {
            Some(postgres::error::ErrorPosition::Original(position)) => {
                // PostgreSQL counts characters from 1.
                text.char_indices().nth(*position as usize - 1).map(|(i, _)| i)
            }
            _ => None,
        });
        (error_text(&e), offset)
    };
    client.batch_execute(CREATE_TABLE).map_err(fail)?;
    let record = "INSERT INTO pgc.migrations (version, name, checksum) VALUES ($1, $2, $3)";
    let values: [&(dyn postgres::types::ToSql + Sync); 3] =
        [&migration.version, &migration.name, &migration.checksum()];
    // Unqualified names mean `public`, as when pgc reads the files, whatever
    // the user's own search path.
    client.batch_execute("SET search_path = public").map_err(fail)?;
    if text.trim_start().starts_with(NO_TRANSACTION) {
        client.batch_execute(text).map_err(fail)?;
        client.execute(record, &values).map_err(fail)?;
    } else {
        let mut transaction = client.transaction().map_err(fail)?;
        transaction.batch_execute(text).map_err(fail)?;
        transaction.execute(record, &values).map_err(fail)?;
        transaction.commit().map_err(fail)?;
    }
    Ok(())
}
