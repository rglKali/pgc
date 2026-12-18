//! A throwaway PostgreSQL cluster, for the tests that need a real one
//! (tests/pg.rs, tests/codegen.rs). They are ignored by default: run them
//! with `cargo test -- --ignored`, and PG_BIN set to PostgreSQL's bin
//! directory, or its tools on PATH.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A new directory for one test, removed when it is dropped.
pub struct TempDir(pub PathBuf);

impl TempDir {
    pub fn new(name: &str) -> TempDir {
        let dir = std::env::temp_dir().join(format!("pgc-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The directory of PostgreSQL's tools: PG_BIN, or where PATH finds pg_ctl.
pub fn pg_bin() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("PG_BIN").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(dir));
    }
    std::env::split_paths(&std::env::var_os("PATH")?).find(|dir| dir.join("pg_ctl").is_file())
}

/// A cluster in a temporary directory, with a superuser `pgc` that needs no
/// password, reached through a socket. Stopped and removed when dropped.
pub struct Cluster {
    pub bin: PathBuf,
    dir: TempDir,
}

impl Cluster {
    pub fn start(name: &str) -> Cluster {
        let bin = pg_bin()
            .expect("this test needs PostgreSQL 18: set PG_BIN to its bin directory, or put pg_ctl on PATH");
        let cluster = Cluster { bin, dir: TempDir::new(name) };
        let data = cluster.dir.0.join("data");
        std::fs::create_dir_all(cluster.socket()).unwrap();
        run(Command::new(cluster.bin.join("initdb")).args(["-U", "pgc", "-A", "trust", "-D"]).arg(&data));
        let options = format!("-k {} -c listen_addresses=''", cluster.socket().display());
        run(Command::new(cluster.bin.join("pg_ctl"))
            .args(["-w", "-D"])
            .arg(&data)
            .args(["-o", &options, "-l"])
            .arg(cluster.dir.0.join("log"))
            .arg("start"));
        cluster
    }

    pub fn socket(&self) -> PathBuf {
        self.dir.0.join("sock")
    }

    /// A libpq connection string for a database of the cluster.
    pub fn url(&self, database: &str) -> String {
        format!("host={} user=pgc dbname={database}", self.socket().display())
    }

    /// Runs psql on a database, stopping at the first error.
    pub fn psql(&self, database: &str, args: &[&str]) -> Output {
        Command::new(self.bin.join("psql"))
            .args(["-X", "-q", "-v", "ON_ERROR_STOP=1", "-d", &self.url(database)])
            .args(args)
            .output()
            .unwrap()
    }

    /// Drops and creates databases.
    pub fn fresh(&self, databases: &[&str]) {
        let mut args = vec!["-c".to_string(), "set client_min_messages = warning".to_string()];
        for name in databases {
            args.extend(["-c".into(), format!("drop database if exists {name}")]);
            args.extend(["-c".into(), format!("create database {name}")]);
        }
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let output = self.psql("postgres", &args);
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    }
}

impl Drop for Cluster {
    fn drop(&mut self) {
        let _ = Command::new(self.bin.join("pg_ctl"))
            .args(["-m", "immediate", "-D"])
            .arg(self.dir.0.join("data"))
            .arg("stop")
            .output();
    }
}

/// Runs a command that must succeed.
pub fn run(command: &mut Command) -> Output {
    let output = command.output().unwrap_or_else(|e| panic!("{command:?}: {e}"));
    assert!(
        output.status.success(),
        "{command:?} failed:\n{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

/// The pgc binary, as cargo built it for the tests.
pub fn pgc(dir: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_pgc"));
    command.current_dir(dir).env_remove("CI").env_remove("NO_COLOR");
    command
}
