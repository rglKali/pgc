//! Applying statements to the catalog.

use std::collections::BTreeMap;

use super::builtin_types::BUILTIN_TYPES;
use super::names::{choose_name, ident, join_columns, object_name, truncate};
use super::privileges::{self, AclKind};
use super::*;
use crate::ast::{
    AlterColumnAction, AlterDomainAction, AlterObjectAction, AlterTableAction, AlterTypeAction,
    ColumnConstraint, ColumnConstraintKind, ColumnDef, ConstraintKey, CreateDomain, CreateExtension,
    CreateFunction, CreateIndex, CreateMaterializedView, CreatePolicy, CreateSequence, CreateTable,
    CreateTrigger, CreateType, CreateView, EnumPosition, ExprKind, FunctionParam, FunctionReturns, Ident,
    IndexElement, Literal, NullsOrder, ObjectKind, ObjectRef, ParamMode, Role, SelectItem, SequenceOption,
    SetExpr, SortDirection, Statement, StatementKind, TableConstraint, TableElement, TypeDefinition,
};
use crate::ast::{GrantTarget, Privileges};

type R<T> = Result<T, SchemaError>;

impl Catalog {
    /// Applies one statement. Statements that do not describe the schema,
    /// such as `INSERT`, are ignored with a note.
    ///
    /// On error, the statement may have been partly applied.
    pub fn apply(&mut self, statement: &Statement) -> Result<Vec<Note>, SchemaError> {
        let mut applier = Applier { catalog: self, span: statement.span, notes: vec![] };
        applier.statement(&statement.kind)?;
        Ok(applier.notes)
    }

    /// Applies statements in order, stopping at the first error.
    pub fn apply_all<'a>(
        &mut self,
        statements: impl IntoIterator<Item = &'a Statement>,
    ) -> Result<Vec<Note>, SchemaError> {
        let mut notes = Vec::new();
        for statement in statements {
            notes.extend(self.apply(statement)?);
        }
        Ok(notes)
    }

    fn schema_mut(&mut self, name: &str) -> &mut Schema {
        self.schemas.get_mut(name).expect("the caller checked that the schema exists")
    }

    fn table_mut(&mut self, name: &QualifiedName) -> &mut Table {
        self.schema_mut(&name.schema)
            .tables
            .get_mut(&name.name)
            .expect("the caller checked that the table exists")
    }

    /// Whether the name is used by a table, view, sequence, index or composite
    /// type, which share one namespace.
    fn relation_taken(&self, name: &QualifiedName) -> bool {
        let Some(schema) = self.schemas.get(&name.schema) else { return false };
        let n = &name.name;
        schema.tables.contains_key(n)
            || schema.views.contains_key(n)
            || schema.sequences.contains_key(n)
            || schema.indexes.contains_key(n)
            || matches!(schema.types.get(n), Some(UserType { kind: TypeKind::Composite(_), .. }))
            || schema.tables.values().any(|table| {
                let identity = table.columns.iter().filter_map(|c| c.identity.as_ref());
                identity.into_iter().any(|identity| identity.sequence == *name)
                    || table.constraints.iter().any(|c| c.name == *n && has_index(&c.kind))
            })
    }

    /// Whether a constraint of that name exists anywhere in the schema, which
    /// is what PostgreSQL avoids when it names constraints.
    fn constraint_taken(&self, schema: &str, name: &str) -> bool {
        let Some(schema) = self.schemas.get(schema) else { return false };
        let in_tables = schema.tables.values().flat_map(|t| &t.constraints).any(|c| c.name == name);
        let in_domains = schema.types.values().any(|t| match &t.kind {
            TypeKind::Domain(domain) => domain.checks.iter().any(|check| check.name == name),
            _ => false,
        });
        in_tables || in_domains
    }
}

/// Constraints that are backed by an index.
fn has_index(kind: &TableConstraintKind) -> bool {
    matches!(
        kind,
        TableConstraintKind::PrimaryKey { .. }
            | TableConstraintKind::Unique { .. }
            | TableConstraintKind::Exclude { .. }
    )
}

fn span_of(name: &ObjectName) -> Span {
    match (name.0.first(), name.0.last()) {
        (Some(first), Some(last)) => Span { start: first.span.start, end: last.span.end },
        _ => Span::default(),
    }
}

/// A constraint waiting for its table to be complete.
struct Pending {
    name: Option<Ident>,
    kind: TableConstraintKind,
    attributes: ConstraintAttributes,
}

/// An object that has privileges, found by `GRANT` or `REVOKE`.
enum Slot {
    Schema(String),
    Table(QualifiedName),
    View(QualifiedName),
    Sequence(QualifiedName),
    /// The sequence of an identity column: the table and the column.
    Identity(QualifiedName, String),
    /// The schema and the signature.
    Function(String, String),
    Type(QualifiedName),
}

/// Changes to other objects that follow from an `ALTER TABLE`.
enum Effect {
    DropColumn(String),
    RenameColumn(String, String),
    RemoveIndex(QualifiedName),
}

struct Applier<'a> {
    catalog: &'a mut Catalog,
    /// Where errors and notes point to by default.
    span: Span,
    notes: Vec<Note>,
}

impl Applier<'_> {
    // ----------------------------------------------------------- diagnostics

    fn err<T>(&self, message: impl Into<String>) -> R<T> {
        Err(SchemaError { message: message.into(), span: self.span })
    }

    fn err_at<T>(&self, span: Span, message: impl Into<String>) -> R<T> {
        let span = if span == Span::default() { self.span } else { span };
        Err(SchemaError { message: message.into(), span })
    }

    fn note(&mut self, kind: NoteKind, message: impl Into<String>) {
        self.notes.push(Note { kind, message: message.into(), span: self.span });
    }

    fn ignore(&mut self, reason: &str) {
        self.note(NoteKind::Ignored, reason);
    }

    fn warn(&mut self, message: impl Into<String>) {
        self.note(NoteKind::Warning, message);
    }

    fn order(&mut self) -> Order {
        self.catalog.next_order()
    }

    // ----------------------------------------------------------------- names

    /// Where a new object goes: its schema and its name.
    fn new_name(&self, name: &ObjectName) -> R<QualifiedName> {
        let span = span_of(name);
        match &name.0[..] {
            [object] => match self.catalog.search_path.iter().find(|s| self.catalog.schemas.contains_key(*s))
            {
                Some(schema) => Ok(QualifiedName::new(schema.clone(), truncate(&object.name))),
                None => self.err_at(span, "no schema to create this in: the search_path is empty"),
            },
            [schema, object] => {
                if !self.catalog.schemas.contains_key(&schema.name) {
                    return self.err_at(schema.span, format!("schema {schema} does not exist"));
                }
                Ok(QualifiedName::new(schema.name.clone(), truncate(&object.name)))
            }
            _ => self.err_at(span, "names can have at most two parts: schema and object"),
        }
    }

    /// Finds an existing object, following the search path for unqualified names.
    fn find<T>(
        &self,
        name: &ObjectName,
        map: impl Fn(&Schema) -> &BTreeMap<String, T>,
    ) -> Option<QualifiedName> {
        let exists = |schema: &str, object: &str| {
            self.catalog.schemas.get(schema).is_some_and(|s| map(s).contains_key(object))
        };
        match &name.0[..] {
            [object] => {
                let object = truncate(&object.name);
                let schema = self.catalog.search_path.iter().find(|schema| exists(schema, &object))?;
                Some(QualifiedName::new(schema.clone(), object))
            }
            [schema, object] => {
                let object = truncate(&object.name);
                exists(&schema.name, &object).then(|| QualifiedName::new(schema.name.clone(), object))
            }
            _ => None,
        }
    }

    fn require<T>(
        &self,
        name: &ObjectName,
        what: &str,
        map: impl Fn(&Schema) -> &BTreeMap<String, T>,
    ) -> R<QualifiedName> {
        match self.find(name, map) {
            Some(found) => Ok(found),
            None => self.err_at(span_of(name), format!("{what} {name} does not exist")),
        }
    }

    fn table(&self, name: &QualifiedName) -> &Table {
        &self.catalog.schemas[&name.schema].tables[&name.name]
    }

    /// Qualifies a type name, and makes the spelling of arrays canonical.
    fn resolve_type(&mut self, data_type: &DataType) -> DataType {
        let mut data_type = data_type.clone();
        if !data_type.array_dims.is_empty() {
            // PostgreSQL ignores array sizes and dimensions.
            data_type.array_dims = vec![None];
        }
        if data_type.column_type || data_type.name.0.len() != 1 {
            return data_type;
        }
        let found = self
            .find(&data_type.name, |s| &s.types)
            .or_else(|| self.find(&data_type.name, |s| &s.tables))
            .or_else(|| self.find(&data_type.name, |s| &s.views));
        let name = data_type.name.0[0].name.clone();
        if let Some(found) = found {
            data_type.name = object_name(&found);
        } else if BUILTIN_TYPES.binary_search(&name.as_str()).is_ok() {
            data_type.name = object_name(&QualifiedName::new("pg_catalog", name));
        } else if let Some(schema) = self.catalog.extension_type_schema(&name) {
            // As pg_dump writes it: qualified with the extension's schema.
            data_type.name = object_name(&QualifiedName::new(schema, name));
        } else if let Some(extension) = super::extensions::with_type(&name) {
            self.warn(format!(
                "type {name} comes from the {} extension, which the schema does not create: add `{}` \
                 before it",
                extension.name,
                super::extensions::create_statement(extension.name)
            ));
        } else {
            self.warn(format!(
                "type {} is not defined here, so it is kept as written: pgc does not know it, nor an \
                 extension that adds it",
                data_type.name
            ));
        }
        data_type
    }

    // ------------------------------------------------------------ statements

    fn statement(&mut self, kind: &StatementKind) -> R<()> {
        match kind {
            StatementKind::CreateSchema(create) => self.create_schema(create),
            StatementKind::CreateExtension(create) => self.create_extension(create),
            StatementKind::CreateTable(create) => self.create_table(create),
            StatementKind::CreateIndex(create) => self.create_index(create),
            StatementKind::CreateView(create) => self.create_view(create),
            StatementKind::CreateMaterializedView(create) => self.create_materialized_view(create),
            StatementKind::CreateSequence(create) => self.create_sequence(create),
            StatementKind::CreateType(create) => self.create_type(create),
            StatementKind::CreateDomain(create) => self.create_domain(create),
            StatementKind::CreateFunction(create) => self.create_function(create),
            StatementKind::CreateTrigger(create) => self.create_trigger(create),
            StatementKind::CreatePolicy(create) => self.create_policy(create),
            StatementKind::AlterTable(alter) => self.alter_table(alter),
            StatementKind::AlterSequence(alter) => self.alter_sequence(alter),
            StatementKind::AlterType(alter) => self.alter_type(alter),
            StatementKind::AlterDomain(alter) => self.alter_domain(alter),
            StatementKind::AlterPolicy(alter) => self.alter_policy(alter),
            StatementKind::AlterObject(alter) => self.alter_object(alter),
            StatementKind::Drop(drop) => drop.objects.iter().try_for_each(|object| self.drop(object, drop)),
            StatementKind::Comment(comment) => self.comment(&comment.object, comment.text.clone()),
            StatementKind::CreateTableAs(_) => {
                self.err("CREATE TABLE AS is not supported by the schema model: it would need type inference")
            }
            StatementKind::Grant(grant) => self.grant(grant),
            StatementKind::Revoke(revoke) => self.revoke(revoke),
            StatementKind::AlterDefaultPrivileges(_) => {
                self.ignore(
                    "default privileges are not part of the schema model: grant on each object instead",
                );
                Ok(())
            }
            StatementKind::Set(set) => {
                if set.name.0.len() == 1 && set.name.0[0] == "search_path" {
                    // Each value is one name, exactly: bare words were folded to
                    // lower case by the parser.
                    let names = set.values.iter().map(|value| match value {
                        Literal::String(text) => text.clone(),
                        other => other.to_string(),
                    });
                    let names = names.collect::<Vec<_>>();
                    // `SET search_path TO DEFAULT` and `RESET search_path`
                    let names =
                        if set.values.is_empty() { vec!["$user".into(), "public".into()] } else { names };
                    self.set_search_path(names);
                } else {
                    self.ignore("session settings are not part of the schema model");
                }
                Ok(())
            }
            StatementKind::Query(query) => {
                match search_path_config(query) {
                    Some(path) => self.set_search_path(split_search_path(&path)),
                    None => self.ignore("queries do not change the schema"),
                }
                Ok(())
            }
            StatementKind::Insert(_)
            | StatementKind::Update(_)
            | StatementKind::Delete(_)
            | StatementKind::Merge(_)
            | StatementKind::Truncate(_) => {
                self.ignore("data changes are not part of the schema model");
                Ok(())
            }
            StatementKind::Notify(_) | StatementKind::Listen(_) | StatementKind::Unlisten(_) => {
                self.ignore("notifications are not part of the schema model");
                Ok(())
            }
            StatementKind::Do(_) => {
                self.warn("DO blocks are not run, so any objects they create are missing");
                Ok(())
            }
            StatementKind::Begin | StatementKind::Commit | StatementKind::Rollback => Ok(()),
        }
    }

    fn set_search_path(&mut self, mut names: Vec<String>) {
        // `$user` is a schema named after the role, which the model has no
        // notion of; an empty name matches nothing.
        names.retain(|name| !name.is_empty() && name != "$user");
        self.catalog.search_path = names;
    }

    fn path(&self) -> Vec<String> {
        self.catalog.search_path.clone()
    }

    // ---------------------------------------------------- schemas, extensions

    fn create_schema(&mut self, create: &ast::CreateSchema) -> R<()> {
        let name = match (&create.name, &create.owner) {
            (Some(name), _) => name.name.clone(),
            (None, Some(Role::Name(owner))) => owner.name.clone(),
            _ => return self.err("a schema needs a name"),
        };
        let name = truncate(&name);
        if self.catalog.schemas.contains_key(&name) {
            if create.if_not_exists {
                self.ignore("the schema already exists");
                return Ok(());
            }
            let span = create.name.as_ref().map_or(self.span, |n| n.span);
            return self.err_at(span, format!("schema {} already exists", ident(&name)));
        }
        let schema = self.catalog.new_schema(name.clone());
        self.catalog.schemas.insert(name.clone(), schema);
        if create.owner.is_some() {
            self.ignore("ownership is not part of the schema model");
        }

        // Nested statements create their objects in the new schema.
        let search_path = std::mem::replace(&mut self.catalog.search_path, vec![name]);
        let result = create.elements.iter().try_for_each(|element| {
            self.span = element.span;
            self.statement(&element.kind)
        });
        self.catalog.search_path = search_path;
        result
    }

    fn create_extension(&mut self, create: &CreateExtension) -> R<()> {
        let name = create.name.name.clone();
        if self.catalog.extensions.contains_key(&name) {
            if create.if_not_exists {
                self.ignore("the extension already exists");
                return Ok(());
            }
            return self.err_at(create.name.span, format!("extension {} already exists", create.name));
        }
        let schema = create.schema.as_ref().map(|s| s.name.clone());
        let installed_in = match &schema {
            Some(schema) if !self.catalog.schemas.contains_key(schema) => {
                return self.err_at(create.name.span, format!("schema {schema} does not exist"));
            }
            Some(schema) => schema.clone(),
            None => match self.catalog.search_path.iter().find(|s| self.catalog.schemas.contains_key(*s)) {
                Some(schema) => schema.clone(),
                None => return self.err("no schema to create this in: the search_path is empty"),
            },
        };
        let extension = Extension {
            name: name.clone(),
            schema,
            installed_in,
            version: create.version.clone(),
            comment: None,
            order: self.order(),
        };
        self.catalog.extensions.insert(name, extension);
        Ok(())
    }

    // ---------------------------------------------------------------- tables

    fn create_table(&mut self, create: &CreateTable) -> R<()> {
        if create.persistence == Persistence::Temporary {
            return self.err("temporary tables are not part of a schema");
        }
        let name = self.new_name(&create.name)?;
        if self.catalog.relation_taken(&name) {
            if create.if_not_exists {
                self.ignore("the table already exists");
                return Ok(());
            }
            return self.err_at(span_of(&create.name), format!("relation {name} already exists"));
        }
        let mut table = Table {
            name: name.clone(),
            acl: Acl::new(),
            persistence: create.persistence,
            of_type: None,
            columns: vec![],
            constraints: vec![],
            partition_by: None,
            partition_of: None,
            inherits: vec![],
            access_method: create.options.access_method.as_ref().map(|m| m.name.clone()),
            parameters: create.options.parameters.clone(),
            tablespace: create.options.tablespace.as_ref().map(|t| t.name.clone()),
            row_level_security: false,
            force_row_level_security: false,
            replica_identity: None,
            triggers: BTreeMap::new(),
            trigger_states: BTreeMap::new(),
            policies: BTreeMap::new(),
            search_path: self.path(),
            comment: None,
            order: self.order(),
        };
        if create.options.on_commit.is_some() {
            return self.err("ON COMMIT is only for temporary tables");
        }

        if let Some(of_type) = &create.of_type {
            let found = self.require(of_type, "type", |s| &s.types)?;
            let TypeKind::Composite(attributes) =
                &self.catalog.schemas[&found.schema].types[&found.name].kind
            else {
                return self.err_at(span_of(of_type), format!("type {found} is not a composite type"));
            };
            table.columns =
                attributes.iter().map(|a| new_column(a.name.name.clone(), a.data_type.clone())).collect();
            table.of_type = Some(found);
        }
        if let Some(partition_of) = &create.partition_of {
            let parent = self.require(&partition_of.parent, "table", |s| &s.tables)?;
            table.columns = self.inherited_columns(&parent, false);
            table.partition_of = Some((parent, partition_of.bound.clone()));
        }
        for parent in &create.inherits {
            let parent = self.require(parent, "table", |s| &s.tables)?;
            for column in self.inherited_columns(&parent, true) {
                match table.columns.iter_mut().find(|c| c.name == column.name) {
                    Some(existing) if existing.data_type != column.data_type => {
                        return self
                            .err(format!("inherited column {} has a type conflict", ident(&column.name)));
                    }
                    Some(existing) => {
                        if column.not_null && !existing.not_null {
                            existing.not_null = true;
                            existing.not_null_name = column.not_null_name;
                        }
                    }
                    None => table.columns.push(column),
                }
            }
            table.inherits.push(parent);
        }

        let mut pending = Vec::new();
        for element in &create.elements {
            match element {
                TableElement::Column(column) => self.column(&mut table, column, &mut pending, true)?,
                TableElement::Constraint(constraint) => pending.push(pending_from(constraint)),
                TableElement::Like { table: source, options } => self.like(&mut table, source, options)?,
            }
        }
        // `NOT NULL col` in the table, for an inherited column, takes the
        // table's name rather than the parent's.
        let unnamed: Vec<String> = pending
            .iter()
            .filter_map(|p| match (&p.kind, &p.name) {
                (TableConstraintKind::NotNull(column), None) => Some(truncate(&column.name)),
                _ => None,
            })
            .collect();
        for constraint in pending {
            self.add_constraint(&mut table, constraint, &mut vec![])?;
        }
        for column in table.columns.iter_mut().filter(|c| c.inherited && unnamed.contains(&c.name)) {
            column.not_null_name = None;
        }

        if let Some(partition_by) = &create.partition_by {
            for key in &partition_by.keys {
                self.check_columns_exist(&table, &expr::columns(&key.expr), key.expr.span)?;
            }
            table.partition_by = Some(partition_by.clone());
        }
        table.tidy();
        self.catalog.schema_mut(&name.schema).tables.insert(name.name.clone(), table);
        Ok(())
    }

    /// The columns a partition or child table gets from its parent.
    fn inherited_columns(&self, parent: &QualifiedName, inherited: bool) -> Vec<Column> {
        let parent = self.table(parent);
        parent.columns.iter().map(|column| inherit_column(parent, column, inherited)).collect()
    }

    fn like(&mut self, table: &mut Table, source: &ObjectName, options: &[ast::LikeOption]) -> R<()> {
        use ast::LikeProperty::*;
        let found = self.require(source, "table", |s| &s.tables)?;
        let source = self.table(&found).clone();
        let mut including = Vec::new();
        for option in options {
            let all = [
                Comments,
                Compression,
                Constraints,
                Defaults,
                Generated,
                Identity,
                Indexes,
                Statistics,
                Storage,
            ];
            let properties =
                if option.property == All { &all[..] } else { std::slice::from_ref(&option.property) };
            for property in properties {
                including.retain(|p| p != property);
                if option.including {
                    including.push(*property);
                }
            }
        }
        let has = |property| including.contains(&property);
        for column in &source.columns {
            if table.columns.iter().any(|c| c.name == column.name) {
                return self.err(format!("column {} specified more than once", ident(&column.name)));
            }
            let mut copy = new_column(column.name.clone(), column.data_type.clone());
            copy.collation = column.collation.clone();
            copy.not_null = column.not_null;
            if has(Defaults) {
                copy.default = column.default.clone();
            }
            if has(Generated) {
                copy.generated = column.generated.clone();
            }
            if has(Identity)
                && let Some(identity) = &column.identity
            {
                let sequence = self.identity_sequence_name(table, &column.name, &[]);
                copy.identity = Some(super::Identity { sequence, acl: Acl::new(), ..identity.clone() });
            }
            if has(Storage) {
                copy.storage = column.storage.clone();
            }
            if has(Compression) {
                copy.compression = column.compression.clone();
            }
            if has(Comments) {
                copy.comment = column.comment.clone();
            }
            table.columns.push(copy);
        }
        if has(Constraints) {
            for constraint in &source.constraints {
                if let TableConstraintKind::Check(_) = constraint.kind {
                    let pending = Pending {
                        name: None,
                        kind: constraint.kind.clone(),
                        attributes: constraint.attributes.clone(),
                    };
                    self.add_constraint(table, pending, &mut vec![])?;
                }
            }
        }
        if has(Indexes) {
            self.warn(
                "LIKE ... INCLUDING INDEXES is not supported by the schema model; the indexes are missing",
            );
        }
        Ok(())
    }

    /// Adds a column, or with `allow_typeless`, also adds constraints to an
    /// existing one, as in partitions.
    fn column(
        &mut self,
        table: &mut Table,
        def: &ColumnDef,
        pending: &mut Vec<Pending>,
        allow_typeless: bool,
    ) -> R<()> {
        let name = truncate(&def.name.name);
        let existing = table.columns.iter().position(|c| c.name == name);
        let mut was_inherited = false;
        let index = match (&def.data_type, existing) {
            (None, Some(index)) if allow_typeless => index,
            (None, _) => return self.err_at(def.name.span, format!("column {} does not exist", def.name)),
            (Some(data_type), existing) => {
                let (data_type, serial) = self.column_type(data_type);
                let index = match existing {
                    // A child table can declare an inherited column too.
                    Some(index)
                        if table.columns[index].inherited && table.columns[index].data_type == data_type =>
                    {
                        table.columns[index].inherited = false;
                        was_inherited = true;
                        index
                    }
                    Some(_) => {
                        return self
                            .err_at(def.name.span, format!("column {} specified more than once", def.name));
                    }
                    None => {
                        table.columns.push(new_column(name.clone(), data_type));
                        table.columns.len() - 1
                    }
                };
                if let Some(int_type) = serial {
                    self.serial(table, index, int_type)?;
                }
                index
            }
        };

        let column = &mut table.columns[index];
        column.storage = def.storage.as_ref().map(|s| s.name.clone()).or(column.storage.take());
        column.compression = def.compression.as_ref().map(|s| s.name.clone()).or(column.compression.take());
        if def.collation.is_some() {
            column.collation = def.collation.clone();
        }
        for constraint in &def.constraints {
            let column = &mut table.columns[index];
            let attributes = normalize_attributes(&constraint.attributes);
            let key = || ConstraintKey::Columns { columns: vec![ident(&name)], without_overlaps: false };
            let kind = match &constraint.kind {
                ColumnConstraintKind::NotNull => {
                    column.not_null = true;
                    if let Some(name) = &constraint.name {
                        column.not_null_name = Some(truncate(&name.name));
                    } else if was_inherited {
                        // Declared by the child, it takes the child's name,
                        // not its parent's.
                        column.not_null_name = None;
                    }
                    continue;
                }
                ColumnConstraintKind::Null => {
                    column.not_null = false;
                    continue;
                }
                ColumnConstraintKind::Default(value) => {
                    let column_type = column.data_type.clone();
                    table.columns[index].default = Some(self.plain_default(value, &column_type));
                    continue;
                }
                ColumnConstraintKind::Generated { expr, storage } => {
                    column.generated = Some((expr.clone(), *storage));
                    continue;
                }
                ColumnConstraintKind::Identity { always, options } => {
                    let int_type = self.sequence_type_name(&table.columns[index].data_type);
                    let Some(int_type) = int_type else {
                        return self.err("identity columns must be smallint, integer or bigint");
                    };
                    let sequence = self.identity_sequence_name(table, &name, options);
                    let options = self.identity_options(table, &int_type, options)?;
                    let column = &mut table.columns[index];
                    column.identity = Some(Identity { always: *always, sequence, options, acl: Acl::new() });
                    column.not_null = true;
                    continue;
                }
                ColumnConstraintKind::Check(expr) => TableConstraintKind::Check(expr.clone()),
                ColumnConstraintKind::Unique { nulls_not_distinct, index } => TableConstraintKind::Unique {
                    nulls_not_distinct: *nulls_not_distinct,
                    key: key(),
                    index: index.clone(),
                },
                ColumnConstraintKind::PrimaryKey { index } => {
                    TableConstraintKind::PrimaryKey { key: key(), index: index.clone() }
                }
                ColumnConstraintKind::References(target) => TableConstraintKind::ForeignKey {
                    columns: vec![ident(&name)],
                    period: false,
                    target: target.clone(),
                },
            };
            pending.push(Pending { name: constraint.name.clone(), kind, attributes });
        }
        Ok(())
    }

    /// Resolves a column type; for `serial` and friends, also returns the
    /// integer type to create a sequence of.
    /// A default without a cast of a string to the column's own type, which
    /// changes nothing: `'en'::lang` on a `lang` column is `'en'`. PostgreSQL
    /// adds such casts, so pg_dump has them where the SQL that made the
    /// column may not.
    /// Qualifies calls to the functions of extensions that the schema creates
    /// with the extension's schema, as pg_dump writes them: so that the
    /// files and a dump compare equal.
    fn qualify_extension_names(&self, expr: &mut Expr) {
        expr::walk_mut(expr, &mut |expr| {
            if let ExprKind::Function(call) = &mut expr.kind
                && let [name] = &call.name.0[..]
                && let Some(known) = super::extensions::with_function(&name.name)
                && let Some(extension) = self.catalog.extensions.get(known.name)
            {
                call.name =
                    object_name(&QualifiedName::new(extension.installed_in.clone(), name.name.clone()));
            }
        });
    }

    fn plain_default(&mut self, value: &Expr, column_type: &DataType) -> Expr {
        if let ExprKind::Cast { expr, data_type } = &value.kind
            && matches!(expr.kind, ExprKind::Literal(ast::Literal::String(_)))
        {
            let cast = self.resolve_type(data_type);
            if cast.name == column_type.name && cast.array_dims.len() == column_type.array_dims.len() {
                return (**expr).clone();
            }
        }
        let mut value = value.clone();
        self.qualify_extension_names(&mut value);
        value
    }

    fn column_type(&mut self, data_type: &DataType) -> (DataType, Option<&'static str>) {
        let plain = data_type.modifiers.is_empty() && data_type.array_dims.is_empty() && !data_type.setof;
        if let [name] = &data_type.name.0[..]
            && plain
        {
            let int_type = match &name.name[..] {
                "smallserial" | "serial2" => Some("int2"),
                "serial" | "serial4" => Some("int4"),
                "bigserial" | "serial8" => Some("int8"),
                _ => None,
            };
            if let Some(int_type) = int_type {
                let name = object_name(&QualifiedName::new("pg_catalog", int_type));
                return (DataType { name, ..data_type.clone() }, Some(int_type));
            }
        }
        (self.resolve_type(data_type), None)
    }

    /// Creates the sequence behind a `serial` column, as PostgreSQL does.
    fn serial(&mut self, table: &mut Table, index: usize, int_type: &str) -> R<()> {
        let column = &table.columns[index].name;
        let schema = table.name.schema.clone();
        let sequence = choose_name(&table.name.name, Some(column), "seq", |name| {
            self.catalog.relation_taken(&QualifiedName::new(&schema, name))
                || table.columns.iter().filter_map(|c| c.identity.as_ref()).any(|i| i.sequence.name == name)
        });
        let sequence = QualifiedName::new(schema.clone(), sequence);
        let default = format!("nextval({}::regclass)", Literal::String(sequence.to_string()));
        let default = crate::parse_expr(&default).expect("the default is valid SQL");
        let column = &mut table.columns[index];
        column.default = Some(default);
        column.not_null = true;
        let created = Sequence {
            name: sequence.clone(),
            acl: Acl::new(),
            options: SequenceOptions::defaults(int_type, 1),
            owned_by: Some((table.name.clone(), column.name.clone())),
            comment: None,
            order: self.order(),
        };
        self.catalog.schema_mut(&schema).sequences.insert(sequence.name, created);
        Ok(())
    }

    fn identity_sequence_name(
        &self,
        table: &Table,
        column: &str,
        options: &[SequenceOption],
    ) -> QualifiedName {
        for option in options {
            if let SequenceOption::SequenceName(name) = option {
                let schema = match &name.0[..] {
                    [schema, _] => schema.name.clone(),
                    _ => table.name.schema.clone(),
                };
                return QualifiedName::new(schema, truncate(name.name()));
            }
        }
        let schema = &table.name.schema;
        let name = choose_name(&table.name.name, Some(column), "seq", |name| {
            self.catalog.relation_taken(&QualifiedName::new(schema, name))
                || table.columns.iter().filter_map(|c| c.identity.as_ref()).any(|i| i.sequence.name == name)
        });
        QualifiedName::new(schema.clone(), name)
    }

    fn check_columns_exist(&self, table: &Table, columns: &[String], span: Span) -> R<()> {
        for column in columns {
            if table.column(column).is_none() {
                return self.err_at(
                    span,
                    format!("column {} does not exist in table {}", ident(column), table.name),
                );
            }
        }
        Ok(())
    }

    fn add_constraint(&mut self, table: &mut Table, pending: Pending, effects: &mut Vec<Effect>) -> R<()> {
        let Pending { name, mut kind, attributes } = pending;
        let schema = table.name.schema.clone();
        let table_name = table.name.name.clone();
        if let Some(name) = &name
            && table.constraints.iter().any(|c| c.name == truncate(&name.name))
        {
            return self
                .err_at(name.span, format!("constraint {name} already exists on table {}", table.name));
        }
        let relation_taken = |this: &Self, table: &Table, n: &str| {
            this.catalog.relation_taken(&QualifiedName::new(&schema, n))
                || table.constraints.iter().any(|c| c.name == n)
        };
        let constraint_taken = |this: &Self, table: &Table, n: &str| {
            this.catalog.constraint_taken(&schema, n) || table.constraints.iter().any(|c| c.name == n)
        };

        let primary = matches!(kind, TableConstraintKind::PrimaryKey { .. });
        let chosen = match &mut kind {
            TableConstraintKind::NotNull(column) => {
                let Some(found) = table.columns.iter_mut().find(|c| c.name == column.name) else {
                    return self.err_at(column.span, format!("column {column} does not exist"));
                };
                // An existing constraint stays, merged with this one.
                found.not_null_declared |= found.inherited;
                if !found.not_null {
                    found.not_null = true;
                    found.not_null_not_valid = attributes.not_valid;
                }
                if let Some(name) = &name {
                    found.not_null_name = Some(truncate(&name.name));
                }
                return Ok(());
            }
            TableConstraintKind::Check(expr) => {
                let columns = expr::columns(expr);
                self.check_columns_exist(table, &columns, expr.span)?;
                let single = (columns.len() == 1).then(|| columns[0].as_str());
                choose_name(&table_name, single, "check", |n| constraint_taken(self, table, n))
            }
            TableConstraintKind::PrimaryKey { key, .. } | TableConstraintKind::Unique { key, .. } => {
                if primary && table.primary_key().is_some() {
                    return self.err(format!("table {} already has a primary key", table.name));
                }
                // `ADD CONSTRAINT ... USING INDEX` turns an index into a constraint.
                let mut index_name = None;
                if let ConstraintKey::ExistingIndex(index) = key {
                    let found = self.require(&ObjectName(vec![index.clone()]), "index", |s| &s.indexes)?;
                    let definition = &self.catalog.schemas[&found.schema].indexes[&found.name];
                    let mut columns = Vec::new();
                    for element in &definition.definition.elements {
                        match &element.expr.kind {
                            ExprKind::Column(name) => columns.push(ident(name.name())),
                            _ => return self.err("only an index of plain columns can become a constraint"),
                        }
                    }
                    *key = ConstraintKey::Columns { columns, without_overlaps: false };
                    index_name = Some(found.name.clone());
                    effects.push(Effect::RemoveIndex(found));
                }
                let ConstraintKey::Columns { columns, .. } = key else { unreachable!("replaced above") };
                let names: Vec<String> = columns.iter().map(|c| c.name.clone()).collect();
                self.check_columns_exist(table, &names, self.span)?;
                if primary {
                    for column in &mut table.columns {
                        column.not_null |= names.contains(&column.name);
                    }
                }
                match index_name {
                    Some(index) => index,
                    None if primary => {
                        choose_name(&table_name, None, "pkey", |n| relation_taken(self, table, n))
                    }
                    None => {
                        let joined = join_columns(names.iter().map(String::as_str));
                        choose_name(&table_name, joined.as_deref(), "key", |n| relation_taken(self, table, n))
                    }
                }
            }
            TableConstraintKind::ForeignKey { columns, target, .. } => {
                let names: Vec<String> = columns.iter().map(|c| c.name.clone()).collect();
                self.check_columns_exist(table, &names, self.span)?;
                self.resolve_foreign_key(table, target)?;
                if target.columns.len() != columns.len() {
                    return self.err("the foreign key has a different number of columns than it references");
                }
                let joined = join_columns(names.iter().map(String::as_str));
                choose_name(&table_name, joined.as_deref(), "fkey", |n| constraint_taken(self, table, n))
            }
            TableConstraintKind::Exclude { method, elements, .. } => {
                if method.is_none() {
                    *method = Some(ident("btree"));
                }
                for element in elements.iter_mut() {
                    normalize_index_element(&mut element.element);
                }
                let names: Vec<String> = elements.iter().map(|e| index_column_name(&e.element)).collect();
                let joined = join_columns(names.iter().map(String::as_str));
                choose_name(&table_name, joined.as_deref(), "excl", |n| relation_taken(self, table, n))
            }
        };
        let name = name.map_or(chosen, |name| truncate(&name.name));
        table.constraints.push(Constraint {
            name,
            kind,
            attributes: normalize_attributes(&attributes),
            comment: None,
            index_comment: None,
        });
        Ok(())
    }

    /// Qualifies the referenced table, and fills in its primary key columns.
    fn resolve_foreign_key(&self, table: &Table, target: &mut ast::ForeignKeyTarget) -> R<()> {
        let referenced = match self.find(&target.table, |s| &s.tables) {
            Some(found) => found,
            // The table can reference itself before it exists.
            None if self.new_name(&target.table).ok().as_ref() == Some(&table.name) => table.name.clone(),
            None => {
                return self.err_at(span_of(&target.table), format!("table {} does not exist", target.table));
            }
        };
        let referenced_table = if referenced == table.name { table } else { self.table(&referenced) };
        if target.columns.is_empty() {
            let Some(primary_key) = referenced_table.primary_key() else {
                return self.err(format!("table {referenced} has no primary key to reference"));
            };
            if let TableConstraintKind::PrimaryKey { key: ConstraintKey::Columns { columns, .. }, .. } =
                &primary_key.kind
            {
                target.columns = columns.clone();
            }
        }
        let names: Vec<String> = target.columns.iter().map(|c| c.name.clone()).collect();
        self.check_columns_exist(referenced_table, &names, span_of(&target.table))?;
        target.table = object_name(&referenced);
        Ok(())
    }

    // --------------------------------------------------------------- indexes

    fn create_index(&mut self, create: &CreateIndex) -> R<()> {
        let table = match self.find(&create.table, |s| &s.tables) {
            Some(table) => table,
            None => self.require(&create.table, "table", |s| &s.views)?,
        };
        let schema = table.schema.clone();
        let name = match &create.name {
            Some(name) => truncate(&name.name),
            None => {
                let columns: Vec<String> = create.elements.iter().map(index_column_name).collect();
                let joined = join_columns(columns.iter().map(String::as_str));
                choose_name(&table.name, joined.as_deref(), "idx", |n| {
                    self.catalog.relation_taken(&QualifiedName::new(&schema, n))
                })
            }
        };
        let name = QualifiedName::new(schema.clone(), name);
        if self.catalog.relation_taken(&name) {
            if create.if_not_exists {
                self.ignore("the index already exists");
                return Ok(());
            }
            let span = create.name.as_ref().map_or(self.span, |n| n.span);
            return self.err_at(span, format!("relation {name} already exists"));
        }
        if let Some(found) = self.catalog.schemas[&schema].tables.get(&table.name) {
            for element in &create.elements {
                self.check_columns_exist(found, &expr::columns(&element.expr), element.expr.span)?;
            }
        }

        let mut definition = create.clone();
        definition.name = Some(ident(&name.name));
        definition.table = object_name(&table);
        definition.if_not_exists = false;
        definition.concurrently = false;
        // `pg_dump` creates the indexes of partitions separately.
        definition.only = false;
        definition.method.get_or_insert_with(|| ident("btree"));
        definition.elements.iter_mut().for_each(normalize_index_element);
        for element in &mut definition.elements {
            self.qualify_extension_names(&mut element.expr);
            if let Some(opclass) = &mut element.opclass
                && let [name] = &opclass.0[..]
                && let Some(known) = super::extensions::with_opclass(&name.name)
                && let Some(extension) = self.catalog.extensions.get(known.name)
            {
                *opclass =
                    object_name(&QualifiedName::new(extension.installed_in.clone(), name.name.clone()));
            }
        }
        let index = Index {
            name: name.clone(),
            table,
            definition,
            search_path: self.path(),
            comment: None,
            order: self.order(),
        };
        self.catalog.schema_mut(&schema).indexes.insert(name.name, index);
        Ok(())
    }

    // ----------------------------------------------------------------- views

    fn create_view(&mut self, create: &CreateView) -> R<()> {
        if create.persistence == Persistence::Temporary {
            return self.err("temporary views are not part of a schema");
        }
        if create.recursive {
            return self.err("recursive views are not supported by the schema model yet");
        }
        let name = self.new_name(&create.name)?;
        let existing = self.catalog.schemas[&name.schema].views.get(&name.name).cloned();
        let order = match &existing {
            Some(view) if create.or_replace && !view.materialized => view.order,
            Some(_) if create.or_replace => {
                return self
                    .err_at(span_of(&create.name), format!("{name} is a materialized view, not a view"));
            }
            _ if self.catalog.relation_taken(&name) => {
                return self.err_at(span_of(&create.name), format!("relation {name} already exists"));
            }
            _ => self.order(),
        };
        let view = View {
            name: name.clone(),
            materialized: false,
            columns: create.columns.iter().map(|c| truncate(&c.name)).collect(),
            parameters: create.parameters.clone(),
            query: create.query.clone(),
            check_option: create.check_option,
            with_data: true,
            comment: existing.as_ref().and_then(|v| v.comment.clone()),
            triggers: existing.as_ref().map(|v| v.triggers.clone()).unwrap_or_default(),
            // CREATE OR REPLACE keeps what was granted on the view.
            acl: existing.as_ref().map(|v| v.acl.clone()).unwrap_or_default(),
            search_path: self.path(),
            order,
        };
        let replaced = existing.is_some();
        self.catalog.schema_mut(&name.schema).views.insert(name.name.clone(), view);
        if replaced {
            self.move_view_later(&name);
        }
        Ok(())
    }

    /// A replaced view can use objects created after its first version, so it
    /// is recreated later; so are the views that use it, and their indexes.
    fn move_view_later(&mut self, moved: &QualifiedName) {
        let first = self.catalog.schemas[&moved.schema].views[&moved.name].order.0;
        let mut names = vec![ident(&moved.name).to_string()];
        let mut later: Vec<(u64, QualifiedName)> = Vec::new();
        for schema in self.catalog.schemas.values() {
            for view in schema.views.values().filter(|v| v.order.0 > first && v.name != *moved) {
                later.push((view.order.0, view.name.clone()));
            }
        }
        later.sort();
        let mut to_move = vec![moved.clone()];
        for (_, name) in later {
            let query = self.catalog.schemas[&name.schema].views[&name.name].query.to_string();
            let mut words = query.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '"' || c == '$'));
            if words.any(|word| names.iter().any(|n| *n == word)) {
                names.push(ident(&name.name).to_string());
                to_move.push(name);
            }
        }
        for name in to_move {
            let order = self.order();
            let schema = self.catalog.schema_mut(&name.schema);
            schema.views.get_mut(&name.name).expect("listed above").order = order;
            let indexes: Vec<String> = schema
                .indexes
                .values()
                .filter(|index| index.table == name)
                .map(|index| index.name.name.clone())
                .collect();
            for index in indexes {
                let order = self.order();
                self.catalog.schema_mut(&name.schema).indexes.get_mut(&index).expect("listed above").order =
                    order;
            }
        }
    }

    fn create_materialized_view(&mut self, create: &CreateMaterializedView) -> R<()> {
        let name = self.new_name(&create.name)?;
        if self.catalog.relation_taken(&name) {
            if create.if_not_exists {
                self.ignore("the materialized view already exists");
                return Ok(());
            }
            return self.err_at(span_of(&create.name), format!("relation {name} already exists"));
        }
        let view = View {
            acl: Acl::new(),
            name: name.clone(),
            materialized: true,
            columns: create.columns.iter().map(|c| truncate(&c.name)).collect(),
            parameters: create.options.parameters.clone(),
            query: create.query.clone(),
            check_option: None,
            with_data: create.with_data,
            comment: None,
            triggers: BTreeMap::new(),
            search_path: self.path(),
            order: self.order(),
        };
        self.catalog.schema_mut(&name.schema).views.insert(name.name, view);
        Ok(())
    }

    // ------------------------------------------------------------- sequences

    fn create_sequence(&mut self, create: &CreateSequence) -> R<()> {
        if create.persistence == Persistence::Temporary {
            return self.err("temporary sequences are not part of a schema");
        }
        let name = self.new_name(&create.name)?;
        if self.catalog.relation_taken(&name) {
            if create.if_not_exists {
                self.ignore("the sequence already exists");
                return Ok(());
            }
            return self.err_at(span_of(&create.name), format!("relation {name} already exists"));
        }
        let mut options = self.sequence_options(None, "int8", &create.options)?;
        options.unlogged |= create.persistence == Persistence::Unlogged;
        let owned_by = self.sequence_owner(&create.options, None)?;
        let sequence = Sequence {
            name: name.clone(),
            options,
            owned_by,
            comment: None,
            acl: Acl::new(),
            order: self.order(),
        };
        self.catalog.schema_mut(&name.schema).sequences.insert(name.name, sequence);
        Ok(())
    }

    /// `int2`, `int4` or `int8`, if the type is one of those.
    fn sequence_type_name(&self, data_type: &DataType) -> Option<String> {
        let [schema, name] = &data_type.name.0[..] else { return None };
        let integer = matches!(&name.name[..], "int2" | "int4" | "int8");
        (*schema == "pg_catalog" && integer && data_type.array_dims.is_empty()).then(|| name.name.clone())
    }

    /// Applies options to `current`, or to the defaults when creating.
    fn sequence_options(
        &mut self,
        current: Option<&SequenceOptions>,
        default_type: &str,
        options: &[SequenceOption],
    ) -> R<SequenceOptions> {
        let mut data_type = current.map_or(default_type.to_string(), |c| c.data_type.clone());
        let (mut increment, mut min, mut max, mut start, mut cache, mut cycle) =
            (None, None, None, None, None, None);
        let mut unlogged = None;
        for option in options {
            match option {
                SequenceOption::As(new_type) => {
                    let resolved = self.resolve_type(new_type);
                    let Some(name) = self.sequence_type_name(&resolved) else {
                        return self.err("a sequence must be smallint, integer or bigint");
                    };
                    data_type = name;
                }
                SequenceOption::Increment(by) => increment = Some(*by),
                SequenceOption::MinValue(value) => min = Some(*value),
                SequenceOption::MaxValue(value) => max = Some(*value),
                SequenceOption::Start(value) => start = Some(*value),
                SequenceOption::Cache(value) => cache = Some(*value),
                SequenceOption::Cycle(value) => cycle = Some(*value),
                SequenceOption::Logged(value) => unlogged = Some(!value),
                // Not part of the definition, or handled by the caller.
                SequenceOption::Restart(_) | SequenceOption::OwnedBy(_) | SequenceOption::SequenceName(_) => {
                }
            }
        }
        let increment = increment.unwrap_or(current.map_or(1, |c| c.increment));
        if increment == 0 {
            return self.err("the increment of a sequence cannot be zero");
        }
        let defaults = SequenceOptions::defaults(&data_type, increment);
        // A bound that was the default stays the default when the type changes.
        let keep = |value: i64, old_default: i64, new_default: i64| {
            if value == old_default { new_default } else { value }
        };
        let old_defaults = current.map(|c| SequenceOptions::defaults(&c.data_type, c.increment));
        let min_value = match (min, current, &old_defaults) {
            (Some(value), _, _) => value.unwrap_or(defaults.min_value),
            (None, Some(c), Some(old)) => keep(c.min_value, old.min_value, defaults.min_value),
            _ => defaults.min_value,
        };
        let max_value = match (max, current, &old_defaults) {
            (Some(value), _, _) => value.unwrap_or(defaults.max_value),
            (None, Some(c), Some(old)) => keep(c.max_value, old.max_value, defaults.max_value),
            _ => defaults.max_value,
        };
        let start =
            start.or(current.map(|c| c.start)).unwrap_or(if increment > 0 { min_value } else { max_value });
        let (type_min, type_max) = integer_range(&data_type);
        if min_value < type_min || max_value > type_max {
            return self.err(format!("a bound of the sequence is out of range for {data_type}"));
        }
        if min_value >= max_value {
            return self.err("MINVALUE must be less than MAXVALUE");
        }
        if !(min_value..=max_value).contains(&start) {
            return self.err("START WITH must be between MINVALUE and MAXVALUE");
        }
        Ok(SequenceOptions {
            data_type,
            increment,
            min_value,
            max_value,
            start,
            cache: cache.or(current.map(|c| c.cache)).unwrap_or(1),
            cycle: cycle.or(current.map(|c| c.cycle)).unwrap_or(false),
            unlogged: unlogged.or(current.map(|c| c.unlogged)).unwrap_or(false),
        })
    }

    /// The sequence of an identity column is unlogged when its table is,
    /// unless the options say otherwise.
    fn identity_options(
        &mut self,
        table: &Table,
        int_type: &str,
        options: &[SequenceOption],
    ) -> R<SequenceOptions> {
        let mut resolved = self.sequence_options(None, int_type, options)?;
        if !options.iter().any(|option| matches!(option, SequenceOption::Logged(_))) {
            resolved.unlogged = table.persistence == Persistence::Unlogged;
        }
        Ok(resolved)
    }

    /// The owner set by `OWNED BY`, or `current` if there is none.
    fn sequence_owner(
        &self,
        options: &[SequenceOption],
        current: Option<(QualifiedName, String)>,
    ) -> R<Option<(QualifiedName, String)>> {
        let mut owner = current;
        for option in options {
            if let SequenceOption::OwnedBy(column) = option {
                owner = match column {
                    None => None,
                    Some(column) => {
                        let Some((last, table)) = column.0.split_last() else {
                            unreachable!("names are not empty")
                        };
                        if table.is_empty() {
                            return self.err("OWNED BY needs a table and a column");
                        }
                        let table = self.require(&ObjectName(table.to_vec()), "table", |s| &s.tables)?;
                        let name = truncate(&last.name);
                        if self.table(&table).column(&name).is_none() {
                            return self.err_at(last.span, format!("column {last} does not exist"));
                        }
                        Some((table, name))
                    }
                };
            }
        }
        Ok(owner)
    }

    fn alter_sequence(&mut self, alter: &ast::AlterSequence) -> R<()> {
        if let Some(found) = self.find(&alter.name, |s| &s.sequences) {
            let sequence = &self.catalog.schemas[&found.schema].sequences[&found.name];
            let current = sequence.options.clone();
            let owner = sequence.owned_by.clone();
            let options = self.sequence_options(Some(&current), "int8", &alter.options)?;
            let owned_by = self.sequence_owner(&alter.options, owner)?;
            let sequence = self.catalog.schema_mut(&found.schema).sequences.get_mut(&found.name).unwrap();
            sequence.options = options;
            sequence.owned_by = owned_by;
            return Ok(());
        }
        // The sequence of an identity column can be changed directly too.
        if let Ok(name) = self.new_name(&alter.name) {
            let identity = self.catalog.schemas[&name.schema].tables.iter().find_map(|(table, t)| {
                let index =
                    t.columns.iter().position(|c| c.identity.as_ref().is_some_and(|i| i.sequence == name))?;
                Some((table.clone(), index))
            });
            if let Some((table, index)) = identity {
                let table = QualifiedName::new(name.schema.clone(), table);
                let current = self.table(&table).columns[index].identity.clone().unwrap();
                let options = self.sequence_options(Some(&current.options), "int8", &alter.options)?;
                self.catalog.table_mut(&table).columns[index].identity =
                    Some(Identity { options, ..current });
                return Ok(());
            }
        }
        if alter.if_exists {
            self.ignore("the sequence does not exist");
            return Ok(());
        }
        self.err_at(span_of(&alter.name), format!("sequence {} does not exist", alter.name))
    }

    // --------------------------------------------------------- types, domains

    fn create_type(&mut self, create: &CreateType) -> R<()> {
        let name = self.new_name(&create.name)?;
        let existing = self.catalog.schemas[&name.schema].types.get(&name.name);
        let order = match existing {
            Some(UserType { kind: TypeKind::Shell, order, .. })
                if matches!(create.definition, TypeDefinition::Base(_)) =>
            {
                *order
            }
            Some(_) => return self.err_at(span_of(&create.name), format!("type {name} already exists")),
            None => self.order(),
        };
        let kind = match &create.definition {
            TypeDefinition::Enum(labels) => {
                for (i, label) in labels.iter().enumerate() {
                    if labels[..i].contains(label) {
                        return self
                            .err(format!("enum label {} is listed twice", Literal::String(label.clone())));
                    }
                }
                TypeKind::Enum(labels.clone())
            }
            TypeDefinition::Composite(attributes) => {
                if self.catalog.relation_taken(&name) {
                    return self.err_at(span_of(&create.name), format!("relation {name} already exists"));
                }
                let mut resolved = Vec::new();
                for attribute in attributes {
                    let data_type = self.resolve_type(&attribute.data_type);
                    resolved.push(CompositeAttribute { data_type, ..attribute.clone() });
                }
                TypeKind::Composite(resolved)
            }
            TypeDefinition::Range(parameters) => TypeKind::Range(parameters.clone()),
            TypeDefinition::Base(parameters) => TypeKind::Base(parameters.clone()),
            TypeDefinition::Shell => TypeKind::Shell,
        };
        let acl = privileges::default_acl(AclKind::Type);
        let created =
            UserType { name: name.clone(), kind, search_path: self.path(), comment: None, acl, order };
        self.catalog.schema_mut(&name.schema).types.insert(name.name, created);
        Ok(())
    }

    fn create_domain(&mut self, create: &CreateDomain) -> R<()> {
        let name = self.new_name(&create.name)?;
        if self.catalog.schemas[&name.schema].types.contains_key(&name.name) {
            return self.err_at(span_of(&create.name), format!("type {name} already exists"));
        }
        let mut domain = Domain {
            data_type: self.resolve_type(&create.data_type),
            collation: create.collation.clone(),
            default: None,
            not_null: false,
            checks: vec![],
        };
        for constraint in &create.constraints {
            self.domain_constraint(&name, &mut domain, constraint)?;
        }
        let created = UserType {
            acl: privileges::default_acl(AclKind::Type),
            name: name.clone(),
            kind: TypeKind::Domain(Box::new(domain)),
            search_path: self.path(),
            comment: None,
            order: self.order(),
        };
        self.catalog.schema_mut(&name.schema).types.insert(name.name, created);
        Ok(())
    }

    fn domain_constraint(
        &self,
        name: &QualifiedName,
        domain: &mut Domain,
        constraint: &ColumnConstraint,
    ) -> R<()> {
        match &constraint.kind {
            ColumnConstraintKind::NotNull => domain.not_null = true,
            ColumnConstraintKind::Null => domain.not_null = false,
            ColumnConstraintKind::Default(value) => domain.default = Some(value.clone()),
            ColumnConstraintKind::Check(expr) => {
                let taken = |n: &str| {
                    self.catalog.constraint_taken(&name.schema, n)
                        || domain.checks.iter().any(|check| check.name == n)
                };
                let check = match &constraint.name {
                    Some(given) if taken(&truncate(&given.name)) => {
                        return self.err_at(given.span, format!("constraint {given} already exists"));
                    }
                    Some(given) => truncate(&given.name),
                    None => choose_name(&name.name, None, "check", taken),
                };
                let not_valid = constraint.attributes.not_valid;
                domain.checks.push(DomainCheck { name: check, expr: expr.clone(), not_valid, comment: None });
            }
            _ => return self.err("domains can only have NOT NULL, NULL, DEFAULT and CHECK constraints"),
        }
        Ok(())
    }

    // ------------------------------------------------------------- functions

    fn create_function(&mut self, create: &CreateFunction) -> R<()> {
        let name = self.new_name(&create.name)?;
        let mut definition = create.clone();
        definition.or_replace = false;
        definition.name = object_name(&name);
        for param in &mut definition.params {
            param.data_type = self.resolve_type(&param.data_type);
        }
        definition.returns = match &create.returns {
            Some(FunctionReturns::Type(data_type)) => {
                Some(FunctionReturns::Type(self.resolve_type(data_type)))
            }
            Some(FunctionReturns::Table(columns)) => Some(FunctionReturns::Table(
                columns
                    .iter()
                    .map(|(column, data_type)| (column.clone(), self.resolve_type(data_type)))
                    .collect(),
            )),
            None => None,
        };
        let signature = signature(&name.name, &definition.params);
        let existing = self.catalog.schemas[&name.schema].functions.get(&signature);
        let (order, comment, acl) = match existing {
            // CREATE OR REPLACE keeps what was granted on the function.
            Some(function) if create.or_replace => {
                (function.order, function.comment.clone(), function.acl.clone())
            }
            Some(_) => {
                return self.err_at(span_of(&create.name), format!("function {signature} already exists"));
            }
            None => (self.order(), None, privileges::default_acl(AclKind::Function)),
        };
        let search_path = self.path();
        let function = Function {
            acl,
            name: name.clone(),
            signature: signature.clone(),
            definition,
            search_path,
            comment,
            order,
        };
        self.catalog.schema_mut(&name.schema).functions.insert(signature, function);
        Ok(())
    }

    /// Finds a function by signature, or by name when the arguments are not
    /// given and the name is unique.
    fn find_function(
        &self,
        name: &ObjectName,
        params: Option<&[FunctionParam]>,
    ) -> R<Option<(String, String)>> {
        let candidates: Vec<(String, String)> = self
            .catalog
            .search_path
            .iter()
            .chain(name.0.first().filter(|_| name.0.len() == 2).map(|s| &s.name))
            .filter(|schema| name.0.len() == 1 || name.0[0] == schema.as_str())
            .filter_map(|schema| self.catalog.schemas.get(schema).map(|s| (schema, s)))
            .flat_map(|(schema, s)| {
                s.functions
                    .values()
                    .filter(|f| f.name.name == truncate(name.name()))
                    .map(move |f| (schema.clone(), f))
            })
            .filter(|(_, f)| match params {
                Some(params) => {
                    let resolved: Vec<FunctionParam> = params.to_vec();
                    f.signature == signature_with(&f.name.name, &resolved, |t| self.peek_type(t))
                }
                None => true,
            })
            .map(|(schema, f)| (schema, f.signature.clone()))
            .collect();
        match &candidates[..] {
            [] => Ok(None),
            [found] => Ok(Some(found.clone())),
            [first, ..] if params.is_some() => Ok(Some(first.clone())),
            _ => self.err_at(
                span_of(name),
                format!("function name {name} is not unique; give the argument types"),
            ),
        }
    }

    /// Like `resolve_type`, without warnings.
    fn peek_type(&self, data_type: &DataType) -> DataType {
        let mut probe = Applier { catalog: &mut self.catalog.clone(), span: self.span, notes: vec![] };
        probe.resolve_type(data_type)
    }

    // --------------------------------------------------- triggers, policies

    fn create_trigger(&mut self, create: &CreateTrigger) -> R<()> {
        let on_view = self.find(&create.table, |s| &s.tables).is_none();
        let table = if on_view {
            self.require(&create.table, "table", |s| &s.views)?
        } else {
            self.require(&create.table, "table", |s| &s.tables)?
        };
        let mut definition = create.clone();
        definition.or_replace = false;
        definition.table = object_name(&table);
        definition.attributes = normalize_attributes(&create.attributes);
        if let Some((schema, _)) = self.find_function(&create.function, Some(&[]))? {
            definition.function = object_name(&QualifiedName::new(schema, truncate(create.function.name())));
        }
        let name = truncate(&create.name.name);
        let search_path = self.path();
        let schema = self.catalog.schema_mut(&table.schema);
        let triggers = if on_view {
            &mut schema.views.get_mut(&table.name).unwrap().triggers
        } else {
            &mut schema.tables.get_mut(&table.name).unwrap().triggers
        };
        let comment = match triggers.get(&name) {
            Some(existing) if create.or_replace => existing.comment.clone(),
            Some(_) => {
                return Err(SchemaError {
                    message: format!("trigger {} already exists on {table}", create.name),
                    span: create.name.span,
                });
            }
            None => None,
        };
        triggers.insert(name.clone(), Trigger { name, definition, search_path, comment });
        Ok(())
    }

    fn create_policy(&mut self, create: &CreatePolicy) -> R<()> {
        let table = self.require(&create.table, "table", |s| &s.tables)?;
        let name = truncate(&create.name.name);
        if self.table(&table).policies.contains_key(&name) {
            return self
                .err_at(create.name.span, format!("policy {} already exists on {table}", create.name));
        }
        let mut definition = create.clone();
        definition.table = object_name(&table);
        if definition.roles == [Role::Public] {
            definition.roles.clear();
        }
        let policy = Policy { name: name.clone(), definition, search_path: self.path(), comment: None };
        self.catalog.table_mut(&table).policies.insert(name, policy);
        Ok(())
    }

    fn alter_policy(&mut self, alter: &ast::AlterPolicy) -> R<()> {
        let table = self.require(&alter.table, "table", |s| &s.tables)?;
        let name = truncate(&alter.name.name);
        let Some(policy) = self.catalog.table_mut(&table).policies.get_mut(&name) else {
            return self.err_at(alter.name.span, format!("policy {} does not exist on {table}", alter.name));
        };
        let definition = &mut policy.definition;
        if !alter.roles.is_empty() {
            definition.roles = if alter.roles == [Role::Public] { vec![] } else { alter.roles.clone() };
        }
        if alter.using.is_some() {
            definition.using = alter.using.clone();
        }
        if alter.with_check.is_some() {
            definition.with_check = alter.with_check.clone();
        }
        Ok(())
    }

    // ----------------------------------------------------------- alter table

    fn alter_table(&mut self, alter: &ast::AlterTable) -> R<()> {
        if alter.kind == ObjectKind::Index
            && self.find(&alter.name, |s| &s.indexes).is_none()
            && let Some((table, constraint)) = self.find_constraint_index(&alter.name)
        {
            return alter
                .actions
                .iter()
                .try_for_each(|action| self.alter_constraint_index(&table, &constraint, action));
        }
        // `ALTER SEQUENCE ... SET [UN]LOGGED` on the sequence of an identity column.
        if alter.kind == ObjectKind::Sequence
            && self.find(&alter.name, |s| &s.sequences).is_none()
            && let [AlterTableAction::SetLogged(logged)] = &alter.actions[..]
            && let Ok(name) = self.new_name(&alter.name)
        {
            let identity = self.catalog.schemas[&name.schema].tables.iter().find_map(|(table, t)| {
                let index =
                    t.columns.iter().position(|c| c.identity.as_ref().is_some_and(|i| i.sequence == name))?;
                Some((QualifiedName::new(name.schema.clone(), table.clone()), index))
            });
            if let Some((table, index)) = identity {
                let column = &mut self.catalog.table_mut(&table).columns[index];
                column.identity.as_mut().expect("found by its identity").options.unlogged = !logged;
                return Ok(());
            }
        }
        let found = match alter.kind {
            ObjectKind::Table => self.find(&alter.name, |s| &s.tables),
            ObjectKind::View | ObjectKind::MaterializedView => self.find(&alter.name, |s| &s.views),
            ObjectKind::Sequence => self.find(&alter.name, |s| &s.sequences),
            ObjectKind::Index => self.find(&alter.name, |s| &s.indexes),
            _ => return self.err(format!("ALTER {} is not supported by the schema model", alter.kind)),
        };
        let Some(name) = found else {
            if alter.if_exists {
                self.ignore("the object does not exist");
                return Ok(());
            }
            let what = alter.kind.to_string().to_lowercase();
            return self.err_at(span_of(&alter.name), format!("{what} {} does not exist", alter.name));
        };
        if alter.kind != ObjectKind::Table {
            return alter
                .actions
                .iter()
                .try_for_each(|action| self.alter_other_relation(alter.kind, &name, action));
        }

        if let [action] = &alter.actions[..] {
            match action {
                AlterTableAction::RenameTo(new) => {
                    let new = QualifiedName::new(name.schema.clone(), truncate(&new.name));
                    self.warn_about_views(&name, &alter.actions);
                    return self.move_table(&name, new);
                }
                AlterTableAction::SetSchema(schema) => {
                    if !self.catalog.schemas.contains_key(&schema.name) {
                        return self.err_at(schema.span, format!("schema {schema} does not exist"));
                    }
                    let new = QualifiedName::new(schema.name.clone(), name.name.clone());
                    self.warn_about_views(&name, &alter.actions);
                    return self.move_table(&name, new);
                }
                AlterTableAction::AttachPartition { partition, bound: Some(bound) } => {
                    let child = self.require(partition, "table", |s| &s.tables)?;
                    if self.table(&name).partition_by.is_none() {
                        return self.err(format!("table {name} is not partitioned"));
                    }
                    // The table's CHECK constraints that match the parent's
                    // become the parent's, which a partition does not own.
                    let checks: Vec<String> = self
                        .table(&name)
                        .constraints
                        .iter()
                        .filter(|c| matches!(c.kind, TableConstraintKind::Check { .. }))
                        .map(|c| c.name.clone())
                        .collect();
                    let table = self.catalog.table_mut(&child);
                    table.constraints.retain(|c| {
                        !(matches!(c.kind, TableConstraintKind::Check { .. }) && checks.contains(&c.name))
                    });
                    table.partition_of = Some((name, bound.clone()));
                    return Ok(());
                }
                AlterTableAction::DetachPartition { partition, .. } => {
                    let child = self.require(partition, "table", |s| &s.tables)?;
                    self.catalog.table_mut(&child).partition_of = None;
                    return self.keep_after_detach(&name, &child);
                }
                _ => {}
            }
        }

        let mut table = self.table(&name).clone();
        let mut effects = Vec::new();
        for action in &alter.actions {
            self.table_action(&mut table, action, &mut effects)?;
        }
        table.tidy();
        *self.catalog.table_mut(&name) = table;
        for effect in effects {
            self.apply_effect(&name, effect);
        }
        if !alter.only {
            self.recurse(&name, &alter.actions)?;
        }
        self.warn_about_views(&name, &alter.actions);
        Ok(())
    }

    /// What a partition keeps of its parent's when detached: CHECK constraints
    /// and foreign keys by their names, keys and indexes as its own, named
    /// as PostgreSQL names them for the partition.
    fn keep_after_detach(&mut self, parent: &QualifiedName, child: &QualifiedName) -> R<()> {
        let parent_table = self.table(parent).clone();
        let only = |action| {
            StatementKind::AlterTable(ast::AlterTable {
                kind: ObjectKind::Table,
                if_exists: false,
                only: true,
                name: object_name(child),
                actions: vec![action],
            })
        };
        for constraint in &parent_table.constraints {
            let child_table = self.table(child);
            if child_table.constraints.iter().any(|c| c.kind == constraint.kind) {
                continue;
            }
            let name = match constraint.kind {
                TableConstraintKind::Check(_) if constraint.attributes.no_inherit => continue,
                TableConstraintKind::Check(_) | TableConstraintKind::ForeignKey { .. } => {
                    if child_table.constraints.iter().any(|c| c.name == constraint.name) {
                        None
                    } else {
                        Some(ident(&constraint.name))
                    }
                }
                _ => None,
            };
            let element = ast::TableConstraint {
                name,
                kind: constraint.kind.clone(),
                attributes: constraint.attributes.clone(),
            };
            self.statement(&only(AlterTableAction::AddConstraint(Box::new(element))))?;
        }
        let indexes: Vec<ast::CreateIndex> = self.catalog.schemas[&parent.schema]
            .indexes
            .values()
            .filter(|index| index.table == *parent)
            .map(|index| ast::CreateIndex {
                name: None,
                table: object_name(child),
                only: false,
                ..index.definition.clone()
            })
            .collect();
        for index in indexes {
            self.create_index(&index)?;
        }
        Ok(())
    }

    /// Tables that inherit from the table, or are its partitions.
    fn children(&self, parent: &QualifiedName) -> Vec<QualifiedName> {
        let tables = self.catalog.schemas.values().flat_map(|schema| schema.tables.values());
        tables
            .filter(|t| {
                t.inherits.contains(parent) || t.partition_of.as_ref().is_some_and(|(p, _)| p == parent)
            })
            .map(|t| t.name.clone())
            .collect()
    }

    /// Applies the column changes that PostgreSQL makes to child tables and
    /// partitions too.
    fn recurse(&mut self, parent: &QualifiedName, actions: &[AlterTableAction]) -> R<()> {
        for child in self.children(parent) {
            let parent_table = self.table(parent).clone();
            let mut table = self.table(&child).clone();
            let inherits = table.inherits.contains(parent);
            let mut effects = Vec::new();
            for action in actions {
                match action {
                    AlterTableAction::AddColumn { column, .. } => {
                        let name = truncate(&column.name.name);
                        let Some(added) = parent_table.column(&name) else { continue };
                        match table.columns.iter_mut().find(|c| c.name == name) {
                            Some(existing) if existing.data_type == added.data_type => {}
                            Some(_) => {
                                return self.err(format!(
                                    "child table {child} has a different type for column {}",
                                    ident(&name)
                                ));
                            }
                            None => table.columns.push(inherit_column(&parent_table, added, inherits)),
                        }
                    }
                    AlterTableAction::DropColumn { name, .. } => {
                        let name = truncate(&name.name);
                        if table.column(&name).is_some_and(|c| c.inherited || !inherits) {
                            table.columns.retain(|c| c.name != name);
                            table.constraints.retain(|c| !constraint_uses_column(&c.kind, &name));
                            effects.push(Effect::DropColumn(name));
                        }
                    }
                    AlterTableAction::RenameColumn { from, to } => {
                        let (old, new) = (truncate(&from.name), truncate(&to.name));
                        if let Some(column) = table.columns.iter_mut().find(|c| c.name == old) {
                            column.name = new.clone();
                            let name = table.name.clone();
                            for constraint in &mut table.constraints {
                                rename_in_constraint(&mut constraint.kind, &name, &name, &old, &new);
                            }
                            effects.push(Effect::RenameColumn(old, new));
                        }
                    }
                    AlterTableAction::AddConstraint(constraint) => {
                        let TableConstraintKind::NotNull(name) = &constraint.kind else { continue };
                        let name = truncate(&name.name);
                        let (Some(column), Some(from_parent)) =
                            (table.columns.iter_mut().find(|c| c.name == name), parent_table.column(&name))
                        else {
                            continue;
                        };
                        if !column.not_null {
                            column.not_null = true;
                            column.not_null_name = parent_table.not_null_name(from_parent);
                            column.not_null_not_valid = from_parent.not_null_not_valid;
                        }
                    }
                    AlterTableAction::AlterColumn { name, action } => {
                        let name = truncate(&name.name);
                        let (Some(column), Some(from_parent)) =
                            (table.columns.iter_mut().find(|c| c.name == name), parent_table.column(&name))
                        else {
                            continue;
                        };
                        match action {
                            AlterColumnAction::SetDefault(_) | AlterColumnAction::DropDefault => {
                                column.default = from_parent.default.clone();
                            }
                            AlterColumnAction::SetNotNull => {
                                column.not_null = true;
                                column.not_null_name = parent_table.not_null_name(from_parent);
                            }
                            AlterColumnAction::DropNotNull => column.not_null = false,
                            AlterColumnAction::SetType { .. } => {
                                column.data_type = from_parent.data_type.clone();
                                column.collation = from_parent.collation.clone();
                            }
                            AlterColumnAction::SetExpression(_)
                            | AlterColumnAction::DropExpression { .. } => {
                                column.generated = from_parent.generated.clone();
                            }
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
            table.tidy();
            *self.catalog.table_mut(&child) = table;
            for effect in effects {
                self.apply_effect(&child, effect);
            }
            self.recurse(&child, actions)?;
        }
        Ok(())
    }

    /// Warns when a view uses a table whose columns or name change: views
    /// are kept as written, and are not updated as PostgreSQL would.
    fn warn_about_views(&mut self, table: &QualifiedName, actions: &[AlterTableAction]) {
        let renames = actions.iter().any(|action| {
            matches!(
                action,
                AlterTableAction::RenameColumn { .. }
                    | AlterTableAction::RenameTo(_)
                    | AlterTableAction::SetSchema(_)
                    | AlterTableAction::DropColumn { .. }
            )
        });
        if !renames {
            return;
        }
        let table_name = ident(&table.name).to_string();
        let mut users = Vec::new();
        for schema in self.catalog.schemas.values() {
            for view in schema.views.values() {
                let query = view.query.to_string();
                let words = query.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '"'));
                if words.into_iter().any(|word| word == table_name) {
                    users.push(view.name.to_string());
                }
            }
        }
        if !users.is_empty() {
            self.warn(format!(
                "{} {} this table, and is kept as written: recreate it after this change",
                if users.len() == 1 { "view" } else { "views" },
                users.join(", ") + if users.len() == 1 { " uses" } else { " use" }
            ));
        }
    }

    /// The table and name of a constraint whose index has the given name.
    fn find_constraint_index(&self, name: &ObjectName) -> Option<(QualifiedName, String)> {
        let (schemas, index_name): (Vec<&String>, String) = match &name.0[..] {
            [index] => (self.catalog.search_path.iter().collect(), truncate(&index.name)),
            [schema, index] => (vec![&schema.name], truncate(&index.name)),
            _ => return None,
        };
        for schema in schemas {
            let Some(schema) = self.catalog.schemas.get(schema) else { continue };
            for table in schema.tables.values() {
                if table.constraints.iter().any(|c| c.name == index_name && has_index(&c.kind)) {
                    return Some((table.name.clone(), index_name));
                }
            }
        }
        None
    }

    /// `ALTER INDEX` on the index of a primary key, unique or exclusion constraint.
    fn alter_constraint_index(
        &mut self,
        table: &QualifiedName,
        constraint: &str,
        action: &AlterTableAction,
    ) -> R<()> {
        match action {
            AlterTableAction::AttachPartition { partition, bound: None } => self.attach_index(partition),
            AlterTableAction::RenameTo(new) => {
                let new = truncate(&new.name);
                if self.catalog.relation_taken(&QualifiedName::new(table.schema.clone(), new.clone())) {
                    return self.err(format!("relation {} already exists", ident(&new)));
                }
                let found =
                    self.catalog.table_mut(table).constraints.iter_mut().find(|c| c.name == constraint);
                found.expect("the caller found the constraint").name = new;
                Ok(())
            }
            AlterTableAction::OwnerTo(_) | AlterTableAction::SetTablespace(_) => Ok(()),
            _ => self
                .err("this ALTER INDEX action on a constraint's index is not supported by the schema model"),
        }
    }

    /// `ALTER INDEX parent ATTACH PARTITION child`, which `pg_dump` writes for
    /// the indexes of partitions. The child's index is implied by the parent's,
    /// so it leaves the model.
    fn attach_index(&mut self, child: &ObjectName) -> R<()> {
        if let Some(found) = self.find(child, |s| &s.indexes) {
            self.catalog.schema_mut(&found.schema).indexes.remove(&found.name);
        } else if let Some((table, constraint)) = self.find_constraint_index(child) {
            self.catalog.table_mut(&table).constraints.retain(|c| c.name != constraint);
        } else {
            return self.err_at(span_of(child), format!("index {child} does not exist"));
        }
        Ok(())
    }

    fn table_action(
        &mut self,
        table: &mut Table,
        action: &AlterTableAction,
        effects: &mut Vec<Effect>,
    ) -> R<()> {
        match action {
            AlterTableAction::AddColumn { if_not_exists, column } => {
                if table.column(&truncate(&column.name.name)).is_some() {
                    if *if_not_exists {
                        self.ignore("the column already exists");
                        return Ok(());
                    }
                    return self.err_at(column.name.span, format!("column {} already exists", column.name));
                }
                let mut pending = Vec::new();
                self.column(table, column, &mut pending, false)?;
                for constraint in pending {
                    self.add_constraint(table, constraint, effects)?;
                }
            }
            AlterTableAction::DropColumn { if_exists, name, cascade } => {
                let column = truncate(&name.name);
                if table.column(&column).is_none() {
                    if *if_exists {
                        self.ignore("the column does not exist");
                        return Ok(());
                    }
                    return self.err_at(name.span, format!("column {name} does not exist"));
                }
                let dependents = self.foreign_keys_to(&table.name, Some(&column));
                if !dependents.is_empty() && !cascade {
                    let (other, constraint) = &dependents[0];
                    return self.err_at(
                        name.span,
                        format!(
                            "constraint {} on table {other} depends on column {name}; use CASCADE",
                            ident(constraint)
                        ),
                    );
                }
                table.columns.retain(|c| c.name != column);
                table.constraints.retain(|c| !constraint_uses_column(&c.kind, &column));
                effects.push(Effect::DropColumn(column));
            }
            AlterTableAction::AlterColumn { name, action } => {
                let column_name = truncate(&name.name);
                let Some(index) = table.columns.iter().position(|c| c.name == column_name) else {
                    return self.err_at(name.span, format!("column {name} does not exist"));
                };
                self.alter_column(table, index, action)?;
            }
            AlterTableAction::AddConstraint(constraint) => {
                self.add_constraint(table, pending_from(constraint), effects)?;
            }
            AlterTableAction::AlterConstraint { name, attributes, inherit } => {
                let Some(constraint) = table.constraints.iter_mut().find(|c| c.name == truncate(&name.name))
                else {
                    return self.err_at(name.span, format!("constraint {name} does not exist"));
                };
                let merged = &mut constraint.attributes;
                if attributes.deferrable.is_some() {
                    merged.deferrable = attributes.deferrable;
                }
                if attributes.initially_deferred.is_some() {
                    merged.initially_deferred = attributes.initially_deferred;
                }
                if attributes.enforced.is_some() {
                    merged.enforced = attributes.enforced;
                }
                merged.no_inherit = (merged.no_inherit || attributes.no_inherit) && !inherit;
                constraint.attributes = normalize_attributes(merged);
            }
            AlterTableAction::ValidateConstraint(name) => {
                let key = truncate(&name.name);
                if let Some(constraint) = table.constraints.iter_mut().find(|c| c.name == key) {
                    constraint.attributes.not_valid = false;
                } else if let Some(index) =
                    table.columns.iter().position(|c| table.not_null_name(c).as_deref() == Some(&*key))
                {
                    table.columns[index].not_null_not_valid = false;
                } else {
                    return self.err_at(name.span, format!("constraint {name} does not exist"));
                }
            }
            AlterTableAction::DropConstraint { if_exists, name, .. } => {
                let constraint = truncate(&name.name);
                let before = table.constraints.len();
                table.constraints.retain(|c| c.name != constraint);
                if table.constraints.len() == before {
                    // PostgreSQL 18 names NOT NULL constraints too.
                    let index = table
                        .columns
                        .iter()
                        .position(|c| table.not_null_name(c).as_deref() == Some(&*constraint));
                    match index {
                        Some(index) => table.columns[index].not_null = false,
                        None if *if_exists => self.ignore("the constraint does not exist"),
                        None => return self.err_at(name.span, format!("constraint {name} does not exist")),
                    }
                }
            }
            AlterTableAction::RenameColumn { from, to } => {
                let (old, new) = (truncate(&from.name), truncate(&to.name));
                if table.column(&new).is_some() {
                    return self.err_at(to.span, format!("column {to} already exists"));
                }
                let Some(column) = table.columns.iter_mut().find(|c| c.name == old) else {
                    return self.err_at(from.span, format!("column {from} does not exist"));
                };
                column.name = new.clone();
                let table_name = table.name.clone();
                for constraint in &mut table.constraints {
                    rename_in_constraint(&mut constraint.kind, &table_name, &table_name, &old, &new);
                }
                effects.push(Effect::RenameColumn(old, new));
            }
            AlterTableAction::RenameConstraint { from, to } => {
                let new = truncate(&to.name);
                let old = truncate(&from.name);
                let not_null_named = |table: &Table, name: &str| {
                    table.columns.iter().position(|c| table.not_null_name(c).as_deref() == Some(name))
                };
                if table.constraints.iter().any(|c| c.name == new) || not_null_named(table, &new).is_some() {
                    return self.err_at(to.span, format!("constraint {to} already exists"));
                }
                if let Some(constraint) = table.constraints.iter_mut().find(|c| c.name == old) {
                    constraint.name = new;
                } else if let Some(index) = not_null_named(table, &old) {
                    // PostgreSQL 18 names NOT NULL constraints too.
                    table.columns[index].not_null_name = Some(new);
                } else {
                    return self.err_at(from.span, format!("constraint {from} does not exist"));
                }
            }
            AlterTableAction::Inherit(parent) => {
                let parent = self.require(parent, "table", |s| &s.tables)?;
                table.inherits.push(parent);
            }
            AlterTableAction::NoInherit(parent) => {
                let parent = self.require(parent, "table", |s| &s.tables)?;
                table.inherits.retain(|p| *p != parent);
            }
            AlterTableAction::RowLevelSecurity(state) => match state {
                ast::RowLevelSecurity::Enable => table.row_level_security = true,
                ast::RowLevelSecurity::Disable => table.row_level_security = false,
                ast::RowLevelSecurity::Force => table.force_row_level_security = true,
                ast::RowLevelSecurity::NoForce => table.force_row_level_security = false,
            },
            AlterTableAction::SetParameters(parameters) => set_parameters(&mut table.parameters, parameters),
            AlterTableAction::ResetParameters(parameters) => {
                reset_parameters(&mut table.parameters, parameters)
            }
            AlterTableAction::SetTablespace(name) => table.tablespace = Some(name.name.clone()),
            AlterTableAction::SetAccessMethod(method) => {
                table.access_method = method.as_ref().map(|m| m.name.clone())
            }
            AlterTableAction::SetLogged(logged) => {
                table.persistence = if *logged { Persistence::Permanent } else { Persistence::Unlogged };
            }
            AlterTableAction::ReplicaIdentity(identity) => {
                table.replica_identity = (*identity != ReplicaIdentity::Default).then(|| identity.clone());
            }
            AlterTableAction::OwnerTo(_) => self.ignore("ownership is not part of the schema model"),
            AlterTableAction::Trigger { name, state } => {
                let names: Vec<String> = match name {
                    ast::TriggerSelector::Name(name) => vec![truncate(&name.name)],
                    ast::TriggerSelector::All | ast::TriggerSelector::User => {
                        table.triggers.keys().cloned().collect()
                    }
                };
                for name in names {
                    if *state == ast::TriggerState::Enable {
                        table.trigger_states.remove(&name);
                    } else {
                        table.trigger_states.insert(name, *state);
                    }
                }
            }
            AlterTableAction::ClusterOn(_) | AlterTableAction::SetWithoutCluster => {
                self.ignore("clustering is not part of the schema model");
            }
            AlterTableAction::RenameTo(_)
            | AlterTableAction::SetSchema(_)
            | AlterTableAction::AttachPartition { .. }
            | AlterTableAction::DetachPartition { .. } => {
                return self.err("this action cannot be combined with others");
            }
        }
        Ok(())
    }

    fn alter_column(&mut self, table: &mut Table, index: usize, action: &AlterColumnAction) -> R<()> {
        let column_name = table.columns[index].name.clone();
        match action {
            AlterColumnAction::SetDefault(value) => {
                let column_type = table.columns[index].data_type.clone();
                table.columns[index].default = Some(self.plain_default(value, &column_type));
            }
            AlterColumnAction::DropDefault => table.columns[index].default = None,
            AlterColumnAction::SetNotNull => {
                table.columns[index].not_null = true;
                table.columns[index].not_null_not_valid = false;
            }
            AlterColumnAction::DropNotNull => {
                let in_primary_key =
                    table.primary_key().is_some_and(|pk| constraint_uses_column(&pk.kind, &column_name));
                if in_primary_key || table.columns[index].identity.is_some() {
                    return self.err(format!("column {} must stay NOT NULL", ident(&column_name)));
                }
                table.columns[index].not_null = false;
            }
            AlterColumnAction::SetType { data_type, collation, .. } => {
                let data_type = self.resolve_type(data_type);
                let column = &mut table.columns[index];
                column.data_type = data_type;
                column.collation = collation.clone();
            }
            AlterColumnAction::SetExpression(expr) => match &mut table.columns[index].generated {
                Some((generated, _)) => *generated = expr.clone(),
                None => return self.err(format!("column {} is not a generated column", ident(&column_name))),
            },
            AlterColumnAction::DropExpression { if_exists } => {
                if table.columns[index].generated.take().is_none() && !if_exists {
                    return self.err(format!("column {} is not a generated column", ident(&column_name)));
                }
            }
            AlterColumnAction::AddIdentity { always, options } => {
                if table.columns[index].identity.is_some() {
                    return self.err(format!("column {} is already an identity column", ident(&column_name)));
                }
                let Some(int_type) = self.sequence_type_name(&table.columns[index].data_type) else {
                    return self.err("identity columns must be smallint, integer or bigint");
                };
                let sequence = self.identity_sequence_name(table, &column_name, options);
                let options = self.identity_options(table, &int_type, options)?;
                let column = &mut table.columns[index];
                column.identity = Some(Identity { always: *always, sequence, options, acl: Acl::new() });
                column.not_null = true;
            }
            AlterColumnAction::SetIdentity { always, options } => {
                let Some(identity) = table.columns[index].identity.clone() else {
                    return self.err(format!("column {} is not an identity column", ident(&column_name)));
                };
                let options = self.sequence_options(Some(&identity.options), "int8", options)?;
                let always = always.unwrap_or(identity.always);
                table.columns[index].identity = Some(Identity { always, options, ..identity });
            }
            AlterColumnAction::DropIdentity { if_exists } => {
                if table.columns[index].identity.take().is_none() && !if_exists {
                    return self.err(format!("column {} is not an identity column", ident(&column_name)));
                }
            }
            AlterColumnAction::SetStorage(storage) => {
                table.columns[index].storage = (storage.name != "default").then(|| storage.name.clone());
            }
            AlterColumnAction::SetCompression(method) => {
                table.columns[index].compression = (method.name != "default").then(|| method.name.clone());
            }
            AlterColumnAction::SetStatistics(target) => {
                table.columns[index].statistics = target.filter(|target| *target >= 0);
            }
            AlterColumnAction::SetParameters(parameters) => {
                set_parameters(&mut table.columns[index].parameters, parameters)
            }
            AlterColumnAction::ResetParameters(parameters) => {
                reset_parameters(&mut table.columns[index].parameters, parameters);
            }
        }
        Ok(())
    }

    /// Foreign keys in other tables that reference the table, or one of its columns.
    fn foreign_keys_to(&self, table: &QualifiedName, column: Option<&str>) -> Vec<(QualifiedName, String)> {
        let target = object_name(table);
        let mut found = Vec::new();
        for schema in self.catalog.schemas.values() {
            for other in schema.tables.values().filter(|t| t.name != *table) {
                for constraint in &other.constraints {
                    if let TableConstraintKind::ForeignKey { target: fk, .. } = &constraint.kind
                        && fk.table == target
                        && column.is_none_or(|column| fk.columns.iter().any(|c| c.name == column))
                    {
                        found.push((other.name.clone(), constraint.name.clone()));
                    }
                }
            }
        }
        found
    }

    fn apply_effect(&mut self, table: &QualifiedName, effect: Effect) {
        match effect {
            Effect::RemoveIndex(index) => {
                self.catalog.schema_mut(&index.schema).indexes.remove(&index.name);
            }
            Effect::DropColumn(column) => {
                let schema = self.catalog.schema_mut(&table.schema);
                schema.indexes.retain(|_, index| {
                    index.table != *table
                        || !index.definition.elements.iter().any(|e| expr::columns(&e.expr).contains(&column))
                });
                schema.sequences.retain(|_, s| s.owned_by.as_ref() != Some(&(table.clone(), column.clone())));
                for schema in self.catalog.schemas.values_mut() {
                    for other in schema.tables.values_mut() {
                        other.constraints.retain(|c| match &c.kind {
                            TableConstraintKind::ForeignKey { target, .. } => {
                                target.table != object_name(table)
                                    || !target.columns.iter().any(|t| t.name == column)
                            }
                            _ => true,
                        });
                    }
                }
            }
            Effect::RenameColumn(old, new) => {
                for schema in self.catalog.schemas.values_mut() {
                    for index in schema.indexes.values_mut().filter(|i| i.table == *table) {
                        for element in &mut index.definition.elements {
                            expr::rename_column(&mut element.expr, &old, &new, &[]);
                        }
                        if let Some(filter) = &mut index.definition.filter {
                            expr::rename_column(filter, &old, &new, &[]);
                        }
                    }
                    for sequence in schema.sequences.values_mut() {
                        if let Some((owner, column)) = &mut sequence.owned_by
                            && owner == table
                            && *column == old
                        {
                            *column = new.clone();
                        }
                    }
                    if let Some(renamed) = schema.tables.get_mut(&table.name).filter(|t| t.name == *table) {
                        rename_in_triggers_and_policies(renamed, &old, &new);
                    }
                    for other in schema.tables.values_mut().filter(|t| t.name != *table) {
                        for constraint in &mut other.constraints {
                            rename_in_constraint(
                                &mut constraint.kind,
                                &other.name.clone(),
                                table,
                                &old,
                                &new,
                            );
                        }
                    }
                }
            }
        }
    }

    /// Renames a table or moves it to another schema, with its indexes and
    /// sequences, and updates the references to it.
    fn move_table(&mut self, from: &QualifiedName, to: QualifiedName) -> R<()> {
        if self.catalog.relation_taken(&to) {
            return self.err(format!("relation {to} already exists"));
        }
        let mut table = self.catalog.schema_mut(&from.schema).tables.remove(&from.name).unwrap();
        table.name = to.clone();
        for column in &mut table.columns {
            if let Some(identity) = &mut column.identity {
                identity.sequence.schema = to.schema.clone();
            }
        }
        for trigger in table.triggers.values_mut() {
            trigger.definition.table = object_name(&to);
        }
        for policy in table.policies.values_mut() {
            policy.definition.table = object_name(&to);
        }
        self.catalog.schema_mut(&to.schema).tables.insert(to.name.clone(), table);

        let (old_name, new_name) = (object_name(from), object_name(&to));
        let mut moved_indexes = Vec::new();
        let mut moved_sequences = Vec::new();
        for schema in self.catalog.schemas.values_mut() {
            for (key, index) in &mut schema.indexes {
                if index.table == *from {
                    index.table = to.clone();
                    index.definition.table = new_name.clone();
                    if from.schema != to.schema {
                        moved_indexes.push(key.clone());
                    }
                }
            }
            for (key, sequence) in &mut schema.sequences {
                if let Some((owner, _)) = &mut sequence.owned_by
                    && owner == from
                {
                    *owner = to.clone();
                    if from.schema != to.schema {
                        moved_sequences.push(key.clone());
                    }
                }
            }
            for table in schema.tables.values_mut() {
                for constraint in &mut table.constraints {
                    if let TableConstraintKind::ForeignKey { target, .. } = &mut constraint.kind
                        && target.table == old_name
                    {
                        target.table = new_name.clone();
                    }
                }
                if let Some((parent, _)) = &mut table.partition_of
                    && parent == from
                {
                    *parent = to.clone();
                }
                for parent in &mut table.inherits {
                    if parent == from {
                        *parent = to.clone();
                    }
                }
            }
        }
        for key in moved_indexes {
            let mut index = self.catalog.schema_mut(&from.schema).indexes.remove(&key).unwrap();
            index.name.schema = to.schema.clone();
            self.catalog.schema_mut(&to.schema).indexes.insert(key, index);
        }
        for key in moved_sequences {
            let mut sequence = self.catalog.schema_mut(&from.schema).sequences.remove(&key).unwrap();
            sequence.name.schema = to.schema.clone();
            self.catalog.schema_mut(&to.schema).sequences.insert(key, sequence);
        }
        Ok(())
    }

    /// `ALTER INDEX`, `ALTER VIEW`, `ALTER MATERIALIZED VIEW` and `ALTER SEQUENCE`
    /// with table actions.
    fn alter_other_relation(
        &mut self,
        kind: ObjectKind,
        name: &QualifiedName,
        action: &AlterTableAction,
    ) -> R<()> {
        let schema = &name.schema;
        match action {
            AlterTableAction::OwnerTo(_) => self.ignore("ownership is not part of the schema model"),
            AlterTableAction::RenameTo(new) => {
                let new = QualifiedName::new(schema.clone(), truncate(&new.name));
                if self.catalog.relation_taken(&new) {
                    return self
                        .err_at(span_of(&object_name(&new)), format!("relation {new} already exists"));
                }
                self.move_relation(kind, name, new);
            }
            AlterTableAction::SetSchema(new_schema) if kind != ObjectKind::Index => {
                if !self.catalog.schemas.contains_key(&new_schema.name) {
                    return self.err_at(new_schema.span, format!("schema {new_schema} does not exist"));
                }
                let new = QualifiedName::new(new_schema.name.clone(), name.name.clone());
                if self.catalog.relation_taken(&new) {
                    return self.err(format!("relation {new} already exists"));
                }
                self.move_relation(kind, name, new);
            }
            AlterTableAction::AttachPartition { partition, bound: None } if kind == ObjectKind::Index => {
                self.attach_index(partition)?;
            }
            AlterTableAction::SetParameters(parameters) | AlterTableAction::ResetParameters(parameters) => {
                let set = matches!(action, AlterTableAction::SetParameters(_));
                let target = match kind {
                    ObjectKind::Index => {
                        &mut self
                            .catalog
                            .schema_mut(schema)
                            .indexes
                            .get_mut(&name.name)
                            .unwrap()
                            .definition
                            .options
                            .parameters
                    }
                    ObjectKind::View | ObjectKind::MaterializedView => {
                        &mut self.catalog.schema_mut(schema).views.get_mut(&name.name).unwrap().parameters
                    }
                    _ => return self.err("this action is not supported by the schema model"),
                };
                if set { set_parameters(target, parameters) } else { reset_parameters(target, parameters) }
            }
            AlterTableAction::SetLogged(logged) if kind == ObjectKind::Sequence => {
                let sequence = self.catalog.schema_mut(schema).sequences.get_mut(&name.name).unwrap();
                sequence.options.unlogged = !logged;
            }
            AlterTableAction::SetTablespace(tablespace) if kind == ObjectKind::Index => {
                let index = self.catalog.schema_mut(schema).indexes.get_mut(&name.name).unwrap();
                index.definition.options.tablespace = Some(tablespace.clone());
            }
            AlterTableAction::RenameColumn { from, to } if kind != ObjectKind::Index => {
                let view = self.catalog.schema_mut(schema).views.get_mut(&name.name).unwrap();
                match view.columns.iter_mut().find(|c| **c == truncate(&from.name)) {
                    Some(column) => *column = truncate(&to.name),
                    None => {
                        self.warn("only columns named in the view definition can be renamed in the model")
                    }
                }
            }
            _ => return self.err(format!("this ALTER {kind} action is not supported by the schema model")),
        }
        Ok(())
    }

    fn move_relation(&mut self, kind: ObjectKind, from: &QualifiedName, to: QualifiedName) {
        let (old_schema, new_schema) = (from.schema.clone(), to.schema.clone());
        match kind {
            ObjectKind::Index => {
                let mut index = self.catalog.schema_mut(&old_schema).indexes.remove(&from.name).unwrap();
                index.name = to.clone();
                index.definition.name = Some(ident(&to.name));
                self.catalog.schema_mut(&new_schema).indexes.insert(to.name, index);
            }
            ObjectKind::Sequence => {
                let mut sequence = self.catalog.schema_mut(&old_schema).sequences.remove(&from.name).unwrap();
                sequence.name = to.clone();
                self.catalog.schema_mut(&new_schema).sequences.insert(to.name, sequence);
                self.warn("column defaults that use the sequence are not updated by the schema model");
            }
            _ => {
                let mut view = self.catalog.schema_mut(&old_schema).views.remove(&from.name).unwrap();
                view.name = to.clone();
                for trigger in view.triggers.values_mut() {
                    trigger.definition.table = object_name(&to);
                }
                self.catalog.schema_mut(&new_schema).views.insert(to.name, view);
            }
        }
    }

    // ------------------------------------------------- alter types and others

    fn alter_type(&mut self, alter: &ast::AlterType) -> R<()> {
        let name = self.require(&alter.name, "type", |s| &s.types)?;
        for action in &alter.actions {
            let mut user_type = self.catalog.schemas[&name.schema].types[&name.name].clone();
            match (action, &mut user_type.kind) {
                (AlterTypeAction::AddValue { if_not_exists, value, position }, TypeKind::Enum(labels)) => {
                    if labels.contains(value) {
                        if *if_not_exists {
                            self.ignore("the enum label already exists");
                            continue;
                        }
                        return self
                            .err(format!("enum label {} already exists", Literal::String(value.clone())));
                    }
                    let index = match position {
                        None => labels.len(),
                        Some(EnumPosition::Before(label) | EnumPosition::After(label)) => {
                            let Some(index) = labels.iter().position(|l| l == label) else {
                                return self.err(format!(
                                    "enum label {} does not exist",
                                    Literal::String(label.clone())
                                ));
                            };
                            index + usize::from(matches!(position, Some(EnumPosition::After(_))))
                        }
                    };
                    labels.insert(index, value.clone());
                }
                (AlterTypeAction::RenameValue { from, to }, TypeKind::Enum(labels)) => {
                    if labels.contains(to) {
                        return self
                            .err(format!("enum label {} already exists", Literal::String(to.clone())));
                    }
                    let Some(label) = labels.iter_mut().find(|l| *l == from) else {
                        return self
                            .err(format!("enum label {} does not exist", Literal::String(from.clone())));
                    };
                    *label = to.clone();
                }
                (AlterTypeAction::AddAttribute { attribute, .. }, TypeKind::Composite(attributes)) => {
                    if attributes.iter().any(|a| a.name == attribute.name) {
                        return self.err_at(
                            attribute.name.span,
                            format!("attribute {} already exists", attribute.name),
                        );
                    }
                    let data_type = self.resolve_type(&attribute.data_type);
                    attributes.push(CompositeAttribute { data_type, ..attribute.clone() });
                }
                (
                    AlterTypeAction::DropAttribute { if_exists, name: attribute, .. },
                    TypeKind::Composite(attributes),
                ) => {
                    let before = attributes.len();
                    attributes.retain(|a| a.name != *attribute);
                    if attributes.len() == before {
                        if !if_exists {
                            return self
                                .err_at(attribute.span, format!("attribute {attribute} does not exist"));
                        }
                        self.ignore("the attribute does not exist");
                    }
                }
                (AlterTypeAction::AlterAttribute { attribute, .. }, TypeKind::Composite(attributes)) => {
                    let data_type = self.resolve_type(&attribute.data_type);
                    let Some(existing) = attributes.iter_mut().find(|a| a.name == attribute.name) else {
                        return self.err_at(
                            attribute.name.span,
                            format!("attribute {} does not exist", attribute.name),
                        );
                    };
                    existing.data_type = data_type;
                    existing.collation = attribute.collation.clone();
                }
                (AlterTypeAction::RenameAttribute { from, to, .. }, TypeKind::Composite(attributes)) => {
                    let Some(existing) = attributes.iter_mut().find(|a| a.name == *from) else {
                        return self.err_at(from.span, format!("attribute {from} does not exist"));
                    };
                    existing.name = to.clone();
                }
                (AlterTypeAction::RenameTo(new), _) => {
                    let new = QualifiedName::new(name.schema.clone(), truncate(&new.name));
                    return self.move_type(&name, new);
                }
                (AlterTypeAction::SetSchema(schema), _) => {
                    if !self.catalog.schemas.contains_key(&schema.name) {
                        return self.err_at(schema.span, format!("schema {schema} does not exist"));
                    }
                    let new = QualifiedName::new(schema.name.clone(), name.name.clone());
                    return self.move_type(&name, new);
                }
                (AlterTypeAction::OwnerTo(_), _) => {
                    self.ignore("ownership is not part of the schema model");
                    continue;
                }
                _ => return self.err(format!("type {name} is not of a kind that allows this change")),
            }
            *self.catalog.schema_mut(&name.schema).types.get_mut(&name.name).unwrap() = user_type;
        }
        Ok(())
    }

    /// Renames a type or moves it, and updates every use of it.
    fn move_type(&mut self, from: &QualifiedName, to: QualifiedName) -> R<()> {
        if self.catalog.schemas[&to.schema].types.contains_key(&to.name) {
            return self.err(format!("type {to} already exists"));
        }
        let mut user_type = self.catalog.schema_mut(&from.schema).types.remove(&from.name).unwrap();
        user_type.name = to.clone();
        self.catalog.schema_mut(&to.schema).types.insert(to.name.clone(), user_type);
        let (old, new) = (object_name(from), object_name(&to));
        let rename = |data_type: &mut DataType| {
            if data_type.name == old {
                data_type.name = new.clone();
            }
        };
        for schema in self.catalog.schemas.values_mut() {
            for table in schema.tables.values_mut() {
                table.columns.iter_mut().for_each(|c| rename(&mut c.data_type));
            }
            for user_type in schema.types.values_mut() {
                match &mut user_type.kind {
                    TypeKind::Composite(attributes) => {
                        attributes.iter_mut().for_each(|a| rename(&mut a.data_type))
                    }
                    TypeKind::Domain(domain) => rename(&mut domain.data_type),
                    _ => {}
                }
            }
            for function in schema.functions.values_mut() {
                let definition = &mut function.definition;
                definition.params.iter_mut().for_each(|p| rename(&mut p.data_type));
                match &mut definition.returns {
                    Some(FunctionReturns::Type(data_type)) => rename(data_type),
                    Some(FunctionReturns::Table(columns)) => columns.iter_mut().for_each(|(_, t)| rename(t)),
                    None => {}
                }
            }
        }
        // Signatures include the argument types.
        for schema in self.catalog.schemas.values_mut() {
            let functions = std::mem::take(&mut schema.functions);
            for (_, mut function) in functions {
                function.signature = signature(&function.name.name, &function.definition.params);
                schema.functions.insert(function.signature.clone(), function);
            }
        }
        Ok(())
    }

    fn alter_domain(&mut self, alter: &ast::AlterDomain) -> R<()> {
        let name = self.require(&alter.name, "domain", |s| &s.types)?;
        let mut user_type = self.catalog.schemas[&name.schema].types[&name.name].clone();
        let TypeKind::Domain(domain) = &mut user_type.kind else {
            return self.err_at(span_of(&alter.name), format!("type {name} is not a domain"));
        };
        match &alter.action {
            AlterDomainAction::SetDefault(value) => domain.default = Some(value.clone()),
            AlterDomainAction::DropDefault => domain.default = None,
            AlterDomainAction::SetNotNull => domain.not_null = true,
            AlterDomainAction::DropNotNull => domain.not_null = false,
            AlterDomainAction::AddConstraint(constraint) => {
                self.domain_constraint(&name, domain, constraint)?
            }
            AlterDomainAction::DropConstraint { if_exists, name: constraint, .. } => {
                let before = domain.checks.len();
                domain.checks.retain(|check| check.name != truncate(&constraint.name));
                if domain.checks.len() == before {
                    if !if_exists {
                        return self
                            .err_at(constraint.span, format!("constraint {constraint} does not exist"));
                    }
                    self.ignore("the constraint does not exist");
                }
            }
            AlterDomainAction::ValidateConstraint(constraint) => {
                let Some(check) =
                    domain.checks.iter_mut().find(|check| check.name == truncate(&constraint.name))
                else {
                    return self.err_at(constraint.span, format!("constraint {constraint} does not exist"));
                };
                check.not_valid = false;
            }
            AlterDomainAction::RenameConstraint { from, to } => {
                let Some(check) = domain.checks.iter_mut().find(|check| check.name == truncate(&from.name))
                else {
                    return self.err_at(from.span, format!("constraint {from} does not exist"));
                };
                check.name = truncate(&to.name);
            }
            AlterDomainAction::RenameTo(new) => {
                let new = QualifiedName::new(name.schema.clone(), truncate(&new.name));
                return self.move_type(&name, new);
            }
            AlterDomainAction::SetSchema(schema) => {
                let new = QualifiedName::new(schema.name.clone(), name.name.clone());
                return self.move_type(&name, new);
            }
            AlterDomainAction::OwnerTo(_) => {
                self.ignore("ownership is not part of the schema model");
                return Ok(());
            }
        }
        *self.catalog.schema_mut(&name.schema).types.get_mut(&name.name).unwrap() = user_type;
        Ok(())
    }

    fn alter_object(&mut self, alter: &ast::AlterObject) -> R<()> {
        if let AlterObjectAction::OwnerTo(_) = alter.action {
            self.ignore("ownership is not part of the schema model");
            return Ok(());
        }
        match (&alter.object, &alter.action) {
            (ObjectRef::Routine { signature: routine, .. }, action) => {
                let Some((schema, key)) = self.find_function(&routine.name, routine.params.as_deref())?
                else {
                    return self
                        .err_at(span_of(&routine.name), format!("function {} does not exist", routine.name));
                };
                let mut function = self.catalog.schema_mut(&schema).functions.remove(&key).unwrap();
                match action {
                    AlterObjectAction::RenameTo(new) => function.name.name = truncate(&new.name),
                    AlterObjectAction::SetSchema(new) => function.name.schema = new.name.clone(),
                    AlterObjectAction::OwnerTo(_) => unreachable!("handled above"),
                }
                if !self.catalog.schemas.contains_key(&function.name.schema) {
                    return self.err(format!("schema {} does not exist", ident(&function.name.schema)));
                }
                function.definition.name = object_name(&function.name);
                function.signature = signature(&function.name.name, &function.definition.params);
                let target = self.catalog.schema_mut(&function.name.schema.clone());
                if target.functions.contains_key(&function.signature) {
                    return self.err(format!("function {} already exists", function.signature));
                }
                target.functions.insert(function.signature.clone(), function);
                Ok(())
            }
            (ObjectRef::OnTable { kind, name, table }, AlterObjectAction::RenameTo(new))
                if matches!(kind, ObjectKind::Trigger | ObjectKind::Policy) =>
            {
                let found = self.require(table, "table", |s| &s.tables)?;
                let (old, new) = (truncate(&name.name), truncate(&new.name));
                let table = self.catalog.table_mut(&found);
                if *kind == ObjectKind::Trigger {
                    let Some(mut trigger) = table.triggers.remove(&old) else {
                        return self.err_at(name.span, format!("trigger {name} does not exist"));
                    };
                    trigger.name = new.clone();
                    trigger.definition.name = ident(&new);
                    table.triggers.insert(new, trigger);
                } else {
                    let Some(mut policy) = table.policies.remove(&old) else {
                        return self.err_at(name.span, format!("policy {name} does not exist"));
                    };
                    policy.name = new.clone();
                    policy.definition.name = ident(&new);
                    table.policies.insert(new, policy);
                }
                Ok(())
            }
            (
                ObjectRef::Named { kind: ObjectKind::Extension, name },
                AlterObjectAction::SetSchema(schema),
            ) => {
                let Some(extension) = self.catalog.extensions.get_mut(name.name()) else {
                    return self.err_at(span_of(name), format!("extension {name} does not exist"));
                };
                extension.schema = Some(schema.name.clone());
                extension.installed_in = schema.name.clone();
                Ok(())
            }
            (object, _) => {
                self.err(format!("this ALTER {} is not supported by the schema model", object.kind()))
            }
        }
    }

    // ------------------------------------------------------------------ drop

    // ------------------------------------------------------------ privileges

    fn grant(&mut self, grant: &ast::Grant) -> R<()> {
        let Some(target) = &grant.target else {
            self.ignore("role membership belongs to the server, not to the schema");
            return Ok(());
        };
        if grant.granted_by.is_some() {
            self.ignore("GRANTED BY: pgc does not keep who granted a privilege");
        }
        let roles = self.grantees(&grant.grantees)?;
        for (kind, slot) in self.grant_objects(target)? {
            let privileges = self.privileges(kind, &slot, &grant.privileges)?;
            for role in &roles {
                for (column, privilege) in &privileges {
                    let acl = self.acl_mut(&slot, column.as_deref());
                    let option = acl.entry(role.clone()).or_default().entry(*privilege).or_insert(false);
                    *option |= grant.with_grant_option;
                }
            }
        }
        Ok(())
    }

    fn revoke(&mut self, revoke: &ast::Revoke) -> R<()> {
        let Some(target) = &revoke.target else {
            self.ignore("role membership belongs to the server, not to the schema");
            return Ok(());
        };
        let roles = self.grantees(&revoke.grantees)?;
        for (kind, slot) in self.grant_objects(target)? {
            let privileges = self.privileges(kind, &slot, &revoke.privileges)?;
            // Revoking a privilege on a table revokes it on its columns too.
            let columns: Vec<String> = match &slot {
                Slot::Table(name) => self
                    .catalog
                    .table(&name.schema, &name.name)
                    .expect("found before")
                    .columns
                    .iter()
                    .map(|c| c.name.clone())
                    .collect(),
                _ => vec![],
            };
            for role in &roles {
                for (column, privilege) in &privileges {
                    let mut targets = vec![column.clone()];
                    if column.is_none() {
                        targets.extend(columns.iter().cloned().map(Some));
                    }
                    for column in targets {
                        let acl = self.acl_mut(&slot, column.as_deref());
                        let Some(held) = acl.get_mut(role) else { continue };
                        if revoke.grant_option_for {
                            if let Some(option) = held.get_mut(privilege) {
                                *option = false;
                            }
                        } else {
                            held.remove(privilege);
                        }
                        if held.is_empty() {
                            acl.remove(role);
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// The roles of `GRANT ... TO`, as an [`Acl`] keys them.
    fn grantees(&self, roles: &[Role]) -> R<Vec<String>> {
        roles
            .iter()
            .map(|role| match privileges::role_key(role) {
                Some(key) => Ok(key),
                None => self.err(format!(
                    "{role} depends on who runs the statement, which pgc cannot know; name the role instead"
                )),
            })
            .collect()
    }

    /// The objects a `GRANT` or `REVOKE` is about, with the kind of each.
    fn grant_objects(&mut self, target: &GrantTarget) -> R<Vec<(AclKind, Slot)>> {
        let mut out = Vec::new();
        match target {
            GrantTarget::Objects(objects) => {
                for object in objects {
                    match self.grant_object(object)? {
                        Some(found) => out.push(found),
                        None => return Ok(vec![]),
                    }
                }
            }
            GrantTarget::AllInSchema { kind, schemas } => {
                for schema in schemas {
                    let Some(found) = self.catalog.schemas.get(&schema.name) else {
                        return self.err_at(schema.span, format!("schema {} does not exist", schema.name));
                    };
                    match kind {
                        ObjectKind::Table => {
                            out.extend(
                                found.tables.values().map(|t| (AclKind::Table, Slot::Table(t.name.clone()))),
                            );
                            out.extend(
                                found.views.values().map(|v| (AclKind::Table, Slot::View(v.name.clone()))),
                            );
                        }
                        ObjectKind::Sequence => {
                            out.extend(
                                found
                                    .sequences
                                    .values()
                                    .map(|s| (AclKind::Sequence, Slot::Sequence(s.name.clone()))),
                            );
                            for table in found.tables.values() {
                                out.extend(table.columns.iter().filter(|c| c.identity.is_some()).map(|c| {
                                    (AclKind::Sequence, Slot::Identity(table.name.clone(), c.name.clone()))
                                }));
                            }
                        }
                        _ => {
                            let wanted = |procedure: bool| match kind {
                                ObjectKind::Function => !procedure,
                                ObjectKind::Procedure => procedure,
                                _ => true,
                            };
                            out.extend(
                                found.functions.iter().filter(|(_, f)| wanted(f.definition.procedure)).map(
                                    |(key, _)| {
                                        (AclKind::Function, Slot::Function(schema.name.clone(), key.clone()))
                                    },
                                ),
                            );
                        }
                    }
                }
            }
            GrantTarget::Future(_) => {
                return self.err("ON TABLES and the like are for ALTER DEFAULT PRIVILEGES");
            }
        }
        Ok(out)
    }

    /// The object of a `GRANT`, or `None` when its privileges are not part of
    /// the schema model.
    fn grant_object(&mut self, object: &ObjectRef) -> R<Option<(AclKind, Slot)>> {
        let (kind, name) = match object {
            ObjectRef::Routine { signature, .. } => {
                let Some((schema, key)) = self.find_function(&signature.name, signature.params.as_deref())?
                else {
                    return self.err_at(
                        span_of(&signature.name),
                        format!("function {} does not exist", signature.name),
                    );
                };
                return Ok(Some((AclKind::Function, Slot::Function(schema, key))));
            }
            ObjectRef::Named { kind, name } => (*kind, name),
            _ => {
                return self.err("privileges are granted on tables, sequences, functions, schemas and types");
            }
        };
        let span = span_of(name);
        let found = match kind {
            ObjectKind::Table
            | ObjectKind::View
            | ObjectKind::MaterializedView
            | ObjectKind::ForeignTable => {
                if let Some(table) = self.find(name, |s| &s.tables) {
                    (AclKind::Table, Slot::Table(table))
                } else if let Some(view) = self.find(name, |s| &s.views) {
                    (AclKind::Table, Slot::View(view))
                } else if let Some(sequence) = self.find(name, |s| &s.sequences) {
                    (AclKind::Sequence, Slot::Sequence(sequence))
                } else if let Some((table, column)) = self.find_identity(name) {
                    (AclKind::Sequence, Slot::Identity(table, column))
                } else {
                    return self.err_at(span, format!("relation {name} does not exist"));
                }
            }
            ObjectKind::Sequence => match self.find(name, |s| &s.sequences) {
                Some(sequence) => (AclKind::Sequence, Slot::Sequence(sequence)),
                None => match self.find_identity(name) {
                    Some((table, column)) => (AclKind::Sequence, Slot::Identity(table, column)),
                    None => return self.err_at(span, format!("sequence {name} does not exist")),
                },
            },
            ObjectKind::Type | ObjectKind::Domain => match self.find(name, |s| &s.types) {
                Some(found) => (AclKind::Type, Slot::Type(found)),
                None => return self.err_at(span, format!("type {name} does not exist")),
            },
            ObjectKind::Schema => {
                if !self.catalog.schemas.contains_key(name.name()) {
                    return self.err_at(span, format!("schema {name} does not exist"));
                }
                (AclKind::Schema, Slot::Schema(name.name().to_string()))
            }
            ObjectKind::Database | ObjectKind::Tablespace => {
                self.ignore(
                    "privileges on databases and tablespaces belong to the server, not to the schema",
                );
                return Ok(None);
            }
            _ => {
                self.ignore(&format!("privileges on a {kind} are not part of the schema model"));
                return Ok(None);
            }
        };
        Ok(Some(found))
    }

    /// The identity column whose sequence has this name: its table and name.
    fn find_identity(&self, name: &ObjectName) -> Option<(QualifiedName, String)> {
        let wanted = truncate(name.name());
        let schemas: Vec<String> = match name.schema() {
            Some(schema) => vec![schema.to_string()],
            None => self.catalog.search_path.clone(),
        };
        schemas.iter().filter_map(|s| self.catalog.schemas.get(s)).find_map(|schema| {
            schema.tables.values().find_map(|table| {
                let column = table
                    .columns
                    .iter()
                    .find(|c| c.identity.as_ref().is_some_and(|i| i.sequence.name == wanted))?;
                Some((table.name.clone(), column.name.clone()))
            })
        })
    }

    /// The privileges given or taken, each on the object or on one column.
    fn privileges(
        &self,
        kind: AclKind,
        slot: &Slot,
        privileges: &Privileges,
    ) -> R<Vec<(Option<String>, privileges::Privilege)>> {
        let check_column = |this: &Self, column: &Ident| -> R<String> {
            let name = truncate(&column.name);
            match slot {
                Slot::Table(table)
                    if this
                        .catalog
                        .table(&table.schema, &table.name)
                        .expect("found before")
                        .column(&name)
                        .is_some() =>
                {
                    Ok(name)
                }
                Slot::Table(table) => {
                    this.err_at(column.span, format!("column {name} of {table} does not exist"))
                }
                Slot::View(_) => this.err_at(
                    column.span,
                    "pgc does not model privileges on the columns of views; grant on the whole view",
                ),
                _ => this
                    .err_at(column.span, format!("a {} has no columns to grant privileges on", kind.name())),
            }
        };
        let mut out = Vec::new();
        match privileges {
            Privileges::All(columns) if columns.is_empty() => {
                out.extend(kind.all().iter().map(|p| (None, *p)))
            }
            Privileges::All(columns) => {
                for column in columns {
                    let name = check_column(self, column)?;
                    out.extend(AclKind::Column.all().iter().map(|p| (Some(name.clone()), *p)));
                }
            }
            Privileges::List(list) => {
                for privilege in list {
                    let Some(parsed) = privileges::Privilege::parse(&privilege.name.name) else {
                        return self.err_at(
                            privilege.name.span,
                            format!("unrecognized privilege type {}", privilege.name.name),
                        );
                    };
                    let on = if privilege.columns.is_empty() { kind } else { AclKind::Column };
                    if !on.all().contains(&parsed) {
                        return self.err_at(
                            privilege.name.span,
                            format!("invalid privilege type {} for {}", parsed.name(), on.name()),
                        );
                    }
                    if privilege.columns.is_empty() {
                        out.push((None, parsed));
                    }
                    for column in &privilege.columns {
                        out.push((Some(check_column(self, column)?), parsed));
                    }
                }
            }
        }
        Ok(out)
    }

    fn acl_mut(&mut self, slot: &Slot, column: Option<&str>) -> &mut Acl {
        match slot {
            Slot::Schema(name) => &mut self.catalog.schema_mut(name).acl,
            Slot::Table(name) => {
                let table =
                    self.catalog.schema_mut(&name.schema).tables.get_mut(&name.name).expect("found before");
                match column {
                    Some(column) => {
                        &mut table.columns.iter_mut().find(|c| c.name == column).expect("checked before").acl
                    }
                    None => &mut table.acl,
                }
            }
            Slot::View(name) => {
                &mut self.catalog.schema_mut(&name.schema).views.get_mut(&name.name).expect("found").acl
            }
            Slot::Sequence(name) => {
                &mut self.catalog.schema_mut(&name.schema).sequences.get_mut(&name.name).expect("found").acl
            }
            Slot::Function(schema, key) => {
                &mut self.catalog.schema_mut(schema).functions.get_mut(key).expect("found").acl
            }
            Slot::Identity(table, column) => {
                let table =
                    self.catalog.schema_mut(&table.schema).tables.get_mut(&table.name).expect("found");
                let column = table.columns.iter_mut().find(|c| c.name == *column).expect("found");
                &mut column.identity.as_mut().expect("an identity column").acl
            }
            Slot::Type(name) => {
                &mut self.catalog.schema_mut(&name.schema).types.get_mut(&name.name).expect("found").acl
            }
        }
    }

    fn drop(&mut self, object: &ObjectRef, drop: &ast::Drop) -> R<()> {
        let missing = |this: &mut Self, what: &str, name: &dyn fmt::Display, span: Span| {
            if drop.if_exists {
                this.ignore("the object does not exist");
                Ok(())
            } else {
                this.err_at(span, format!("{what} {name} does not exist"))
            }
        };
        match object {
            ObjectRef::Named { kind, name } => {
                let span = span_of(name);
                match kind {
                    ObjectKind::Table => {
                        let Some(found) = self.find(name, |s| &s.tables) else {
                            return missing(self, "table", name, span);
                        };
                        let dependents = self.foreign_keys_to(&found, None);
                        if let Some((other, constraint)) = dependents.first()
                            && !drop.cascade
                        {
                            return self.err_at(
                                span,
                                format!(
                                    "constraint {} on table {other} depends on table {found}; use CASCADE",
                                    ident(constraint)
                                ),
                            );
                        }
                        for (other, constraint) in dependents {
                            self.catalog.table_mut(&other).constraints.retain(|c| c.name != constraint);
                        }
                        self.drop_table(&found);
                    }
                    ObjectKind::View | ObjectKind::MaterializedView => {
                        let materialized = *kind == ObjectKind::MaterializedView;
                        let found = self.find(name, |s| &s.views);
                        let Some(found) = found.filter(|f| {
                            self.catalog.schemas[&f.schema].views[&f.name].materialized == materialized
                        }) else {
                            return missing(self, &kind.to_string().to_lowercase(), name, span);
                        };
                        let schema = self.catalog.schema_mut(&found.schema);
                        schema.views.remove(&found.name);
                        schema.indexes.retain(|_, index| index.table != found);
                    }
                    ObjectKind::Index => {
                        let Some(found) = self.find(name, |s| &s.indexes) else {
                            return missing(self, "index", name, span);
                        };
                        self.catalog.schema_mut(&found.schema).indexes.remove(&found.name);
                    }
                    ObjectKind::Sequence => {
                        let Some(found) = self.find(name, |s| &s.sequences) else {
                            return missing(self, "sequence", name, span);
                        };
                        self.catalog.schema_mut(&found.schema).sequences.remove(&found.name);
                    }
                    ObjectKind::Schema => {
                        let Some(schema) = self.catalog.schemas.get(name.name()) else {
                            return missing(self, "schema", name, span);
                        };
                        let empty = schema.tables.is_empty()
                            && schema.views.is_empty()
                            && schema.sequences.is_empty()
                            && schema.types.is_empty()
                            && schema.functions.is_empty();
                        if !empty && !drop.cascade {
                            return self.err_at(span, format!("schema {name} is not empty; use CASCADE"));
                        }
                        self.catalog.schemas.remove(name.name());
                    }
                    ObjectKind::Type | ObjectKind::Domain => {
                        let Some(found) = self.find(name, |s| &s.types) else {
                            return missing(self, "type", name, span);
                        };
                        if self.type_is_used(&found) {
                            return self
                                .err_at(span, format!("type {found} is still in use; drop its uses first"));
                        }
                        self.catalog.schema_mut(&found.schema).types.remove(&found.name);
                    }
                    ObjectKind::Extension => {
                        if self.catalog.extensions.remove(name.name()).is_none() {
                            return missing(self, "extension", name, span);
                        }
                    }
                    _ => return self.err(format!("DROP {kind} is not supported by the schema model")),
                }
            }
            ObjectRef::Routine { signature, .. } => {
                let Some((schema, key)) = self.find_function(&signature.name, signature.params.as_deref())?
                else {
                    return missing(self, "function", &signature.name, span_of(&signature.name));
                };
                self.catalog.schema_mut(&schema).functions.remove(&key);
            }
            ObjectRef::OnTable { kind, name, table } => {
                let Some(found) = self.find(table, |s| &s.tables).or_else(|| self.find(table, |s| &s.views))
                else {
                    return missing(self, "table", table, span_of(table));
                };
                let key = truncate(&name.name);
                let schema = self.catalog.schema_mut(&found.schema);
                let removed = match (kind, schema.tables.get_mut(&found.name)) {
                    (ObjectKind::Trigger, Some(table)) => table.triggers.remove(&key).is_some(),
                    (ObjectKind::Policy, Some(table)) => table.policies.remove(&key).is_some(),
                    (ObjectKind::Trigger, None) => {
                        schema.views.get_mut(&found.name).is_some_and(|v| v.triggers.remove(&key).is_some())
                    }
                    _ => return self.err(format!("DROP {kind} is not supported by the schema model")),
                };
                if !removed {
                    return missing(self, &kind.to_string().to_lowercase(), name, name.span);
                }
            }
            ObjectRef::DomainConstraint { .. } => return self.err("use ALTER DOMAIN ... DROP CONSTRAINT"),
        }
        Ok(())
    }

    fn drop_table(&mut self, table: &QualifiedName) {
        let schema = self.catalog.schema_mut(&table.schema);
        schema.tables.remove(&table.name);
        schema.indexes.retain(|_, index| index.table != *table);
        schema.sequences.retain(|_, s| s.owned_by.as_ref().is_none_or(|(owner, _)| owner != table));
        // Partitions go with their parent.
        let partitions: Vec<QualifiedName> = self
            .catalog
            .schemas
            .values()
            .flat_map(|s| s.tables.values())
            .filter(|t| t.partition_of.as_ref().is_some_and(|(parent, _)| parent == table))
            .map(|t| t.name.clone())
            .collect();
        for partition in partitions {
            self.drop_table(&partition);
        }
    }

    fn type_is_used(&self, name: &QualifiedName) -> bool {
        let target = object_name(name);
        self.catalog.schemas.values().any(|schema| {
            schema.tables.values().flat_map(|t| &t.columns).any(|c| c.data_type.name == target)
                || schema.types.values().any(|t| match &t.kind {
                    TypeKind::Composite(attributes) => attributes.iter().any(|a| a.data_type.name == target),
                    TypeKind::Domain(domain) => domain.data_type.name == target,
                    _ => false,
                })
        })
    }

    // --------------------------------------------------------------- comment

    fn comment(&mut self, object: &ObjectRef, text: Option<String>) -> R<()> {
        let slot: &mut Option<String> = match object {
            ObjectRef::Named { kind, name } => {
                let span = span_of(name);
                match kind {
                    ObjectKind::Schema => match self.catalog.schemas.get_mut(name.name()) {
                        Some(schema) => &mut schema.comment,
                        None => return self.err_at(span, format!("schema {name} does not exist")),
                    },
                    ObjectKind::Extension => match self.catalog.extensions.get_mut(name.name()) {
                        Some(extension) => &mut extension.comment,
                        None => return self.err_at(span, format!("extension {name} does not exist")),
                    },
                    ObjectKind::Table | ObjectKind::ForeignTable => {
                        let found = self.require(name, "table", |s| &s.tables)?;
                        &mut self.catalog.table_mut(&found).comment
                    }
                    ObjectKind::View | ObjectKind::MaterializedView => {
                        let found = self.require(name, "view", |s| &s.views)?;
                        &mut self
                            .catalog
                            .schema_mut(&found.schema)
                            .views
                            .get_mut(&found.name)
                            .unwrap()
                            .comment
                    }
                    ObjectKind::Index => {
                        if self.find(name, |s| &s.indexes).is_none()
                            && let Some((table, constraint)) = self.find_constraint_index(name)
                        {
                            let table = self.catalog.table_mut(&table);
                            let found = table.constraints.iter_mut().find(|c| c.name == constraint);
                            found.expect("the constraint was found").index_comment = text;
                            return Ok(());
                        }
                        let found = self.require(name, "index", |s| &s.indexes)?;
                        &mut self
                            .catalog
                            .schema_mut(&found.schema)
                            .indexes
                            .get_mut(&found.name)
                            .unwrap()
                            .comment
                    }
                    ObjectKind::Sequence => {
                        let found = self.require(name, "sequence", |s| &s.sequences)?;
                        &mut self
                            .catalog
                            .schema_mut(&found.schema)
                            .sequences
                            .get_mut(&found.name)
                            .unwrap()
                            .comment
                    }
                    ObjectKind::Type | ObjectKind::Domain => {
                        let found = self.require(name, "type", |s| &s.types)?;
                        &mut self
                            .catalog
                            .schema_mut(&found.schema)
                            .types
                            .get_mut(&found.name)
                            .unwrap()
                            .comment
                    }
                    ObjectKind::Column => {
                        let Some((column, table)) = name.0.split_last() else {
                            unreachable!("names are not empty")
                        };
                        if table.is_empty() {
                            return self.err_at(span, "a column comment needs the table name");
                        }
                        let table_name = ObjectName(table.to_vec());
                        let column = truncate(&column.name);
                        if let Some(found) = self.find(&table_name, |s| &s.tables) {
                            match self.catalog.table_mut(&found).columns.iter_mut().find(|c| c.name == column)
                            {
                                Some(column) => &mut column.comment,
                                None => return self.err_at(span, format!("column {name} does not exist")),
                            }
                        } else if self.find(&table_name, |s| &s.views).is_some() {
                            self.ignore("comments on view columns are not part of the schema model");
                            return Ok(());
                        } else {
                            return self.err_at(span, format!("table {table_name} does not exist"));
                        }
                    }
                    _ => {
                        self.ignore("comments on this kind of object are not part of the schema model");
                        return Ok(());
                    }
                }
            }
            ObjectRef::Routine { signature, .. } => {
                let Some((schema, key)) = self.find_function(&signature.name, signature.params.as_deref())?
                else {
                    return self.err_at(
                        span_of(&signature.name),
                        format!("function {} does not exist", signature.name),
                    );
                };
                &mut self.catalog.schema_mut(&schema).functions.get_mut(&key).unwrap().comment
            }
            ObjectRef::OnTable { kind, name, table } => {
                let found = match self.find(table, |s| &s.tables) {
                    Some(found) => found,
                    None => {
                        self.require(table, "table", |s| &s.views)?;
                        self.ignore("comments on objects of views are not part of the schema model");
                        return Ok(());
                    }
                };
                let key = truncate(&name.name);
                let table = self.catalog.table_mut(&found);
                let slot = match kind {
                    ObjectKind::Trigger => table.triggers.get_mut(&key).map(|t| &mut t.comment),
                    ObjectKind::Policy => table.policies.get_mut(&key).map(|p| &mut p.comment),
                    ObjectKind::Constraint => match table.constraints.iter().position(|c| c.name == key) {
                        Some(index) => Some(&mut table.constraints[index].comment),
                        None => {
                            let not_null = table
                                .columns
                                .iter()
                                .position(|c| table.not_null_name(c).as_deref() == Some(&*key));
                            not_null.map(|index| &mut table.columns[index].not_null_comment)
                        }
                    },
                    _ => {
                        self.ignore("comments on this kind of object are not part of the schema model");
                        return Ok(());
                    }
                };
                match slot {
                    Some(slot) => slot,
                    None => {
                        let what = kind.to_string().to_lowercase();
                        return Err(SchemaError {
                            message: format!("{what} {name} does not exist"),
                            span: name.span,
                        });
                    }
                }
            }
            ObjectRef::DomainConstraint { name, domain } => {
                let found = self.require(domain, "domain", |s| &s.types)?;
                let user_type = self.catalog.schema_mut(&found.schema).types.get_mut(&found.name).unwrap();
                let check = match &mut user_type.kind {
                    TypeKind::Domain(domain) => {
                        domain.checks.iter_mut().find(|c| c.name == truncate(&name.name))
                    }
                    _ => None,
                };
                match check {
                    Some(check) => &mut check.comment,
                    None => {
                        let message = format!("constraint {name} of domain {found} does not exist");
                        return Err(SchemaError { message, span: name.span });
                    }
                }
            }
        };
        *slot = text;
        Ok(())
    }
}

// ------------------------------------------------------------------- helpers

/// A parent's column as a child table gets it: with its default and
/// generation expression, and with identity reduced to `NOT NULL`.
fn inherit_column(parent: &Table, column: &Column, inherited: bool) -> Column {
    Column {
        inherited,
        not_null: column.not_null,
        // Inherited `NOT NULL` constraints keep the parent's name.
        not_null_name: parent.not_null_name(column),
        // A new table is empty, so its constraints are valid.
        not_null_not_valid: false,
        collation: column.collation.clone(),
        default: column.default.clone(),
        generated: column.generated.clone(),
        ..new_column(column.name.clone(), column.data_type.clone())
    }
}

/// A column with the same name and type, and nothing else.
pub(super) fn blank_column(column: &Column) -> Column {
    new_column(column.name.clone(), column.data_type.clone())
}

fn new_column(name: String, data_type: DataType) -> Column {
    Column {
        name,
        inherited: false,
        data_type,
        not_null_name: None,
        not_null_declared: false,
        not_null_not_valid: false,
        not_null_comment: None,
        collation: None,
        not_null: false,
        default: None,
        generated: None,
        identity: None,
        storage: None,
        compression: None,
        statistics: None,
        parameters: vec![],
        comment: None,
        acl: Acl::new(),
    }
}

fn pending_from(constraint: &TableConstraint) -> Pending {
    Pending {
        name: constraint.name.clone(),
        kind: constraint.kind.clone(),
        attributes: constraint.attributes.clone(),
    }
}

/// Keeps only the attributes that differ from the defaults.
fn normalize_attributes(attributes: &ConstraintAttributes) -> ConstraintAttributes {
    let initially_deferred = attributes.initially_deferred == Some(true);
    ConstraintAttributes {
        // INITIALLY DEFERRED implies DEFERRABLE.
        deferrable: (attributes.deferrable == Some(true) || initially_deferred).then_some(true),
        initially_deferred: initially_deferred.then_some(true),
        enforced: (attributes.enforced == Some(false)).then_some(false),
        not_valid: attributes.not_valid,
        no_inherit: attributes.no_inherit,
    }
}

/// Drops sort options that only restate the defaults.
fn normalize_index_element(element: &mut IndexElement) {
    match (&element.direction, element.nulls) {
        (Some(SortDirection::Asc) | None, Some(NullsOrder::Last))
        | (Some(SortDirection::Desc), Some(NullsOrder::First)) => {
            element.nulls = None;
        }
        _ => {}
    }
    if element.direction == Some(SortDirection::Asc) {
        element.direction = None;
    }
}

/// The name PostgreSQL uses for an index column when naming the index.
fn index_column_name(element: &IndexElement) -> String {
    expr::figure_colname(&element.expr).map_or_else(|| "expr".into(), |(name, _)| name)
}

fn constraint_uses_column(kind: &TableConstraintKind, column: &str) -> bool {
    match kind {
        TableConstraintKind::PrimaryKey { key: ConstraintKey::Columns { columns, .. }, .. }
        | TableConstraintKind::Unique { key: ConstraintKey::Columns { columns, .. }, .. }
        | TableConstraintKind::ForeignKey { columns, .. } => columns.iter().any(|c| c.name == column),
        TableConstraintKind::Check(expr) => expr::columns(expr).iter().any(|c| c == column),
        TableConstraintKind::Exclude { elements, .. } => {
            elements.iter().any(|e| expr::columns(&e.element.expr).iter().any(|c| c == column))
        }
        _ => false,
    }
}

/// Renames a column of `renamed_table` in a constraint of `owner`.
fn rename_in_constraint(
    kind: &mut TableConstraintKind,
    owner: &QualifiedName,
    renamed_table: &QualifiedName,
    old: &str,
    new: &str,
) {
    let rename = |columns: &mut Vec<Ident>| {
        for column in columns.iter_mut().filter(|c| c.name == old) {
            column.name = new.into();
        }
    };
    match kind {
        TableConstraintKind::ForeignKey { columns, target, .. } => {
            if owner == renamed_table {
                rename(columns);
            }
            if target.table == object_name(renamed_table) {
                rename(&mut target.columns);
            }
        }
        _ if owner != renamed_table => {}
        TableConstraintKind::PrimaryKey { key: ConstraintKey::Columns { columns, .. }, .. }
        | TableConstraintKind::Unique { key: ConstraintKey::Columns { columns, .. }, .. } => rename(columns),
        TableConstraintKind::Check(expr) => expr::rename_column(expr, old, new, &[]),
        TableConstraintKind::Exclude { elements, .. } => {
            for element in elements {
                expr::rename_column(&mut element.element.expr, old, new, &[]);
            }
        }
        _ => {}
    }
}

/// PostgreSQL follows column renames in trigger conditions and columns, and
/// in policy expressions.
fn rename_in_triggers_and_policies(table: &mut Table, old: &str, new: &str) {
    for trigger in table.triggers.values_mut() {
        let definition = &mut trigger.definition;
        if let Some(when) = &mut definition.when {
            expr::rename_column(when, old, new, &["new", "old"]);
        }
        for event in &mut definition.events {
            if let ast::TriggerEvent::Update(columns) = event {
                columns.iter_mut().filter(|c| c.name == old).for_each(|c| c.name = new.into());
            }
        }
    }
    for policy in table.policies.values_mut() {
        let definition = &mut policy.definition;
        for expr in definition.using.iter_mut().chain(definition.with_check.iter_mut()) {
            expr::rename_column(expr, old, new, &[]);
        }
    }
}

fn set_parameters(target: &mut Vec<Parameter>, parameters: &[Parameter]) {
    for parameter in parameters {
        match target.iter_mut().find(|p| p.name == parameter.name) {
            Some(existing) => *existing = parameter.clone(),
            None => target.push(parameter.clone()),
        }
    }
}

fn reset_parameters(target: &mut Vec<Parameter>, parameters: &[Parameter]) {
    target.retain(|p| !parameters.iter().any(|reset| reset.name == p.name));
}

/// `name(type, ...)` with the input argument types.
fn signature(name: &str, params: &[FunctionParam]) -> String {
    signature_with(name, params, Clone::clone)
}

fn signature_with(name: &str, params: &[FunctionParam], resolve: impl Fn(&DataType) -> DataType) -> String {
    let inputs: Vec<String> = params
        .iter()
        .filter(|p| !matches!(p.mode, Some(ParamMode::Out)))
        .map(|p| resolve(&p.data_type).to_string())
        .collect();
    format!("{}({})", ident(name), inputs.join(", "))
}

/// Splits a search path setting such as `a, "B"`, as PostgreSQL does.
fn split_search_path(value: &str) -> Vec<String> {
    let mut names = Vec::new();
    for part in value.split(',').map(str::trim) {
        match part.strip_prefix('"').and_then(|p| p.strip_suffix('"')) {
            Some(quoted) => names.push(quoted.replace("\"\"", "\"")),
            None => names.push(part.to_lowercase()),
        }
    }
    names
}

/// The value of `SELECT pg_catalog.set_config('search_path', value, ...)`,
/// which `pg_dump` writes.
fn search_path_config(query: &ast::Query) -> Option<String> {
    let SetExpr::Select(select) = &query.body else { return None };
    let [SelectItem { expr, .. }] = &select.items[..] else { return None };
    let ExprKind::Function(call) = &expr.kind else { return None };
    let literal = |i: usize| match call.args.get(i).map(|a| &a.value.kind) {
        Some(ExprKind::Literal(Literal::String(value))) => Some(value.clone()),
        _ => None,
    };
    (call.name.name() == "set_config" && literal(0)? == "search_path").then(|| literal(1))?
}
