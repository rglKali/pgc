//! Migrations checked on a real PostgreSQL. For each pair of schemas in
//! tests/pg (NAME.old.sql and NAME.new.sql), both ways, and for the
//! regression schema from and to nothing: migrate a database from one to the
//! other with pgc, and compare its pg_dump with a database made from the
//! target directly. Also checks that one `pgc schema gen` makes the whole
//! change, and that `drift` finds nothing right after `apply`.
//!
//! The model can be wrong in the same way on both sides, which tests/diff.rs
//! cannot see: PostgreSQL is the judge here, and the dumps are compared as
//! it writes them, not through pgc's parser.
//!
//!   PG_BIN=/path/to/postgresql/18/bin cargo test --test pg -- --ignored --nocapture
//!
//! - `PG_CHECK=columns,grants`: only those pairs, and not the regression schema.
//! - Pairs named in tests/pg/one-way are only checked forwards.
//! - Where tests/pg/NAME.known exists, the dumps must differ by exactly its
//!   lines: known gaps, written down so that new ones still fail.
//! - `PG_CHECK_FALLBACK=1` also shows how far `drift` without a record (the
//!   dump against the replayed migrations) is from exact.
//! - `PG_CHECK_LINES=N` shows N lines of each difference (30 by default).
//! - `PG_CHECK_ACCEPT=1` writes the differences it finds to the `.known` file
//!   of each check that has one: for a gap that changed. Review the diff.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

use common::{Cluster, TempDir, pgc, run};

#[test]
#[ignore = "needs PostgreSQL: PG_BIN=... cargo test --test pg -- --ignored"]
fn migrations_on_postgres() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/pg");
    let cluster = Cluster::start("pg");
    // The roles that the schemas in tests/pg grant to: roles belong to the server.
    let output = cluster.psql("postgres", &["-c", "create role app", "-c", "create role ro"]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let work = TempDir::new("pg-work");
    let one_way = std::fs::read_to_string(root.join("one-way")).unwrap_or_default();

    let chosen: Vec<String> = std::env::var("PG_CHECK")
        .unwrap_or_default()
        .split([',', ' '])
        .filter(|n| !n.is_empty())
        .map(String::from)
        .collect();
    let names: Vec<String> = if chosen.is_empty() {
        let mut names: Vec<String> = std::fs::read_dir(&root)
            .unwrap()
            .filter_map(|e| e.ok()?.file_name().to_str()?.strip_suffix(".old.sql").map(String::from))
            .collect();
        names.sort();
        names
    } else {
        chosen.clone()
    };

    let mut failed = Vec::new();
    let mut check = |name: &str, from: &Path, to: &Path, known: Option<PathBuf>| {
        let result = check(&cluster, &work.0, from, to, known.as_deref());
        match &result {
            Ok(note) => println!("{name:<28} ok ({note})"),
            Err(problem) => {
                println!("{name:<28} {problem}");
                failed.push(name.to_string());
            }
        }
    };
    for name in &names {
        let (old, new) = (root.join(format!("{name}.old.sql")), root.join(format!("{name}.new.sql")));
        assert!(old.is_file() && new.is_file(), "tests/pg has no pair {name}");
        let known = Some(root.join(format!("{name}.known"))).filter(|k| k.is_file());
        check(name, &old, &new, known);
        if !one_way.lines().any(|l| l.trim() == name) {
            check(&format!("{name} (back)"), &new, &old, None);
        }
    }
    if chosen.is_empty() {
        let empty = work.0.join("empty.sql");
        std::fs::write(&empty, "").unwrap();
        let regression = root.join("regression.sql");
        check("regression", &empty, &regression, Some(root.join("regression.known")));
        check("regression (back)", &regression, &empty, None);
    }
    assert!(failed.is_empty(), "failed: {}", failed.join(", "));
}

/// Migrates database `a` from `from` to `to` with pgc, makes database `b`
/// from `to` directly, and compares their dumps. Says how it went.
fn check(
    cluster: &Cluster,
    work: &Path,
    from: &Path,
    to: &Path,
    known: Option<&Path>,
) -> Result<String, String> {
    let project = work.join("project");
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(project.join("db/migrations")).unwrap();
    std::fs::copy(from, project.join("db/migrations/1_from.sql")).unwrap();
    std::fs::copy(to, project.join("db/schema.sql")).unwrap();
    cluster.fresh(&["a", "b"]);
    let url = cluster.url("a");
    let pgc = |args: &[&str]| pgc(&project).args(args).env("PGC_DATABASE_URL", &url).output().unwrap();
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();

    let generated = pgc(&["schema", "gen", "change"]);
    let warnings = text(&generated.stderr);
    if !generated.status.success() {
        return Err(format!("gen failed\n{warnings}"));
    }
    // The check reviews the migration: by comparing what it makes.
    for entry in std::fs::read_dir(project.join("db/migrations")).unwrap() {
        let path = entry.unwrap().path();
        if path.to_string_lossy().ends_with(".up.sql") {
            let sql = std::fs::read_to_string(&path).unwrap();
            let reviewed: String =
                sql.lines().filter(|l| !l.starts_with("-- pgc:review")).map(|l| format!("{l}\n")).collect();
            std::fs::write(&path, reviewed).unwrap();
        }
    }
    let steps: [(&[&str], &str); 3] = [
        (&["schema", "check"], "one gen is not enough"),
        (&["schema", "apply"], "apply failed"),
        (&["schema", "drift"], "drift right after apply"),
    ];
    for (args, problem) in steps {
        let output = pgc(args);
        if !output.status.success() {
            return Err(format!("{problem}\n{}{}", text(&output.stderr), text(&output.stdout)));
        }
    }
    if std::env::var_os("PG_CHECK_FALLBACK").is_some() {
        let _ = cluster.psql("a", &["-c", "drop table pgc.snapshots"]);
        let output = pgc(&["schema", "drift"]);
        if !output.status.success() {
            let sql = text(&output.stdout);
            println!("  fallback drift: {} statements", sql.matches(';').count());
            sql.lines().filter(|l| !l.starts_with("  ")).take(lines()).for_each(|l| println!("  {l}"));
        }
    }
    let to_path = to.to_string_lossy().into_owned();
    let output = cluster.psql("b", &["-f", &to_path]);
    if !output.status.success() {
        return Err(format!("the target does not load\n{}", text(&output.stderr)));
    }

    let (wanted, migrated) = (normalize(&dump(cluster, "b")), normalize(&dump(cluster, "a")));
    let differences: Vec<String> = similar::TextDiff::from_lines(&wanted, &migrated)
        .iter_all_changes()
        .filter_map(|change| {
            let sign = match change.tag() {
                similar::ChangeTag::Delete => '-',
                similar::ChangeTag::Insert => '+',
                similar::ChangeTag::Equal => return None,
            };
            Some(format!("{sign}{}", change.value().trim_end_matches('\n')))
        })
        .collect();
    let expected: Vec<String> = known
        .map(|k| std::fs::read_to_string(k).unwrap().lines().map(String::from).collect())
        .unwrap_or_default();
    let mut note = format!("{} warnings", warnings.matches("warning").count());
    if !expected.is_empty() {
        note.push_str(&format!(", {} known lines", expected.len()));
    }
    if differences == expected {
        return Ok(note);
    }
    if let Some(known) = known
        && std::env::var_os("PG_CHECK_ACCEPT").is_some()
    {
        std::fs::write(known, differences.iter().map(|l| format!("{l}\n")).collect::<String>()).unwrap();
        return Ok(format!("{note}; wrote {}", known.display()));
    }
    let mut out = "dumps differ (- wanted, + migrated; > not known, < known but gone)".to_string();
    let (expected, differences): (Vec<&str>, Vec<&str>) =
        (expected.iter().map(String::as_str).collect(), differences.iter().map(String::as_str).collect());
    let shown = similar::TextDiff::from_slices(&expected, &differences);
    for change in shown.iter_all_changes().filter(|c| c.tag() != similar::ChangeTag::Equal).take(lines()) {
        let mark = if change.tag() == similar::ChangeTag::Insert { '>' } else { '<' };
        out.push_str(&format!("\n{mark} {}", change.value()));
    }
    Err(out)
}

fn lines() -> usize {
    std::env::var("PG_CHECK_LINES").ok().and_then(|n| n.parse().ok()).unwrap_or(30)
}

fn dump(cluster: &Cluster, database: &str) -> String {
    let output = run(Command::new(cluster.bin.join("pg_dump"))
        .args(["-s", "-O", "--exclude-schema=pgc", "-d"])
        .arg(cluster.url(database)));
    String::from_utf8(output.stdout).unwrap()
}

/// `pg_dump --schema-only` output in an order of its own, so that two dumps
/// of the same schema compare equal. Sorts the dump's objects, and the lines
/// of `create table` bodies, because a migrated table has its new columns at
/// the end. Sorts each object's grants too: pg_dump writes them in the order
/// they were made.
fn normalize(dump: &str) -> String {
    let text: String = dump
        .split_inclusive('\n')
        .filter(|line| !line.starts_with("\\restrict") && !line.starts_with("\\unrestrict"))
        .collect();
    // Each object starts with a comment: `--`, then `-- Name: ...`. What
    // comes before the first is the dump's header.
    let mut blocks: Vec<String> =
        text.split("\n--\n-- Name: ").skip(1).map(|b| format!("Name: {b}")).map(|b| sort_table(&b)).collect();
    for block in &mut blocks {
        *block = sort_acl(block.trim());
    }
    blocks.sort();
    blocks.join("\n\n") + "\n"
}

/// The lines of a `create table` body, sorted, without their commas.
fn sort_table(block: &str) -> String {
    let lines: Vec<&str> = block.split('\n').collect();
    let Some(start) = lines.iter().position(|l| {
        (l.starts_with("CREATE TABLE ") || l.starts_with("CREATE UNLOGGED TABLE ")) && l.ends_with('(')
    }) else {
        return block.to_string();
    };
    let Some(end) = lines[start + 1..].iter().position(|l| l.starts_with(')') && l.ends_with(';')) else {
        return block.to_string();
    };
    let end = start + 1 + end;
    let mut body: Vec<&str> = lines[start + 1..end]
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.trim_end_matches(','))
        .collect();
    body.sort();
    let mut out: Vec<&str> = lines[..=start].to_vec();
    out.extend(body);
    out.extend(&lines[end..]);
    out.join("\n")
}

/// The grants and revokes of an object, sorted.
fn sort_acl(block: &str) -> String {
    if !block.split('\n').next().unwrap_or("").contains("; Type: ACL;") {
        return block.to_string();
    }
    let Some((head, body)) = block.split_once("\n--\n") else { return block.to_string() };
    let mut lines: Vec<&str> = body.split('\n').filter(|l| !l.trim().is_empty()).collect();
    lines.sort();
    format!("{head}\n--\n{}", lines.join("\n"))
}

/// tests/plpgsql/valid.sql is what pgc must accept, since PostgreSQL does:
/// it must hold only what PostgreSQL creates, with bodies checked.
#[test]
#[ignore = "needs PostgreSQL: PG_BIN=... cargo test --test pg -- --ignored"]
fn plpgsql_fixture_is_valid_on_postgres() {
    let cluster = Cluster::start("pg-plpgsql");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/plpgsql/valid.sql");
    let fixture = fixture.to_string_lossy();
    let output = cluster.psql("postgres", &["-c", "set check_function_bodies = on", "-f", &fixture]);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
}

/// Each query of tests/pg/queries and tests/codegen, prepared on PostgreSQL.
/// A query that pgc accepts must prepare, with the types pgc gives its
/// parameters and columns. One marked `-- postgres refuses` must be refused
/// by both: PostgreSQL decides, as pgc means to.
#[test]
#[ignore = "needs PostgreSQL: PG_BIN=... cargo test --test pg -- --ignored"]
fn queries_on_postgres() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let cluster = Cluster::start("pg-queries");
    let work = TempDir::new("pg-queries-work");
    let mut failures = Vec::new();
    let mut count = 0;
    for fixture in [root.join("tests/pg/queries"), root.join("tests/codegen")] {
        cluster.fresh(&["q"]);
        let schema = fixture.join("schema.sql");
        let output = cluster.psql("q", &["-f", &schema.to_string_lossy(), "-c", TYPE_NAME]);
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        let mut files = Vec::new();
        query_files(&fixture, &mut files);
        for file in files {
            let text = std::fs::read_to_string(&file).unwrap();
            for block in text.split("\n-- name: ").skip(1) {
                let block = format!("-- name: {block}");
                let name = block.split_whitespace().nth(2).unwrap_or("?").to_string();
                let refuses = block.lines().any(|line| line.trim() == "-- postgres refuses");
                count += 1;
                if let Some(failure) = query_on_postgres(&cluster, &work.0, &schema, &block, refuses) {
                    failures.push(format!("{name} ({}): {failure}", file.display()));
                }
            }
        }
    }
    println!("{count} queries prepared on PostgreSQL");
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// `pgc_test.name(regtype)`: a type as pgc writes it, `int8`, `text[]` or
/// `public.status`. Types of extensions go without their schema, as pgc has
/// them.
const TYPE_NAME: &str = "create schema pgc_test;
create function pgc_test.plain(t oid) returns boolean language sql as $$
    select exists (select from pg_depend where classid = 'pg_type'::regclass and objid = t and deptype = 'e')
$$;
create function pgc_test.name(t regtype) returns text language sql as $$
    select case when e.oid is not null
        then case when en.nspname = 'pg_catalog' or pgc_test.plain(e.oid) then e.typname
            else en.nspname || '.' || e.typname end || '[]'
        else case when n.nspname = 'pg_catalog' or pgc_test.plain(y.oid) then y.typname
            else n.nspname || '.' || y.typname end
    end
    from pg_type as y
    join pg_namespace as n on n.oid = y.typnamespace
    left join pg_type as e on e.oid = y.typelem and y.typcategory = 'A'
    left join pg_namespace as en on en.oid = e.typnamespace
    where y.oid = t
$$;";

fn query_files(dir: &Path, files: &mut Vec<PathBuf>) {
    let dir = if dir.join("queries").is_dir() && !dir.ends_with("queries") {
        dir.join("queries")
    } else {
        dir.to_path_buf()
    };
    let mut entries: Vec<PathBuf> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            query_files(&path, files);
        } else if path.extension().is_some_and(|e| e == "sql")
            && path.file_name() != Some("schema.sql".as_ref())
        {
            files.push(path);
        }
    }
}

/// What is wrong with one query, if anything.
fn query_on_postgres(
    cluster: &Cluster,
    work: &Path,
    schema: &Path,
    block: &str,
    refuses: bool,
) -> Option<String> {
    let project = work.join("project");
    let _ = std::fs::remove_dir_all(&project);
    std::fs::create_dir_all(project.join("db/queries")).unwrap();
    std::fs::copy(schema, project.join("db/schema.sql")).unwrap();
    std::fs::write(project.join("db/queries/q.sql"), block).unwrap();
    let output = pgc(&project).args(["query", "check", "--format", "json"]).output().unwrap();
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let accepted = json["ok"] == true;
    let sql = match json["queries"][0]["sql"].as_str() {
        Some(sql) => sql.to_string(),
        None => numbered(block),
    };
    let types = |list: &serde_json::Value| -> String {
        list.as_array()
            .into_iter()
            .flatten()
            .map(|v| v["type"].as_str().unwrap_or("?"))
            .collect::<Vec<_>>()
            .join(",")
    };
    // PostgreSQL prepares only queries: `notify` and `listen` are run.
    let first = sql.split_whitespace().next().unwrap_or("").to_lowercase();
    let run = matches!(first.as_str(), "notify" | "listen");
    let prepare = if run { sql.clone() } else { format!("prepare p as {sql}") };
    let prepared = cluster.psql(
        "q",
        &[
            "-At",
            "-c",
            &prepare,
            "-c",
            "select array_to_string(array(select pgc_test.name(t) from unnest(parameter_types) with ordinality \
             as u(t, i) order by i), ','), array_to_string(array(select pgc_test.name(t) from \
             unnest(coalesce(result_types, '{}')) with ordinality as u(t, i) order by i), ',') \
             from pg_prepared_statements where name = 'p'",
        ],
    );
    let postgres_error = String::from_utf8_lossy(&prepared.stderr).lines().next().unwrap_or("").to_string();
    let message = |json: &serde_json::Value| {
        json["messages"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|m| m["level"] == "error")
            .map(|m| m["message"].as_str().unwrap_or("").to_string())
            .collect::<Vec<_>>()
            .join("; ")
    };
    match (refuses, accepted, prepared.status.success()) {
        (true, _, true) => Some("marked `postgres refuses`, but PostgreSQL prepares it".into()),
        (true, true, false) => Some(format!("pgc accepts it, but PostgreSQL says: {postgres_error}")),
        (true, false, false) => None,
        (false, false, _) => Some(format!("pgc refuses it: {}", message(&json))),
        (false, true, false) => Some(format!("pgc accepts it, but PostgreSQL says: {postgres_error}")),
        (false, true, true) => {
            let line = if run {
                "|".to_string()
            } else {
                String::from_utf8_lossy(&prepared.stdout).trim().to_string()
            };
            let (params, columns) = line.split_once('|').unwrap_or((&line, ""));
            let query = &json["queries"][0];
            let (ours, our_columns) = (types(&query["params"]), types(&query["columns"]));
            (params != ours || columns != our_columns).then(|| {
                format!("PostgreSQL types ({params}) -> ({columns}), pgc ({ours}) -> ({our_columns})")
            })
        }
    }
}

/// The query with `$1` for each `@name`, for a query pgc refused.
fn numbered(block: &str) -> String {
    let body: String =
        block.lines().filter(|l| !l.trim_start().starts_with("--")).collect::<Vec<_>>().join("\n");
    let mut names: Vec<String> = Vec::new();
    let mut out = String::new();
    let mut chars = body.trim().trim_end_matches(';').chars().peekable();
    while let Some(c) = chars.next() {
        if c == '@' && chars.peek().is_some_and(|c| c.is_ascii_alphabetic()) {
            let mut name = String::new();
            while let Some(&c) = chars.peek().filter(|c| c.is_ascii_alphanumeric() || **c == '_') {
                name.push(c);
                chars.next();
            }
            let number = names.iter().position(|n| *n == name).unwrap_or_else(|| {
                names.push(name);
                names.len() - 1
            }) + 1;
            out.push_str(&format!("${number}"));
        } else {
            out.push(c);
        }
    }
    out
}
