//! Settings: command-line flags, then `PGC_*` environment variables, then
//! `pgc.toml`, then defaults.

use std::path::{Path, PathBuf};

use serde::Deserialize;

pub const FILE_NAME: &str = "pgc.toml";

/// This pgc's release, major.minor: what `pgc = "1.0"` in pgc.toml pins.
/// Generated code and formatting change only from one release to another,
/// never in a patch.
pub const RELEASE: &str = concat!(env!("CARGO_PKG_VERSION_MAJOR"), ".", env!("CARGO_PKG_VERSION_MINOR"));

/// The contents of `pgc.toml`. Paths are relative to the file.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct File {
    /// The pgc release the project uses.
    pgc: Option<String>,
    #[serde(default)]
    schema: SchemaFile,
    #[serde(default)]
    database: DatabaseFile,
    #[serde(default)]
    query: QueryFile,
    #[serde(default)]
    format: FormatFile,
    #[serde(default)]
    lint: LintFile,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct FormatFile {
    width: Option<usize>,
    keywords: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct LintFile {
    #[serde(default)]
    ignore: Vec<String>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct SchemaFile {
    /// A file or a directory; `dir` is its older name.
    #[serde(alias = "dir")]
    path: Option<PathBuf>,
    migrations: Option<PathBuf>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct DatabaseFile {
    url: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct QueryFile {
    dir: Option<PathBuf>,
    #[serde(default)]
    go: GoFile,
    #[serde(default)]
    py: PyFile,
    #[serde(default)]
    ts: TsFile,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct GoFile {
    out: Option<PathBuf>,
    package: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct PyFile {
    out: Option<PathBuf>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct TsFile {
    out: Option<PathBuf>,
}

/// Settings given on the command line, which win over everything else.
#[derive(Default, Clone)]
pub struct Overrides {
    pub config: Option<PathBuf>,
    pub schema: Option<PathBuf>,
    pub migrations: Option<PathBuf>,
    pub database_url: Option<String>,
    pub queries: Option<PathBuf>,
}

/// The settings in force.
pub struct Config {
    /// The `pgc.toml` that was read, if any.
    pub file: Option<PathBuf>,
    /// The SQL files that describe the schema as it should be.
    pub schema: PathBuf,
    /// Migrations, one `.sql` file each, run in name order.
    pub migrations: PathBuf,
    pub database_url: Option<String>,
    /// The `.sql` files of queries to generate code for.
    pub queries: PathBuf,
    pub go_out: PathBuf,
    pub go_package: Option<String>,
    pub py_out: PathBuf,
    pub ts_out: PathBuf,
    pub format: pgc::format::Options,
    /// Lint rules not to check.
    pub lint_ignore: Vec<String>,
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

/// `pgc.toml` in the current directory or the nearest one above it.
fn find_file() -> Option<PathBuf> {
    let cwd = std::env::current_dir().ok()?;
    cwd.ancestors().map(|dir| dir.join(FILE_NAME)).find(|path| path.is_file())
}

impl Config {
    pub fn load(overrides: &Overrides) -> Result<Config, String> {
        let path =
            overrides.config.clone().or_else(|| env("PGC_CONFIG").map(PathBuf::from)).or_else(find_file);
        let file = match &path {
            Some(path) => {
                let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
                toml::from_str::<File>(&text).map_err(|e| format!("{}: {e}", path.display()))?
            }
            None => File::default(),
        };
        if let (Some(pin), Some(path)) = (&file.pgc, &path) {
            check_release(pin, path)?;
        }
        // Paths in the file are relative to it; paths from flags and the
        // environment to the current directory.
        let base = path.as_deref().and_then(Path::parent).map(Path::to_path_buf).unwrap_or_default();
        let resolve = |flag: &Option<PathBuf>, var: &str, from_file: &Option<PathBuf>, default: &str| {
            if let Some(flag) = flag {
                return flag.clone();
            }
            if let Some(value) = env(var) {
                return PathBuf::from(value);
            }
            let relative = from_file.clone().unwrap_or_else(|| PathBuf::from(default));
            let path = if relative.is_absolute() { relative } else { base.join(relative) };
            // Shown relative to the current directory where it is under it.
            match std::env::current_dir() {
                Ok(cwd) => path.strip_prefix(&cwd).map(Path::to_path_buf).unwrap_or(path),
                Err(_) => path,
            }
        };
        Ok(Config {
            schema: resolve(&overrides.schema, "PGC_SCHEMA", &file.schema.path, "db/schema.sql"),
            migrations: resolve(
                &overrides.migrations,
                "PGC_MIGRATIONS",
                &file.schema.migrations,
                "db/migrations",
            ),
            database_url: overrides
                .database_url
                .clone()
                .or_else(|| env("PGC_DATABASE_URL"))
                .or_else(|| env("DATABASE_URL"))
                .or(file.database.url),
            queries: resolve(&overrides.queries, "PGC_QUERIES", &file.query.dir, "db/queries"),
            go_out: resolve(&None, "PGC_GO_OUT", &file.query.go.out, "db"),
            go_package: env("PGC_GO_PACKAGE").or(file.query.go.package),
            py_out: resolve(&None, "PGC_PY_OUT", &file.query.py.out, "db"),
            ts_out: resolve(&None, "PGC_TS_OUT", &file.query.ts.out, "db"),
            format: pgc::format::Options {
                width: file.format.width.unwrap_or(pgc::format::Options::default().width),
                keywords: match file.format.keywords.as_deref() {
                    None | Some("lower") => pgc::format::Case::Lower,
                    Some("upper") => pgc::format::Case::Upper,
                    Some(other) => {
                        return Err(format!("[format] keywords is \"lower\" or \"upper\", not {other:?}"));
                    }
                },
            },
            lint_ignore: file.lint.ignore,
            file: path,
        })
    }
}

/// Refuses to run with a release of pgc other than the one the project pins:
/// two people on different releases would generate different code, and undo
/// each other's files.
fn check_release(pin: &str, path: &Path) -> Result<(), String> {
    let shape = |text: &str| {
        let parts: Vec<&str> = text.split('.').collect();
        parts.len() == 2 && parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
    };
    if !shape(pin) {
        return Err(format!(
            "{}: pgc is the release the project uses, major.minor such as \"{RELEASE}\", not {pin:?}",
            path.display()
        ));
    }
    if pin == RELEASE {
        return Ok(());
    }
    let number = |text: &str| -> Vec<u64> { text.split('.').map(|p| p.parse().unwrap_or(0)).collect() };
    let version = env!("CARGO_PKG_VERSION");
    Err(if number(pin) > number(RELEASE) {
        format!(
            "{} pins pgc {pin}, and this is pgc {version}: install pgc {pin}, as the rest of the project has",
            path.display()
        )
    } else {
        format!(
            "{} pins pgc {pin}, and this is pgc {version}. Install pgc {pin}; or move the project to \
             {RELEASE}: set pgc = \"{RELEASE}\" in it, run `pgc query go`, `py` or `ts` to regenerate the \
             code, and commit both together",
            path.display()
        )
    })
}

/// The `pgc.toml` that `pgc init` writes.
pub const TEMPLATE: &str = concat!(
    r#"# pgc settings. Paths are relative to this file. Every setting can also be
# given with a flag or a PGC_* environment variable (see `pgc --help`).

# The pgc release the project uses: generated code and formatting change only
# from one release to the next, so other releases refuse to run. To upgrade,
# change it, regenerate the code, and commit both.
pgc = ""#,
    env!("CARGO_PKG_VERSION_MAJOR"),
    ".",
    env!("CARGO_PKG_VERSION_MINOR"),
    r#""

[schema]
# The schema as it should be: a SQL file, or a directory of them read in name
# order.
path = "db/schema.sql"
# Migrations generated by `pgc schema gen`, run in name order.
migrations = "db/migrations"

[database]
# The database `pgc schema apply` and `pgc schema status` connect to; no
# other command needs one. Better set with PGC_DATABASE_URL or DATABASE_URL,
# to keep passwords out of the file.
# url = "postgres://localhost/app"

[query]
# SQL files of named queries, see `pgc query --help`.
dir = "db/queries"

[query.go]
# The directory of the Go package `pgc query go` writes: pgc.go, and a file per query file.
out = "db"
# The Go package name; by default, the name of the out directory.
# package = "db"

[query.py]
# Where `pgc query py` writes pgc.py, and a module per query file.
out = "db"

[query.ts]
# Where `pgc query ts` writes pgc.ts, and a module per query file.
out = "db"

[format]
# The line length `pgc fmt` keeps within, where it can.
width = 88
# The case of keywords: "lower" or "upper".
keywords = "lower"

[lint]
# Rules `pgc lint` does not check; `pgc lint --rules` lists them.
ignore = []
"#
);
