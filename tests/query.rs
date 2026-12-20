//! Types of query parameters and results, from the schema model alone.

use pgc::query::{Analysis, Type, analyze};
use pgc::schema::Catalog;

const SCHEMA: &str = "
CREATE TYPE status AS ENUM ('active', 'banned');
CREATE DOMAIN email AS text CHECK (VALUE LIKE '%@%');
CREATE TABLE users (
    id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    email email NOT NULL UNIQUE,
    name text,
    status status NOT NULL DEFAULT 'active',
    tags text[] NOT NULL DEFAULT '{}',
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE orders (
    id serial PRIMARY KEY,
    user_id bigint NOT NULL REFERENCES users,
    total numeric(10, 2) NOT NULL,
    note text,
    meta jsonb
);
CREATE VIEW user_totals AS
    SELECT u.id, u.email, sum(o.total) AS total FROM users u LEFT JOIN orders o ON o.user_id = u.id GROUP BY u.id;
CREATE FUNCTION order_count(uid bigint) RETURNS int LANGUAGE sql STRICT AS 'SELECT count(*)::int FROM orders WHERE user_id = uid';
";

fn analysis(sql: &str) -> Analysis {
    let mut catalog = Catalog::new();
    catalog.apply_all(&pgc::parse(SCHEMA).unwrap()).unwrap();
    let statements = pgc::parse(sql).unwrap();
    analyze(&catalog, &statements[0]).unwrap_or_else(|e| panic!("{} at {:?}: {sql}", e.message, e.span))
}

fn error(sql: &str) -> String {
    let mut catalog = Catalog::new();
    catalog.apply_all(&pgc::parse(SCHEMA).unwrap()).unwrap();
    let statements = pgc::parse(sql).unwrap();
    analyze(&catalog, &statements[0]).expect_err(sql).message
}

/// Columns as `name type` with `?` for nullable ones.
fn columns(sql: &str) -> Vec<String> {
    analysis(sql)
        .columns
        .iter()
        .map(|c| format!("{} {}{}", c.name, c.ty, if c.nullable { "?" } else { "" }))
        .collect()
}

fn params(sql: &str) -> Vec<String> {
    analysis(sql)
        .params
        .iter()
        .map(|p| {
            format!("{} {}{}", p.name.as_deref().unwrap_or("_"), p.ty, if p.nullable { "?" } else { "" })
        })
        .collect()
}

#[test]
fn columns_come_from_tables() {
    assert_eq!(
        columns("SELECT * FROM users"),
        [
            "id int8",
            "email text",
            "name text?",
            "status public.status",
            "tags text[]",
            "created_at timestamptz"
        ]
    );
    assert_eq!(
        columns("SELECT u.id, o.total FROM users u JOIN orders o ON o.user_id = u.id"),
        ["id int8", "total numeric"]
    );
    assert_eq!(
        columns("SELECT u.id, o.total FROM users u LEFT JOIN orders o ON o.user_id = u.id"),
        ["id int8", "total numeric?"]
    );
    assert_eq!(
        columns("SELECT o.id, u.name FROM users u RIGHT JOIN orders o ON o.user_id = u.id"),
        ["id int4", "name text?"]
    );
    assert_eq!(columns("SELECT * FROM user_totals"), ["id int8", "email text", "total numeric?"]);
    let enum_type = &analysis("SELECT status FROM users").columns[0].ty;
    assert!(matches!(enum_type, Type::Enum { labels, .. } if labels == &["active", "banned"]));
}

#[test]
fn expressions() {
    assert_eq!(
        columns(
            "SELECT count(*), sum(total), max(total), avg(total), coalesce(note, ''), lower(note),
                    orders.id + 1 AS next, total * 2 AS double, now() - interval '1 day' AS yesterday,
                    created_at::date AS day, meta ->> 'k' AS k, exists (SELECT 1 FROM users) AS any,
                    CASE WHEN total > 10 THEN 'big' ELSE 'small' END AS size, order_count(user_id) AS n
             FROM orders JOIN users ON users.id = orders.user_id GROUP BY orders.id, users.created_at"
        ),
        [
            "count int8",
            "sum numeric?",
            "max numeric?",
            "avg numeric?",
            "coalesce text",
            "lower text?",
            "next int4",
            "double numeric",
            "yesterday timestamptz",
            "day date",
            "k text?",
            "any bool",
            "size text",
            "n int4"
        ]
    );
    // Overrides: `!` is never null, `?` may be.
    assert_eq!(
        columns(r#"SELECT max(id) AS "top!", id AS "maybe?" FROM users"#),
        ["top int8", "maybe int8?"]
    );
}

#[test]
fn parameters_are_typed_by_their_use() {
    assert_eq!(
        params("SELECT id FROM users WHERE email = $1 AND created_at > $2"),
        ["email text", "created_at timestamptz"]
    );
    assert_eq!(
        params("SELECT id FROM users WHERE id = ANY($1) LIMIT $2 OFFSET $3"),
        ["ids int8[]", "limit int8", "offset int8"]
    );
    assert_eq!(
        params("INSERT INTO users (email, name, status) VALUES ($1, $2, $3) RETURNING id"),
        ["email text", "name text?", "status public.status"]
    );
    assert_eq!(
        params("UPDATE orders SET note = $2, total = total + $3 WHERE id = $1"),
        ["id int4", "note text?", "total numeric"]
    );
    assert_eq!(
        params("DELETE FROM orders WHERE user_id = $1 AND note LIKE $2"),
        ["user_id int8", "note_pattern text"]
    );
    // NULL makes sense: optional filters.
    assert_eq!(params("SELECT id FROM users WHERE ($1::text IS NULL OR name = $1)"), ["name text?"]);
    assert_eq!(params("SELECT order_count($1)"), ["uid int8"]);
    assert_eq!(
        params("SELECT id FROM users WHERE created_at > now() - $1"),
        ["interval"].map(|t| format!("_ {t}"))
    );
}

#[test]
fn statements_return_what_they_return() {
    assert_eq!(
        columns("INSERT INTO orders (user_id, total) VALUES ($1, $2) RETURNING id, note"),
        ["id int4", "note text?"]
    );
    assert!(columns("DELETE FROM orders WHERE id = $1").is_empty());
    assert_eq!(
        columns(
            "WITH big AS (SELECT user_id, total FROM orders WHERE total > 100) SELECT user_id, total FROM big"
        ),
        ["user_id int8", "total numeric"]
    );
    assert_eq!(columns("SELECT id FROM users UNION SELECT user_id FROM orders ORDER BY id"), ["id int8"]);
    assert_eq!(columns("SELECT t FROM unnest($1::text[]) AS t"), ["t text?"]);
    assert_eq!(
        columns("INSERT INTO users (email) VALUES ($1) ON CONFLICT (email) DO UPDATE SET name = excluded.name RETURNING *")
            .len(),
        6
    );
}

#[test]
fn errors_say_what_to_do() {
    assert!(error("SELECT $1").contains("add a cast, such as $1::text"), "{}", error("SELECT $1"));
    assert!(error("SELECT nope FROM users").contains("column nope does not exist"));
    assert!(error("SELECT id FROM users, orders").contains("ambiguous"));
    assert!(
        error("SELECT mystery(id)::text FROM users")
            .contains("function mystery is neither a PostgreSQL function nor defined in the schema files"),
        "a cast does not make a misspelled name pass"
    );
    assert!(
        error("SELECT pg_get_serial_sequenc('users', 'id')::text")
            .contains("did you mean pg_get_serial_sequence?")
    );
    let unknown = error("SELECT pg_size_pretty(1::int8)");
    assert!(unknown.contains("does not know the result type of pg_size_pretty(); add a cast"), "{unknown}");
    assert!(error("SELECT * FROM nothing").contains("relation nothing does not exist"));
}

#[test]
fn casts_type_the_functions_pgc_does_not_know() {
    // A PostgreSQL function pgc has no type for: the cast says it, and
    // whether it is NULL is not known.
    assert_eq!(columns("SELECT pg_size_pretty(1::int8)::text AS size"), ["size text?"]);
    assert_eq!(columns("SELECT pg_size_pretty(1::int8)::text AS \"size!\""), ["size text"]);
    assert_eq!(columns("SELECT length(pg_size_pretty(1::int8)::text) AS n"), ["n int4?"]);
    // Only a cast directly on the call: a comparison says nothing of its type.
    assert!(error("SELECT id FROM users WHERE name = pg_size_pretty(1::int8)").contains("does not know"));
    assert_eq!(
        columns(
            "SELECT nextval(pg_get_serial_sequence('users', 'id')) AS id, pg_get_serial_sequence('users', 'id') AS seq"
        ),
        ["id int8", "seq text?"]
    );
}

#[test]
fn only_aliases_override_nullability() {
    // PostgreSQL names this column ?column?; its `?` is not an override.
    assert_eq!(columns("SELECT 1"), ["?column? int4"]);
    assert_eq!(columns("SELECT name AS \"name!\" FROM users"), ["name text"]);
    assert_eq!(columns("SELECT id AS \"id?\" FROM users"), ["id int8?"]);
    // Where the marks are, to send the SQL without them.
    let sql = "WITH c AS (SELECT count(*) AS \"k!\" FROM users) SELECT k AS \"k?\", 1 AS one FROM c";
    let marks: Vec<&str> = analysis(sql).marks.iter().map(|&end| &sql[end - 2..end]).collect();
    assert_eq!(marks.len(), 2);
    assert!(marks.iter().all(|m| *m == "!\"" || *m == "?\""), "{marks:?}");
}

#[test]
fn queries_that_always_return_one_row() {
    let one = |sql: &str| analysis(sql).one_row;
    assert!(one("SELECT count(*) FROM users WHERE name = $1"));
    assert!(one("SELECT max(total), min(total) FROM orders"));
    assert!(one("SELECT now()"));
    assert!(one("INSERT INTO users (email) VALUES ($1) RETURNING id"));
    assert!(one(
        "INSERT INTO users (email) VALUES ($1) ON CONFLICT (email) DO UPDATE SET name = 'x' RETURNING id"
    ));
    assert!(!one("SELECT 1 WHERE $1::bool"));
    assert!(!one("SELECT count(*) FROM users GROUP BY status"));
    assert!(!one("SELECT count(*) FROM users LIMIT 1 OFFSET 1"));
    assert!(!one("SELECT id FROM users WHERE id = $1"));
    assert!(!one("SELECT id, (SELECT count(*) FROM orders) FROM users"));
    assert!(!one("SELECT count(*) OVER () FROM users"));
    assert!(!one("INSERT INTO users (email) VALUES ($1) ON CONFLICT DO NOTHING RETURNING id"));
    assert!(!one("INSERT INTO users (email) SELECT email FROM users RETURNING id"));
    assert!(!one("UPDATE users SET name = 'x' WHERE id = $1 RETURNING id"));
}

const EXTENSIONS: &str = "
create extension citext;
create extension ltree;
create extension hstore;
create extension pg_trgm;
create extension pgcrypto;
create table people (
    id bigint primary key,
    email citext not null,
    path ltree not null,
    attrs hstore,
    name text not null,
    password_hash text not null
);
";

fn with_extensions(sql: &str) -> Result<Analysis, String> {
    let mut catalog = Catalog::new();
    catalog.apply_all(&pgc::parse(EXTENSIONS).unwrap()).unwrap();
    let statements = pgc::parse(sql).unwrap();
    analyze(&catalog, &statements[0]).map_err(|e| e.message)
}

fn described(analysis: &Analysis) -> (Vec<String>, Vec<String>) {
    let show = |ty: &Type, nullable: bool| format!("{ty}{}", if nullable { "?" } else { "" });
    (
        analysis.params.iter().map(|p| show(&p.ty, p.nullable)).collect(),
        analysis.columns.iter().map(|c| format!("{} {}", c.name, show(&c.ty, c.nullable))).collect(),
    )
}

#[test]
fn extension_types_functions_and_operators() {
    let cases = [
        (
            "select email, path from people where email = $1",
            vec!["citext"],
            vec!["email citext", "path ltree"],
        ),
        ("select nlevel(path) as depth from people where path <@ $1", vec!["ltree"], vec!["depth int4"]),
        ("select id from people where path ~ $1", vec!["lquery"], vec!["id int8"]),
        (
            "select attrs -> $1 as v, attrs ? $1 as has from people",
            vec!["text"],
            vec!["v text?", "has bool?"],
        ),
        (
            "select similarity(name, $1) as score, name <-> $1 as distance from people where name % $1",
            vec!["text"],
            vec!["score float4", "distance float4"],
        ),
        (
            "select id from people where password_hash = crypt($1, password_hash)",
            vec!["text"],
            vec!["id int8"],
        ),
        ("select akeys(attrs) as keys from people", vec![], vec!["keys text[]?"]),
    ];
    for (sql, params, columns) in cases {
        let analysis = with_extensions(sql).unwrap_or_else(|e| panic!("{e}: {sql}"));
        let (p, c) = described(&analysis);
        assert_eq!(
            (p, c),
            (params.iter().map(|s| s.to_string()).collect(), columns.iter().map(|s| s.to_string()).collect()),
            "{sql}"
        );
    }
}

#[test]
fn extension_functions_need_the_extension() {
    let message = error("select uuid_generate_v4() as id");
    assert!(message.contains("uuid_generate_v4() comes from the uuid-ossp extension"), "{message}");
    assert!(message.contains("create extension \"uuid-ossp\";"), "{message}");
    let message = error("select id from users where name % $1");
    assert!(message.contains("pg_trgm"), "{message}");
}
