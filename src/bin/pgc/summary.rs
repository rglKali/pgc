//! A short listing of what a catalog contains.

use std::fmt::Write;

use pgc::ast::{ConstraintKey, TableConstraintKind};
use pgc::schema::{Catalog, Table, TypeKind};

pub fn summary(catalog: &Catalog) -> String {
    let mut out = String::new();
    for extension in catalog.extensions.values() {
        let version = extension.version.as_deref().map(|v| format!(" {v}")).unwrap_or_default();
        writeln!(out, "extension {}{version}", extension.name).unwrap();
    }
    let mut totals = Totals::default();
    for schema in catalog.schemas.values() {
        let mut rows: Vec<(&str, String, String)> = Vec::new();
        for user_type in schema.types.values() {
            let (kind, detail) = match &user_type.kind {
                TypeKind::Enum(labels) => ("enum", labels.join(", ")),
                TypeKind::Composite(attributes) => ("type", count(attributes.len(), "attribute")),
                TypeKind::Range(_) => ("range", String::new()),
                TypeKind::Base(_) => ("type", "base type".into()),
                TypeKind::Shell => ("type", "shell".into()),
                TypeKind::Domain(domain) => {
                    ("domain", domain.data_type.to_string().replace("pg_catalog.", ""))
                }
            };
            rows.push((kind, user_type.name.name.clone(), detail));
            totals.types += 1;
        }
        for table in schema.tables.values() {
            rows.push(("table", table.name.name.clone(), table_detail(catalog, table)));
            totals.tables += 1;
        }
        for view in schema.views.values() {
            let kind = if view.materialized { "matview" } else { "view" };
            rows.push((kind, view.name.name.clone(), String::new()));
            totals.views += 1;
        }
        for sequence in schema.sequences.values() {
            let detail = match &sequence.owned_by {
                Some((table, column)) => format!("owned by {}.{column}", table.name),
                None => String::new(),
            };
            rows.push(("sequence", sequence.name.name.clone(), detail));
        }
        for function in schema.functions.values() {
            let kind = if function.definition.procedure { "procedure" } else { "function" };
            rows.push((kind, function.signature.clone(), String::new()));
            totals.functions += 1;
        }
        if rows.is_empty() && schema.name == "public" {
            continue;
        }
        writeln!(out, "schema {}", schema.name).unwrap();
        // Long names push their details right rather than everyone's.
        let width = rows.iter().map(|(_, name, _)| name.chars().count()).max().unwrap_or(0).min(28);
        for (kind, name, detail) in rows {
            let line = format!("  {kind:<9} {name:<width$}  {detail}");
            writeln!(out, "{}", line.trim_end()).unwrap();
        }
    }
    let Totals { tables, views, types, functions } = totals;
    writeln!(
        out,
        "\n{}, {}, {}, {}",
        count(tables, "table"),
        count(views, "view"),
        count(types, "type"),
        count(functions, "function")
    )
    .unwrap();
    out
}

#[derive(Default)]
struct Totals {
    tables: usize,
    views: usize,
    types: usize,
    functions: usize,
}

fn count(n: usize, what: &str) -> String {
    let plural = match what {
        "index" => "indexes".to_string(),
        "policy" => "policies".to_string(),
        _ => format!("{what}s"),
    };
    format!("{n} {}", if n == 1 { what } else { &plural })
}

fn table_detail(catalog: &Catalog, table: &Table) -> String {
    let mut parts = vec![count(table.columns.len(), "column")];
    if let Some(pk) = table.primary_key()
        && let TableConstraintKind::PrimaryKey { key: ConstraintKey::Columns { columns, .. }, .. } = &pk.kind
    {
        let columns: Vec<String> = columns.iter().map(|c| c.to_string()).collect();
        parts.push(format!("pk ({})", columns.join(", ")));
    }
    let mut kinds = [("unique key", 0), ("check", 0), ("foreign key", 0), ("exclusion constraint", 0)];
    for constraint in &table.constraints {
        let index = match constraint.kind {
            TableConstraintKind::Unique { .. } => 0,
            TableConstraintKind::Check(_) => 1,
            TableConstraintKind::ForeignKey { .. } => 2,
            TableConstraintKind::Exclude { .. } => 3,
            _ => continue,
        };
        kinds[index].1 += 1;
    }
    parts.extend(kinds.iter().filter(|(_, n)| *n > 0).map(|(what, n)| count(*n, what)));
    let indexes = catalog
        .schemas
        .get(&table.name.schema)
        .map_or(0, |schema| schema.indexes.values().filter(|index| index.table == table.name).count());
    if indexes > 0 {
        parts.push(count(indexes, "index"));
    }
    if !table.triggers.is_empty() {
        parts.push(count(table.triggers.len(), "trigger"));
    }
    if !table.policies.is_empty() {
        parts.push(count(table.policies.len(), "policy"));
    }
    if let Some((parent, _)) = &table.partition_of {
        parts.push(format!("partition of {parent}"));
    }
    if table.partition_by.is_some() {
        parts.push("partitioned".into());
    }
    parts.join(", ")
}
