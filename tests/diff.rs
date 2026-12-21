//! Migrations between schemas: running the migration on the old schema must
//! give exactly the new one.

use pgc::schema::{Catalog, Migration};

fn catalog(sql: &str) -> Catalog {
    let mut catalog = Catalog::new();
    for statement in pgc::parse(sql).unwrap() {
        if let Err(error) = catalog.apply(&statement) {
            panic!("{error} in: {}", &sql[error.span.start..error.span.end]);
        }
    }
    catalog
}

/// The migration from `old` to `new`, checked to arrive at `new`, and to
/// leave nothing to do afterwards.
fn migrate(old: &str, new: &str) -> Migration {
    let (before, after) = (catalog(old), catalog(new));
    let migration = before.diff(&after);
    let sql = migration.to_sql();
    let mut migrated = before.clone();
    for statement in pgc::parse(&sql).unwrap_or_else(|e| panic!("{e:?} in:\n{sql}")) {
        if let Err(error) = migrated.apply(&statement) {
            panic!("{error} in:\n{sql}");
        }
    }
    let rest = migrated.diff(&after);
    assert!(
        rest.statements.is_empty(),
        "after:\n{sql}\nstill to do:\n{}\nmodel says:\n{}\nwanted:\n{}",
        rest.to_sql(),
        migrated.to_sql(),
        after.to_sql()
    );
    assert!(migrated == after, "migrated:\n{}\nwanted:\n{}", migrated.to_sql(), after.to_sql());
    migration
}

#[test]
fn no_changes_no_migration() {
    let sql = "CREATE TABLE t (id int PRIMARY KEY, name text NOT NULL); CREATE INDEX ON t (name);";
    assert!(migrate(sql, sql).is_empty());
    // Spelling and order do not matter.
    let other = "CREATE TABLE public.t (name TEXT NOT NULL, id INTEGER, CONSTRAINT t_pkey PRIMARY KEY (id));
                 CREATE INDEX t_name_idx ON t USING btree (name);";
    let other = other.replace("(name TEXT NOT NULL, id INTEGER", "(id INTEGER, name TEXT NOT NULL");
    assert!(migrate(sql, &other).is_empty());
}

#[test]
fn creates_and_drops_whole_objects() {
    let migration = migrate(
        "CREATE TABLE gone (id int); CREATE TYPE mood AS ENUM ('a');",
        "CREATE SCHEMA app; CREATE TYPE app.status AS ENUM ('on', 'off');
         CREATE TABLE app.t (id serial PRIMARY KEY, s app.status DEFAULT 'on');
         CREATE VIEW app.v AS SELECT id FROM app.t;
         CREATE FUNCTION app.f() RETURNS int LANGUAGE sql AS 'SELECT 1';",
    );
    let sql = migration.to_sql();
    assert!(
        sql.starts_with(
            "SET check_function_bodies = false;\nDROP TYPE public.mood;\nDROP TABLE public.gone;\n"
        ),
        "{sql}"
    );
    assert!(migration.warnings.iter().any(|w| w.contains("drops table public.gone")));
}

#[test]
fn columns() {
    let migration = migrate(
        "CREATE TABLE t (id int PRIMARY KEY, a text, b int NOT NULL DEFAULT 1, c int, old_name text);",
        "CREATE TABLE t (id bigint PRIMARY KEY, a text NOT NULL DEFAULT '', b int, c int GENERATED ALWAYS AS IDENTITY,
           new_name text, d int CHECK (d > 0) REFERENCES t);",
    );
    let warnings = migration.warnings.join("\n");
    assert!(warnings.contains("drops column public.t.old_name"), "{warnings}");
    assert!(warnings.contains("looks renamed to new_name"), "{warnings}");
    assert!(!warnings.contains("public.t.id"), "int to bigint loses nothing: {warnings}");
}

#[test]
fn type_changes_say_what_happens_to_the_values() {
    let migration = migrate(
        "CREATE TABLE t (a timestamp, b text, c bigint, d varchar(10));",
        "CREATE TABLE t (a timestamptz, b integer, c integer, d text);",
    );
    let sql = migration.to_sql();
    assert!(sql.contains("ALTER COLUMN b TYPE integer USING b::integer"), "{sql}");
    let warnings = migration.warnings.join("\n");
    assert!(warnings.contains("public.t.a becomes timestamp with time zone: the values are read as times in the session's TimeZone"), "{warnings}");
    assert!(
        warnings.contains("public.t.b becomes integer, which PostgreSQL only converts with the USING clause"),
        "{warnings}"
    );
    assert!(warnings.contains("public.t.c becomes integer: fails if a value is out of range"), "{warnings}");
    assert!(!warnings.contains("public.t.d"), "{warnings}");
}

#[test]
fn constraints_and_indexes() {
    migrate(
        "CREATE TABLE p (id int PRIMARY KEY, code text UNIQUE);
         CREATE TABLE t (id int PRIMARY KEY, p int REFERENCES p, x int CHECK (x > 0), y int);
         CREATE INDEX t_y ON t (y); CREATE INDEX t_x ON t (x);",
        "CREATE TABLE p (id int PRIMARY KEY, code text);
         CREATE TABLE t (id int PRIMARY KEY, p int REFERENCES p ON DELETE CASCADE, x int CHECK (x > 1), y int,
           UNIQUE (x, y));
         CREATE INDEX t_y ON t (y DESC); CREATE INDEX t_z ON t (x, y) WHERE y > 0;
         COMMENT ON CONSTRAINT t_x_check ON t IS 'positive';",
    );
}

#[test]
fn types_and_domains() {
    migrate(
        "CREATE TYPE e AS ENUM ('b', 'd'); CREATE TYPE c AS (x int, y int);
         CREATE DOMAIN pos AS int CHECK (VALUE > 0);",
        "CREATE TYPE e AS ENUM ('a', 'b', 'c', 'd', 'e'); CREATE TYPE c AS (x bigint, z text);
         CREATE DOMAIN pos AS int NOT NULL DEFAULT 1 CONSTRAINT pos_check CHECK (VALUE >= 1);
         CREATE TABLE t (e e, c c, p pos);",
    );
    // Reordering cannot be done with ALTER TYPE.
    let migration =
        catalog("CREATE TYPE e AS ENUM ('a', 'b');").diff(&catalog("CREATE TYPE e AS ENUM ('b', 'a');"));
    assert!(migration.statements.is_empty());
    assert!(migration.warnings.iter().any(|w| w.contains("Write this change by hand")));
}

#[test]
fn views_follow_what_they_use() {
    let migration = migrate(
        "CREATE TABLE t (id int, a int, b text);
         CREATE VIEW v1 AS SELECT id, a FROM t;
         CREATE VIEW v2 AS SELECT id FROM v1;
         CREATE VIEW other AS SELECT 1 AS one;",
        "CREATE TABLE t (id int, a bigint, b text);
         CREATE VIEW v1 AS SELECT id, a FROM t;
         CREATE VIEW v2 AS SELECT id FROM v1;
         CREATE VIEW other AS SELECT 1 AS one;",
    );
    let sql = migration.to_sql();
    // Views that use the column are dropped first and created afterwards.
    assert!(sql.starts_with("DROP VIEW public.v2;\nDROP VIEW public.v1;\n"), "{sql}");
    assert!(!sql.contains("other"), "{sql}");
}

#[test]
fn functions_triggers_policies() {
    migrate(
        "CREATE TABLE t (id int, owner text);
         CREATE FUNCTION f() RETURNS trigger LANGUAGE plpgsql AS 'BEGIN RETURN NEW; END';
         CREATE FUNCTION g(x int) RETURNS int LANGUAGE sql AS 'SELECT x';
         CREATE TRIGGER tr BEFORE INSERT ON t FOR EACH ROW EXECUTE FUNCTION f();
         CREATE POLICY p ON t USING (owner = current_user);",
        "CREATE TABLE t (id int, owner text);
         ALTER TABLE t ENABLE ROW LEVEL SECURITY;
         CREATE FUNCTION f() RETURNS trigger LANGUAGE plpgsql AS 'BEGIN NEW.id := 1; RETURN NEW; END';
         CREATE FUNCTION g(x int) RETURNS bigint LANGUAGE sql AS 'SELECT x::bigint';
         CREATE TRIGGER tr BEFORE INSERT OR UPDATE ON t FOR EACH ROW EXECUTE FUNCTION f();
         CREATE POLICY p ON t USING (owner = session_user);",
    );
}

/// A table's triggers and policies go with it, and keep the functions they
/// use until then, even functions made after the table; a function that
/// takes the table's row goes before it.
#[test]
fn tables_go_before_the_functions_of_their_triggers_and_policies() {
    let sql = "create schema mail;
         create table mail.jobs (id int, owner text);
         create function mail.describe(j mail.jobs) returns text language sql as 'select j.id::text';
         create function mail.notify() returns trigger language plpgsql as 'begin return new; end';
         create function public.mine(o text) returns boolean language sql as 'select o = current_user';
         create trigger jobs_notify after insert on mail.jobs for each row execute function mail.notify();
         create policy jobs_mine on mail.jobs using (mine(owner));";
    let down = migrate(sql, "").to_sql();
    let at = |s: &str| down.find(s).unwrap_or_else(|| panic!("no {s} in:\n{down}"));
    assert!(at("DROP TABLE mail.jobs") < at("DROP FUNCTION mail.notify"), "{down}");
    assert!(at("DROP TABLE mail.jobs") < at("DROP FUNCTION public.mine"), "{down}");
    assert!(at("DROP FUNCTION mail.describe") < at("DROP TABLE mail.jobs"), "{down}");
}

#[test]
fn partitions_and_sequences() {
    migrate(
        "CREATE TABLE m (at date, v int) PARTITION BY RANGE (at);
         CREATE TABLE m_2025 PARTITION OF m FOR VALUES FROM ('2025-01-01') TO ('2026-01-01');
         CREATE SEQUENCE s INCREMENT 2;",
        "CREATE TABLE m (at date, v int, w int) PARTITION BY RANGE (at);
         CREATE TABLE m_2025 PARTITION OF m FOR VALUES FROM ('2025-01-01') TO ('2026-01-01');
         CREATE TABLE m_2026 PARTITION OF m FOR VALUES FROM ('2026-01-01') TO ('2027-01-01');
         CREATE INDEX ON m (v);
         CREATE SEQUENCE s INCREMENT 5 CACHE 10;",
    );
}

#[test]
fn not_null_constraints() {
    migrate(
        "CREATE TABLE t (a int NOT NULL, b int CONSTRAINT b_set NOT NULL, c int, d int NOT NULL, e int);
         ALTER TABLE t ADD CONSTRAINT e_nn NOT NULL e NOT VALID;",
        "CREATE TABLE t (a int CONSTRAINT a_named NOT NULL, b int NOT NULL, c int CONSTRAINT c_set NOT NULL, d int,
           e int CONSTRAINT e_nn NOT NULL);
         COMMENT ON CONSTRAINT a_named ON t IS 'named';",
    );
    migrate(
        "CREATE TABLE t (a int NOT NULL, b int);",
        "CREATE TABLE t (a int, b int);
         ALTER TABLE t ADD CONSTRAINT a_nn NOT NULL a NOT VALID, ADD CONSTRAINT b_nn NOT NULL b NOT VALID;",
    );
}

#[test]
fn logged_and_unlogged_sequences() {
    migrate(
        "CREATE SEQUENCE s; CREATE UNLOGGED SEQUENCE u;
         CREATE TABLE t (a int GENERATED ALWAYS AS IDENTITY, b int);",
        "CREATE UNLOGGED SEQUENCE s INCREMENT 2; CREATE SEQUENCE u;
         CREATE TABLE t (a int GENERATED ALWAYS AS IDENTITY (INCREMENT 3), b int GENERATED BY DEFAULT AS IDENTITY);
         ALTER SEQUENCE t_a_seq SET UNLOGGED;",
    );
}

#[test]
fn serial_becomes_identity() {
    let migration = migrate(
        "CREATE TABLE t (id serial PRIMARY KEY, n int DEFAULT 1);",
        "CREATE TABLE t (id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, n int GENERATED BY DEFAULT AS IDENTITY);",
    );
    let sql = migration.to_sql();
    let position = |text: &str| sql.find(text).unwrap_or_else(|| panic!("no {text} in:\n{sql}"));
    // The default goes before its sequence, and before ADD GENERATED.
    assert!(position("ALTER COLUMN id DROP DEFAULT") < position("DROP SEQUENCE public.t_id_seq"), "{sql}");
    assert!(position("ALTER COLUMN n DROP DEFAULT") < position("ALTER COLUMN n ADD GENERATED"), "{sql}");
    assert!(migration.warnings.iter().any(|w| w.contains("setval(pg_get_serial_sequence('public.t', 'id')")));
}

#[test]
fn renamed_not_null_constraints_keep_their_comment() {
    migrate(
        "CREATE TABLE n (a int CONSTRAINT a_named NOT NULL); COMMENT ON CONSTRAINT a_named ON n IS 'named';",
        "CREATE TABLE n (a int NOT NULL);",
    );
}

#[test]
fn identity_becomes_serial() {
    migrate(
        "CREATE TABLE t (id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, n int GENERATED BY DEFAULT AS IDENTITY);",
        "CREATE TABLE t (id serial PRIMARY KEY, n int DEFAULT 1);",
    );
}

#[test]
fn attached_tables_get_the_parent_checks_first() {
    migrate(
        "CREATE TABLE p (a int, b int CHECK (b > 0)) PARTITION BY RANGE (a); CREATE TABLE p1 (a int, b int);",
        "CREATE TABLE p (a int, b int CHECK (b > 0)) PARTITION BY RANGE (a);
         CREATE TABLE p1 PARTITION OF p FOR VALUES FROM (0) TO (10);",
    );
}

#[test]
fn inherited_not_null_names_follow_postgres() {
    // Names as PostgreSQL 18 gives them, checked against pg_constraint.
    let sql = "CREATE TABLE g1 (a integer NOT NULL, b integer);
        CREATE TABLE p2 (a integer);
        CREATE TABLE p3 (a integer NOT NULL);
        CREATE TABLE gx3 (a integer NOT NULL, b integer) INHERITS (g1);
        CREATE TABLE c3 () INHERITS (p2, p3);
        CREATE TABLE k1 () INHERITS (g1);
        CREATE TABLE k2 (NOT NULL a) INHERITS (g1);
        CREATE TABLE k5 (a int CONSTRAINT mine NOT NULL) INHERITS (g1);";
    let model = catalog(sql);
    let name = |table: &str| {
        let table = model.table("public", table).unwrap();
        table.not_null_name(table.column("a").unwrap()).unwrap()
    };
    assert_eq!(name("gx3"), "gx3_a_not_null", "declared by the child");
    assert_eq!(name("c3"), "p3_a_not_null", "from the parent that has it");
    assert_eq!(name("k1"), "g1_a_not_null", "only inherited");
    assert_eq!(name("k2"), "k2_a_not_null", "NOT NULL a in the child");
    assert_eq!(name("k5"), "mine");
    migrate("", sql);
}

#[test]
fn partitions_without_their_parents_default() {
    migrate(
        "",
        "CREATE TABLE p (a int DEFAULT NULL, b int DEFAULT 1) PARTITION BY RANGE (b);
         CREATE TABLE p1 (a int, b int);
         ALTER TABLE ONLY p ATTACH PARTITION p1 FOR VALUES FROM (0) TO (10);",
    );
}

#[test]
fn identity_columns_keep_a_named_not_null() {
    migrate(
        "",
        "CREATE TABLE t (a bigint CONSTRAINT other_a_not_null NOT NULL);
         ALTER TABLE t ALTER COLUMN a ADD GENERATED ALWAYS AS IDENTITY;",
    );
}

#[test]
fn reads_a_schema_as_pg_dump_writes_it() {
    // pg_dump writes the casts PostgreSQL adds to defaults, and views with
    // qualified names under an empty search path.
    let files = "CREATE TYPE lang AS ENUM ('en', 'ru');
                 CREATE TABLE t (id int, lang lang NOT NULL DEFAULT 'en', meta jsonb DEFAULT '{}');
                 CREATE VIEW v AS SELECT id FROM public.t WHERE lang = 'en';";
    let dump = "SELECT pg_catalog.set_config('search_path', '', false);
                CREATE TYPE public.lang AS ENUM ('en', 'ru');
                CREATE TABLE public.t (id integer, lang public.lang DEFAULT 'en'::public.lang NOT NULL,
                    meta jsonb DEFAULT '{}'::jsonb);
                CREATE VIEW public.v AS SELECT id FROM public.t WHERE lang = 'en';";
    // The models remember different search paths, so only the diff is empty.
    let diff = catalog(files).diff(&catalog(dump));
    assert!(diff.statements.is_empty(), "{}", diff.to_sql());
    // A cast that changes the value stays.
    let other = files.replace("DEFAULT '{}'", "DEFAULT '{}'::json");
    assert!(!migrate(files, &other).is_empty());
}

#[test]
fn grants_and_revokes() {
    let base = "create schema s;
        create table s.t (id int primary key, a text, secret text);
        create view s.v as select id, a from s.t;
        create sequence s.q;
        create function s.f(x int) returns int language sql as 'select x';
        create type s.mood as enum ('a');";
    let granted = format!(
        "{base}
        grant usage on schema s to app, ro;
        grant select, insert, update, delete on s.t to app;
        grant select (id, a) on s.t to ro;
        grant update (a) on s.t to ro with grant option;
        grant select on s.v to ro;
        grant usage on sequence s.q to app;
        revoke execute on function s.f(int) from public;
        grant execute on function s.f to app;
        revoke usage on type s.mood from public;"
    );
    let sql = migrate(base, &granted).to_sql();
    for expected in [
        "GRANT USAGE ON SCHEMA s TO app;",
        "GRANT SELECT, INSERT, UPDATE, DELETE ON TABLE s.t TO app;",
        "GRANT SELECT (a) ON TABLE s.t TO ro;",
        "GRANT UPDATE (a) ON TABLE s.t TO ro WITH GRANT OPTION;",
        "REVOKE EXECUTE ON FUNCTION s.f(x integer) FROM PUBLIC;",
        "REVOKE USAGE ON TYPE s.mood FROM PUBLIC;",
    ] {
        assert!(sql.to_uppercase().contains(&expected.to_uppercase()), "{expected} in:\n{sql}");
    }
    let sql = migrate(&granted, base).to_sql();
    assert!(sql.contains("GRANT EXECUTE ON FUNCTION s.f(x integer) TO PUBLIC;"), "{sql}");
    assert!(sql.contains("REVOKE SELECT (a), UPDATE (a) ON TABLE s.t FROM ro;"), "{sql}");

    // Taking only the grant option keeps the privilege.
    let fewer =
        granted.replace("grant update (a) on s.t to ro with grant option;", "grant update (a) on s.t to ro;");
    let sql = migrate(&granted, &fewer).to_sql();
    assert_eq!(sql.trim(), "REVOKE GRANT OPTION FOR UPDATE (a) ON TABLE s.t FROM ro;");

    // A view made again keeps nothing of what was granted on it.
    let changed = granted.replace("select id, a from s.t", "select id from s.t");
    migrate(&granted, &changed);

    // Revoking on a table revokes on its columns too; ALL means every privilege.
    let all = format!(
        "{base} grant all on s.t to ro; grant select (a) on s.t to ro; revoke select on s.t from ro;"
    );
    let only =
        format!("{base} grant insert, update, delete, truncate, references, trigger, maintain on s.t to ro;");
    assert!(migrate(&all, &only).is_empty());
    let all = format!("{base} grant all on all tables in schema s to ro;");
    let each = format!("{base} grant all on s.t, s.v to ro;");
    assert!(migrate(&all, &each).is_empty());
}

#[test]
fn grant_errors() {
    let fails = |sql: &str, message: &str| {
        let mut catalog = Catalog::new();
        let error = pgc::parse(sql).unwrap().iter().find_map(|s| catalog.apply(s).err()).expect(sql);
        assert!(error.message.contains(message), "{}", error.message);
    };
    fails("grant select on nope to app;", "relation nope does not exist");
    fails("create table t (a int); grant execute on t to app;", "invalid privilege type execute for table");
    fails("create table t (a int); grant select (b) on t to app;", "column b of public.t does not exist");
    fails("create table t (a int); grant select on t to current_user;", "name the role instead");
}
