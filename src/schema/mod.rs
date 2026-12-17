//! A model of a database schema, built by applying DDL statements in order.
//!
//! The model is normalised so that equal schemas compare equal however their
//! DDL was written: names are qualified, built-in types have one spelling,
//! column constraints become table constraints, and objects that were not
//! named get the names PostgreSQL would choose.
//!
//! ```
//! let mut catalog = pgc::schema::Catalog::new();
//! for statement in pgc::parse("CREATE TABLE users (id serial PRIMARY KEY, email text UNIQUE)")? {
//!     catalog.apply(&statement).unwrap();
//! }
//! let users = catalog.table("public", "users").unwrap();
//! let names: Vec<&str> = users.constraints.iter().map(|c| c.name.as_str()).collect();
//! assert_eq!(names, ["users_email_key", "users_pkey"]);
//! assert!(catalog.to_sql().contains("CREATE SEQUENCE public.users_id_seq AS integer;"));
//! # Ok::<(), pgc::ParseError>(())
//! ```

mod apply;
mod builtin_types;
mod casts;
mod diff;
pub(crate) mod expr;
pub mod extensions;
pub mod locks;
mod names;
pub mod privileges;
mod render;

use std::collections::BTreeMap;

pub use diff::Migration;
pub use privileges::{Acl, Privilege};
use std::fmt;

use crate::ast::{
    self, CompositeAttribute, ConstraintAttributes, DataType, Expr, GeneratedStorage, ObjectName, Parameter,
    PartitionBound, PartitionBy, Persistence, ReplicaIdentity, Span, TableConstraintKind,
};

/// A schema-qualified name, without quotes.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QualifiedName {
    pub schema: String,
    pub name: String,
}

impl QualifiedName {
    pub fn new(schema: impl Into<String>, name: impl Into<String>) -> Self {
        QualifiedName { schema: schema.into(), name: name.into() }
    }
}

/// Quoted as needed, as in SQL.
impl fmt::Display for QualifiedName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        names::object_name(self).fmt(f)
    }
}

/// When an object was created, relative to the others. Kept to recreate
/// objects in a working order, but not part of what an object is: all
/// orders are equal.
#[derive(Debug, Clone, Copy)]
struct Order(u64);

impl PartialEq for Order {
    fn eq(&self, _: &Order) -> bool {
        true
    }
}

/// The whole database. Two catalogs are equal when they hold the same
/// objects, whatever order they were created in.
#[derive(Debug, Clone)]
pub struct Catalog {
    pub schemas: BTreeMap<String, Schema>,
    pub extensions: BTreeMap<String, Extension>,
    /// Not part of the schema, but needed to resolve unqualified names.
    search_path: Vec<String>,
    /// Creation order, so that objects can be recreated in a working order.
    next_order: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Schema {
    pub name: String,
    pub comment: Option<String>,
    pub tables: BTreeMap<String, Table>,
    pub views: BTreeMap<String, View>,
    pub sequences: BTreeMap<String, Sequence>,
    pub indexes: BTreeMap<String, Index>,
    pub types: BTreeMap<String, UserType>,
    /// Keyed by signature, such as `add(integer, integer)`.
    pub functions: BTreeMap<String, Function>,
    /// What roles other than the owner may do with it.
    pub acl: Acl,
    order: Order,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Extension {
    pub name: String,
    /// `WITH SCHEMA`, as written.
    pub schema: Option<String>,
    /// The schema its types and functions are in: the one given, or the
    /// first of the search path when it was created.
    pub installed_in: String,
    pub version: Option<String>,
    pub comment: Option<String>,
    order: Order,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    pub name: QualifiedName,
    pub persistence: Persistence,
    /// `CREATE TABLE name OF type`: the columns are the type's attributes.
    pub of_type: Option<QualifiedName>,
    pub columns: Vec<Column>,
    /// Primary keys, unique, foreign key, check and exclusion constraints.
    /// `NOT NULL` is a property of the column.
    pub constraints: Vec<Constraint>,
    pub partition_by: Option<PartitionBy>,
    pub partition_of: Option<(QualifiedName, PartitionBound)>,
    pub inherits: Vec<QualifiedName>,
    pub access_method: Option<String>,
    pub parameters: Vec<Parameter>,
    pub tablespace: Option<String>,
    pub row_level_security: bool,
    pub force_row_level_security: bool,
    pub replica_identity: Option<ReplicaIdentity>,
    pub triggers: BTreeMap<String, Trigger>,
    /// Triggers that do not fire as usual, by name. Includes the triggers
    /// partitions get from their parent, which are not in `triggers`.
    pub trigger_states: BTreeMap<String, ast::TriggerState>,
    pub policies: BTreeMap<String, Policy>,
    /// The search path when this was defined: unqualified names in its
    /// expressions and queries are resolved with it.
    pub search_path: Vec<String>,
    pub comment: Option<String>,
    /// What roles other than the owner may do with it.
    pub acl: Acl,
    order: Order,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    pub name: String,
    /// Comes from a parent named in `INHERITS`, and is not declared in the
    /// table itself. Partitions do not mark their columns this way.
    pub inherited: bool,
    pub data_type: DataType,
    pub collation: Option<ObjectName>,
    pub not_null: bool,
    /// The name of the `NOT NULL` constraint, when it is not the default
    /// `table_column_not_null`, as for partitions, which use their parent's.
    pub not_null_name: Option<String>,
    /// For an inherited column: the table declares the `NOT NULL` itself,
    /// besides getting it from its parent.
    pub not_null_declared: bool,
    /// The `NOT NULL` constraint was added `NOT VALID`, so existing rows
    /// may break it.
    pub not_null_not_valid: bool,
    /// The comment on the `NOT NULL` constraint.
    pub not_null_comment: Option<String>,
    pub default: Option<Expr>,
    pub generated: Option<(Expr, GeneratedStorage)>,
    pub identity: Option<Identity>,
    pub storage: Option<String>,
    pub compression: Option<String>,
    /// Planner settings: `SET STATISTICS`, and options such as `n_distinct`.
    pub statistics: Option<i64>,
    pub parameters: Vec<Parameter>,
    pub comment: Option<String>,
    /// What roles other than the owner may do with the column alone.
    pub acl: Acl,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Identity {
    /// `GENERATED ALWAYS`, as opposed to `BY DEFAULT`
    pub always: bool,
    /// The sequence behind the column.
    pub sequence: QualifiedName,
    pub options: SequenceOptions,
    /// What roles other than the owner may do with the sequence.
    pub acl: Acl,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Constraint {
    pub name: String,
    /// Never `NotNull`. Foreign keys name their target table in full and list
    /// its columns, even when they were left to default to the primary key.
    pub kind: TableConstraintKind,
    /// Only the attributes that differ from the defaults are set.
    pub attributes: ConstraintAttributes,
    pub comment: Option<String>,
    /// The comment on the index of a primary key, unique or exclusion constraint.
    pub index_comment: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Index {
    pub name: QualifiedName,
    pub table: QualifiedName,
    /// With the name and table filled in.
    pub definition: ast::CreateIndex,
    /// The search path when this was defined: unqualified names in its
    /// expressions and queries are resolved with it.
    pub search_path: Vec<String>,
    pub comment: Option<String>,
    order: Order,
}

#[derive(Debug, Clone, PartialEq)]
pub struct View {
    pub name: QualifiedName,
    pub materialized: bool,
    pub columns: Vec<String>,
    pub parameters: Vec<Parameter>,
    pub query: ast::Query,
    pub check_option: Option<ast::CheckOption>,
    /// Only for materialized views.
    pub with_data: bool,
    /// `INSTEAD OF` triggers and the like.
    pub triggers: BTreeMap<String, Trigger>,
    /// The search path when this was defined: unqualified names in its
    /// expressions and queries are resolved with it.
    pub search_path: Vec<String>,
    pub comment: Option<String>,
    /// What roles other than the owner may do with it.
    pub acl: Acl,
    order: Order,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sequence {
    pub name: QualifiedName,
    pub options: SequenceOptions,
    /// The column that owns the sequence, as with `serial`.
    pub owned_by: Option<(QualifiedName, String)>,
    pub comment: Option<String>,
    /// What roles other than the owner may do with it.
    pub acl: Acl,
    order: Order,
}

/// Every option, with defaults filled in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SequenceOptions {
    /// `int2`, `int4` or `int8`
    pub data_type: String,
    pub increment: i64,
    pub min_value: i64,
    pub max_value: i64,
    pub start: i64,
    pub cache: i64,
    pub cycle: bool,
    pub unlogged: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct UserType {
    pub name: QualifiedName,
    pub kind: TypeKind,
    /// The search path when this was defined: unqualified names in its
    /// expressions and queries are resolved with it.
    pub search_path: Vec<String>,
    pub comment: Option<String>,
    /// What roles other than the owner may do with it.
    pub acl: Acl,
    order: Order,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypeKind {
    Enum(Vec<String>),
    Composite(Vec<CompositeAttribute>),
    Range(Vec<Parameter>),
    Base(Vec<Parameter>),
    /// Declared with `CREATE TYPE name` and not defined yet.
    Shell,
    Domain(Box<Domain>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Domain {
    pub data_type: DataType,
    pub collation: Option<ObjectName>,
    pub default: Option<Expr>,
    pub not_null: bool,
    pub checks: Vec<DomainCheck>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DomainCheck {
    pub name: String,
    pub expr: Expr,
    pub not_valid: bool,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Function {
    pub name: QualifiedName,
    /// The name and input argument types, which identify the function.
    pub signature: String,
    /// With the name qualified and the types resolved.
    pub definition: ast::CreateFunction,
    /// The search path when this was defined: unqualified names in its
    /// expressions and queries are resolved with it.
    pub search_path: Vec<String>,
    pub comment: Option<String>,
    /// What roles other than the owner may do with it.
    pub acl: Acl,
    order: Order,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Trigger {
    pub name: String,
    /// With the table qualified.
    pub definition: ast::CreateTrigger,
    /// The search path when this was defined: unqualified names in its
    /// expressions and queries are resolved with it.
    pub search_path: Vec<String>,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Policy {
    pub name: String,
    /// With the table qualified.
    pub definition: ast::CreatePolicy,
    /// The search path when this was defined: unqualified names in its
    /// expressions and queries are resolved with it.
    pub search_path: Vec<String>,
    pub comment: Option<String>,
}

/// Why a statement could not be applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaError {
    pub message: String,
    /// The statement, or the part of it at fault.
    pub span: Span,
}

impl fmt::Display for SchemaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for SchemaError {}

/// Something worth knowing about a statement that was applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub kind: NoteKind,
    pub message: String,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NoteKind {
    /// The statement does not describe the schema, or describes a part the
    /// model leaves out, such as privileges. The message says which.
    Ignored,
    /// The statement was applied, but probably not as intended.
    Warning,
}

impl PartialEq for Catalog {
    fn eq(&self, other: &Catalog) -> bool {
        self.schemas == other.schemas && self.extensions == other.extensions
    }
}

impl Default for Catalog {
    fn default() -> Self {
        Self::new()
    }
}

impl Catalog {
    /// An empty database, with only the `public` schema.
    pub fn new() -> Self {
        let mut catalog = Catalog {
            schemas: BTreeMap::new(),
            extensions: BTreeMap::new(),
            search_path: vec![],
            next_order: 0,
        };
        let public = catalog.new_schema("public".into());
        catalog.schemas.insert("public".into(), public);
        catalog.search_path = vec!["public".into()];
        catalog
    }

    /// The schema of an extension's type, if an extension that the schema
    /// creates adds a type of this name.
    pub fn extension_type_schema(&self, name: &str) -> Option<&str> {
        let known = extensions::with_type(name)?;
        self.extensions.get(known.name).map(|e| e.installed_in.as_str())
    }

    /// Whether the schema creates the extension.
    pub fn has_extension(&self, name: &str) -> bool {
        self.extensions.contains_key(name)
    }

    pub fn table(&self, schema: &str, name: &str) -> Option<&Table> {
        self.schemas.get(schema)?.tables.get(name)
    }

    fn next_order(&mut self) -> Order {
        self.next_order += 1;
        Order(self.next_order)
    }

    fn new_schema(&mut self, name: String) -> Schema {
        Schema {
            acl: if name == "public" { privileges::public_schema_acl() } else { Acl::new() },
            name,
            comment: None,
            tables: BTreeMap::new(),
            views: BTreeMap::new(),
            sequences: BTreeMap::new(),
            indexes: BTreeMap::new(),
            types: BTreeMap::new(),
            functions: BTreeMap::new(),
            order: self.next_order(),
        }
    }
}

impl Table {
    pub fn column(&self, name: &str) -> Option<&Column> {
        self.columns.iter().find(|column| column.name == name)
    }

    /// The name of the `NOT NULL` constraint of a column, if it has one.
    pub fn not_null_name(&self, column: &Column) -> Option<String> {
        column.not_null.then(|| match &column.not_null_name {
            Some(name) => name.clone(),
            None => names::default_not_null_name(&self.name.name, &column.name),
        })
    }

    /// Puts constraints in name order, as they have no other, and forgets
    /// `NOT NULL` constraint names that are the default ones.
    fn tidy(&mut self) {
        self.constraints.sort_by(|a, b| a.name.cmp(&b.name));
        for column in &mut self.columns {
            let default = names::default_not_null_name(&self.name.name, &column.name);
            if !column.not_null || column.not_null_name.as_ref() == Some(&default) {
                column.not_null_name = None;
            }
        }
    }

    pub fn primary_key(&self) -> Option<&Constraint> {
        self.constraints.iter().find(|c| matches!(c.kind, TableConstraintKind::PrimaryKey { .. }))
    }
}

impl SequenceOptions {
    /// The defaults for a sequence of the given type.
    fn defaults(data_type: &str, increment: i64) -> Self {
        let (min, max) = integer_range(data_type);
        let (min_value, max_value) = if increment > 0 { (1, max) } else { (min, -1) };
        SequenceOptions {
            data_type: data_type.into(),
            increment,
            min_value,
            max_value,
            start: if increment > 0 { min_value } else { max_value },
            cache: 1,
            cycle: false,
            unlogged: false,
        }
    }
}

fn integer_range(data_type: &str) -> (i64, i64) {
    match data_type {
        "int2" => (i16::MIN.into(), i16::MAX.into()),
        "int4" => (i32::MIN.into(), i32::MAX.into()),
        _ => (i64::MIN, i64::MAX),
    }
}

/// Whether `name` is a type that PostgreSQL defines in `pg_catalog`.
pub(crate) fn is_builtin_type(name: &str) -> bool {
    builtin_types::BUILTIN_TYPES.binary_search(&name).is_ok()
}

#[cfg(test)]
mod tests;
