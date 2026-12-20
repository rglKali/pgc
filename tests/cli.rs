//! The `pgc` command, run as users run it.

use std::io::Write;
use std::process::{Command, Output, Stdio};

fn pgc(args: &[&str], stdin: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_pgc"))
        .args(args)
        .env_remove("NO_COLOR")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    child.wait_with_output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

#[test]
fn schema_errors_show_the_source() {
    let output = pgc(&["schema", "show", "-"], "CREATE TABLE t (a int);\nCREATE TABLE t (b int);\n");
    assert!(!output.status.success());
    assert_eq!(
        text(&output.stderr),
        "error: relation public.t already exists\n --> <stdin>:2:14\n  |\n2 | CREATE TABLE t (b int);\n  |              ^\n"
    );
}

#[test]
fn parse_errors_show_the_source() {
    let output = pgc(&["fmt", "-"], "SELECT 1;\nSELECT FROM WHERE;\n");
    assert!(!output.status.success());
    let stderr = text(&output.stderr);
    assert!(stderr.starts_with("error: "), "{stderr}");
    assert!(stderr.contains(" --> <stdin>:2:"), "{stderr}");
    assert!(stderr.contains("2 | SELECT FROM WHERE;"), "{stderr}");
}

#[test]
fn schema_summarises_and_counts_what_it_ignored() {
    let output = pgc(
        &["schema", "show", "-"],
        "CREATE TABLE users (id serial PRIMARY KEY);\nALTER DEFAULT PRIVILEGES GRANT SELECT ON TABLES TO public;\n",
    );
    assert!(output.status.success());
    assert_eq!(
        text(&output.stdout),
        "schema public\n  table     users         1 column, pk (id)\n  sequence  users_id_seq  owned by users.id\n\n\
         1 table, 0 views, 0 types, 0 functions\n"
    );
    assert_eq!(
        text(&output.stderr),
        "note: ignored 1 statement (-v lists them):\n     1  default privileges are not part of the schema model: grant on each object instead\n"
    );
}

#[test]
fn schema_reads_directories_in_name_order() {
    let dir = std::env::temp_dir().join(format!("pgc-cli-test-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("b")).unwrap();
    std::fs::write(dir.join("a.sql"), "CREATE TABLE t (a int);").unwrap();
    std::fs::write(dir.join("b/c.sql"), "ALTER TABLE t ADD COLUMN b text;").unwrap();
    std::fs::write(dir.join("notes.txt"), "not sql").unwrap();
    let output = pgc(&["schema", "show", "--sql", dir.to_str().unwrap()], "");
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), "CREATE TABLE public.t (\n    a integer,\n    b text\n);\n");
}

#[test]
fn psql_commands_from_pg_dump_are_skipped() {
    let dump = "\\restrict abc\nCREATE TABLE t (a int);\n\\unrestrict abc\nCREATE TABLE t (b int);\n";
    let output = pgc(&["schema", "show", "-"], dump);
    // The error is on the right line, so the commands kept their lines.
    assert!(text(&output.stderr).contains("<stdin>:4:14"), "{}", text(&output.stderr));
}

/// A project in a fresh temporary directory, with the given files.
fn project(name: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("pgc-cli-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (path, text) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

fn pgc_in(dir: &std::path::Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_pgc"))
        .args(args)
        .current_dir(dir)
        .env_remove("NO_COLOR")
        .env_remove("CI")
        .output()
        .unwrap()
}

const SCHEMA: &str = "CREATE TYPE mood AS ENUM ('happy', 'sad');
CREATE TABLE people (id bigint PRIMARY KEY, name text NOT NULL, mood mood, born date);
";

const QUERIES: &str = "-- name: GetPerson :one
-- GetPerson finds a person.
SELECT id, name, mood FROM people WHERE id = @id;

-- name: CountByMood :one
SELECT count(*) FROM people WHERE mood = @mood;

-- name: Rename :execrows
UPDATE people SET name = @name WHERE id = @id;
";

#[test]
fn query_check_shows_the_types() {
    let dir = project("check", &[("db/schema.sql", SCHEMA), ("db/queries/people.sql", QUERIES)]);
    let output = pgc_in(&dir, &["query", "check"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(
        text(&output.stdout),
        "GetPerson :one(@id int8) -> id int8, name text, mood public.mood?\n\
         CountByMood :one(@mood public.mood) -> count int8\n\
         Rename :execrows(@name text, @id int8)\n"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn query_go_and_py_write_code() {
    let dir = project("gen", &[("db/schema.sql", SCHEMA), ("db/queries/people.sql", QUERIES)]);
    let output = pgc_in(&dir, &["query", "go", "--out", "internal/store"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    let go = std::fs::read_to_string(dir.join("internal/store/people.go")).unwrap();
    let shared = std::fs::read_to_string(dir.join("internal/store/pgc.go")).unwrap();
    assert!(shared.contains("package store\n"), "{shared}");
    assert!(shared.contains("\tMoodHappy Mood = \"happy\"\n"), "{shared}");
    assert!(shared.contains("func New(db DBTX) *Queries {"), "{shared}");
    assert!(go.contains("package store\n"), "{go}");
    assert!(go.contains("const getPerson = `SELECT id, name, mood FROM people WHERE id = $1`"), "{go}");
    assert!(go.contains("\tMood *Mood\n"), "{go}");
    assert!(
        go.contains(
            "type People interface {\n\tGetPerson(ctx context.Context, id int64) (GetPersonRow, error)\n"
        ),
        "{go}"
    );
    assert!(go.contains("var _ People = (*Queries)(nil)"), "{go}");
    assert!(
        go.contains("func (q *Queries) Rename(ctx context.Context, name string, id int64) (int64, error) {"),
        "{go}"
    );

    let output = pgc_in(&dir, &["query", "py"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    let py = std::fs::read_to_string(dir.join("db/people.py")).unwrap();
    let shared = std::fs::read_to_string(dir.join("db/pgc.py")).unwrap();
    assert!(shared.contains("class Mood(enum.StrEnum):"), "{shared}");
    assert!(py.contains("from .pgc import Connection, Mood\n"), "{py}");
    assert!(py.contains("    mood: Mood | None\n"), "{py}");
    assert!(py.contains("async def rename(conn: Connection, *, name: str, id: int) -> int:"), "{py}");
    assert!(py.contains("mood=None if r[2] is None else Mood(r[2])"), "{py}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn one_row_queries_return_plain_values() {
    let queries = "-- name: CountPeople :one\nselect count(*) from people;\n\n\
                   -- name: PersonMood :one\nselect mood from people where id = @id;\n\n\
                   -- name: NoName :many\nselect id, id + 1 from people;\n";
    let dir = project("one", &[("db/schema.sql", SCHEMA), ("db/queries/q.sql", queries)]);
    let output = pgc_in(&dir, &["query", "py"]);
    assert!(!output.status.success());
    let stderr = text(&output.stderr);
    assert!(stderr.starts_with("error: column 2 of NoName has no name: give it one with `as`"), "{stderr}");
    std::fs::write(dir.join("db/queries/q.sql"), queries.replace("id + 1", "id + 1 as next")).unwrap();
    let output = pgc_in(&dir, &["query", "py"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    let py = std::fs::read_to_string(dir.join("db/q.py")).unwrap();
    assert!(py.contains("async def count_people(conn: Connection) -> int:"), "{py}");
    // None would mean either no row or a NULL mood, so the mood comes in a row.
    assert!(py.contains("-> PersonMoodRow | None:"), "{py}");
    assert!(!py.contains("| None | None"), "{py}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn query_errors_point_at_the_query_file() {
    let queries = "-- name: Bad :one\nSELECT id FROM people WHERE name = @some_name AND nope = 1;\n";
    let dir = project("errors", &[("db/schema.sql", SCHEMA), ("db/queries/bad.sql", queries)]);
    let output = pgc_in(&dir, &["query", "go"]);
    assert!(!output.status.success());
    let stderr = text(&output.stderr);
    assert!(
        stderr.starts_with("error: column nope does not exist\n --> db/queries/bad.sql:2:51\n"),
        "{stderr}"
    );
    assert!(!dir.join("db/pgc.go").exists(), "nothing is written on errors");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn query_new_starts_and_extends_files() {
    let dir = project("new", &[("db/schema.sql", SCHEMA)]);
    assert!(pgc_in(&dir, &["query", "new", "get_person"]).status.success());
    assert!(
        pgc_in(
            &dir,
            &["query", "new", "ListPeople", "--returns", "many", "--file", "db/queries/get_person.sql"]
        )
        .status
        .success()
    );
    let file = std::fs::read_to_string(dir.join("db/queries/get_person.sql")).unwrap();
    assert!(file.starts_with("-- name: GetPerson :one\n"), "{file}");
    assert!(file.contains("\n\n-- name: ListPeople :many\n"), "{file}");
    let again = pgc_in(&dir, &["query", "new", "GetPerson", "--file", "db/queries/get_person.sql"]);
    assert!(!again.status.success());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn fmt_formats_files_in_place_and_checks() {
    let dir = project(
        "fmt",
        &[
            ("db/schema.sql", "CREATE TABLE t (id BIGINT PRIMARY KEY);\n"),
            ("db/queries/q.sql", "-- name: Get :one\nSELECT id FROM t WHERE id = @id;\n"),
            ("db/migrations/1_init.sql", "CREATE TABLE t (id BIGINT PRIMARY KEY);\n"),
        ],
    );
    let check = pgc_in(&dir, &["fmt", "--check"]);
    assert!(!check.status.success());
    assert!(
        text(&check.stderr).contains("error: db/queries/q.sql: not formatted"),
        "{}",
        text(&check.stderr)
    );
    let json = pgc_in(&dir, &["fmt", "--check", "--format", "json"]);
    let json: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(json["unformatted"], serde_json::json!(["db/schema.sql", "db/queries/q.sql"]));
    assert_eq!(json["messages"][0]["file"], "db/schema.sql");
    assert!(pgc_in(&dir, &["fmt"]).status.success());
    let schema = std::fs::read_to_string(dir.join("db/schema.sql")).unwrap();
    assert_eq!(schema, "create table t (\n    id bigint primary key\n);\n");
    let queries = std::fs::read_to_string(dir.join("db/queries/q.sql")).unwrap();
    assert_eq!(queries, "-- name: Get :one\nselect id from t where id = @id;\n");
    let migration = std::fs::read_to_string(dir.join("db/migrations/1_init.sql")).unwrap();
    assert_eq!(migration, "CREATE TABLE t (id BIGINT PRIMARY KEY);\n", "migrations are left alone");
    assert!(pgc_in(&dir, &["fmt", "--check"]).status.success());
    let upper = pgc(&["fmt", "--keywords", "upper", "-"], "select 1");
    assert_eq!(text(&upper.stdout), "SELECT 1;\n");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn lint_reports_fixes_and_explains() {
    let dir = project(
        "lint",
        &[
            ("db/schema.sql", "create table t (id bigint primary key, at timestamp);\n"),
            ("db/queries/q.sql", "-- name: Get :many\nselect id from t x where at = null;\n"),
        ],
    );
    let output = pgc_in(&dir, &["lint"]);
    assert!(!output.status.success());
    let stderr = text(&output.stderr);
    assert!(stderr.contains("warning: at is a timestamp without time zone: use timestamptz [prefer-timestamptz]\n --> db/schema.sql:1:40"), "{stderr}");
    assert!(stderr.contains("[null-comparison]") && stderr.contains("[unused-alias]"), "{stderr}");
    assert!(stderr.contains("3 problems left, 2 fixable with --fix"), "{stderr}");

    let fixed = pgc_in(&dir, &["lint", "--fix", "--ignore", "prefer-timestamptz"]);
    assert!(fixed.status.success(), "{}", text(&fixed.stderr));
    let query = std::fs::read_to_string(dir.join("db/queries/q.sql")).unwrap();
    assert_eq!(query, "-- name: Get :many\nselect id from t where at is null;\n");

    let explain = pgc_in(&dir, &["lint", "--explain", "null-comparison"]);
    assert!(
        text(&explain.stdout)
            .starts_with("null-comparison: `= NULL` and `<> NULL`, which are never true\n\n")
    );
    let rules = pgc_in(&dir, &["lint", "--rules"]);
    assert!(text(&rules.stdout).lines().count() >= 15);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn gen_writes_a_down_file_that_check_verifies() {
    let dir = project(
        "updown",
        &[
            ("db/schema.sql", "create table users (id bigint primary key, email text);\n"),
            ("db/migrations/1_init.sql", "create table users (id bigint primary key);\n"),
        ],
    );
    let generated = pgc_in(&dir, &["schema", "gen", "email"]);
    assert!(generated.status.success(), "{}", text(&generated.stderr));
    let up = dir.join(text(&generated.stdout).trim());
    assert!(up.to_string_lossy().ends_with("_email.up.sql"), "{}", up.display());
    let down = std::path::PathBuf::from(up.to_string_lossy().replace(".up.sql", ".down.sql"));
    let down_text = std::fs::read_to_string(&down).unwrap();
    assert!(down_text.contains("-- warning: drops column public.users.email and its data\n"), "{down_text}");
    assert!(down_text.ends_with("\nalter table public.users drop column email;\n"), "{down_text}");
    assert!(
        pgc_in(&dir, &["schema", "check"]).status.success(),
        "a single .sql file is an up file without a down"
    );

    std::fs::write(&down, "select 1;\n").unwrap();
    let check = pgc_in(&dir, &["schema", "check"]);
    assert!(!check.status.success());
    let stderr = text(&check.stderr);
    assert!(
        stderr.contains("does not undo") && stderr.contains("alter table public.users drop column email;"),
        "{stderr}"
    );

    std::fs::remove_file(&up).unwrap();
    let orphan = pgc_in(&dir, &["schema", "check"]);
    assert!(text(&orphan.stderr).contains("_email.up.sql for it to undo"), "{}", text(&orphan.stderr));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn init_sets_up_the_db_directory() {
    let dir = project("init", &[]);
    let output = pgc_in(&dir, &["init"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    for path in ["pgc.toml", "db/schema.sql", "db/migrations", "db/queries"] {
        assert!(dir.join(path).exists(), "{path}");
    }
    std::fs::write(dir.join("db/schema.sql"), "create table t (id bigint primary key);\n").unwrap();
    let generated = pgc_in(&dir, &["schema", "gen", "init"]);
    assert!(text(&generated.stdout).starts_with("db/migrations/"), "{}", text(&generated.stderr));
    let new = pgc_in(&dir, &["query", "new", "GetT"]);
    assert_eq!(text(&new.stdout), "db/queries/get_t.sql\n");
    std::fs::remove_dir_all(dir).unwrap();

    // The older name of [schema] path, with a directory of files.
    let dir = project(
        "olddir",
        &[("pgc.toml", "[schema]\ndir = \"sql\"\n"), ("sql/a.sql", "create table t (a int);\n")],
    );
    let diff = pgc_in(&dir, &["schema", "diff"]);
    assert!(text(&diff.stdout).starts_with("create table public.t"), "{}", text(&diff.stderr));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn squash_makes_one_baseline() {
    let dir = project(
        "squash",
        &[
            (
                "db/schema.sql",
                "create table a (id bigint primary key);\ncreate table b (id bigint primary key);\ncreate table c (id bigint primary key);\n",
            ),
            ("db/migrations/1_a.up.sql", "create table a (id bigint primary key);\n"),
            ("db/migrations/1_a.down.sql", "drop table a;\n"),
            (
                "db/migrations/2_b.up.sql",
                "create table b (id bigint primary key);\ninsert into b values (1);\n",
            ),
            ("db/migrations/3_c.up.sql", "create table c (id bigint primary key);\n"),
        ],
    );
    let dry = pgc_in(&dir, &["schema", "squash", "--through", "2", "--dry-run"]);
    assert!(
        text(&dry.stdout)
            .contains("-- Would remove:\n--   db/migrations/1_a.up.sql\n--   db/migrations/1_a.down.sql\n")
    );
    assert!(dir.join("db/migrations/1_a.up.sql").exists(), "a dry run changes nothing");

    let squashed = pgc_in(&dir, &["schema", "squash", "--through", "2_b"]);
    assert!(squashed.status.success(), "{}", text(&squashed.stderr));
    assert_eq!(text(&squashed.stdout), "db/migrations/2_baseline.up.sql\n");
    assert!(
        text(&squashed.stderr).contains("left out of the baseline: data changes"),
        "{}",
        text(&squashed.stderr)
    );
    let mut files: Vec<String> = std::fs::read_dir(dir.join("db/migrations"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    files.sort();
    assert_eq!(files, ["2_baseline.down.sql", "2_baseline.up.sql", "3_c.up.sql"]);
    let baseline = std::fs::read_to_string(dir.join("db/migrations/2_baseline.up.sql")).unwrap();
    assert!(baseline.starts_with("-- pgc:baseline 2 migrations, through 2_b\n"), "{baseline}");
    assert!(baseline.contains("create table public.a (\n    id bigint primary key\n);"), "{baseline}");
    assert!(baseline.contains("--   db/migrations/2_b.up.sql:2: insert into b values (1)"), "{baseline}");
    let check = pgc_in(&dir, &["schema", "check"]);
    assert!(check.status.success(), "{}", text(&check.stderr));

    // Again: the count and what was left out carry over.
    assert!(pgc_in(&dir, &["schema", "squash"]).status.success());
    let baseline = std::fs::read_to_string(dir.join("db/migrations/3_baseline.up.sql")).unwrap();
    assert!(baseline.starts_with("-- pgc:baseline 3 migrations, through 3_c\n"), "{baseline}");
    assert!(baseline.contains("2_b.up.sql:2: insert into b"), "{baseline}");
    let nothing = pgc_in(&dir, &["schema", "squash"]);
    assert!(text(&nothing.stderr).contains("nothing to squash"), "{}", text(&nothing.stderr));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn json_output_for_programs() {
    let bad = "-- name: Bad :one\nselect nope from people;\n\n-- name: Worse :one\nselect id from nothere;\n";
    let dir = project(
        "json",
        &[("db/schema.sql", SCHEMA), ("db/queries/people.sql", QUERIES), ("db/queries/bad.sql", bad)],
    );
    let output = pgc_in(&dir, &["query", "check", "--format", "json"]);
    assert!(!output.status.success());
    assert!(output.stderr.is_empty(), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    assert!(stdout.starts_with("{\n  \"ok\": false,"), "{stdout}");
    // Every error, each with where it is.
    assert!(stdout.contains("\"message\": \"column nope does not exist\""), "{stdout}");
    assert!(stdout.contains("\"message\": \"relation nothere does not exist\""), "{stdout}");
    assert!(stdout.contains("\"file\": \"db/queries/bad.sql\",\n      \"line\": 5,"), "{stdout}");

    std::fs::remove_file(dir.join("db/queries/bad.sql")).unwrap();
    let output = pgc_in(&dir, &["query", "check", "--format", "json"]);
    assert!(output.status.success(), "{}", text(&output.stdout));
    let stdout = text(&output.stdout);
    assert!(stdout.contains("\"name\": \"CountByMood\",\n      \"kind\": \"one\""), "{stdout}");
    assert!(stdout.contains("\"one_row\": true"), "{stdout}");

    std::fs::write(dir.join("t.sql"), "create table t (id bigint primary key, at timestamp);\n").unwrap();
    let output = pgc_in(&dir, &["lint", "--format", "json", "t.sql"]);
    let stdout = text(&output.stdout);
    assert!(stdout.contains("\"rule\": "), "{stdout}");

    let output = pgc_in(&dir, &["schema", "diff", "--format", "json"]);
    let stdout = text(&output.stdout);
    assert!(stdout.contains("\"sql\": \"create type public.mood"), "{stdout}");
    // Only the commands that print a result for programs take --format.
    assert!(!pgc_in(&dir, &["schema", "apply", "--format", "json"]).status.success());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn migrations_with_warnings_wait_for_a_review() {
    let dir = project("review", &[("db/schema.sql", SCHEMA)]);
    assert!(pgc_in(&dir, &["schema", "gen", "init"]).status.success());
    std::fs::write(dir.join("db/schema.sql"), SCHEMA.replace(", born date", "")).unwrap();
    // In CI, apply never generates; it refuses before connecting to anything.
    let output = Command::new(env!("CARGO_BIN_EXE_pgc"))
        .args(["schema", "apply", "--db", "postgres://nowhere.invalid/x"])
        .current_dir(&dir)
        .env("CI", "true")
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = text(&output.stderr);
    assert!(stderr.contains("apply does not generate one when CI is set"), "{stderr}");

    assert!(pgc_in(&dir, &["schema", "gen", "drop_born"]).status.success());
    let up = std::fs::read_dir(dir.join("db/migrations"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.to_string_lossy().ends_with("drop_born.up.sql"))
        .unwrap();
    let text_of_up = std::fs::read_to_string(&up).unwrap();
    assert!(text_of_up.starts_with("-- pgc:review "), "{text_of_up}");
    let output = pgc_in(&dir, &["schema", "check"]);
    assert!(!output.status.success());
    assert!(text(&output.stderr).contains("waits for a review"), "{}", text(&output.stderr));
    let reviewed: String = text_of_up.lines().skip(1).map(|l| format!("{l}\n")).collect();
    std::fs::write(&up, reviewed).unwrap();
    assert!(pgc_in(&dir, &["schema", "check"]).status.success());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn one_generated_file_per_query_file() {
    let queries = "-- name: CountPeople :one\nselect count(*) from people;\n";
    let dir = project(
        "files",
        &[
            ("db/schema.sql", SCHEMA),
            ("db/queries/people.sql", QUERIES),
            ("db/queries/admin/stats.sql", queries),
        ],
    );
    assert!(pgc_in(&dir, &["query", "go"]).status.success());
    assert!(pgc_in(&dir, &["query", "py"]).status.success());
    for file in ["pgc.go", "people.go", "admin_stats.go", "pgc.py", "people.py", "admin/stats.py"] {
        assert!(dir.join("db").join(file).exists(), "{file}");
    }
    let stats = std::fs::read_to_string(dir.join("db/admin/stats.py")).unwrap();
    assert!(stats.contains("from ..pgc import Connection\n"), "{stats}");

    // Files of query files that are gone are removed; files pgc did not write stay.
    std::fs::remove_file(dir.join("db/queries/admin/stats.sql")).unwrap();
    std::fs::write(dir.join("db/store.go"), "package db\n").unwrap();
    assert!(pgc_in(&dir, &["query", "go"]).status.success());
    assert!(!dir.join("db/admin_stats.go").exists());
    assert!(dir.join("db/store.go").exists());

    // A file that pgc did not write is never overwritten.
    std::fs::write(dir.join("db/queries/store.sql"), queries.replace("CountPeople", "Count")).unwrap();
    let output = pgc_in(&dir, &["query", "go"]);
    assert!(!output.status.success());
    assert!(text(&output.stderr).contains("db/store.go is not a file pgc wrote"), "{}", text(&output.stderr));
    assert_eq!(std::fs::read_to_string(dir.join("db/store.go")).unwrap(), "package db\n");

    // Names that Go would read as a test or a platform file.
    std::fs::rename(dir.join("db/queries/store.sql"), dir.join("db/queries/store_test.sql")).unwrap();
    let output = pgc_in(&dir, &["query", "go"]);
    assert!(text(&output.stderr).contains("as tests"), "{}", text(&output.stderr));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn check_finds_stale_generated_code() {
    let dir = project(
        "stale",
        &[
            ("db/schema.sql", "create table t (\n    id bigint primary key\n);\n"),
            ("db/migrations/1_init.sql", "create table t (id bigint primary key);\n"),
            ("db/queries/q.sql", "-- name: Get :one\nselect id from t where id = @id;\n"),
            ("db/queries/misc.sql", "-- name: Count :one\nselect count(*) from t;\n"),
        ],
    );
    assert!(pgc_in(&dir, &["query", "py"]).status.success());
    let ok = pgc_in(&dir, &["check"]);
    assert!(ok.status.success(), "{}", text(&ok.stderr));
    std::fs::remove_file(dir.join("db/queries/misc.sql")).unwrap();
    let stale = pgc_in(&dir, &["check"]);
    assert!(!stale.status.success());
    let stderr = text(&stale.stderr);
    assert!(stderr.contains("error: db/misc.py: stale, as its query file is gone"), "{stderr}");
    assert!(stderr.contains("failed: code"), "{stderr}");
    // --check writes nothing.
    assert!(!pgc_in(&dir, &["query", "py", "--check"]).status.success());
    assert!(dir.join("db/misc.py").exists());
    assert!(pgc_in(&dir, &["query", "py"]).status.success());
    assert!(pgc_in(&dir, &["query", "py", "--check"]).status.success());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn one_bad_query_does_not_hide_the_others() {
    let queries = "-- name: A :one\nselect id from t where id = @id and id = $1;\n\n\
                   -- name: B :one\nselect nope from t;\n";
    let dir = project(
        "bad-queries",
        &[("db/schema.sql", "create table t (id bigint primary key);\n"), ("db/queries/q.sql", queries)],
    );
    let output = pgc_in(&dir, &["query", "check"]);
    let stderr = text(&output.stderr);
    assert!(stderr.contains("use either @name or $1"), "{stderr}");
    assert!(stderr.contains("column nope does not exist"), "{stderr}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn concurrently_needs_a_migration_of_its_own() {
    let schema = "create table t (\n    a int\n);\ncreate index t_a on t (a);\n";
    let dir = project(
        "concurrently",
        &[
            ("db/schema.sql", schema),
            ("db/migrations/1_t.sql", "create table t (a int);\n"),
            (
                "db/migrations/2_idx.sql",
                "set lock_timeout = '5s';\ncreate index concurrently t_a on t (a);\n",
            ),
        ],
    );
    let ok = pgc_in(&dir, &["schema", "check"]);
    assert!(ok.status.success(), "{}", text(&ok.stderr));
    std::fs::write(
        dir.join("db/migrations/2_idx.sql"),
        "create table u (a int);\ncreate index concurrently t_a on t (a);\n",
    )
    .unwrap();
    std::fs::write(dir.join("db/schema.sql"), format!("{schema}create table u (\n    a int\n);\n")).unwrap();
    let mixed = pgc_in(&dir, &["schema", "check"]);
    assert!(!mixed.status.success());
    let stderr = text(&mixed.stderr);
    assert!(stderr.contains("`create index concurrently` cannot run in a transaction"), "{stderr}");
    assert!(stderr.contains("db/migrations/2_idx.sql:2:1"), "{stderr}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn gen_notes_locks_on_existing_tables() {
    let old = "create table t (\n    id bigint primary key,\n    a int\n);\n";
    let new = "create table t (\n    id bigint primary key,\n    a bigint not null\n);\ncreate index t_a_idx on t (a);\n\
               create table u (\n    b int\n);\ncreate index u_b_idx on u (b);\n";
    let dir = project("locks", &[("db/schema.sql", new), ("db/migrations/1_t.sql", old)]);
    assert!(pgc_in(&dir, &["schema", "gen", "change"]).status.success());
    let up = std::fs::read_dir(dir.join("db/migrations"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.to_string_lossy().ends_with("_change.up.sql"))
        .unwrap();
    let up = std::fs::read_to_string(up).unwrap();
    assert!(up.contains("-- note: rewrites public.t and its indexes"), "{up}");
    assert!(up.contains("-- note: fails if a is null in any row: fill those first"), "{up}");
    assert!(up.contains("-- note: blocks writes to public.t until the index is built"), "{up}");
    // A table the migration creates locks nothing anyone uses.
    assert_eq!(up.matches("-- note:").count(), 3, "{up}");
    assert!(!up.contains("pgc:review"), "notes do not wait for a review:\n{up}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn diff_shows_lock_notes() {
    let old = "create table t (\n    id bigint primary key,\n    a int\n);\n";
    let new = "create table t (\n    id bigint primary key,\n    a int not null\n);\n";
    let dir = project("diff-locks", &[("db/schema.sql", new), ("db/migrations/1_t.sql", old)]);
    let out = pgc_in(&dir, &["schema", "diff"]);
    assert!(text(&out.stdout).contains("-- note: fails if a is null in any row"), "{}", text(&out.stdout));
    let out = pgc_in(&dir, &["schema", "diff", "--format", "json"]);
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["lock_notes"][0]["statement"], 1, "{json}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn functions_that_cannot_work_stop_schema_commands() {
    let schema = "create table t (id bigint primary key);\n\
                  create function f() returns int language plpgsql as $$\nbegin\n    if 1 > then\n        return 1;\n    end if;\n    return 0;\nend\n$$;\n";
    let dir = project("broken-body", &[("db/schema.sql", schema)]);
    for args in [&["schema", "check"][..], &["schema", "gen", "x"]] {
        let out = pgc_in(&dir, args);
        assert!(!out.status.success());
        let err = text(&out.stderr);
        assert!(err.contains("in f(): expected an expression, found `then`"), "{err}");
        assert!(err.contains("db/schema.sql:4:12"), "{err}");
    }
    // A field of `new` that the table does not have fails every time.
    let trigger = "create table t (id bigint primary key, username text);\n\
                   create function f() returns trigger language plpgsql as $$\nbegin\n    new.usernam := 'x';{noqa}\n    return new;\nend\n$$;\n\
                   create trigger tr before update on t for each row execute function f();\n";
    std::fs::write(dir.join("db/schema.sql"), trigger.replace("{noqa}", "")).unwrap();
    let out = pgc_in(&dir, &["schema", "check"]);
    assert!(!out.status.success());
    assert!(
        text(&out.stderr).contains("record new (a row of public.t) has no field usernam"),
        "{}",
        text(&out.stderr)
    );
    // Unless its line says so.
    std::fs::write(dir.join("db/schema.sql"), trigger.replace("{noqa}", " -- noqa: plpgsql")).unwrap();
    assert!(pgc_in(&dir, &["schema", "gen", "x"]).status.success());
    // A table that does not exist may be one the function makes: for lint.
    let schema = "create function g() returns bigint language plpgsql as $$ begin return (select id from made_here); end $$;\n";
    std::fs::write(dir.join("db/schema.sql"), schema).unwrap();
    assert!(pgc_in(&dir, &["schema", "gen", "y"]).status.success());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn gen_comes_after_a_migration_ahead_of_the_clock() {
    let dir = project(
        "ahead",
        &[
            ("db/schema.sql", "create table t (id bigint primary key, a int);\n"),
            ("db/migrations/20990101000000_t.up.sql", "create table t (id bigint primary key);\n"),
        ],
    );
    assert!(pgc_in(&dir, &["schema", "gen", "a"]).status.success());
    assert!(dir.join("db/migrations/20990101000001_a.up.sql").exists());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn new_writes_an_empty_migration_after_the_schema_changes() {
    let dir =
        project("schema-new", &[("db/schema.sql", "create table t (id bigint primary key, email text);\n")]);
    let out = pgc_in(&dir, &["schema", "new", "backfill"]);
    assert!(!out.status.success());
    assert!(text(&out.stderr).contains("run `pgc schema gen` first"), "{}", text(&out.stderr));
    assert!(pgc_in(&dir, &["schema", "gen", "init"]).status.success());
    let out = pgc_in(&dir, &["schema", "new", "Backfill emails"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let up = text(&out.stdout).trim().to_string();
    assert!(up.ends_with("_backfill_emails.up.sql"), "{up}");
    assert!(dir.join(&up).exists() && dir.join(up.replace(".up.sql", ".down.sql")).exists());
    std::fs::write(dir.join(&up), "update t set email = lower(email);\n").unwrap();
    let out = pgc_in(&dir, &["schema", "check"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_project_pins_a_release_of_pgc() {
    let release = format!("{}.{}", env!("CARGO_PKG_VERSION_MAJOR"), env!("CARGO_PKG_VERSION_MINOR"));
    let dir = project("pin", &[("db/schema.sql", SCHEMA), ("db/queries/people.sql", QUERIES)]);
    // `init` writes the pin, and generated files say which release made them.
    let output = pgc_in(&dir, &["init"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    let toml = std::fs::read_to_string(dir.join("pgc.toml")).unwrap();
    assert!(toml.contains(&format!("\npgc = \"{release}\"\n")), "{toml}");
    let output = pgc_in(&dir, &["query", "py"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    let py = std::fs::read_to_string(dir.join("db/people.py")).unwrap();
    assert!(py.starts_with(&format!("# Code generated by pgc {release}. DO NOT EDIT.\n")), "{py}");
    // A file from an earlier release is still pgc's own, and is replaced.
    std::fs::write(dir.join("db/people.py"), "# Code generated by pgc. DO NOT EDIT.\nold\n").unwrap();
    let output = pgc_in(&dir, &["query", "py"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    // Another release refuses to run, and says what to do.
    let pinned = |pin: &str| toml.replace(&format!("pgc = \"{release}\""), &format!("pgc = \"{pin}\""));
    std::fs::write(dir.join("pgc.toml"), pinned("0.1")).unwrap();
    let output = pgc_in(&dir, &["query", "py"]);
    assert!(!output.status.success());
    let stderr = text(&output.stderr);
    assert!(stderr.contains("pins pgc 0.1, and this is pgc"), "{stderr}");
    assert!(stderr.contains(&format!("set pgc = \"{release}\" in it")), "{stderr}");
    std::fs::write(dir.join("pgc.toml"), pinned("99.0")).unwrap();
    let stderr = text(&pgc_in(&dir, &["fmt", "--check"]).stderr);
    assert!(stderr.contains("install pgc 99.0, as the rest of the project has"), "{stderr}");
    std::fs::write(dir.join("pgc.toml"), pinned("1.0.0")).unwrap();
    let stderr = text(&pgc_in(&dir, &["lint"]).stderr);
    assert!(stderr.contains("major.minor such as"), "{stderr}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn query_ts_writes_code() {
    let queries = format!("{QUERIES}\n-- name: Delete :exec\ndelete from people where id = @id;\n");
    let dir = project(
        "ts",
        &[
            ("db/schema.sql", SCHEMA),
            ("db/queries/people.sql", &queries),
            ("db/queries/admin/stats.sql", "-- name: Moods :many\nselect distinct mood from people;\n"),
        ],
    );
    let output = pgc_in(&dir, &["query", "ts"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    let shared = std::fs::read_to_string(dir.join("db/pgc.ts")).unwrap();
    let people = std::fs::read_to_string(dir.join("db/people.ts")).unwrap();
    let stats = std::fs::read_to_string(dir.join("db/admin/stats.ts")).unwrap();
    assert!(shared.contains("export interface Queryable {"), "{shared}");
    assert!(shared.contains("export type Mood = \"happy\" | \"sad\";"), "{shared}");
    assert!(people.contains("\nimport * as pgc from \"./pgc.js\";\n"), "{people}");
    assert!(stats.contains("\nimport * as pgc from \"../pgc.js\";\n"), "{stats}");
    assert!(
        people.contains(
            "export interface GetPersonRow {\n  id: bigint;\n  name: string;\n  mood: pgc.Mood | null;\n}"
        ),
        "{people}"
    );
    assert!(people.contains("/** GetPerson finds a person. */\nexport async function getPerson(\n  db: pgc.Queryable,\n  args: { id: bigint | number },\n): Promise<GetPersonRow | null> {"), "{people}");
    assert!(people.contains("    mood: pgc.orNull(r[2], pgc.text<pgc.Mood>),\n"), "{people}");
    // count(*) always returns a row, and one column is returned as it is.
    assert!(people.contains("): Promise<bigint> {"), "{people}");
    assert!(people.contains("  return rowCount ?? 0;\n"), "{people}");
    // A reserved word is no function name.
    assert!(people.contains("export async function delete_("), "{people}");
    assert!(
        stats.contains("Promise<(pgc.Mood | null)[]>")
            && stats.contains("rows.map((r) => pgc.orNull(r[0], pgc.text<pgc.Mood>))"),
        "{stats}"
    );

    // `pgc check` checks the code, and finds it stale when a query file goes.
    // (The fixture has no migrations and is not formatted: those steps fail.)
    let failed_steps = |output: &Output| {
        let stderr = text(&output.stderr);
        stderr.lines().find_map(|l| l.strip_prefix("error: failed: ")).unwrap_or("").to_string()
    };
    assert!(!failed_steps(&pgc_in(&dir, &["check"])).contains("code"));
    std::fs::remove_file(dir.join("db/queries/admin/stats.sql")).unwrap();
    let stale = pgc_in(&dir, &["check"]);
    assert!(failed_steps(&stale).contains("code"));
    let stderr = text(&stale.stderr);
    assert!(
        stderr.contains("db/admin/stats.ts: stale, as its query file is gone: run `pgc query ts`"),
        "{stderr}"
    );
    assert!(pgc_in(&dir, &["query", "ts"]).status.success());
    assert!(!dir.join("db/admin/stats.ts").exists());
    assert!(pgc_in(&dir, &["query", "ts", "--check"]).status.success());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn skill_is_written_and_kept_up_to_date() {
    let printed = pgc(&["skill"], "");
    assert!(printed.status.success());
    let skill = text(&printed.stdout);
    assert!(skill.starts_with("---\nname: pgc\ndescription: "), "{skill}");
    assert!(skill.contains(&format!(
        "<!-- Generated by pgc {}.",
        env!("CARGO_PKG_VERSION").rsplit_once('.').unwrap().0
    )));

    let dir = project("skill", &[("pgc.toml", ""), ("db/schema.sql", ""), ("app/.keep", "")]);
    let path = dir.join(".claude/skills/pgc/SKILL.md");
    // Written next to pgc.toml, from wherever in the project.
    let written = pgc_in(&dir.join("app"), &["skill", "--write"]);
    assert!(written.status.success(), "{}", text(&written.stderr));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), skill);
    assert!(pgc_in(&dir, &["skill", "--check"]).status.success());
    let checks = |dir: &std::path::Path| text(&pgc_in(dir, &["check", "--format", "json"]).stdout);
    assert!(checks(&dir).contains("\"code\": true"), "{}", checks(&dir));

    // Out of date, as after an upgrade: pgc check says so, and --write mends it.
    std::fs::write(&path, skill.replace("Working with pgc", "Working with an older pgc")).unwrap();
    let stale = pgc_in(&dir, &["skill", "--check"]);
    assert!(!stale.status.success());
    assert!(text(&stale.stderr).contains("out of date with this pgc: run `pgc skill --write`"));
    assert!(checks(&dir).contains("\"code\": false"), "{}", checks(&dir));
    assert!(pgc_in(&dir, &["skill", "--write"]).status.success());
    assert!(checks(&dir).contains("\"code\": true"));

    // A file pgc did not write is left alone, and not checked.
    std::fs::write(&path, "my own notes\n").unwrap();
    let refused = pgc_in(&dir, &["skill", "--write"]);
    assert!(!refused.status.success());
    assert!(text(&refused.stderr).contains("is not a file pgc wrote"), "{}", text(&refused.stderr));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "my own notes\n");
    assert!(!checks(&dir).contains("\"code\": false"), "{}", checks(&dir));

    // Elsewhere, for other agents.
    assert!(pgc_in(&dir, &["skill", "--out", "AGENTS.md"]).status.success());
    assert_eq!(std::fs::read_to_string(dir.join("AGENTS.md")).unwrap(), skill);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn nullability_marks_are_not_sent() {
    let query = "-- name: Totals :one\n\
                 with c as (select count(*) as \"k!\" from people)\n\
                 select k, max(name) as \"top?\", min(name) as \"Low!\", count(*) as \"order!\" \
                 from c, people group by k;\n";
    let dir = project("marks", &[("db/schema.sql", SCHEMA), ("db/queries/totals.sql", query)]);
    for (language, file) in [("go", "db/totals.go"), ("py", "db/totals.py"), ("ts", "db/totals.ts")] {
        let output = pgc_in(&dir, &["query", language]);
        assert!(output.status.success(), "{}", text(&output.stderr));
        let code = std::fs::read_to_string(dir.join(file)).unwrap();
        // Quotes stay only where the name needs them.
        assert!(code.contains("count(*) as k from people"), "{code}");
        assert!(code.contains(r#"max(name) as top, min(name) as "Low", count(*) as "order""#), "{code}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// tests/pg/queries, without PostgreSQL: pgc refuses exactly the queries
/// marked `-- postgres refuses`. tests/pg.rs checks the marks, and the
/// types, on PostgreSQL.
#[test]
fn parameters_are_typed_as_postgres_types_them() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/pg/queries");
    let schema = std::fs::read_to_string(root.join("schema.sql")).unwrap();
    let queries = std::fs::read_to_string(root.join("queries.sql")).unwrap();
    let mut wrong = Vec::new();
    for block in queries.split("\n-- name: ").skip(1) {
        let block = format!("-- name: {block}");
        let name = block.split_whitespace().nth(2).unwrap().to_string();
        let refuses = block.lines().any(|line| line.trim() == "-- postgres refuses");
        let dir =
            project(&format!("typed-{name}"), &[("db/schema.sql", &schema), ("db/queries/q.sql", &block)]);
        let output = pgc_in(&dir, &["query", "check"]);
        if output.status.success() == refuses {
            wrong.push(format!("{name}: {}", text(&output.stderr)));
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn listen_queries_listen_on_a_connection_of_their_own() {
    let schema = "create table jobs (id bigint primary key);
create function jobs_added() returns trigger language plpgsql as $$
begin
  perform pg_notify('Jobs', new.id::text);
  return new;
end;
$$;
";
    let queries = "-- name: NewJobs :listen
listen Jobs;

-- name: Done :listen
listen done;

-- name: Finish :exec
notify done, 'all';

-- name: Announce :exec
select pg_notify('done', @payload);
";
    let dir = project("listen", &[("db/schema.sql", schema), ("db/queries/jobs.sql", queries)]);
    let output = pgc_in(&dir, &["query", "check"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(
        text(&output.stdout),
        "NewJobs :listen on jobs\nDone :listen on done\nFinish :exec()\nAnnounce :exec(@payload text) -> pg_notify void\n"
    );
    // pg_notify('Jobs') is not `listen Jobs`, which is jobs.
    let stderr = text(&output.stderr);
    assert!(stderr.contains("warning: query NewJobs listens on the channel jobs, which nothing"), "{stderr}");
    assert!(stderr.contains("`listen \"Jobs\"`"), "{stderr}");
    assert!(!stderr.contains("query Done"), "{stderr}");

    for (language, file, expected) in [
        (
            "go",
            "db/jobs.go",
            "func NewJobs(ctx context.Context, conn *pgx.Conn) (stop func(context.Context) error, err error) {",
        ),
        ("py", "db/jobs.py", "async def new_jobs(conn: Listener, handle: Handler) -> Stop:"),
        ("ts", "db/jobs.ts", "return pgc.listen(client, \"jobs\", handle);"),
    ] {
        let output = pgc_in(&dir, &["query", language]);
        assert!(output.status.success(), "{}", text(&output.stderr));
        let code = std::fs::read_to_string(dir.join(file)).unwrap();
        assert!(code.contains(expected), "{code}");
    }

    let wrong = [
        ("-- name: Jobs :exec\nlisten jobs;\n", "query Jobs listens, so it is :listen"),
        ("-- name: Jobs :listen\nnotify jobs;\n", "query Jobs is :listen, so it is `listen channel`"),
        ("-- name: Stop :exec\nunlisten *;\n", "query Stop unlistens, which needs no query"),
        ("-- name: Ping :one\nselect pg_notify('x', 'y');\n", "query Ping returns void"),
    ];
    for (queries, message) in wrong {
        std::fs::write(dir.join("db/queries/jobs.sql"), queries).unwrap();
        let output = pgc_in(&dir, &["query", "check"]);
        assert!(
            !output.status.success() && text(&output.stderr).contains(message),
            "{}",
            text(&output.stderr)
        );
    }
    // A listener is a function of the package, as the file's interface is.
    std::fs::write(
        dir.join("db/queries/jobs.sql"),
        "-- name: Jobs :listen\nlisten jobs;\n\n-- name: Ping :exec\nnotify jobs;\n",
    )
    .unwrap();
    let output = pgc_in(&dir, &["query", "go"]);
    assert!(
        !output.status.success()
            && text(&output.stderr).contains("would name the interface of its queries Jobs"),
        "{}",
        text(&output.stderr)
    );
    std::fs::remove_dir_all(dir).unwrap();
}
