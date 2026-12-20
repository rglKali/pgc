//! The syntax tree produced by the parser.
//!
//! It is a *raw* tree: names are not resolved and types are not checked. A few
//! spellings are normalised the same way PostgreSQL's own parser does it:
//!
//! * unquoted identifiers are folded to lower case;
//! * redundant parentheses are dropped;
//! * SQL type keywords become catalog names (`integer` is `pg_catalog.int4`);
//! * special call syntax becomes a plain call (`position(a IN b)` is
//!   `pg_catalog.position(b, a)`);
//! * `!=` becomes `<>`.
//!
//! Every node implements [`Display`](std::fmt::Display), which turns it back
//! into SQL.
//!
//! [`Ident`], [`Expr`] and [`Statement`] carry a source [`Span`], which is
//! ignored by `==`, so two trees are equal when they mean the same thing no
//! matter how the source was laid out.

mod ddl;
mod dml;
mod expr;
mod query;
pub mod visit;

pub use ddl::*;
pub use dml::*;
pub use expr::*;
pub use query::*;

/// A half-open byte range in the source text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

/// An identifier, already unquoted and case-folded.
#[derive(Debug, Clone)]
pub struct Ident {
    pub name: String,
    pub span: Span,
}

impl PartialEq for Ident {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl PartialEq<str> for Ident {
    fn eq(&self, other: &str) -> bool {
        self.name == other
    }
}

impl PartialEq<&str> for Ident {
    fn eq(&self, other: &&str) -> bool {
        self.name == *other
    }
}

/// A possibly qualified name such as `users` or `public.users`. Never empty.
#[derive(Debug, Clone, PartialEq)]
pub struct ObjectName(pub Vec<Ident>);

impl ObjectName {
    /// The last, most specific part.
    pub fn name(&self) -> &str {
        self.0.last().map_or("", |part| &part.name)
    }

    /// The part right before the last one, if the name is qualified.
    pub fn schema(&self) -> Option<&str> {
        self.0.iter().rev().nth(1).map(|part| part.name.as_str())
    }
}

#[derive(Debug, Clone)]
pub struct Statement {
    pub kind: StatementKind,
    /// Excludes the terminating semicolon.
    pub span: Span,
}

impl PartialEq for Statement {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum StatementKind {
    // Queries and DML
    Query(Box<Query>),
    Insert(Box<Insert>),
    Update(Box<Update>),
    Delete(Box<Delete>),
    Merge(Box<Merge>),
    Truncate(Truncate),

    // DDL
    CreateSchema(CreateSchema),
    CreateTable(Box<CreateTable>),
    CreateTableAs(Box<CreateTableAs>),
    CreateIndex(Box<CreateIndex>),
    CreateView(Box<CreateView>),
    CreateMaterializedView(Box<CreateMaterializedView>),
    CreateSequence(CreateSequence),
    CreateType(CreateType),
    CreateDomain(Box<CreateDomain>),
    CreateExtension(CreateExtension),
    CreateFunction(Box<CreateFunction>),
    CreateTrigger(Box<CreateTrigger>),
    CreatePolicy(Box<CreatePolicy>),
    AlterTable(AlterTable),
    AlterSequence(AlterSequence),
    AlterType(AlterType),
    AlterDomain(Box<AlterDomain>),
    AlterPolicy(Box<AlterPolicy>),
    AlterObject(AlterObject),
    Drop(Drop),
    Comment(Comment),
    Grant(Grant),
    Revoke(Revoke),
    AlterDefaultPrivileges(AlterDefaultPrivileges),

    // Notifications
    Notify(Notify),
    /// `LISTEN channel`
    Listen(Ident),
    /// `UNLISTEN channel`, or `UNLISTEN *` for `None`.
    Unlisten(Option<Ident>),

    // Script glue, found in dumps and migrations
    Set(SetVariable),
    Do(DoBlock),
    Begin,
    Commit,
    Rollback,
}

/// `SET [LOCAL] name = value, ...`
#[derive(Debug, Clone, PartialEq)]
pub struct SetVariable {
    pub local: bool,
    pub name: ObjectName,
    /// Empty for `DEFAULT`. Bare words are stored as strings.
    pub values: Vec<Literal>,
}

/// `NOTIFY channel [, 'payload']`
#[derive(Debug, Clone, PartialEq)]
pub struct Notify {
    pub channel: Ident,
    pub payload: Option<String>,
}

/// `DO [LANGUAGE lang] 'code'`
#[derive(Debug, Clone, PartialEq)]
pub struct DoBlock {
    pub language: Option<Ident>,
    pub body: String,
}
