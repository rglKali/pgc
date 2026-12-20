//! The formatter: layout, case and comments, and that statements never change.

use pgc::format::{Case, Options, format};

fn lower(sql: &str) -> String {
    format(sql, &Options::default()).unwrap_or_else(|e| panic!("{}: {sql}", e.message))
}

/// Formats with both cases, and checks that the statements stay the same and
/// that formatting again changes nothing.
fn check(sql: &str) {
    for keywords in [Case::Lower, Case::Upper] {
        let options = Options { keywords, ..Options::default() };
        let out = format(sql, &options).unwrap();
        let before = pgc::to_sql(&pgc::parse(sql).unwrap());
        let after = pgc::to_sql(&pgc::parse(&out).unwrap_or_else(|e| panic!("{}:\n{out}", e.message)));
        assert_eq!(before, after, "statements changed:\n{out}");
        assert_eq!(format(&out, &options).unwrap(), out, "not idempotent:\n{out}");
        let comments = |s: &str| s.matches("--").count() + s.matches("/*").count();
        assert_eq!(comments(sql), comments(&out), "comments lost:\n{out}");
    }
}

#[test]
fn short_statements_stay_on_one_line() {
    assert_eq!(
        lower("SELECT  Id,Name\nFROM Users WHERE id=$1"),
        "select id, name from users where id = $1;\n"
    );
    assert_eq!(lower("insert into t(a,b) values(1,2)"), "insert into t (a, b) values (1, 2);\n");
}

#[test]
fn long_statements_break_by_clause_then_by_item() {
    let sql = "SELECT u.id, u.email, sum(o.total) AS total, CASE WHEN u.status = 'active' THEN 'yes' ELSE 'no' END AS flag \
               FROM users AS u LEFT JOIN orders AS o ON o.user_id = u.id \
               WHERE u.created_at > now() - interval '7 days' AND (u.name IS NULL OR u.name ILIKE '%' || @name || '%') \
               GROUP BY u.id ORDER BY total DESC LIMIT 10";
    assert_eq!(
        lower(sql),
        "select
    u.id,
    u.email,
    sum(o.total) as total,
    case when u.status = 'active' then 'yes' else 'no' end as flag
from users as u
left join orders as o on o.user_id = u.id
where
    u.created_at > now() - interval '7 days'
    and (u.name is null or u.name ilike '%' || @name || '%')
group by u.id
order by total desc
limit 10;
"
    );
}

#[test]
fn tables_list_one_column_a_line() {
    assert_eq!(
        lower("CREATE TABLE t (id BIGINT PRIMARY KEY, at TIMESTAMP WITH TIME ZONE)"),
        "create table t (\n    id bigint primary key,\n    at timestamp with time zone\n);\n"
    );
    assert_eq!(
        format(
            "create table t (id integer primary key, name text)",
            &Options { keywords: Case::Upper, ..Options::default() }
        )
        .unwrap(),
        "CREATE TABLE t (\n    id integer PRIMARY KEY,\n    name text\n);\n",
        "types and names stay lower case"
    );
}

#[test]
fn keywords_used_as_names_are_names() {
    let options = Options { keywords: Case::Upper, ..Options::default() };
    assert_eq!(format("select name, type from t", &options).unwrap(), "SELECT name, type FROM t;\n");
}

#[test]
fn comments_and_empty_lines_stay() {
    let sql = "-- users\nCREATE TABLE users (\n    id bigint, -- the key\n\n    /* profile */\n    name text\n);\n\n\n-- the end\n";
    assert_eq!(
        lower(sql),
        "-- users\ncreate table users (\n    id bigint, -- the key\n\n    /* profile */\n    name text\n);\n\n-- the end\n"
    );
    assert_eq!(lower("select a -- why\nfrom t;"), "select a -- why\nfrom t;\n");
}

#[test]
fn query_files_keep_their_names_and_parameters() {
    let sql = "-- name: GetUser :one\n-- GetUser finds a user.\nSELECT id FROM users WHERE email = @Email AND id = ANY(@IDs);\n";
    assert_eq!(
        lower(sql),
        "-- name: GetUser :one\n-- GetUser finds a user.\nselect id from users where email = @Email and id = any(@IDs);\n"
    );
}

#[test]
fn statements_and_comments_never_change() {
    let corpus = [
        "/* a */ select a, -- first\n b /* inline */, c\n -- before from\n from t -- after\n where x = 1 -- why\n and y = 2;",
        "select case when a then case when b then 1 else 2 end else 3 end, (select max(x) from (select x from y union all select z from w) s) from t order by 1 desc, 2",
        "select * from a natural full outer join b cross join c join d using (id) where a.x is distinct from b.y",
        "select x from t for update skip locked",
        "select row_number() over (partition by a order by b desc rows between unbounded preceding and current row) from t window w as (partition by c)",
        "(select 1 union select 2) except select 3 order by 1 limit 1 offset 2",
        "insert into t default values; insert into t (a, b) values (1, 2), (3, 4)",
        "update t set (a, b) = (select 1, 2), c = default from u where t.id = u.id returning t.*",
        "delete from t using u where t.id = u.id",
        "with recursive r (n) as (select 1 union all select n + 1 from r where n < 5) select n from r",
        "select e'x\\n', $$dollar$$, U&\"d\\0061t\", \"Mixed Case\", x->>'k', x #>> '{a,b}', -x, - 1, 2 ^ 3, a<>b, a::int[], b'101', x'ff', arr[1:2]",
        "select extract(epoch from now()), substring('abc' from 1 for 2), trim(both 'x' from 'xax'), cast(1 as text), 1 = some(array[1])",
        "create table p (id int, constraint pk primary key (id)) partition by range (id); create table p1 partition of p for values from (1) to (10)",
        "alter table users add column status text not null default 'active', add constraint c check (status <> ''), alter column id set not null",
        "grant select, insert on all tables in schema public to app_user, other_user",
        "create trigger t before insert or update on users for each row execute function f()",
        "create policy p on users for select using (owner = current_user) with check (true)",
        "create materialized view mv as select 1 as one with no data",
        "create view v as select id from t where exists (select 1 from u where u.id = t.id)",
        "create function add(a integer, b integer) returns integer language sql immutable as $$\n  select a + b\n$$",
        "do $$ begin perform 1; end $$",
        "comment on column users.email is 'the email'",
        "select 'a'\n  'b'",
        "select 1;; ; select 2",
    ];
    for sql in corpus {
        check(sql);
    }
}

#[test]
fn ddl_breaks_by_clause_before_lists() {
    let cases = [
        (
            "create table events_range_partition_number_one_long partition of events_range for values in ('[0,1)');",
            "create table events_range_partition_number_one_long\n    partition of events_range\n    for values in ('[0,1)');\n",
        ),
        (
            "create index orders_customer_created_idx on public.orders_with_a_long_name using btree (customer_id, created_at);",
            "create index orders_customer_created_idx\n    on public.orders_with_a_long_name using btree (customer_id, created_at);\n",
        ),
        (
            "create unique index orders_email_idx on orders (lower(email)) where deleted_at is null and email <> '';",
            "create unique index orders_email_idx\n    on orders (lower(email))\n    where deleted_at is null and email <> '';\n",
        ),
        (
            "create policy owners_read_their_own_rows on public.orders for select to app using (owner_id = current_user_id());",
            "create policy owners_read_their_own_rows\n    on public.orders\n    for select\n    to app\n    using (owner_id = current_user_id());\n",
        ),
        (
            "grant select, insert, update, delete on table public.orders_with_a_long_name, public.customers to app;",
            "grant select, insert, update, delete\n    on table public.orders_with_a_long_name, public.customers\n    to app;\n",
        ),
        (
            "comment on table public.orders_with_a_long_name is 'Orders that customers placed, one row per order';",
            "comment on table public.orders_with_a_long_name\n    is 'Orders that customers placed, one row per order';\n",
        ),
        // Short ones stay on one line.
        ("create index on t (a);", "create index on t (a);\n"),
        ("grant select on t to app;", "grant select on t to app;\n"),
    ];
    for (sql, expected) in cases {
        assert_eq!(lower(sql), expected);
        check(sql);
    }
    // With a comment inside a clause.
    check(
        "create trigger orders_set_updated_at -- keeps it current\n before update on public.orders for each row execute function set_updated_at();",
    );
}

#[test]
fn foreign_keys_break_before_references() {
    let sql = "alter table public.orders add constraint orders_customer_id_fkey foreign key (customer_id) references public.customers (id);";
    assert_eq!(
        lower(sql),
        "alter table public.orders\n    add constraint orders_customer_id_fkey foreign key (customer_id)\n        references public.customers (id);\n"
    );
    check(sql);
    check(
        "create table t (\n    customer_id bigint not null references public.customers_with_a_long_name (id) on delete cascade\n);",
    );
}

#[test]
fn notifications_are_formatted() {
    assert_eq!(
        lower("NOTIFY  Jobs ,'x';LISTEN Jobs;UNLISTEN  *"),
        "notify jobs, 'x';\nlisten jobs;\nunlisten *;\n"
    );
    check("NOTIFY \"Jobs\", 'it''s'; LISTEN \"Jobs\"; UNLISTEN jobs");
}
