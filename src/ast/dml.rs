use super::{
    Expr, Ident, IndexElement, Indirection, ObjectName, Query, RelationRef, SelectItem, TableRef, With,
};

#[derive(Debug, Clone, PartialEq)]
pub struct Insert {
    pub with: Option<With>,
    pub table: ObjectName,
    pub alias: Option<Ident>,
    /// Empty when the column list is omitted.
    pub columns: Vec<AssignmentTarget>,
    pub overriding: Option<Overriding>,
    pub source: InsertSource,
    pub on_conflict: Option<OnConflict>,
    pub returning: Option<Returning>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum InsertSource {
    DefaultValues,
    Query(Box<Query>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overriding {
    SystemValue,
    UserValue,
}

/// A column, or a part of one: `col`, `col[1]`, `col.field`
#[derive(Debug, Clone, PartialEq)]
pub struct AssignmentTarget {
    pub column: Ident,
    pub path: Vec<Indirection>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Assignment {
    /// `a = 1`
    Single { target: AssignmentTarget, value: Expr },
    /// `(a, b) = (1, 2)` or `(a, b) = (SELECT ...)`
    Multiple { targets: Vec<AssignmentTarget>, value: Expr },
}

#[derive(Debug, Clone, PartialEq)]
pub struct OnConflict {
    pub target: Option<ConflictTarget>,
    pub action: ConflictAction,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ConflictTarget {
    Columns { elements: Vec<IndexElement>, filter: Option<Expr> },
    Constraint(Ident),
}

#[derive(Debug, Clone, PartialEq)]
pub enum ConflictAction {
    DoNothing,
    DoUpdate { assignments: Vec<Assignment>, filter: Option<Expr> },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Returning {
    /// `WITH (OLD AS o)`
    pub old_alias: Option<Ident>,
    /// `WITH (NEW AS n)`
    pub new_alias: Option<Ident>,
    pub items: Vec<SelectItem>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Update {
    pub with: Option<With>,
    pub table: RelationRef,
    pub alias: Option<Ident>,
    pub assignments: Vec<Assignment>,
    pub from: Vec<TableRef>,
    pub filter: Option<Expr>,
    pub returning: Option<Returning>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Delete {
    pub with: Option<With>,
    pub table: RelationRef,
    pub alias: Option<Ident>,
    pub using: Vec<TableRef>,
    pub filter: Option<Expr>,
    pub returning: Option<Returning>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Merge {
    pub with: Option<With>,
    pub table: RelationRef,
    pub alias: Option<Ident>,
    pub source: TableRef,
    pub on: Expr,
    pub clauses: Vec<MergeClause>,
    pub returning: Option<Returning>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MergeClause {
    pub matched: MergeMatch,
    pub condition: Option<Expr>,
    pub action: MergeAction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeMatch {
    Matched,
    NotMatchedBySource,
    NotMatchedByTarget,
}

#[derive(Debug, Clone, PartialEq)]
pub enum MergeAction {
    DoNothing,
    Delete,
    Update(Vec<Assignment>),
    Insert {
        columns: Vec<AssignmentTarget>,
        overriding: Option<Overriding>,
        /// `None` for `DEFAULT VALUES`
        values: Option<Vec<Expr>>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Truncate {
    pub tables: Vec<RelationRef>,
    pub restart_identity: bool,
    pub cascade: bool,
}
