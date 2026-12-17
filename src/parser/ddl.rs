//! `CREATE` statements.

use super::*;

impl Parser<'_> {
    pub(super) fn parse_create(&mut self) -> Result<StatementKind> {
        self.expect(K::Create)?;
        let or_replace = self.eat_all(&[K::Or, K::Replace]);
        if or_replace {
            return match self.peek() {
                T::Keyword(K::Function | K::Procedure) => self.parse_create_function(true),
                T::Keyword(K::Trigger | K::Constraint) => self.parse_create_trigger(true),
                T::Keyword(K::View | K::Recursive | K::Temp | K::Temporary) => {
                    let persistence = self.opt_persistence();
                    self.parse_create_view(true, persistence)
                }
                T::Keyword(_) => self.unsupported("this CREATE OR REPLACE statement"),
                _ => self.unexpected("an object type"),
            };
        }

        let persistence = self.opt_persistence();
        match self.peek() {
            T::Keyword(K::Table) => return self.parse_create_table(persistence),
            T::Keyword(K::Sequence) => return self.parse_create_sequence(persistence),
            T::Keyword(K::View | K::Recursive) if persistence != Persistence::Unlogged => {
                return self.parse_create_view(false, persistence);
            }
            _ if persistence != Persistence::Permanent => {
                return self.unexpected("TABLE, SEQUENCE or VIEW");
            }
            _ => {}
        }
        match self.peek() {
            T::Keyword(K::Schema) => self.parse_create_schema(),
            T::Keyword(K::Unique | K::Index) => self.parse_create_index(),
            T::Keyword(K::Materialized) => self.parse_create_materialized_view(),
            T::Keyword(K::Type) => self.parse_create_type(),
            T::Keyword(K::Domain) => self.parse_create_domain(),
            T::Keyword(K::Extension) => self.parse_create_extension(),
            T::Keyword(K::Function | K::Procedure) => self.parse_create_function(false),
            T::Keyword(K::Trigger | K::Constraint) => self.parse_create_trigger(false),
            T::Keyword(K::Policy) => self.parse_create_policy(),
            T::Keyword(k) => self.unsupported(format!("CREATE {}", k.describe())),
            _ => self.unexpected("an object type"),
        }
    }

    fn opt_persistence(&mut self) -> Persistence {
        if matches!(self.nth(1), T::Keyword(K::Temp | K::Temporary)) {
            // Obsolete spellings.
            let _ = self.eat(K::Local) || self.eat(K::Global);
        }
        if self.eat(K::Temp) || self.eat(K::Temporary) {
            Persistence::Temporary
        } else if self.eat(K::Unlogged) {
            Persistence::Unlogged
        } else {
            Persistence::Permanent
        }
    }

    pub(super) fn opt_if_not_exists(&mut self) -> bool {
        self.eat_all(&[K::If, K::Not, K::Exists])
    }

    /// `= value` is optional, as in `WITH (security_barrier)`.
    pub(super) fn parse_parameters(&mut self) -> Result<Vec<Parameter>> {
        self.paren_list(|p| {
            let first = p.parse_label()?;
            let name = p.parse_name_rest(first)?;
            let value = if p.eat("=") { Some(p.parse_parameter_value()?) } else { None };
            Ok(Parameter { name, value })
        })
    }

    fn parse_parameter_value(&mut self) -> Result<ParameterValue> {
        let number_follows = matches!(self.nth(1), T::Integer(_) | T::Number(_));
        match self.peek().clone() {
            T::String(_) => self.parse_string().map(|s| ParameterValue::Literal(Literal::String(s))),
            T::Integer(_) | T::Number(_) => self.parse_signed_number().map(ParameterValue::Literal),
            T::Op(op) if matches!(&op[..], "+" | "-") && number_follows => {
                self.parse_signed_number().map(ParameterValue::Literal)
            }
            T::Op(_) | T::Keyword(K::Operator) => self.parse_sort_operator().map(ParameterValue::Operator),
            T::Ident(_) | T::Keyword(_) => {
                let is_builtin_type = matches!(self.peek(), T::Keyword(k) if k.category() == Category::ColumnName && *k != K::None);
                if matches!(self.nth(1), T::Comma | T::RParen) && !is_builtin_type {
                    self.parse_label().map(|word| ParameterValue::Word(word.name))
                } else {
                    self.parse_data_type().map(ParameterValue::Type)
                }
            }
            _ => self.unexpected("a value"),
        }
    }

    // ----------------------------------------------------------------- tables

    fn parse_create_table(&mut self, persistence: Persistence) -> Result<StatementKind> {
        self.expect(K::Table)?;
        let if_not_exists = self.opt_if_not_exists();
        let name = self.parse_object_name()?;

        // `(a, b)` without types is the column list of CREATE TABLE AS.
        let only_names =
            self.at(T::LParen) && self.nth_is_col_id(1) && matches!(self.nth(2), T::Comma | T::RParen);
        let not_definition = !matches!(self.peek(), T::LParen | T::Keyword(K::Of | K::Partition));
        if only_names || not_definition {
            let columns = self.opt_column_list()?;
            let options = self.parse_table_options(true)?;
            self.expect(K::As)?;
            if self.at(K::Execute) {
                return self.unsupported("CREATE TABLE AS EXECUTE");
            }
            let query = self.parse_query()?;
            let with_data = self.opt_with_data();
            return Ok(StatementKind::CreateTableAs(Box::new(CreateTableAs {
                persistence,
                if_not_exists,
                name,
                columns,
                options,
                query,
                with_data,
            })));
        }

        let mut table = CreateTable {
            persistence,
            if_not_exists,
            name,
            elements: vec![],
            of_type: None,
            partition_of: None,
            inherits: vec![],
            partition_by: None,
            options: TableOptions::default(),
        };
        if self.eat_all(&[K::Partition, K::Of]) {
            let parent = self.parse_object_name()?;
            table.elements = self.opt_paren_list(Self::parse_typed_table_element)?;
            table.partition_of = Some(PartitionOf { parent, bound: self.parse_partition_bound()? });
        } else if self.eat(K::Of) {
            table.of_type = Some(self.parse_object_name()?);
            table.elements = self.opt_paren_list(Self::parse_typed_table_element)?;
        } else {
            self.expect(T::LParen)?;
            if !self.at(T::RParen) {
                table.elements = self.comma_separated(Self::parse_table_element)?;
            }
            self.expect(T::RParen)?;
            if self.eat(K::Inherits) {
                table.inherits = self.paren_list(Self::parse_object_name)?;
            }
        }
        if self.eat_all(&[K::Partition, K::By]) {
            let strategies = [
                ("range", PartitionStrategy::Range),
                ("list", PartitionStrategy::List),
                ("hash", PartitionStrategy::Hash),
            ];
            let strategy = strategies.into_iter().find(|(word, _)| self.eat_word(word));
            let Some((_, strategy)) = strategy else { return self.unexpected("RANGE, LIST or HASH") };
            let keys = self.paren_list(Self::parse_partition_key)?;
            table.partition_by = Some(PartitionBy { strategy, keys });
        }
        table.options = self.parse_table_options(true)?;
        Ok(StatementKind::CreateTable(Box::new(table)))
    }

    fn parse_table_options(&mut self, allow_on_commit: bool) -> Result<TableOptions> {
        let access_method = if self.eat(K::Using) { Some(self.parse_col_id()?) } else { None };
        let parameters = if self.eat(K::With) {
            self.parse_parameters()?
        } else {
            self.eat_all(&[K::Without, K::Oids]);
            vec![]
        };
        let on_commit = if allow_on_commit && self.eat_all(&[K::On, K::Commit]) {
            Some(if self.eat(K::Drop) {
                OnCommit::Drop
            } else if self.eat_all(&[K::Delete, K::Rows]) {
                OnCommit::DeleteRows
            } else {
                self.expect_all(&[K::Preserve, K::Rows])?;
                OnCommit::PreserveRows
            })
        } else {
            None
        };
        let tablespace = if self.eat(K::Tablespace) { Some(self.parse_col_id()?) } else { None };
        Ok(TableOptions { access_method, parameters, on_commit, tablespace })
    }

    fn opt_with_data(&mut self) -> bool {
        if self.eat_all(&[K::With, K::No, K::Data]) {
            return false;
        }
        self.eat_all(&[K::With, K::Data]);
        true
    }

    fn parse_table_element(&mut self) -> Result<TableElement> {
        if self.eat(K::Like) {
            let table = self.parse_object_name()?;
            let mut options = Vec::new();
            loop {
                let including = self.eat(K::Including);
                if !including && !self.eat(K::Excluding) {
                    return Ok(TableElement::Like { table, options });
                }
                options.push(LikeOption { including, property: self.parse_like_property()? });
            }
        }
        if self.at_table_constraint() {
            return self.parse_table_constraint(false).map(TableElement::Constraint);
        }
        self.parse_column_def().map(TableElement::Column)
    }

    fn parse_like_property(&mut self) -> Result<LikeProperty> {
        for (keyword, property) in [
            (K::Comments, LikeProperty::Comments),
            (K::Compression, LikeProperty::Compression),
            (K::Constraints, LikeProperty::Constraints),
            (K::Defaults, LikeProperty::Defaults),
            (K::Generated, LikeProperty::Generated),
            (K::Identity, LikeProperty::Identity),
            (K::Indexes, LikeProperty::Indexes),
            (K::Statistics, LikeProperty::Statistics),
            (K::Storage, LikeProperty::Storage),
            (K::All, LikeProperty::All),
        ] {
            if self.eat(keyword) {
                return Ok(property);
            }
        }
        self.unexpected("a table property")
    }

    /// Columns of partitions and typed tables have no type of their own.
    fn parse_typed_table_element(&mut self) -> Result<TableElement> {
        if self.at_table_constraint() {
            return self.parse_table_constraint(false).map(TableElement::Constraint);
        }
        let name = self.parse_col_id()?;
        self.eat_all(&[K::With, K::Options]);
        let (constraints, collation) = self.parse_column_constraints()?;
        Ok(TableElement::Column(ColumnDef {
            name,
            data_type: None,
            storage: None,
            compression: None,
            collation,
            constraints,
        }))
    }

    pub(super) fn parse_column_def(&mut self) -> Result<ColumnDef> {
        let name = self.parse_col_id()?;
        let data_type = Some(self.parse_data_type()?);
        let storage = if self.eat(K::Storage) { Some(self.parse_col_id_or_default()?) } else { None };
        let compression = if self.eat(K::Compression) { Some(self.parse_col_id_or_default()?) } else { None };
        if self.at(K::Options) {
            return self.unsupported("foreign table column OPTIONS");
        }
        let (constraints, collation) = self.parse_column_constraints()?;
        Ok(ColumnDef { name, data_type, storage, compression, collation, constraints })
    }

    pub(super) fn parse_col_id_or_default(&mut self) -> Result<Ident> {
        if self.at(K::Default) { self.parse_label() } else { self.parse_col_id() }
    }

    /// Column constraints, with `COLLATE` allowed anywhere between them.
    fn parse_column_constraints(&mut self) -> Result<(Vec<ColumnConstraint>, Option<ObjectName>)> {
        let mut constraints = Vec::new();
        let mut collation = None;
        loop {
            if collation.is_none() && self.at(K::Collate) {
                collation = self.opt_collate()?;
            } else if let Some(constraint) = self.opt_column_constraint()? {
                constraints.push(constraint);
            } else {
                return Ok((constraints, collation));
            }
        }
    }

    pub(super) fn opt_column_constraint(&mut self) -> Result<Option<ColumnConstraint>> {
        let name = if self.eat(K::Constraint) { Some(self.parse_col_id()?) } else { None };
        let kind = match self.peek() {
            T::Keyword(K::Not) if self.nth_at(1, K::Null) => {
                self.pos += 2;
                ColumnConstraintKind::NotNull
            }
            T::Keyword(K::Null) => {
                self.bump();
                ColumnConstraintKind::Null
            }
            T::Keyword(K::Default) => {
                self.bump();
                ColumnConstraintKind::Default(self.parse_restricted_expr()?)
            }
            T::Keyword(K::Check) => {
                self.bump();
                ColumnConstraintKind::Check(self.parenthesized(Self::parse_expr)?)
            }
            T::Keyword(K::Unique) => {
                self.bump();
                let nulls_not_distinct = self.opt_nulls_not_distinct()?;
                ColumnConstraintKind::Unique { nulls_not_distinct, index: self.parse_index_options(false)? }
            }
            T::Keyword(K::Primary) => {
                self.expect_all(&[K::Primary, K::Key])?;
                ColumnConstraintKind::PrimaryKey { index: self.parse_index_options(false)? }
            }
            T::Keyword(K::References) => ColumnConstraintKind::References(self.parse_foreign_key_target()?),
            T::Keyword(K::Generated) => {
                self.bump();
                let always = self.parse_generated_when()?;
                self.expect(K::As)?;
                if self.eat(K::Identity) {
                    let options = if self.at(T::LParen) {
                        self.parenthesized(Self::parse_sequence_options)?
                    } else {
                        vec![]
                    };
                    ColumnConstraintKind::Identity { always, options }
                } else if always {
                    let expr = self.parenthesized(Self::parse_expr)?;
                    let storage = if self.eat(K::Stored) {
                        GeneratedStorage::Stored
                    } else {
                        self.eat(K::Virtual);
                        GeneratedStorage::Virtual
                    };
                    ColumnConstraintKind::Generated { expr, storage }
                } else {
                    return self.unexpected("IDENTITY");
                }
            }
            _ if name.is_some() => return self.unexpected("a constraint"),
            _ => return Ok(None),
        };
        let attributes = self.parse_constraint_attributes()?;
        Ok(Some(ColumnConstraint { name, kind, attributes }))
    }

    pub(super) fn parse_generated_when(&mut self) -> Result<bool> {
        if self.eat(K::Always) {
            return Ok(true);
        }
        self.expect_all(&[K::By, K::Default])?;
        Ok(false)
    }

    pub(super) fn parse_constraint_attributes(&mut self) -> Result<ConstraintAttributes> {
        let mut attributes = ConstraintAttributes::default();
        loop {
            if self.eat(K::Deferrable) {
                attributes.deferrable = Some(true);
            } else if self.eat_all(&[K::Not, K::Deferrable]) {
                attributes.deferrable = Some(false);
            } else if self.eat_all(&[K::Initially, K::Deferred]) {
                attributes.initially_deferred = Some(true);
            } else if self.eat_all(&[K::Initially, K::Immediate]) {
                attributes.initially_deferred = Some(false);
            } else if self.eat(K::Enforced) {
                attributes.enforced = Some(true);
            } else if self.eat_all(&[K::Not, K::Enforced]) {
                attributes.enforced = Some(false);
            } else if self.eat_all(&[K::Not, K::Valid]) {
                attributes.not_valid = true;
            } else if self.eat_all(&[K::No, K::Inherit]) {
                attributes.no_inherit = true;
            } else {
                return Ok(attributes);
            }
        }
    }

    fn opt_nulls_not_distinct(&mut self) -> Result<bool> {
        if !self.eat(K::Nulls) {
            return Ok(false);
        }
        let not = self.eat(K::Not);
        self.expect(K::Distinct)?;
        Ok(not)
    }

    /// `INCLUDE (...) WITH (...) USING INDEX TABLESPACE name` of a constraint.
    fn parse_index_options(&mut self, allow_include: bool) -> Result<IndexOptions> {
        let include = if allow_include { self.opt_include()? } else { vec![] };
        let parameters = if self.eat(K::With) { self.parse_parameters()? } else { vec![] };
        let tablespace = if self.eat_all(&[K::Using, K::Index, K::Tablespace]) {
            Some(self.parse_col_id()?)
        } else {
            None
        };
        Ok(IndexOptions { include, parameters, tablespace })
    }

    fn opt_include(&mut self) -> Result<Vec<Ident>> {
        if self.eat(K::Include) { self.parse_column_list() } else { Ok(vec![]) }
    }

    pub(super) fn at_table_constraint(&self) -> bool {
        match self.peek() {
            T::Keyword(K::Constraint | K::Check | K::Unique | K::Primary | K::Foreign | K::Not) => true,
            // Not reserved, so it can be a column name too.
            T::Keyword(K::Exclude) => matches!(self.nth(1), T::LParen | T::Keyword(K::Using)),
            _ => false,
        }
    }

    /// `alter` allows `USING INDEX`, which only makes sense on existing tables.
    pub(super) fn parse_table_constraint(&mut self, alter: bool) -> Result<TableConstraint> {
        let name = if self.eat(K::Constraint) { Some(self.parse_col_id()?) } else { None };
        let kind = if self.eat(K::Check) {
            TableConstraintKind::Check(self.parenthesized(Self::parse_expr)?)
        } else if self.eat_all(&[K::Not, K::Null]) {
            TableConstraintKind::NotNull(self.parse_col_id()?)
        } else if self.eat(K::Unique) {
            let nulls_not_distinct = self.opt_nulls_not_distinct()?;
            let (key, index) = self.parse_constraint_key(alter)?;
            TableConstraintKind::Unique { nulls_not_distinct, key, index }
        } else if self.eat_all(&[K::Primary, K::Key]) {
            let (key, index) = self.parse_constraint_key(alter)?;
            TableConstraintKind::PrimaryKey { key, index }
        } else if self.eat_all(&[K::Foreign, K::Key]) {
            let (columns, period) = self.parse_key_columns_with_period()?;
            TableConstraintKind::ForeignKey { columns, period, target: self.parse_foreign_key_target()? }
        } else if self.eat(K::Exclude) {
            let method = if self.eat(K::Using) { Some(self.parse_col_id()?) } else { None };
            let elements = self.paren_list(|p| {
                let element = p.parse_index_element()?;
                p.expect(K::With)?;
                Ok(ExcludeElement { element, operator: p.parse_sort_operator()? })
            })?;
            let index = self.parse_index_options(true)?;
            let filter = if self.eat(K::Where) { Some(self.parenthesized(Self::parse_expr)?) } else { None };
            TableConstraintKind::Exclude { method, elements, index, filter }
        } else {
            return self.unexpected("a constraint");
        };
        Ok(TableConstraint { name, kind, attributes: self.parse_constraint_attributes()? })
    }

    fn parse_constraint_key(&mut self, alter: bool) -> Result<(ConstraintKey, IndexOptions)> {
        if alter && self.eat_all(&[K::Using, K::Index]) {
            let index = self.parse_col_id()?;
            return Ok((ConstraintKey::ExistingIndex(index), IndexOptions::default()));
        }
        self.expect(T::LParen)?;
        let columns = self.comma_separated(Self::parse_col_id)?;
        let without_overlaps = self.eat_all(&[K::Without, K::Overlaps]);
        self.expect(T::RParen)?;
        Ok((ConstraintKey::Columns { columns, without_overlaps }, self.parse_index_options(true)?))
    }

    /// `(a, b, PERIOD c)`
    fn parse_key_columns_with_period(&mut self) -> Result<(Vec<Ident>, bool)> {
        self.expect(T::LParen)?;
        let mut columns = vec![self.parse_col_id()?];
        let mut period = false;
        while !period && self.eat(T::Comma) {
            period = self.at(K::Period) && self.nth_is_col_id(1);
            if period {
                self.bump();
            }
            columns.push(self.parse_col_id()?);
        }
        self.expect(T::RParen)?;
        Ok((columns, period))
    }

    fn parse_foreign_key_target(&mut self) -> Result<ForeignKeyTarget> {
        self.expect(K::References)?;
        let table = self.parse_object_name()?;
        let (columns, period) =
            if self.at(T::LParen) { self.parse_key_columns_with_period()? } else { (vec![], false) };
        let match_type = if self.eat(K::Match) {
            Some(if self.eat(K::Full) {
                MatchType::Full
            } else if self.eat(K::Partial) {
                MatchType::Partial
            } else {
                self.expect(K::Simple)?;
                MatchType::Simple
            })
        } else {
            None
        };
        let (mut on_delete, mut on_update) = (None, None);
        loop {
            if on_delete.is_none() && self.eat_all(&[K::On, K::Delete]) {
                on_delete = Some(self.parse_referential_action()?);
            } else if on_update.is_none() && self.eat_all(&[K::On, K::Update]) {
                let action = self.parse_referential_action()?;
                if let ReferentialAction::SetNull(columns) | ReferentialAction::SetDefault(columns) = &action
                    && !columns.is_empty()
                {
                    return self.fail(ErrorKind::Syntax, "a column list is only supported for ON DELETE");
                }
                on_update = Some(action);
            } else {
                break;
            }
        }
        Ok(ForeignKeyTarget { table, columns, period, match_type, on_delete, on_update })
    }

    fn parse_referential_action(&mut self) -> Result<ReferentialAction> {
        if self.eat_all(&[K::No, K::Action]) {
            Ok(ReferentialAction::NoAction)
        } else if self.eat(K::Restrict) {
            Ok(ReferentialAction::Restrict)
        } else if self.eat(K::Cascade) {
            Ok(ReferentialAction::Cascade)
        } else if self.eat_all(&[K::Set, K::Null]) {
            self.opt_column_list().map(ReferentialAction::SetNull)
        } else if self.eat_all(&[K::Set, K::Default]) {
            self.opt_column_list().map(ReferentialAction::SetDefault)
        } else {
            self.unexpected("a referential action")
        }
    }

    fn parse_partition_key(&mut self) -> Result<PartitionKey> {
        let expr = self.parse_index_expr()?;
        let collation = self.opt_collate()?;
        let opclass = if self.nth_is_col_id(0) { Some(self.parse_object_name()?) } else { None };
        Ok(PartitionKey { expr, collation, opclass })
    }

    pub(super) fn parse_partition_bound(&mut self) -> Result<PartitionBound> {
        if self.eat(K::Default) {
            return Ok(PartitionBound::Default);
        }
        self.expect_all(&[K::For, K::Values])?;
        if self.eat(K::In) {
            return self.paren_list(Self::parse_expr).map(PartitionBound::In);
        }
        if self.eat(K::From) {
            let from = self.paren_list(Self::parse_expr)?;
            self.expect(K::To)?;
            return Ok(PartitionBound::Range { from, to: self.paren_list(Self::parse_expr)? });
        }
        self.expect(K::With)?;
        let (mut modulus, mut remainder) = (None, None);
        self.paren_list(|p| {
            if modulus.is_none() && p.eat_word("modulus") {
                modulus = Some(p.parse_signed_integer()?);
            } else if remainder.is_none() && p.eat_word("remainder") {
                remainder = Some(p.parse_signed_integer()?);
            } else {
                return p.unexpected("MODULUS or REMAINDER");
            }
            Ok(())
        })?;
        match (modulus, remainder) {
            (Some(modulus), Some(remainder)) => Ok(PartitionBound::Hash { modulus, remainder }),
            _ => self.fail(ErrorKind::Syntax, "a hash partition needs both MODULUS and REMAINDER"),
        }
    }

    // ---------------------------------------------------------------- indexes

    fn parse_create_index(&mut self) -> Result<StatementKind> {
        let unique = self.eat(K::Unique);
        self.expect(K::Index)?;
        let concurrently = self.eat(K::Concurrently);
        let if_not_exists = self.opt_if_not_exists();
        let name = if self.at(K::On) && !if_not_exists { None } else { Some(self.parse_col_id()?) };
        self.expect(K::On)?;
        let RelationRef { name: table, only } = self.parse_relation_ref()?;
        let method = if self.eat(K::Using) { Some(self.parse_col_id()?) } else { None };
        let elements = self.paren_list(Self::parse_index_element)?;
        let include = self.opt_include()?;
        let nulls_not_distinct = self.opt_nulls_not_distinct()?;
        let parameters = if self.eat(K::With) { self.parse_parameters()? } else { vec![] };
        let tablespace = if self.eat(K::Tablespace) { Some(self.parse_col_id()?) } else { None };
        let filter = self.opt_where()?;
        Ok(StatementKind::CreateIndex(Box::new(CreateIndex {
            unique,
            concurrently,
            if_not_exists,
            name,
            table,
            only,
            method,
            elements,
            nulls_not_distinct,
            options: IndexOptions { include, parameters, tablespace },
            filter,
        })))
    }

    /// A column, a function call, or any expression in parentheses.
    fn parse_index_expr(&mut self) -> Result<Expr> {
        if self.at(T::LParen) {
            return self.parenthesized(Self::parse_expr);
        }
        let start = self.start();
        if self.nth_is_col_id(0) && !matches!(self.nth(1), T::LParen | T::Dot) {
            let name = ObjectName(vec![self.parse_col_id()?]);
            return Ok(Expr { kind: ExprKind::Column(name), span: self.span_from(start) });
        }
        let expr = self.parse_primary()?;
        if matches!(expr.kind, ExprKind::Literal(_) | ExprKind::Param(_) | ExprKind::Column(_)) {
            return self.fail(ErrorKind::Syntax, "index expressions need parentheses");
        }
        Ok(expr)
    }

    pub(super) fn parse_index_element(&mut self) -> Result<IndexElement> {
        let expr = self.parse_index_expr()?;
        let collation = self.opt_collate()?;
        let at_nulls_order = self.at(K::Nulls) && matches!(self.nth(1), T::Keyword(K::First | K::Last));
        let mut opclass = None;
        let mut opclass_parameters = vec![];
        if self.nth_is_col_id(0) && !at_nulls_order {
            opclass = Some(self.parse_object_name()?);
            if self.at(T::LParen) {
                opclass_parameters = self.parse_parameters()?;
            }
        }
        let direction = self.opt_sort_direction();
        let nulls = self.opt_nulls_order();
        Ok(IndexElement { expr, collation, opclass, opclass_parameters, direction, nulls })
    }

    // ------------------------------------------------------------------ views

    fn parse_create_view(&mut self, or_replace: bool, persistence: Persistence) -> Result<StatementKind> {
        let recursive = self.eat(K::Recursive);
        self.expect(K::View)?;
        let name = self.parse_object_name()?;
        let columns = if recursive { self.parse_column_list()? } else { self.opt_column_list()? };
        let parameters = if self.eat(K::With) { self.parse_parameters()? } else { vec![] };
        self.expect(K::As)?;
        let query = self.parse_query()?;
        let check_option = if self.eat(K::With) {
            let option = if self.eat(K::Local) {
                CheckOption::Local
            } else {
                self.eat(K::Cascaded);
                CheckOption::Cascaded
            };
            self.expect_all(&[K::Check, K::Option])?;
            Some(option)
        } else {
            None
        };
        Ok(StatementKind::CreateView(Box::new(CreateView {
            or_replace,
            persistence,
            recursive,
            name,
            columns,
            parameters,
            query,
            check_option,
        })))
    }

    fn parse_create_materialized_view(&mut self) -> Result<StatementKind> {
        self.expect_all(&[K::Materialized, K::View])?;
        let if_not_exists = self.opt_if_not_exists();
        let name = self.parse_object_name()?;
        let columns = self.opt_column_list()?;
        let options = self.parse_table_options(false)?;
        self.expect(K::As)?;
        let query = self.parse_query()?;
        let with_data = self.opt_with_data();
        Ok(StatementKind::CreateMaterializedView(Box::new(CreateMaterializedView {
            if_not_exists,
            name,
            columns,
            options,
            query,
            with_data,
        })))
    }

    // ------------------------------------ schemas, sequences, types, domains

    fn parse_create_schema(&mut self) -> Result<StatementKind> {
        self.expect(K::Schema)?;
        let if_not_exists = self.opt_if_not_exists();
        let name = if self.at(K::Authorization) { None } else { Some(self.parse_col_id()?) };
        let owner = if self.eat(K::Authorization) { Some(self.parse_role()?) } else { None };
        let mut elements = Vec::new();
        while !if_not_exists && (self.at(K::Create) || self.at(K::Grant)) {
            elements.push(self.parse_statement()?);
        }
        Ok(StatementKind::CreateSchema(CreateSchema { if_not_exists, name, owner, elements }))
    }

    fn parse_create_sequence(&mut self, persistence: Persistence) -> Result<StatementKind> {
        self.expect(K::Sequence)?;
        let if_not_exists = self.opt_if_not_exists();
        let name = self.parse_object_name()?;
        let options = self.parse_sequence_options()?;
        Ok(StatementKind::CreateSequence(CreateSequence { persistence, if_not_exists, name, options }))
    }

    pub(super) fn parse_sequence_options(&mut self) -> Result<Vec<SequenceOption>> {
        let mut options = Vec::new();
        while let Some(option) = self.opt_sequence_option()? {
            options.push(option);
        }
        Ok(options)
    }

    pub(super) fn opt_sequence_option(&mut self) -> Result<Option<SequenceOption>> {
        let T::Keyword(keyword) = *self.peek() else { return Ok(None) };
        if keyword == K::No {
            self.bump();
            for (keyword, option) in [
                (K::Minvalue, SequenceOption::MinValue(None)),
                (K::Maxvalue, SequenceOption::MaxValue(None)),
                (K::Cycle, SequenceOption::Cycle(false)),
            ] {
                if self.eat(keyword) {
                    return Ok(Some(option));
                }
            }
            return self.unexpected("MINVALUE, MAXVALUE or CYCLE");
        }
        let known = matches!(
            keyword,
            K::As
                | K::Increment
                | K::Minvalue
                | K::Maxvalue
                | K::Start
                | K::Restart
                | K::Cache
                | K::Cycle
                | K::Owned
                | K::Sequence
                | K::Logged
                | K::Unlogged
        );
        if !known {
            return Ok(None);
        }
        self.bump();
        Ok(Some(match keyword {
            K::As => SequenceOption::As(self.parse_data_type()?),
            K::Increment => {
                self.eat(K::By);
                SequenceOption::Increment(self.parse_signed_integer()?)
            }
            K::Minvalue => SequenceOption::MinValue(Some(self.parse_signed_integer()?)),
            K::Maxvalue => SequenceOption::MaxValue(Some(self.parse_signed_integer()?)),
            K::Start => {
                self.eat(K::With);
                SequenceOption::Start(self.parse_signed_integer()?)
            }
            K::Restart => {
                let number_follows = self.eat(K::With)
                    || matches!(self.peek(), T::Integer(_) | T::Number(_))
                    || self.at("-")
                    || self.at("+");
                SequenceOption::Restart(if number_follows {
                    Some(self.parse_signed_integer()?)
                } else {
                    None
                })
            }
            K::Cache => SequenceOption::Cache(self.parse_signed_integer()?),
            K::Cycle => SequenceOption::Cycle(true),
            K::Logged => SequenceOption::Logged(true),
            K::Unlogged => SequenceOption::Logged(false),
            K::Owned => {
                self.expect(K::By)?;
                SequenceOption::OwnedBy(if self.eat(K::None) {
                    None
                } else {
                    Some(self.parse_object_name()?)
                })
            }
            _ => {
                self.expect(K::Name)?;
                SequenceOption::SequenceName(self.parse_object_name()?)
            }
        }))
    }

    fn parse_create_type(&mut self) -> Result<StatementKind> {
        self.expect(K::Type)?;
        let name = self.parse_object_name()?;
        let definition = if self.eat(K::As) {
            if self.eat(K::Enum) {
                self.expect(T::LParen)?;
                let labels =
                    if self.at(T::RParen) { vec![] } else { self.comma_separated(Self::parse_string)? };
                self.expect(T::RParen)?;
                TypeDefinition::Enum(labels)
            } else if self.eat(K::Range) {
                TypeDefinition::Range(self.parse_parameters()?)
            } else {
                self.expect(T::LParen)?;
                let attributes = if self.at(T::RParen) {
                    vec![]
                } else {
                    self.comma_separated(Self::parse_composite_attribute)?
                };
                self.expect(T::RParen)?;
                TypeDefinition::Composite(attributes)
            }
        } else if self.at(T::LParen) {
            TypeDefinition::Base(self.parse_parameters()?)
        } else {
            TypeDefinition::Shell
        };
        Ok(StatementKind::CreateType(CreateType { name, definition }))
    }

    pub(super) fn parse_composite_attribute(&mut self) -> Result<CompositeAttribute> {
        let name = self.parse_col_id()?;
        let data_type = self.parse_data_type()?;
        Ok(CompositeAttribute { name, data_type, collation: self.opt_collate()? })
    }

    fn parse_create_domain(&mut self) -> Result<StatementKind> {
        self.expect(K::Domain)?;
        let name = self.parse_object_name()?;
        self.eat(K::As);
        let data_type = self.parse_data_type()?;
        let (constraints, collation) = self.parse_column_constraints()?;
        Ok(StatementKind::CreateDomain(Box::new(CreateDomain { name, data_type, collation, constraints })))
    }

    fn parse_create_extension(&mut self) -> Result<StatementKind> {
        self.expect(K::Extension)?;
        let if_not_exists = self.opt_if_not_exists();
        let name = self.parse_col_id()?;
        self.eat(K::With);
        let mut extension =
            CreateExtension { if_not_exists, name, schema: None, version: None, cascade: false };
        loop {
            if self.eat(K::Schema) {
                extension.schema = Some(self.parse_col_id()?);
            } else if self.eat(K::Version) {
                extension.version = Some(self.parse_word_or_string()?.name);
            } else if self.eat(K::Cascade) {
                extension.cascade = true;
            } else {
                return Ok(StatementKind::CreateExtension(extension));
            }
        }
    }

    // -------------------------------------------------------------- functions

    /// Function names follow different keyword rules than table names.
    pub(super) fn parse_function_name(&mut self) -> Result<ObjectName> {
        let qualified = self.nth_at(1, T::Dot);
        let first = self.parse_name(if qualified { COL_ID } else { TYPE_FUNC_NAME })?;
        self.parse_name_rest(first)
    }

    fn parse_create_function(&mut self, or_replace: bool) -> Result<StatementKind> {
        let procedure = self.eat(K::Procedure);
        if !procedure {
            self.expect(K::Function)?;
        }
        let name = self.parse_function_name()?;
        let params = self.parse_function_params()?;
        let returns = if self.eat(K::Returns) {
            Some(if self.eat(K::Table) {
                FunctionReturns::Table(self.paren_list(|p| {
                    let name = p.parse_name(TYPE_FUNC_NAME)?;
                    Ok((name, p.parse_function_type()?))
                })?)
            } else {
                FunctionReturns::Type(self.parse_function_type()?)
            })
        } else {
            None
        };
        let mut function = CreateFunction {
            or_replace,
            procedure,
            name,
            params,
            returns,
            language: None,
            volatility: None,
            strict: None,
            security_definer: None,
            leakproof: None,
            window: false,
            parallel: None,
            cost: None,
            rows: None,
            support: None,
            transforms: vec![],
            settings: vec![],
            body: None,
        };
        while self.parse_function_option(&mut function)? {}

        if function.body.is_none() {
            function.body = self.opt_sql_function_body()?;
        }
        Ok(StatementKind::CreateFunction(Box::new(function)))
    }

    /// Returns whether there was an option.
    fn parse_function_option(&mut self, function: &mut CreateFunction) -> Result<bool> {
        if self.eat(K::Language) {
            function.language = Some(self.parse_word_or_string()?);
        } else if self.eat(K::As) {
            let definition = self.parse_string()?;
            let link_symbol = if self.eat(T::Comma) { Some(self.parse_string()?) } else { None };
            function.body = Some(FunctionBody::Source { definition, link_symbol });
        } else if self.eat(K::Immutable) {
            function.volatility = Some(Volatility::Immutable);
        } else if self.eat(K::Stable) {
            function.volatility = Some(Volatility::Stable);
        } else if self.eat(K::Volatile) {
            function.volatility = Some(Volatility::Volatile);
        } else if self.eat(K::Strict) || self.eat_all(&[K::Returns, K::Null, K::On, K::Null, K::Input]) {
            function.strict = Some(true);
        } else if self.eat_all(&[K::Called, K::On, K::Null, K::Input]) {
            function.strict = Some(false);
        } else if self.at(K::Security) || self.at_all(&[K::External, K::Security]) {
            self.eat(K::External);
            self.bump();
            let definer = self.eat(K::Definer);
            if !definer {
                self.expect(K::Invoker)?;
            }
            function.security_definer = Some(definer);
        } else if self.eat(K::Leakproof) {
            function.leakproof = Some(true);
        } else if self.eat_all(&[K::Not, K::Leakproof]) {
            function.leakproof = Some(false);
        } else if self.eat(K::Window) {
            function.window = true;
        } else if self.eat(K::Parallel) {
            function.parallel = Some(self.parse_col_id()?);
        } else if self.eat(K::Cost) {
            function.cost = Some(self.parse_float()?);
        } else if self.eat(K::Rows) {
            function.rows = Some(self.parse_float()?);
        } else if self.eat(K::Support) {
            function.support = Some(self.parse_object_name()?);
        } else if self.eat(K::Transform) {
            function.transforms = self.comma_separated(|p| {
                p.expect_all(&[K::For, K::Type])?;
                p.parse_data_type()
            })?;
        } else if self.eat(K::Set) {
            let mut lookahead = 1;
            while self.nth_at(lookahead, T::Dot) {
                lookahead += 2;
            }
            function.settings.push(if self.nth_at(lookahead, K::From) {
                let name = self.parse_object_name()?;
                self.expect_all(&[K::From, K::Current])?;
                FunctionSetting::FromCurrent(name)
            } else {
                FunctionSetting::Set(self.parse_set_variable()?)
            });
        } else {
            return Ok(false);
        }
        Ok(true)
    }

    fn parse_float(&mut self) -> Result<f64> {
        let value = match self.parse_signed_number()? {
            Literal::Integer(value) => Some(value as f64),
            Literal::Number(text) => text.parse().ok(),
            _ => None,
        };
        match value {
            Some(value) => Ok(value),
            None => self.unexpected("a number"),
        }
    }

    fn opt_sql_function_body(&mut self) -> Result<Option<FunctionBody>> {
        if self.eat(K::Return) {
            return Ok(Some(FunctionBody::Return(self.parse_expr()?)));
        }
        if !self.eat_all(&[K::Begin, K::Atomic]) {
            return Ok(None);
        }
        let mut statements = Vec::new();
        loop {
            while self.eat(T::Semicolon) {}
            if self.eat(K::End) {
                return Ok(Some(FunctionBody::Atomic(statements)));
            }
            statements.push(if self.eat(K::Return) {
                AtomicStatement::Return(self.parse_expr()?)
            } else {
                AtomicStatement::Statement(self.parse_statement()?)
            });
            self.expect(T::Semicolon)?;
        }
    }

    pub(super) fn parse_function_params(&mut self) -> Result<Vec<FunctionParam>> {
        self.mark_function();
        self.expect(T::LParen)?;
        let params =
            if self.at(T::RParen) { vec![] } else { self.comma_separated(Self::parse_function_param)? };
        if self.at(K::Order) {
            return self.unsupported("ordered-set aggregate signatures");
        }
        self.expect(T::RParen)?;
        Ok(params)
    }

    /// `[mode] [name] type`, or `name mode type`
    fn parse_function_param(&mut self) -> Result<FunctionParam> {
        let mut mode = self.opt_param_mode();
        let name = if self.at_param_name() { Some(self.parse_name(TYPE_FUNC_NAME)?) } else { None };
        if mode.is_none() && name.is_some() {
            mode = self.opt_param_mode();
        }
        let data_type = self.parse_function_type()?;
        let default = if self.eat(K::Default) || self.eat("=") { Some(self.parse_expr()?) } else { None };
        Ok(FunctionParam { mode, name, data_type, default })
    }

    /// Whether the next word is a parameter name, that is, followed by a type.
    fn at_param_name(&self) -> bool {
        if !self.nth_is_name(0, TYPE_FUNC_NAME) || self.at_all(&[K::Double, K::Precision]) {
            return false;
        }
        self.nth_is_name(1, NON_RESERVED) || matches!(self.nth(1), T::Keyword(K::In | K::Variadic))
    }

    fn opt_param_mode(&mut self) -> Option<ParamMode> {
        if self.eat(K::In) {
            return Some(if self.eat(K::Out) { ParamMode::InOut } else { ParamMode::In });
        }
        [(K::Out, ParamMode::Out), (K::Inout, ParamMode::InOut), (K::Variadic, ParamMode::Variadic)]
            .into_iter()
            .find_map(|(keyword, mode)| self.eat(keyword).then_some(mode))
    }

    // --------------------------------------------------- triggers and policies

    fn parse_create_trigger(&mut self, or_replace: bool) -> Result<StatementKind> {
        let constraint = self.eat(K::Constraint);
        self.expect(K::Trigger)?;
        let name = self.parse_col_id()?;
        let timing = if self.eat(K::Before) {
            TriggerTiming::Before
        } else if self.eat(K::After) {
            TriggerTiming::After
        } else {
            self.expect_all(&[K::Instead, K::Of])?;
            TriggerTiming::InsteadOf
        };
        let mut events = vec![self.parse_trigger_event()?];
        while self.eat(K::Or) {
            events.push(self.parse_trigger_event()?);
        }
        self.expect(K::On)?;
        let table = self.parse_object_name()?;
        let from = if constraint && self.eat(K::From) { Some(self.parse_object_name()?) } else { None };
        let attributes =
            if constraint { self.parse_constraint_attributes()? } else { ConstraintAttributes::default() };

        let (mut old_table, mut new_table) = (None, None);
        if self.eat(K::Referencing) {
            while self.at(K::Old) || self.at(K::New) {
                let old = self.eat(K::Old);
                if !old {
                    self.expect(K::New)?;
                }
                self.expect(K::Table)?;
                self.eat(K::As);
                let name = Some(self.parse_col_id()?);
                if old {
                    old_table = name;
                } else {
                    new_table = name;
                }
            }
        }
        let mut for_each_row = false;
        if self.eat(K::For) {
            self.eat(K::Each);
            for_each_row = self.eat(K::Row);
            if !for_each_row {
                self.expect(K::Statement)?;
            }
        }
        let when = if self.eat(K::When) { Some(self.parenthesized(Self::parse_expr)?) } else { None };
        self.expect(K::Execute)?;
        if !self.eat(K::Function) {
            self.expect(K::Procedure)?;
        }
        let function = self.parse_function_name()?;
        self.mark_function();
        self.expect(T::LParen)?;
        let args = if self.at(T::RParen) { vec![] } else { self.comma_separated(Self::parse_trigger_arg)? };
        self.expect(T::RParen)?;
        Ok(StatementKind::CreateTrigger(Box::new(CreateTrigger {
            or_replace,
            constraint,
            name,
            timing,
            events,
            table,
            from,
            attributes,
            old_table,
            new_table,
            for_each_row,
            when,
            function,
            args,
        })))
    }

    fn parse_trigger_event(&mut self) -> Result<TriggerEvent> {
        if self.eat(K::Insert) {
            Ok(TriggerEvent::Insert)
        } else if self.eat(K::Delete) {
            Ok(TriggerEvent::Delete)
        } else if self.eat(K::Truncate) {
            Ok(TriggerEvent::Truncate)
        } else {
            self.expect(K::Update)?;
            let columns = if self.eat(K::Of) { self.comma_separated(Self::parse_col_id)? } else { vec![] };
            Ok(TriggerEvent::Update(columns))
        }
    }

    /// Trigger arguments are always passed as strings.
    fn parse_trigger_arg(&mut self) -> Result<String> {
        let arg = match self.peek() {
            T::String(value) | T::Number(value) => value.clone(),
            T::Integer(value) => value.to_string(),
            _ => return self.parse_label().map(|word| word.name),
        };
        self.bump();
        Ok(arg)
    }

    fn parse_create_policy(&mut self) -> Result<StatementKind> {
        self.expect(K::Policy)?;
        let name = self.parse_col_id()?;
        self.expect(K::On)?;
        let table = self.parse_object_name()?;
        let mut permissive = true;
        if self.eat(K::As) {
            permissive = self.eat_word("permissive");
            if !permissive && !self.eat_word("restrictive") {
                return self.unexpected("PERMISSIVE or RESTRICTIVE");
            }
        }
        let mut command = PolicyCommand::All;
        if self.eat(K::For) {
            command = match self.peek() {
                T::Keyword(K::All) => PolicyCommand::All,
                T::Keyword(K::Select) => PolicyCommand::Select,
                T::Keyword(K::Insert) => PolicyCommand::Insert,
                T::Keyword(K::Update) => PolicyCommand::Update,
                T::Keyword(K::Delete) => PolicyCommand::Delete,
                _ => return self.unexpected("ALL, SELECT, INSERT, UPDATE or DELETE"),
            };
            self.bump();
        }
        let (roles, using, with_check) = self.parse_policy_clauses()?;
        Ok(StatementKind::CreatePolicy(Box::new(CreatePolicy {
            name,
            table,
            permissive,
            command,
            roles,
            using,
            with_check,
        })))
    }

    /// `TO roles USING (...) WITH CHECK (...)`
    pub(super) fn parse_policy_clauses(&mut self) -> Result<(Vec<Role>, Option<Expr>, Option<Expr>)> {
        let roles = if self.eat(K::To) { self.comma_separated(Self::parse_role)? } else { vec![] };
        let using = if self.eat(K::Using) { Some(self.parenthesized(Self::parse_expr)?) } else { None };
        let with_check = if self.eat_all(&[K::With, K::Check]) {
            Some(self.parenthesized(Self::parse_expr)?)
        } else {
            None
        };
        Ok((roles, using, with_check))
    }
}
