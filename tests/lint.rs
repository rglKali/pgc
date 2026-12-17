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
