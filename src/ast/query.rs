use super::{DataType, Expr, FunctionCall, Ident, ObjectName, Operator, Persistence, Statement};

/// A complete `SELECT`, `VALUES` or `TABLE` query, or a set operation of them.
#[derive(Debug, Clone, PartialEq)]
pub struct Query {
    pub with: Option<With>,
    pub body: SetExpr,
    pub order_by: Vec<OrderBy>,
    /// `None` also stands for `LIMIT ALL`.
    pub limit: Option<Limit>,
    pub offset: Option<Expr>,
    pub locking: Vec<Locking>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SetExpr {
    Select(Box<Select>),
    Values(Vec<Vec<Expr>>),
    /// `TABLE name`
    Table(RelationRef),
    /// A parenthesised query that has clauses of its own.
    Query(Box<Query>),
    SetOperation {
        op: SetOperator,
        all: bool,
        left: Box<SetExpr>,
        right: Box<SetExpr>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetOperator {
    Union,
    Intersect,
    Except,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Limit {
    pub count: Expr,
    /// `FETCH FIRST n ROWS WITH TIES`
    pub with_ties: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct With {
    pub recursive: bool,
    pub ctes: Vec<Cte>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cte {
    pub name: Ident,
    pub columns: Vec<Ident>,
    pub materialized: Option<bool>,
    /// A query, or an `INSERT`/`UPDATE`/`DELETE`/`MERGE`.
    pub statement: Box<Statement>,
    pub search: Option<CteSearch>,
    pub cycle: Option<CteCycle>,
}

/// `SEARCH DEPTH FIRST BY columns SET sequence_column`
#[derive(Debug, Clone, PartialEq)]
pub struct CteSearch {
    pub breadth_first: bool,
    pub columns: Vec<Ident>,
    pub sequence_column: Ident,
}

/// `CYCLE columns SET mark_column [TO value DEFAULT default] USING path_column`
#[derive(Debug, Clone, PartialEq)]
pub struct CteCycle {
    pub columns: Vec<Ident>,
    pub mark_column: Ident,
    pub mark_values: Option<(Expr, Expr)>,
    pub path_column: Ident,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Select {
    pub distinct: Option<Distinct>,
    /// May be empty: `SELECT FROM t` is valid.
    pub items: Vec<SelectItem>,
    pub into: Option<SelectInto>,
    pub from: Vec<TableRef>,
    pub filter: Option<Expr>,
    pub group_by: Option<GroupBy>,
    pub having: Option<Expr>,
    pub windows: Vec<NamedWindow>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Distinct {
    All,
    On(Vec<Expr>),
}

/// An output column, in a select list or a `RETURNING` clause.
#[derive(Debug, Clone, PartialEq)]
pub struct SelectItem {
    /// `*` and `t.*` are `ExprKind::Wildcard`.
    pub expr: Expr,
    pub alias: Option<Ident>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SelectInto {
    pub persistence: Persistence,
    pub name: ObjectName,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GroupBy {
    pub distinct: bool,
    pub items: Vec<GroupByItem>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum GroupByItem {
    Expr(Expr),
    /// `()`
    Empty,
    Rollup(Vec<Expr>),
    Cube(Vec<Expr>),
    GroupingSets(Vec<GroupByItem>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct NamedWindow {
    pub name: Ident,
    pub spec: WindowSpec,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WindowSpec {
    /// An existing window this one extends.
    pub base: Option<Ident>,
    pub partition_by: Vec<Expr>,
    pub order_by: Vec<OrderBy>,
    pub frame: Option<WindowFrame>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WindowFrame {
    pub unit: FrameUnit,
    pub start: FrameBound,
    pub end: Option<FrameBound>,
    pub exclude: Option<FrameExclusion>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameUnit {
    Rows,
    Range,
    Groups,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FrameBound {
    UnboundedPreceding,
    Preceding(Expr),
    CurrentRow,
    Following(Expr),
    UnboundedFollowing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameExclusion {
    CurrentRow,
    Group,
    Ties,
    NoOthers,
}

#[derive(Debug, Clone, PartialEq)]
pub struct OrderBy {
    pub expr: Expr,
    pub direction: Option<SortDirection>,
    pub nulls: Option<NullsOrder>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SortDirection {
    Asc,
    Desc,
    Using(Operator),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NullsOrder {
    First,
    Last,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Locking {
    pub strength: LockStrength,
    pub of: Vec<ObjectName>,
    pub wait: LockWait,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockStrength {
    Update,
    NoKeyUpdate,
    Share,
    KeyShare,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockWait {
    Block,
    NoWait,
    SkipLocked,
}

/// A table name, with `ONLY` if its descendants are excluded.
#[derive(Debug, Clone, PartialEq)]
pub struct RelationRef {
    pub name: ObjectName,
    pub only: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TableAlias {
    pub name: Ident,
    pub columns: Vec<Ident>,
}

/// An entry of a `FROM` clause.
#[derive(Debug, Clone, PartialEq)]
pub enum TableRef {
    Table { relation: RelationRef, alias: Option<TableAlias>, sample: Option<Box<TableSample>> },
    Subquery { lateral: bool, query: Box<Query>, alias: Option<TableAlias> },
    Function(Box<TableFunction>),
    Join(Box<Join>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TableSample {
    pub method: ObjectName,
    pub args: Vec<Expr>,
    pub repeatable: Option<Expr>,
}

/// `f(...)` or `ROWS FROM (f(...), g(...))`
#[derive(Debug, Clone, PartialEq)]
pub struct TableFunction {
    pub lateral: bool,
    /// More than one only for `ROWS FROM`.
    pub functions: Vec<TableFunctionItem>,
    pub with_ordinality: bool,
    pub alias: Option<TableAlias>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TableFunctionItem {
    pub call: TableFunctionCall,
    /// The column definition list of `f(...) AS t(a int, b text)`.
    pub columns: Vec<TableFunctionColumn>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TableFunctionCall {
    Call(Box<FunctionCall>),
    /// Function-like syntax that is not a plain call: `CURRENT_DATE`, `COALESCE(...)`, `CAST(...)`
    Expr(Expr),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TableFunctionColumn {
    pub name: Ident,
    pub data_type: DataType,
    pub collation: Option<ObjectName>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Join {
    pub left: TableRef,
    pub right: TableRef,
    pub kind: JoinKind,
    pub condition: JoinCondition,
    /// The alias of a parenthesised join: `(a JOIN b ON ...) AS j`.
    pub alias: Option<TableAlias>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinKind {
    Inner,
    Left,
    Right,
    Full,
    Cross,
}

#[derive(Debug, Clone, PartialEq)]
pub enum JoinCondition {
    /// Only for `CROSS JOIN`.
    None,
    Natural,
    On(Expr),
    Using {
        columns: Vec<Ident>,
        alias: Option<Ident>,
    },
}
