//! The schema model. Names and behaviours were checked against PostgreSQL 18.

use pgc::ast::TableConstraintKind;
use pgc::schema::{Catalog, NoteKind, SchemaError};

fn catalog(sql: &str) -> Catalog {
    let mut catalog = Catalog::new();
    for statement in pgc::parse(sql).unwrap() {
        if let Err(error) = catalog.apply(&statement) {
            panic!("{error} at {:?} in: {}", error.span, &sql[error.span.start..error.span.end]);
        }
    }
    catalog
}

fn apply_error(sql: &str) -> (SchemaError, String) {
    let mut catalog = Catalog::new();
    for statement in pgc::parse(sql).unwrap() {
        if let Err(error) = catalog.apply(&statement) {
            let text = sql[error.span.start..error.span.end].to_string();
            return (error, text);
        }
    }
    panic!("no error in: {sql}");
}

fn constraint_names(catalog: &Catalog, table: &str) -> Vec<String> {
    let mut names: Vec<String> =
        catalog.table("public", table).unwrap().constraints.iter().map(|c| c.name.clone()).collect();
    names.sort();
    names
}

fn names<'a>(keys: impl Iterator<Item = &'a String>) -> Vec<&'a str> {
    keys.map(String::as_str).collect()
}

/// Rendering a catalog and applying the result gives the same catalog.
fn assert_round_trip(catalog: &Catalog) {
    let sql = catalog.to_sql();
    let again = self::catalog(&sql);
    assert_eq!(again.to_sql(), sql);
    assert!(again == *catalog, "the catalog changed through:\n{sql}");
}

#[test]
fn constraints_and_indexes_get_postgres_names() {
    let catalog = catalog(
        "CREATE TABLE t (a int CHECK (a > 0), b int, CHECK (a > b), CHECK (b > 0), CHECK (a + b > 1),
           UNIQUE (a, b), c int REFERENCES t (a), d serial, PRIMARY KEY (a));
         CREATE UNIQUE INDEX ON t (a);
         CREATE INDEX ON t ((a + 1));
         CREATE INDEX ON t (lower(c::text), b);
         CREATE TABLE a_very_long_table_name_that_goes_on_and_on_and_on_and_on_and_on
           (some_long_column_name_here int UNIQUE, other_col int UNIQUE);
         CREATE DOMAIN dd int CHECK (VALUE > 0) CHECK (VALUE < 10);",
    );
    assert_eq!(
        constraint_names(&catalog, "t"),
        ["t_a_b_key", "t_a_check", "t_b_check", "t_c_fkey", "t_check", "t_check1", "t_pkey"]
    );
    let public = &catalog.schemas["public"];
    assert_eq!(names(public.indexes.keys()), ["t_a_idx", "t_expr_idx", "t_lower_b_idx"]);
    assert_eq!(names(public.sequences.keys()), ["t_d_seq"]);
    assert_eq!(
        constraint_names(&catalog, "a_very_long_table_name_that_goes_on_and_on_and_on_and_on_and_on"),
        [
            "a_very_long_table_name_that_goes_on_and_on_and_on_other_col_key",
            "a_very_long_table_name_that_goes_some_long_column_name_here_key"
        ]
    );
    let pgc::schema::TypeKind::Domain(domain) = &public.types["dd"].kind else { panic!() };
    let checks: Vec<&str> = domain.checks.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(checks, ["dd_check", "dd_check1"]);
}

#[test]
fn index_columns_are_named_like_postgres() {
    let catalog = catalog(
        "CREATE TYPE money_amount AS (currency text, amount numeric);
         CREATE TABLE lines (amt money_amount, at timestamptz, n int);
         CREATE INDEX ON lines (((amt).currency));
         CREATE INDEX ON lines ((at AT TIME ZONE 'UTC'));
         CREATE INDEX ON lines ((n::text));
         CREATE INDEX ON lines ((coalesce(n, 0)), (CASE WHEN n > 0 THEN 1 END));",
    );
    let indexes = names(catalog.schemas["public"].indexes.keys());
    assert_eq!(
        indexes,
        ["lines_coalesce_case_idx", "lines_currency_idx", "lines_n_idx", "lines_timezone_idx"]
    );
}

#[test]
fn spelling_does_not_matter() {
    let a = catalog(
        "CREATE TABLE t (id serial PRIMARY KEY, n int4 NOT NULL, s varchar(10)[3][4], c int CHECK (c > 0));
         CREATE TABLE u (t_id int REFERENCES t);",
    );
    let b = catalog(
        "CREATE SEQUENCE t_id_seq AS integer;
         CREATE TABLE t (id integer NOT NULL DEFAULT nextval('public.t_id_seq'::regclass), n integer, s character varying(10)[], c integer);
         ALTER SEQUENCE t_id_seq OWNED BY t.id;
         CREATE TABLE u (t_id integer);
         ALTER TABLE t ADD CONSTRAINT t_pkey PRIMARY KEY (id), ALTER n SET NOT NULL;
         ALTER TABLE t ADD CHECK (c > 0);
         ALTER TABLE u ADD CONSTRAINT u_t_id_fkey FOREIGN KEY (t_id) REFERENCES public.t (id);",
    );
    assert!(a == b, "{}\n---\n{}", a.to_sql(), b.to_sql());
}

#[test]
fn round_trips_through_sql() {
    let catalog = catalog(
        r#"CREATE EXTENSION IF NOT EXISTS pgcrypto;
        CREATE SCHEMA billing;
        CREATE SCHEMA "Weird Schema";
        CREATE TYPE billing.money_amount AS (currency char(3), amount numeric(20, 4));
        CREATE TYPE mood AS ENUM ('sad', 'ok');
        ALTER TYPE mood ADD VALUE 'happy' AFTER 'ok';
        CREATE DOMAIN positive_int AS integer DEFAULT 1 NOT NULL CHECK (VALUE > 0);
        CREATE TABLE t (a int CHECK (a > 0), b int, UNIQUE (a, b), c int REFERENCES t (a) DEFERRABLE,
          d serial, e int GENERATED BY DEFAULT AS IDENTITY (START WITH 10 INCREMENT BY 5),
          f int NOT NULL, PRIMARY KEY (a), g text COLLATE "C", h int GENERATED ALWAYS AS (a * 2) STORED);
        CREATE INDEX ON t (lower(g), b DESC NULLS LAST) WHERE b > 0;
        CREATE TABLE m (id bigint, at date NOT NULL, v float8, PRIMARY KEY (id, at)) PARTITION BY RANGE (at);
        CREATE TABLE m_2024 PARTITION OF m FOR VALUES FROM ('2024-01-01') TO ('2025-01-01');
        CREATE TABLE m_2025 (id bigint NOT NULL, at date NOT NULL, v float8);
        ALTER TABLE m ATTACH PARTITION m_2025 FOR VALUES FROM ('2025-01-01') TO ('2026-01-01');
        CREATE TABLE parent (id int PRIMARY KEY, name text DEFAULT 'x');
        CREATE TABLE child (extra int) INHERITS (parent);
        ALTER TABLE child ALTER COLUMN name SET DEFAULT 'child';
        CREATE UNLOGGED TABLE scratch (x int) WITH (fillfactor = 70);
        CREATE SEQUENCE billing.invoice_no AS integer INCREMENT BY 2 MINVALUE 100 CYCLE;
        CREATE TABLE billing.invoices (id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
          no integer NOT NULL DEFAULT nextval('billing.invoice_no'), amount billing.money_amount, qty positive_int);
        ALTER TABLE billing.invoices ADD CONSTRAINT qty_small CHECK (qty < 100) NOT VALID;
        CREATE FUNCTION touch() RETURNS trigger LANGUAGE plpgsql AS $$ begin return new; end $$;
        CREATE TRIGGER t_touch BEFORE INSERT ON t FOR EACH ROW WHEN (new.a > 0) EXECUTE FUNCTION touch();
        ALTER TABLE t ENABLE ROW LEVEL SECURITY, DISABLE TRIGGER t_touch;
        CREATE POLICY own ON t FOR SELECT USING (a > 0);
        CREATE VIEW v AS SELECT a, b FROM t WHERE a > 0;
        CREATE MATERIALIZED VIEW billing.big AS SELECT id FROM billing.invoices WITH NO DATA;
        SET search_path = billing, public;
        CREATE TABLE lines (id int DEFAULT nextval('invoice_no'), amt money_amount);
        COMMENT ON COLUMN public.t.a IS 'The key';
        COMMENT ON SCHEMA billing IS 'Money';"#,
    );
    assert_round_trip(&catalog);
    let sql = catalog.to_sql();
    assert!(sql.contains("SET search_path = billing, public;\nCREATE TABLE billing.lines"), "{sql}");
    assert!(sql.contains("CREATE TABLE public.m_2024 PARTITION OF public.m"), "{sql}");
    assert!(sql.contains("ALTER TABLE public.m ATTACH PARTITION public.m_2025"), "{sql}");
    assert!(sql.contains("CREATE TABLE public.child (\n    extra integer\n)"), "{sql}");
}

#[test]
fn changes_follow_postgres() {
    let catalog = catalog(
        "CREATE TABLE t (a int PRIMARY KEY, b int CHECK (b > 0));
         CREATE INDEX ON t (b);
         CREATE TABLE r (t_a int REFERENCES t);
         CREATE POLICY p ON t USING (b > 1);
         CREATE TABLE parent (x int);
         CREATE TABLE child () INHERITS (parent);
         ALTER TABLE t RENAME COLUMN b TO bee;
         ALTER TABLE t RENAME TO tt;
         ALTER TABLE parent ADD COLUMN y int DEFAULT 3;",
    );
    let tt = catalog.table("public", "tt").unwrap();
    assert_eq!(tt.constraints[0].name, "t_b_check");
    let TableConstraintKind::Check(check) = &tt.constraints[0].kind else { panic!() };
    assert_eq!(check.to_string(), "bee > 0");
    assert_eq!(tt.policies["p"].definition.using.as_ref().unwrap().to_string(), "bee > 1");
    let index = &catalog.schemas["public"].indexes["t_b_idx"];
    assert_eq!(index.definition.to_string(), "CREATE INDEX t_b_idx ON public.tt USING btree (bee)");
    let r = catalog.table("public", "r").unwrap();
    let TableConstraintKind::ForeignKey { target, .. } = &r.constraints[0].kind else { panic!() };
    assert_eq!(target.table.to_string(), "public.tt");
    let y = catalog.table("public", "child").unwrap().column("y").unwrap();
    assert!(y.inherited);
    assert_eq!(y.default.as_ref().unwrap().to_string(), "3");
}

#[test]
fn reads_pg_dump_idioms() {
    let catalog = catalog(
        "SELECT pg_catalog.set_config('search_path', '', false);
         SET check_function_bodies = false;
         CREATE TABLE public.m (id integer NOT NULL) PARTITION BY LIST (id);
         CREATE TABLE public.m1 (id integer NOT NULL);
         ALTER TABLE ONLY public.m ATTACH PARTITION public.m1 FOR VALUES IN (1);
         ALTER TABLE ONLY public.m ADD CONSTRAINT m_pkey PRIMARY KEY (id);
         ALTER TABLE ONLY public.m1 ADD CONSTRAINT m1_pkey PRIMARY KEY (id);
         CREATE INDEX m_id_idx ON ONLY public.m USING btree (id);
         CREATE INDEX m1_id_idx ON public.m1 USING btree (id);
         ALTER INDEX public.m_pkey ATTACH PARTITION public.m1_pkey;
         ALTER INDEX public.m_id_idx ATTACH PARTITION public.m1_id_idx;",
    );
    // What partitions get from their parent is implied, not stored.
    assert!(catalog.table("public", "m1").unwrap().constraints.is_empty());
    assert_eq!(names(catalog.schemas["public"].indexes.keys()), ["m_id_idx"]);
    assert!(!catalog.schemas["public"].indexes["m_id_idx"].definition.only);
}

#[test]
fn errors_point_at_the_problem() {
    let (error, at) = apply_error("CREATE TABLE t (a int); CREATE TABLE t (b int);");
    assert_eq!(error.message, "relation public.t already exists");
    assert_eq!(at, "t");
    let (error, at) = apply_error("CREATE TABLE t (a int, CHECK (b > 0));");
    assert_eq!(error.message, "column b does not exist in table public.t");
    assert_eq!(at, "b > 0");
    let (error, at) = apply_error("CREATE TABLE nope.t (a int);");
    assert_eq!(error.message, "schema nope does not exist");
    assert_eq!(at, "nope");
    let (error, _) = apply_error("CREATE TABLE r (x int REFERENCES t);");
    assert_eq!(error.message, "table t does not exist");
}

#[test]
fn notes_say_what_was_left_out() {
    let mut catalog = Catalog::new();
    let sql = "CREATE TABLE t (a int); GRANT app TO someone; INSERT INTO t VALUES (1);
               ALTER TABLE t OWNER TO someone; CREATE TABLE t2 (x unknown_type);";
    let mut notes = Vec::new();
    for statement in pgc::parse(sql).unwrap() {
        notes.extend(catalog.apply(&statement).unwrap());
    }
    let summary: Vec<(NoteKind, &str)> = notes.iter().map(|n| (n.kind, n.message.as_str())).collect();
    assert_eq!(
        summary,
        [
            (NoteKind::Ignored, "role membership belongs to the server, not to the schema"),
            (NoteKind::Ignored, "data changes are not part of the schema model"),
            (NoteKind::Ignored, "ownership is not part of the schema model"),
            (
                NoteKind::Warning,
                "type unknown_type is not defined here, so it is kept as written: pgc does not know it, nor an extension that adds it"
            ),
        ]
    );
}

#[test]
fn renamed_tables_warn_about_views() {
    let mut catalog = Catalog::new();
    let sql = "CREATE TABLE t (a int); CREATE TABLE other (b int); CREATE VIEW v AS SELECT a FROM t;
               ALTER TABLE other RENAME TO other2; ALTER TABLE t RENAME COLUMN a TO aa;";
    let mut warnings = Vec::new();
    for statement in pgc::parse(sql).unwrap() {
        let notes = catalog.apply(&statement).unwrap();
        warnings.extend(notes.into_iter().filter(|n| n.kind == NoteKind::Warning).map(|n| n.message));
    }
    assert_eq!(
        warnings,
        ["view public.v uses this table, and is kept as written: recreate it after this change"]
    );
}

#[test]
fn extension_types_are_qualified_or_explained() {
    let mut catalog = Catalog::new();
    let sql = "create extension citext; create table t (a citext, b ltree);";
    let mut notes = Vec::new();
    for statement in pgc::parse(sql).unwrap() {
        notes.extend(catalog.apply(&statement).unwrap());
    }
    let messages: Vec<&str> = notes.iter().map(|n| n.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "type ltree comes from the ltree extension, which the schema does not create: add `create extension ltree;` before it"
        ]
    );
    let table = catalog.table("public", "t").unwrap();
    assert_eq!(table.columns[0].data_type.to_string(), "public.citext");
}
