use super::{Ident, ObjectName, OrderBy, Query, Span, WindowSpec};

#[derive(Debug, Clone)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

impl PartialEq for Expr {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    Literal(Literal),
    /// `$1`
    Param(u32),
    /// `col`, `tbl.col`, `schema.tbl.col`
    Column(ObjectName),
    /// `*` or `tbl.*`
    Wildcard(Option<ObjectName>),
    /// `base[1]`, `(base).field`, `(base).*`
    Indirection {
        base: Box<Expr>,
        path: Vec<Indirection>,
    },
    /// `DEFAULT` as a value in `INSERT` and `UPDATE`
    Default,

    Not(Box<Expr>),
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    Unary {
        op: Operator,
        expr: Box<Expr>,
    },
    Binary {
        left: Box<Expr>,
        op: Operator,
        right: Box<Expr>,
    },
    /// `left op ANY (right)`. `LIKE` and friends appear as their operators (`~~`, ...).
    Quantified {
        left: Box<Expr>,
        op: Operator,
        quantifier: Quantifier,
        right: QuantifiedOperand,
    },

    Is {
        expr: Box<Expr>,
        test: IsTest,
        negated: bool,
    },
    IsDistinctFrom {
        left: Box<Expr>,
        right: Box<Expr>,
        negated: bool,
    },
    Between {
        expr: Box<Expr>,
        low: Box<Expr>,
        high: Box<Expr>,
        symmetric: bool,
        negated: bool,
    },
    InList {
        expr: Box<Expr>,
        list: Vec<Expr>,
        negated: bool,
    },
    InSubquery {
        expr: Box<Expr>,
        query: Box<Query>,
        negated: bool,
    },
    Like {
        expr: Box<Expr>,
        kind: LikeKind,
        pattern: Box<Expr>,
        escape: Option<Box<Expr>>,
        negated: bool,
    },

    /// `CAST(x AS t)`, `x::t` and `t 'literal'`
    Cast {
        expr: Box<Expr>,
        data_type: Box<DataType>,
    },
    Collate {
        expr: Box<Expr>,
        collation: ObjectName,
    },
    /// `AT TIME ZONE zone`, or `AT LOCAL` when `zone` is `None`
    AtTimeZone {
        expr: Box<Expr>,
        zone: Option<Box<Expr>>,
    },

    Case {
        operand: Option<Box<Expr>>,
        branches: Vec<CaseBranch>,
        otherwise: Option<Box<Expr>>,
    },
    Function(Box<FunctionCall>),
    Coalesce(Vec<Expr>),
    NullIf(Box<Expr>, Box<Expr>),
    Greatest(Vec<Expr>),
    Least(Vec<Expr>),
    Grouping(Vec<Expr>),
    /// `CURRENT_DATE`, `CURRENT_USER`, ...
    SqlValue {
        function: SqlValueFunction,
        precision: Option<u32>,
    },

    Array(Vec<Expr>),
    ArraySubquery(Box<Query>),
    /// `ROW(a, b)` if `explicit`, else `(a, b)`. The two differ in `GROUP BY`,
    /// where `(a, b)` is a list of columns.
    Row {
        items: Vec<Expr>,
        explicit: bool,
    },
    Subquery(Box<Query>),
    Exists(Box<Query>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Literal {
    Null,
    Bool(bool),
    Integer(i64),
    /// Anything that is not an integer fitting in 64 bits, verbatim.
    Number(String),
    String(String),
    /// `B'0101'`
    Bit(String),
    /// `X'1F'`
    Hex(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Indirection {
    Field(Ident),
    Wildcard,
    Subscript(Expr),
    Slice { lower: Option<Expr>, upper: Option<Expr> },
}

/// An operator; `schema` is set for `OPERATOR(schema.+)`.
#[derive(Debug, Clone, PartialEq)]
pub struct Operator {
    pub schema: Option<ObjectName>,
    pub symbol: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quantifier {
    /// `ANY` or `SOME`
    Any,
    All,
}

#[derive(Debug, Clone, PartialEq)]
pub enum QuantifiedOperand {
    Subquery(Box<Query>),
    Array(Box<Expr>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum IsTest {
    Null,
    True,
    False,
    Unknown,
    Document,
    Normalized(Option<NormalForm>),
    Json { kind: JsonKind, unique_keys: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NormalForm {
    Nfc,
    Nfd,
    Nfkc,
    Nfkd,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JsonKind {
    Value,
    Array,
    Object,
    Scalar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LikeKind {
    Like,
    ILike,
    SimilarTo,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CaseBranch {
    pub when: Expr,
    pub then: Expr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SqlValueFunction {
    CurrentDate,
    CurrentTime,
    CurrentTimestamp,
    LocalTime,
    LocalTimestamp,
    CurrentRole,
    CurrentUser,
    SessionUser,
    SystemUser,
    User,
    CurrentCatalog,
    CurrentSchema,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FunctionCall {
    pub name: ObjectName,
    pub args: Vec<FunctionArg>,
    /// `count(*)`
    pub star: bool,
    pub distinct: bool,
    pub order_by: Vec<OrderBy>,
    pub within_group: Vec<OrderBy>,
    pub filter: Option<Expr>,
    pub over: Option<Over>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FunctionArg {
    /// `name => value`
    pub name: Option<Ident>,
    pub value: Expr,
    pub variadic: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Over {
    /// `OVER w`
    Named(Ident),
    /// `OVER (...)`
    Spec(Box<WindowSpec>),
}

/// A type reference such as `varchar(20)[]`.
#[derive(Debug, Clone, PartialEq)]
pub struct DataType {
    /// SQL keywords are resolved (`integer` is `pg_catalog.int4`), other names
    /// are kept as written, so `int4` stays an unqualified `int4`.
    pub name: ObjectName,
    /// `(10, 2)` in `numeric(10, 2)`
    pub modifiers: Vec<Expr>,
    /// `YEAR TO MONTH` in `interval year to month`
    pub interval_fields: Option<IntervalFields>,
    /// One entry per dimension, with the declared size if there is one.
    pub array_dims: Vec<Option<i64>>,
    /// `SETOF t`, only meaningful as a function result
    pub setof: bool,
    /// `tbl.col%TYPE`, where `name` is the column
    pub column_type: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntervalFields {
    Year,
    Month,
    Day,
    Hour,
    Minute,
    Second,
    YearToMonth,
    DayToHour,
    DayToMinute,
    DayToSecond,
    HourToMinute,
    HourToSecond,
    MinuteToSecond,
}
