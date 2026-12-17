//! Precedence and shape of expressions. Trees are compared by parsing the same
//! expression with explicit parentheses, which the syntax tree does not keep.

use pgc::ast::*;
use pgc::{ErrorKind, parse_expr};

fn expr(sql: &str) -> Expr {
    parse_expr(sql).unwrap_or_else(|error| panic!("{sql}: {error}"))
}

#[track_caller]
fn same(sql: &str, parenthesized: &str) {
    assert_eq!(expr(sql), expr(parenthesized), "{sql}");
}

#[track_caller]
fn rejected(sql: &str) {
    let error = parse_expr(sql).expect_err(sql);
    assert_eq!(error.kind, ErrorKind::Syntax, "{sql}: {error}");
}

#[test]
fn operator_precedence() {
    same("a + b * c", "a + (b * c)");
    same("a - b - c", "(a - b) - c");
    same("a || b + c", "a || (b + c)");
    same("a ^ b ^ c", "(a ^ b) ^ c");
    same("-a ^ b", "(-a) ^ b");
    same("-a::int", "-(a::int)");
    same("@ a + b", "@ (a + b)");
    same("a OPERATOR(pg_catalog.*) b + c", "a OPERATOR(pg_catalog.*) (b + c)");
    same("a OR b AND NOT c = d", "a OR (b AND (NOT (c = d)))");
    same("a < b IS NULL", "(a < b) IS NULL");
    same("a = b LIKE c", "a = (b LIKE c)");
    same("a IS DISTINCT FROM b + 1", "a IS DISTINCT FROM (b + 1)");
    same("a || b COLLATE \"C\"", "a || (b COLLATE \"C\")");
    same("a + b AT TIME ZONE c", "a + (b AT TIME ZONE c)");
    same("a = ANY (b) = c", "(a = ANY (b)) = c");
    same("a IS NULL IS NULL", "(a IS NULL) IS NULL");
    same("a != b", "a <> b");
}

#[test]
fn between_does_not_swallow_and() {
    same("a BETWEEN b AND c AND d", "(a BETWEEN b AND c) AND d");
    same("a NOT BETWEEN b + 1 AND c + 1 OR d", "(a NOT BETWEEN (b + 1) AND (c + 1)) OR d");
}

#[test]
fn comparisons_do_not_chain() {
    rejected("a < b < c");
    rejected("a = b <> c");
    rejected("a LIKE b LIKE c");
    // The second comparison must not be attached to the outer operator.
    rejected("NOT a <= b = c");
    rejected("a OR b LIKE c NOT LIKE d");
}

#[test]
fn parentheses_around_queries_and_expressions() {
    assert!(matches!(expr("((SELECT 1))").kind, ExprKind::Subquery(_)));
    assert!(matches!(expr("((SELECT 1) UNION SELECT 2)").kind, ExprKind::Subquery(_)));
    assert!(matches!(expr("((SELECT 1) + 2)").kind, ExprKind::Binary { .. }));
    assert!(matches!(expr("a IN ((SELECT 1))").kind, ExprKind::InSubquery { .. }));
    assert!(matches!(expr("a IN ((SELECT 1), 2)").kind, ExprKind::InList { .. }));
    assert!(matches!(expr("(a, b)").kind, ExprKind::Row { items, explicit: false } if items.len() == 2));
    assert!(matches!(expr("(values)").kind, ExprKind::Column(_)));
}

#[test]
fn literals() {
    let literal = |sql: &str| match expr(sql).kind {
        ExprKind::Literal(literal) => literal,
        other => panic!("{sql}: {other:?}"),
    };
    let string = |value: &str| Literal::String(value.into());
    assert_eq!(literal("42"), Literal::Integer(42));
    assert_eq!(literal("0x_ff"), Literal::Integer(255));
    assert_eq!(literal("1_000"), Literal::Integer(1000));
    assert_eq!(literal("9223372036854775808"), Literal::Number("9223372036854775808".into()));
    assert_eq!(literal("1.5e3"), Literal::Number("1.5e3".into()));
    assert_eq!(literal(".5"), Literal::Number(".5".into()));
    assert_eq!(literal("'it''s'"), string("it's"));
    assert_eq!(literal("'a\\n'"), string("a\\n"));
    assert_eq!(literal(r"E'a\n\x41é\'\\'"), string("a\nAé'\\"));
    assert_eq!(literal(r"E'\xc3\xa9'"), string("é"));
    assert_eq!(literal(r"U&'d\0061t\+000061'"), string("data"));
    assert_eq!(literal("U&'d!0061t!!' UESCAPE '!'"), string("dat!"));
    assert_eq!(literal("$$it's$$"), string("it's"));
    assert_eq!(literal("$fn$ $$ $x$ $fn$"), string(" $$ $x$ "));
    assert_eq!(literal("'a'\n  'b'"), string("ab"));
    assert_eq!(literal("B'01'"), Literal::Bit("01".into()));
    for sql in ["'a", "E'\\xff'", "\"\"", "$$a", "1a", "'a' 'b'", "/* /* */", "U&'\\00'"] {
        rejected(sql);
    }
}

#[test]
fn operators_are_split_like_postgres() {
    same("a=-1", "a = (-1)");
    same("a @-b", "a @- b");
    same("a<-- comment\nb", "a < b");
    same("a*/* comment */b", "a * b");
}

#[test]
fn identifiers() {
    let ExprKind::Column(name) = expr(r#"Public."Us""ers".ID"#).kind else { panic!() };
    assert_eq!(name.0, ["public", "Us\"ers", "id"]);
    assert_eq!(name.schema(), Some("Us\"ers"));
    // Non-reserved keywords are fine as columns, reserved ones are not.
    same("timestamp", "\"timestamp\"");
    same("t.select", "t.\"select\"");
    rejected("select");
    rejected("left");
}

#[test]
fn types() {
    let cast = |ty: &str| match expr(&format!("x::{ty}")).kind {
        ExprKind::Cast { data_type, .. } => *data_type,
        other => panic!("{ty}: {other:?}"),
    };
    for (sql, name, modifiers) in [
        ("integer", "pg_catalog.int4", 0),
        ("int4", "int4", 0),
        ("double precision", "pg_catalog.float8", 0),
        ("float(10)", "pg_catalog.float4", 0),
        ("numeric(10, 2)", "pg_catalog.numeric", 2),
        ("character varying(20)", "pg_catalog.varchar", 1),
        ("char", "pg_catalog.bpchar", 1),
        ("timestamp(3) with time zone", "pg_catalog.timestamptz", 1),
        ("time without time zone", "pg_catalog.time", 0),
        ("public.vector(3)", "public.vector", 1),
    ] {
        let data_type = cast(sql);
        let parts: Vec<_> = name.split('.').collect();
        assert_eq!(data_type.name.0, parts, "{sql}");
        assert_eq!(data_type.modifiers.len(), modifiers, "{sql}");
    }
    assert_eq!(cast("int[][3]").array_dims, [None, Some(3)]);
    assert_eq!(cast("int ARRAY[4]").array_dims, [Some(4)]);
    assert_eq!(cast("interval day to second(3)").interval_fields, Some(IntervalFields::DayToSecond));
}

#[test]
fn typed_literals_are_casts() {
    same("date '2024-01-01'", "'2024-01-01'::date");
    same("numeric(3) '1'", "'1'::numeric(3)");
    same("interval '1' day", "'1'::interval day");
    same("timestamp with time zone 'now'", "CAST('now' AS timestamp with time zone)");
}

#[test]
fn special_call_syntax() {
    same("position(a IN b)", "pg_catalog.position(b, a)");
    same("extract(year FROM a)", "pg_catalog.extract('year', a)");
    same("substring(a FROM 2 FOR 3)", "pg_catalog.substring(a, 2, 3)");
    same("substring(a FOR 3)", "pg_catalog.substring(a, 1, 3)");
    same("substring(a SIMILAR b ESCAPE c)", "pg_catalog.substring(a, b, c)");
    same("trim(LEADING 'x' FROM a)", "pg_catalog.ltrim(a, 'x')");
    same("trim(a)", "pg_catalog.btrim(a)");
    same("overlay(a PLACING b FROM 1)", "pg_catalog.overlay(a, b, 1)");
    same("(a, b) OVERLAPS (c, d)", "pg_catalog.overlaps(a, b, c, d)");
}

#[test]
fn function_calls() {
    let call = |sql: &str| match expr(sql).kind {
        ExprKind::Function(call) => *call,
        other => panic!("{sql}: {other:?}"),
    };
    assert!(call("count(*)").star);
    let agg = call("array_agg(DISTINCT a ORDER BY b DESC) FILTER (WHERE c) OVER w");
    assert!(agg.distinct && agg.filter.is_some());
    assert_eq!(agg.order_by[0].direction, Some(SortDirection::Desc));
    assert!(matches!(agg.over, Some(Over::Named(name)) if name == "w"));
    let named = call("f(1, b => 2, VARIADIC c)");
    assert_eq!(named.args[1].name.as_ref().unwrap(), &"b");
    assert!(named.args[2].variadic);
    let over = call("sum(a) OVER (PARTITION BY b ORDER BY c ROWS BETWEEN 1 PRECEDING AND CURRENT ROW)");
    let Some(Over::Spec(spec)) = over.over else { panic!() };
    assert_eq!(spec.frame.unwrap().end, Some(FrameBound::CurrentRow));
}

#[test]
fn subscripts_and_fields() {
    let ExprKind::Indirection { base, path } = expr("a.b[1][2:].c").kind else { panic!() };
    assert_eq!(*base, expr("a.b"));
    assert_eq!(path.len(), 3);
    assert!(matches!(path[1], Indirection::Slice { lower: Some(_), upper: None }));
    assert!(matches!(expr("(a).b").kind, ExprKind::Indirection { .. }));
    // Like in PostgreSQL, these need parentheses.
    rejected("f(a)[1]");
    rejected("ARRAY[1, 2][1]");
}

#[test]
fn spans_cover_the_source() {
    let sql = "  (a + b) * c  ";
    let product = expr(sql);
    assert_eq!(&sql[product.span.start..product.span.end], "(a + b) * c");
    let ExprKind::Binary { left, .. } = &product.kind else { panic!() };
    assert_eq!(&sql[left.span.start..left.span.end], "(a + b)");
}
