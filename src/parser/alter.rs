//! Statements about existing objects: `ALTER`, `DROP`, `COMMENT`, `GRANT`, `REVOKE`.

use super::*;

impl Parser<'_> {
    fn opt_if_exists(&mut self) -> bool {
        self.eat_all(&[K::If, K::Exists])
    }

    // ------------------------------------------------------ object references

    fn parse_object_kind(&mut self) -> Result<ObjectKind> {
        let T::Keyword(keyword) = *self.peek() else { return self.unexpected("an object type") };
        let kind = match keyword {
            K::Table => ObjectKind::Table,
            K::Index => ObjectKind::Index,
            K::View => ObjectKind::View,
            K::Sequence => ObjectKind::Sequence,
            K::Schema => ObjectKind::Schema,
            K::Type => ObjectKind::Type,
            K::Domain => ObjectKind::Domain,
            K::Extension => ObjectKind::Extension,
            K::Collation => ObjectKind::Collation,
            K::Statistics => ObjectKind::Statistics,
            K::Database => ObjectKind::Database,
            K::Role => ObjectKind::Role,
            K::Tablespace => ObjectKind::Tablespace,
            K::Language => ObjectKind::Language,
            K::Function => ObjectKind::Function,
            K::Procedure => ObjectKind::Procedure,
            K::Routine => ObjectKind::Routine,
            K::Aggregate => ObjectKind::Aggregate,
            K::Trigger => ObjectKind::Trigger,
            K::Policy => ObjectKind::Policy,
            K::Rule => ObjectKind::Rule,
            K::Constraint => ObjectKind::Constraint,
            K::Column => ObjectKind::Column,
            K::Materialized if self.nth_at(1, K::View) => {
                self.bump();
                ObjectKind::MaterializedView
            }
            K::Foreign if self.nth_at(1, K::Table) => {
                self.bump();
                ObjectKind::ForeignTable
            }
            _ => return self.unsupported(format!("{} objects", keyword.describe())),
        };
        self.bump();
        Ok(kind)
    }

    fn parse_object_ref(&mut self, kind: ObjectKind) -> Result<ObjectRef> {
        match kind {
            ObjectKind::Function | ObjectKind::Procedure | ObjectKind::Routine | ObjectKind::Aggregate => {
                let name = self.parse_function_name()?;
                let params = if self.at(T::LParen) && self.nth_at(1, "*") {
                    self.parenthesized(|p| p.expect("*"))?;
                    Some(vec![])
                } else if self.at(T::LParen) || kind == ObjectKind::Aggregate {
                    Some(self.parse_function_params()?)
                } else {
                    None
                };
                Ok(ObjectRef::Routine { kind, signature: RoutineSignature { name, params } })
            }
            ObjectKind::Trigger | ObjectKind::Policy | ObjectKind::Rule | ObjectKind::Constraint => {
                let name = self.parse_col_id()?;
                self.expect(K::On)?;
                if kind == ObjectKind::Constraint && self.at(K::Domain) && self.nth_is_col_id(1) {
                    self.bump();
                    return Ok(ObjectRef::DomainConstraint { name, domain: self.parse_object_name()? });
                }
                Ok(ObjectRef::OnTable { kind, name, table: self.parse_object_name()? })
            }
            ObjectKind::Type | ObjectKind::Domain => {
                // Allows `TYPE integer`, for grants and comments on built-in types.
                Ok(ObjectRef::Named { kind, name: self.parse_data_type()?.name })
            }
            _ => Ok(ObjectRef::Named { kind, name: self.parse_object_name()? }),
        }
    }

    // --------------------------------------------------------- DROP, COMMENT

    pub(super) fn parse_drop(&mut self) -> Result<StatementKind> {
        self.expect(K::Drop)?;
        let kind = self.parse_object_kind()?;
        if matches!(kind, ObjectKind::Column | ObjectKind::Constraint) {
            return self.fail(ErrorKind::Syntax, "columns and constraints are dropped with ALTER TABLE");
        }
        let concurrently = kind == ObjectKind::Index && self.eat(K::Concurrently);
        let if_exists = self.opt_if_exists();
        // Objects that belong to a table are dropped one at a time.
        let objects = if matches!(kind, ObjectKind::Trigger | ObjectKind::Policy | ObjectKind::Rule) {
            vec![self.parse_object_ref(kind)?]
        } else {
            self.comma_separated(|p| p.parse_object_ref(kind))?
        };
        if kind == ObjectKind::Database && !self.at(T::Semicolon) && !self.at(T::Eof) {
            return self.unsupported("DROP DATABASE options");
        }
        let cascade = self.opt_cascade();
        Ok(StatementKind::Drop(Drop { objects, if_exists, concurrently, cascade }))
    }

    pub(super) fn parse_comment(&mut self) -> Result<StatementKind> {
        self.expect_all(&[K::Comment, K::On])?;
        let kind = self.parse_object_kind()?;
        let object = self.parse_object_ref(kind)?;
        self.expect(K::Is)?;
        let text = if self.eat(K::Null) { None } else { Some(self.parse_string()?) };
        Ok(StatementKind::Comment(Comment { object, text }))
    }

    // ------------------------------------------------------------- privileges

    /// `default` is set inside `ALTER DEFAULT PRIVILEGES`.
    pub(super) fn parse_grant(&mut self, default: bool) -> Result<Grant> {
        self.expect(K::Grant)?;
        let privileges = self.parse_privileges()?;
        let target = self.opt_grant_target(default)?;
        self.expect(K::To)?;
        let grantees = self.comma_separated(Self::parse_grantee)?;
        let with_grant_option = if self.eat(K::With) {
            let keyword = if target.is_some() { K::Grant } else { K::Admin };
            if target.is_none() && !self.at_all(&[K::Admin, K::Option]) {
                return self.unsupported("role membership options");
            }
            self.expect_all(&[keyword, K::Option])?;
            true
        } else {
            false
        };
        let granted_by = self.opt_granted_by()?;
        Ok(Grant { privileges, target, grantees, with_grant_option, granted_by })
    }

    pub(super) fn parse_revoke(&mut self, default: bool) -> Result<Revoke> {
        self.expect(K::Revoke)?;
        let membership_option = matches!(self.peek(), T::Keyword(K::Inherit | K::Set));
        if membership_option && self.nth_at(1, K::Option) {
            return self.unsupported("role membership options");
        }
        let grant_option_for =
            self.eat_all(&[K::Grant, K::Option, K::For]) || self.eat_all(&[K::Admin, K::Option, K::For]);
        let privileges = self.parse_privileges()?;
        let target = self.opt_grant_target(default)?;
        self.expect(K::From)?;
        let grantees = self.comma_separated(Self::parse_grantee)?;
        let granted_by = self.opt_granted_by()?;
        let cascade = self.opt_cascade();
        Ok(Revoke { grant_option_for, privileges, target, grantees, granted_by, cascade })
    }

    fn parse_grantee(&mut self) -> Result<Role> {
        // An obsolete noise word.
        if self.at(K::Group) {
            self.bump();
        }
        self.parse_role()
    }

    fn opt_granted_by(&mut self) -> Result<Option<Role>> {
        if self.eat_all(&[K::Granted, K::By]) { self.parse_role().map(Some) } else { Ok(None) }
    }

    fn parse_privileges(&mut self) -> Result<Privileges> {
        if self.eat(K::All) {
            self.eat(K::Privileges);
            return self.opt_column_list().map(Privileges::All);
        }
        let list = self.comma_separated(|p| {
            let reserved = matches!(p.peek(), T::Keyword(K::Select | K::References | K::Create));
            let name = if reserved { p.parse_label()? } else { p.parse_non_reserved()? };
            Ok(Privilege { name, columns: p.opt_column_list()? })
        })?;
        Ok(Privileges::List(list))
    }

    fn opt_grant_target(&mut self, default: bool) -> Result<Option<GrantTarget>> {
        if !self.eat(K::On) {
            if default {
                return self.unexpected("ON");
            }
            return Ok(None);
        }
        if default {
            return Ok(Some(GrantTarget::Future(self.parse_plural_object_kind(true)?)));
        }
        if self.eat(K::All) {
            let kind = self.parse_plural_object_kind(false)?;
            self.expect_all(&[K::In, K::Schema])?;
            let schemas = self.comma_separated(Self::parse_col_id)?;
            return Ok(Some(GrantTarget::AllInSchema { kind, schemas }));
        }
        // The kind can be omitted for tables, and most kinds are valid names.
        let explicit = matches!(self.peek(), T::Keyword(_))
            && (self.nth_is_name(1, NON_RESERVED) || self.at(K::Foreign));
        let kind = if explicit { self.parse_object_kind()? } else { ObjectKind::Table };
        let objects = self.comma_separated(|p| p.parse_object_ref(kind))?;
        Ok(Some(GrantTarget::Objects(objects)))
    }

    fn parse_plural_object_kind(&mut self, default: bool) -> Result<ObjectKind> {
        for (keyword, kind) in [
            (K::Tables, ObjectKind::Table),
            (K::Sequences, ObjectKind::Sequence),
            (K::Functions, ObjectKind::Function),
            (K::Routines, ObjectKind::Routine),
        ] {
            if self.eat(keyword) {
                return Ok(kind);
            }
        }
        if default && self.eat(K::Types) {
            return Ok(ObjectKind::Type);
        }
        if default && self.eat(K::Schemas) {
            return Ok(ObjectKind::Schema);
        }
        if !default && self.eat(K::Procedures) {
            return Ok(ObjectKind::Procedure);
        }
        if self.at(K::Large) {
            return self.unsupported("LARGE OBJECTS");
        }
        self.unexpected("TABLES, SEQUENCES, FUNCTIONS or another plural object type")
    }

    fn parse_alter_default_privileges(&mut self) -> Result<StatementKind> {
        self.expect_all(&[K::Default, K::Privileges])?;
        let (mut for_roles, mut in_schemas) = (vec![], vec![]);
        loop {
            if self.eat(K::For) {
                if !self.eat(K::Role) {
                    self.expect(K::User)?;
                }
                for_roles = self.comma_separated(Self::parse_role)?;
            } else if self.eat(K::In) {
                self.expect(K::Schema)?;
                in_schemas = self.comma_separated(Self::parse_col_id)?;
            } else {
                break;
            }
        }
        let action = if self.at(K::Grant) {
            DefaultPrivilegesAction::Grant(self.parse_grant(true)?)
        } else {
            DefaultPrivilegesAction::Revoke(self.parse_revoke(true)?)
        };
        Ok(StatementKind::AlterDefaultPrivileges(AlterDefaultPrivileges { for_roles, in_schemas, action }))
    }

    // ------------------------------------------------------------------ ALTER

    pub(super) fn parse_alter(&mut self) -> Result<StatementKind> {
        self.expect(K::Alter)?;
        if self.at(K::Default) {
            return self.parse_alter_default_privileges();
        }
        let kind = self.parse_object_kind()?;
        match kind {
            ObjectKind::Table
            | ObjectKind::ForeignTable
            | ObjectKind::Index
            | ObjectKind::View
            | ObjectKind::MaterializedView
            | ObjectKind::Sequence => self.parse_alter_table(kind),
            ObjectKind::Type => self.parse_alter_type(),
            ObjectKind::Domain => self.parse_alter_domain(),
            ObjectKind::Policy => self.parse_alter_policy(),
            ObjectKind::Column | ObjectKind::Constraint => self.unexpected("an object type"),
            _ => {
                let object = self.parse_object_ref(kind)?;
                let action = if self.eat_all(&[K::Rename, K::To]) {
                    AlterObjectAction::RenameTo(self.parse_col_id()?)
                } else if self.eat_all(&[K::Owner, K::To]) {
                    AlterObjectAction::OwnerTo(self.parse_role()?)
                } else if self.eat_all(&[K::Set, K::Schema]) {
                    AlterObjectAction::SetSchema(self.parse_col_id()?)
                } else if matches!(self.peek(), T::Keyword(_) | T::Ident(_)) {
                    return self.unsupported("this ALTER action");
                } else {
                    return self.unexpected("RENAME TO, OWNER TO or SET SCHEMA");
                };
                Ok(StatementKind::AlterObject(AlterObject { object, action }))
            }
        }
    }

    fn parse_alter_table(&mut self, kind: ObjectKind) -> Result<StatementKind> {
        if self.at(K::All) {
            return self.unsupported("ALTER ... ALL IN TABLESPACE");
        }
        let if_exists = self.opt_if_exists();
        let RelationRef { name, only } = self.parse_relation_ref()?;

        let table_action = matches!(self.peek(), T::Keyword(K::Rename | K::Owner | K::Set));
        if kind == ObjectKind::Sequence && !table_action {
            let options = self.parse_sequence_options()?;
            if options.is_empty() {
                return self.unexpected("a sequence option");
            }
            return Ok(StatementKind::AlterSequence(AlterSequence { if_exists, name, options }));
        }

        let actions = match self.opt_standalone_table_action()? {
            Some(action) => vec![action],
            None => self.comma_separated(Self::parse_alter_table_action)?,
        };
        Ok(StatementKind::AlterTable(AlterTable { kind, if_exists, only, name, actions }))
    }

    /// Actions that cannot be combined with others.
    fn opt_standalone_table_action(&mut self) -> Result<Option<AlterTableAction>> {
        Ok(Some(if self.eat(K::Rename) {
            if self.eat(K::To) {
                AlterTableAction::RenameTo(self.parse_col_id()?)
            } else if self.eat(K::Constraint) {
                let (from, to) = self.parse_rename_pair()?;
                AlterTableAction::RenameConstraint { from, to }
            } else {
                self.eat(K::Column);
                let (from, to) = self.parse_rename_pair()?;
                AlterTableAction::RenameColumn { from, to }
            }
        } else if self.eat_all(&[K::Set, K::Schema]) {
            AlterTableAction::SetSchema(self.parse_col_id()?)
        } else if self.eat_all(&[K::Attach, K::Partition]) {
            let partition = self.parse_object_name()?;
            let has_bound = self.at(K::For) || self.at(K::Default);
            let bound = if has_bound { Some(self.parse_partition_bound()?) } else { None };
            AlterTableAction::AttachPartition { partition, bound }
        } else if self.eat_all(&[K::Detach, K::Partition]) {
            let partition = self.parse_object_name()?;
            let concurrently = self.eat(K::Concurrently);
            let finalize = !concurrently && self.eat(K::Finalize);
            AlterTableAction::DetachPartition { partition, concurrently, finalize }
        } else {
            return Ok(None);
        }))
    }

    fn parse_rename_pair(&mut self) -> Result<(Ident, Ident)> {
        let from = self.parse_col_id()?;
        self.expect(K::To)?;
        Ok((from, self.parse_col_id()?))
    }

    fn parse_alter_table_action(&mut self) -> Result<AlterTableAction> {
        let T::Keyword(keyword) = *self.peek() else { return self.unexpected("an ALTER TABLE action") };
        match keyword {
            K::Add => {
                self.bump();
                if self.at_table_constraint() {
                    let constraint = self.parse_table_constraint(true)?;
                    return Ok(AlterTableAction::AddConstraint(Box::new(constraint)));
                }
                self.eat(K::Column);
                let if_not_exists = self.opt_if_not_exists();
                let column = Box::new(self.parse_column_def()?);
                Ok(AlterTableAction::AddColumn { if_not_exists, column })
            }
            K::Drop => {
                self.bump();
                let constraint = self.eat(K::Constraint);
                if !constraint {
                    self.eat(K::Column);
                }
                let if_exists = self.opt_if_exists();
                let name = self.parse_col_id()?;
                let cascade = self.opt_cascade();
                Ok(if constraint {
                    AlterTableAction::DropConstraint { if_exists, name, cascade }
                } else {
                    AlterTableAction::DropColumn { if_exists, name, cascade }
                })
            }
            K::Alter => {
                self.bump();
                if self.eat(K::Constraint) {
                    let name = self.parse_col_id()?;
                    let attributes = self.parse_constraint_attributes()?;
                    let inherit = !attributes.no_inherit && self.eat(K::Inherit);
                    return Ok(AlterTableAction::AlterConstraint { name, attributes, inherit });
                }
                self.eat(K::Column);
                if matches!(self.peek(), T::Integer(_)) {
                    return self.unsupported("altering index columns by number");
                }
                let name = self.parse_col_id()?;
                Ok(AlterTableAction::AlterColumn { name, action: self.parse_alter_column_action()? })
            }
            K::Validate => {
                self.expect_all(&[K::Validate, K::Constraint])?;
                self.parse_col_id().map(AlterTableAction::ValidateConstraint)
            }
            K::Owner => {
                self.expect_all(&[K::Owner, K::To])?;
                self.parse_role().map(AlterTableAction::OwnerTo)
            }
            K::Inherit => {
                self.bump();
                self.parse_object_name().map(AlterTableAction::Inherit)
            }
            K::No => {
                self.bump();
                if self.eat_all(&[K::Force, K::Row, K::Level, K::Security]) {
                    return Ok(AlterTableAction::RowLevelSecurity(RowLevelSecurity::NoForce));
                }
                self.expect(K::Inherit)?;
                self.parse_object_name().map(AlterTableAction::NoInherit)
            }
            K::Force => {
                self.expect_all(&[K::Force, K::Row, K::Level, K::Security])?;
                Ok(AlterTableAction::RowLevelSecurity(RowLevelSecurity::Force))
            }
            K::Enable | K::Disable => self.parse_enable_disable(),
            K::Cluster => {
                self.expect_all(&[K::Cluster, K::On])?;
                self.parse_col_id().map(AlterTableAction::ClusterOn)
            }
            K::Replica => {
                self.expect_all(&[K::Replica, K::Identity])?;
                let identity = if self.eat(K::Default) {
                    ReplicaIdentity::Default
                } else if self.eat(K::Full) {
                    ReplicaIdentity::Full
                } else if self.eat(K::Nothing) {
                    ReplicaIdentity::Nothing
                } else {
                    self.expect_all(&[K::Using, K::Index])?;
                    ReplicaIdentity::UsingIndex(self.parse_col_id()?)
                };
                Ok(AlterTableAction::ReplicaIdentity(identity))
            }
            K::Reset => {
                self.bump();
                self.parse_parameters().map(AlterTableAction::ResetParameters)
            }
            K::Set => {
                self.bump();
                self.parse_alter_table_set()
            }
            K::Of | K::Not | K::Options => self.unsupported("this ALTER TABLE action"),
            _ => self.unexpected("an ALTER TABLE action"),
        }
    }

    fn parse_alter_table_set(&mut self) -> Result<AlterTableAction> {
        if self.at(T::LParen) {
            self.parse_parameters().map(AlterTableAction::SetParameters)
        } else if self.eat(K::Tablespace) {
            self.parse_col_id().map(AlterTableAction::SetTablespace)
        } else if self.eat(K::Logged) {
            Ok(AlterTableAction::SetLogged(true))
        } else if self.eat(K::Unlogged) {
            Ok(AlterTableAction::SetLogged(false))
        } else if self.eat_all(&[K::Without, K::Cluster]) {
            Ok(AlterTableAction::SetWithoutCluster)
        } else if self.eat_all(&[K::Access, K::Method]) {
            let method = if self.eat(K::Default) { None } else { Some(self.parse_col_id()?) };
            Ok(AlterTableAction::SetAccessMethod(method))
        } else if self.at_all(&[K::Without, K::Oids]) {
            self.unsupported("SET WITHOUT OIDS")
        } else {
            self.unexpected("a table property")
        }
    }

    fn parse_enable_disable(&mut self) -> Result<AlterTableAction> {
        let enable = self.eat(K::Enable);
        if !enable {
            self.expect(K::Disable)?;
        }
        if self.eat_all(&[K::Row, K::Level, K::Security]) {
            return Ok(AlterTableAction::RowLevelSecurity(if enable {
                RowLevelSecurity::Enable
            } else {
                RowLevelSecurity::Disable
            }));
        }
        let state = if !enable {
            TriggerState::Disable
        } else if self.eat(K::Replica) {
            TriggerState::EnableReplica
        } else if self.eat(K::Always) {
            TriggerState::EnableAlways
        } else {
            TriggerState::Enable
        };
        if self.at(K::Rule) {
            return self.unsupported("enabling and disabling rules");
        }
        self.expect(K::Trigger)?;
        let name = if self.eat(K::All) {
            TriggerSelector::All
        } else if self.eat(K::User) {
            TriggerSelector::User
        } else {
            TriggerSelector::Name(self.parse_col_id()?)
        };
        Ok(AlterTableAction::Trigger { name, state })
    }

    fn parse_alter_column_action(&mut self) -> Result<AlterColumnAction> {
        if self.eat(K::Drop) {
            if self.eat(K::Default) {
                return Ok(AlterColumnAction::DropDefault);
            }
            if self.eat(K::Identity) {
                return Ok(AlterColumnAction::DropIdentity { if_exists: self.opt_if_exists() });
            }
            if self.eat(K::Expression) {
                return Ok(AlterColumnAction::DropExpression { if_exists: self.opt_if_exists() });
            }
            self.expect_all(&[K::Not, K::Null])?;
            return Ok(AlterColumnAction::DropNotNull);
        }
        if self.eat(K::Add) {
            self.expect(K::Generated)?;
            let always = self.parse_generated_when()?;
            self.expect_all(&[K::As, K::Identity])?;
            let options =
                if self.at(T::LParen) { self.parenthesized(Self::parse_sequence_options)? } else { vec![] };
            return Ok(AlterColumnAction::AddIdentity { always, options });
        }
        if self.eat(K::Reset) {
            return self.parse_parameters().map(AlterColumnAction::ResetParameters);
        }
        if self.at(K::Type) || self.at_all(&[K::Set, K::Data, K::Type]) {
            self.eat_all(&[K::Set, K::Data]);
            self.bump();
            let data_type = self.parse_data_type()?;
            let collation = self.opt_collate()?;
            let using = if self.eat(K::Using) { Some(self.parse_expr()?) } else { None };
            return Ok(AlterColumnAction::SetType { data_type, collation, using });
        }
        if self.at(K::Restart) {
            return self.parse_set_identity();
        }
        if self.at(K::Options) {
            return self.unsupported("foreign table column OPTIONS");
        }
        if !self.at(K::Set) {
            return self.unexpected("SET, DROP, TYPE or another ALTER COLUMN action");
        }
        let T::Keyword(property) = *self.nth(1) else {
            self.bump();
            return self.parse_parameters().map(AlterColumnAction::SetParameters);
        };
        if matches!(
            property,
            K::Generated
                | K::As
                | K::Increment
                | K::Minvalue
                | K::Maxvalue
                | K::No
                | K::Start
                | K::Restart
                | K::Cache
                | K::Cycle
                | K::Owned
                | K::Sequence
        ) {
            return self.parse_set_identity();
        }
        self.bump();
        if self.eat(K::Default) {
            self.parse_expr().map(AlterColumnAction::SetDefault)
        } else if self.eat_all(&[K::Not, K::Null]) {
            Ok(AlterColumnAction::SetNotNull)
        } else if self.eat(K::Expression) {
            self.expect(K::As)?;
            self.parenthesized(Self::parse_expr).map(AlterColumnAction::SetExpression)
        } else if self.eat(K::Statistics) {
            let target = if self.eat(K::Default) { None } else { Some(self.parse_signed_integer()?) };
            Ok(AlterColumnAction::SetStatistics(target))
        } else if self.eat(K::Storage) {
            self.parse_col_id_or_default().map(AlterColumnAction::SetStorage)
        } else if self.eat(K::Compression) {
            self.parse_col_id_or_default().map(AlterColumnAction::SetCompression)
        } else {
            self.unexpected("a column property")
        }
    }

    /// A list of `SET GENERATED ...`, `SET sequence_option` and `RESTART`.
    fn parse_set_identity(&mut self) -> Result<AlterColumnAction> {
        let mut always = None;
        let mut options = Vec::new();
        loop {
            if self.eat_all(&[K::Set, K::Generated]) {
                always = Some(self.parse_generated_when()?);
            } else if self.at(K::Restart) || self.eat(K::Set) {
                match self.opt_sequence_option()? {
                    Some(option) => options.push(option),
                    None => return self.unexpected("a sequence option"),
                }
            } else {
                return Ok(AlterColumnAction::SetIdentity { always, options });
            }
        }
    }

    fn parse_alter_type(&mut self) -> Result<StatementKind> {
        let name = self.parse_object_name()?;
        let single = if self.eat_all(&[K::Add, K::Value]) {
            let if_not_exists = self.opt_if_not_exists();
            let value = self.parse_string()?;
            let position = if self.eat(K::Before) {
                Some(EnumPosition::Before(self.parse_string()?))
            } else if self.eat(K::After) {
                Some(EnumPosition::After(self.parse_string()?))
            } else {
                None
            };
            Some(AlterTypeAction::AddValue { if_not_exists, value, position })
        } else if self.eat_all(&[K::Rename, K::Value]) {
            let from = self.parse_string()?;
            self.expect(K::To)?;
            Some(AlterTypeAction::RenameValue { from, to: self.parse_string()? })
        } else if self.eat_all(&[K::Rename, K::Attribute]) {
            let (from, to) = self.parse_rename_pair()?;
            Some(AlterTypeAction::RenameAttribute { from, to, cascade: self.opt_cascade() })
        } else if self.eat_all(&[K::Rename, K::To]) {
            Some(AlterTypeAction::RenameTo(self.parse_col_id()?))
        } else if self.eat_all(&[K::Owner, K::To]) {
            Some(AlterTypeAction::OwnerTo(self.parse_role()?))
        } else if self.eat_all(&[K::Set, K::Schema]) {
            Some(AlterTypeAction::SetSchema(self.parse_col_id()?))
        } else if self.at(K::Set) && self.nth_at(1, T::LParen) {
            return self.unsupported("ALTER TYPE ... SET (...)");
        } else {
            None
        };
        let actions = match single {
            Some(action) => vec![action],
            None => self.comma_separated(Self::parse_alter_attribute)?,
        };
        Ok(StatementKind::AlterType(AlterType { name, actions }))
    }

    fn parse_alter_attribute(&mut self) -> Result<AlterTypeAction> {
        if self.eat_all(&[K::Add, K::Attribute]) {
            let attribute = self.parse_composite_attribute()?;
            return Ok(AlterTypeAction::AddAttribute { attribute, cascade: self.opt_cascade() });
        }
        if self.eat_all(&[K::Drop, K::Attribute]) {
            let if_exists = self.opt_if_exists();
            let name = self.parse_col_id()?;
            return Ok(AlterTypeAction::DropAttribute { if_exists, name, cascade: self.opt_cascade() });
        }
        if self.eat_all(&[K::Alter, K::Attribute]) {
            let name = self.parse_col_id()?;
            self.eat_all(&[K::Set, K::Data]);
            self.expect(K::Type)?;
            let data_type = self.parse_data_type()?;
            let attribute = CompositeAttribute { name, data_type, collation: self.opt_collate()? };
            return Ok(AlterTypeAction::AlterAttribute { attribute, cascade: self.opt_cascade() });
        }
        self.unexpected("an ALTER TYPE action")
    }

    fn parse_alter_domain(&mut self) -> Result<StatementKind> {
        let name = self.parse_object_name()?;
        let action = if self.eat_all(&[K::Set, K::Default]) {
            AlterDomainAction::SetDefault(self.parse_expr()?)
        } else if self.eat_all(&[K::Drop, K::Default]) {
            AlterDomainAction::DropDefault
        } else if self.eat_all(&[K::Set, K::Not, K::Null]) {
            AlterDomainAction::SetNotNull
        } else if self.eat_all(&[K::Drop, K::Not, K::Null]) {
            AlterDomainAction::DropNotNull
        } else if self.eat(K::Add) {
            match self.opt_column_constraint()? {
                Some(
                    constraint @ ColumnConstraint {
                        kind: ColumnConstraintKind::Check(_) | ColumnConstraintKind::NotNull,
                        ..
                    },
                ) => AlterDomainAction::AddConstraint(constraint),
                _ => return self.fail(ErrorKind::Syntax, "domains only have CHECK and NOT NULL constraints"),
            }
        } else if self.eat_all(&[K::Drop, K::Constraint]) {
            let if_exists = self.opt_if_exists();
            let name = self.parse_col_id()?;
            AlterDomainAction::DropConstraint { if_exists, name, cascade: self.opt_cascade() }
        } else if self.eat_all(&[K::Validate, K::Constraint]) {
            AlterDomainAction::ValidateConstraint(self.parse_col_id()?)
        } else if self.eat_all(&[K::Rename, K::Constraint]) {
            let (from, to) = self.parse_rename_pair()?;
            AlterDomainAction::RenameConstraint { from, to }
        } else if self.eat_all(&[K::Rename, K::To]) {
            AlterDomainAction::RenameTo(self.parse_col_id()?)
        } else if self.eat_all(&[K::Set, K::Schema]) {
            AlterDomainAction::SetSchema(self.parse_col_id()?)
        } else if self.eat_all(&[K::Owner, K::To]) {
            AlterDomainAction::OwnerTo(self.parse_role()?)
        } else {
            return self.unexpected("an ALTER DOMAIN action");
        };
        Ok(StatementKind::AlterDomain(Box::new(AlterDomain { name, action })))
    }

    fn parse_alter_policy(&mut self) -> Result<StatementKind> {
        let name = self.parse_col_id()?;
        self.expect(K::On)?;
        let table = self.parse_object_name()?;
        if self.eat_all(&[K::Rename, K::To]) {
            let object = ObjectRef::OnTable { kind: ObjectKind::Policy, name, table };
            let action = AlterObjectAction::RenameTo(self.parse_col_id()?);
            return Ok(StatementKind::AlterObject(AlterObject { object, action }));
        }
        let (roles, using, with_check) = self.parse_policy_clauses()?;
        Ok(StatementKind::AlterPolicy(Box::new(AlterPolicy { name, table, roles, using, with_check })))
    }
}
