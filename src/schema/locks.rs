//! What a migration's statements lock on tables that already exist, and the
//! lighter way to write them, for `pgc schema gen` to note in the file.
//!
//! A statement on a table that the migration creates, or on an empty one,
//! takes its locks for no time. On a large table, some take locks that block
//! writes, or reads too, for as long as they read or rewrite every row. pgc
//! does not know how large a table is, so it says what happens, and lets the
//! person who knows decide.

use super::*;
use crate::ast::{
    AlterColumnAction, AlterTableAction, ColumnConstraintKind, Expr, ObjectKind, Statement, StatementKind,
    TableConstraintKind,
};

/// A note for each statement that locks a table of `before` for longer than
/// a moment: its index in `statements`, and what to know.
pub fn lock_notes(before: &Catalog, statements: &[Statement]) -> Vec<(usize, String)> {
    let mut notes = Vec::new();
    for (index, statement) in statements.iter().enumerate() {
        if let Some(note) = note(before, &statement.kind) {
            notes.push((index, note));
        }
    }
    notes
}

/// The table of `before` that `name` names, as generated SQL writes it.
fn existing<'a>(before: &'a Catalog, name: &ObjectName) -> Option<&'a Table> {
    before.table(name.schema().unwrap_or("public"), name.name())
}

fn note(before: &Catalog, kind: &StatementKind) -> Option<String> {
    match kind {
        StatementKind::CreateIndex(index) if !index.concurrently => {
            let table = existing(before, &index.table)?;
            Some(if table.partition_by.is_some() {
                format!(
                    "blocks writes to {0} and its partitions until the index is built. On large tables, \
                     create it `on only` {0}, build it on each partition with `create index concurrently if not exists` \
                     in migrations of their own, and attach those with `alter index ... attach partition`.",
                    table.name
                )
            } else {
                format!(
                    "blocks writes to {} until the index is built. On a large table, build it with \
                     `create index concurrently if not exists`, in a migration of its own, which does not \
                     (`if not exists`, so that it can run again if it fails).",
                    table.name
                )
            })
        }
        StatementKind::AlterTable(alter) if alter.kind == ObjectKind::Table => {
            let table = existing(before, &alter.name)?;
            let notes: Vec<String> =
                alter.actions.iter().filter_map(|action| action_note(table, action)).collect();
            (!notes.is_empty()).then(|| notes.join(" "))
        }
        _ => None,
    }
}

fn action_note(table: &Table, action: &AlterTableAction) -> Option<String> {
    let name = &table.name;
    match action {
        AlterTableAction::AddConstraint(constraint) if !constraint.attributes.not_valid => {
            let validate = |what: &str| {
                format!(
                    "On a large table, add it `not valid` here, and validate it in a later migration with \
                     `alter table {name} validate constraint {}`, which {what}.",
                    constraint.name.as_ref().map_or("...", |n| n.name.as_str())
                )
            };
            match &constraint.kind {
                TableConstraintKind::ForeignKey { target, .. } => Some(format!(
                    "reads every row of {name} while writes to it and to {} are blocked. {}",
                    target.table,
                    validate("blocks neither")
                )),
                TableConstraintKind::Check(_) => Some(format!(
                    "reads every row of {name} while writes to it are blocked. {}",
                    validate("does not block writes")
                )),
                TableConstraintKind::NotNull(column) => Some(not_null(name, &column.name)),
                TableConstraintKind::Unique { .. } | TableConstraintKind::PrimaryKey { .. } => Some(format!(
                    "builds an index while writes to {name} are blocked. On a large table, build a unique \
                     index first, with `create unique index concurrently if not exists` in a migration of its own, then \
                     add the constraint `using index`."
                )),
                TableConstraintKind::Exclude { .. } => {
                    Some(format!("builds an index while reads and writes of {name} are blocked."))
                }
            }
        }
        AlterTableAction::AlterColumn { name: column, action } => match action {
            AlterColumnAction::SetNotNull => Some(not_null(name, &column.name)),
            AlterColumnAction::SetType { data_type, .. } => {
                let old = table.column(&column.name)?;
                rewrites(&old.data_type, data_type).then(|| {
                    format!(
                        "rewrites {name} and its indexes while reads and writes are blocked. On a large \
                         table, add a column of the new type instead, fill it in batches, and switch to it."
                    )
                })
            }
            AlterColumnAction::AddIdentity { .. } => Some(fills(name)),
            _ => None,
        },
        AlterTableAction::AddColumn { column, .. } => {
            let fills_rows = column.constraints.iter().any(|c| match &c.kind {
                ColumnConstraintKind::Default(expr) => volatile(expr),
                ColumnConstraintKind::Identity { .. } => true,
                ColumnConstraintKind::Generated { storage, .. } => *storage == ast::GeneratedStorage::Stored,
                _ => false,
            });
            fills_rows.then(|| fills(name))
        }
        _ => None,
    }
}

fn not_null(table: &QualifiedName, column: &str) -> String {
    format!(
        "fails if {column} is null in any row: fill those first. Reads every row of {table} while reads and \
         writes are blocked. On a large table, first add \
         `check ({column} is not null) not valid` and validate it, in earlier migrations: `set not null` \
         then uses the check instead of reading the table."
    )
}

fn fills(table: &QualifiedName) -> String {
    format!(
        "rewrites {table} to fill the new column, while reads and writes are blocked. On a large table, \
         add the column without a value for existing rows, and fill them in batches."
    )
}

/// Whether changing a column's type rewrites the table: it does unless the
/// values stay as they are, as from varchar to text or to a longer varchar.
fn rewrites(old: &DataType, new: &DataType) -> bool {
    if old == new {
        return false;
    }
    let text = |t: &DataType| {
        t.array_dims.is_empty()
            && matches!(t.name.name(), "text" | "varchar")
            && matches!(t.name.schema(), None | Some("pg_catalog"))
    };
    let limit = |t: &DataType| t.modifiers.first().and_then(|m| m.to_string().parse::<i64>().ok());
    if text(old) && text(new) {
        return match (limit(old), limit(new)) {
            (_, None) => false,
            (Some(old), Some(new)) => new < old,
            (None, Some(_)) => true,
        };
    }
    true
}

/// Whether a default gives each row its own value, so that adding a column
/// with it fills every row: PostgreSQL adds other defaults without a rewrite.
fn volatile(expr: &Expr) -> bool {
    let sql = expr.to_string().to_lowercase();
    [
        "random(",
        "gen_random_uuid(",
        "uuid_generate_v",
        "uuidv4(",
        "uuidv7(",
        "clock_timestamp(",
        "timeofday(",
        "nextval(",
    ]
    .iter()
    .any(|f| sql.contains(f))
}
