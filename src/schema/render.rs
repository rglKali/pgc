//! Turns the catalog back into DDL.
//!
//! Objects are created in the order they were first created, so that each
//! one only refers to objects before it. Foreign keys, partition attachments,
//! sequence ownership and comments come at the end, when everything exists.

use super::names::{ident, object_name};
use super::*;
use crate::ast::{
    AlterColumnAction, AlterDomain, AlterDomainAction, AlterSequence, AlterTable, AlterTableAction,
    ColumnConstraint, ColumnConstraintKind, ColumnDef, Comment, CreateDomain, CreateExtension,
    CreateMaterializedView, CreateSchema, CreateSequence, CreateTable, CreateType, CreateView,
    FunctionReturns, Literal, ObjectKind, ObjectRef, PartitionOf, RoutineSignature, RowLevelSecurity,
    SequenceOption, SetVariable, Statement, StatementKind, TableConstraint, TableElement, TableOptions,
    TriggerSelector, TypeDefinition,
};
use crate::ast::{ConstraintKey, IndexOptions};

impl Catalog {
    /// DDL that creates the schema, in a working order.
    pub fn to_statements(&self) -> Vec<Statement> {
        let mut renderer = Renderer::default();
        renderer.add(self, &|_| true);
        let mut statements = renderer.finish();
        let granted = super::privileges::changes(&self.with_default_privileges(), self);
        statements.extend(granted.into_iter().map(|kind| Statement { kind, span: Default::default() }));
        statements
    }

    /// The schema as SQL, one statement per line or block.
    pub fn to_sql(&self) -> String {
        crate::to_sql(&self.to_statements())
    }
}

/// A statement, and the search path it needs, if it has expressions.
pub(super) type Item = (Option<Vec<String>>, StatementKind);

/// An object that can be rendered on its own, with what belongs to it:
/// a table comes with its constraints, triggers, policies and comments.
#[derive(Debug, Clone, Copy)]
pub(super) enum ObjectId<'a> {
    Extension(&'a str),
    Schema(&'a str),
    Type(&'a QualifiedName),
    /// The schema and the signature.
    Function(&'a str, &'a str),
    Sequence(&'a QualifiedName),
    Table(&'a QualifiedName),
    View(&'a QualifiedName),
    Index(&'a QualifiedName),
}

/// Statements sorted into the sections they are written in.
#[derive(Default)]
pub(super) struct Renderer {
    /// Statements that come before everything, such as drops in a migration.
    pub(super) first: Vec<Item>,
    /// Whether function bodies are created, which need checks turned off.
    functions: bool,
    /// Statements with their sort key: creation order, then a tie breaker.
    pub(super) created: Vec<((u64, u8), Item)>,
    pub(super) foreign_keys: Vec<Item>,
    attachments: Vec<Item>,
    /// `NOT NULL ... NOT VALID`, which must come after partitions are attached.
    not_valid: Vec<Item>,
    /// Which triggers fire, once partitions have their parent's triggers.
    pub(super) trigger_states: Vec<Item>,
    pub(super) later: Vec<Item>,
    pub(super) comments: Vec<Item>,
}

fn set_search_path(path: &[String]) -> StatementKind {
    let mut values: Vec<Literal> = path.iter().map(|name| Literal::String(name.clone())).collect();
    if values.is_empty() {
        values.push(Literal::String(String::new()));
    }
    StatementKind::Set(SetVariable { local: false, name: ObjectName(vec![ident("search_path")]), values })
}

pub(super) fn statement(kind: StatementKind) -> Statement {
    Statement { kind, span: Span::default() }
}

pub(super) fn alter_table(name: &QualifiedName, only: bool, action: AlterTableAction) -> StatementKind {
    StatementKind::AlterTable(AlterTable {
        kind: ObjectKind::Table,
        if_exists: false,
        only,
        name: object_name(name),
        actions: vec![action],
    })
}

pub(super) fn column_constraint(kind: ColumnConstraintKind) -> ColumnConstraint {
    ColumnConstraint { name: None, kind, attributes: ConstraintAttributes::default() }
}

impl Renderer {
    /// Adds the objects that `select` picks, from all of `catalog`.
    pub(super) fn add(&mut self, catalog: &Catalog, select: &dyn Fn(ObjectId) -> bool) {
        for extension in catalog.extensions.values().filter(|e| select(ObjectId::Extension(&e.name))) {
            let create = CreateExtension {
                if_not_exists: false,
                name: ident(&extension.name),
                schema: extension.schema.as_deref().map(ident),
                version: extension.version.clone(),
                cascade: false,
            };
            self.created.push(((extension.order.0, 0), (None, StatementKind::CreateExtension(create))));
            self.comment(ObjectKind::Extension, ObjectName(vec![ident(&extension.name)]), &extension.comment);
        }
        for schema in catalog.schemas.values() {
            if schema.name != "public" && select(ObjectId::Schema(&schema.name)) {
                let create = CreateSchema {
                    if_not_exists: false,
                    name: Some(ident(&schema.name)),
                    owner: None,
                    elements: vec![],
                };
                self.created.push(((schema.order.0, 0), (None, StatementKind::CreateSchema(create))));
            }
            if select(ObjectId::Schema(&schema.name)) {
                self.comment(ObjectKind::Schema, ObjectName(vec![ident(&schema.name)]), &schema.comment);
            }
            for user_type in schema.types.values().filter(|t| select(ObjectId::Type(&t.name))) {
                self.user_type(user_type);
            }
            let functions = schema.functions.values();
            for function in functions.filter(|f| select(ObjectId::Function(&schema.name, &f.signature))) {
                self.function(function, false);
            }
            for sequence in schema.sequences.values().filter(|s| select(ObjectId::Sequence(&s.name))) {
                self.sequence(catalog, sequence);
            }
            for table in schema.tables.values().filter(|t| select(ObjectId::Table(&t.name))) {
                self.table(catalog, table);
            }
            for view in schema.views.values().filter(|v| select(ObjectId::View(&v.name))) {
                self.view(view);
            }
            for index in schema.indexes.values().filter(|i| select(ObjectId::Index(&i.name))) {
                self.created.push((
                    (index.order.0, 3),
                    (
                        Some(index.search_path.clone()),
                        StatementKind::CreateIndex(Box::new(index.definition.clone())),
                    ),
                ));
                self.comment(ObjectKind::Index, object_name(&index.name), &index.comment);
            }
        }
    }

    /// The statements, in the order they can run in.
    pub(super) fn finish(mut self) -> Vec<Statement> {
        self.created.sort_by_key(|(key, _)| *key);
        let created = self.created.into_iter().map(|(_, item)| item);
        let all = self
            .first
            .into_iter()
            .chain(created)
            .chain(self.attachments)
            .chain(self.not_valid)
            .chain(self.foreign_keys)
            .chain(self.later)
            .chain(self.trigger_states)
            .chain(self.comments);
        // Expressions are kept as written, so they are created with the
        // search path they were written for.
        let mut current = vec!["public".to_string()];
        let mut statements = Vec::new();
        // Function bodies can use objects created after them, as `pg_dump`
        // knows too.
        if self.functions {
            let values = vec![Literal::String("false".into())];
            let name = ObjectName(vec![ident("check_function_bodies")]);
            statements.push(statement(StatementKind::Set(SetVariable { local: false, name, values })));
        }
        for (path, kind) in all {
            if let Some(path) = path
                && path != current
            {
                statements.push(statement(set_search_path(&path)));
                current = path;
            }
            statements.push(statement(kind));
        }
        statements
    }

    /// `CREATE [OR REPLACE] FUNCTION`, with its comment.
    pub(super) fn function(&mut self, function: &Function, or_replace: bool) {
        self.functions = true;
        let mut definition = function.definition.clone();
        definition.or_replace = or_replace;
        for param in &mut definition.params {
            param.data_type = display_type(&param.data_type);
        }
        definition.returns = match definition.returns {
            Some(FunctionReturns::Type(t)) => Some(FunctionReturns::Type(display_type(&t))),
            Some(FunctionReturns::Table(columns)) => Some(FunctionReturns::Table(
                columns.into_iter().map(|(name, t)| (name, display_type(&t))).collect(),
            )),
            None => None,
        };
        let item = (Some(function.search_path.clone()), StatementKind::CreateFunction(Box::new(definition)));
        self.created.push(((function.order.0, 1), item));
        if function.comment.is_some() {
            let object = routine_ref(function);
            self.comments
                .push((None, StatementKind::Comment(Comment { object, text: function.comment.clone() })));
        }
    }

    pub(super) fn comment(&mut self, kind: ObjectKind, name: ObjectName, text: &Option<String>) {
        if text.is_some() {
            let object = ObjectRef::Named { kind, name };
            self.comments.push((None, StatementKind::Comment(Comment { object, text: text.clone() })));
        }
    }

    pub(super) fn on_table_comment(
        &mut self,
        kind: ObjectKind,
        name: &str,
        table: &QualifiedName,
        text: &Option<String>,
    ) {
        if text.is_some() {
            let object = ObjectRef::OnTable { kind, name: ident(name), table: object_name(table) };
            self.comments.push((None, StatementKind::Comment(Comment { object, text: text.clone() })));
        }
    }

    pub(super) fn user_type(&mut self, user_type: &UserType) {
        let name = object_name(&user_type.name);
        let definition = match &user_type.kind {
            TypeKind::Enum(labels) => TypeDefinition::Enum(labels.clone()),
            TypeKind::Composite(attributes) => TypeDefinition::Composite(
                attributes
                    .iter()
                    .map(|a| CompositeAttribute { data_type: display_type(&a.data_type), ..a.clone() })
                    .collect(),
            ),
            TypeKind::Range(parameters) => TypeDefinition::Range(parameters.clone()),
            TypeKind::Base(parameters) => TypeDefinition::Base(parameters.clone()),
            TypeKind::Shell => TypeDefinition::Shell,
            TypeKind::Domain(domain) => {
                let mut constraints = Vec::new();
                if let Some(default) = &domain.default {
                    constraints.push(column_constraint(ColumnConstraintKind::Default(default.clone())));
                }
                if domain.not_null {
                    constraints.push(column_constraint(ColumnConstraintKind::NotNull));
                }
                for check in &domain.checks {
                    let constraint = ColumnConstraint {
                        name: Some(ident(&check.name)),
                        kind: ColumnConstraintKind::Check(check.expr.clone()),
                        attributes: ConstraintAttributes { not_valid: check.not_valid, ..Default::default() },
                    };
                    if check.not_valid {
                        // `NOT VALID` only means something when the domain exists.
                        let action = AlterDomainAction::AddConstraint(constraint);
                        let alter = AlterDomain { name: name.clone(), action };
                        self.later.push((
                            Some(user_type.search_path.clone()),
                            StatementKind::AlterDomain(Box::new(alter)),
                        ));
                    } else {
                        constraints.push(constraint);
                    }
                    if check.comment.is_some() {
                        let object =
                            ObjectRef::DomainConstraint { name: ident(&check.name), domain: name.clone() };
                        self.comments.push((
                            None,
                            StatementKind::Comment(Comment { object, text: check.comment.clone() }),
                        ));
                    }
                }
                let create = CreateDomain {
                    name: name.clone(),
                    data_type: display_type(&domain.data_type),
                    collation: domain.collation.clone(),
                    constraints,
                };
                self.created.push((
                    (user_type.order.0, 0),
                    (Some(user_type.search_path.clone()), StatementKind::CreateDomain(Box::new(create))),
                ));
                self.comment(ObjectKind::Domain, name, &user_type.comment);
                return;
            }
        };
        let create = CreateType { name: name.clone(), definition };
        self.created.push((
            (user_type.order.0, 0),
            (Some(user_type.search_path.clone()), StatementKind::CreateType(create)),
        ));
        self.comment(ObjectKind::Type, name, &user_type.comment);
    }

    pub(super) fn sequence(&mut self, catalog: &Catalog, sequence: &Sequence) {
        let create = CreateSequence {
            persistence: if sequence.options.unlogged {
                Persistence::Unlogged
            } else {
                Persistence::Permanent
            },
            if_not_exists: false,
            name: object_name(&sequence.name),
            options: sequence_options(&sequence.options),
        };
        // A sequence that a column default uses must exist before the table.
        let order = match &sequence.owned_by {
            Some((table, _)) => {
                catalog.table(&table.schema, &table.name).map_or(sequence.order.0, |t| t.order.0)
            }
            None => sequence.order.0,
        };
        self.created.push(((order, 0), (None, StatementKind::CreateSequence(create))));
        if let Some((table, column)) = &sequence.owned_by {
            let mut owner = object_name(table);
            owner.0.push(ident(column));
            let alter = AlterSequence {
                if_exists: false,
                name: object_name(&sequence.name),
                options: vec![SequenceOption::OwnedBy(Some(owner))],
            };
            self.later.push((None, StatementKind::AlterSequence(alter)));
        }
        self.comment(ObjectKind::Sequence, object_name(&sequence.name), &sequence.comment);
    }

    pub(super) fn table(&mut self, catalog: &Catalog, table: &Table) {
        let parent = table.partition_of.as_ref().and_then(|(parent, bound)| {
            let parent_table = catalog.table(&parent.schema, &parent.name)?;
            Some((parent_table, bound))
        });
        // Partitions are created with their parent when that makes the same
        // table, and attached at the end otherwise.
        let inline_parent =
            parent.filter(|(parent, _)| parent.order.0 < table.order.0 && same_as_inline(parent, table));

        // A single-column key with the name PostgreSQL would give it is
        // written on its column, as people write it.
        let plain = inline_parent.is_none() && table.of_type.is_none();
        let inline_key = |constraint: &Constraint| -> Option<(String, ColumnConstraintKind)> {
            if !plain || constraint.attributes != ConstraintAttributes::default() {
                return None;
            }
            let (key, kind, label) = match &constraint.kind {
                TableConstraintKind::PrimaryKey { key, index } if *index == IndexOptions::default() => {
                    (key, ColumnConstraintKind::PrimaryKey { index: index.clone() }, "pkey")
                }
                TableConstraintKind::Unique { nulls_not_distinct, key, index }
                    if *index == IndexOptions::default() =>
                {
                    let kind = ColumnConstraintKind::Unique {
                        nulls_not_distinct: *nulls_not_distinct,
                        index: index.clone(),
                    };
                    (key, kind, "key")
                }
                _ => return None,
            };
            let ConstraintKey::Columns { columns, without_overlaps: false } = key else { return None };
            let [column] = &columns[..] else { return None };
            let column_name = &column.name;
            let name2 = (label == "key").then_some(column_name.as_str());
            let default = super::names::make_object_name(&table.name.name, name2, label);
            let declared = table.column(column_name).is_some_and(|c| !c.inherited);
            (constraint.name == default && declared).then(|| (column_name.clone(), kind))
        };
        let inline: Vec<(String, ColumnConstraintKind)> =
            table.constraints.iter().filter_map(inline_key).collect();

        let mut elements = Vec::new();
        for column in &table.columns {
            if column.not_null_not_valid {
                self.not_valid_not_null(catalog, table, column);
            }
            self.column_settings(table, column);
            if column.inherited {
                self.inherited_column(catalog, table, column);
                // A `NOT NULL` that no parent gives it is a table constraint.
                let own = table.not_null_name(column);
                let from_a_parent = table.inherits.iter().any(|parent| {
                    catalog.table(&parent.schema, &parent.name).is_some_and(|parent| {
                        parent
                            .column(&column.name)
                            .is_some_and(|c| c.not_null && parent.not_null_name(c) == own)
                    })
                });
                if column.not_null
                    && !column.not_null_not_valid
                    && (!from_a_parent || column.not_null_declared)
                {
                    elements.push(TableElement::Constraint(TableConstraint {
                        name: column.not_null_name.as_deref().map(ident),
                        kind: TableConstraintKind::NotNull(ident(&column.name)),
                        attributes: ConstraintAttributes::default(),
                    }));
                }
                continue;
            }
            // Columns of a typed table come from the type.
            let from_type = table.of_type.as_ref().map(|_| super::apply::blank_column(column));
            let inherited =
                inline_parent.and_then(|(parent, _)| parent.column(&column.name)).or(from_type.as_ref());
            if let Some(mut element) = column_def(table, column, inherited) {
                for (_, kind) in inline.iter().filter(|(name, _)| *name == column.name) {
                    if matches!(kind, ColumnConstraintKind::PrimaryKey { .. })
                        && column.not_null_name.is_none()
                    {
                        // Implied by the key, with the same name.
                        element
                            .constraints
                            .retain(|c| !(c.kind == ColumnConstraintKind::NotNull && c.name.is_none()));
                    }
                    element.constraints.push(column_constraint(kind.clone()));
                }
                elements.push(TableElement::Column(element));
            }
        }
        for constraint in &table.constraints {
            if inline_key(constraint).is_some() {
                self.on_table_comment(
                    ObjectKind::Constraint,
                    &constraint.name,
                    &table.name,
                    &constraint.comment,
                );
                let index = QualifiedName::new(table.name.schema.clone(), constraint.name.clone());
                self.comment(ObjectKind::Index, object_name(&index), &constraint.index_comment);
                continue;
            }
            let element = TableConstraint {
                name: Some(ident(&constraint.name)),
                kind: constraint.kind.clone(),
                attributes: constraint.attributes.clone(),
            };
            // `NOT VALID` only means something when the table exists.
            if matches!(constraint.kind, TableConstraintKind::ForeignKey { .. })
                || constraint.attributes.not_valid
            {
                let action = AlterTableAction::AddConstraint(Box::new(element));
                self.foreign_keys.push((None, alter_table(&table.name, false, action)));
            } else {
                elements.push(TableElement::Constraint(element));
            }
            self.on_table_comment(ObjectKind::Constraint, &constraint.name, &table.name, &constraint.comment);
            let index = QualifiedName::new(table.name.schema.clone(), constraint.name.clone());
            self.comment(ObjectKind::Index, object_name(&index), &constraint.index_comment);
        }

        let create = CreateTable {
            persistence: table.persistence,
            if_not_exists: false,
            name: object_name(&table.name),
            elements,
            of_type: table.of_type.as_ref().map(object_name),
            partition_of: inline_parent.map(|(parent, bound)| PartitionOf {
                parent: object_name(&parent.name),
                bound: bound.clone(),
            }),
            inherits: table.inherits.iter().map(object_name).collect(),
            partition_by: table.partition_by.clone(),
            options: TableOptions {
                access_method: table.access_method.as_deref().map(ident),
                parameters: table.parameters.clone(),
                on_commit: None,
                tablespace: table.tablespace.as_deref().map(ident),
            },
        };
        self.created.push((
            (table.order.0, 1),
            (Some(table.search_path.clone()), StatementKind::CreateTable(Box::new(create))),
        ));

        if let Some((parent, bound)) = parent
            && inline_parent.is_none()
        {
            let action = AlterTableAction::AttachPartition {
                partition: object_name(&table.name),
                bound: Some(bound.clone()),
            };
            self.attachments
                .push((Some(table.search_path.clone()), alter_table(&parent.name, false, action)));
        }
        let mut actions = Vec::new();
        if table.row_level_security {
            actions.push(AlterTableAction::RowLevelSecurity(RowLevelSecurity::Enable));
        }
        if table.force_row_level_security {
            actions.push(AlterTableAction::RowLevelSecurity(RowLevelSecurity::Force));
        }
        if let Some(identity) = &table.replica_identity {
            actions.push(AlterTableAction::ReplicaIdentity(identity.clone()));
        }
        for action in actions {
            self.later.push((None, alter_table(&table.name, false, action)));
        }
        for trigger in table.triggers.values() {
            let path = Some(trigger.search_path.clone());
            self.later.push((path, StatementKind::CreateTrigger(Box::new(trigger.definition.clone()))));
            self.on_table_comment(ObjectKind::Trigger, &trigger.name, &table.name, &trigger.comment);
        }
        for (name, state) in &table.trigger_states {
            let action =
                AlterTableAction::Trigger { name: TriggerSelector::Name(ident(name)), state: *state };
            self.trigger_states.push((None, alter_table(&table.name, false, action)));
        }
        for policy in table.policies.values() {
            let path = Some(policy.search_path.clone());
            self.later.push((path, StatementKind::CreatePolicy(Box::new(policy.definition.clone()))));
            self.on_table_comment(ObjectKind::Policy, &policy.name, &table.name, &policy.comment);
        }
        self.comment(ObjectKind::Table, object_name(&table.name), &table.comment);
        for column in &table.columns {
            let mut name = object_name(&table.name);
            name.0.push(ident(&column.name));
            self.comment(ObjectKind::Column, name, &column.comment);
            if let Some(not_null) = table.not_null_name(column) {
                self.on_table_comment(
                    ObjectKind::Constraint,
                    &not_null,
                    &table.name,
                    &column.not_null_comment,
                );
            }
        }
    }

    /// Adds a `NOT NULL ... NOT VALID` constraint, unless the table gets it
    /// from its parent.
    fn not_valid_not_null(&mut self, catalog: &Catalog, table: &Table, column: &Column) {
        let name = table.not_null_name(column);
        let parents = table.partition_of.iter().map(|(parent, _)| parent).chain(&table.inherits);
        let from_parent =
            parents.filter_map(|parent| catalog.table(&parent.schema, &parent.name)).any(|parent| {
                parent
                    .column(&column.name)
                    .is_some_and(|c| c.not_null_not_valid && parent.not_null_name(c) == name)
            });
        if from_parent {
            return;
        }
        let constraint = TableConstraint {
            name: name.as_deref().map(ident),
            kind: TableConstraintKind::NotNull(ident(&column.name)),
            attributes: ConstraintAttributes { not_valid: true, ..ConstraintAttributes::default() },
        };
        let action = AlterTableAction::AddConstraint(Box::new(constraint));
        self.not_valid.push((None, alter_table(&table.name, false, action)));
    }

    /// Planner settings of a column, which `ALTER TABLE` sets.
    pub(super) fn column_settings(&mut self, table: &Table, column: &Column) {
        let mut actions = Vec::new();
        if let Some(target) = column.statistics {
            actions.push(AlterColumnAction::SetStatistics(Some(target)));
        }
        if !column.parameters.is_empty() {
            actions.push(AlterColumnAction::SetParameters(column.parameters.clone()));
        }
        for action in actions {
            let action = AlterTableAction::AlterColumn { name: ident(&column.name), action };
            self.later.push((None, alter_table(&table.name, true, action)));
        }
    }

    /// A column that comes from `INHERITS` is not declared, but can differ
    /// from the parent's column.
    fn inherited_column(&mut self, catalog: &Catalog, table: &Table, column: &Column) {
        let parent = table
            .inherits
            .iter()
            .find_map(|parent| catalog.table(&parent.schema, &parent.name)?.column(&column.name));
        let parent_default = parent.and_then(|c| c.default.as_ref());
        let mut actions = Vec::new();
        if column.default.as_ref() != parent_default {
            actions.push(match &column.default {
                Some(default) => AlterColumnAction::SetDefault(default.clone()),
                None => AlterColumnAction::DropDefault,
            });
        }
        for action in actions {
            let action = AlterTableAction::AlterColumn { name: ident(&column.name), action };
            self.later.push((Some(table.search_path.clone()), alter_table(&table.name, true, action)));
        }
    }

    pub(super) fn view(&mut self, view: &View) {
        let name = object_name(&view.name);
        let columns = view.columns.iter().map(|c| ident(c)).collect();
        let kind = if view.materialized {
            StatementKind::CreateMaterializedView(Box::new(CreateMaterializedView {
                if_not_exists: false,
                name: name.clone(),
                columns,
                options: TableOptions { parameters: view.parameters.clone(), ..TableOptions::default() },
                query: view.query.clone(),
                with_data: view.with_data,
            }))
        } else {
            StatementKind::CreateView(Box::new(CreateView {
                or_replace: false,
                persistence: Persistence::Permanent,
                recursive: false,
                name: name.clone(),
                columns,
                parameters: view.parameters.clone(),
                query: view.query.clone(),
                check_option: view.check_option,
            }))
        };
        self.created.push(((view.order.0, 2), (Some(view.search_path.clone()), kind)));
        for trigger in view.triggers.values() {
            let path = Some(trigger.search_path.clone());
            self.later.push((path, StatementKind::CreateTrigger(Box::new(trigger.definition.clone()))));
        }
        let kind = if view.materialized { ObjectKind::MaterializedView } else { ObjectKind::View };
        self.comment(kind, name, &view.comment);
    }
}

/// A column definition, or for a partition column, only what differs from
/// the parent's column, if anything.
pub(super) fn column_def(table: &Table, column: &Column, inherited: Option<&Column>) -> Option<ColumnDef> {
    let mut constraints = Vec::new();
    let not_null = column.not_null && !column.not_null_not_valid;
    // A parent's `NOT VALID` constraint is added after its partitions.
    let parent_not_null = inherited.is_some_and(|c| c.not_null && !c.not_null_not_valid);
    // Identity implies NOT NULL, unless the constraint has a name of its own.
    if not_null && (column.identity.is_none() || column.not_null_name.is_some()) && !parent_not_null {
        let mut not_null = column_constraint(ColumnConstraintKind::NotNull);
        not_null.name = column.not_null_name.as_deref().map(ident);
        constraints.push(not_null);
    }
    if let Some(default) = &column.default {
        constraints.push(column_constraint(ColumnConstraintKind::Default(default.clone())));
    }
    if let Some((expr, storage)) = &column.generated {
        constraints.push(column_constraint(ColumnConstraintKind::Generated {
            expr: expr.clone(),
            storage: *storage,
        }));
    }
    if let Some(identity) = &column.identity {
        let options = identity_options(table, column, identity);
        constraints
            .push(column_constraint(ColumnConstraintKind::Identity { always: identity.always, options }));
    }
    let def = ColumnDef {
        name: ident(&column.name),
        data_type: None,
        storage: column.storage.as_deref().map(ident),
        compression: column.compression.as_deref().map(ident),
        collation: column.collation.clone(),
        constraints,
    };
    match inherited {
        Some(_) if def.constraints.is_empty() && def.collation.is_none() => None,
        Some(_) => Some(def),
        None => Some(ColumnDef { data_type: Some(display_type(&column.data_type)), ..def }),
    }
}

/// Whether `CREATE TABLE ... PARTITION OF parent` makes this table: with
/// the parent's columns, in the same order, with the same `NOT NULL`
/// constraints.
fn same_as_inline(parent: &Table, table: &Table) -> bool {
    table.columns.len() == parent.columns.len()
        && table.columns.iter().zip(&parent.columns).all(|(column, from_parent)| {
            column.name == from_parent.name
                && column.data_type == from_parent.data_type
                && column.collation == from_parent.collation
                && (!from_parent.not_null
                    || from_parent.not_null_not_valid
                    || table.not_null_name(column) == parent.not_null_name(from_parent))
                && column.generated == from_parent.generated
                // A partition gets its parent's default, which ALTER would
                // have to drop again.
                && (column.default.is_some() || from_parent.default.is_none())
        })
}

/// Leaves out `pg_catalog.` where the printer would write it: PostgreSQL
/// searches `pg_catalog` first, so the plain name means the same type.
pub(super) fn display_type(data_type: &DataType) -> DataType {
    let mut data_type = data_type.clone();
    if let [schema, name] = &data_type.name.0[..]
        && *schema == "pg_catalog"
        && data_type.to_string().starts_with("pg_catalog.")
    {
        data_type.name = ObjectName(vec![name.clone()]);
    }
    data_type
}

/// The options that differ from the defaults for the sequence's type.
pub(super) fn sequence_options(options: &SequenceOptions) -> Vec<SequenceOption> {
    let defaults = SequenceOptions::defaults(&options.data_type, options.increment);
    let mut out = Vec::new();
    if options.data_type != "int8" {
        let name = object_name(&QualifiedName::new("pg_catalog", options.data_type.clone()));
        out.push(SequenceOption::As(crate::ast::DataType {
            name,
            modifiers: vec![],
            interval_fields: None,
            array_dims: vec![],
            setof: false,
            column_type: false,
        }));
    }
    if options.increment != 1 {
        out.push(SequenceOption::Increment(options.increment));
    }
    if options.min_value != defaults.min_value {
        out.push(SequenceOption::MinValue(Some(options.min_value)));
    }
    if options.max_value != defaults.max_value {
        out.push(SequenceOption::MaxValue(Some(options.max_value)));
    }
    let default_start = if options.increment > 0 { options.min_value } else { options.max_value };
    if options.start != default_start {
        out.push(SequenceOption::Start(options.start));
    }
    if options.cache != 1 {
        out.push(SequenceOption::Cache(options.cache));
    }
    if options.cycle {
        out.push(SequenceOption::Cycle(true));
    }
    out
}

/// The options of an identity column's sequence that differ from what
/// PostgreSQL would choose.
pub(super) fn identity_options(table: &Table, column: &Column, identity: &Identity) -> Vec<SequenceOption> {
    let mut options = sequence_options(&identity.options);
    options.retain(|option| !matches!(option, SequenceOption::As(_)));
    if identity.options.unlogged != (table.persistence == Persistence::Unlogged) {
        options.push(SequenceOption::Logged(!identity.options.unlogged));
    }
    let default_name = names::choose_name(&table.name.name, Some(&column.name), "seq", |_| false);
    if identity.sequence != QualifiedName::new(table.name.schema.clone(), default_name) {
        options.insert(0, SequenceOption::SequenceName(object_name(&identity.sequence)));
    }
    options
}

/// The function, as `DROP` and `COMMENT` name it.
pub(super) fn routine_ref(function: &Function) -> ObjectRef {
    let mut params = function.definition.params.clone();
    for param in &mut params {
        param.default = None;
        param.data_type = display_type(&param.data_type);
    }
    let kind = if function.definition.procedure { ObjectKind::Procedure } else { ObjectKind::Function };
    ObjectRef::Routine {
        kind,
        signature: RoutineSignature { name: function.definition.name.clone(), params: Some(params) },
    }
}
