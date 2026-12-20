//! The types of a query's parameters and result columns, worked out from
//! the schema model alone, without a database.
//!
//! Result columns get their types from the tables and views they come from,
//! and from casts, operators and functions. Parameters get theirs from where
//! they are used: `email = $1` makes `$1` the type of `email`, as do
//! `INSERT` values and `UPDATE ... SET`. Where neither tells, the query
//! needs a cast, such as `$1::text`, and [`analyze`] says so.
//!
//! Nullability follows `NOT NULL` columns, outer joins, aggregates and the
//! functions used. A column alias ending in `!` or `?` overrides it:
//! `AS "total!"` is never null, `AS "name?"` may be.
//!
//! ```
//! use pgc::query::{analyze, Type};
//! use pgc::schema::Catalog;
//!
//! let mut catalog = Catalog::new();
//! let schema = "CREATE TABLE users (id bigint PRIMARY KEY, email text NOT NULL, name text);";
//! catalog.apply_all(&pgc::parse(schema).unwrap()).unwrap();
//!
//! let query = pgc::parse("SELECT id, name FROM users WHERE email = $1").unwrap();
//! let analysis = analyze(&catalog, &query[0]).unwrap();
//! assert_eq!(analysis.params[0].ty, Type::builtin("text"));
//! assert_eq!(analysis.params[0].name.as_deref(), Some("email"));
//! assert!(!analysis.columns[0].nullable && analysis.columns[1].nullable);
//! ```

mod builtin_functions;
mod functions;
mod notify;
mod types;

use std::collections::{BTreeMap, HashSet};

pub use notify::Notifications;
pub use types::Type;

use crate::ast::{
    Assignment, ConflictAction, ConflictTarget, Delete, Expr, ExprKind, FunctionCall, Indirection, Insert,
    InsertSource, IsTest, JoinCondition, JoinKind, Literal, ObjectName, OrderBy, QuantifiedOperand, Query,
    Returning, Select, SelectItem, SetExpr, Span, SqlValueFunction, Statement, StatementKind, TableAlias,
    TableFunctionCall, TableRef, Update,
};
use crate::schema::expr::figure_colname;
use crate::schema::{Catalog, QualifiedName, TypeKind};

/// A type, and whether the value can be `NULL`.
#[derive(Debug, Clone, PartialEq)]
pub struct Typed {
    pub ty: Type,
    pub nullable: bool,
}

/// A result column.
#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    pub name: String,
    pub ty: Type,
    pub nullable: bool,
}

/// A parameter: `$1` is the first.
#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    /// A name from where it is used, such as the column in `email = $1`.
    pub name: Option<String>,
    pub ty: Type,
    /// The parameter is used where `NULL` makes sense: compared with
    /// `IS NULL`, in `coalesce`, or for a column that can be null.
    pub nullable: bool,
}

/// The name PostgreSQL gives a column it cannot name after an expression.
pub const UNNAMED: &str = "?column?";

#[derive(Debug, Clone, PartialEq)]
pub struct Analysis {
    pub params: Vec<Param>,
    /// Empty for statements that return no rows.
    pub columns: Vec<Column>,
    /// The statement always returns exactly one row: an aggregate without
    /// `GROUP BY`, a `SELECT` without `FROM`, or an `INSERT` of one row
    /// that no conflict can skip.
    pub one_row: bool,
    /// The aliases that end in `!` or `?`, such as `"total!"`, where they
    /// are in the statement's text. The marks are for pgc: the SQL sent goes
    /// without them, so that PostgreSQL names the columns as pgc does.
    pub marks: Vec<Span>,
}

/// Why a query could not be analysed, and where in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Error {
    pub message: String,
    pub span: Span,
}

type R<T> = Result<T, Error>;

/// Works out the parameter and result types of a `SELECT`, `INSERT`,
/// `UPDATE` or `DELETE`. Unqualified names are looked up in `public`.
/// The names that SQL in a PL/pgSQL function can use besides columns: its
/// variables, and the types of its arguments for `$1`, `$2` and so on.
#[derive(Debug, Clone, Default)]
pub struct Variables {
    pub names: Vec<Variable>,
    pub params: Vec<Type>,
    /// Tables known by name only in the function: the transition tables of
    /// triggers (`referencing new table as inserted`).
    pub tables: Vec<(String, Vec<Column>)>,
    /// What a name that is both a column and a variable means.
    pub conflict: Conflict,
}

/// `#variable_conflict` in a PL/pgSQL body: what a name that is both a
/// column and a variable means.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Conflict {
    /// It is an error, as PostgreSQL has it by default.
    #[default]
    Error,
    UseVariable,
    UseColumn,
}

#[derive(Debug, Clone)]
pub struct Variable {
    pub name: String,
    pub ty: Type,
    /// The fields of a record or row, when they are known: `new` in a
    /// trigger has the columns of its table.
    pub fields: Option<Vec<Column>>,
}

impl Variables {
    fn get(&self, name: &str) -> Option<&Variable> {
        // The innermost declaration is last.
        self.names.iter().rev().find(|v| v.name == name)
    }
}

/// Analyses SQL in a PL/pgSQL function: a name that is not a column is
/// looked for in `variables`, and one that is both is ambiguous, as
/// PostgreSQL has it by default (`plpgsql.variable_conflict = error`).
///
/// Names that do not exist, or are ambiguous, do not stop the analysis:
/// they are the errors that come with the result, so that each is found.
pub fn analyze_with(
    catalog: &Catalog,
    statement: &Statement,
    variables: &Variables,
) -> (Result<Analysis, Error>, Vec<Error>) {
    let mut analyzer = Analyzer::new(catalog);
    analyzer.variables = Some(variables);
    analyzer.ctes.push(variables.tables.clone());
    analyzer.params = variables
        .params
        .iter()
        .map(|ty| Some(Param { name: None, ty: ty.clone(), nullable: true }))
        .collect();
    let result = analyzer.statement(statement).map(|columns| Analysis {
        params: vec![],
        columns,
        one_row: one_row(statement),
        marks: vec![],
    });
    (result, analyzer.name_errors.into_inner())
}

impl Error {
    /// Whether the error is about what pgc cannot infer, rather than about
    /// the query: a function or operator whose result type it does not
    /// know, or a value it cannot tell the type of. Such errors ask for a
    /// cast in queries; in function bodies they are no mistake.
    pub fn is_inference_gap(&self) -> bool {
        self.message.starts_with("pgc does not know") || self.message.starts_with("cannot tell")
    }
}

/// The columns of a table or view, if there is one of that name.
pub(crate) fn relation_columns(catalog: &Catalog, name: &QualifiedName) -> Option<Vec<Column>> {
    let ident = |name: &str| crate::ast::Ident { name: name.into(), span: Span::default() };
    let object = ObjectName(vec![ident(&name.schema), ident(&name.name)]);
    Analyzer::new(catalog).relation(&object, Span::default()).ok().map(|r| r.columns)
}

/// A type as written in the schema, as queries see it.
pub(crate) fn resolve_type(catalog: &Catalog, data_type: &crate::ast::DataType) -> Type {
    types::resolve(catalog, data_type)
}

pub fn analyze(catalog: &Catalog, statement: &Statement) -> Result<Analysis, Error> {
    let mut analyzer = Analyzer::new(catalog);
    let columns = analyzer.statement(statement)?;
    let mut params = Vec::new();
    for (i, param) in analyzer.params.iter().enumerate() {
        let number = i + 1;
        let span = analyzer.param_spans.get(&(number as u32)).copied().unwrap_or(statement.span);
        match param {
            Some(param) if !param.ty.is_unknown() => params.push(param.clone()),
            Some(_) => {
                return Err(Error {
                    message: format!(
                        "cannot tell the type of ${number} from where it is used; add a cast, such as ${number}::text"
                    ),
                    span,
                });
            }
            None => {
                return Err(Error {
                    message: format!("${number} is not used, but a later parameter is"),
                    span,
                });
            }
        }
    }
    let columns = columns
        .into_iter()
        .map(|column| Column {
            ty: if column.ty.is_unknown() { Type::builtin("text") } else { column.ty },
            ..column
        })
        .collect();
    Ok(Analysis { params, columns, one_row: one_row(statement), marks: analyzer.marked_aliases })
}

fn one_row(statement: &Statement) -> bool {
    match &statement.kind {
        StatementKind::Query(query) => query_one_row(query),
        StatementKind::Insert(insert) => {
            let one_source = match &insert.source {
                crate::ast::InsertSource::DefaultValues => true,
                crate::ast::InsertSource::Query(query) => {
                    matches!(&query.body, SetExpr::Values(rows) if rows.len() == 1)
                        && query.limit.is_none()
                        && query.offset.is_none()
                }
            };
            // DO NOTHING, and DO UPDATE ... WHERE, can skip the row.
            let kept = match &insert.on_conflict {
                None => true,
                Some(on_conflict) => {
                    matches!(on_conflict.action, crate::ast::ConflictAction::DoUpdate { filter: None, .. })
                }
            };
            one_source && kept && insert.returning.is_some()
        }
        _ => false,
    }
}

fn query_one_row(query: &Query) -> bool {
    if query.limit.is_some() || query.offset.is_some() {
        return false;
    }
    match &query.body {
        SetExpr::Values(rows) => rows.len() == 1,
        SetExpr::Query(inner) => query_one_row(inner),
        SetExpr::Select(select) => {
            if select.group_by.is_some() || select.having.is_some() {
                return false;
            }
            if select.from.is_empty() {
                return select.filter.is_none();
            }
            select.items.iter().any(|item| has_aggregate(&item.expr))
        }
        _ => false,
    }
}

/// Whether an expression calls an aggregate of its own query's rows: not a
/// window function, and not in a subquery.
fn has_aggregate(expr: &Expr) -> bool {
    use crate::ast::visit::{Visitor, walk_expr};
    /// The aggregate calls, as addresses, and those inside subqueries.
    #[derive(Default)]
    struct Find {
        aggregates: HashSet<*const Expr>,
        nested: HashSet<*const Expr>,
    }
    impl Visitor for Find {
        fn expr(&mut self, expr: &Expr) {
            if let ExprKind::Function(call) = &expr.kind
                && call.over.is_none()
                && call.name.0.len() == 1
                && functions::is_aggregate(&call.name.name().to_lowercase())
            {
                self.aggregates.insert(expr);
            }
        }
        fn query(&mut self, query: &Query) {
            let mut inner = Find::default();
            crate::ast::visit::walk_set_expr(&mut inner, &query.body);
            self.nested.extend(inner.aggregates);
        }
    }
    let mut find = Find::default();
    walk_expr(&mut find, expr);
    find.aggregates.difference(&find.nested).next().is_some()
}

/// A table, view, subquery or function in `FROM`, with its columns.
#[derive(Debug, Clone)]
struct Relation {
    /// The alias, or the table name.
    name: String,
    /// The table or view, for `schema.table.column`.
    table: Option<QualifiedName>,
    columns: Vec<Column>,
}

/// The relations of one `FROM` clause, and the columns of `USING` joins,
/// which appear once although both sides have them.
#[derive(Default)]
struct Scope {
    relations: Vec<Relation>,
    using: Vec<String>,
}

/// What the context says about a value: its type, a name for a parameter,
/// and whether `NULL` fits.
#[derive(Clone)]
struct Hint {
    ty: Type,
    name: Option<String>,
    nullable: bool,
}

impl Hint {
    fn of(ty: Type) -> Hint {
        Hint { ty, name: None, nullable: false }
    }

    fn named(ty: Type, name: &str) -> Hint {
        Hint { ty, name: Some(name.to_string()), nullable: false }
    }
}

struct Analyzer<'a> {
    catalog: &'a Catalog,
    params: Vec<Option<Param>>,
    param_spans: BTreeMap<u32, Span>,
    /// Parameters used where `NULL` makes sense before their type was known.
    nullable_params: Vec<u32>,
    scopes: Vec<Scope>,
    /// Common table expressions, innermost `WITH` last.
    ctes: Vec<Vec<(String, Vec<Column>)>>,
    /// The output columns of the select being analysed, which `ORDER BY` and
    /// `GROUP BY` can name.
    outputs: Vec<Vec<Column>>,
    /// In PL/pgSQL, the function's variables.
    variables: Option<&'a Variables>,
    /// In PL/pgSQL, names that do not exist or are ambiguous: the analysis
    /// goes on, to find them all.
    name_errors: std::cell::RefCell<Vec<Error>>,
    /// The aliases that end in `!` or `?`.
    marked_aliases: Vec<Span>,
    /// Where each parameter got its type, by number.
    typed_at: BTreeMap<u32, Span>,
}

fn error<T>(message: impl Into<String>, span: Span) -> R<T> {
    Err(Error { message: message.into(), span })
}

/// Whether PostgreSQL takes a value of one type where the other is wanted,
/// without a cast. Only what it never converts by itself is false: enums,
/// to and from anything else, and text to a type that is not text. Other
/// pairs, such as int4 for int8, are left to PostgreSQL's own casts.
fn converts(from: &Type, to: &Type) -> bool {
    if from == to {
        return true;
    }
    let is_enum = |t: &Type| matches!(t, Type::Enum { .. });
    match (from, to) {
        (Type::Array(a), Type::Array(b)) => converts(a, b),
        _ if is_enum(from) || is_enum(to) => false,
        _ => !(from.is_text() && !to.is_text() && !to.is_unknown()),
    }
}

fn bool_type() -> Type {
    Type::builtin("bool")
}

/// The column an expression is, if it is one, for naming parameters.
fn column_name(expr: &Expr) -> Option<String> {
    match &expr.kind {
        ExprKind::Column(name) => Some(name.name().to_string()),
        ExprKind::Cast { expr, .. } | ExprKind::Collate { expr, .. } => column_name(expr),
        ExprKind::Function(call) if call.args.len() == 1 => column_name(&call.args[0].value),
        _ => None,
    }
}

fn plural(name: &str) -> String {
    if name.ends_with('s') { format!("{name}es") } else { format!("{name}s") }
}

/// The parameter an expression is, possibly cast.
fn param_number(expr: &Expr) -> Option<u32> {
    match &expr.kind {
        ExprKind::Param(number) => Some(*number),
        ExprKind::Cast { expr, .. } => param_number(expr),
        _ => None,
    }
}

impl<'a> Analyzer<'a> {
    fn new(catalog: &'a Catalog) -> Self {
        Analyzer {
            catalog,
            params: Vec::new(),
            param_spans: BTreeMap::new(),
            nullable_params: Vec::new(),
            scopes: Vec::new(),
            ctes: Vec::new(),
            outputs: Vec::new(),
            variables: None,
            name_errors: Default::default(),
            marked_aliases: Vec::new(),
            typed_at: BTreeMap::new(),
        }
    }

    fn statement(&mut self, statement: &Statement) -> R<Vec<Column>> {
        match &statement.kind {
            StatementKind::Query(query) => self.query(query, &[]),
            StatementKind::Insert(insert) => self.insert(insert),
            StatementKind::Update(update) => self.update(update),
            StatementKind::Delete(delete) => self.delete(delete),
            // A payload is a string, never a parameter: pg_notify takes one.
            StatementKind::Notify(_) | StatementKind::Listen(_) => Ok(Vec::new()),
            _ => error(
                "pgc generates code for SELECT, INSERT, UPDATE, DELETE, NOTIFY and LISTEN statements",
                statement.span,
            ),
        }
    }

    fn variable(&self, name: &str) -> Option<&'a Variable> {
        self.variables.and_then(|v| v.get(name))
    }

    /// A column that is also a variable cannot be told from it.
    fn not_a_variable(&self, column: &str, span: Span) -> R<()> {
        if self.variable(column).is_some() {
            self.bad_name(
                format!(
                    "{column} is ambiguous: it is both a column and a variable; qualify the column with its \
                     table, or rename the variable"
                ),
                span,
            )?;
        }
        Ok(())
    }

    /// A wrong name: in PL/pgSQL, noted, and the analysis goes on with a
    /// value of unknown type; in queries, the error.
    fn bad_name(&self, message: String, span: Span) -> R<Typed> {
        if self.variables.is_some() {
            self.name_errors.borrow_mut().push(Error { message, span });
            return Ok(Typed { ty: Type::Unknown, nullable: true });
        }
        error(message, span)
    }

    // ------------------------------------------------------------ statements

    /// The columns of a query. `hints` are the types its columns should
    /// have, as for the values of an `INSERT`.
    fn query(&mut self, query: &Query, hints: &[Hint]) -> R<Vec<Column>> {
        let with = query.with.is_some();
        if let Some(with) = &query.with {
            self.ctes.push(Vec::new());
            for cte in &with.ctes {
                let columns = self.cte(cte, with.recursive)?;
                self.ctes.last_mut().expect("pushed above").push((cte.name.name.clone(), columns));
            }
        }
        let columns = match &query.body {
            SetExpr::Select(select) => self.select(select, hints, &query.order_by)?,
            body => {
                let columns = self.set_expr(body, hints)?;
                self.order_by(&query.order_by, &columns)?;
                columns
            }
        };
        if let Some(limit) = &query.limit {
            self.expr(&limit.count, Some(&Hint::named(Type::builtin("int8"), "limit")))?;
        }
        if let Some(offset) = &query.offset {
            self.expr(offset, Some(&Hint::named(Type::builtin("int8"), "offset")))?;
        }
        if with {
            self.ctes.pop();
        }
        Ok(columns)
    }

    fn cte(&mut self, cte: &crate::ast::Cte, recursive: bool) -> R<Vec<Column>> {
        let rename = |mut columns: Vec<Column>| {
            for (column, name) in columns.iter_mut().zip(&cte.columns) {
                column.name = name.name.clone();
            }
            columns
        };
        // A recursive query refers to itself: its first part says its columns.
        if recursive
            && let StatementKind::Query(query) = &cte.statement.kind
            && let SetExpr::SetOperation { left, .. } = &query.body
        {
            let first = rename(self.set_expr(left, &[])?);
            self.ctes.last_mut().expect("in a WITH").push((cte.name.name.clone(), first));
            let columns = self.query(query, &[]);
            self.ctes.last_mut().expect("in a WITH").pop();
            return columns.map(rename);
        }
        let columns = match &cte.statement.kind {
            StatementKind::Query(query) => self.query(query, &[])?,
            StatementKind::Insert(insert) => self.insert(insert)?,
            StatementKind::Update(update) => self.update(update)?,
            StatementKind::Delete(delete) => self.delete(delete)?,
            _ => return error("this statement is not supported in WITH", cte.statement.span),
        };
        Ok(rename(columns))
    }

    fn set_expr(&mut self, body: &SetExpr, hints: &[Hint]) -> R<Vec<Column>> {
        match body {
            SetExpr::Select(select) => self.select(select, hints, &[]),
            SetExpr::Query(query) => self.query(query, hints),
            SetExpr::Values(rows) => {
                let mut columns: Vec<Column> = Vec::new();
                for row in rows {
                    // A parameter given as it is gets its column's type after
                    // the row's other values, as in PostgreSQL.
                    let order =
                        row.iter().enumerate().filter(|(_, v)| !matches!(v.kind, ExprKind::Param(_))).chain(
                            row.iter().enumerate().filter(|(_, v)| matches!(v.kind, ExprKind::Param(_))),
                        );
                    let mut typed_row: Vec<Option<Typed>> = vec![None; row.len()];
                    for (i, value) in order {
                        if matches!(value.kind, ExprKind::Default) {
                            continue;
                        }
                        let hint = hints.get(i).cloned().or_else(|| {
                            columns.get(i).filter(|c| !c.ty.is_unknown()).map(|c| Hint::of(c.ty.clone()))
                        });
                        typed_row[i] = Some(self.expr(value, hint.as_ref())?);
                    }
                    for (i, value) in row.iter().enumerate() {
                        let hint = hints.get(i).cloned().or_else(|| {
                            columns.get(i).filter(|c| !c.ty.is_unknown()).map(|c| Hint::of(c.ty.clone()))
                        });
                        if matches!(value.kind, ExprKind::Default) {
                            if columns.len() <= i {
                                let ty = hint.map_or(Type::Unknown, |h| h.ty);
                                columns.push(Column {
                                    name: format!("column{}", i + 1),
                                    ty,
                                    nullable: false,
                                });
                            }
                            continue;
                        }
                        let typed = typed_row[i].take().expect("typed above");
                        match columns.get_mut(i) {
                            Some(column) => {
                                column.nullable |= typed.nullable;
                                if column.ty.is_unknown() {
                                    column.ty = typed.ty;
                                }
                            }
                            None => columns.push(Column {
                                name: format!("column{}", i + 1),
                                ty: typed.ty,
                                nullable: typed.nullable,
                            }),
                        }
                    }
                }
                Ok(columns)
            }
            SetExpr::Table(relation) => {
                let span = relation.name.0.first().map_or(Span::default(), |i| i.span);
                Ok(self.relation(&relation.name, span)?.columns)
            }
            SetExpr::SetOperation { left, right, .. } => {
                let mut columns = self.set_expr(left, hints)?;
                let hints: Vec<Hint> = columns.iter().map(|c| Hint::of(c.ty.clone())).collect();
                let right = self.set_expr(right, &hints)?;
                for (column, other) in columns.iter_mut().zip(right) {
                    column.nullable |= other.nullable;
                    if column.ty.is_unknown() {
                        column.ty = other.ty;
                    }
                }
                Ok(columns)
            }
        }
    }

    fn select(&mut self, select: &Select, hints: &[Hint], order_by: &[OrderBy]) -> R<Vec<Column>> {
        if let Some(into) = &select.into {
            let span = into.name.0.first().map_or(Span::default(), |i| i.span);
            return error("SELECT INTO creates a table; it is not a query", span);
        }
        self.scopes.push(Scope::default());
        let result = self.select_in_scope(select, hints, order_by);
        self.scopes.pop();
        result
    }

    fn select_in_scope(&mut self, select: &Select, hints: &[Hint], order_by: &[OrderBy]) -> R<Vec<Column>> {
        for item in &select.from {
            self.add_from(item)?;
        }
        // In PostgreSQL's order, which decides the type of a parameter: the
        // first use that gives it one.
        let columns = self.select_items(&select.items, hints)?;
        if let Some(filter) = &select.filter {
            self.expr(filter, Some(&Hint::of(bool_type())))?;
        }
        self.outputs.push(columns.clone());
        let result = (|| {
            if let Some(group_by) = &select.group_by {
                for item in &group_by.items {
                    self.group_by_item(item)?;
                }
            }
            if let Some(having) = &select.having {
                self.expr(having, Some(&Hint::of(bool_type())))?;
            }
            if let Some(crate::ast::Distinct::On(exprs)) = &select.distinct {
                for expr in exprs {
                    self.expr(expr, None)?;
                }
            }
            for window in &select.windows {
                self.window(&window.spec)?;
            }
            for item in order_by {
                self.expr(&item.expr, None)?;
            }
            Ok(())
        })();
        self.outputs.pop();
        result.map(|()| columns)
    }

    fn group_by_item(&mut self, item: &crate::ast::GroupByItem) -> R<()> {
        use crate::ast::GroupByItem;
        match item {
            GroupByItem::Expr(expr) => {
                self.expr(expr, None)?;
            }
            GroupByItem::Empty => {}
            GroupByItem::Rollup(exprs) | GroupByItem::Cube(exprs) => {
                for expr in exprs {
                    self.expr(expr, None)?;
                }
            }
            GroupByItem::GroupingSets(items) => {
                for item in items {
                    self.group_by_item(item)?;
                }
            }
        }
        Ok(())
    }

    fn window(&mut self, spec: &crate::ast::WindowSpec) -> R<()> {
        for expr in &spec.partition_by {
            self.expr(expr, None)?;
        }
        for item in &spec.order_by {
            self.expr(&item.expr, None)?;
        }
        Ok(())
    }

    /// `ORDER BY` of a query that is not a plain select: it names output
    /// columns.
    fn order_by(&mut self, order_by: &[OrderBy], columns: &[Column]) -> R<()> {
        if order_by.is_empty() {
            return Ok(());
        }
        self.scopes.push(Scope {
            relations: vec![Relation { name: String::new(), table: None, columns: columns.to_vec() }],
            using: vec![],
        });
        let result = order_by.iter().try_for_each(|item| self.expr(&item.expr, None).map(|_| ()));
        self.scopes.pop();
        result
    }

    /// The columns of a select list or `RETURNING` clause.
    fn select_items(&mut self, items: &[SelectItem], hints: &[Hint]) -> R<Vec<Column>> {
        let mut columns = Vec::new();
        for item in items {
            match &item.expr.kind {
                ExprKind::Wildcard(None) => {
                    let scope = self.scopes.last().expect("a select has a scope");
                    let mut seen_using = Vec::new();
                    for relation in &scope.relations {
                        for column in &relation.columns {
                            if scope.using.contains(&column.name) {
                                if seen_using.contains(&column.name) {
                                    continue;
                                }
                                seen_using.push(column.name.clone());
                            }
                            columns.push(column.clone());
                        }
                    }
                    if scope.relations.is_empty() {
                        return error("SELECT * needs a FROM clause", item.expr.span);
                    }
                }
                ExprKind::Wildcard(Some(name)) => {
                    let relation = self.find_relation(name).ok_or_else(|| Error {
                        message: format!("no table {name} in FROM"),
                        span: item.expr.span,
                    })?;
                    columns.extend(relation.columns.clone());
                }
                _ => {
                    let hint = hints.get(columns.len());
                    let typed = self.expr(&item.expr, hint)?;
                    // `!` or `?` at the end of an alias says whether the
                    // column may be NULL; PostgreSQL's own `?column?` does not.
                    if let Some(alias) = &item.alias
                        && (alias.name.ends_with('!') || alias.name.ends_with('?'))
                    {
                        self.marked_aliases.push(alias.span);
                    }
                    let (name, nullable) = match &item.alias {
                        Some(alias) => match (alias.name.strip_suffix('!'), alias.name.strip_suffix('?')) {
                            (Some(name), _) => (name.to_string(), false),
                            (_, Some(name)) => (name.to_string(), true),
                            _ => (alias.name.clone(), typed.nullable),
                        },
                        None => (
                            figure_colname(&item.expr).map_or_else(|| UNNAMED.to_string(), |(name, _)| name),
                            typed.nullable,
                        ),
                    };
                    columns.push(Column { name, ty: typed.ty, nullable });
                }
            }
        }
        Ok(columns)
    }

    fn returning(&mut self, returning: &Option<Returning>) -> R<Vec<Column>> {
        match returning {
            Some(returning) => self.select_items(&returning.items, &[]),
            None => Ok(vec![]),
        }
    }

    /// The table a statement changes, as a relation named by its alias.
    fn target(&mut self, name: &ObjectName, alias: Option<&crate::ast::Ident>) -> R<Relation> {
        let span = name.0.first().map_or(Span::default(), |i| i.span);
        let mut relation = self.relation(name, span)?;
        if relation.table.as_ref().is_none_or(|t| self.catalog.table(&t.schema, &t.name).is_none()) {
            return error(format!("{name} is not a table"), span);
        }
        if let Some(alias) = alias {
            relation.name = alias.name.clone();
        }
        Ok(relation)
    }

    /// What a column of the target table says about a value for it.
    fn column_hint(relation: &Relation, column: &str, span: Span) -> R<Hint> {
        match relation.columns.iter().find(|c| c.name == column) {
            Some(found) => {
                Ok(Hint { ty: found.ty.clone(), name: Some(found.name.clone()), nullable: found.nullable })
            }
            None => error(
                format!(
                    "column {column} of {} does not exist{}",
                    relation.name,
                    crate::suggest::hint(column, relation.columns.iter().map(|c| c.name.as_str()))
                ),
                span,
            ),
        }
    }

    fn with(&mut self, with: &Option<crate::ast::With>) -> R<bool> {
        let Some(with) = with else { return Ok(false) };
        self.ctes.push(Vec::new());
        for cte in &with.ctes {
            let columns = self.cte(cte, with.recursive)?;
            self.ctes.last_mut().expect("pushed above").push((cte.name.name.clone(), columns));
        }
        Ok(true)
    }

    fn insert(&mut self, insert: &Insert) -> R<Vec<Column>> {
        let with = self.with(&insert.with)?;
        let target = self.target(&insert.table, insert.alias.as_ref())?;
        let hints: Vec<Hint> = if insert.columns.is_empty() {
            target
                .columns
                .iter()
                .map(|c| Hint { ty: c.ty.clone(), name: Some(c.name.clone()), nullable: c.nullable })
                .collect()
        } else {
            let mut hints = Vec::new();
            for column in &insert.columns {
                let hint = Self::column_hint(&target, &column.column.name, column.column.span)?;
                hints.push(if column.path.is_empty() { hint } else { Hint { ty: Type::Unknown, ..hint } });
            }
            hints
        };
        if let InsertSource::Query(query) = &insert.source {
            self.query(query, &hints)?;
        }
        self.scopes.push(Scope { relations: vec![target.clone()], using: vec![] });
        let result = (|| {
            if let Some(on_conflict) = &insert.on_conflict {
                match &on_conflict.target {
                    Some(ConflictTarget::Columns { elements, filter }) => {
                        for element in elements {
                            self.expr(&element.expr, None)?;
                        }
                        if let Some(filter) = filter {
                            self.expr(filter, Some(&Hint::of(bool_type())))?;
                        }
                    }
                    Some(ConflictTarget::Constraint(_)) | None => {}
                }
                if let ConflictAction::DoUpdate { assignments, filter } = &on_conflict.action {
                    let excluded = Relation { name: "excluded".into(), ..target.clone() };
                    self.scopes.last_mut().expect("pushed above").relations.push(excluded);
                    let result = (|| {
                        self.assignments(&target, assignments)?;
                        if let Some(filter) = filter {
                            self.expr(filter, Some(&Hint::of(bool_type())))?;
                        }
                        Ok(())
                    })();
                    // RETURNING does not see `excluded`.
                    self.scopes.last_mut().expect("pushed above").relations.pop();
                    result?;
                }
            }
            self.returning(&insert.returning)
        })();
        self.scopes.pop();
        if with {
            self.ctes.pop();
        }
        result
    }

    fn assignments(&mut self, target: &Relation, assignments: &[Assignment]) -> R<()> {
        // A parameter assigned as it is gets the column's type last, after
        // every other value, as in PostgreSQL.
        let mut bare = Vec::new();
        for assignment in assignments {
            match assignment {
                Assignment::Single { target: column, value } => {
                    let hint = Self::column_hint(target, &column.column.name, column.column.span)?;
                    let hint = if column.path.is_empty() { hint } else { Hint { ty: Type::Unknown, ..hint } };
                    if matches!(value.kind, ExprKind::Param(_)) {
                        bare.push((value, hint));
                    } else if !matches!(value.kind, ExprKind::Default) {
                        self.expr(value, Some(&hint))?;
                    }
                }
                Assignment::Multiple { targets, value } => {
                    let mut hints = Vec::new();
                    for column in targets {
                        hints.push(Self::column_hint(target, &column.column.name, column.column.span)?);
                    }
                    match &value.kind {
                        ExprKind::Row { items, .. } => {
                            for (item, hint) in items.iter().zip(hints) {
                                if matches!(item.kind, ExprKind::Param(_)) {
                                    bare.push((item, hint));
                                } else if !matches!(item.kind, ExprKind::Default) {
                                    self.expr(item, Some(&hint))?;
                                }
                            }
                        }
                        ExprKind::Subquery(query) => {
                            self.query(query, &hints)?;
                        }
                        _ => {
                            self.expr(value, None)?;
                        }
                    }
                }
            }
        }
        for (value, hint) in bare {
            self.expr(value, Some(&hint))?;
        }
        Ok(())
    }

    fn update(&mut self, update: &Update) -> R<Vec<Column>> {
        let with = self.with(&update.with)?;
        let target = self.target(&update.table.name, update.alias.as_ref())?;
        self.scopes.push(Scope { relations: vec![target.clone()], using: vec![] });
        let result = (|| {
            for item in &update.from {
                self.add_from(item)?;
            }
            // PostgreSQL reads WHERE and RETURNING before SET, which decides
            // the type of a parameter that more than one of them uses.
            if let Some(filter) = &update.filter {
                self.expr(filter, Some(&Hint::of(bool_type())))?;
            }
            let returning = self.returning(&update.returning)?;
            self.assignments(&target, &update.assignments)?;
            Ok(returning)
        })();
        self.scopes.pop();
        if with {
            self.ctes.pop();
        }
        result
    }

    fn delete(&mut self, delete: &Delete) -> R<Vec<Column>> {
        let with = self.with(&delete.with)?;
        let target = self.target(&delete.table.name, delete.alias.as_ref())?;
        self.scopes.push(Scope { relations: vec![target], using: vec![] });
        let result = (|| {
            for item in &delete.using {
                self.add_from(item)?;
            }
            if let Some(filter) = &delete.filter {
                self.expr(filter, Some(&Hint::of(bool_type())))?;
            }
            self.returning(&delete.returning)
        })();
        self.scopes.pop();
        if with {
            self.ctes.pop();
        }
        result
    }

    // ------------------------------------------------------------------ from

    /// Adds the relations of a `FROM` entry to the current scope.
    fn add_from(&mut self, item: &TableRef) -> R<()> {
        match item {
            TableRef::Table { relation, alias, .. } => {
                let span = relation.name.0.first().map_or(Span::default(), |i| i.span);
                let found = self.relation(&relation.name, span)?;
                self.push_relation(found, alias.as_ref());
            }
            TableRef::Subquery { query, alias, .. } => {
                let columns = self.query(query, &[])?;
                let relation = Relation { name: String::new(), table: None, columns };
                self.push_relation(relation, alias.as_ref());
            }
            TableRef::Function(function) => {
                let mut columns = Vec::new();
                let mut name = String::new();
                for item in &function.functions {
                    let found = self.table_function(item)?;
                    if name.is_empty() {
                        name = found.0;
                    }
                    columns.extend(found.1);
                }
                if function.with_ordinality {
                    columns.push(Column {
                        name: "ordinality".into(),
                        ty: Type::builtin("int8"),
                        nullable: false,
                    });
                }
                // `unnest(x) AS u` names the column u as well.
                if let Some(alias) = &function.alias
                    && alias.columns.is_empty()
                    && columns.len() == 1
                {
                    columns[0].name = alias.name.name.clone();
                }
                let relation = Relation { name, table: None, columns };
                self.push_relation(relation, function.alias.as_ref());
            }
            TableRef::Join(join) => {
                let start = self.scope().relations.len();
                self.add_from(&join.left)?;
                let middle = self.scope().relations.len();
                self.add_from(&join.right)?;
                let end = self.scope().relations.len();
                match &join.condition {
                    JoinCondition::On(condition) => {
                        self.expr(condition, Some(&Hint::of(bool_type())))?;
                    }
                    JoinCondition::Using { columns, .. } => {
                        let names: Vec<String> = columns.iter().map(|c| c.name.clone()).collect();
                        self.scope_mut().using.extend(names);
                    }
                    JoinCondition::Natural => {
                        let scope = self.scope();
                        let left: Vec<String> = scope.relations[start..middle]
                            .iter()
                            .flat_map(|r| r.columns.iter().map(|c| c.name.clone()))
                            .collect();
                        let common: Vec<String> = scope.relations[middle..end]
                            .iter()
                            .flat_map(|r| r.columns.iter().map(|c| c.name.clone()))
                            .filter(|name| left.contains(name))
                            .collect();
                        self.scope_mut().using.extend(common);
                    }
                    JoinCondition::None => {}
                }
                let nullable = match join.kind {
                    JoinKind::Left => middle..end,
                    JoinKind::Right => start..middle,
                    JoinKind::Full => start..end,
                    JoinKind::Inner | JoinKind::Cross => 0..0,
                };
                for relation in &mut self.scope_mut().relations[nullable] {
                    for column in &mut relation.columns {
                        column.nullable = true;
                    }
                }
            }
        }
        Ok(())
    }

    fn scope(&self) -> &Scope {
        self.scopes.last().expect("FROM is analysed in a scope")
    }

    fn scope_mut(&mut self) -> &mut Scope {
        self.scopes.last_mut().expect("FROM is analysed in a scope")
    }

    fn push_relation(&mut self, mut relation: Relation, alias: Option<&TableAlias>) {
        if let Some(alias) = alias {
            relation.name = alias.name.name.clone();
            for (column, name) in relation.columns.iter_mut().zip(&alias.columns) {
                column.name = name.name.clone();
            }
        }
        self.scope_mut().relations.push(relation);
    }

    /// A table, view or common table expression by name.
    fn relation(&mut self, name: &ObjectName, span: Span) -> R<Relation> {
        let parts: Vec<&str> = name.0.iter().map(|i| i.name.as_str()).collect();
        // The whole name, `schema.table`, where it is written.
        let span = match (name.0.first(), name.0.last()) {
            (Some(first), Some(last)) if first.span.end > 0 && last.span.end >= first.span.start => {
                Span { start: first.span.start, end: last.span.end }
            }
            _ => span,
        };
        if let [single] = parts[..] {
            for frame in self.ctes.iter().rev() {
                if let Some((cte, columns)) = frame.iter().rev().find(|(cte, _)| cte == single) {
                    return Ok(Relation { name: cte.clone(), table: None, columns: columns.clone() });
                }
            }
        }
        let (schema, object) = match parts[..] {
            [object] => ("public", object),
            [schema, object] => (schema, object),
            _ => return error(format!("{name} is not a table name"), span),
        };
        let Some(found) = self.catalog.schemas.get(schema) else {
            return error(format!("schema {schema} does not exist"), span);
        };
        let qualified = QualifiedName::new(schema, object);
        if let Some(table) = found.tables.get(object) {
            let columns = table
                .columns
                .iter()
                .map(|c| Column {
                    name: c.name.clone(),
                    ty: types::resolve(self.catalog, &c.data_type),
                    nullable: !c.not_null,
                })
                .collect();
            return Ok(Relation { name: object.to_string(), table: Some(qualified), columns });
        }
        if let Some(view) = found.views.get(object) {
            // The view's query, analysed on its own.
            let mut analyzer = Analyzer::new(self.catalog);
            let mut columns = analyzer.query(&view.query, &[]).map_err(|e| Error {
                message: format!("cannot tell the columns of view {qualified}: {}", e.message),
                span,
            })?;
            for (column, name) in columns.iter_mut().zip(&view.columns) {
                column.name = name.clone();
            }
            return Ok(Relation { name: object.to_string(), table: Some(qualified), columns });
        }
        // Suggestions are spelled as the name was: `tg.pages` for `tg.pagez`.
        let qualify = |n: &String| if parts.len() == 2 { format!("{schema}.{n}") } else { n.clone() };
        let names: Vec<String> = found.tables.keys().chain(found.views.keys()).map(qualify).collect();
        let written = qualify(&object.to_string());
        let hint = crate::suggest::hint(&written, names.iter().map(String::as_str));
        error(format!("relation {name} does not exist{hint}"), span)
    }

    fn find_relation(&self, name: &ObjectName) -> Option<&Relation> {
        let parts: Vec<&str> = name.0.iter().map(|i| i.name.as_str()).collect();
        self.scopes.iter().rev().flat_map(|scope| scope.relations.iter().rev()).find(|r| match parts[..] {
            [single] => r.name == single,
            [schema, table] => r.table.as_ref().is_some_and(|t| t.schema == schema && t.name == table),
            _ => false,
        })
    }

    /// The name and columns of a function in `FROM`.
    fn table_function(&mut self, item: &crate::ast::TableFunctionItem) -> R<(String, Vec<Column>)> {
        let call = match &item.call {
            TableFunctionCall::Call(call) => call,
            TableFunctionCall::Expr(expr) => {
                let typed = self.expr(expr, None)?;
                let name = figure_colname(expr).map_or_else(|| UNNAMED.to_string(), |(name, _)| name);
                return Ok((name.clone(), vec![Column { name, ty: typed.ty, nullable: typed.nullable }]));
            }
        };
        let name = call.name.name().to_string();
        let args = self.args(call, None)?;
        if !item.columns.is_empty() {
            let columns = item
                .columns
                .iter()
                .map(|c| Column {
                    name: c.name.name.clone(),
                    ty: types::resolve(self.catalog, &c.data_type),
                    nullable: true,
                })
                .collect();
            return Ok((name, columns));
        }
        if let Some(function) = self.user_function(call) {
            use crate::ast::FunctionReturns;
            let columns = match &function.definition.returns {
                Some(FunctionReturns::Table(columns)) => columns
                    .iter()
                    .map(|(column, ty)| Column {
                        name: column.name.clone(),
                        ty: types::resolve(self.catalog, ty),
                        nullable: true,
                    })
                    .collect(),
                Some(FunctionReturns::Type(ty)) => match types::resolve(self.catalog, ty) {
                    Type::Composite(composite) => self.composite_columns(&composite).unwrap_or_default(),
                    other => vec![Column { name: name.clone(), ty: other, nullable: true }],
                },
                None => return error(format!("{name} is a procedure"), call.name.0[0].span),
            };
            return Ok((name, columns));
        }
        match functions::table(&name, &args) {
            Some(columns) => Ok((
                name,
                columns
                    .into_iter()
                    .map(|(name, t)| Column { name, ty: t.ty, nullable: t.nullable })
                    .collect(),
            )),
            None => error(
                format!(
                    "pgc does not know the columns of {name}(); add a column list, such as {name}(...) AS f(a int)"
                ),
                call.name.0[0].span,
            ),
        }
    }

    fn composite_columns(&self, name: &QualifiedName) -> Option<Vec<Column>> {
        let schema = self.catalog.schemas.get(&name.schema)?;
        if let Some(table) = schema.tables.get(&name.name) {
            return Some(
                table
                    .columns
                    .iter()
                    .map(|c| Column {
                        name: c.name.clone(),
                        ty: types::resolve(self.catalog, &c.data_type),
                        nullable: !c.not_null,
                    })
                    .collect(),
            );
        }
        match &schema.types.get(&name.name)?.kind {
            TypeKind::Composite(attributes) => Some(
                attributes
                    .iter()
                    .map(|a| Column {
                        name: a.name.name.clone(),
                        ty: types::resolve(self.catalog, &a.data_type),
                        nullable: true,
                    })
                    .collect(),
            ),
            _ => None,
        }
    }

    // ----------------------------------------------------------- expressions

    /// `record.field`, or a variable qualified with the label of its block
    /// or the name of its function, in PL/pgSQL.
    fn field(&self, parts: &[&str], span: Span) -> R<Option<Typed>> {
        let [record, field] = parts else { return Ok(None) };
        if let Some(variable) = self.variable(record) {
            let Some(fields) = &variable.fields else {
                return Ok(Some(Typed { ty: Type::Unknown, nullable: true }));
            };
            return match fields.iter().find(|c| c.name == *field) {
                Some(found) => Ok(Some(Typed { ty: found.ty.clone(), nullable: true })),
                None => self
                    .bad_name(
                        format!(
                            "record {record} has no field {field}{}",
                            crate::suggest::hint(field, fields.iter().map(|c| c.name.as_str()))
                        ),
                        span,
                    )
                    .map(Some),
            };
        }
        Ok(self.variable(field).map(|v| Typed { ty: v.ty.clone(), nullable: true }))
    }

    fn column(&self, name: &ObjectName, span: Span) -> R<Typed> {
        let parts: Vec<&str> = name.0.iter().map(|i| i.name.as_str()).collect();
        let typed = |c: &Column| Typed { ty: c.ty.clone(), nullable: c.nullable };
        match parts[..] {
            [column] => {
                for scope in self.scopes.iter().rev() {
                    let found: Vec<&Column> = scope
                        .relations
                        .iter()
                        .filter_map(|r| r.columns.iter().find(|c| c.name == column))
                        .collect();
                    if !found.is_empty() {
                        match self.variables.map(|v| v.conflict).unwrap_or_default() {
                            Conflict::Error => self.not_a_variable(column, span)?,
                            Conflict::UseColumn => {}
                            Conflict::UseVariable => {
                                if let Some(variable) = self.variable(column) {
                                    return Ok(Typed { ty: variable.ty.clone(), nullable: true });
                                }
                            }
                        }
                    }
                    match found[..] {
                        [] => {}
                        [one] => return Ok(typed(one)),
                        [first, ..] if scope.using.iter().any(|u| u == column) => return Ok(typed(first)),
                        _ => {
                            return error(
                                format!("column {column} is ambiguous: qualify it with its table"),
                                span,
                            );
                        }
                    }
                }
                if let Some(variable) = self.variable(column) {
                    return Ok(Typed { ty: variable.ty.clone(), nullable: true });
                }
                if let Some(ty) = system_column(column)
                    && self.scopes.iter().any(|scope| scope.relations.iter().any(|r| r.table.is_some()))
                {
                    return Ok(Typed { ty, nullable: false });
                }
                for outputs in self.outputs.iter().rev() {
                    if let Some(found) = outputs.iter().find(|c| c.name == column) {
                        return Ok(typed(found));
                    }
                }
                // A whole row: `row_to_json(t)`.
                if let Some(relation) = self.find_relation(name) {
                    let ty = match &relation.table {
                        Some(table) => Type::Composite(table.clone()),
                        None => Type::Other("record".into()),
                    };
                    return Ok(Typed { ty, nullable: false });
                }
                let in_scope: Vec<&str> = self
                    .scopes
                    .iter()
                    .flat_map(|scope| scope.relations.iter())
                    .flat_map(|r| r.columns.iter().map(|c| c.name.as_str()))
                    .collect();
                self.bad_name(
                    format!("column {column} does not exist{}", crate::suggest::hint(column, in_scope)),
                    span,
                )
            }
            [.., column] => {
                let relation_name = ObjectName(name.0[..name.0.len() - 1].to_vec());
                let Some(relation) = self.find_relation(&relation_name) else {
                    if let Some(found) = self.field(&parts, span)? {
                        return Ok(found);
                    }
                    return error(format!("no table {relation_name} in FROM"), span);
                };
                match relation.columns.iter().find(|c| c.name == column) {
                    Some(found) => Ok(typed(found)),
                    None => match system_column(column).filter(|_| relation.table.is_some()) {
                        Some(ty) => Ok(Typed { ty, nullable: false }),
                        None => error(
                            format!(
                                "column {column} of {relation_name} does not exist{}",
                                crate::suggest::hint(
                                    column,
                                    relation.columns.iter().map(|c| c.name.as_str())
                                )
                            ),
                            span,
                        ),
                    },
                }
            }
            [] => error("empty column name", span),
        }
    }

    fn param(&mut self, number: u32, span: Span, hint: Option<&Hint>) -> R<Typed> {
        self.param_spans.entry(number).or_insert(span);
        let index = number as usize - 1;
        if self.params.len() <= index {
            self.params.resize(index + 1, None);
        }
        let pending_null = self.nullable_params.contains(&number);
        let param =
            self.params[index].get_or_insert(Param { name: None, ty: Type::Unknown, nullable: false });
        if let Some(hint) = hint {
            if param.ty.is_unknown() && !hint.ty.is_unknown() {
                param.ty = hint.ty.clone();
                self.typed_at.insert(number, span);
            } else if !hint.ty.is_unknown() && !converts(&param.ty, &hint.ty) {
                // PostgreSQL types a parameter at its first use, and then
                // needs a cast where another type is wanted.
                let first = self.typed_at.get(&number).copied().unwrap_or(span);
                return error(
                    format!(
                        "PostgreSQL takes ${number} as {} here, and then cannot use it where the query \
                         needs {}: cast it here, as ${number}::{}",
                        param.ty, hint.ty, hint.ty
                    ),
                    first,
                );
            }
            if param.name.is_none() {
                param.name = hint.name.clone();
            }
            param.nullable |= hint.nullable;
        }
        param.nullable |= pending_null;
        Ok(Typed { ty: param.ty.clone(), nullable: param.nullable })
    }

    /// Notes that a parameter is compared with `NULL`, or otherwise used
    /// where `NULL` makes sense.
    fn null_allowed(&mut self, expr: &Expr) {
        if let Some(number) = param_number(expr) {
            self.nullable_params.push(number);
            if let Some(Some(param)) = self.params.get_mut(number as usize - 1) {
                param.nullable = true;
            }
        }
    }

    /// Untyped operands that PostgreSQL takes as text, as in `@a between
    /// 'a' and 'z'`. Returns the first.
    fn untyped_as_text(&mut self, exprs: &[&Expr]) -> R<Typed> {
        let mut first = None;
        for expr in exprs {
            let hint = Hint { ty: Type::builtin("text"), name: column_name(expr), nullable: false };
            let typed = self.expr(expr, Some(&hint))?;
            first.get_or_insert(typed);
        }
        Ok(first.expect("at least one operand"))
    }

    /// Two operands whose types should match, each typed by the other if it
    /// cannot tell on its own.
    fn pair(&mut self, left: &Expr, right: &Expr, other_hint: impl Fn(&Type) -> Type) -> R<(Typed, Typed)> {
        let mut a = self.expr(left, None)?;
        let hint = (!a.ty.is_unknown()).then(|| Hint {
            ty: other_hint(&a.ty),
            name: column_name(left),
            nullable: false,
        });
        let b = self.expr(right, hint.as_ref())?;
        if a.ty.is_unknown() && !b.ty.is_unknown() {
            let hint = Hint { ty: other_hint(&b.ty), name: column_name(right), nullable: false };
            a = self.expr(left, Some(&hint))?;
        }
        Ok((a, b))
    }

    fn expr(&mut self, expr: &Expr, hint: Option<&Hint>) -> R<Typed> {
        let span = expr.span;
        let typed = |ty: Type, nullable: bool| Ok(Typed { ty, nullable });
        let boolean = |nullable: bool| Ok(Typed { ty: bool_type(), nullable });
        let bool_hint = Hint::of(bool_type());
        match &expr.kind {
            ExprKind::Literal(literal) => match literal {
                Literal::Null => typed(hint.map_or(Type::Unknown, |h| h.ty.clone()), true),
                Literal::Bool(_) => boolean(false),
                Literal::Integer(value) => {
                    typed(Type::builtin(if i32::try_from(*value).is_ok() { "int4" } else { "int8" }), false)
                }
                Literal::Number(_) => typed(Type::builtin("numeric"), false),
                Literal::String(_) => typed(hint.map_or(Type::Unknown, |h| h.ty.clone()), false),
                Literal::Bit(_) | Literal::Hex(_) => typed(Type::builtin("bit"), false),
            },
            ExprKind::Param(number) => self.param(*number, span, hint),
            ExprKind::Column(name) => self.column(name, span),
            ExprKind::Wildcard(_) => error("* is only allowed in a select list", span),
            ExprKind::Indirection { base, path } => {
                let mut current = self.expr(base, None)?;
                for step in path {
                    current = match step {
                        Indirection::Subscript(index) => {
                            self.expr(index, Some(&Hint::of(Type::builtin("int4"))))?;
                            match current.ty {
                                Type::Array(element) => Typed { ty: *element, nullable: true },
                                Type::Builtin(name) if name == "jsonb" => {
                                    Typed { ty: Type::builtin("jsonb"), nullable: true }
                                }
                                other => return error(format!("{other} cannot be subscripted"), span),
                            }
                        }
                        Indirection::Slice { lower, upper } => {
                            for bound in [lower, upper].into_iter().flatten() {
                                self.expr(bound, Some(&Hint::of(Type::builtin("int4"))))?;
                            }
                            Typed { nullable: true, ..current }
                        }
                        Indirection::Field(field) => {
                            let columns = match &current.ty {
                                Type::Composite(name) => self.composite_columns(name),
                                _ => None,
                            };
                            let Some(found) =
                                columns.and_then(|c| c.into_iter().find(|c| c.name == field.name))
                            else {
                                return error(
                                    format!("{} has no field {}", current.ty, field.name),
                                    field.span,
                                );
                            };
                            Typed { ty: found.ty, nullable: current.nullable || found.nullable }
                        }
                        Indirection::Wildcard => {
                            return error("(x).* is not supported in queries pgc generates code for", span);
                        }
                    };
                }
                Ok(current)
            }
            ExprKind::Default => typed(hint.map_or(Type::Unknown, |h| h.ty.clone()), false),
            ExprKind::Not(inner) => {
                let inner = self.expr(inner, Some(&bool_hint))?;
                boolean(inner.nullable)
            }
            ExprKind::And(a, b) | ExprKind::Or(a, b) => {
                let a = self.expr(a, Some(&bool_hint))?;
                let b = self.expr(b, Some(&bool_hint))?;
                boolean(a.nullable || b.nullable)
            }
            ExprKind::Unary { op, expr: inner } => {
                let inner = self.expr(inner, hint)?;
                match op.symbol.as_str() {
                    "-" | "+" | "@" | "~" => Ok(inner),
                    "|/" | "||/" => typed(Type::builtin("float8"), inner.nullable),
                    other => error(
                        format!(
                            "pgc does not know the result type of the prefix operator {other}; add a cast"
                        ),
                        span,
                    ),
                }
            }
            ExprKind::Binary { left, op, right } => {
                let symbol = op.symbol.as_str();
                let (mut a, mut b) = self.pair(left, right, |known| {
                    extension_hint(symbol, known).unwrap_or_else(|| operand_hint(symbol, known))
                })?;
                // Neither side tells: `'%' || @name || '%'` is text, and
                // `@a + @b` is what the context expects.
                if a.ty.is_unknown() && b.ty.is_unknown() {
                    let expected = match symbol {
                        // A comparison of two untyped values, as `@status = 'done'`,
                        // is of text in PostgreSQL, whatever the parameter is later.
                        "||" | "=" | "<>" | "!=" | "<" | ">" | "<=" | ">=" | "~~" | "!~~" | "~~*"
                        | "!~~*" | "~" | "!~" | "~*" | "!~*" => Some(Type::builtin("text")),
                        "+" | "-" | "*" | "/" | "%" => hint.map(|h| h.ty.clone()).filter(|t| !t.is_unknown()),
                        _ => None,
                    };
                    if let Some(expected) = expected {
                        a = self.expr(
                            left,
                            Some(&Hint { ty: expected.clone(), name: column_name(left), nullable: false }),
                        )?;
                        b = self.expr(
                            right,
                            Some(&Hint { ty: expected, name: column_name(right), nullable: false }),
                        )?;
                    }
                }
                let trgm = self.catalog.has_extension("pg_trgm");
                let ty = extension_binary(symbol, &a.ty, &b.ty, trgm)
                    .or_else(|| binary_type(symbol, &a.ty, &b.ty))
                    .ok_or_else(|| {
                        let text = a.ty.is_text() || b.ty.is_text();
                        let message = if text && TRGM_OPERATORS.contains(&symbol) && !trgm {
                            format!(
                                "{symbol} on text comes from the pg_trgm extension, which the schema does \
                                 not create: add `create extension pg_trgm;` to the schema"
                            )
                        } else {
                            format!(
                                "pgc does not know the result type of {} {symbol} {}; add a cast",
                                a.ty, b.ty
                            )
                        };
                        Error { message, span }
                    })?;
                typed(ty, a.nullable || b.nullable)
            }
            ExprKind::Quantified { left, right, .. } => {
                let a = self.expr(left, None)?;
                match right {
                    QuantifiedOperand::Subquery(query) => {
                        self.query(query, &[Hint::of(a.ty.clone())])?;
                    }
                    QuantifiedOperand::Array(array) => {
                        let hint = (!a.ty.is_unknown()).then(|| Hint {
                            ty: Type::Array(Box::new(a.ty.clone())),
                            name: column_name(left).map(|n| plural(&n)),
                            nullable: false,
                        });
                        let b = self.expr(array, hint.as_ref())?;
                        if a.ty.is_unknown()
                            && let Some(element) = b.ty.element()
                        {
                            self.expr(left, Some(&Hint::of(element.clone())))?;
                        }
                    }
                }
                boolean(a.nullable)
            }
            ExprKind::Is { expr: inner, test, .. } => {
                let hint = match test {
                    IsTest::True | IsTest::False | IsTest::Unknown => Some(bool_hint.clone()),
                    _ => None,
                };
                self.null_allowed(inner);
                self.expr(inner, hint.as_ref())?;
                boolean(false)
            }
            ExprKind::IsDistinctFrom { left, right, .. } => {
                self.null_allowed(left);
                self.null_allowed(right);
                let (a, b) = self.pair(left, right, Type::clone)?;
                if a.ty.is_unknown() && b.ty.is_unknown() {
                    self.untyped_as_text(&[left, right])?;
                }
                boolean(false)
            }
            ExprKind::Between { expr: inner, low, high, .. } => {
                let (mut a, b) = self.pair(inner, low, Type::clone)?;
                if a.ty.is_unknown() && b.ty.is_unknown() {
                    a = self.untyped_as_text(&[inner, low])?;
                }
                let hint = Hint { ty: a.ty.clone(), name: column_name(inner), nullable: false };
                let c = self.expr(high, Some(&hint))?;
                boolean(a.nullable || b.nullable || c.nullable)
            }
            ExprKind::InList { expr: inner, list, .. } => {
                let mut a = self.expr(inner, None)?;
                let mut nullable = a.nullable;
                for item in list {
                    let hint = (!a.ty.is_unknown()).then(|| Hint {
                        ty: a.ty.clone(),
                        name: column_name(inner),
                        nullable: false,
                    });
                    let b = self.expr(item, hint.as_ref())?;
                    nullable |= b.nullable;
                    if a.ty.is_unknown() && !b.ty.is_unknown() {
                        a = self.expr(inner, Some(&Hint::of(b.ty)))?;
                    }
                }
                boolean(nullable)
            }
            ExprKind::InSubquery { expr: inner, query, .. } => {
                let a = self.expr(inner, None)?;
                let hints: Vec<Hint> = if a.ty.is_unknown() { vec![] } else { vec![Hint::of(a.ty.clone())] };
                let columns = self.query(query, &hints)?;
                if a.ty.is_unknown()
                    && let Some(first) = columns.first()
                {
                    self.expr(inner, Some(&Hint::of(first.ty.clone())))?;
                }
                boolean(a.nullable)
            }
            ExprKind::Like { expr: inner, pattern, escape, .. } => {
                let text = Hint::of(Type::builtin("text"));
                let a = self.expr(inner, Some(&text))?;
                let hint = Hint { name: column_name(inner).map(|n| format!("{n}_pattern")), ..text.clone() };
                let b = self.expr(pattern, Some(&hint))?;
                if let Some(escape) = escape {
                    self.expr(escape, Some(&text))?;
                }
                boolean(a.nullable || b.nullable)
            }
            ExprKind::Cast { expr: inner, data_type } => {
                let ty = types::resolve(self.catalog, data_type);
                let name = hint.and_then(|h| h.name.clone()).or_else(|| column_name(inner));
                let inner_hint = Hint { ty: ty.clone(), name, nullable: hint.is_some_and(|h| h.nullable) };
                let inner = match &inner.kind {
                    // The cast says what a function pgc does not know returns.
                    ExprKind::Function(call) => self.function(call, inner.span, Some(&inner_hint), true)?,
                    _ => self.expr(inner, Some(&inner_hint))?,
                };
                typed(ty, inner.nullable)
            }
            ExprKind::Collate { expr: inner, .. } => self.expr(inner, hint),
            ExprKind::AtTimeZone { expr: inner, zone } => {
                let inner = self.expr(inner, None)?;
                if let Some(zone) = zone {
                    self.expr(zone, Some(&Hint::named(Type::builtin("text"), "zone")))?;
                }
                let ty = match inner.ty.builtin_name() {
                    Some("timestamp") => "timestamptz",
                    Some("timestamptz") => "timestamp",
                    Some("time" | "timetz") => "timetz",
                    _ => return error(format!("AT TIME ZONE needs a timestamp, not {}", inner.ty), span),
                };
                typed(Type::builtin(ty), inner.nullable)
            }
            ExprKind::Case { operand, branches, otherwise } => {
                let condition_hint = match operand {
                    Some(operand) => {
                        let a = self.expr(operand, None)?;
                        Hint::of(a.ty)
                    }
                    None => bool_hint.clone(),
                };
                for branch in branches {
                    self.expr(&branch.when, Some(&condition_hint))?;
                }
                let results: Vec<&Expr> =
                    branches.iter().map(|b| &b.then).chain(otherwise.as_deref()).collect();
                self.common(&results, hint, otherwise.is_none())
            }
            ExprKind::Function(call) => self.function(call, span, hint, false),
            ExprKind::Coalesce(items) => {
                for item in items {
                    self.null_allowed(item);
                }
                let result = self.common(&items.iter().collect::<Vec<_>>(), hint, false)?;
                // NULL only if every argument is.
                let mut nullable = true;
                for item in items {
                    nullable &= self
                        .expr(item, Some(&Hint { nullable: true, ..Hint::of(result.ty.clone()) }))?
                        .nullable;
                }
                typed(result.ty, nullable)
            }
            ExprKind::NullIf(left, right) => {
                let (mut a, b) = self.pair(left, right, Type::clone)?;
                if a.ty.is_unknown() && b.ty.is_unknown() {
                    a = self.untyped_as_text(&[left, right])?;
                }
                typed(a.ty, true)
            }
            ExprKind::Greatest(items) | ExprKind::Least(items) => {
                let result = self.common(&items.iter().collect::<Vec<_>>(), hint, false)?;
                let mut nullable = true;
                for item in items {
                    nullable &= self.expr(item, Some(&Hint::of(result.ty.clone())))?.nullable;
                }
                typed(result.ty, nullable)
            }
            ExprKind::Grouping(items) => {
                for item in items {
                    self.expr(item, None)?;
                }
                typed(Type::builtin("int4"), false)
            }
            ExprKind::SqlValue { function, .. } => typed(
                Type::builtin(match function {
                    SqlValueFunction::CurrentDate => "date",
                    SqlValueFunction::CurrentTime => "timetz",
                    SqlValueFunction::CurrentTimestamp => "timestamptz",
                    SqlValueFunction::LocalTime => "time",
                    SqlValueFunction::LocalTimestamp => "timestamp",
                    SqlValueFunction::SystemUser => "text",
                    _ => "name",
                }),
                matches!(function, SqlValueFunction::CurrentSchema | SqlValueFunction::SystemUser),
            ),
            ExprKind::Array(items) => {
                let element_hint = hint.and_then(|h| h.ty.element().cloned()).map(Hint::of);
                let element = self.common(&items.iter().collect::<Vec<_>>(), element_hint.as_ref(), false)?;
                typed(Type::Array(Box::new(element.ty)), false)
            }
            ExprKind::ArraySubquery(query) => {
                let columns = self.query(query, &[])?;
                let Some(first) = columns.into_iter().next() else {
                    return error("ARRAY(...) needs a query with one column", span);
                };
                typed(Type::Array(Box::new(first.ty)), false)
            }
            ExprKind::Row { items, .. } => {
                for item in items {
                    self.expr(item, None)?;
                }
                typed(Type::Other("record".into()), false)
            }
            ExprKind::Subquery(query) => {
                let hints: Vec<Hint> = hint.cloned().into_iter().collect();
                let columns = self.query(query, &hints)?;
                match &columns[..] {
                    [only] => typed(only.ty.clone(), true),
                    _ => error("a subquery used as a value must return one column", span),
                }
            }
            ExprKind::Exists(query) => {
                self.query(query, &[])?;
                boolean(false)
            }
        }
    }

    /// The common type of values that must have one, as the results of a
    /// `CASE`: the first that is known, which then types the others.
    fn common(&mut self, items: &[&Expr], hint: Option<&Hint>, null_possible: bool) -> R<Typed> {
        let mut ty = Type::Unknown;
        let mut nullable = null_possible;
        for item in items {
            let typed = self.expr(item, hint)?;
            nullable |= typed.nullable;
            if ty.is_unknown() {
                ty = typed.ty;
            }
        }
        if ty.is_unknown()
            && let Some(hint) = hint
        {
            ty = hint.ty.clone();
        }
        if !ty.is_unknown() {
            let hint = Hint { ty: ty.clone(), name: hint.and_then(|h| h.name.clone()), nullable: false };
            for item in items {
                self.expr(item, Some(&hint))?;
            }
        }
        Ok(Typed { ty, nullable })
    }

    /// The arguments of a call, typed by `params` where the function says.
    /// `params` are the types and names of the function's parameters.
    fn args(&mut self, call: &FunctionCall, params: Option<&[(Type, Option<String>)]>) -> R<Vec<Typed>> {
        let mut args = Vec::new();
        for (i, arg) in call.args.iter().enumerate() {
            let param = match &arg.name {
                Some(name) => {
                    params.and_then(|p| p.iter().find(|(_, n)| n.as_deref() == Some(name.name.as_str())))
                }
                None => params.and_then(|p| p.get(i)),
            };
            let hint = param.map(|(ty, name)| Hint { ty: ty.clone(), name: name.clone(), nullable: false });
            args.push(self.expr(&arg.value, hint.as_ref())?);
        }
        if let Some(filter) = &call.filter {
            self.expr(filter, Some(&Hint::of(bool_type())))?;
        }
        for item in call.order_by.iter().chain(&call.within_group) {
            self.expr(&item.expr, None)?;
        }
        if let Some(crate::ast::Over::Spec(spec)) = &call.over {
            self.window(spec)?;
        }
        Ok(args)
    }

    fn user_function(&self, call: &FunctionCall) -> Option<&'a crate::schema::Function> {
        let parts: Vec<&str> = call.name.0.iter().map(|i| i.name.as_str()).collect();
        let (schema, name) = match parts[..] {
            [name] => ("public", name),
            [schema, name] => (schema, name),
            _ => return None,
        };
        let found = self.catalog.schemas.get(schema)?;
        let candidates: Vec<&crate::schema::Function> = found
            .functions
            .values()
            .filter(|f| f.name.name == name && !f.definition.procedure)
            .filter(|f| {
                let inputs = f.definition.params.iter().filter(|p| is_input(p)).count();
                let required =
                    f.definition.params.iter().filter(|p| is_input(p) && p.default.is_none()).count();
                (required..=inputs).contains(&call.args.len())
            })
            .collect();
        match candidates[..] {
            [one] => Some(one),
            _ => None,
        }
    }

    /// `cast` is true for a function directly under a cast, whose type the
    /// cast gives when pgc does not know the function.
    fn function(&mut self, call: &FunctionCall, span: Span, hint: Option<&Hint>, cast: bool) -> R<Typed> {
        if let Some(function) = self.user_function(call) {
            use crate::ast::FunctionReturns;
            let params: Vec<(Type, Option<String>)> = function
                .definition
                .params
                .iter()
                .filter(|p| is_input(p))
                .map(|p| {
                    (types::resolve(self.catalog, &p.data_type), p.name.as_ref().map(|n| n.name.clone()))
                })
                .collect();
            let args = self.args(call, Some(&params))?;
            let strict = function.definition.strict == Some(true);
            let nullable = !strict || args.iter().any(|a| a.nullable);
            return match &function.definition.returns {
                Some(FunctionReturns::Type(ty)) if !ty.setof => {
                    Ok(Typed { ty: types::resolve(self.catalog, ty), nullable })
                }
                _ => error(format!("{} returns rows; use it in FROM", call.name), span),
            };
        }
        let name = call.name.name().to_lowercase();
        if call.name.0.len() > 1 && call.name.0[0].name != "pg_catalog" {
            return error(format!("function {} is not defined in the schema files", call.name), span);
        }
        if let Some(extension) = crate::schema::extensions::with_function(&name) {
            if !self.catalog.has_extension(extension.name) {
                return error(
                    format!(
                        "{name}() comes from the {} extension, which the schema does not create: add `{}` \
                         to the schema",
                        extension.name,
                        crate::schema::extensions::create_statement(extension.name)
                    ),
                    span,
                );
            }
            let params: Vec<(Type, Option<String>)> =
                functions::extension_params(&name).into_iter().map(|ty| (ty, None)).collect();
            let args = self.args(call, Some(&params))?;
            if let Some(result) = functions::extension_call(&name, &args) {
                return Ok(result);
            }
        }
        let params: Option<Vec<(Type, Option<String>)>> =
            functions::builtin_params(&name).map(|types| types.into_iter().map(|ty| (ty, None)).collect());
        let mut args = self.args(call, params.as_deref())?;
        // Arguments that only their sibling's type can tell, as in
        // `greatest`-like functions and `coalesce`-like aggregates.
        if args.iter().any(|a| a.ty.is_unknown())
            && let Some(known) = args.iter().find(|a| !a.ty.is_unknown()).map(|a| a.ty.clone())
            && matches!(
                name.as_str(),
                "min" | "max" | "mod" | "nullif" | "array_append" | "array_position" | "array_remove"
            )
        {
            args = self.args(call, Some(&vec![(known, None); call.args.len()]))?;
        }
        if let Some(result) = functions::call(&name, &args, call.star) {
            if result.ty.is_unknown()
                && let Some(hint) = hint
            {
                return Ok(Typed { ty: hint.ty.clone(), nullable: result.nullable });
            }
            return Ok(result);
        }
        // A function of an extension pgc does not know has any name.
        let other_extension =
            self.catalog.extensions.keys().any(|e| crate::schema::extensions::known(e).is_none());
        if !builtin_functions::exists(&name) && !other_extension {
            return error(
                format!(
                    "function {name} is neither a PostgreSQL function nor defined in the schema files{}",
                    crate::suggest::hint(&name, builtin_functions::names())
                ),
                span,
            );
        }
        if cast && let Some(hint) = hint {
            // Whether it can return NULL is not known either.
            return Ok(Typed { ty: hint.ty.clone(), nullable: true });
        }
        error(
            format!(
                "pgc does not know the result type of {name}(); add a cast, such as {name}(...)::text, \
                 which also makes it a value that may be NULL"
            ),
            span,
        )
    }
}

/// The columns every table has, which `*` leaves out.
fn system_column(name: &str) -> Option<Type> {
    let ty = match name {
        "ctid" => "tid",
        "xmin" | "xmax" => "xid",
        "cmin" | "cmax" => "cid",
        "tableoid" => "oid",
        _ => return None,
    };
    Some(Type::builtin(ty))
}

fn is_input(param: &crate::ast::FunctionParam) -> bool {
    use crate::ast::ParamMode;
    !matches!(param.mode, Some(ParamMode::Out))
}

/// The operators of pg_trgm on text: similarity, then distance.
const TRGM_OPERATORS: &[&str] = &["%", "<%", "%>", "<<%", "%>>", "<->", "<<->", "<->>", "<<<->", "<->>>"];

/// The type to expect of an operand next to a value of an extension's type.
fn extension_hint(op: &str, known: &Type) -> Option<Type> {
    let ext = |name: &str| Type::Extension(name.into());
    let text = Type::builtin("text");
    if known.is_extension("ltree") {
        return Some(match op {
            "~" => ext("lquery"),
            "@" => ext("ltxtquery"),
            "?" => Type::Array(Box::new(ext("lquery"))),
            _ => ext("ltree"),
        });
    }
    if known.is_extension("hstore") {
        return Some(match op {
            "->" | "?" => text,
            "?|" | "?&" => Type::Array(Box::new(text)),
            _ => ext("hstore"),
        });
    }
    None
}

/// The result of an operator on values of extensions' types, or of
/// pg_trgm's operators on text when the schema creates it.
fn extension_binary(op: &str, left: &Type, right: &Type, trgm: bool) -> Option<Type> {
    let bool_type = || Type::builtin("bool");
    let either = |name: &str| left.is_extension(name) || right.is_extension(name);
    if either("ltree") || either("lquery") || either("ltxtquery") {
        return match op {
            "@>" | "<@" | "~" | "@" | "?" | "=" | "<>" | "<" | ">" | "<=" | ">=" => Some(bool_type()),
            "||" => Some(Type::Extension("ltree".into())),
            _ => None,
        };
    }
    if left.is_extension("hstore") {
        return match op {
            "->" => Some(match right {
                Type::Array(_) => Type::Array(Box::new(Type::builtin("text"))),
                _ => Type::builtin("text"),
            }),
            "?" | "?|" | "?&" | "@>" | "<@" | "=" | "<>" => Some(bool_type()),
            "||" | "-" => Some(Type::Extension("hstore".into())),
            "%%" | "%#" => Some(Type::Array(Box::new(Type::builtin("text")))),
            _ => None,
        };
    }
    let text = (left.is_text() || left.is_unknown()) && (right.is_text() || right.is_unknown());
    if trgm && text && !(left.is_unknown() && right.is_unknown()) && TRGM_OPERATORS.contains(&op) {
        return Some(if op.contains("->") || op.contains("<-") {
            Type::builtin("float4")
        } else {
            bool_type()
        });
    }
    None
}

/// The type to expect of an operand, given the type of the other one.
fn operand_hint(op: &str, known: &Type) -> Type {
    let time = matches!(known.builtin_name(), Some("timestamp" | "timestamptz" | "date" | "time" | "timetz"));
    match op {
        "+" | "-" if time => Type::builtin("interval"),
        "*" | "/" if known.is("interval") => Type::builtin("float8"),
        "->" | "->>" | "#>" | "#>>" | "?" | "-" if matches!(known.builtin_name(), Some("json" | "jsonb")) => {
            if op.starts_with('#') {
                Type::Array(Box::new(Type::builtin("text")))
            } else {
                Type::builtin("text")
            }
        }
        "?|" | "?&" => Type::Array(Box::new(Type::builtin("text"))),
        "~~" | "!~~" | "~~*" | "!~~*" | "~" | "~*" | "!~" | "!~*" => Type::builtin("text"),
        "||" if known.is_text() => Type::builtin("text"),
        _ => known.clone(),
    }
}

/// The result type of a binary operator, if pgc knows it.
fn binary_type(op: &str, left: &Type, right: &Type) -> Option<Type> {
    let (l, r) = (left.builtin_name(), right.builtin_name());
    let either = |name: &str| l == Some(name) || r == Some(name);
    match op {
        "=" | "<>" | "!=" | "<" | ">" | "<=" | ">=" | "~~" | "!~~" | "~~*" | "!~~*" | "~" | "~*" | "!~"
        | "!~*" | "@>" | "<@" | "&&" | "?" | "?|" | "?&" | "@?" | "@@" | "<<" | ">>" | "&<" | "&>"
        | "-|-" | "^@" | "~=" => {
            // `<<` and `>>` shift integers; on ranges and networks they compare.
            if matches!(op, "<<" | ">>") && left.numeric_rank().is_some() {
                return Some(left.clone());
            }
            Some(bool_type())
        }
        "->" | "#>" => Some(left.clone()),
        "->>" | "#>>" => Some(Type::builtin("text")),
        "#-" => Some(left.clone()),
        "||" => Some(match (left, right) {
            (Type::Array(_), _) => left.clone(),
            (_, Type::Array(_)) => right.clone(),
            _ if either("jsonb") => Type::builtin("jsonb"),
            _ if either("bytea") => Type::builtin("bytea"),
            _ => Type::builtin("text"),
        }),
        "+" | "-" | "*" | "/" | "%" | "^" => {
            // An operand of unknown type takes the other's.
            let (left, right) = match (left.is_unknown(), right.is_unknown()) {
                (true, false) => (right, right),
                (false, true) => (left, left),
                _ => (left, right),
            };
            let (l, r) = (left.builtin_name(), right.builtin_name());
            if let (Some(a), Some(b)) = (left.numeric_rank(), right.numeric_rank()) {
                if op == "^" {
                    return Some(Type::builtin(if a.max(b) == 4 { "numeric" } else { "float8" }));
                }
                let widest = if a >= b { left } else { right };
                // numeric mixed with a float is float8.
                if a.max(b) >= 5 && a.min(b) == 4 {
                    return Some(Type::builtin("float8"));
                }
                return Some(widest.clone());
            }
            match (l?, op, r?) {
                ("timestamp" | "timestamptz", "+" | "-", "interval") => Some(left.clone()),
                ("interval", "+", "timestamp" | "timestamptz") => Some(right.clone()),
                ("timestamp", "-", "timestamp") | ("timestamptz", "-", "timestamptz") => {
                    Some(Type::builtin("interval"))
                }
                ("date", "+" | "-", "int4" | "int2" | "int8") => Some(Type::builtin("date")),
                ("int4" | "int2" | "int8", "+", "date") => Some(Type::builtin("date")),
                ("date", "-", "date") => Some(Type::builtin("int4")),
                ("date", "+" | "-", "interval") | ("interval", "+", "date") => {
                    Some(Type::builtin("timestamp"))
                }
                ("date", "+", "time") => Some(Type::builtin("timestamp")),
                ("date", "+", "timetz") => Some(Type::builtin("timestamptz")),
                ("time" | "timetz", "+" | "-", "interval") => Some(left.clone()),
                ("time", "-", "time") => Some(Type::builtin("interval")),
                ("interval", "+" | "-", "interval") => Some(Type::builtin("interval")),
                ("interval", "*" | "/", _) if right.numeric_rank().is_some() => {
                    Some(Type::builtin("interval"))
                }
                (_, "*", "interval") if left.numeric_rank().is_some() => Some(Type::builtin("interval")),
                ("jsonb", "-", _) => Some(Type::builtin("jsonb")),
                ("inet", "-", "inet") => Some(Type::builtin("int8")),
                ("inet", "+" | "-", _) => Some(Type::builtin("inet")),
                _ => None,
            }
        }
        _ => None,
    }
}
