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
    let output = pgc(&["fmt"], "SELECT 1;\nSELECT FROM WHERE;\n");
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
