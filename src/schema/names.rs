//! Names: identifiers in the syntax tree, and the names PostgreSQL makes up
//! for objects created without one.

use crate::ast::{Ident, ObjectName, Span};

use super::QualifiedName;

/// PostgreSQL's limit on name length, in bytes.
pub(super) const MAX_NAME_BYTES: usize = 63;

pub(super) fn ident(name: &str) -> Ident {
    Ident { name: name.into(), span: Span::default() }
}

pub(super) fn object_name(name: &QualifiedName) -> ObjectName {
    ObjectName(vec![ident(&name.schema), ident(&name.name)])
}

/// Cuts a name to the length PostgreSQL keeps, as it does with a notice.
pub(super) fn truncate(name: &str) -> String {
    name[..floor_char_boundary(name, MAX_NAME_BYTES)].into()
}

fn floor_char_boundary(text: &str, index: usize) -> usize {
    (0..=index.min(text.len())).rev().find(|i| text.is_char_boundary(*i)).unwrap_or(0)
}

/// `name1_name2_label`, shortening the names so that the result fits, as
/// PostgreSQL's `makeObjectName` does.
pub(super) fn make_object_name(name1: &str, name2: Option<&str>, label: &str) -> String {
    let mut overhead = label.len() + 1;
    let mut name2_len = 0;
    if let Some(name2) = name2 {
        name2_len = name2.len();
        overhead += 1;
    }
    let available = MAX_NAME_BYTES - overhead;
    let mut name1_len = name1.len();
    while name1_len + name2_len > available {
        if name1_len > name2_len {
            name1_len -= 1;
        } else {
            name2_len -= 1;
        }
    }
    let mut name = name1[..floor_char_boundary(name1, name1_len)].to_string();
    if let Some(name2) = name2 {
        name.push('_');
        name.push_str(&name2[..floor_char_boundary(name2, name2_len)]);
    }
    name.push('_');
    name.push_str(label);
    name
}

/// The first of `name1_name2_label`, `name1_name2_label1`, ... that is not
/// taken, as PostgreSQL's `ChooseRelationName` and `ChooseConstraintName` do.
pub(super) fn choose_name(
    name1: &str,
    name2: Option<&str>,
    label: &str,
    taken: impl Fn(&str) -> bool,
) -> String {
    for attempt in 0.. {
        let label = if attempt == 0 { label.to_string() } else { format!("{label}{attempt}") };
        let name = make_object_name(name1, name2, &label);
        if !taken(&name) {
            return name;
        }
    }
    unreachable!("the loop only ends by returning")
}

/// Joins column names for use in an object name, as PostgreSQL's
/// `ChooseIndexNameAddition` does: stops once the result is long enough.
pub(super) fn join_columns<'a>(columns: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let mut joined = String::new();
    for column in columns {
        if !joined.is_empty() {
            joined.push('_');
        }
        joined.push_str(column);
        if joined.len() >= MAX_NAME_BYTES {
            break;
        }
    }
    (!joined.is_empty()).then_some(joined)
}

/// The name PostgreSQL gives the `NOT NULL` constraint of a column, unless
/// that name is taken.
pub(super) fn default_not_null_name(table: &str, column: &str) -> String {
    make_object_name(table, Some(column), "not_null")
}
