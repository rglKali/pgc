//! What changing a column's type does to the values in it: whether
//! PostgreSQL converts them by itself, and what the conversion may lose.
//!
//! The automatic casts are PostgreSQL 18's (`pg_cast` with `castcontext` `a`
//! or `i`), between the built-in types most columns use.

use crate::ast::DataType;

/// What a type change means for the values in the column.
#[derive(Debug, PartialEq)]
pub(super) enum TypeChange {
    /// PostgreSQL converts the values by itself, and nothing is lost.
    Safe,
    /// PostgreSQL converts the values by itself, but this happens to them.
    Converts(String),
    /// PostgreSQL does not convert the values by itself: the ALTER needs a
    /// USING clause.
    NeedsUsing,
    /// pgc does not know: types it does not model, such as enums, domains,
    /// arrays or types from extensions.
    Unknown,
}

/// The automatic casts (assignment or implicit) between the types in
/// `KNOWN`, from `pg_cast`. Casts to text types are left out: PostgreSQL
/// converts any type to text by itself.
const CASTS: &[(&str, &str)] = &[
    ("cidr", "inet"),
    ("date", "timestamp"),
    ("date", "timestamptz"),
    ("float4", "float8"),
    ("float4", "int2"),
    ("float4", "int4"),
    ("float4", "int8"),
    ("float4", "numeric"),
    ("float8", "float4"),
    ("float8", "int2"),
    ("float8", "int4"),
    ("float8", "int8"),
    ("float8", "numeric"),
    ("inet", "cidr"),
    ("int2", "float4"),
    ("int2", "float8"),
    ("int2", "int4"),
    ("int2", "int8"),
    ("int2", "numeric"),
    ("int4", "float4"),
    ("int4", "float8"),
    ("int4", "int2"),
    ("int4", "int8"),
    ("int4", "money"),
    ("int4", "numeric"),
    ("int8", "float4"),
    ("int8", "float8"),
    ("int8", "int2"),
    ("int8", "int4"),
    ("int8", "money"),
    ("int8", "numeric"),
    ("interval", "time"),
    ("json", "jsonb"),
    ("jsonb", "json"),
    ("money", "numeric"),
    ("numeric", "float4"),
    ("numeric", "float8"),
    ("numeric", "int2"),
    ("numeric", "int4"),
    ("numeric", "int8"),
    ("numeric", "money"),
    ("time", "interval"),
    ("time", "timetz"),
    ("timestamp", "date"),
    ("timestamp", "time"),
    ("timestamp", "timestamptz"),
    ("timestamptz", "date"),
    ("timestamptz", "time"),
    ("timestamptz", "timestamp"),
    ("timestamptz", "timetz"),
    ("timetz", "time"),
];

/// The types the table above covers.
const KNOWN: &[&str] = &[
    "bool",
    "bpchar",
    "bytea",
    "cidr",
    "date",
    "float4",
    "float8",
    "inet",
    "int2",
    "int4",
    "int8",
    "interval",
    "json",
    "jsonb",
    "money",
    "numeric",
    "text",
    "time",
    "timestamp",
    "timestamptz",
    "timetz",
    "uuid",
    "varchar",
];

const TIME_ZONE: &str = "the values are read as times in the session's TimeZone setting; if they are UTC, \
                         put `set local timezone = 'UTC';` before it in the migration";

/// What changing a column from `old` to `new` does to its values.
pub(super) fn type_change(old: &DataType, new: &DataType) -> TypeChange {
    if old == new {
        return TypeChange::Safe;
    }
    let converts = |note: &str| TypeChange::Converts(note.to_string());
    let text = |name: &str| matches!(name, "text" | "varchar" | "bpchar");

    // To text: PostgreSQL converts any type, and only a length limit can fail.
    if let Some((to, to_mods)) = builtin(new)
        && text(to)
    {
        let from = builtin(old);
        let limit = to_mods.first().copied();
        let fits = match (&from, limit) {
            (_, None) => true,
            (Some((from, from_mods)), Some(n)) => text(from) && from_mods.first().is_some_and(|m| *m <= n),
            (None, Some(_)) => false,
        };
        let padded = from.as_ref().is_some_and(|(from, _)| *from == "bpchar") && to != "bpchar";
        return match (padded, fits) {
            (false, true) => TypeChange::Safe,
            (false, false) => TypeChange::Converts(format!(
                "fails if a value is longer than {} characters",
                limit.unwrap_or(0)
            )),
            (true, true) => converts("drops the trailing spaces that char(n) pads values with"),
            (true, false) => TypeChange::Converts(format!(
                "drops the trailing spaces that char(n) pads values with, and fails if a value is longer than \
                 {} characters",
                limit.unwrap_or(0)
            )),
        };
    }

    let (Some((from, from_mods)), Some((to, to_mods))) = (builtin(old), builtin(new)) else {
        return TypeChange::Unknown;
    };
    if old.interval_fields != new.interval_fields {
        return TypeChange::Unknown;
    }
    let int_digits = |name: &str| match name {
        "int2" => 5,
        "int4" => 10,
        _ => 19,
    };
    let rank = |name: &str| ["int2", "int4", "int8"].iter().position(|n| *n == name);
    let (from_mods, to_mods) = (&from_mods[..], &to_mods[..]);

    match (from, to) {
        // The same type, with other modifiers.
        _ if from == to => match from {
            "numeric" => numeric(from_mods, to_mods, None),
            "timestamp" | "timestamptz" | "time" | "timetz" | "interval" => match (from_mods, to_mods) {
                (_, []) => TypeChange::Safe,
                ([p], [q]) if q >= p => TypeChange::Safe,
                (_, [q, ..]) => TypeChange::Converts(format!("rounds the values to {q} fractional digits")),
            },
            _ => TypeChange::Unknown,
        },
        _ if rank(from).is_some() && rank(to).is_some() => {
            if rank(to) > rank(from) {
                TypeChange::Safe
            } else {
                TypeChange::Converts(format!("fails if a value is out of range for {}", display(new)))
            }
        }
        (_, "numeric") if rank(from).is_some() => numeric(&[], to_mods, Some(int_digits(from))),
        ("int2", "float4" | "float8") | ("int4", "float8") => TypeChange::Safe,
        ("int4" | "int8", "float4") => converts("loses precision for values beyond 2^24"),
        ("int8", "float8") => converts("loses precision for values beyond 2^53"),
        ("float4", "float8") => {
            converts("the values keep float4's rounding: 0.1 becomes 0.10000000149011612")
        }
        ("float8", "float4") | ("numeric", "float4" | "float8") => converts("may lose precision"),
        ("float4" | "float8" | "numeric", _) if rank(to).is_some() => {
            converts("rounds the values to whole numbers, and fails if one is out of range")
        }
        ("float4" | "float8", "numeric") => numeric(&[], to_mods, None),
        ("date", "timestamp") | ("time", "interval") | ("cidr", "inet") | ("jsonb", "json") => {
            TypeChange::Safe
        }
        ("timestamp", "timestamptz") | ("date", "timestamptz") => converts(TIME_ZONE),
        ("timestamptz", "timestamp") => converts(
            "keeps the times as they read in the session's TimeZone setting, and drops the time zone; \
             put `set local timezone = 'UTC';` before it in the migration to keep them in UTC",
        ),
        ("timestamp" | "timestamptz", "date") => converts("drops the time of day"),
        ("timestamp" | "timestamptz", "time" | "timetz") => converts("keeps only the time of day"),
        ("json", "jsonb") => {
            converts("jsonb keeps only the last of duplicate keys, and drops key order and spaces")
        }
        ("inet", "cidr") => converts("drops the host bits: 10.0.0.1/8 becomes 10.0.0.0/8"),
        _ if CASTS.contains(&(from, to)) => TypeChange::Unknown,
        _ if KNOWN.contains(&from) && KNOWN.contains(&to) => TypeChange::NeedsUsing,
        _ => TypeChange::Unknown,
    }
}

/// To `numeric(p, s)`: values round to `s` decimal places, and fail with
/// more than `p - s` digits before the point. `digits` is how many an
/// integer type has.
fn numeric(from: &[i64], to: &[i64], digits: Option<i64>) -> TypeChange {
    let Some(&precision) = to.first() else { return TypeChange::Safe };
    let scale = to.get(1).copied().unwrap_or(0);
    let (from_whole, from_scale) = match (digits, from) {
        (Some(digits), _) => (Some(digits), Some(0)),
        (None, [p]) => (Some(*p), Some(0)),
        (None, [p, s]) => (Some(p - s), Some(*s)),
        _ => (None, None),
    };
    let rounds = from_scale.is_none_or(|s| s > scale);
    let overflows = from_whole.is_none_or(|w| w > precision - scale);
    match (rounds, overflows) {
        (false, false) => TypeChange::Safe,
        (true, false) => TypeChange::Converts(format!("rounds the values to {scale} decimal places")),
        (false, true) => TypeChange::Converts(format!(
            "fails if a value has more than {} digits before the decimal point",
            precision - scale
        )),
        (true, true) => TypeChange::Converts(format!(
            "rounds the values to {scale} decimal places, and fails if one has more than {} digits before \
             the decimal point",
            precision - scale
        )),
    }
}

/// A built-in type's name in `pg_catalog`, and its modifiers as numbers.
/// None for arrays, other types, and modifiers that are not numbers.
fn builtin(data_type: &DataType) -> Option<(&str, Vec<i64>)> {
    if !data_type.array_dims.is_empty() || data_type.setof || data_type.column_type {
        return None;
    }
    let name = match &data_type.name.0[..] {
        [schema, name] if schema.name == "pg_catalog" => name.name.as_str(),
        [name] => name.name.as_str(),
        _ => return None,
    };
    let modifiers = data_type.modifiers.iter().map(|m| m.to_string().parse().ok()).collect::<Option<_>>()?;
    KNOWN.contains(&name).then_some((name, modifiers))
}

fn display(data_type: &DataType) -> String {
    super::render::display_type(data_type).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(from: &str, to: &str) -> TypeChange {
        let data_type = |name: &str| {
            let sql = format!("CREATE TABLE t (c {name})");
            let statement = crate::parse(&sql).unwrap().remove(0);
            let crate::ast::StatementKind::CreateTable(table) = statement.kind else { unreachable!() };
            let crate::ast::TableElement::Column(column) = &table.elements[0] else { unreachable!() };
            column.data_type.clone().unwrap()
        };
        type_change(&data_type(from), &data_type(to))
    }

    fn note(from: &str, to: &str) -> String {
        match change(from, to) {
            TypeChange::Converts(note) => note,
            other => panic!("{from} to {to}: {other:?}"),
        }
    }

    #[test]
    fn widening_is_safe() {
        for (from, to) in [
            ("smallint", "integer"),
            ("integer", "bigint"),
            ("integer", "numeric"),
            ("integer", "numeric(12)"),
            ("varchar(10)", "varchar(20)"),
            ("varchar(10)", "text"),
            ("text", "varchar"),
            ("numeric(10, 2)", "numeric(12, 2)"),
            ("numeric(10, 2)", "numeric"),
            ("timestamp(3)", "timestamp"),
            ("date", "timestamp"),
            ("cidr", "inet"),
            ("jsonb", "json"),
            ("integer", "text"),
            ("uuid", "text"),
        ] {
            assert_eq!(change(from, to), TypeChange::Safe, "{from} to {to}");
        }
    }

    #[test]
    fn conversions_that_change_values_say_how() {
        assert!(note("timestamp", "timestamptz").contains("TimeZone"));
        assert!(note("timestamptz", "timestamp").contains("TimeZone"));
        assert_eq!(note("bigint", "integer"), "fails if a value is out of range for integer");
        assert_eq!(note("text", "varchar(5)"), "fails if a value is longer than 5 characters");
        assert_eq!(note("varchar(10)", "varchar(5)"), "fails if a value is longer than 5 characters");
        assert_eq!(
            note("numeric", "numeric(5, 2)").split(',').next().unwrap(),
            "rounds the values to 2 decimal places"
        );
        assert_eq!(note("numeric(10, 2)", "numeric(10, 1)"), "rounds the values to 1 decimal places");
        assert_eq!(
            note("bigint", "numeric(5)"),
            "fails if a value has more than 5 digits before the decimal point"
        );
        assert!(note("char(5)", "text").contains("trailing spaces"));
        assert!(note("json", "jsonb").contains("duplicate keys"));
        assert!(note("float4", "float8").contains("0.1"));
        assert!(note("inet", "cidr").contains("host bits"));
        assert_eq!(note("timestamptz", "date"), "drops the time of day");
    }

    #[test]
    fn missing_casts_need_using() {
        for (from, to) in [("text", "integer"), ("text", "jsonb"), ("integer", "boolean"), ("uuid", "bytea")]
        {
            assert_eq!(change(from, to), TypeChange::NeedsUsing, "{from} to {to}");
        }
        assert_eq!(change("mood", "text"), TypeChange::Safe, "anything converts to text");
        assert_eq!(change("text", "mood"), TypeChange::Unknown);
        assert_eq!(change("integer[]", "bigint[]"), TypeChange::Unknown);
    }
}
