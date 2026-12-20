//! The shape of queries, DML and DDL.

use pgc::ast::*;
use pgc::{ErrorKind, parse};

fn one(sql: &str) -> StatementKind {
    let mut statements = parse(sql).unwrap_or_else(|error| panic!("{sql}: {error}"));
    assert_eq!(statements.len(), 1, "{sql}");
    statements.remove(0).kind
}

/// Parses a single statement of the given kind.
macro_rules! parse_as {
    ($kind:ident, $sql:expr) => {
        match one($sql) {
            StatementKind::$kind(statement) => statement,
            other => panic!("{other:?}"),
        }
    };
}

fn select(sql: &str) -> Select {
    match parse_as!(Query, sql).body {
        SetExpr::Select(select) => *select,
        other => panic!("{other:?}"),
    }
}

#[track_caller]
fn fails(sql: &str, kind: ErrorKind, message: &str) {
    let error = parse(sql).expect_err(sql);
    assert_eq!((error.kind, error.to_string().as_str()), (kind, message), "{sql}");
}

// --------------------------------------------------------------------- scripts

#[test]
fn scripts_and_spans() {
    let sql = "SELECT 1; -- one\n;; /* two */ SELECT ';' ;";
    let statements = parse(sql).unwrap();
    let texts: Vec<_> = statements.iter().map(|s| &sql[s.span.start..s.span.end]).collect();
    assert_eq!(texts, ["SELECT 1", "SELECT ';'"]);
    assert!(parse(" -- nothing\n").unwrap().is_empty());
}

#[test]
fn layout_does_not_affect_equality() {
    assert_eq!(parse("select A from T").unwrap(), parse("SELECT\n  a\nFROM t;").unwrap());
}

#[test]
fn errors() {
    use ErrorKind::*;
    fails("SELECT 1\nFROM é, 1", Syntax, "2:9: expected an identifier, found `1`");
    fails("CREATE TABLE t (a int", Syntax, "1:22: expected `)`, found end of input");
    // The second SELECT is a valid alias for the first column.
    fails("SELECT 1 SELECT 2", Syntax, "1:17: expected `;`, found `2`");
    fails("CREATE ROLE a", Unsupported, "1:8: CREATE ROLE not supported yet");
    fails("VACUUM", Unsupported, "1:1: VACUUM statements not supported yet");
}

#[test]
fn deep_nesting_is_an_error_not_a_crash() {
    for (open, middle, close) in [
        ("(", "1", ")"),
        ("(SELECT ", "1", ")"),
        ("NOT ", "a", ""),
        ("- ", "a", ""),
        ("CASE WHEN a THEN ", "1", " END"),
        ("ARRAY[", "1", "]"),
        ("f(", "1", ")"),
        ("(SELECT * FROM (a JOIN ", "b", " ON true))"),
        ("EXISTS (WITH x AS (SELECT 1) SELECT ", "1", ")"),
        ("ARRAY[[", "1", "]]"),
    ] {
        let sql = format!("SELECT {}{middle}{}", open.repeat(10_000), close.repeat(10_000));
        assert_eq!(parse(&sql).unwrap_err().kind, ErrorKind::Unsupported, "{open}");
    }
    let shallow = format!("SELECT {}1{}", "(".repeat(50), ")".repeat(50));
    assert!(parse(&shallow).is_ok());
    // Long is fine, as long as it is not nested.
    assert!(parse(&format!("SELECT 1{}", " + 1".repeat(5_000))).is_ok());
}

// --------------------------------------------------------------------- queries

#[test]
fn select_clauses() {
    let query = parse_as!(
        Query,
        "WITH RECURSIVE a (x) AS MATERIALIZED (SELECT 1), b AS (DELETE FROM t RETURNING *)
         SELECT DISTINCT ON (x) x AS y, t.*, count(*) total
         FROM a, b WHERE x > 1 GROUP BY x, ROLLUP (y), () HAVING true WINDOW w AS (ORDER BY x)
         ORDER BY x DESC NULLS LAST LIMIT 10 OFFSET 5 FOR UPDATE OF a SKIP LOCKED"
    );
    let with = query.with.unwrap();
    assert!(with.recursive);
    assert_eq!(with.ctes[0].materialized, Some(true));
    assert!(matches!(with.ctes[1].statement.kind, StatementKind::Delete(_)));
    assert_eq!(query.order_by[0].nulls, Some(NullsOrder::Last));
    assert!(query.limit.is_some() && query.offset.is_some());
    assert_eq!(query.locking[0].wait, LockWait::SkipLocked);

    let SetExpr::Select(select) = query.body else { panic!() };
    assert!(matches!(select.distinct, Some(Distinct::On(_))));
    let aliases: Vec<_> = select.items.iter().map(|i| i.alias.as_ref().map(|a| a.name.as_str())).collect();
    assert_eq!(aliases, [Some("y"), None, Some("total")]);
    assert_eq!(select.from.len(), 2);
    assert_eq!(select.group_by.unwrap().items.len(), 3);
    assert_eq!(select.windows[0].name, "w");
}

#[test]
fn set_operation_precedence() {
    let body = parse_as!(Query, "SELECT 1 UNION SELECT 2 INTERSECT SELECT 3").body;
    let SetExpr::SetOperation { op: SetOperator::Union, right, .. } = body else { panic!() };
    assert!(matches!(*right, SetExpr::SetOperation { op: SetOperator::Intersect, .. }));
    assert_eq!(
        one("SELECT 1 EXCEPT SELECT 2 UNION ALL SELECT 3"),
        one("(SELECT 1 EXCEPT SELECT 2) UNION ALL SELECT 3"),
    );
    // Inner clauses must survive.
    let body = parse_as!(Query, "(SELECT 1 LIMIT 1) UNION SELECT 2").body;
    let SetExpr::SetOperation { left, .. } = body else { panic!() };
    assert!(matches!(*left, SetExpr::Query(query) if query.limit.is_some()));
}

#[test]
fn joins() {
    assert_eq!(
        select("SELECT FROM a JOIN b ON x LEFT JOIN c USING (id)").from,
        select("SELECT FROM (a JOIN b ON x) LEFT JOIN c USING (id)").from,
    );
    assert_eq!(
        select("SELECT FROM a JOIN b JOIN c ON y ON x").from,
        select("SELECT FROM a JOIN (b JOIN c ON y) ON x").from,
    );
    let from = select("SELECT FROM a CROSS JOIN b NATURAL FULL OUTER JOIN c").from;
    let TableRef::Join(join) = &from[0] else { panic!() };
    assert_eq!((join.kind, &join.condition), (JoinKind::Full, &JoinCondition::Natural));
    assert!(matches!(&join.left, TableRef::Join(inner) if inner.kind == JoinKind::Cross));
}

#[test]
fn from_items() {
    let from = select(
        "SELECT FROM ONLY s.t AS x (a, b) TABLESAMPLE system (10),
            LATERAL (VALUES (1)) v (n),
            unnest(a) WITH ORDINALITY u (e, i),
            json_to_record(j) AS r (a int, b text),
            ROWS FROM (f(1), g(2) AS (c int)) rf,
            ((SELECT 1) UNION SELECT 2) q",
    )
    .from;
    assert!(matches!(&from[0], TableRef::Table { relation, sample: Some(_), .. } if relation.only));
    assert!(matches!(&from[1], TableRef::Subquery { lateral: true, .. }));
    assert!(matches!(&from[2], TableRef::Function(f) if f.with_ordinality));
    assert!(matches!(&from[3], TableRef::Function(f) if f.functions[0].columns.len() == 2));
    assert!(matches!(&from[4], TableRef::Function(f) if f.functions.len() == 2));
    assert!(matches!(&from[5], TableRef::Subquery { lateral: false, .. }));
}

// ------------------------------------------------------------------------- DML

#[test]
fn insert() {
    let insert = parse_as!(
        Insert,
        "INSERT INTO s.users AS u (id, tags[1], name) VALUES ($1, DEFAULT, 'x'), ($2, 'b', NULL)
         ON CONFLICT (lower(email)) WHERE active DO UPDATE SET name = excluded.name, (a, b) = (1, 2)
         WHERE u.id > 0 RETURNING WITH (OLD AS o) o.id, *"
    );
    assert_eq!(insert.columns.len(), 3);
    assert_eq!(insert.columns[1].path.len(), 1);
    let InsertSource::Query(query) = insert.source else { panic!() };
    let SetExpr::Values(rows) = query.body else { panic!() };
    assert_eq!(rows[0][0].kind, ExprKind::Param(1));
    assert_eq!(rows[0][1].kind, ExprKind::Default);
    let conflict = insert.on_conflict.unwrap();
    assert!(matches!(conflict.target, Some(ConflictTarget::Columns { filter: Some(_), .. })));
    assert!(
        matches!(conflict.action, ConflictAction::DoUpdate { assignments, .. } if assignments.len() == 2)
    );
    let returning = insert.returning.unwrap();
    assert_eq!(returning.old_alias.unwrap(), "o");
    assert_eq!(returning.items.len(), 2);

    assert_eq!(parse_as!(Insert, "INSERT INTO t DEFAULT VALUES").source, InsertSource::DefaultValues);
    assert!(parse_as!(Insert, "INSERT INTO t (SELECT 1)").columns.is_empty());
}

#[test]
fn update_and_delete() {
    let update =
        parse_as!(Update, "UPDATE t SET a = DEFAULT, b = b + 1 FROM u WHERE t.id = u.id RETURNING t.*");
    assert!(update.alias.is_none());
    assert_eq!((update.assignments.len(), update.from.len()), (2, 1));
    let delete = parse_as!(Delete, "WITH x AS (SELECT 1) DELETE FROM ONLY t AS d USING x WHERE d.id = 1");
    assert!(delete.with.is_some() && delete.table.only);
    assert_eq!(delete.using.len(), 1);
}

#[test]
fn merge() {
    let merge = parse_as!(
        Merge,
        "MERGE INTO t USING s ON t.id = s.id
         WHEN MATCHED AND s.gone THEN DELETE
         WHEN MATCHED THEN UPDATE SET a = s.a
         WHEN NOT MATCHED THEN INSERT (id) VALUES (s.id)
         WHEN NOT MATCHED BY SOURCE THEN DO NOTHING
         RETURNING merge_action(), t.*"
    );
    let kinds: Vec<_> = merge.clauses.iter().map(|c| c.matched).collect();
    use MergeMatch::*;
    assert_eq!(kinds, [Matched, Matched, NotMatchedByTarget, NotMatchedBySource]);
    assert!(merge.clauses[0].condition.is_some());
}

// ------------------------------------------------------------------------- DDL

fn columns(table: &CreateTable) -> Vec<&ColumnDef> {
    let columns = table.elements.iter().filter_map(|element| match element {
        TableElement::Column(column) => Some(column),
        _ => None,
    });
    columns.collect()
}

#[test]
fn create_table_columns() {
    let table = parse_as!(
        CreateTable,
        r#"CREATE TABLE IF NOT EXISTS app."User" (
            id bigint GENERATED ALWAYS AS IDENTITY (START WITH 10 INCREMENT BY -1) PRIMARY KEY,
            email varchar(255) COLLATE "C" NOT NULL CONSTRAINT email_key UNIQUE,
            n int DEFAULT 1 + 1 NOT NULL CHECK (n > 0) NO INHERIT,
            org_id uuid REFERENCES orgs (id) ON DELETE CASCADE ON UPDATE SET NULL DEFERRABLE INITIALLY DEFERRED,
            full_name text GENERATED ALWAYS AS (a || b) STORED
        )"#
    );
    assert!(table.if_not_exists);
    assert_eq!((table.name.schema(), table.name.name()), (Some("app"), "User"));
    let columns = columns(&table);
    let [id, email, n, org_id, full_name] = columns[..] else { panic!() };

    let ColumnConstraintKind::Identity { always: true, options } = &id.constraints[0].kind else { panic!() };
    assert_eq!(options[..], [SequenceOption::Start(10), SequenceOption::Increment(-1)]);
    assert!(matches!(id.constraints[1].kind, ColumnConstraintKind::PrimaryKey { .. }));

    assert_eq!(email.collation.as_ref().unwrap().name(), "C");
    assert_eq!(email.constraints[0].kind, ColumnConstraintKind::NotNull);
    assert_eq!(email.constraints[1].name.as_ref().unwrap(), &"email_key");

    // The default must stop before NOT NULL.
    let ColumnConstraintKind::Default(default) = &n.constraints[0].kind else { panic!() };
    assert_eq!(*default, pgc::parse_expr("1 + 1").unwrap());
    assert!(n.constraints[2].attributes.no_inherit);

    let reference = &org_id.constraints[0];
    let ColumnConstraintKind::References(target) = &reference.kind else { panic!() };
    assert_eq!(target.on_delete, Some(ReferentialAction::Cascade));
    assert_eq!(target.on_update, Some(ReferentialAction::SetNull(vec![])));
    assert_eq!(reference.attributes.deferrable, Some(true));
    assert_eq!(reference.attributes.initially_deferred, Some(true));

    assert!(matches!(
        full_name.constraints[0].kind,
        ColumnConstraintKind::Generated { storage: GeneratedStorage::Stored, .. }
    ));
}

#[test]
fn create_table_constraints() {
    let table = parse_as!(
        CreateTable,
        "CREATE UNLOGGED TABLE t (
            LIKE base INCLUDING ALL EXCLUDING INDEXES,
            exclude int,
            CONSTRAINT pk PRIMARY KEY (a, b) INCLUDE (c),
            UNIQUE NULLS NOT DISTINCT (a),
            FOREIGN KEY (a, b) REFERENCES u MATCH FULL,
            EXCLUDE USING gist (room WITH =, during WITH &&) WHERE (active),
            CHECK (a > 0) NOT ENFORCED
        ) INHERITS (p) PARTITION BY RANGE (a, lower(b) text_ops) WITH (fillfactor = 70) TABLESPACE ts"
    );
    assert_eq!(table.persistence, Persistence::Unlogged);
    assert_eq!(table.elements.len(), 7);
    assert_eq!(columns(&table)[0].name, "exclude");
    assert!(matches!(&table.elements[0], TableElement::Like { options, .. } if options.len() == 2));
    let TableElement::Constraint(exclude) = &table.elements[5] else { panic!() };
    let TableConstraintKind::Exclude { elements, filter: Some(_), .. } = &exclude.kind else { panic!() };
    assert_eq!(elements[1].operator.symbol, "&&");
    let partition = table.partition_by.unwrap();
    assert_eq!(partition.strategy, PartitionStrategy::Range);
    assert_eq!(partition.keys[1].opclass.as_ref().unwrap().name(), "text_ops");
    let value = ParameterValue::Literal(Literal::Integer(70));
    assert_eq!(table.options.parameters[0].value, Some(value));
}

#[test]
fn partitions() {
    let bound = |sql: &str| parse_as!(CreateTable, sql).partition_of.unwrap().bound;
    assert!(matches!(
        bound("CREATE TABLE p PARTITION OF t FOR VALUES FROM (MINVALUE, 1) TO (10, MAXVALUE)"),
        PartitionBound::Range { from, to } if from.len() == 2 && to.len() == 2
    ));
    assert!(matches!(
        bound("CREATE TABLE p PARTITION OF t (a NOT NULL) FOR VALUES IN ('x', NULL)"),
        PartitionBound::In(values) if values.len() == 2
    ));
    assert_eq!(
        bound("CREATE TABLE p PARTITION OF t FOR VALUES WITH (MODULUS 4, REMAINDER 1)"),
        PartitionBound::Hash { modulus: 4, remainder: 1 }
    );
    assert_eq!(bound("CREATE TABLE p PARTITION OF t DEFAULT"), PartitionBound::Default);
}

#[test]
fn create_table_as() {
    let table =
        parse_as!(CreateTableAs, "CREATE TEMP TABLE t (a, b) ON COMMIT DROP AS SELECT 1, 2 WITH NO DATA");
    assert_eq!(table.persistence, Persistence::Temporary);
    assert_eq!(table.options.on_commit, Some(OnCommit::Drop));
    assert_eq!(table.columns, ["a", "b"]);
    assert!(!table.with_data);
}

#[test]
fn create_index() {
    let index = parse_as!(
        CreateIndex,
        "CREATE UNIQUE INDEX CONCURRENTLY i ON s.t USING btree
         (a DESC NULLS FIRST, lower(b) COLLATE \"C\" text_pattern_ops, (c + 1), d nulls last)
         INCLUDE (e) WHERE a IS NOT NULL"
    );
    assert!(index.unique && index.concurrently && index.filter.is_some());
    let [a, b, c, d] = &index.elements[..] else { panic!() };
    assert_eq!((&a.direction, a.nulls), (&Some(SortDirection::Desc), Some(NullsOrder::First)));
    assert_eq!(b.opclass.as_ref().unwrap().name(), "text_pattern_ops");
    assert!(matches!(c.expr.kind, ExprKind::Binary { .. }));
    assert_eq!((&d.opclass, d.nulls), (&None, Some(NullsOrder::Last)));
    assert_eq!(index.options.include, ["e"]);
}

#[test]
fn views() {
    let view = parse_as!(
        CreateView,
        "CREATE OR REPLACE VIEW v (a) WITH (security_invoker = true) AS SELECT 1 WITH LOCAL CHECK OPTION"
    );
    assert!(view.or_replace);
    assert_eq!(view.parameters[0].value, Some(ParameterValue::Word("true".into())));
    assert_eq!(view.check_option, Some(CheckOption::Local));
    let view = parse_as!(CreateMaterializedView, "CREATE MATERIALIZED VIEW v AS SELECT 1 WITH NO DATA");
    assert!(!view.with_data);
}

#[test]
fn types_domains_and_sequences() {
    let definition = |sql: &str| parse_as!(CreateType, sql).definition;
    assert_eq!(
        definition("CREATE TYPE mood AS ENUM ('sad', 'ok')"),
        TypeDefinition::Enum(vec!["sad".into(), "ok".into()])
    );
    assert!(matches!(
        definition("CREATE TYPE p AS (x int, y text COLLATE \"C\")"),
        TypeDefinition::Composite(attributes) if attributes.len() == 2
    ));
    assert!(matches!(
        definition("CREATE TYPE r AS RANGE (subtype = timestamp with time zone)"),
        TypeDefinition::Range(params) if matches!(params[0].value, Some(ParameterValue::Type(_)))
    ));
    let domain = parse_as!(CreateDomain, "CREATE DOMAIN d AS text NOT NULL CHECK (value <> '')");
    assert_eq!(domain.constraints.len(), 2);
    let sequence = parse_as!(
        CreateSequence,
        "CREATE SEQUENCE s AS bigint MINVALUE -9223372036854775808 NO MAXVALUE OWNED BY t.id"
    );
    assert_eq!(sequence.options[1], SequenceOption::MinValue(Some(i64::MIN)));
    assert_eq!(sequence.options[2], SequenceOption::MaxValue(None));
}

#[test]
fn functions() {
    let function = parse_as!(
        CreateFunction,
        "CREATE OR REPLACE FUNCTION f(a int, OUT b text, double precision, c t.x%TYPE DEFAULT 1, VARIADIC d int[])
         RETURNS SETOF record LANGUAGE plpgsql STABLE STRICT SECURITY DEFINER SET search_path = public, pg_temp
         AS $$ BEGIN; END $$"
    );
    let names: Vec<_> = function.params.iter().map(|p| p.name.as_ref().map(|n| n.name.as_str())).collect();
    assert_eq!(names, [Some("a"), Some("b"), None, Some("c"), Some("d")]);
    assert_eq!(function.params[1].mode, Some(ParamMode::Out));
    assert!(function.params[3].data_type.column_type && function.params[3].default.is_some());
    assert!(matches!(&function.returns, Some(FunctionReturns::Type(t)) if t.setof));
    assert_eq!(function.volatility, Some(Volatility::Stable));
    assert_eq!((function.strict, function.security_definer), (Some(true), Some(true)));
    assert!(matches!(&function.settings[0], FunctionSetting::Set(set) if set.values.len() == 2));
    assert!(
        matches!(&function.body, Some(FunctionBody::Source { definition, .. }) if definition.contains("END"))
    );

    let function = parse_as!(
        CreateFunction,
        "CREATE FUNCTION f() RETURNS TABLE (a int, b text) BEGIN ATOMIC SELECT 1; SELECT CASE WHEN a THEN 1 END; END"
    );
    assert!(matches!(&function.returns, Some(FunctionReturns::Table(columns)) if columns.len() == 2));
    assert!(matches!(&function.body, Some(FunctionBody::Atomic(body)) if body.len() == 2));
}

#[test]
fn triggers_and_policies() {
    let trigger = parse_as!(
        CreateTrigger,
        "CREATE TRIGGER t BEFORE INSERT OR UPDATE OF a, b ON s.t FOR EACH ROW
         WHEN (old.a IS DISTINCT FROM new.a) EXECUTE FUNCTION f('x', 1)"
    );
    assert_eq!(
        trigger.events[1],
        TriggerEvent::Update(parse_as!(CreateTableAs, "CREATE TABLE t (a, b) AS SELECT 1").columns)
    );
    assert!(trigger.for_each_row && trigger.when.is_some());
    assert_eq!(trigger.args, ["x", "1"]);
    let policy = parse_as!(
        CreatePolicy,
        "CREATE POLICY p ON t AS RESTRICTIVE FOR UPDATE TO public, bob USING (a) WITH CHECK (b)"
    );
    assert!(!policy.permissive);
    assert_eq!(policy.command, PolicyCommand::Update);
    assert_eq!(policy.roles[0], Role::Public);
}

#[test]
fn alter_table() {
    let alter = parse_as!(
        AlterTable,
        "ALTER TABLE IF EXISTS ONLY t
            ADD COLUMN IF NOT EXISTS a int NOT NULL,
            DROP b CASCADE,
            ALTER c TYPE bigint USING c::bigint,
            ALTER COLUMN d SET DEFAULT now(),
            ALTER e SET GENERATED BY DEFAULT SET CACHE 5 RESTART,
            ADD CONSTRAINT k UNIQUE USING INDEX i,
            ADD FOREIGN KEY (a) REFERENCES u NOT VALID,
            DROP CONSTRAINT IF EXISTS z,
            ENABLE ROW LEVEL SECURITY,
            OWNER TO CURRENT_USER"
    );
    assert!(alter.if_exists && alter.only);
    assert_eq!(alter.actions.len(), 10);
    assert!(matches!(
        &alter.actions[4],
        AlterTableAction::AlterColumn { action: AlterColumnAction::SetIdentity { always: Some(false), options }, .. }
            if options.len() == 2
    ));
    let AlterTableAction::AddConstraint(key) = &alter.actions[6] else { panic!() };
    assert!(key.attributes.not_valid);

    let rename = parse_as!(AlterTable, "ALTER TABLE t RENAME a TO b");
    assert!(matches!(rename.actions[0], AlterTableAction::RenameColumn { .. }));
    let attach = parse_as!(AlterTable, "ALTER TABLE t ATTACH PARTITION p FOR VALUES IN (1)");
    assert!(matches!(attach.actions[0], AlterTableAction::AttachPartition { bound: Some(_), .. }));
}

#[test]
fn alter_others() {
    let alter = parse_as!(AlterType, "ALTER TYPE mood ADD VALUE IF NOT EXISTS 'meh' BEFORE 'ok'");
    assert!(matches!(
        &alter.actions[0],
        AlterTypeAction::AddValue { position: Some(EnumPosition::Before(label)), .. } if label == "ok"
    ));
    parse_as!(AlterDomain, "ALTER DOMAIN d ADD CONSTRAINT c CHECK (value > 0)");
    parse_as!(AlterSequence, "ALTER SEQUENCE s RESTART WITH 5");
    parse_as!(AlterObject, "ALTER FUNCTION f(int) OWNER TO bob");
    parse_as!(AlterDefaultPrivileges, "ALTER DEFAULT PRIVILEGES IN SCHEMA a GRANT SELECT ON TABLES TO b");
}

#[test]
fn drop_comment_and_grant() {
    let drop = parse_as!(Drop, "DROP TABLE IF EXISTS a, s.b CASCADE");
    assert!(drop.if_exists && drop.cascade);
    assert_eq!(drop.objects.len(), 2);
    let comment = parse_as!(Comment, "COMMENT ON COLUMN s.t.c IS 'hi'");
    assert!(matches!(
        comment.object,
        ObjectRef::Named { kind: ObjectKind::Column, name } if name.to_string() == "s.t.c"
    ));
    assert_eq!(comment.text.unwrap(), "hi");
    let grant = parse_as!(Grant, "GRANT SELECT (a, b), UPDATE ON t TO PUBLIC WITH GRANT OPTION");
    let Privileges::List(privileges) = grant.privileges else { panic!() };
    assert_eq!((privileges.len(), privileges[0].columns.len()), (2, 2));
    assert!(grant.with_grant_option);
    let grant = parse_as!(Grant, "GRANT USAGE ON SCHEMA a, b TO c");
    assert!(matches!(grant.target, Some(GrantTarget::Objects(objects)) if objects.len() == 2));
}

#[test]
fn notifications() {
    let notify = parse_as!(Notify, "NOTIFY Jobs, 'it''s done'");
    assert_eq!((notify.channel.name.as_str(), notify.payload.as_deref()), ("jobs", Some("it's done")));
    assert_eq!(parse_as!(Notify, "notify \"Jobs\"").payload, None);
    assert_eq!(parse_as!(Listen, "LISTEN \"Jobs\"").name, "Jobs");
    assert_eq!(parse_as!(Unlisten, "unlisten jobs").map(|c| c.name), Some("jobs".into()));
    assert_eq!(parse_as!(Unlisten, "UNLISTEN *"), None);
    for sql in ["NOTIFY jobs, 'x'", "NOTIFY \"Jobs\"", "LISTEN jobs", "UNLISTEN *", "UNLISTEN jobs"] {
        assert_eq!(pgc::to_sql(&parse(sql).unwrap()), format!("{sql};\n"));
    }
    // A payload is a string, never an expression.
    fails("NOTIFY jobs, $1", ErrorKind::Syntax, "1:14: expected a string, found `$1`");
}
