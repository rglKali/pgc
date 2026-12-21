//! The DDL that turns one catalog into another.
//!
//! Objects that are new are created as `Catalog::to_sql` creates them.
//! Objects that changed are altered where PostgreSQL can alter them, and
//! dropped and created again otherwise: indexes, views, triggers, policies
//! and constraints. Nothing is renamed: a renamed column is a dropped column
//! and a new one, and a warning says that it looks like a rename.

use std::collections::BTreeSet;

use super::casts::TypeChange;
use super::names::{ident, object_name};
use super::render::{
    Item, ObjectId, Renderer, alter_table, column_def, display_type, identity_options, routine_ref,
};
use super::*;
use crate::ast::{
    AlterColumnAction, AlterDomain, AlterDomainAction, AlterSequence, AlterTableAction, AlterType,
    AlterTypeAction, ColumnConstraint, ColumnConstraintKind, Comment, Drop, EnumPosition, ObjectKind,
    ObjectRef, RowLevelSecurity, SequenceOption, Statement, StatementKind, TableConstraint, TriggerSelector,
};
use crate::ast::{ExprKind, FunctionReturns};

/// The changes from one catalog to another.
#[derive(Debug, Clone, PartialEq)]
pub struct Migration {
    pub statements: Vec<Statement>,
    /// What to look at before running the statements: data that would be
    /// lost, and changes that could not be written as DDL.
    pub warnings: Vec<String>,
}

impl Migration {
    /// No changes, and nothing to warn about.
    pub fn is_empty(&self) -> bool {
        self.statements.is_empty() && self.warnings.is_empty()
    }

    pub fn to_sql(&self) -> String {
        crate::to_sql(&self.statements)
    }
}

impl Catalog {
    /// The statements that turn this schema into `target`.
    pub fn diff(&self, target: &Catalog) -> Migration {
        // A detached partition keeps its parent's constraints and indexes as
        // its own, so what follows compares with the schema after detaching.
        let mut detached = self.clone();
        let mut detaches = Vec::new();
        for table in self.schemas.values().flat_map(|s| s.tables.values()) {
            let Some((parent, _)) = &table.partition_of else { continue };
            let after = target.table(&table.name.schema, &table.name.name);
            if after.is_none_or(|t| t.partition_of.as_ref().map(|(p, _)| p) == Some(parent)) {
                continue;
            }
            let action = AlterTableAction::DetachPartition {
                partition: object_name(&table.name),
                concurrently: false,
                finalize: false,
            };
            let kind = alter_table(parent, false, action);
            let statement = Statement { kind: kind.clone(), span: Default::default() };
            if detached.apply(&statement).is_ok() {
                detaches.push((None, kind));
            }
        }
        // Privileges are compared last, on what the migration makes: an object
        // that it drops and creates again starts with the default ones.
        let (old, new) = (detached.with_default_privileges(), target.with_default_privileges());
        let mut differ = Differ {
            old: &old,
            new: &new,
            r: Renderer::default(),
            drops: Default::default(),
            warnings: vec![],
            select: Selection::default(),
            dropped: vec![],
        };
        differ.run();
        let Differ { mut r, drops, warnings, select, .. } = differ;
        r.add(&new, &|id| select.contains(id));
        r.first = detaches.into_iter().chain(drops.into_iter().flatten()).collect();
        let mut statements = r.finish();
        let mut after = detached.clone();
        for statement in &statements {
            // Statements the model cannot apply leave the privileges as they were.
            let _ = after.apply(statement);
        }
        statements.extend(
            privileges::changes(&after, target)
                .into_iter()
                .map(|kind| Statement { kind, span: Default::default() }),
        );
        // Only `SET` statements: nothing changes.
        let statements = if statements.iter().all(|s| matches!(s.kind, StatementKind::Set(_))) {
            vec![]
        } else {
            statements
        };
        Migration { statements, warnings }
    }
}

/// The order of drops: what depends on others goes first.
#[derive(Clone, Copy)]
enum Phase {
    Policies,
    Triggers,
    ForeignKeys,
    Views,
    Indexes,
    Constraints,
    Columns,
    /// Tables, sequences, functions and types, newest first: each object
    /// only uses objects made before it.
    Objects,
    Schemas,
    Extensions,
}

const PHASES: usize = Phase::Extensions as usize + 1;

/// The objects of the target to create in full.
#[derive(Default)]
struct Selection {
    extensions: BTreeSet<String>,
    schemas: BTreeSet<String>,
    types: BTreeSet<QualifiedName>,
    functions: BTreeSet<(String, String)>,
    sequences: BTreeSet<QualifiedName>,
    tables: BTreeSet<QualifiedName>,
    views: BTreeSet<QualifiedName>,
    indexes: BTreeSet<QualifiedName>,
}

impl Selection {
    fn contains(&self, id: ObjectId) -> bool {
        match id {
            ObjectId::Extension(name) => self.extensions.contains(name),
            ObjectId::Schema(name) => self.schemas.contains(name),
            ObjectId::Type(name) => self.types.contains(name),
            ObjectId::Function(schema, signature) => {
                self.functions.contains(&(schema.to_string(), signature.to_string()))
            }
            ObjectId::Sequence(name) => self.sequences.contains(name),
            ObjectId::Table(name) => self.tables.contains(name),
            ObjectId::View(name) => self.views.contains(name),
            ObjectId::Index(name) => self.indexes.contains(name),
        }
    }
}

struct Differ<'a> {
    old: &'a Catalog,
    new: &'a Catalog,
    r: Renderer,
    drops: [Vec<Item>; PHASES],
    warnings: Vec<String>,
    select: Selection,
    /// Whole objects to drop, with their creation order.
    dropped: Vec<(u64, ObjectRef)>,
}

/// A name that an object uses, as written, with the search path that finds
/// it, and whether it names a function or a type.
struct Use {
    name: ObjectName,
    path: Vec<String>,
    routine: bool,
}

impl Use {
    /// Whether this is `target`, a qualified name.
    fn refers(&self, target: &ObjectName) -> bool {
        self.name.name() == target.name()
            && match self.name.schema() {
                Some(schema) => target.schema() == Some(schema),
                None => target.schema().is_some_and(|s| self.path.iter().any(|p| p == s)),
            }
    }
}

fn drop_statement(object: ObjectRef) -> StatementKind {
    StatementKind::Drop(Drop { objects: vec![object], if_exists: false, concurrently: false, cascade: false })
}

fn named(kind: ObjectKind, name: &QualifiedName) -> ObjectRef {
    ObjectRef::Named { kind, name: object_name(name) }
}

fn bare(kind: ObjectKind, name: &str) -> ObjectRef {
    ObjectRef::Named { kind, name: ObjectName(vec![ident(name)]) }
}

fn on_table(kind: ObjectKind, name: &str, table: &QualifiedName) -> ObjectRef {
    ObjectRef::OnTable { kind, name: ident(name), table: object_name(table) }
}

fn column_ref(table: &QualifiedName, column: &str) -> ObjectRef {
    let mut name = object_name(table);
    name.0.push(ident(column));
    ObjectRef::Named { kind: ObjectKind::Column, name }
}

/// The words of a view's query, to find what it uses.
/// Whether every table a view's query reads is named with its schema, so
/// that the search path it was made with does not matter. pg_dump writes
/// views this way, with an empty search path.
fn names_qualified(view: &View) -> bool {
    struct Find(bool);
    impl crate::ast::visit::Visitor for Find {
        fn table_ref(&mut self, table: &crate::ast::TableRef) {
            if let crate::ast::TableRef::Table { relation, .. } = table {
                self.0 &= relation.name.0.len() > 1;
            }
        }
    }
    let mut find = Find(true);
    crate::ast::visit::walk_query(&mut find, &view.query);
    find.0
}

fn query_words(view: &View) -> BTreeSet<String> {
    let query = view.query.to_string();
    query
        .split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '"' || c == '$'))
        .filter(|word| !word.is_empty())
        .map(str::to_string)
        .collect()
}

impl Differ<'_> {
    fn drop(&mut self, phase: Phase, object: ObjectRef) {
        self.drops[phase as usize].push((None, drop_statement(object)));
    }

    fn comment(&mut self, object: ObjectRef, old: &Option<String>, new: &Option<String>) {
        if old != new {
            self.r.comments.push((None, StatementKind::Comment(Comment { object, text: new.clone() })));
        }
    }

    /// `ALTER SEQUENCE ... SET [UN]LOGGED`, which is not a sequence option.
    fn set_logged(&mut self, sequence: &QualifiedName, logged: bool, order: u64) {
        let alter = crate::ast::AlterTable {
            kind: ObjectKind::Sequence,
            if_exists: false,
            only: false,
            name: object_name(sequence),
            actions: vec![AlterTableAction::SetLogged(logged)],
        };
        self.r.created.push(((order, 1), (None, StatementKind::AlterTable(alter))));
    }

    fn warn(&mut self, message: String) {
        self.warnings.push(message);
    }

    /// The creation order of the newest user type that `data_type` uses, so
    /// that changes that use a type come after it is created or changed.
    fn type_order(&self, data_type: &DataType) -> u64 {
        let [schema, name] = &data_type.name.0[..] else { return 0 };
        let found = self.new.schemas.get(&schema.name).and_then(|s| s.types.get(&name.name));
        found.map_or(0, |t| t.order.0)
    }

    fn run(&mut self) {
        let (old, new) = (self.old, self.new);
        for (name, extension) in &new.extensions {
            match old.extensions.get(name) {
                None => {
                    self.select.extensions.insert(name.clone());
                }
                // Every extension comes with a comment, which pg_dump writes and
                // files leave out: only comments on both sides are compared.
                Some(before) if before.comment.is_some() && extension.comment.is_some() => {
                    self.comment(bare(ObjectKind::Extension, name), &before.comment, &extension.comment)
                }
                Some(_) => {}
            }
        }
        for name in old.extensions.keys().filter(|name| !new.extensions.contains_key(*name)) {
            self.drop(Phase::Extensions, bare(ObjectKind::Extension, name));
        }

        for (name, schema) in &new.schemas {
            match old.schemas.get(name) {
                None => {
                    self.select.schemas.insert(name.clone());
                }
                Some(before) => {
                    self.comment(bare(ObjectKind::Schema, name), &before.comment, &schema.comment)
                }
            }
        }
        for name in old.schemas.keys().filter(|name| !new.schemas.contains_key(*name)) {
            self.drop(Phase::Schemas, bare(ObjectKind::Schema, name));
        }

        let empty = Catalog::new().schemas.remove("public").expect("there is always a public schema");
        let names: BTreeSet<&String> = old.schemas.keys().chain(new.schemas.keys()).collect();
        for name in names {
            let before = old.schemas.get(name).unwrap_or(&empty);
            let after = new.schemas.get(name).unwrap_or(&empty);
            self.types(before, after);
            self.functions(before, after);
            self.sequences(before, after);
            self.tables(before, after);
        }
        self.drop_foreign_keys();
        self.views();
        let dropped = std::mem::take(&mut self.dropped);
        for object in self.drop_order(dropped) {
            self.drop(Phase::Objects, object);
        }
        let names: BTreeSet<&String> = old.schemas.keys().chain(new.schemas.keys()).collect();
        for name in names {
            let before = old.schemas.get(name).unwrap_or(&empty);
            let after = new.schemas.get(name).unwrap_or(&empty);
            self.indexes(before, after);
        }
    }

    // ----------------------------------------------------------------- types

    fn types(&mut self, before: &Schema, after: &Schema) {
        for (name, user_type) in &after.types {
            let Some(old) = before.types.get(name) else {
                self.select.types.insert(user_type.name.clone());
                continue;
            };
            let kind = if matches!(user_type.kind, TypeKind::Domain(_)) {
                ObjectKind::Domain
            } else {
                ObjectKind::Type
            };
            self.comment(named(kind, &user_type.name), &old.comment, &user_type.comment);
            if old.kind == user_type.kind {
                continue;
            }
            let order = (user_type.order.0, 0);
            let path = Some(user_type.search_path.clone());
            let alter = |action| {
                StatementKind::AlterType(AlterType {
                    name: object_name(&user_type.name),
                    actions: vec![action],
                })
            };
            match (&old.kind, &user_type.kind) {
                (TypeKind::Enum(old_labels), TypeKind::Enum(labels)) => {
                    let mut kept = old_labels.iter().peekable();
                    let mut is_extension = true;
                    for label in labels {
                        if kept.peek() == Some(&label) {
                            kept.next();
                        }
                    }
                    if kept.peek().is_some() || !old_labels.iter().all(|l| labels.contains(l)) {
                        is_extension = false;
                    }
                    if !is_extension {
                        self.warn(format!(
                            "enum {0}: values can only be added; removing or reordering them needs a new type, and a \
                             decision about the rows that hold a removed value. Write this change by hand, in a \
                             migration of its own (`pgc schema new NAME`): change those rows, rename {0} out of the way, create it again, convert each \
                             column with `using column::text::{0}` (dropping its default before and setting it \
                             after), and drop the old type.",
                            user_type.name
                        ));
                        continue;
                    }
                    for (i, label) in labels.iter().enumerate().filter(|(_, l)| !old_labels.contains(l)) {
                        let position = match i {
                            0 => labels
                                .iter()
                                .find(|l| old_labels.contains(l))
                                .map(|l| EnumPosition::Before(l.clone())),
                            _ => Some(EnumPosition::After(labels[i - 1].clone())),
                        };
                        let action = AlterTypeAction::AddValue {
                            if_not_exists: false,
                            value: label.clone(),
                            position,
                        };
                        self.r.created.push((order, (None, alter(action))));
                    }
                    self.warn(format!(
                        "enum {}: new values cannot be used in the transaction that adds them",
                        user_type.name
                    ));
                }
                (TypeKind::Composite(old_attributes), TypeKind::Composite(attributes)) => {
                    let mut actions = Vec::new();
                    for attribute in
                        old_attributes.iter().filter(|a| !attributes.iter().any(|n| n.name == a.name))
                    {
                        actions.push(AlterTypeAction::DropAttribute {
                            if_exists: false,
                            name: attribute.name.clone(),
                            cascade: false,
                        });
                    }
                    for attribute in attributes {
                        let shown = CompositeAttribute {
                            data_type: display_type(&attribute.data_type),
                            ..attribute.clone()
                        };
                        match old_attributes.iter().find(|a| a.name == attribute.name) {
                            None => actions
                                .push(AlterTypeAction::AddAttribute { attribute: shown, cascade: false }),
                            Some(old) if old != attribute => actions
                                .push(AlterTypeAction::AlterAttribute { attribute: shown, cascade: false }),
                            Some(_) => {}
                        }
                    }
                    let statement =
                        StatementKind::AlterType(AlterType { name: object_name(&user_type.name), actions });
                    self.r.created.push((order, (None, statement)));
                }
                (TypeKind::Domain(old_domain), TypeKind::Domain(domain)) => {
                    if old_domain.data_type != domain.data_type || old_domain.collation != domain.collation {
                        self.warn(format!(
                            "domain {}: its base type changed, which ALTER DOMAIN cannot do. Write this change by hand.",
                            user_type.name
                        ));
                        continue;
                    }
                    let mut actions = Vec::new();
                    if old_domain.default != domain.default {
                        actions.push(match &domain.default {
                            Some(default) => AlterDomainAction::SetDefault(default.clone()),
                            None => AlterDomainAction::DropDefault,
                        });
                    }
                    if old_domain.not_null != domain.not_null {
                        actions.push(if domain.not_null {
                            AlterDomainAction::SetNotNull
                        } else {
                            AlterDomainAction::DropNotNull
                        });
                    }
                    for check in &old_domain.checks {
                        let kept = domain.checks.iter().find(|c| c.name == check.name);
                        if kept.is_none_or(|c| c.expr != check.expr || c.not_valid != check.not_valid) {
                            actions.push(AlterDomainAction::DropConstraint {
                                if_exists: false,
                                name: ident(&check.name),
                                cascade: false,
                            });
                        }
                    }
                    for check in &domain.checks {
                        let kept = old_domain.checks.iter().find(|c| c.name == check.name);
                        if kept.is_none_or(|c| c.expr != check.expr || c.not_valid != check.not_valid) {
                            actions.push(AlterDomainAction::AddConstraint(ColumnConstraint {
                                name: Some(ident(&check.name)),
                                kind: ColumnConstraintKind::Check(check.expr.clone()),
                                attributes: ConstraintAttributes {
                                    not_valid: check.not_valid,
                                    ..Default::default()
                                },
                            }));
                        }
                        let old_comment = kept.and_then(|c| c.comment.clone());
                        let object = ObjectRef::DomainConstraint {
                            name: ident(&check.name),
                            domain: object_name(&user_type.name),
                        };
                        self.comment(object, &old_comment, &check.comment);
                    }
                    for action in actions {
                        let statement = StatementKind::AlterDomain(Box::new(AlterDomain {
                            name: object_name(&user_type.name),
                            action,
                        }));
                        self.r.created.push((order, (path.clone(), statement)));
                    }
                }
                _ => self.warn(format!(
                    "type {}: this change cannot be made with ALTER TYPE. Write it by hand.",
                    user_type.name
                )),
            }
        }
        for (name, user_type) in &before.types {
            if !after.types.contains_key(name) {
                let kind = if matches!(user_type.kind, TypeKind::Domain(_)) {
                    ObjectKind::Domain
                } else {
                    ObjectKind::Type
                };
                self.dropped.push((user_type.order.0, named(kind, &user_type.name)));
            }
        }
    }

    // ------------------------------------------------------------- functions

    fn functions(&mut self, before: &Schema, after: &Schema) {
        for (signature, function) in &after.functions {
            let Some(old) = before.functions.get(signature) else {
                self.select.functions.insert((after.name.clone(), signature.clone()));
                continue;
            };
            self.comment(routine_ref(function), &old.comment, &function.comment);
            if old.definition == function.definition {
                continue;
            }
            // `CREATE OR REPLACE` cannot change the result or argument names.
            let names = |f: &Function| f.definition.params.iter().map(|p| p.name.clone()).collect::<Vec<_>>();
            let replaceable = old.definition.returns == function.definition.returns
                && old.definition.procedure == function.definition.procedure
                && names(old) == names(function);
            if replaceable {
                let mut function = function.clone();
                function.comment = None;
                self.r.function(&function, true);
            } else {
                self.dropped.push((old.order.0, routine_ref(old)));
                self.select.functions.insert((after.name.clone(), signature.clone()));
            }
        }
        for (signature, function) in &before.functions {
            if !after.functions.contains_key(signature) {
                self.dropped.push((function.order.0, routine_ref(function)));
            }
        }
    }

    // ------------------------------------------------------------- sequences

    fn sequences(&mut self, before: &Schema, after: &Schema) {
        for (name, sequence) in &after.sequences {
            let Some(old) = before.sequences.get(name) else {
                self.select.sequences.insert(sequence.name.clone());
                continue;
            };
            let mut options = sequence_changes(&old.options, &sequence.options);
            if old.options.unlogged != sequence.options.unlogged {
                options.retain(|o| !matches!(o, SequenceOption::Logged(_)));
                self.set_logged(&sequence.name, !sequence.options.unlogged, sequence.order.0);
            }
            if old.owned_by != sequence.owned_by {
                let owner = sequence.owned_by.as_ref().map(|(table, column)| {
                    let mut name = object_name(table);
                    name.0.push(ident(column));
                    name
                });
                let alter = AlterSequence {
                    if_exists: false,
                    name: object_name(&sequence.name),
                    options: vec![SequenceOption::OwnedBy(owner)],
                };
                self.r.later.push((None, StatementKind::AlterSequence(alter)));
            }
            if !options.is_empty() {
                options.retain(|o| !matches!(o, SequenceOption::OwnedBy(_)));
                let alter = AlterSequence { if_exists: false, name: object_name(&sequence.name), options };
                self.r.created.push(((sequence.order.0, 0), (None, StatementKind::AlterSequence(alter))));
            }
            self.comment(named(ObjectKind::Sequence, &sequence.name), &old.comment, &sequence.comment);
        }
        for (name, sequence) in &before.sequences {
            // Sequences of dropped columns go with them.
            let owner_dropped = sequence.owned_by.as_ref().is_some_and(|(table, column)| {
                self.new.table(&table.schema, &table.name).and_then(|t| t.column(column)).is_none()
            });
            if !after.sequences.contains_key(name) && !owner_dropped {
                self.dropped.push((sequence.order.0, named(ObjectKind::Sequence, &sequence.name)));
            }
        }
    }

    // ---------------------------------------------------------------- tables

    fn tables(&mut self, before: &Schema, after: &Schema) {
        for (name, table) in &after.tables {
            match before.tables.get(name) {
                None => {
                    self.select.tables.insert(table.name.clone());
                }
                Some(old) => self.table(old, table),
            }
        }
        for (name, table) in &before.tables {
            if after.tables.contains_key(name) {
                continue;
            }
            // Partitions go with their parent.
            let parent_dropped = table
                .partition_of
                .as_ref()
                .is_some_and(|(parent, _)| self.new.table(&parent.schema, &parent.name).is_none());
            if !parent_dropped {
                self.dropped.push((table.order.0, named(ObjectKind::Table, &table.name)));
                self.warn(format!("drops table {} and its data", table.name));
            }
        }
    }

    /// Whole objects in the order to drop them: newest first, as each only
    /// uses objects made before it, except where the model knows better. A
    /// table's triggers and policies go with it, and need the functions they
    /// call until then, which may have been made after it; and a function
    /// that takes or returns a table's row, or a type, goes before it.
    fn drop_order(&self, mut dropped: Vec<(u64, ObjectRef)>) -> Vec<ObjectRef> {
        dropped.sort_by_key(|(order, _)| std::cmp::Reverse(*order));
        let objects: Vec<ObjectRef> = dropped.into_iter().map(|(_, object)| object).collect();
        // For each object, the names it uses that must still be there when
        // it goes, with the search path to find them, and whether they are
        // functions.
        let uses: Vec<Vec<Use>> = objects.iter().map(|o| self.drop_uses(o)).collect();
        let mut after: Vec<Vec<usize>> = vec![vec![]; objects.len()];
        let mut waits = vec![0; objects.len()];
        for (i, used) in uses.iter().enumerate() {
            for (j, object) in objects.iter().enumerate() {
                let found = match object {
                    ObjectRef::Routine { signature, .. } => {
                        used.iter().any(|u| u.routine && u.refers(&signature.name))
                    }
                    ObjectRef::Named { name: target, .. } => {
                        used.iter().any(|u| !u.routine && u.refers(target))
                    }
                    _ => false,
                };
                if found && i != j {
                    after[i].push(j);
                    waits[j] += 1;
                }
            }
        }
        // The first object that waits for nothing, in the order above; in a
        // cycle, which PostgreSQL would refuse to make, the first left.
        let mut done = vec![false; objects.len()];
        let mut order = vec![];
        while order.len() < objects.len() {
            let next = (0..objects.len())
                .find(|&i| !done[i] && waits[i] == 0)
                .or_else(|| (0..objects.len()).find(|&i| !done[i]))
                .expect("an object is left");
            done[next] = true;
            for &j in &after[next] {
                waits[j] -= 1;
            }
            order.push(objects[next].clone());
        }
        order
    }

    /// What `object`, about to be dropped, needs until then: see `drop_order`.
    fn drop_uses(&self, object: &ObjectRef) -> Vec<Use> {
        struct Calls(Vec<ObjectName>);
        impl crate::ast::visit::Visitor for Calls {
            fn expr(&mut self, expr: &crate::ast::Expr) {
                if let ExprKind::Function(call) = &expr.kind {
                    self.0.push(call.name.clone());
                }
            }
        }
        let mut uses = vec![];
        match object {
            ObjectRef::Named { kind: ObjectKind::Table, name } => {
                let Some(table) = self.old.table(name.schema().unwrap_or("public"), name.name()) else {
                    return uses;
                };
                for trigger in table.triggers.values() {
                    let path = trigger.search_path.clone();
                    uses.push(Use { name: trigger.definition.function.clone(), path, routine: true });
                }
                for policy in table.policies.values() {
                    let mut calls = Calls(vec![]);
                    let exprs = [&policy.definition.using, &policy.definition.with_check];
                    for expr in exprs.into_iter().flatten() {
                        crate::ast::visit::walk_expr(&mut calls, expr);
                    }
                    let path = &policy.search_path;
                    uses.extend(calls.0.into_iter().map(|name| Use {
                        name,
                        path: path.clone(),
                        routine: true,
                    }));
                }
            }
            ObjectRef::Routine { .. } => {
                let functions = self.old.schemas.values().flat_map(|s| s.functions.values());
                let Some(function) = functions.into_iter().find(|f| routine_ref(f) == *object) else {
                    return uses;
                };
                let definition = &function.definition;
                let mut types: Vec<&DataType> = definition.params.iter().map(|p| &p.data_type).collect();
                match &definition.returns {
                    Some(FunctionReturns::Type(data_type)) => types.push(data_type),
                    Some(FunctionReturns::Table(columns)) => types.extend(columns.iter().map(|(_, t)| t)),
                    None => {}
                }
                let path = &function.search_path;
                uses.extend(types.into_iter().map(|t| Use {
                    name: t.name.clone(),
                    path: path.clone(),
                    routine: false,
                }));
            }
            _ => {}
        }
        uses
    }

    /// Foreign keys between dropped tables, which go first: they were
    /// added after both tables were made.
    fn drop_foreign_keys(&mut self) {
        // Partitions of dropped tables go with them, but can have foreign
        // keys of their own.
        let all: Vec<&Table> = self
            .old
            .schemas
            .values()
            .flat_map(|s| s.tables.values())
            .filter(|t| self.new.table(&t.name.schema, &t.name.name).is_none())
            .collect();
        let names: BTreeSet<&QualifiedName> = all.iter().map(|t| &t.name).collect();
        for table in &all {
            let parent = table.partition_of.as_ref().and_then(|(p, _)| self.old.table(&p.schema, &p.name));
            for constraint in &table.constraints {
                let inherited = parent.is_some_and(|p| {
                    p.constraints
                        .iter()
                        .any(|c| c.kind == constraint.kind && c.attributes == constraint.attributes)
                });
                if let TableConstraintKind::ForeignKey { target, .. } = &constraint.kind
                    && !inherited
                    && let Some(target) = referenced(&table.name, &target.table)
                    && target != table.name
                    && names.contains(&target)
                {
                    let action = AlterTableAction::DropConstraint {
                        if_exists: false,
                        name: ident(&constraint.name),
                        cascade: false,
                    };
                    self.drops[Phase::ForeignKeys as usize]
                        .push((None, alter_table(&table.name, false, action)));
                }
            }
        }
    }

    fn table(&mut self, old: &Table, new: &Table) {
        let name = &new.name;
        let path = Some(new.search_path.clone());
        let order = new.order.0;
        let mut actions: Vec<(u64, AlterTableAction)> = Vec::new();

        if old.persistence != new.persistence {
            actions.push((order, AlterTableAction::SetLogged(new.persistence != Persistence::Unlogged)));
        }
        if old.partition_by != new.partition_by || old.of_type != new.of_type {
            self.warn(format!("table {name}: partitioning and typed tables cannot be changed with ALTER TABLE. Write this change by hand."));
        }
        match (&old.partition_of, &new.partition_of) {
            (a, b) if a == b => {}
            (_, new_parent) => {
                // Detaching came first, in `Catalog::diff`.
                if let Some((parent, bound)) = new_parent {
                    // PostgreSQL wants the parent's CHECK constraints on the
                    // table before it becomes a partition.
                    let checks = self.new.table(&parent.schema, &parent.name).map_or(vec![], |p| {
                        p.constraints
                            .iter()
                            .filter(|c| matches!(c.kind, TableConstraintKind::Check { .. }))
                            .filter(|c| !old.constraints.iter().any(|o| o.name == c.name && o.kind == c.kind))
                            .cloned()
                            .collect::<Vec<_>>()
                    });
                    for check in checks {
                        let action = AlterTableAction::AddConstraint(Box::new(TableConstraint {
                            name: Some(ident(&check.name)),
                            kind: check.kind,
                            attributes: check.attributes,
                        }));
                        self.r.foreign_keys.push((path.clone(), alter_table(name, false, action)));
                    }
                    let action = AlterTableAction::AttachPartition {
                        partition: object_name(name),
                        bound: Some(bound.clone()),
                    };
                    self.r.foreign_keys.push((path.clone(), alter_table(parent, false, action)));
                }
            }
        }
        for parent in new.inherits.iter().filter(|p| !old.inherits.contains(p)) {
            actions.push((order, AlterTableAction::Inherit(object_name(parent))));
        }
        for parent in old.inherits.iter().filter(|p| !new.inherits.contains(p)) {
            actions.push((order, AlterTableAction::NoInherit(object_name(parent))));
        }

        // Columns of partitions and inherited columns follow the parent.
        let follows_parent =
            |table: &Table, column: &Column| column.inherited || table.partition_of.is_some();
        let dropped: Vec<&Column> = old.columns.iter().filter(|c| new.column(&c.name).is_none()).collect();
        let added: Vec<&Column> = new.columns.iter().filter(|c| old.column(&c.name).is_none()).collect();
        for column in &dropped {
            if follows_parent(old, column) {
                continue;
            }
            let action =
                AlterTableAction::DropColumn { if_exists: false, name: ident(&column.name), cascade: false };
            self.drops[Phase::Columns as usize].push((None, alter_table(name, false, action)));
            self.warn(format!("drops column {name}.{} and its data", ident(&column.name)));
            if let Some(renamed) = added.iter().find(|c| c.data_type == column.data_type) {
                self.warn(format!(
                    "{name}.{} looks renamed to {}: if so, replace the drop and add with ALTER TABLE {name} RENAME COLUMN {} TO {}",
                    ident(&column.name),
                    ident(&renamed.name),
                    ident(&column.name),
                    ident(&renamed.name)
                ));
            }
        }
        for column in &added {
            if follows_parent(new, column) {
                continue;
            }
            let Some(mut def) = column_def(new, column, None) else { continue };
            // Column constraints are not table constraints, so they come with the column.
            def.constraints.retain(|c| !matches!(c.kind, ColumnConstraintKind::Check(_)));
            let key = order.max(self.type_order(&column.data_type));
            actions.push((key, AlterTableAction::AddColumn { if_not_exists: false, column: Box::new(def) }));
            self.r.column_settings(new, column);
            self.comment(column_ref(name, &column.name), &None, &column.comment);
        }
        for column in &new.columns {
            let Some(before) = old.column(&column.name) else { continue };
            let key = order.max(self.type_order(&column.data_type));
            for action in self.column_changes(name, old, new, before, column) {
                actions.push((key, action));
            }
            self.comment(column_ref(name, &column.name), &before.comment, &column.comment);
        }

        self.constraints(old, new);
        self.triggers_and_policies(old, new);

        if old.row_level_security != new.row_level_security {
            let state =
                if new.row_level_security { RowLevelSecurity::Enable } else { RowLevelSecurity::Disable };
            actions.push((order, AlterTableAction::RowLevelSecurity(state)));
        }
        if old.force_row_level_security != new.force_row_level_security {
            let state = if new.force_row_level_security {
                RowLevelSecurity::Force
            } else {
                RowLevelSecurity::NoForce
            };
            actions.push((order, AlterTableAction::RowLevelSecurity(state)));
        }
        if old.replica_identity != new.replica_identity {
            let identity = new.replica_identity.clone().unwrap_or(crate::ast::ReplicaIdentity::Default);
            actions.push((order, AlterTableAction::ReplicaIdentity(identity)));
        }
        if old.parameters != new.parameters {
            let removed: Vec<Parameter> = old
                .parameters
                .iter()
                .filter(|p| !new.parameters.iter().any(|n| n.name == p.name))
                .cloned()
                .collect();
            if !removed.is_empty() {
                actions.push((order, AlterTableAction::ResetParameters(removed)));
            }
            if !new.parameters.is_empty() {
                actions.push((order, AlterTableAction::SetParameters(new.parameters.clone())));
            }
        }
        if old.tablespace != new.tablespace {
            let tablespace = new.tablespace.clone().unwrap_or_else(|| "pg_default".into());
            actions.push((order, AlterTableAction::SetTablespace(ident(&tablespace))));
        }
        if old.access_method != new.access_method {
            actions.push((order, AlterTableAction::SetAccessMethod(new.access_method.as_deref().map(ident))));
        }
        for (trigger, state) in &new.trigger_states {
            if old.trigger_states.get(trigger) != Some(state) {
                let action =
                    AlterTableAction::Trigger { name: TriggerSelector::Name(ident(trigger)), state: *state };
                self.r.trigger_states.push((None, alter_table(name, false, action)));
            }
        }
        for trigger in old.trigger_states.keys().filter(|t| !new.trigger_states.contains_key(*t)) {
            if new.triggers.contains_key(trigger) || new.partition_of.is_some() {
                let action = AlterTableAction::Trigger {
                    name: TriggerSelector::Name(ident(trigger)),
                    state: crate::ast::TriggerState::Enable,
                };
                self.r.trigger_states.push((None, alter_table(name, false, action)));
            }
        }
        self.comment(named(ObjectKind::Table, name), &old.comment, &new.comment);

        for (key, action) in actions {
            self.r.created.push(((key, 1), (path.clone(), alter_table(name, false, action))));
        }
    }

    fn column_changes(
        &mut self,
        table: &QualifiedName,
        old_table: &Table,
        new_table: &Table,
        old: &Column,
        new: &Column,
    ) -> Vec<AlterTableAction> {
        let mut actions = Vec::new();
        // Changes to the NOT NULL constraint, which come after the others.
        let mut constraint_actions = Vec::new();
        let follows_parent = new.inherited || new_table.partition_of.is_some();
        if (old.data_type != new.data_type || old.collation != new.collation) && !follows_parent {
            let column = format!("{table}.{}", ident(&new.name));
            let shown = |data_type: &DataType| display_type(data_type).to_string();
            let mut using = None;
            match super::casts::type_change(&old.data_type, &new.data_type) {
                TypeChange::Safe => {}
                TypeChange::Converts(note) => {
                    self.warn(format!("{column} becomes {}: {note}", shown(&new.data_type)))
                }
                TypeChange::NeedsUsing => {
                    // As PostgreSQL's hint has it: an explicit cast.
                    using = Some(Expr {
                        kind: ExprKind::Cast {
                            expr: Box::new(Expr {
                                kind: ExprKind::Column(ObjectName(vec![ident(&new.name)])),
                                span: Span::default(),
                            }),
                            data_type: Box::new(display_type(&new.data_type)),
                        },
                        span: Span::default(),
                    });
                    self.warn(format!(
                        "{column} becomes {}, which PostgreSQL only converts with the USING clause written here: \
                         it fails if a value does not convert; edit it to convert them otherwise",
                        shown(&new.data_type)
                    ));
                }
                TypeChange::Unknown => self.warn(format!(
                    "{column} becomes {}: add a USING clause if PostgreSQL cannot convert the values from {} by itself",
                    shown(&new.data_type),
                    shown(&old.data_type)
                )),
            }
            actions.push(AlterColumnAction::SetType {
                data_type: display_type(&new.data_type),
                collation: new.collation.clone(),
                using,
            });
        }
        match (&old.generated, &new.generated) {
            (Some(_), None) => actions.push(AlterColumnAction::DropExpression { if_exists: false }),
            (Some(a), Some(b)) if a.0 != b.0 => actions.push(AlterColumnAction::SetExpression(b.0.clone())),
            (None, Some(_)) => self.warn(format!(
                "{table}.{} becomes a generated column, which needs the column dropped and added again. Write this change by hand.",
                ident(&new.name)
            )),
            _ => {}
        }
        let identity_changed = old.identity != new.identity;
        match (&old.identity, &new.identity) {
            (None, Some(identity)) => {
                // PostgreSQL wants the column NOT NULL first.
                if !old.not_null {
                    actions.push(AlterColumnAction::SetNotNull);
                }
                let options = identity_options(new_table, new, identity);
                actions.push(AlterColumnAction::AddIdentity { always: identity.always, options });
            }
            (Some(_), None) => {
                // With the drops, before anything is created: a new sequence
                // may take the name of the identity's own.
                let action = AlterTableAction::AlterColumn {
                    name: ident(&new.name),
                    action: AlterColumnAction::DropIdentity { if_exists: false },
                };
                self.drops[Phase::Columns as usize].push((None, alter_table(table, false, action)));
                // The column stays NOT NULL.
                if !new.not_null {
                    actions.push(AlterColumnAction::DropNotNull);
                }
            }
            (Some(a), Some(b)) if identity_changed => {
                let mut options = sequence_changes(&a.options, &b.options);
                // The type follows the column's.
                options.retain(|o| !matches!(o, SequenceOption::As(_) | SequenceOption::Logged(_)));
                if a.options.data_type != b.options.data_type {
                    options
                        .retain(|o| !matches!(o, SequenceOption::MinValue(_) | SequenceOption::MaxValue(_)));
                }
                if !options.is_empty() || a.always != b.always {
                    actions.push(AlterColumnAction::SetIdentity {
                        always: (a.always != b.always).then_some(b.always),
                        options,
                    });
                }
                if a.options.unlogged != b.options.unlogged {
                    self.set_logged(&b.sequence, !b.options.unlogged, new_table.order.0);
                }
            }
            _ => {}
        }
        // A default that goes, or makes way for an identity, goes first: before the
        // sequence it uses is dropped, and before ADD GENERATED, which a default
        // blocks.
        let default_goes = old.default.is_some()
            && (new.identity.is_some() || (new.default.is_none() && old.default != new.default));
        if default_goes {
            let uses_sequence = old.default.as_ref().is_some_and(|d| d.to_string().contains("nextval("));
            if uses_sequence && new.identity.is_some() && old.identity.is_none() {
                self.warn(format!(
                    "{table}.{column} becomes an identity column, whose sequence starts again at 1. Add after it: \
                     SELECT setval(pg_get_serial_sequence('{table}', '{column}'), max({column})) FROM {table};",
                    column = ident(&new.name)
                ));
            }
            if uses_sequence {
                let action = AlterTableAction::AlterColumn {
                    name: ident(&new.name),
                    action: AlterColumnAction::DropDefault,
                };
                self.drops[Phase::Columns as usize].push((None, alter_table(table, false, action)));
            } else {
                actions.insert(0, AlterColumnAction::DropDefault);
            }
        } else if old.default != new.default && new.identity.is_none() {
            actions.push(match &new.default {
                Some(default) => AlterColumnAction::SetDefault(default.clone()),
                None => AlterColumnAction::DropDefault,
            });
        }
        // Identity columns are always NOT NULL.
        let identity_involved = old.identity.is_some() || new.identity.is_some();
        let old_name = old_table.not_null_name(old);
        let new_name = new_table.not_null_name(new);
        let add_not_null = |name: &str| {
            AlterTableAction::AddConstraint(Box::new(TableConstraint {
                name: Some(ident(name)),
                kind: TableConstraintKind::NotNull(ident(&new.name)),
                attributes: ConstraintAttributes { not_valid: new.not_null_not_valid, ..Default::default() },
            }))
        };
        if !identity_involved && !follows_parent {
            match (&old_name, &new_name) {
                (None, Some(name)) => {
                    if new.not_null_name.is_none() && !new.not_null_not_valid {
                        actions.push(AlterColumnAction::SetNotNull);
                    } else {
                        constraint_actions.push(add_not_null(name));
                    }
                }
                (Some(_), None) => actions.push(AlterColumnAction::DropNotNull),
                (Some(before), Some(after)) => {
                    if !old.not_null_not_valid && new.not_null_not_valid {
                        // Only a new constraint can be NOT VALID.
                        actions.push(AlterColumnAction::DropNotNull);
                        constraint_actions.push(add_not_null(after));
                    } else {
                        if before != after {
                            constraint_actions.push(AlterTableAction::RenameConstraint {
                                from: ident(before),
                                to: ident(after),
                            });
                        }
                        if old.not_null_not_valid && !new.not_null_not_valid {
                            constraint_actions.push(AlterTableAction::ValidateConstraint(ident(after)));
                        }
                    }
                }
                (None, None) => {}
            }
        }
        if let Some(name) = &new_name {
            // A renamed constraint keeps its comment; one made again has none.
            let kept = if identity_involved || follows_parent {
                old_name.as_ref() == Some(name)
            } else {
                old_name.is_some() && (old.not_null_not_valid || !new.not_null_not_valid)
            };
            let old_comment = if kept { old.not_null_comment.clone() } else { None };
            self.comment(on_table(ObjectKind::Constraint, name, table), &old_comment, &new.not_null_comment);
        }
        if old.storage != new.storage {
            actions.push(AlterColumnAction::SetStorage(ident(new.storage.as_deref().unwrap_or("default"))));
        }
        if old.compression != new.compression {
            actions.push(AlterColumnAction::SetCompression(ident(
                new.compression.as_deref().unwrap_or("default"),
            )));
        }
        if old.statistics != new.statistics {
            actions.push(AlterColumnAction::SetStatistics(new.statistics));
        }
        if old.parameters != new.parameters {
            let removed: Vec<Parameter> = old
                .parameters
                .iter()
                .filter(|p| !new.parameters.iter().any(|n| n.name == p.name))
                .cloned()
                .collect();
            if !removed.is_empty() {
                actions.push(AlterColumnAction::ResetParameters(removed));
            }
            if !new.parameters.is_empty() {
                actions.push(AlterColumnAction::SetParameters(new.parameters.clone()));
            }
        }
        actions
            .into_iter()
            .map(|action| AlterTableAction::AlterColumn { name: ident(&new.name), action })
            .chain(constraint_actions)
            .collect()
    }

    fn constraints(&mut self, old: &Table, new: &Table) {
        let name = &new.name;
        for constraint in &old.constraints {
            let kept = new.constraints.iter().find(|c| c.name == constraint.name);
            if kept.is_none_or(|c| c.kind != constraint.kind || c.attributes != constraint.attributes) {
                // Constraints on dropped columns go with them.
                let columns_dropped =
                    constraint_columns(&constraint.kind).iter().any(|c| new.column(c).is_none());
                if columns_dropped && kept.is_none() {
                    continue;
                }
                // A table that becomes a partition gives its CHECK constraints
                // to the parent's of the same name when it is attached.
                let attached = old.partition_of != new.partition_of
                    && kept.is_none()
                    && matches!(constraint.kind, TableConstraintKind::Check { .. })
                    && new
                        .partition_of
                        .as_ref()
                        .and_then(|(p, _)| self.new.table(&p.schema, &p.name))
                        .is_some_and(|parent| {
                            parent
                                .constraints
                                .iter()
                                .any(|c| c.name == constraint.name && c.kind == constraint.kind)
                        });
                if attached {
                    continue;
                }
                let phase = if matches!(constraint.kind, TableConstraintKind::ForeignKey { .. }) {
                    Phase::ForeignKeys
                } else {
                    Phase::Constraints
                };
                let action = AlterTableAction::DropConstraint {
                    if_exists: false,
                    name: ident(&constraint.name),
                    cascade: false,
                };
                self.drops[phase as usize].push((None, alter_table(name, false, action)));
            }
        }
        for constraint in &new.constraints {
            let before = old.constraints.iter().find(|c| c.name == constraint.name);
            if before.is_none_or(|c| c.kind != constraint.kind || c.attributes != constraint.attributes) {
                let element = TableConstraint {
                    name: Some(ident(&constraint.name)),
                    kind: constraint.kind.clone(),
                    attributes: constraint.attributes.clone(),
                };
                let statement = alter_table(name, false, AlterTableAction::AddConstraint(Box::new(element)));
                let later = matches!(constraint.kind, TableConstraintKind::ForeignKey { .. })
                    || constraint.attributes.not_valid;
                if later {
                    self.r.foreign_keys.push((Some(new.search_path.clone()), statement));
                } else {
                    self.r.created.push(((new.order.0, 2), (Some(new.search_path.clone()), statement)));
                }
            }
            let (old_comment, old_index_comment) =
                before.map_or((None, None), |c| (c.comment.clone(), c.index_comment.clone()));
            self.comment(
                on_table(ObjectKind::Constraint, &constraint.name, name),
                &old_comment,
                &constraint.comment,
            );
            let index = QualifiedName::new(name.schema.clone(), constraint.name.clone());
            self.comment(named(ObjectKind::Index, &index), &old_index_comment, &constraint.index_comment);
        }
    }

    fn triggers_and_policies(&mut self, old: &Table, new: &Table) {
        let name = &new.name;
        for (trigger_name, trigger) in &old.triggers {
            if new.triggers.get(trigger_name).is_none_or(|t| t.definition != trigger.definition) {
                self.drop(Phase::Triggers, on_table(ObjectKind::Trigger, trigger_name, name));
            }
        }
        for (trigger_name, trigger) in &new.triggers {
            let before = old.triggers.get(trigger_name);
            if before.is_none_or(|t| t.definition != trigger.definition) {
                let statement = StatementKind::CreateTrigger(Box::new(trigger.definition.clone()));
                self.r.later.push((Some(trigger.search_path.clone()), statement));
            }
            let old_comment = before.and_then(|t| t.comment.clone());
            self.comment(on_table(ObjectKind::Trigger, trigger_name, name), &old_comment, &trigger.comment);
        }
        for (policy_name, policy) in &old.policies {
            if new.policies.get(policy_name).is_none_or(|p| p.definition != policy.definition) {
                self.drop(Phase::Policies, on_table(ObjectKind::Policy, policy_name, name));
            }
        }
        for (policy_name, policy) in &new.policies {
            let before = old.policies.get(policy_name);
            if before.is_none_or(|p| p.definition != policy.definition) {
                let statement = StatementKind::CreatePolicy(Box::new(policy.definition.clone()));
                self.r.later.push((Some(policy.search_path.clone()), statement));
            }
            let old_comment = before.and_then(|p| p.comment.clone());
            self.comment(on_table(ObjectKind::Policy, policy_name, name), &old_comment, &policy.comment);
        }
    }

    // ----------------------------------------------------------------- views

    /// Views that changed are dropped and created again, and so are the
    /// views that use them, and the views on tables whose columns change.
    fn views(&mut self) {
        let (old, new) = (self.old, self.new);
        let mut recreate: BTreeSet<QualifiedName> = BTreeSet::new();
        // Tables whose columns are dropped or change type.
        let mut changed_tables: BTreeSet<String> = BTreeSet::new();
        for schema in old.schemas.values() {
            for table in schema.tables.values() {
                let Some(after) = new.table(&table.name.schema, &table.name.name) else { continue };
                let changed = table
                    .columns
                    .iter()
                    .any(|c| after.column(&c.name).is_none_or(|n| n.data_type != c.data_type));
                if changed {
                    changed_tables.insert(ident(&table.name.name).to_string());
                }
            }
        }
        let comparable = |view: &View| View {
            comment: None,
            triggers: BTreeMap::new(),
            search_path: if names_qualified(view) { vec![] } else { view.search_path.clone() },
            ..view.clone()
        };
        let mut old_views: Vec<&View> = old.schemas.values().flat_map(|s| s.views.values()).collect();
        old_views.sort_by_key(|v| v.order.0);
        let mut changed_names: BTreeSet<String> = changed_tables;
        for view in &old_views {
            let after = new.schemas.get(&view.name.schema).and_then(|s| s.views.get(&view.name.name));
            let changed = after.is_none_or(|a| comparable(a) != comparable(view));
            let uses_changed = query_words(view).iter().any(|word| changed_names.contains(word));
            if changed || uses_changed {
                changed_names.insert(ident(&view.name.name).to_string());
                if after.is_some() {
                    recreate.insert(view.name.clone());
                }
            }
        }
        // Drop in reverse order: views that use others first.
        for view in old_views.iter().rev() {
            let gone =
                new.schemas.get(&view.name.schema).and_then(|s| s.views.get(&view.name.name)).is_none();
            if gone || recreate.contains(&view.name) {
                let kind = if view.materialized { ObjectKind::MaterializedView } else { ObjectKind::View };
                // A dropped table or type can use the row type of a dropped
                // view, so it goes with them, in creation order.
                if gone && row_type_used(old, new, &view.name) {
                    self.dropped.push((view.order.0, named(kind, &view.name)));
                } else {
                    self.drop(Phase::Views, named(kind, &view.name));
                }
            }
        }
        for schema in new.schemas.values() {
            for view in schema.views.values() {
                let before = old.schemas.get(&view.name.schema).and_then(|s| s.views.get(&view.name.name));
                match before {
                    Some(before) if !recreate.contains(&view.name) => {
                        let kind =
                            if view.materialized { ObjectKind::MaterializedView } else { ObjectKind::View };
                        self.comment(named(kind, &view.name), &before.comment, &view.comment);
                    }
                    _ => {
                        self.select.views.insert(view.name.clone());
                    }
                }
            }
        }
    }

    // --------------------------------------------------------------- indexes

    fn indexes(&mut self, before: &Schema, after: &Schema) {
        for (name, index) in &after.indexes {
            // Indexes of recreated views and new tables are created with them.
            let table_new =
                self.select.views.contains(&index.table) || self.select.tables.contains(&index.table);
            match before.indexes.get(name) {
                Some(old) if old.definition == index.definition && !table_new => {
                    self.comment(named(ObjectKind::Index, &index.name), &old.comment, &index.comment);
                }
                Some(old) if !table_new => {
                    if self.old.table(&old.table.schema, &old.table.name).is_some() {
                        self.drop(Phase::Indexes, named(ObjectKind::Index, &old.name));
                    }
                    self.select.indexes.insert(index.name.clone());
                }
                _ => {
                    self.select.indexes.insert(index.name.clone());
                }
            }
        }
        for (name, index) in &before.indexes {
            if after.indexes.contains_key(name) {
                continue;
            }
            // Indexes go with their table, view or columns.
            let table_kept = self.new.table(&index.table.schema, &index.table.name);
            let columns_kept = table_kept.is_some_and(|t| {
                index
                    .definition
                    .elements
                    .iter()
                    .all(|e| expr::columns(&e.expr).iter().all(|c| t.column(c).is_some()))
            });
            let view_kept = self
                .new
                .schemas
                .get(&index.table.schema)
                .and_then(|s| s.views.get(&index.table.name))
                .is_some_and(|_| !self.select.views.contains(&index.table));
            if columns_kept || view_kept {
                self.drop(Phase::Indexes, named(ObjectKind::Index, &index.name));
            }
        }
    }
}

/// Whether a table or composite type that is dropped uses `name` as a type.
fn row_type_used(old: &Catalog, new: &Catalog, name: &QualifiedName) -> bool {
    let is_it = |data_type: &DataType| {
        let parts: Vec<&str> = data_type.name.0.iter().map(|i| i.name.as_str()).collect();
        parts == [name.schema.as_str(), name.name.as_str()]
    };
    old.schemas.values().any(|schema| {
        let tables = schema.tables.values().filter(|t| new.table(&t.name.schema, &t.name.name).is_none());
        let in_tables = tables.flat_map(|t| &t.columns).any(|c| is_it(&c.data_type));
        let in_types = schema.types.values().any(|t| match &t.kind {
            TypeKind::Composite(attributes) => attributes.iter().any(|a| is_it(&a.data_type)),
            _ => false,
        });
        in_tables || in_types
    })
}

/// The table a foreign key of `table` points to. Names in the model are
/// qualified; a bare one is in the table's schema.
fn referenced(table: &QualifiedName, target: &ObjectName) -> Option<QualifiedName> {
    match &target.0[..] {
        [schema, name] => Some(QualifiedName::new(schema.name.clone(), name.name.clone())),
        [name] => Some(QualifiedName::new(table.schema.clone(), name.name.clone())),
        _ => None,
    }
}

/// The columns a constraint is defined on.
fn constraint_columns(kind: &TableConstraintKind) -> Vec<String> {
    use crate::ast::ConstraintKey;
    match kind {
        TableConstraintKind::PrimaryKey { key: ConstraintKey::Columns { columns, .. }, .. }
        | TableConstraintKind::Unique { key: ConstraintKey::Columns { columns, .. }, .. }
        | TableConstraintKind::ForeignKey { columns, .. } => columns.iter().map(|c| c.name.clone()).collect(),
        TableConstraintKind::Check(expr) => expr::columns(expr),
        TableConstraintKind::Exclude { elements, .. } => {
            elements.iter().flat_map(|e| expr::columns(&e.element.expr)).collect()
        }
        _ => vec![],
    }
}

/// `ALTER SEQUENCE` options that turn `old` into `new`.
fn sequence_changes(old: &SequenceOptions, new: &SequenceOptions) -> Vec<SequenceOption> {
    let mut options = Vec::new();
    if old.data_type != new.data_type {
        let name = object_name(&QualifiedName::new("pg_catalog", new.data_type.clone()));
        let data_type = DataType {
            name,
            modifiers: vec![],
            interval_fields: None,
            array_dims: vec![],
            setof: false,
            column_type: false,
        };
        options.push(SequenceOption::As(data_type));
    }
    if old.increment != new.increment {
        options.push(SequenceOption::Increment(new.increment));
    }
    if old.min_value != new.min_value || old.data_type != new.data_type {
        options.push(SequenceOption::MinValue(Some(new.min_value)));
    }
    if old.max_value != new.max_value || old.data_type != new.data_type {
        options.push(SequenceOption::MaxValue(Some(new.max_value)));
    }
    if old.start != new.start {
        options.push(SequenceOption::Start(new.start));
    }
    if old.cache != new.cache {
        options.push(SequenceOption::Cache(new.cache));
    }
    if old.cycle != new.cycle {
        options.push(SequenceOption::Cycle(new.cycle));
    }
    if old.unlogged != new.unlogged {
        options.push(SequenceOption::Logged(!new.unlogged));
    }
    options
}
