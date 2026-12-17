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
        "CREATE TABLE users (id serial PRIMARY KEY);\nGRANT SELECT ON users TO public;\n",
    );
    assert!(output.status.success());
    assert_eq!(
        text(&output.stdout),
        "schema public\n  table     users         1 column, pk (id)\n  sequence  users_id_seq  owned by users.id\n\n\
         1 table, 0 views, 0 types, 0 functions\n"
    );
    assert_eq!(
        text(&output.stderr),
        "note: ignored 1 statement (-v lists them):\n     1  privileges are not part of the schema model\n"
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
    let go = std::fs::read_to_string(dir.join("internal/store/queries.go")).unwrap();
    assert!(go.contains("package store\n"), "{go}");
    assert!(go.contains("const getPerson = `SELECT id, name, mood FROM people WHERE id = $1`"), "{go}");
    assert!(go.contains("\tMood *Mood\n"), "{go}");
    assert!(go.contains("\tMoodHappy Mood = \"happy\"\n"), "{go}");
    assert!(
        go.contains("func (q *Queries) Rename(ctx context.Context, name string, id int64) (int64, error) {"),
        "{go}"
    );

    let output = pgc_in(&dir, &["query", "py"]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    let py = std::fs::read_to_string(dir.join("db/queries.py")).unwrap();
    assert!(py.contains("class Mood(enum.StrEnum):"), "{py}");
    assert!(py.contains("    mood: Mood | None\n"), "{py}");
    assert!(py.contains("async def rename(conn: Connection, *, name: str, id: int) -> int:"), "{py}");
    assert!(py.contains("mood=None if r[2] is None else Mood(r[2])"), "{py}");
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
    assert!(!dir.join("db/queries.go").exists(), "nothing is written on errors");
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
    assert_eq!(text(&check.stdout), "db/schema.sql\ndb/queries/q.sql\n");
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
