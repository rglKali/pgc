//! The code `pgc query` writes, checked with each language's own tools.
//! From the fixture in tests/codegen (a schema with every type pgc maps,
//! and queries of every kind), each test generates one language, then:
//!
//!   go           go vet, and gofmt finds nothing to change; main.go uses
//!                the code
//!   python       ruff check, ruff format --check, and ty, which also
//!                checks how main.py uses the code
//!   typescript   tsc with every strict option, and prettier --check; then
//!                the code runs on PostgreSQL (tests/codegen/main.ts), which
//!                checks every value read back
//!
//!   PG_BIN=/path/to/postgresql/18/bin cargo test --test codegen -- --ignored
//!   cargo test --test codegen typescript -- --ignored      one language
//!
//! Needs go, ruff, ty, uv and npm, and the network the first time, for the
//! drivers: pgx, asyncpg and pg.

mod common;

use std::path::Path;
use std::process::Command;

use common::{Cluster, TempDir, pg_bin, pgc, run};

/// A project in `dir` with the fixture, and the code for `language` in db/.
fn generate(dir: &Path, language: &str) {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/codegen");
    copy(&fixture.join("queries"), &dir.join("db/queries"));
    std::fs::copy(fixture.join("schema.sql"), dir.join("db/schema.sql")).unwrap();
    run(pgc(dir).args(["query", language]));
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let target = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy(&path, &target);
        } else {
            std::fs::copy(&path, &target).unwrap();
        }
    }
}

/// A command of a tool the test needs, run in `dir`.
fn tool(dir: &Path, program: &str) -> Command {
    let found = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .any(|d| d.join(program).is_file());
    assert!(found, "this test needs {program}: install it, or put it on PATH");
    let mut command = Command::new(program);
    command.current_dir(dir);
    command
}

#[test]
#[ignore = "needs go: cargo test --test codegen -- --ignored"]
fn go() {
    let dir = TempDir::new("codegen-go");
    generate(&dir.0, "go");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/codegen");
    std::fs::copy(fixture.join("main.go"), dir.0.join("main.go")).unwrap();
    run(tool(&dir.0, "go").args(["mod", "init", "codegen"]));
    run(tool(&dir.0, "go").args(["mod", "tidy"]));
    let unformatted = run(tool(&dir.0, "gofmt").args(["-l", "db", "main.go"]));
    assert!(
        unformatted.stdout.is_empty(),
        "gofmt would change: {}",
        String::from_utf8_lossy(&unformatted.stdout)
    );
    run(tool(&dir.0, "go").args(["vet", "./..."]));
}

#[test]
#[ignore = "needs ruff, ty and uv: cargo test --test codegen -- --ignored"]
fn python() {
    let dir = TempDir::new("codegen-py");
    generate(&dir.0, "py");
    run(tool(&dir.0, "uv").args(["venv", "-q"]));
    run(tool(&dir.0, "uv").args(["pip", "install", "-q", "asyncpg", "asyncpg-stubs"]));
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/codegen");
    std::fs::copy(fixture.join("main.py"), dir.0.join("main.py")).unwrap();
    run(tool(&dir.0, "ruff").args(["check", "-q", "db", "main.py"]));
    run(tool(&dir.0, "ruff").args(["format", "-q", "--check", "db", "main.py"]));
    // An ignore that ignores nothing is an error: main.py expects one.
    run(tool(&dir.0, "ty").args([
        "check",
        "-q",
        "--python",
        ".venv",
        "--error",
        "unused-ignore-comment",
        "db",
        "main.py",
    ]));
}

const TSCONFIG: &str = r#"{
  "compilerOptions": {
    "target": "es2022",
    "module": "nodenext",
    "strict": true,
    "noUncheckedIndexedAccess": true,
    "exactOptionalPropertyTypes": true,
    "noImplicitReturns": true,
    "noUnusedLocals": true,
    "noUnusedParameters": true,
    "verbatimModuleSyntax": true,
    "erasableSyntaxOnly": true,
    "outDir": "out",
    "types": ["node"]
  },
  "include": ["db", "main.ts"]
}
"#;

#[test]
#[ignore = "needs npm, and PostgreSQL to run the code: cargo test --test codegen -- --ignored"]
fn typescript() {
    let dir = TempDir::new("codegen-ts");
    generate(&dir.0, "ts");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/codegen");
    std::fs::copy(fixture.join("main.ts"), dir.0.join("main.ts")).unwrap();
    std::fs::write(dir.0.join("package.json"), "{\"type\": \"module\", \"private\": true}\n").unwrap();
    std::fs::write(dir.0.join("tsconfig.json"), TSCONFIG).unwrap();
    run(tool(&dir.0, "npm").args([
        "install",
        "-s",
        "pg",
        "@types/pg",
        "@types/node",
        "typescript",
        "prettier",
    ]));
    run(tool(&dir.0, "npx").args(["tsc", "-p", "."]));
    run(tool(&dir.0, "npx").args(["prettier", "--check", "--log-level", "warn", "db"]));
    if pg_bin().is_none() {
        println!("not run on PostgreSQL: set PG_BIN to run it");
        return;
    }
    let cluster = Cluster::start("codegen-pg");
    let schema = dir.0.join("db/schema.sql");
    let output = cluster.psql("postgres", &["-f", &schema.to_string_lossy()]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    run(tool(&dir.0, "node")
        .arg("out/main.js")
        .env("PGHOST", cluster.socket())
        .env("PGUSER", "pgc")
        .env("PGDATABASE", "postgres"));
}
