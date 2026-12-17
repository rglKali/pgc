//! Privileges: what roles other than an object's owner may do with it, as
//! `GRANT` and `REVOKE` give and take them.
//!
//! Each object keeps its own list, so that it goes with the object when it
//! is renamed or dropped, as in PostgreSQL. A list holds what differs from
//! nothing: the owner's own privileges are left out, as pgc does not know
//! which role owns the objects. PostgreSQL's defaults for `PUBLIC`, such as
//! `EXECUTE` on functions, are in the list from the start, so that revoking
//! them is a change like any other.

use std::collections::BTreeMap;

use super::names::object_name;
use super::render::routine_ref;
use super::*;
use crate::ast::{self, GrantTarget, Ident, ObjectKind, ObjectRef, Privileges, Role, StatementKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Privilege {
    Select,
    Insert,
    Update,
    Delete,
    Truncate,
    References,
    Trigger,
    Maintain,
    Usage,
    Create,
    Execute,
}

impl Privilege {
    pub fn parse(name: &str) -> Option<Privilege> {
        Some(match name.to_ascii_lowercase().as_str() {
            "select" => Privilege::Select,
            "insert" => Privilege::Insert,
            "update" => Privilege::Update,
            "delete" => Privilege::Delete,
            "truncate" => Privilege::Truncate,
            "references" => Privilege::References,
            "trigger" => Privilege::Trigger,
            "maintain" => Privilege::Maintain,
            "usage" => Privilege::Usage,
            "create" => Privilege::Create,
            "execute" => Privilege::Execute,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Privilege::Select => "select",
            Privilege::Insert => "insert",
            Privilege::Update => "update",
            Privilege::Delete => "delete",
            Privilege::Truncate => "truncate",
            Privilege::References => "references",
            Privilege::Trigger => "trigger",
            Privilege::Maintain => "maintain",
            Privilege::Usage => "usage",
            Privilege::Create => "create",
            Privilege::Execute => "execute",
        }
    }
}

/// For each role, what it may do, and whether it may grant that to others:
/// `WITH GRANT OPTION`. `PUBLIC`, every role, is the key `public`, a name no
/// role can have.
pub type Acl = BTreeMap<String, BTreeMap<Privilege, bool>>;

/// The key of `PUBLIC` in an [`Acl`].
pub const PUBLIC: &str = "public";

/// The kinds of object that have privileges, each with its own set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AclKind {
    /// Tables, views, materialized views and foreign tables.
    Table,
    Column,
    Sequence,
    Function,
    Schema,
    /// Types and domains.
    Type,
}

impl AclKind {
    /// What `ALL PRIVILEGES` means for this kind.
    pub fn all(self) -> &'static [Privilege] {
        use Privilege::*;
        match self {
            AclKind::Table => &[Select, Insert, Update, Delete, Truncate, References, Trigger, Maintain],
            AclKind::Column => &[Select, Insert, Update, References],
            AclKind::Sequence => &[Usage, Select, Update],
            AclKind::Function => &[Execute],
            AclKind::Schema => &[Usage, Create],
            AclKind::Type => &[Usage],
        }
    }

    /// As PostgreSQL names it in errors and in `GRANT ... ON`.
    pub fn name(self) -> &'static str {
        match self {
            AclKind::Table => "table",
            AclKind::Column => "column",
            AclKind::Sequence => "sequence",
            AclKind::Function => "function",
            AclKind::Schema => "schema",
            AclKind::Type => "type",
        }
    }
}

/// What a new object of this kind gives `PUBLIC`: `EXECUTE` on functions,
/// `USAGE` on types, and `USAGE` on the `public` schema.
pub fn default_acl(kind: AclKind) -> Acl {
    match kind {
        AclKind::Function => [(PUBLIC.to_string(), [(Privilege::Execute, false)].into())].into(),
        AclKind::Type => [(PUBLIC.to_string(), [(Privilege::Usage, false)].into())].into(),
        _ => Acl::new(),
    }
}

/// The privileges of the `public` schema that every database starts with.
pub fn public_schema_acl() -> Acl {
    [(PUBLIC.to_string(), [(Privilege::Usage, false)].into())].into()
}

/// A role as an [`Acl`] keys it.
pub fn role_key(role: &Role) -> Option<String> {
    match role {
        Role::Name(name) => Some(name.name.clone()),
        Role::Public => Some(PUBLIC.to_string()),
        // Which role this is depends on who runs the statement.
        Role::CurrentUser | Role::CurrentRole | Role::SessionUser => None,
    }
}

impl Catalog {
    /// The same schema, with every object's privileges as it would have them
    /// when just created.
    pub(super) fn with_default_privileges(&self) -> Catalog {
        let mut out = self.clone();
        for schema in out.schemas.values_mut() {
            schema.acl = if schema.name == "public" { public_schema_acl() } else { Acl::new() };
            for table in schema.tables.values_mut() {
                table.acl = Acl::new();
                for column in &mut table.columns {
                    column.acl = Acl::new();
                    if let Some(identity) = &mut column.identity {
                        identity.acl = Acl::new();
                    }
                }
            }
            for view in schema.views.values_mut() {
                view.acl = Acl::new();
            }
            for sequence in schema.sequences.values_mut() {
                sequence.acl = Acl::new();
            }
            for function in schema.functions.values_mut() {
                function.acl = default_acl(AclKind::Function);
            }
            for user_type in schema.types.values_mut() {
                user_type.acl = default_acl(AclKind::Type);
            }
        }
        out
    }
}

/// The `GRANT` and `REVOKE` statements that give each object in `to` the
/// privileges it has there, from those it has in `from`. Objects only in
/// `to` are compared with nothing; objects only in `from` are left out.
pub(super) fn changes(from: &Catalog, to: &Catalog) -> Vec<StatementKind> {
    let mut out = Vec::new();
    for schema in to.schemas.values() {
        let before = from.schemas.get(&schema.name);
        let schema_ref =
            ObjectRef::Named { kind: ObjectKind::Schema, name: ast::ObjectName(vec![ident(&schema.name)]) };
        let empty = if schema.name == "public" { public_schema_acl() } else { Acl::new() };
        compare(&mut out, before.map_or(&empty, |s| &s.acl), &schema.acl, &schema_ref, &[]);
        for table in schema.tables.values() {
            let old = before.and_then(|s| s.tables.get(&table.name.name));
            let target = named(ObjectKind::Table, &table.name);
            compare(&mut out, old.map_or(&Acl::new(), |t| &t.acl), &table.acl, &target, &[]);
            for column in &table.columns {
                let old_column = old.and_then(|t| t.column(&column.name));
                let before = old_column.map_or(Acl::new(), |c| c.acl.clone());
                compare(&mut out, &before, &column.acl, &target, std::slice::from_ref(&column.name));
                if let Some(identity) = &column.identity {
                    let before = old_column
                        .and_then(|c| c.identity.as_ref())
                        .filter(|i| i.sequence == identity.sequence)
                        .map_or(Acl::new(), |i| i.acl.clone());
                    let sequence = named(ObjectKind::Sequence, &identity.sequence);
                    compare(&mut out, &before, &identity.acl, &sequence, &[]);
                }
            }
        }
        for view in schema.views.values() {
            let old = before.and_then(|s| s.views.get(&view.name.name)).map_or(Acl::new(), |v| v.acl.clone());
            compare(&mut out, &old, &view.acl, &named(ObjectKind::Table, &view.name), &[]);
        }
        for sequence in schema.sequences.values() {
            let old = before
                .and_then(|s| s.sequences.get(&sequence.name.name))
                .map_or(Acl::new(), |s| s.acl.clone());
            compare(&mut out, &old, &sequence.acl, &named(ObjectKind::Sequence, &sequence.name), &[]);
        }
        for (key, function) in &schema.functions {
            let old = before
                .and_then(|s| s.functions.get(key))
                .map_or_else(|| default_acl(AclKind::Function), |f| f.acl.clone());
            compare(&mut out, &old, &function.acl, &routine_ref(function), &[]);
        }
        for user_type in schema.types.values() {
            let old = before
                .and_then(|s| s.types.get(&user_type.name.name))
                .map_or_else(|| default_acl(AclKind::Type), |t| t.acl.clone());
            let kind = if matches!(user_type.kind, TypeKind::Domain(_)) {
                ObjectKind::Domain
            } else {
                ObjectKind::Type
            };
            compare(&mut out, &old, &user_type.acl, &named(kind, &user_type.name), &[]);
        }
    }
    out
}

fn ident(name: &str) -> Ident {
    Ident { name: name.to_string(), span: Default::default() }
}

fn named(kind: ObjectKind, name: &QualifiedName) -> ObjectRef {
    ObjectRef::Named { kind, name: object_name(name) }
}

/// Appends what turns `old` into `new` on one object, or on its `columns`.
fn compare(out: &mut Vec<StatementKind>, old: &Acl, new: &Acl, target: &ObjectRef, columns: &[String]) {
    let roles: std::collections::BTreeSet<&String> = old.keys().chain(new.keys()).collect();
    let none = BTreeMap::new();
    for role in roles {
        let before = old.get(role).unwrap_or(&none);
        let after = new.get(role).unwrap_or(&none);
        let grantee = if role == PUBLIC { Role::Public } else { Role::Name(ident(role)) };
        let gone: Vec<Privilege> = before.keys().filter(|p| !after.contains_key(p)).copied().collect();
        // Kept, but without the right to grant it.
        let option_gone: Vec<Privilege> = before
            .iter()
            .filter(|(p, option)| **option && after.get(p) == Some(&false))
            .map(|(p, _)| *p)
            .collect();
        if !gone.is_empty() {
            out.push(StatementKind::Revoke(ast::Revoke {
                grant_option_for: false,
                privileges: privileges(&gone, columns),
                target: Some(GrantTarget::Objects(vec![target.clone()])),
                grantees: vec![grantee.clone()],
                granted_by: None,
                cascade: false,
            }));
        }
        if !option_gone.is_empty() {
            out.push(StatementKind::Revoke(ast::Revoke {
                grant_option_for: true,
                privileges: privileges(&option_gone, columns),
                target: Some(GrantTarget::Objects(vec![target.clone()])),
                grantees: vec![grantee.clone()],
                granted_by: None,
                cascade: false,
            }));
        }
        for with_option in [false, true] {
            let given: Vec<Privilege> = after
                .iter()
                .filter(|(p, option)| {
                    **option == with_option && before.get(p).is_none_or(|was| !was && with_option)
                })
                .map(|(p, _)| *p)
                .collect();
            if !given.is_empty() {
                out.push(StatementKind::Grant(ast::Grant {
                    privileges: privileges(&given, columns),
                    target: Some(GrantTarget::Objects(vec![target.clone()])),
                    grantees: vec![grantee.clone()],
                    with_grant_option: with_option,
                    granted_by: None,
                }));
            }
        }
    }
}

fn privileges(list: &[Privilege], columns: &[String]) -> Privileges {
    let columns: Vec<Ident> = columns.iter().map(|c| ident(c)).collect();
    Privileges::List(
        list.iter().map(|p| ast::Privilege { name: ident(p.name()), columns: columns.clone() }).collect(),
    )
}
