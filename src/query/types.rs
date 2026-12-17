//! The types of values in queries, as far as the schema files tell them.

use std::fmt;

use crate::ast::DataType;
use crate::schema::{Catalog, QualifiedName, TypeKind};

/// The type of a parameter or a result column.
#[derive(Debug, Clone, PartialEq)]
pub enum Type {
    /// A built-in type, by its name in `pg_catalog`: `int4`, `text`,
    /// `timestamptz` and so on.
    Builtin(String),
    /// An enum of the schema, with its labels.
    Enum {
        name: QualifiedName,
        labels: Vec<String>,
    },
    /// A composite type of the schema, or the row type of a table.
    Composite(QualifiedName),
    Array(Box<Type>),
    /// A type of an extension pgc knows, which the schema creates: `citext`,
    /// `ltree`, `hstore` and so on, by name.
    Extension(String),
    /// A type pgc only knows the name of, such as one from an extension it
    /// does not know.
    Other(String),
    /// Not known yet: a `NULL` or a quoted literal, whose type comes from
    /// where it is used.
    Unknown,
}

impl Type {
    pub fn builtin(name: &str) -> Type {
        Type::Builtin(name.to_string())
    }

    pub fn is_unknown(&self) -> bool {
        matches!(self, Type::Unknown)
    }

    /// The name of a built-in type, if it is one.
    pub fn builtin_name(&self) -> Option<&str> {
        match self {
            Type::Builtin(name) => Some(name),
            _ => None,
        }
    }

    pub fn element(&self) -> Option<&Type> {
        match self {
            Type::Array(element) => Some(element),
            _ => None,
        }
    }

    /// The rank of a numeric type in PostgreSQL's implicit promotions.
    pub(crate) fn numeric_rank(&self) -> Option<u8> {
        Some(match self.builtin_name()? {
            "int2" => 1,
            "int4" => 2,
            "int8" => 3,
            "numeric" => 4,
            "float4" => 5,
            "float8" => 6,
            _ => return None,
        })
    }

    pub(crate) fn is_text(&self) -> bool {
        matches!(self.builtin_name(), Some("text" | "varchar" | "bpchar" | "name" | "char"))
            || self.is_extension("citext")
    }

    /// Whether it is the extension type of this name.
    pub(crate) fn is_extension(&self, name: &str) -> bool {
        matches!(self, Type::Extension(found) if found == name)
    }

    pub(crate) fn is(&self, name: &str) -> bool {
        self.builtin_name() == Some(name)
    }
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Type::Builtin(name) => f.write_str(name),
            Type::Enum { name, .. } | Type::Composite(name) => write!(f, "{name}"),
            Type::Array(element) => write!(f, "{element}[]"),
            Type::Extension(name) | Type::Other(name) => f.write_str(name),
            Type::Unknown => f.write_str("unknown"),
        }
    }
}

/// The type a type name stands for, with unqualified names looked up in
/// `public`, then `pg_catalog`. Domains are their base types.
pub(crate) fn resolve(catalog: &Catalog, data_type: &DataType) -> Type {
    let base = resolve_name(catalog, &data_type.name.0.iter().map(|i| i.name.as_str()).collect::<Vec<_>>());
    if data_type.array_dims.is_empty() { base } else { Type::Array(Box::new(base)) }
}

fn resolve_name(catalog: &Catalog, parts: &[&str]) -> Type {
    let (schema, name) = match parts {
        [name] => {
            if let Some(found) = user_type(catalog, "public", name) {
                return found;
            }
            if crate::schema::is_builtin_type(name) {
                return Type::builtin(name);
            }
            if catalog.extension_type_schema(name).is_some() {
                return Type::Extension(name.to_string());
            }
            return Type::Other(name.to_string());
        }
        [schema, name] => (*schema, *name),
        _ => return Type::Other(parts.join(".")),
    };
    if schema == "pg_catalog" {
        return Type::builtin(canonical(name));
    }
    if let Some(found) = user_type(catalog, schema, name) {
        return found;
    }
    if catalog.extension_type_schema(name) == Some(schema) {
        return Type::Extension(name.to_string());
    }
    Type::Other(format!("{schema}.{name}"))
}

/// Spellings the parser keeps that have one canonical name.
fn canonical(name: &str) -> &str {
    match name {
        "integer" | "int" => "int4",
        "smallint" => "int2",
        "bigint" => "int8",
        "real" => "float4",
        "double precision" => "float8",
        "boolean" => "bool",
        "decimal" => "numeric",
        other => other,
    }
}

fn user_type(catalog: &Catalog, schema: &str, name: &str) -> Option<Type> {
    let found = catalog.schemas.get(schema)?;
    if let Some(user_type) = found.types.get(name) {
        let qualified = user_type.name.clone();
        return Some(match &user_type.kind {
            TypeKind::Enum(labels) => Type::Enum { name: qualified, labels: labels.clone() },
            TypeKind::Composite(_) => Type::Composite(qualified),
            TypeKind::Domain(domain) => resolve(catalog, &domain.data_type),
            _ => Type::Other(qualified.to_string()),
        });
    }
    // Tables and views are composite types too.
    if found.tables.contains_key(name) || found.views.contains_key(name) {
        return Some(Type::Composite(QualifiedName::new(schema, name)));
    }
    None
}
