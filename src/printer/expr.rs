//! Expressions and data types.

use super::*;
use crate::power;

/// Constructs that never need parentheses around them.
const PRIMARY: u8 = u8::MAX;

/// How tightly the outermost construct of an expression binds.
fn binding_power(expr: &Expr) -> u8 {
    match &expr.kind {
        ExprKind::Or(..) => power::OR,
        ExprKind::And(..) => power::AND,
        ExprKind::Not(_) => power::NOT,
        ExprKind::Is { .. } | ExprKind::IsDistinctFrom { .. } => power::IS,
        ExprKind::Between { .. }
        | ExprKind::InList { .. }
        | ExprKind::InSubquery { .. }
        | ExprKind::Like { .. } => power::PATTERN,
        ExprKind::Binary { op, .. } | ExprKind::Quantified { op, .. } => op.power(),
        ExprKind::Unary { op, .. } if op.is_sign() => power::SIGN,
        ExprKind::Unary { .. } => power::OTHER,
        ExprKind::AtTimeZone { .. } => power::AT,
        ExprKind::Collate { .. } => power::COLLATE,
        ExprKind::Cast { .. } => power::CAST,
        // `DEFAULT` is only valid on its own.
        _ => PRIMARY,
    }
}

/// An operand, in parentheses if it binds less tightly than `min`.
struct Operand<'a> {
    expr: &'a Expr,
    min: u8,
}

fn operand(expr: &Expr, min: u8) -> Operand<'_> {
    Operand { expr, min }
}

impl Display for Operand<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        if binding_power(self.expr) < self.min { write!(f, "({})", self.expr) } else { self.expr.fmt(f) }
    }
}

/// An expression where the grammar only allows a subset without parentheses:
/// column defaults and the lower bound of `BETWEEN`.
pub(super) struct Restricted<'a>(pub &'a Expr);

impl Display for Restricted<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        fn is_simple(expr: &Expr) -> bool {
            match &expr.kind {
                ExprKind::Cast { expr, .. } => is_simple(expr) || binding_power(expr) < power::CAST,
                ExprKind::Unary { op, expr } => op.is_sign() && binding_power(expr) == PRIMARY,
                ExprKind::Default => false,
                _ => binding_power(expr) == PRIMARY,
            }
        }
        if is_simple(self.0) { self.0.fmt(f) } else { write!(f, "({})", self.0) }
    }
}

struct Not(bool);

impl Display for Not {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        flag(f, self.0, "NOT ")
    }
}

impl Display for Expr {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        self.kind.fmt(f)
    }
}

impl Display for ExprKind {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            ExprKind::Literal(literal) => literal.fmt(f),
            ExprKind::Param(number) => write!(f, "${number}"),
            ExprKind::Column(name) => name.fmt(f),
            ExprKind::Wildcard(None) => f.write_str("*"),
            ExprKind::Wildcard(Some(name)) => write!(f, "{name}.*"),
            ExprKind::Indirection { base, path } => {
                let bare = match &base.kind {
                    // `(a).b` is a field of column `a`, `a.b` is a column of table `a`.
                    ExprKind::Column(_) => {
                        matches!(path.first(), Some(Indirection::Subscript(_) | Indirection::Slice { .. }))
                    }
                    ExprKind::Param(_) | ExprKind::Subquery(_) => true,
                    _ => false,
                };
                if bare {
                    base.fmt(f)?
                } else {
                    write!(f, "({base})")?
                }
                separated(f, path, "")
            }
            ExprKind::Default => f.write_str("DEFAULT"),

            ExprKind::Not(expr) => write!(f, "NOT {}", operand(expr, power::NOT)),
            ExprKind::And(left, right) => {
                write!(f, "{} AND {}", operand(left, power::AND), operand(right, power::AND + 1))
            }
            ExprKind::Or(left, right) => {
                write!(f, "{} OR {}", operand(left, power::OR), operand(right, power::OR + 1))
            }
            ExprKind::Unary { op, expr } => {
                // Two operators in a row could merge into one, or into a comment.
                let nested = matches!(expr.kind, ExprKind::Unary { .. });
                let min = if op.is_sign() { power::SIGN } else { power::OTHER + 1 };
                let expr = operand(expr, if nested { PRIMARY } else { min });
                if op.is_sign() { write!(f, "{op}{expr}") } else { write!(f, "{op} {expr}") }
            }
            ExprKind::Binary { left, op, right } => {
                let bp = op.power();
                // Comparisons do not chain.
                let left_min = if bp == power::COMPARISON { bp + 1 } else { bp };
                write!(f, "{} {op} {}", operand(left, left_min), operand(right, bp + 1))
            }
            ExprKind::Quantified { left, op, quantifier, right } => {
                let quantifier = match quantifier {
                    Quantifier::Any => "ANY",
                    Quantifier::All => "ALL",
                };
                write!(f, "{} {op} {quantifier} ", operand(left, op.power() + 1))?;
                match right {
                    QuantifiedOperand::Subquery(query) => write!(f, "({query})"),
                    QuantifiedOperand::Array(array) => write!(f, "({array})"),
                }
            }

            ExprKind::Is { expr, test, negated } => {
                write!(f, "{} IS {}{test}", operand(expr, power::IS + 1), Not(*negated))
            }
            ExprKind::IsDistinctFrom { left, right, negated } => {
                let (left, right) = (operand(left, power::IS + 1), operand(right, power::IS + 1));
                write!(f, "{left} IS {}DISTINCT FROM {right}", Not(*negated))
            }
            ExprKind::Between { expr, low, high, symmetric, negated } => {
                write!(f, "{} {}BETWEEN ", operand(expr, power::PATTERN + 1), Not(*negated))?;
                flag(f, *symmetric, "SYMMETRIC ")?;
                write!(f, "{} AND {}", Restricted(low), operand(high, power::PATTERN + 1))
            }
            ExprKind::InList { expr, list, negated } => {
                write!(f, "{} {}IN ({})", operand(expr, power::PATTERN + 1), Not(*negated), List(list))
            }
            ExprKind::InSubquery { expr, query, negated } => {
                write!(f, "{} {}IN ({query})", operand(expr, power::PATTERN + 1), Not(*negated))
            }
            ExprKind::Like { expr, kind, pattern, escape, negated } => {
                let kind = match kind {
                    LikeKind::Like => "LIKE",
                    LikeKind::ILike => "ILIKE",
                    LikeKind::SimilarTo => "SIMILAR TO",
                };
                let min = power::PATTERN + 1;
                write!(f, "{} {}{kind} {}", operand(expr, min), Not(*negated), operand(pattern, min))?;
                clause(f, " ESCAPE ", &escape.as_ref().map(|escape| operand(escape, min)))
            }

            ExprKind::Cast { expr, data_type } => {
                write!(f, "{}::{data_type}", operand(expr, power::CAST))
            }
            ExprKind::Collate { expr, collation } => {
                write!(f, "{} COLLATE {collation}", operand(expr, power::COLLATE))
            }
            ExprKind::AtTimeZone { expr, zone } => {
                operand(expr, power::AT).fmt(f)?;
                match zone {
                    Some(zone) => write!(f, " AT TIME ZONE {}", operand(zone, power::AT + 1)),
                    None => f.write_str(" AT LOCAL"),
                }
            }

            ExprKind::Case { operand, branches, otherwise } => {
                f.write_str("CASE")?;
                clause(f, " ", operand)?;
                for CaseBranch { when, then } in branches {
                    write!(f, " WHEN {when} THEN {then}")?;
                }
                clause(f, " ELSE ", otherwise)?;
                f.write_str(" END")
            }
            ExprKind::Function(call) => call.fmt(f),
            ExprKind::Coalesce(args) => write!(f, "COALESCE({})", List(args)),
            ExprKind::NullIf(left, right) => write!(f, "NULLIF({left}, {right})"),
            ExprKind::Greatest(args) => write!(f, "GREATEST({})", List(args)),
            ExprKind::Least(args) => write!(f, "LEAST({})", List(args)),
            ExprKind::Grouping(args) => write!(f, "GROUPING({})", List(args)),
            ExprKind::SqlValue { function, precision } => {
                function.fmt(f)?;
                precision.map_or(Ok(()), |precision| write!(f, "({precision})"))
            }

            ExprKind::Array(items) => write!(f, "ARRAY[{}]", List(items)),
            ExprKind::ArraySubquery(query) => write!(f, "ARRAY({query})"),
            ExprKind::Row { items, explicit } => {
                // Without ROW, fewer than two items would be something else.
                flag(f, *explicit || items.len() < 2, "ROW")?;
                write!(f, "({})", List(items))
            }
            ExprKind::Subquery(query) => write!(f, "({query})"),
            ExprKind::Exists(query) => write!(f, "EXISTS ({query})"),
        }
    }
}

impl Display for Literal {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Literal::Null => f.write_str("NULL"),
            Literal::Bool(true) => f.write_str("true"),
            Literal::Bool(false) => f.write_str("false"),
            Literal::Integer(value) => value.fmt(f),
            Literal::Number(text) => f.write_str(text),
            Literal::String(value) => Quoted(value).fmt(f),
            Literal::Bit(digits) => write!(f, "B'{digits}'"),
            Literal::Hex(digits) => write!(f, "X'{digits}'"),
        }
    }
}

impl Display for Indirection {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Indirection::Field(name) => write!(f, ".{name}"),
            Indirection::Wildcard => f.write_str(".*"),
            Indirection::Subscript(index) => write!(f, "[{index}]"),
            Indirection::Slice { lower, upper } => {
                f.write_str("[")?;
                clause(f, "", lower)?;
                f.write_str(":")?;
                clause(f, "", upper)?;
                f.write_str("]")
            }
        }
    }
}

impl Operator {
    fn power(&self) -> u8 {
        if self.schema.is_some() { power::OTHER } else { power::of_operator(&self.symbol) }
    }

    /// Prefix `+` and `-` bind tighter than other prefix operators.
    fn is_sign(&self) -> bool {
        self.schema.is_none() && matches!(&self.symbol[..], "+" | "-")
    }
}

impl Display for Operator {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match &self.schema {
            Some(schema) => write!(f, "OPERATOR({schema}.{})", self.symbol),
            None => f.write_str(&self.symbol),
        }
    }
}

impl Display for IsTest {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            IsTest::Null => "NULL",
            IsTest::True => "TRUE",
            IsTest::False => "FALSE",
            IsTest::Unknown => "UNKNOWN",
            IsTest::Document => "DOCUMENT",
            IsTest::Normalized(None) => "NORMALIZED",
            IsTest::Normalized(Some(NormalForm::Nfc)) => "NFC NORMALIZED",
            IsTest::Normalized(Some(NormalForm::Nfd)) => "NFD NORMALIZED",
            IsTest::Normalized(Some(NormalForm::Nfkc)) => "NFKC NORMALIZED",
            IsTest::Normalized(Some(NormalForm::Nfkd)) => "NFKD NORMALIZED",
            IsTest::Json { kind, unique_keys } => {
                let kind = match kind {
                    JsonKind::Value => "JSON",
                    JsonKind::Array => "JSON ARRAY",
                    JsonKind::Object => "JSON OBJECT",
                    JsonKind::Scalar => "JSON SCALAR",
                };
                return write!(f, "{kind}{}", if *unique_keys { " WITH UNIQUE KEYS" } else { "" });
            }
        })
    }
}

impl Display for SqlValueFunction {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            SqlValueFunction::CurrentDate => "CURRENT_DATE",
            SqlValueFunction::CurrentTime => "CURRENT_TIME",
            SqlValueFunction::CurrentTimestamp => "CURRENT_TIMESTAMP",
            SqlValueFunction::LocalTime => "LOCALTIME",
            SqlValueFunction::LocalTimestamp => "LOCALTIMESTAMP",
            SqlValueFunction::CurrentRole => "CURRENT_ROLE",
            SqlValueFunction::CurrentUser => "CURRENT_USER",
            SqlValueFunction::SessionUser => "SESSION_USER",
            SqlValueFunction::SystemUser => "SYSTEM_USER",
            SqlValueFunction::User => "USER",
            SqlValueFunction::CurrentCatalog => "CURRENT_CATALOG",
            SqlValueFunction::CurrentSchema => "CURRENT_SCHEMA",
        })
    }
}

impl Display for FunctionCall {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match &self.name.0[..] {
            // Keywords that are called like functions. Some of these do not
            // exist as functions, so quoting them would not work.
            [name]
                if matches!(
                    &name.name[..],
                    "json_array" | "json_object" | "json_scalar" | "merge_action" | "overlay" | "substring"
                ) =>
            {
                f.write_str(&name.name)?;
            }
            _ => FunctionName(&self.name).fmt(f)?,
        }
        f.write_str("(")?;
        flag(f, self.star, "*")?;
        flag(f, self.distinct, "DISTINCT ")?;
        List(&self.args).fmt(f)?;
        list_clause(f, " ORDER BY ", &self.order_by)?;
        f.write_str(")")?;
        if !self.within_group.is_empty() {
            write!(f, " WITHIN GROUP (ORDER BY {})", List(&self.within_group))?;
        }
        if let Some(filter) = &self.filter {
            write!(f, " FILTER (WHERE {filter})")?;
        }
        match &self.over {
            Some(Over::Named(name)) => write!(f, " OVER {name}"),
            Some(Over::Spec(spec)) => write!(f, " OVER {spec}"),
            None => Ok(()),
        }
    }
}

impl Display for FunctionArg {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        flag(f, self.variadic, "VARIADIC ")?;
        if let Some(name) = &self.name {
            write!(f, "{name} => ")?;
        }
        self.value.fmt(f)
    }
}

impl Display for DataType {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        flag(f, self.setof, "SETOF ")?;
        if !self.fmt_sql_name(f)? {
            self.name.fmt(f)?;
            paren_clause(f, "", &self.modifiers)?;
        }
        flag(f, self.column_type, "%TYPE")?;
        for size in &self.array_dims {
            match size {
                Some(size) => write!(f, "[{size}]")?,
                None => f.write_str("[]")?,
            }
        }
        Ok(())
    }
}

impl DataType {
    /// Writes the SQL spelling of a built-in type and its modifiers, such as
    /// `timestamp(3) with time zone`. Returns false if there is none.
    fn fmt_sql_name(&self, f: &mut Formatter<'_>) -> Result<bool, fmt::Error> {
        let [schema, name] = &self.name.0[..] else { return Ok(false) };
        if *schema != "pg_catalog" || self.column_type {
            return Ok(false);
        }
        let modifiers = &self.modifiers[..];
        let length = match modifiers {
            [Expr { kind: ExprKind::Literal(Literal::Integer(length)), .. }] => Some(*length),
            _ => None,
        };
        let plain = modifiers.is_empty();
        let (prefix, suffix) = match &name.name[..] {
            "bool" if plain => ("boolean", ""),
            "int2" if plain => ("smallint", ""),
            "int4" if plain => ("integer", ""),
            "int8" if plain => ("bigint", ""),
            "float4" if plain => ("real", ""),
            "float8" if plain => ("double precision", ""),
            "json" if plain => ("json", ""),
            "numeric" => ("numeric", ""),
            "varbit" => ("bit varying", ""),
            "varchar" if plain || length.is_some() => ("varchar", ""),
            // Without a length, the SQL spelling would mean a length of 1.
            "bpchar" if length.is_some() => ("char", ""),
            "bit" if !plain => ("bit", ""),
            "time" if plain || length.is_some() => ("time", ""),
            "timetz" if plain || length.is_some() => ("time", " with time zone"),
            "timestamp" if plain || length.is_some() => ("timestamp", ""),
            "timestamptz" if plain || length.is_some() => ("timestamp", " with time zone"),
            "interval" if plain || length.is_some() => ("interval", ""),
            _ => return Ok(false),
        };
        f.write_str(prefix)?;
        clause(f, " ", &self.interval_fields)?;
        paren_clause(f, "", modifiers)?;
        f.write_str(suffix)?;
        Ok(true)
    }
}

impl Display for IntervalFields {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            IntervalFields::Year => "year",
            IntervalFields::Month => "month",
            IntervalFields::Day => "day",
            IntervalFields::Hour => "hour",
            IntervalFields::Minute => "minute",
            IntervalFields::Second => "second",
            IntervalFields::YearToMonth => "year to month",
            IntervalFields::DayToHour => "day to hour",
            IntervalFields::DayToMinute => "day to minute",
            IntervalFields::DayToSecond => "day to second",
            IntervalFields::HourToMinute => "hour to minute",
            IntervalFields::HourToSecond => "hour to second",
            IntervalFields::MinuteToSecond => "minute to second",
        })
    }
}
