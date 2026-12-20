//! Lint rules: what each finds, and their fixes.

use pgc::lint::{Options, RULES, fix, lint};

/// The rules found in a script, in order.
fn rules(sql: &str) -> Vec<&'static str> {
    lint(&[sql], &Options::default()).remove(0).unwrap().into_iter().map(|d| d.rule).collect()
}

fn fixed(sql: &str) -> String {
    let found = lint(&[sql], &Options::default()).remove(0).unwrap();
    fix(sql, &found)
}

#[test]
fn queries() {
    assert_eq!(rules("select 1 from t where a = null or b <> null"), ["null-comparison", "null-comparison"]);
    assert_eq!(
        fixed("select 1 from t where a = null or b <> null"),
        "select 1 from t where a is null or b is not null"
    );
    assert_eq!(rules("select 1 from t where a not in (select b from u)"), ["not-in-subquery"]);
    assert!(rules("select 1 from t where a not in (1, 2) and a in (select b from u)").is_empty());
    assert_eq!(rules("select a from t limit 10"), ["limit-without-order"]);
    assert_eq!(rules("select a from t offset 10"), ["limit-without-order"]);
    assert!(rules("select a from t order by a limit 10").is_empty());
    assert!(rules("select a from t where id = $1 limit 1").is_empty());
}

#[test]
fn aliases() {
    assert_eq!(rules("select count(*) n from users u where u.id = 1"), ["implicit-alias", "implicit-alias"]);
    assert_eq!(
        fixed("select count(*) n from users u where u.id = 1"),
        "select count(*) as n from users as u where u.id = 1"
    );
    assert_eq!(rules("select id from users as u"), ["unused-alias"]);
    assert_eq!(
        fixed("select id from users as u join orders o on true"),
        "select id from users join orders on true"
    );
    assert!(
        rules("select row_to_json(u) from users as u").is_empty(),
        "a whole-row reference uses the alias"
    );
}

#[test]
fn names() {
    assert_eq!(
        rules("select \"id\", \"name\", \"user\", \"Id\" from t"),
        ["needless-quotes", "needless-quotes"]
    );
    assert_eq!(fixed("select \"id\" from t"), "select id from t");
    assert_eq!(
        rules("create table \"Users\" (\"userId\" bigint primary key)"),
        ["quoted-name", "quoted-name"]
    );
}

#[test]
fn schema() {
    let sql = "create table t (
        id serial primary key,
        a timestamp, b varchar(10), c char(2), d json, e money, f varchar, g timestamptz
    );";
    assert_eq!(
        rules(sql),
        [
            "prefer-bigint-key",
            "prefer-identity",
            "prefer-timestamptz",
            "prefer-text",
            "prefer-text",
            "prefer-jsonb",
            "no-money"
        ]
    );
    assert_eq!(rules("create table t (a int)"), ["primary-key"]);
    assert!(
        rules("create table t (a bigint); alter table t add primary key (a)").is_empty(),
        "a key added later counts"
    );
    assert!(rules("create table t (a bigint primary key); create table p (b bigint primary key) partition by list (b); create table p1 partition of p for values in (1)").is_empty());
}

#[test]
fn foreign_keys_need_an_index_across_files() {
    let users = "create table users (id bigint primary key);";
    let orders = "create table orders (id bigint primary key, user_id bigint references users);";
    let found = lint(&[users, orders], &Options::default());
    assert_eq!(found[1].as_ref().unwrap()[0].rule, "foreign-key-index");
    let index = "create index on orders (user_id, id);";
    let found = lint(&[users, orders, index], &Options::default());
    assert!(found.iter().all(|f| f.as_ref().unwrap().is_empty()));
    let keyed =
        "create table tags (order_id bigint references orders, tag text, primary key (order_id, tag));";
    let found = lint(&[users, orders, index, keyed], &Options::default());
    assert!(found[3].as_ref().unwrap().is_empty(), "a primary key that starts with it counts");

    // A partial index serves the check a delete runs only when PostgreSQL
    // can prove its condition from `user_id = $1`.
    for (filter, counts) in [
        ("where user_id is not null", true),
        ("where user_id is not null and (user_id is not null)", true),
        ("where status = 'open'", false),
        ("where user_id > 0", false),
        ("where id is not null", false),
        ("where user_id is null", false),
        ("where user_id is not null or status = 'open'", false),
    ] {
        let orders =
            "create table orders (id bigint primary key, status text, user_id bigint references users);";
        let index = format!("create index on orders (user_id) {filter};");
        let found = lint(&[users, orders, &index], &Options::default());
        let reported = found[1].as_ref().unwrap().iter().any(|f| f.rule == "foreign-key-index");
        assert_eq!(reported, !counts, "{filter}");
    }
}

#[test]
fn noqa_and_ignore() {
    assert!(rules("select 1 from t where a = null -- noqa").is_empty());
    assert!(rules("select 1 from t where a = null -- noqa: null-comparison").is_empty());
    assert_eq!(rules("select 1 from t where a = null -- noqa: implicit-alias"), ["null-comparison"]);
    let options = Options { ignore: vec!["null-comparison".into()], ..Options::default() };
    assert!(lint(&["select 1 from t where a = null"], &options)[0].as_ref().unwrap().is_empty());
}

#[test]
fn every_rule_is_explained() {
    for rule in RULES {
        assert!(rule.name.chars().all(|c| c.is_ascii_lowercase() || c == '-'), "{}", rule.name);
        assert!(rule.explanation.len() > 80, "{} needs an explanation", rule.name);
    }
}

/// The `plpgsql` findings in a script: each message, and the text it
/// points at.
fn plpgsql(sql: &str) -> Vec<(String, String)> {
    let found = lint(&[sql], &Options { ignore: vec!["primary-key".into()], ..Options::default() });
    found
        .into_iter()
        .next()
        .unwrap()
        .unwrap()
        .into_iter()
        .filter(|d| d.rule == "plpgsql")
        .map(|d| (d.message, sql[d.span.start..d.span.end].to_string()))
        .collect()
}

/// Every PL/pgSQL statement, checked against PostgreSQL 18, which creates
/// and runs it.
#[test]
fn plpgsql_that_works_is_left_alone() {
    assert_eq!(plpgsql(include_str!("plpgsql/valid.sql")), []);
}

#[test]
fn plpgsql_that_cannot_work() {
    let table =
        "create table accounts (id bigint primary key, name text not null, balance numeric not null);\n";
    let cases = [
        (
            "create function f() returns trigger language plpgsql as $$ begin new.updated_at := now(); return new; end $$;
             create trigger t before update on accounts for each row execute function f();",
            "in f(): record new (a row of public.accounts) has no field updated_at",
            "new.updated_at",
        ),
        (
            "create function f() returns numeric language plpgsql as $$ begin return (select balanse from accounts); end $$;",
            "in f(): column balanse does not exist; did you mean balance?",
            "balanse",
        ),
        (
            "create function f() returns text language plpgsql as $$ declare name text; begin select name into name from accounts; return name; end $$;",
            "in f(): name is ambiguous: it is both a column and a variable; qualify the column with its table, or rename the variable",
            "name",
        ),
        (
            "create function f() returns void language plpgsql as $$ begin raise notice 'two % and %', 1; end $$;",
            "in f(): too few values for RAISE: its message has 2 %, and 1 value follows it",
            "'two % and %'",
        ),
        (
            "create function f() returns void language plpgsql as $$ begin totl := 1; end $$;",
            "in f(): totl is not a known variable",
            "totl",
        ),
        (
            "create function f() returns void language plpgsql as $$ begin if true then null; end; end $$;",
            "in f(): expected IF, found `;`",
            ";",
        ),
        (
            "create function f() returns int language plpgsql as $$ begin retrun 1; end $$;",
            "in f(): expected a statement, found `retrun`",
            "retrun",
        ),
        (
            "create function f() returns void language plpgsql as $$ begin delete from acounts; end $$;",
            "in f(): relation acounts does not exist; did you mean accounts?",
            "acounts",
        ),
        (
            "create function f() returns text language plpgsql as $$ declare r record; begin select id, name into r from accounts; return r.nam; end $$;",
            "in f(): record r has no field nam; did you mean name?",
            "r.nam",
        ),
        (
            "create function f() returns void language plpgsql as $$\n#variable_conflict use_columns\nbegin end $$;",
            "in f(): #variable_conflict is error, use_variable or use_column",
            "#variable_conflict use_columns",
        ),
        (
            "create function f() returns void language plpgsql as $$ #strict on begin end $$;",
            "in f(): unknown directive #strict: PL/pgSQL has #variable_conflict, #print_strict_params and #option",
            "#strict",
        ),
        (
            "create function f() returns text language plpgsql as $$ #variable_conflict error\n declare name text; begin select name into name from accounts; return name; end $$;",
            "in f(): name is ambiguous: it is both a column and a variable; qualify the column with its table, or rename the variable",
            "name",
        ),
        (
            "create function f() returns void language plpgsql as 'begin delete from acounts where name = ''x''; end';",
            "in f(): relation acounts does not exist; did you mean accounts?",
            "acounts",
        ),
    ];
    for (function, message, at) in cases {
        let sql = format!("{table}{function}");
        assert_eq!(plpgsql(&sql), [(message.to_string(), at.to_string())], "{function}");
    }
}

#[test]
fn plpgsql_transition_tables_and_noqa() {
    let sql = "create table t (id bigint primary key, n int);
create function f() returns trigger language plpgsql as $$
begin
    perform sum(n) from inserted;
    perform nothing from t; -- noqa: plpgsql
    return null;
end
$$;
create trigger tr after insert on t referencing new table as inserted for each statement execute function f();";
    assert_eq!(plpgsql(sql), []);
}

#[test]
fn plpgsql_finds_every_wrong_name() {
    let sql = "create schema tg;
create table tg.pages (id bigint primary key, title text not null);
create function tg.f() returns trigger language plpgsql as $$
begin
    if new.titel is distinct from old.titel then
        perform 1 from tg.pagez;
    end if;
    return new;
end
$$;
create trigger t before update on tg.pages for each row execute function tg.f();";
    let found: Vec<String> =
        plpgsql(sql).into_iter().map(|(message, at)| format!("{at}: {message}")).collect();
    assert_eq!(
        found,
        [
            "new.titel: in f(): record new (a row of tg.pages) has no field titel; did you mean title?",
            "old.titel: in f(): record old (a row of tg.pages) has no field titel; did you mean title?",
            "tg.pagez: in f(): relation tg.pagez does not exist; did you mean tg.pages?",
        ]
    );
}

#[test]
fn plpgsql_checks_do_blocks() {
    let sql = "create table t (id bigint primary key, email text not null);
do $$
declare
    r record;
begin
    for r in select id, emial from t loop
        update t set email = lower(r.email) where id = r.id;
    end loop;
end
$$;
do language plpgsql $$ begin update t set email = lower(email); end $$;";
    assert_eq!(
        plpgsql(sql),
        [(
            "in the do block: column emial does not exist; did you mean email?".to_string(),
            "emial".to_string()
        )]
    );
}
