//! Printing the syntax tree as SQL.

use pgc::{parse, parse_expr, to_sql};

/// Checks the exact output, and that it parses to the same tree.
#[track_caller]
fn prints(sql: &str, expected: &str) {
    let statements = parse(sql).unwrap_or_else(|error| panic!("{sql}: {error}"));
    let printed = to_sql(&statements);
    assert_eq!(printed.trim_end_matches(";\n"), expected);
    assert_eq!(parse(&printed).unwrap(), statements, "{printed}");
}

#[track_caller]
fn unchanged(sql: &str) {
    prints(sql, sql);
}

#[track_caller]
fn prints_expr(sql: &str, expected: &str) {
    let expr = parse_expr(sql).unwrap_or_else(|error| panic!("{sql}: {error}"));
    let printed = expr.to_string();
    assert_eq!(printed, expected);
    assert_eq!(parse_expr(&printed).unwrap(), expr, "{printed}");
}

#[test]
fn only_necessary_parentheses() {
    prints_expr("((a) + (b * c))", "a + b * c");
    prints_expr("(a + b) * c", "(a + b) * c");
    prints_expr("a - (b - c)", "a - (b - c)");
    prints_expr("(a OR b) AND NOT (c AND d)", "(a OR b) AND NOT (c AND d)");
    prints_expr("(a = b) = c", "(a = b) = c");
    prints_expr("(-1)::int", "(-1)::integer");
    prints_expr("-1::int", "-1::integer");
    prints_expr("- (- a)", "-(-a)");
    prints_expr("a - -b", "a - -b");
    prints_expr("(a || b) COLLATE \"C\"", "(a || b) COLLATE \"C\"");
    prints_expr("a BETWEEN (b = c) AND d", "a BETWEEN (b = c) AND d");
    prints_expr("a OPERATOR(pg_catalog.+) (b + c)", "a OPERATOR(pg_catalog.+) b + c");
    prints_expr("(a).b", "(a).b");
    prints_expr("(a.b)[1]", "a.b[1]");
    prints_expr("(f(a))[1].x", "(f(a))[1].x");
    prints_expr("ROW(a, b) = (c, d)", "ROW(a, b) = (c, d)");
}

#[test]
fn names_are_quoted_when_needed() {
    prints_expr("\"a\"", "a");
    prints_expr("\"A b\"", "\"A b\"");
    prints_expr("\"q\"\"q\"", "\"q\"\"q\"");
    prints_expr("\"1a\"", "\"1a\"");
    prints_expr("\"é\"", "\"é\"");
    prints_expr("\"select\"", "\"select\"");
    prints_expr("name", "name");
    prints_expr("left(a, 1)", "left(a, 1)");
    prints_expr("position(a IN b)", "pg_catalog.position(b, a)");
    prints_expr("substring(a, 2)", "substring(a, 2)");
}

#[test]
fn strings() {
    prints_expr("E'it\\'s\\\\\\n'", "'it''s\\\n'");
    unchanged("DO $$ BEGIN END $$");
    prints("DO $x$ $$ $x$", "DO $body1$ $$ $body1$");
    prints("DO 'cost: 5$'", "DO $body1$cost: 5$$body1$");
}

#[test]
fn types() {
    for (sql, expected) in [
        ("int4", "int4"),
        ("pg_catalog.int4", "integer"),
        ("character varying(20)[]", "varchar(20)[]"),
        ("char", "char(1)"),
        ("\"char\"", "\"char\""),
        ("timestamptz", "timestamptz"),
        ("timestamp(3) with time zone", "timestamp(3) with time zone"),
        ("interval day to second(3)", "interval day to second(3)"),
        ("decimal(10, 2)", "numeric(10, 2)"),
        ("pg_catalog.bpchar", "pg_catalog.bpchar"),
    ] {
        prints_expr(&format!("a::{sql}"), &format!("a::{expected}"));
    }
}

#[test]
fn queries() {
    unchanged(
        "WITH a AS (SELECT 1) SELECT DISTINCT x AS y, t.* FROM a AS t LEFT JOIN b USING (id), \
         LATERAL f(x) WITH ORDINALITY AS g (e, n) WHERE x > 1 GROUP BY (x, y), ROLLUP (z) HAVING true \
         ORDER BY x DESC NULLS LAST LIMIT 10 OFFSET 5 FOR UPDATE SKIP LOCKED",
    );
    unchanged("SELECT 1 UNION (SELECT 2 UNION ALL SELECT 3)");
    unchanged("(SELECT 1 LIMIT 1) UNION SELECT 2");
    unchanged("SELECT FROM a JOIN (b JOIN c ON y) ON x");
    unchanged("SELECT sum(a) OVER (PARTITION BY b ROWS BETWEEN 1 PRECEDING AND CURRENT ROW)");
    prints("SELECT a b FROM c d OFFSET 1 FETCH FIRST ROW ONLY", "SELECT a AS b FROM c AS d LIMIT 1 OFFSET 1");
}

#[test]
fn dml() {
    unchanged(
        "INSERT INTO t AS x (a, b[1]) VALUES ($1, DEFAULT) ON CONFLICT (lower(a)) DO UPDATE \
         SET a = excluded.a WHERE x.a > 0 RETURNING a AS id",
    );
    unchanged("UPDATE ONLY t SET (a, b) = (SELECT 1, 2) FROM u WHERE true RETURNING *");
    unchanged("DELETE FROM t USING u WHERE t.id = u.id");
    unchanged(
        "MERGE INTO t USING s ON a WHEN MATCHED AND b THEN DELETE WHEN NOT MATCHED THEN INSERT (a) VALUES (1)",
    );
}

#[test]
fn create_table() {
    prints(
        "create table if not exists s.t (id bigint generated always as identity primary key,
         n int default (1 + 1) not null, constraint u unique (n) include (id),
         foreign key (n) references o (id) on delete cascade) partition by range (n, (n + 1))",
        "CREATE TABLE IF NOT EXISTS s.t (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    n integer DEFAULT (1 + 1) NOT NULL,
    CONSTRAINT u UNIQUE (n) INCLUDE (id),
    FOREIGN KEY (n) REFERENCES o (id) ON DELETE CASCADE
) PARTITION BY RANGE (n, (n + 1))",
    );
    unchanged("CREATE TABLE p PARTITION OF t FOR VALUES FROM (minvalue) TO (10)");
    unchanged("CREATE TEMPORARY TABLE t ON COMMIT DROP AS SELECT 1 WITH NO DATA");
}

#[test]
fn other_ddl() {
    unchanged("CREATE UNIQUE INDEX i ON t USING btree (a DESC, lower(b), (a + 1)) WHERE a IS NOT NULL");
    // Window calls are not plain function calls.
    prints("CREATE INDEX ON t ((f(a) OVER w))", "CREATE INDEX ON t ((f(a) OVER w))");
    unchanged("CREATE TYPE mood AS ENUM ('sad', 'it''s ok')");
    unchanged("CREATE DOMAIN d AS text COLLATE \"C\" NOT NULL CHECK (value <> '')");
    unchanged("CREATE OR REPLACE VIEW v WITH (security_invoker = true) AS SELECT 1 WITH LOCAL CHECK OPTION");
    // A word in SET is the same as a string, and is printed as a word.
    prints(
        "CREATE FUNCTION f(a integer, OUT b text) RETURNS text LANGUAGE sql STABLE SET x = 'y' AS $$SELECT 1$$",
        "CREATE FUNCTION f(a integer, OUT b text) RETURNS text LANGUAGE sql STABLE SET x = y AS $$SELECT 1$$",
    );
    unchanged("SET search_path = public, 'Weird', ''");
    unchanged("CREATE TRIGGER t BEFORE INSERT OR UPDATE OF a ON b FOR EACH ROW EXECUTE FUNCTION f('x')");
    unchanged("CREATE POLICY p ON t AS RESTRICTIVE FOR SELECT TO PUBLIC USING (a = CURRENT_USER)");
    unchanged(
        "ALTER TABLE ONLY t ADD COLUMN a integer, ALTER COLUMN b TYPE bigint USING b::bigint, DROP COLUMN c CASCADE",
    );
    unchanged("ALTER TABLE t ALTER COLUMN a SET GENERATED ALWAYS SET CACHE 5 RESTART");
    unchanged("ALTER TYPE mood ADD VALUE IF NOT EXISTS 'meh' BEFORE 'ok'");
    unchanged("DROP FUNCTION IF EXISTS f(integer), g CASCADE");
    unchanged("COMMENT ON COLUMN s.t.c IS NULL");
    unchanged("GRANT SELECT (a), UPDATE ON TABLE t TO PUBLIC WITH GRANT OPTION");
    unchanged("ALTER DEFAULT PRIVILEGES IN SCHEMA s REVOKE ALL ON TABLES FROM bob");
}
