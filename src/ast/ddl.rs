use super::{
    DataType, Expr, Ident, Literal, NullsOrder, ObjectName, Operator, Query, SetVariable, SortDirection,
    Statement,
};

// ---------------------------------------------------------------- shared bits

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Persistence {
    #[default]
    Permanent,
    Temporary,
    Unlogged,
}

/// `name = value` in `WITH (...)` and similar lists.
#[derive(Debug, Clone, PartialEq)]
pub struct Parameter {
    pub name: ObjectName,
    pub value: Option<ParameterValue>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ParameterValue {
    Literal(Literal),
    /// A bare word such as `off` or `float8`.
    Word(String),
    /// A type or a qualified name.
    Type(DataType),
    Operator(Operator),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Role {
    Name(Ident),
    Public,
    CurrentUser,
    CurrentRole,
    SessionUser,
}

// --------------------------------------------------------------------- tables

#[derive(Debug, Clone, PartialEq)]
pub struct CreateTable {
    pub persistence: Persistence,
    pub if_not_exists: bool,
    pub name: ObjectName,
    pub elements: Vec<TableElement>,
    /// `CREATE TABLE t OF composite_type`
    pub of_type: Option<ObjectName>,
    pub partition_of: Option<PartitionOf>,
    pub inherits: Vec<ObjectName>,
    pub partition_by: Option<PartitionBy>,
    pub options: TableOptions,
}

/// Physical options shared by everything that creates a table-like relation.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TableOptions {
    pub access_method: Option<Ident>,
    pub parameters: Vec<Parameter>,
    pub on_commit: Option<OnCommit>,
    pub tablespace: Option<Ident>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnCommit {
    PreserveRows,
    DeleteRows,
    Drop,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TableElement {
    Column(ColumnDef),
    Constraint(TableConstraint),
    Like { table: ObjectName, options: Vec<LikeOption> },
}

#[derive(Debug, Clone, PartialEq)]
pub struct LikeOption {
    pub including: bool,
    pub property: LikeProperty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LikeProperty {
    Comments,
    Compression,
    Constraints,
    Defaults,
    Generated,
    Identity,
    Indexes,
    Statistics,
    Storage,
    All,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ColumnDef {
    pub name: Ident,
    /// `None` only in `PARTITION OF` and `OF type` tables.
    pub data_type: Option<DataType>,
    /// `STORAGE EXTERNAL`; `default` for `STORAGE DEFAULT`
    pub storage: Option<Ident>,
    pub compression: Option<Ident>,
    pub collation: Option<ObjectName>,
    pub constraints: Vec<ColumnConstraint>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ColumnConstraint {
    pub name: Option<Ident>,
    pub kind: ColumnConstraintKind,
    pub attributes: ConstraintAttributes,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ColumnConstraintKind {
    NotNull,
    Null,
    Default(Expr),
    Check(Expr),
    Unique { nulls_not_distinct: bool, index: IndexOptions },
    PrimaryKey { index: IndexOptions },
    References(ForeignKeyTarget),
    Generated { expr: Expr, storage: GeneratedStorage },
    Identity { always: bool, options: Vec<SequenceOption> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeneratedStorage {
    Stored,
    /// Also the default when neither keyword is given (PostgreSQL 18).
    Virtual,
}

/// Trailing constraint attributes; `None` means not specified.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ConstraintAttributes {
    pub deferrable: Option<bool>,
    pub initially_deferred: Option<bool>,
    pub enforced: Option<bool>,
    pub not_valid: bool,
    pub no_inherit: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TableConstraint {
    pub name: Option<Ident>,
    pub kind: TableConstraintKind,
    pub attributes: ConstraintAttributes,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TableConstraintKind {
    Check(Expr),
    NotNull(Ident),
    Unique {
        nulls_not_distinct: bool,
        key: ConstraintKey,
        index: IndexOptions,
    },
    PrimaryKey {
        key: ConstraintKey,
        index: IndexOptions,
    },
    ForeignKey {
        columns: Vec<Ident>,
        /// The last column is marked `PERIOD`.
        period: bool,
        target: ForeignKeyTarget,
    },
    Exclude {
        method: Option<Ident>,
        elements: Vec<ExcludeElement>,
        index: IndexOptions,
        filter: Option<Expr>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum ConstraintKey {
    Columns {
        columns: Vec<Ident>,
        without_overlaps: bool,
    },
    /// `USING INDEX name`, only in `ALTER TABLE ... ADD`
    ExistingIndex(Ident),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExcludeElement {
    pub element: IndexElement,
    pub operator: Operator,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ForeignKeyTarget {
    pub table: ObjectName,
    /// Empty when the primary key is implied.
    pub columns: Vec<Ident>,
    /// The last column is marked `PERIOD`.
    pub period: bool,
    pub match_type: Option<MatchType>,
    pub on_delete: Option<ReferentialAction>,
    pub on_update: Option<ReferentialAction>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchType {
    Full,
    Partial,
    Simple,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ReferentialAction {
    NoAction,
    Restrict,
    Cascade,
    /// With the affected columns, if restricted to some.
    SetNull(Vec<Ident>),
    SetDefault(Vec<Ident>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct PartitionBy {
    pub strategy: PartitionStrategy,
    pub keys: Vec<PartitionKey>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartitionStrategy {
    Range,
    List,
    Hash,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PartitionKey {
    pub expr: Expr,
    pub collation: Option<ObjectName>,
    pub opclass: Option<ObjectName>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PartitionOf {
    pub parent: ObjectName,
    pub bound: PartitionBound,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PartitionBound {
    Default,
    In(Vec<Expr>),
    /// `MINVALUE` and `MAXVALUE` appear as column references, as in PostgreSQL.
    Range {
        from: Vec<Expr>,
        to: Vec<Expr>,
    },
    Hash {
        modulus: i64,
        remainder: i64,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct CreateTableAs {
    pub persistence: Persistence,
    pub if_not_exists: bool,
    pub name: ObjectName,
    pub columns: Vec<Ident>,
    pub options: TableOptions,
    pub query: Query,
    pub with_data: bool,
}

// -------------------------------------------------------------------- indexes

#[derive(Debug, Clone, PartialEq)]
pub struct CreateIndex {
    pub unique: bool,
    pub concurrently: bool,
    pub if_not_exists: bool,
    pub name: Option<Ident>,
    pub table: ObjectName,
    pub only: bool,
    pub method: Option<Ident>,
    pub elements: Vec<IndexElement>,
    pub nulls_not_distinct: bool,
    pub options: IndexOptions,
    pub filter: Option<Expr>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IndexElement {
    /// A plain column is an `ExprKind::Column`.
    pub expr: Expr,
    pub collation: Option<ObjectName>,
    pub opclass: Option<ObjectName>,
    pub opclass_parameters: Vec<Parameter>,
    pub direction: Option<SortDirection>,
    pub nulls: Option<NullsOrder>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct IndexOptions {
    pub include: Vec<Ident>,
    pub parameters: Vec<Parameter>,
    pub tablespace: Option<Ident>,
}

// ---------------------------------------------------------------------- views

#[derive(Debug, Clone, PartialEq)]
pub struct CreateView {
    pub or_replace: bool,
    pub persistence: Persistence,
    pub recursive: bool,
    pub name: ObjectName,
    pub columns: Vec<Ident>,
    pub parameters: Vec<Parameter>,
    pub query: Query,
    pub check_option: Option<CheckOption>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckOption {
    Local,
    /// Also the default when neither keyword is given.
    Cascaded,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CreateMaterializedView {
    pub if_not_exists: bool,
    pub name: ObjectName,
    pub columns: Vec<Ident>,
    pub options: TableOptions,
    pub query: Query,
    pub with_data: bool,
}

// ---------------------------------------- schemas, sequences, types, domains

#[derive(Debug, Clone, PartialEq)]
pub struct CreateSchema {
    pub if_not_exists: bool,
    /// `None` when only `AUTHORIZATION` is given.
    pub name: Option<Ident>,
    pub owner: Option<Role>,
    /// `CREATE` and `GRANT` statements nested in the schema definition.
    pub elements: Vec<Statement>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CreateSequence {
    pub persistence: Persistence,
    pub if_not_exists: bool,
    pub name: ObjectName,
    pub options: Vec<SequenceOption>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SequenceOption {
    As(DataType),
    Increment(i64),
    /// `None` for `NO MINVALUE`
    MinValue(Option<i64>),
    /// `None` for `NO MAXVALUE`
    MaxValue(Option<i64>),
    Start(i64),
    Restart(Option<i64>),
    Cache(i64),
    Cycle(bool),
    /// `None` for `OWNED BY NONE`
    OwnedBy(Option<ObjectName>),
    /// These two are only for identity columns, as written by `pg_dump`.
    SequenceName(ObjectName),
    Logged(bool),
}

#[derive(Debug, Clone, PartialEq)]
pub struct CreateType {
    pub name: ObjectName,
    pub definition: TypeDefinition,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypeDefinition {
    Enum(Vec<String>),
    Composite(Vec<CompositeAttribute>),
    Range(Vec<Parameter>),
    Base(Vec<Parameter>),
    /// `CREATE TYPE t;`
    Shell,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompositeAttribute {
    pub name: Ident,
    pub data_type: DataType,
    pub collation: Option<ObjectName>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CreateDomain {
    pub name: ObjectName,
    pub data_type: DataType,
    pub collation: Option<ObjectName>,
    pub constraints: Vec<ColumnConstraint>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CreateExtension {
    pub if_not_exists: bool,
    pub name: Ident,
    pub schema: Option<Ident>,
    pub version: Option<String>,
    pub cascade: bool,
}

// ----------------------------------------------------------------- functions

#[derive(Debug, Clone, PartialEq)]
pub struct CreateFunction {
    pub or_replace: bool,
    /// `CREATE PROCEDURE`
    pub procedure: bool,
    pub name: ObjectName,
    pub params: Vec<FunctionParam>,
    pub returns: Option<FunctionReturns>,
    pub language: Option<Ident>,
    pub volatility: Option<Volatility>,
    /// `STRICT` / `RETURNS NULL ON NULL INPUT`, or `CALLED ON NULL INPUT`
    pub strict: Option<bool>,
    pub security_definer: Option<bool>,
    pub leakproof: Option<bool>,
    pub window: bool,
    pub parallel: Option<Ident>,
    pub cost: Option<f64>,
    pub rows: Option<f64>,
    pub support: Option<ObjectName>,
    pub transforms: Vec<DataType>,
    pub settings: Vec<FunctionSetting>,
    pub body: Option<FunctionBody>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FunctionParam {
    pub mode: Option<ParamMode>,
    pub name: Option<Ident>,
    pub data_type: DataType,
    pub default: Option<Expr>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamMode {
    In,
    Out,
    InOut,
    Variadic,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FunctionReturns {
    Type(DataType),
    Table(Vec<(Ident, DataType)>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Volatility {
    Immutable,
    Stable,
    Volatile,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FunctionSetting {
    Set(SetVariable),
    /// `SET name FROM CURRENT`
    FromCurrent(ObjectName),
}

#[derive(Debug, Clone, PartialEq)]
pub enum FunctionBody {
    /// `AS 'definition'`, with the link symbol of C functions
    Source { definition: String, link_symbol: Option<String> },
    /// `RETURN expr`
    Return(Expr),
    /// `BEGIN ATOMIC ... END`
    Atomic(Vec<AtomicStatement>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum AtomicStatement {
    Return(Expr),
    Statement(Statement),
}

// ------------------------------------------------------ triggers and policies

#[derive(Debug, Clone, PartialEq)]
pub struct CreateTrigger {
    pub or_replace: bool,
    pub constraint: bool,
    pub name: Ident,
    pub timing: TriggerTiming,
    pub events: Vec<TriggerEvent>,
    pub table: ObjectName,
    /// `FROM table` of constraint triggers
    pub from: Option<ObjectName>,
    pub attributes: ConstraintAttributes,
    pub old_table: Option<Ident>,
    pub new_table: Option<Ident>,
    pub for_each_row: bool,
    pub when: Option<Expr>,
    pub function: ObjectName,
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerTiming {
    Before,
    After,
    InsteadOf,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TriggerEvent {
    Insert,
    Delete,
    Truncate,
    /// With the columns of `UPDATE OF`, if any.
    Update(Vec<Ident>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct CreatePolicy {
    pub name: Ident,
    pub table: ObjectName,
    /// `false` for `AS RESTRICTIVE`
    pub permissive: bool,
    pub command: PolicyCommand,
    /// Empty when `TO` is omitted, which means `PUBLIC`.
    pub roles: Vec<Role>,
    pub using: Option<Expr>,
    pub with_check: Option<Expr>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolicyCommand {
    All,
    Select,
    Insert,
    Update,
    Delete,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AlterPolicy {
    pub name: Ident,
    pub table: ObjectName,
    pub roles: Vec<Role>,
    pub using: Option<Expr>,
    pub with_check: Option<Expr>,
}

// ---------------------------------------------------------------------- alter

#[derive(Debug, Clone, PartialEq)]
pub struct AlterTable {
    /// What was written after `ALTER`: a table, index, view, materialized view or sequence.
    pub kind: ObjectKind,
    pub if_exists: bool,
    pub only: bool,
    pub name: ObjectName,
    pub actions: Vec<AlterTableAction>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AlterTableAction {
    AddColumn {
        if_not_exists: bool,
        column: Box<ColumnDef>,
    },
    DropColumn {
        if_exists: bool,
        name: Ident,
        cascade: bool,
    },
    AlterColumn {
        name: Ident,
        action: AlterColumnAction,
    },
    AddConstraint(Box<TableConstraint>),
    AlterConstraint {
        name: Ident,
        attributes: ConstraintAttributes,
        /// `INHERIT`, the opposite of `attributes.no_inherit`
        inherit: bool,
    },
    ValidateConstraint(Ident),
    DropConstraint {
        if_exists: bool,
        name: Ident,
        cascade: bool,
    },
    RenameTo(Ident),
    RenameColumn {
        from: Ident,
        to: Ident,
    },
    RenameConstraint {
        from: Ident,
        to: Ident,
    },
    SetSchema(Ident),
    OwnerTo(Role),
    AttachPartition {
        partition: ObjectName,
        /// `None` only for `ALTER INDEX`
        bound: Option<PartitionBound>,
    },
    DetachPartition {
        partition: ObjectName,
        concurrently: bool,
        finalize: bool,
    },
    Inherit(ObjectName),
    NoInherit(ObjectName),
    RowLevelSecurity(RowLevelSecurity),
    Trigger {
        name: TriggerSelector,
        state: TriggerState,
    },
    SetParameters(Vec<Parameter>),
    ResetParameters(Vec<Parameter>),
    SetTablespace(Ident),
    /// `None` for `DEFAULT`
    SetAccessMethod(Option<Ident>),
    SetLogged(bool),
    ClusterOn(Ident),
    SetWithoutCluster,
    ReplicaIdentity(ReplicaIdentity),
}

#[derive(Debug, Clone, PartialEq)]
pub enum AlterColumnAction {
    SetDefault(Expr),
    DropDefault,
    SetNotNull,
    DropNotNull,
    SetType {
        data_type: DataType,
        collation: Option<ObjectName>,
        using: Option<Expr>,
    },
    SetExpression(Expr),
    DropExpression {
        if_exists: bool,
    },
    AddIdentity {
        always: bool,
        options: Vec<SequenceOption>,
    },
    SetIdentity {
        always: Option<bool>,
        options: Vec<SequenceOption>,
    },
    DropIdentity {
        if_exists: bool,
    },
    /// `None` for `DEFAULT`
    SetStatistics(Option<i64>),
    SetStorage(Ident),
    SetCompression(Ident),
    SetParameters(Vec<Parameter>),
    ResetParameters(Vec<Parameter>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowLevelSecurity {
    Enable,
    Disable,
    Force,
    NoForce,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TriggerSelector {
    Name(Ident),
    All,
    User,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerState {
    Enable,
    EnableReplica,
    EnableAlways,
    Disable,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ReplicaIdentity {
    Default,
    Full,
    Nothing,
    UsingIndex(Ident),
}

#[derive(Debug, Clone, PartialEq)]
pub struct AlterSequence {
    pub if_exists: bool,
    pub name: ObjectName,
    pub options: Vec<SequenceOption>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AlterType {
    pub name: ObjectName,
    /// More than one only for attribute changes.
    pub actions: Vec<AlterTypeAction>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AlterTypeAction {
    AddValue { if_not_exists: bool, value: String, position: Option<EnumPosition> },
    RenameValue { from: String, to: String },
    AddAttribute { attribute: CompositeAttribute, cascade: bool },
    DropAttribute { if_exists: bool, name: Ident, cascade: bool },
    AlterAttribute { attribute: CompositeAttribute, cascade: bool },
    RenameAttribute { from: Ident, to: Ident, cascade: bool },
    RenameTo(Ident),
    SetSchema(Ident),
    OwnerTo(Role),
}

#[derive(Debug, Clone, PartialEq)]
pub enum EnumPosition {
    Before(String),
    After(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct AlterDomain {
    pub name: ObjectName,
    pub action: AlterDomainAction,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AlterDomainAction {
    SetDefault(Expr),
    DropDefault,
    SetNotNull,
    DropNotNull,
    AddConstraint(ColumnConstraint),
    DropConstraint { if_exists: bool, name: Ident, cascade: bool },
    ValidateConstraint(Ident),
    RenameConstraint { from: Ident, to: Ident },
    RenameTo(Ident),
    SetSchema(Ident),
    OwnerTo(Role),
}

/// `ALTER kind name {RENAME TO | SET SCHEMA | OWNER TO}` for objects without a
/// more specific statement.
#[derive(Debug, Clone, PartialEq)]
pub struct AlterObject {
    pub object: ObjectRef,
    pub action: AlterObjectAction,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AlterObjectAction {
    RenameTo(Ident),
    SetSchema(Ident),
    OwnerTo(Role),
}

// -------------------------------------------------- drop, comment, privileges

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectKind {
    Table,
    ForeignTable,
    Index,
    View,
    MaterializedView,
    Sequence,
    Schema,
    Type,
    Domain,
    Extension,
    Collation,
    Statistics,
    Database,
    Role,
    Tablespace,
    Language,
    Function,
    Procedure,
    Routine,
    Aggregate,
    Trigger,
    Policy,
    Rule,
    Constraint,
    Column,
}

/// A reference to an existing object of any kind.
#[derive(Debug, Clone, PartialEq)]
pub enum ObjectRef {
    /// Tables, types, schemas and everything else identified by name alone.
    /// For a column, the last part is the column name.
    Named {
        kind: ObjectKind,
        name: ObjectName,
    },
    /// Functions, procedures, routines and aggregates.
    Routine {
        kind: ObjectKind,
        signature: RoutineSignature,
    },
    /// Triggers, policies, rules and constraints.
    OnTable {
        kind: ObjectKind,
        name: Ident,
        table: ObjectName,
    },
    DomainConstraint {
        name: Ident,
        domain: ObjectName,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct RoutineSignature {
    pub name: ObjectName,
    /// `None` when the parentheses are omitted.
    pub params: Option<Vec<FunctionParam>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Drop {
    pub objects: Vec<ObjectRef>,
    pub if_exists: bool,
    pub concurrently: bool,
    pub cascade: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Comment {
    pub object: ObjectRef,
    /// `None` for `IS NULL`
    pub text: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Grant {
    pub privileges: Privileges,
    /// `None` when granting role membership; the roles are then in `privileges`.
    pub target: Option<GrantTarget>,
    pub grantees: Vec<Role>,
    /// `WITH GRANT OPTION`, or `WITH ADMIN OPTION` for role membership
    pub with_grant_option: bool,
    pub granted_by: Option<Role>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Revoke {
    pub grant_option_for: bool,
    pub privileges: Privileges,
    /// `None` when revoking role membership; the roles are then in `privileges`.
    pub target: Option<GrantTarget>,
    pub grantees: Vec<Role>,
    pub granted_by: Option<Role>,
    pub cascade: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Privileges {
    /// `ALL [PRIVILEGES]`, with optional columns
    All(Vec<Ident>),
    List(Vec<Privilege>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Privilege {
    /// `select`, `usage`, ... or a role name
    pub name: Ident,
    pub columns: Vec<Ident>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum GrantTarget {
    Objects(Vec<ObjectRef>),
    /// `ALL TABLES IN SCHEMA a, b`
    AllInSchema {
        kind: ObjectKind,
        schemas: Vec<Ident>,
    },
    /// `TABLES`, `FUNCTIONS`, ... in `ALTER DEFAULT PRIVILEGES`
    Future(ObjectKind),
}

#[derive(Debug, Clone, PartialEq)]
pub struct AlterDefaultPrivileges {
    pub for_roles: Vec<Role>,
    pub in_schemas: Vec<Ident>,
    pub action: DefaultPrivilegesAction,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DefaultPrivilegesAction {
    Grant(Grant),
    Revoke(Revoke),
}
