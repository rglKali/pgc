//! The rules.

use std::collections::HashSet;

use super::{Diagnostic, Edit, Options, Rule};
use crate::ast::visit::{Visitor, walk_statement};
use crate::ast::*;
use crate::format::Case;
use crate::keywords::{Category, Keyword};
use crate::lexer::{Token, TokenKind};
use crate::schema::Catalog;

pub const RULES: &[Rule] = &[
    Rule {
        name: "null-comparison",
        summary: "`= NULL` and `<> NULL`, which are never true",
        explanation: "A comparison with NULL is NULL, never true, so `WHERE a = NULL` matches no rows. \
Use `a IS NULL` or `a IS NOT NULL`, or `a IS [NOT] DISTINCT FROM b` to compare values that may be NULL.",
        fixable: true,
    },
    Rule {
        name: "not-in-subquery",
        summary: "`NOT IN (SELECT ...)`, which matches nothing if the subquery returns a NULL",
        explanation: "If the subquery returns a NULL, `x NOT IN (...)` is NULL for every x, and no row \
matches. It also cannot use an anti-join, so it is slow on large tables. Use \
`NOT EXISTS (SELECT 1 FROM ... WHERE ... = x)` instead.",
        fixable: false,
    },
    Rule {
        name: "limit-without-order",
        summary: "LIMIT or OFFSET without ORDER BY",
        explanation: "Without ORDER BY, rows come in whatever order the plan produces, which can change \
between runs: LIMIT returns arbitrary rows, and paging with OFFSET skips or repeats some. Add an ORDER \
BY that makes the order unique. `LIMIT 1` alone is allowed, for lookups by a unique key.",
        fixable: false,
    },
    Rule {
        name: "implicit-alias",
        summary: "an alias without AS",
        explanation: "`FROM users u` and `SELECT count(*) n` read like a typo, and a missing comma in a \
select list silently becomes an alias: `SELECT a b` is `SELECT a AS b`. Write AS.",
        fixable: true,
    },
    Rule {
        name: "unused-alias",
        summary: "a table alias that nothing refers to",
        explanation: "The alias of a table that no column refers to by it only adds a name to keep in \
mind. Remove it, or qualify the columns with it.",
        fixable: true,
    },
    Rule {
        name: "needless-quotes",
        summary: "a quoted name that does not need the quotes",
        explanation: "`\"users\"` is the same name as `users`. The quotes only add noise, and suggest the \
name needs them.",
        fixable: true,
    },
    Rule {
        name: "quoted-name",
        summary: "a new table, column, view, type or index whose name must always be quoted",
        explanation: "PostgreSQL folds unquoted names to lower case, so a name like \"UserId\" or \
\"order date\" must be quoted in every query, and `userid` silently means something else. Use lower \
case names with underscores: user_id.",
        fixable: false,
    },
    Rule {
        name: "prefer-timestamptz",
        summary: "a timestamp without time zone",
        explanation: "timestamptz stores an instant: it converts from and to the session's time zone. \
timestamp stores a wall-clock reading with no zone, so the same value means different instants to \
clients in different zones, and arithmetic across daylight saving changes is off. Use timestamptz, \
unless the value is a local time on purpose, such as an opening hour.",
        fixable: false,
    },
    Rule {
        name: "prefer-text",
        summary: "char(n) or varchar(n)",
        explanation: "char(n) pads values with spaces, which then compare and concatenate in surprising \
ways. varchar(n) is no faster than text, and changing n later rewrites or locks the table. Use text, \
with a CHECK (length(x) <= n) if the length matters.",
        fixable: false,
    },
    Rule {
        name: "prefer-jsonb",
        summary: "a json column",
        explanation: "json stores the text as given and parses it on every use; it cannot be indexed and \
has no equality. jsonb is parsed once, can be indexed with GIN, and has the full set of operators. Use \
json only to keep the exact text, key order and duplicate keys.",
        fixable: false,
    },
    Rule {
        name: "prefer-identity",
        summary: "serial, bigserial or smallserial",
        explanation: "The serial types are a shorthand for a sequence and a default, with odd permission \
and ownership rules. `bigint GENERATED ALWAYS AS IDENTITY` is the standard form, keeps the sequence \
tied to the column, and stops values from being set by mistake.",
        fixable: false,
    },
    Rule {
        name: "prefer-bigint-key",
        summary: "an integer or smallint key",
        explanation: "A 4-byte key runs out after about 2 billion values, counting those lost to \
rollbacks, and changing the type of a key and the foreign keys to it later is a long, locking \
migration. bigint costs 4 more bytes a row.",
        fixable: false,
    },
    Rule {
        name: "no-money",
        summary: "a money column",
        explanation: "money has a fixed number of decimal places that depends on the lc_monetary \
setting, so values change meaning between servers, and it cannot hold a currency. Use numeric, with a \
currency column if there is more than one.",
        fixable: false,
    },
    Rule {
        name: "primary-key",
        summary: "a table without a primary key",
        explanation: "Without a primary key, rows cannot be told apart reliably: duplicates creep in, \
logical replication cannot replicate updates and deletes, and tools that edit rows cannot find them. \
Add a primary key, an identity column if nothing else is unique.",
        fixable: false,
    },
    Rule {
        name: "foreign-key-type",
        summary: "a foreign key whose column type differs from the key it references",
        explanation: "A foreign key column of another type than the key it references works only while \
the values fit both: an integer column that references a bigint key fails once the keys pass 2^31. \
Comparing the two needs a cast, which can keep the index of either from being used in joins. Give the \
column the type of the key it references.",
        fixable: false,
    },
    Rule {
        name: "foreign-key-index",
        summary: "a foreign key whose columns no index starts with",
        explanation: "PostgreSQL indexes the referenced key, but not the referencing columns. Without an \
index on them, deleting or updating a referenced row scans the whole referencing table, under lock, \
and joins on the foreign key are slow. Create an index that starts with the foreign key's columns.",
        fixable: false,
    },
    Rule {
        name: "plpgsql",
        summary: "a PL/pgSQL function that cannot work: bad syntax, or names that do not exist",
        explanation: "PostgreSQL checks only the syntax of a PL/pgSQL function when it is created, and \
migrations turn even that off (`set check_function_bodies = false`). A column that is renamed or \
dropped, a field of `new` that the trigger's table does not have, a variable that is also a column, \
or a RAISE with the wrong number of values fails only when the function runs: in production, at the \
first insert or update that fires the trigger. pgc reads the body and checks every expression and \
query in it against the schema, with the function's variables, and `new` and `old` as the rows of \
each table whose triggers call it. Dynamic SQL (`execute`) is not checked. Fix the body; if pgc is \
wrong, end the line in the body with `-- noqa: plpgsql`.",
        fixable: false,
    },
];

pub(super) fn check(
    source: &str,
    statements: &[Statement],
    tokens: &[Token],
    catalog: &Catalog,
    options: &Options,
) -> Vec<Diagnostic> {
    let mut linter = Linter { source, tokens, catalog, options, found: Vec::new() };
    for statement in statements {
        linter.statement(statement);
    }
    linter.needless_quotes();
    linter.found
}

struct Linter<'a> {
    source: &'a str,
    tokens: &'a [Token],
    catalog: &'a Catalog,
    options: &'a Options,
    found: Vec<Diagnostic>,
}

impl<'a> Linter<'a> {
    fn report(&mut self, rule: &'static str, message: impl Into<String>, span: Span, fix: Vec<Edit>) {
        self.found.push(Diagnostic { rule, message: message.into(), span, fix });
    }

    fn keyword(&self, word: &str) -> String {
        match self.options.keywords {
            Case::Lower => word.to_lowercase(),
            Case::Upper => word.to_uppercase(),
        }
    }

    /// The index of the token that starts at `offset`.
    fn token_at(&self, offset: usize) -> Option<usize> {
        self.tokens.binary_search_by_key(&offset, |t| t.span.start).ok()
    }

    fn raw(&self, i: usize) -> &str {
        let span = self.tokens[i].span;
        &self.source[span.start..span.end]
    }

    fn statement(&mut self, statement: &Statement) {
        let mut visitor = Collect::default();
        walk_statement(&mut visitor, statement);
        for expr in &visitor.exprs {
            self.expr(expr);
        }
        for select in &visitor.selects {
            self.aliases(select, &visitor.qualifiers);
        }
        for table in &visitor.tables {
            let Some(alias) = table_alias(table) else { continue };
            let unused = self.found.iter().any(|d| d.rule == "unused-alias" && d.span == alias.name.span);
            if !unused {
                self.implicit_alias(&alias.name);
            }
        }
        if let StatementKind::Query(query) = &statement.kind {
            self.limit(query);
        }
        self.schema(statement);
        if let StatementKind::CreateFunction(function) = &statement.kind {
            self.plpgsql(function, statement.span);
        }
    }

    /// Checks the body of a PL/pgSQL function, at its place in the file.
    fn plpgsql(&mut self, function: &crate::ast::CreateFunction, span: Span) {
        let is_plpgsql = function.language.as_ref().is_some_and(|l| l.name.eq_ignore_ascii_case("plpgsql"));
        let Some(crate::ast::FunctionBody::Source { definition, .. }) = &function.body else { return };
        if !is_plpgsql {
            return;
        }
        // The string token that holds the body, and where each byte of the
        // body is in the file.
        let Some(token) = self.tokens.iter().find(|t| {
            t.span.start >= span.start
                && t.span.end <= span.end
                && matches!(&t.kind, crate::lexer::TokenKind::String(text) if text == definition)
        }) else {
            return;
        };
        let raw = &self.source[token.span.start..token.span.end];
        let offsets = body_offsets(raw, token.span.start);
        let at = |offset: usize| offsets.get(offset).copied().unwrap_or(token.span.end);
        let mut found = Vec::new();
        for finding in crate::plpgsql::check(self.catalog, function, definition) {
            let span =
                Span { start: at(finding.span.start), end: at(finding.span.end).max(at(finding.span.start)) };
            found.push((finding.message, span));
        }
        let name = function.name.name().to_string();
        for (message, span) in found {
            self.report("plpgsql", format!("in {name}(): {message}"), span, vec![]);
        }
    }

    fn expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Binary { left, op, right } if ["=", "<>", "!="].contains(&op.symbol.as_str()) => {
                let null = |e: &Expr| matches!(e.kind, ExprKind::Literal(Literal::Null));
                let test = if op.symbol == "=" { "is null" } else { "is not null" };
                let message = format!("`{} NULL` is never true: use `{}`", op.symbol, test.to_uppercase());
                if null(right) {
                    let span = Span { start: left.span.end, end: expr.span.end };
                    let fix = vec![Edit { span, text: format!(" {}", self.keyword(test)) }];
                    self.report("null-comparison", message, expr.span, fix);
                } else if null(left) {
                    self.report("null-comparison", message, expr.span, vec![]);
                }
            }
            ExprKind::InSubquery { negated: true, .. } => self.report(
                "not-in-subquery",
                "NOT IN (SELECT ...) matches no rows if the subquery returns a NULL: use NOT EXISTS",
                expr.span,
                vec![],
            ),
            _ => {}
        }
    }

    fn limit(&mut self, query: &Query) {
        if !query.order_by.is_empty() {
            return;
        }
        let one = |e: &Expr| matches!(e.kind, ExprKind::Literal(Literal::Integer(1)));
        match (&query.limit, &query.offset) {
            (Some(limit), None) if one(&limit.count) => {}
            (Some(limit), _) => self.report(
                "limit-without-order",
                "LIMIT without ORDER BY returns arbitrary rows",
                limit.count.span,
                vec![],
            ),
            (None, Some(offset)) => self.report(
                "limit-without-order",
                "OFFSET without ORDER BY skips arbitrary rows",
                offset.span,
                vec![],
            ),
            (None, None) => {}
        }
    }

    /// Whether the token before `name` is `AS`.
    fn implicit_alias(&mut self, name: &Ident) {
        let Some(i) = self.token_at(name.span.start) else { return };
        if i == 0 || matches!(self.tokens[i - 1].kind, TokenKind::Keyword(Keyword::As)) {
            return;
        }
        let fix = vec![Edit {
            span: Span { start: name.span.start, end: name.span.start },
            text: format!("{} ", self.keyword("as")),
        }];
        self.report("implicit-alias", format!("alias {} without AS", name.name), name.span, fix);
    }

    fn aliases(&mut self, select: &Select, qualifiers: &HashSet<String>) {
        for item in &select.items {
            if let Some(alias) = &item.alias {
                self.implicit_alias(alias);
            }
        }
        let mut tables = Vec::new();
        for table in &select.from {
            plain_tables(table, &mut tables);
        }
        for (relation, alias) in tables {
            let Some(alias) = alias else { continue };
            if alias.name.name == relation.name.name() || qualifiers.contains(&alias.name.name) {
                continue;
            }
            // From the end of the table name, through `AS`, to the end of the alias.
            let fix = match self.token_at(alias.name.span.start) {
                Some(i) if i > 0 => {
                    let before = if matches!(self.tokens[i - 1].kind, TokenKind::Keyword(Keyword::As)) {
                        i - 1
                    } else {
                        i
                    };
                    let start = self.tokens[before - 1].span.end;
                    vec![Edit { span: Span { start, end: alias.name.span.end }, text: String::new() }]
                }
                _ => vec![],
            };
            let message = format!("alias {} is never used", alias.name.name);
            self.report("unused-alias", message, alias.name.span, fix);
        }
    }

    fn needless_quotes(&mut self) {
        for i in 0..self.tokens.len() {
            let TokenKind::Ident(name) = &self.tokens[i].kind else { continue };
            let raw = self.raw(i);
            let reserved = Keyword::lookup(name).is_some_and(|k| k.category() != Category::Unreserved);
            if !raw.starts_with('"') || !plain_name(name) || reserved {
                continue;
            }
            let span = self.tokens[i].span;
            let fix = vec![Edit { span, text: name.clone() }];
            self.report("needless-quotes", format!("{raw} does not need quotes"), span, fix);
        }
    }

    /// A name the statement creates.
    fn defined_name(&mut self, name: &Ident, what: &str) {
        let Some(i) = self.token_at(name.span.start) else { return };
        if self.raw(i).starts_with('"') && !plain_name(&name.name) {
            let message =
                format!("the {what} name {} must be quoted everywhere: use a lower case name", self.raw(i));
            self.report("quoted-name", message, name.span, vec![]);
        }
    }

    fn schema(&mut self, statement: &Statement) {
        match &statement.kind {
            StatementKind::CreateTable(table) => {
                let name = table.name.0.last().expect("a name has parts");
                self.defined_name(name, "table");
                let key: Vec<&str> = table
                    .elements
                    .iter()
                    .filter_map(|e| match e {
                        TableElement::Constraint(TableConstraint {
                            kind:
                                TableConstraintKind::PrimaryKey {
                                    key: ConstraintKey::Columns { columns, .. },
                                    ..
                                },
                            ..
                        }) if columns.len() == 1 => Some(columns[0].name.as_str()),
                        _ => None,
                    })
                    .collect();
                for element in &table.elements {
                    match element {
                        TableElement::Column(column) => {
                            self.column(column, key.contains(&column.name.name.as_str()));
                            self.column_foreign_key(&table.name, column);
                        }
                        TableElement::Constraint(constraint) => {
                            if let TableConstraintKind::ForeignKey { columns, target, .. } = &constraint.kind
                            {
                                let span = constraint.name.as_ref().map_or(columns[0].span, |n| n.span);
                                self.foreign_key(&table.name, columns, target, span);
                            }
                        }
                        TableElement::Like { .. } => {}
                    }
                }
                self.primary_key(table, name);
            }
            StatementKind::AlterTable(alter) => {
                for action in &alter.actions {
                    match action {
                        AlterTableAction::AddColumn { column, .. } => {
                            self.column(column, false);
                            self.column_foreign_key(&alter.name, column);
                        }
                        AlterTableAction::AddConstraint(constraint) => {
                            if let TableConstraintKind::ForeignKey { columns, target, .. } = &constraint.kind
                            {
                                let span = constraint.name.as_ref().map_or(columns[0].span, |n| n.span);
                                self.foreign_key(&alter.name, columns, target, span);
                            }
                        }
                        _ => {}
                    }
                }
            }
            StatementKind::CreateView(view) => self.defined_name(view.name.0.last().expect("parts"), "view"),
            StatementKind::CreateMaterializedView(view) => {
                self.defined_name(view.name.0.last().expect("parts"), "view")
            }
            StatementKind::CreateType(t) => self.defined_name(t.name.0.last().expect("parts"), "type"),
            StatementKind::CreateIndex(index) => {
                if let Some(name) = &index.name {
                    self.defined_name(name, "index");
                }
            }
            _ => {}
        }
    }

    fn column(&mut self, column: &ColumnDef, table_key: bool) {
        self.defined_name(&column.name, "column");
        let Some(data_type) = &column.data_type else { return };
        let name = data_type.name.name();
        let span = column.name.span;
        let column_name = &column.name.name;
        match name {
            "timestamp" => self.report(
                "prefer-timestamptz",
                format!("{column_name} is a timestamp without time zone: use timestamptz"),
                span,
                vec![],
            ),
            "bpchar" | "char" => {
                self.report("prefer-text", format!("{column_name} is char(n): use text"), span, vec![])
            }
            "varchar" if !data_type.modifiers.is_empty() => self.report(
                "prefer-text",
                format!("{column_name} is varchar(n): use text, with a CHECK on its length if it matters"),
                span,
                vec![],
            ),
            "json" => self.report("prefer-jsonb", format!("{column_name} is json: use jsonb"), span, vec![]),
            "money" => self.report("no-money", format!("{column_name} is money: use numeric"), span, vec![]),
            "serial" | "serial4" | "bigserial" | "serial8" | "smallserial" | "serial2" => self.report(
                "prefer-identity",
                format!("{column_name} is {name}: use bigint GENERATED ALWAYS AS IDENTITY"),
                span,
                vec![],
            ),
            _ => {}
        }
        let small = matches!(name, "int4" | "int2" | "serial" | "serial4" | "smallserial" | "serial2");
        let key = table_key
            || column.constraints.iter().any(|c| {
                matches!(
                    c.kind,
                    ColumnConstraintKind::PrimaryKey { .. } | ColumnConstraintKind::Identity { .. }
                )
            });
        if small && key && data_type.array_dims.is_empty() {
            self.report(
                "prefer-bigint-key",
                format!("{column_name} is a 4-byte key: use bigint"),
                span,
                vec![],
            );
        }
    }

    fn table(&self, name: &ObjectName) -> Option<&'a crate::schema::Table> {
        let catalog: &'a Catalog = self.catalog;
        let parts: Vec<&str> = name.0.iter().map(|i| i.name.as_str()).collect();
        match parts[..] {
            [table] => catalog.table("public", table),
            [schema, table] => catalog.table(schema, table),
            _ => None,
        }
    }

    fn primary_key(&mut self, table: &CreateTable, name: &Ident) {
        if table.partition_of.is_some()
            || table.of_type.is_some()
            || table.persistence == Persistence::Temporary
        {
            return;
        }
        // The model, as other statements may add a key later.
        let has_key = match self.table(&table.name) {
            Some(found) => {
                found.partition_of.is_some()
                    || found
                        .constraints
                        .iter()
                        .any(|c| matches!(c.kind, TableConstraintKind::PrimaryKey { .. }))
            }
            None => true,
        };
        if !has_key {
            self.report("primary-key", format!("table {} has no primary key", name.name), name.span, vec![]);
        }
    }

    fn column_foreign_key(&mut self, table: &ObjectName, column: &ColumnDef) {
        for constraint in &column.constraints {
            if let ColumnConstraintKind::References(target) = &constraint.kind {
                self.foreign_key(table, std::slice::from_ref(&column.name), target, column.name.span);
            }
        }
    }

    fn foreign_key(&mut self, table: &ObjectName, columns: &[Ident], target: &ForeignKeyTarget, span: Span) {
        let Some(found) = self.table(table) else { return };
        self.foreign_key_type(found, columns, target, span);
        let wanted: HashSet<&str> = columns.iter().map(|c| c.name.as_str()).collect();
        let starts_with = |first: Vec<&str>| {
            first.len() >= wanted.len()
                && first[..wanted.len()].iter().copied().collect::<HashSet<_>>() == wanted
        };
        let by_constraint = found.constraints.iter().any(|c| match &c.kind {
            TableConstraintKind::PrimaryKey { key: ConstraintKey::Columns { columns, .. }, .. }
            | TableConstraintKind::Unique { key: ConstraintKey::Columns { columns, .. }, .. } => {
                starts_with(columns.iter().map(|c| c.name.as_str()).collect())
            }
            _ => false,
        });
        let by_index = self.catalog.schemas.get(&found.name.schema).is_some_and(|schema| {
            schema.indexes.values().any(|index| {
                index.table == found.name
                    && starts_with(
                        index
                            .definition
                            .elements
                            .iter()
                            .map(|e| match &e.expr.kind {
                                ExprKind::Column(name) => name.name(),
                                _ => "",
                            })
                            .collect(),
                    )
            })
        });
        if !by_constraint && !by_index {
            let names: Vec<&str> = columns.iter().map(|c| c.name.as_str()).collect();
            let message = format!(
                "no index starts with the foreign key ({}): each delete from the table it references scans all of {}",
                names.join(", "),
                found.name.name
            );
            self.report("foreign-key-index", message, span, vec![]);
        }
    }
}

impl<'a> Linter<'a> {
    fn foreign_key_type(
        &mut self,
        table: &'a crate::schema::Table,
        columns: &[Ident],
        target: &ForeignKeyTarget,
        span: Span,
    ) {
        // An unqualified name is looked for in the referencing table's schema first.
        let referenced = match &target.table.0[..] {
            [name] => {
                let catalog: &'a Catalog = self.catalog;
                catalog.table(&table.name.schema, &name.name).or_else(|| self.table(&target.table))
            }
            _ => self.table(&target.table),
        };
        let Some(referenced) = referenced else { return };
        let key: Vec<String> = if target.columns.is_empty() {
            referenced
                .constraints
                .iter()
                .find_map(|c| match &c.kind {
                    TableConstraintKind::PrimaryKey {
                        key: ConstraintKey::Columns { columns, .. }, ..
                    } => Some(columns.iter().map(|c| c.name.clone()).collect()),
                    _ => None,
                })
                .unwrap_or_default()
        } else {
            target.columns.iter().map(|c| c.name.clone()).collect()
        };
        for (column, key) in columns.iter().zip(&key) {
            let (Some(from), Some(to)) = (table.column(&column.name), referenced.column(key)) else {
                continue;
            };
            if from.data_type != to.data_type {
                let message = format!(
                    "{} is {}, but {}.{}, which it references, is {}: give it the same type",
                    column.name,
                    type_name(&from.data_type),
                    referenced.name.name,
                    key,
                    type_name(&to.data_type)
                );
                self.report(
                    "foreign-key-type",
                    message,
                    if columns.len() == 1 { span } else { column.span },
                    vec![],
                );
            }
        }
    }
}

/// A type as people write it: `integer` rather than `pg_catalog.int4`.
/// Where each byte of a string's value is in the file, for a string token
/// at `start`: `$$` strings hold their value as it is, and quoted ones
/// double their quotes. One more offset, for the end of the value.
fn body_offsets(raw: &str, start: usize) -> Vec<usize> {
    if let Some(tag) = raw.strip_prefix('$') {
        let open = tag.find('$').map_or(1, |i| i + 2);
        return (0..=raw.len() - 2 * open).map(|i| start + open + i).collect();
    }
    let open = raw.find('\'').map_or(0, |i| i + 1);
    let bytes = raw.as_bytes();
    let mut offsets = Vec::new();
    let mut i = open;
    while i < raw.len().saturating_sub(1) {
        offsets.push(start + i);
        i += if bytes[i] == b'\'' { 2 } else { 1 };
    }
    offsets.push(start + raw.len() - 1);
    offsets
}

fn type_name(data_type: &crate::ast::DataType) -> String {
    let text = data_type.to_string();
    let text = text.strip_prefix("pg_catalog.").unwrap_or(&text);
    // Keywords and built-in names; a quoted name keeps its case.
    if text.contains('"') { text.to_string() } else { text.to_lowercase() }
}

/// A name that needs no quotes: lower case letters, digits, `_` and `$`.
fn plain_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase() || c == '_')
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '$')
}

fn table_alias(table: &TableRef) -> Option<&TableAlias> {
    match table {
        TableRef::Table { alias, .. } | TableRef::Subquery { alias, .. } => alias.as_ref(),
        TableRef::Function(function) => function.alias.as_ref(),
        TableRef::Join(_) => None,
    }
}

/// The tables in a `FROM` entry, with their aliases.
fn plain_tables<'a>(table: &'a TableRef, out: &mut Vec<(&'a RelationRef, Option<&'a TableAlias>)>) {
    match table {
        TableRef::Table { relation, alias, .. } => out.push((relation, alias.as_ref())),
        TableRef::Join(join) => {
            plain_tables(&join.left, out);
            plain_tables(&join.right, out);
        }
        _ => {}
    }
}

/// Everything a statement contains, and every name that qualifies a column.
#[derive(Default)]
struct Collect {
    exprs: Vec<Expr>,
    selects: Vec<Select>,
    tables: Vec<TableRef>,
    qualifiers: HashSet<String>,
}

impl Visitor for Collect {
    fn expr(&mut self, expr: &Expr) {
        match &expr.kind {
            ExprKind::Column(name) | ExprKind::Wildcard(Some(name)) => {
                // `u.id`, `u.*` and a whole row, `u`.
                for part in &name.0 {
                    self.qualifiers.insert(part.name.clone());
                }
            }
            _ => {}
        }
        self.exprs.push(expr.clone());
    }

    fn select(&mut self, select: &Select) {
        self.selects.push(select.clone());
    }

    fn table_ref(&mut self, table: &TableRef) {
        if !matches!(table, TableRef::Join(_)) {
            self.tables.push(table.clone());
        }
    }
}
