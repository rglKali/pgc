//! `INSERT`, `UPDATE`, `DELETE`, `MERGE` and `TRUNCATE`.

use super::*;

impl Parser<'_> {
    /// Any statement that can appear in a `WITH` clause, or have one.
    pub(super) fn parse_dml(&mut self) -> Result<StatementKind> {
        let with = self.opt_with()?;
        Ok(match self.peek() {
            T::Keyword(K::Insert) => StatementKind::Insert(Box::new(self.parse_insert(with)?)),
            T::Keyword(K::Update) => StatementKind::Update(Box::new(self.parse_update(with)?)),
            T::Keyword(K::Delete) => StatementKind::Delete(Box::new(self.parse_delete(with)?)),
            T::Keyword(K::Merge) => StatementKind::Merge(Box::new(self.parse_merge(with)?)),
            _ => StatementKind::Query(Box::new(self.parse_query_after_with(with)?)),
        })
    }

    fn parse_insert(&mut self, with: Option<With>) -> Result<Insert> {
        self.expect_all(&[K::Insert, K::Into])?;
        let table = self.parse_object_name()?;
        let alias = if self.eat(K::As) { Some(self.parse_col_id()?) } else { None };
        let columns =
            if self.at_query_parens() { vec![] } else { self.opt_paren_list(Self::parse_assignment_target)? };
        let overriding = self.opt_overriding()?;
        let source = if self.eat_all(&[K::Default, K::Values]) {
            InsertSource::DefaultValues
        } else {
            InsertSource::Query(Box::new(self.parse_query()?))
        };
        let on_conflict =
            if self.eat_all(&[K::On, K::Conflict]) { Some(self.parse_on_conflict()?) } else { None };
        let returning = self.opt_returning()?;
        Ok(Insert { with, table, alias, columns, overriding, source, on_conflict, returning })
    }

    fn opt_overriding(&mut self) -> Result<Option<Overriding>> {
        if !self.eat(K::Overriding) {
            return Ok(None);
        }
        let overriding = if self.eat(K::System) {
            Overriding::SystemValue
        } else {
            self.expect(K::User)?;
            Overriding::UserValue
        };
        self.expect(K::Value)?;
        Ok(Some(overriding))
    }

    fn parse_on_conflict(&mut self) -> Result<OnConflict> {
        let target = if self.at(T::LParen) {
            let elements = self.paren_list(Self::parse_index_element)?;
            Some(ConflictTarget::Columns { elements, filter: self.opt_where()? })
        } else if self.eat_all(&[K::On, K::Constraint]) {
            Some(ConflictTarget::Constraint(self.parse_col_id()?))
        } else {
            None
        };
        self.expect(K::Do)?;
        let action = if self.eat(K::Nothing) {
            ConflictAction::DoNothing
        } else {
            self.expect_all(&[K::Update, K::Set])?;
            let assignments = self.comma_separated(Self::parse_assignment)?;
            ConflictAction::DoUpdate { assignments, filter: self.opt_where()? }
        };
        Ok(OnConflict { target, action })
    }

    fn parse_assignment_target(&mut self) -> Result<AssignmentTarget> {
        let column = self.parse_col_id()?;
        Ok(AssignmentTarget { column, path: self.parse_indirection_path()? })
    }

    fn parse_assignment(&mut self) -> Result<Assignment> {
        if self.at(T::LParen) {
            let targets = self.paren_list(Self::parse_assignment_target)?;
            self.expect("=")?;
            return Ok(Assignment::Multiple { targets, value: self.parse_expr()? });
        }
        let target = self.parse_assignment_target()?;
        self.expect("=")?;
        Ok(Assignment::Single { target, value: self.parse_expr()? })
    }

    fn opt_returning(&mut self) -> Result<Option<Returning>> {
        if !self.eat(K::Returning) {
            return Ok(None);
        }
        let mut returning = Returning { old_alias: None, new_alias: None, items: vec![] };
        if self.eat(K::With) {
            self.paren_list(|p| {
                let old = p.eat(K::Old);
                if !old {
                    p.expect(K::New)?;
                }
                p.expect(K::As)?;
                let alias = Some(p.parse_col_id()?);
                if old {
                    returning.old_alias = alias;
                } else {
                    returning.new_alias = alias;
                }
                Ok(())
            })?;
        }
        returning.items = self.comma_separated(Self::parse_select_item)?;
        Ok(Some(returning))
    }

    /// The alias of an `UPDATE`, `DELETE` or `MERGE` target.
    fn opt_target_alias(&mut self) -> Result<Option<Ident>> {
        // `UPDATE t SET ...` does not alias `t` as `set`.
        if self.eat(K::As) || (self.nth_is_col_id(0) && !self.at(K::Set)) {
            return self.parse_col_id().map(Some);
        }
        Ok(None)
    }

    fn parse_update(&mut self, with: Option<With>) -> Result<Update> {
        self.expect(K::Update)?;
        let table = self.parse_relation_ref()?;
        let alias = self.opt_target_alias()?;
        self.expect(K::Set)?;
        let assignments = self.comma_separated(Self::parse_assignment)?;
        let from = if self.eat(K::From) { self.comma_separated(Self::parse_table_ref)? } else { vec![] };
        let filter = self.parse_dml_where()?;
        let returning = self.opt_returning()?;
        Ok(Update { with, table, alias, assignments, from, filter, returning })
    }

    fn parse_delete(&mut self, with: Option<With>) -> Result<Delete> {
        self.expect_all(&[K::Delete, K::From])?;
        let table = self.parse_relation_ref()?;
        let alias = self.opt_target_alias()?;
        let using = if self.eat(K::Using) { self.comma_separated(Self::parse_table_ref)? } else { vec![] };
        let filter = self.parse_dml_where()?;
        let returning = self.opt_returning()?;
        Ok(Delete { with, table, alias, using, filter, returning })
    }

    fn parse_dml_where(&mut self) -> Result<Option<Expr>> {
        if self.at_all(&[K::Where, K::Current, K::Of]) {
            return self.unsupported("WHERE CURRENT OF");
        }
        self.opt_where()
    }

    fn parse_merge(&mut self, with: Option<With>) -> Result<Merge> {
        self.expect_all(&[K::Merge, K::Into])?;
        let table = self.parse_relation_ref()?;
        let alias = self.opt_target_alias()?;
        self.expect(K::Using)?;
        let source = self.parse_table_ref()?;
        self.expect(K::On)?;
        let on = self.parse_expr()?;
        let mut clauses = Vec::new();
        while clauses.is_empty() || self.at(K::When) {
            clauses.push(self.parse_merge_clause()?);
        }
        let returning = self.opt_returning()?;
        Ok(Merge { with, table, alias, source, on, clauses, returning })
    }

    fn parse_merge_clause(&mut self) -> Result<MergeClause> {
        self.expect(K::When)?;
        let matched = if self.eat(K::Matched) {
            MergeMatch::Matched
        } else {
            self.expect_all(&[K::Not, K::Matched])?;
            if self.eat_all(&[K::By, K::Source]) {
                MergeMatch::NotMatchedBySource
            } else {
                self.eat_all(&[K::By, K::Target]);
                MergeMatch::NotMatchedByTarget
            }
        };
        let condition = if self.eat(K::And) { Some(self.parse_expr()?) } else { None };
        self.expect(K::Then)?;

        let inserts = matched == MergeMatch::NotMatchedByTarget;
        let action = if self.eat_all(&[K::Do, K::Nothing]) {
            MergeAction::DoNothing
        } else if inserts {
            self.expect(K::Insert)?;
            let columns = self.opt_paren_list(Self::parse_assignment_target)?;
            let overriding = self.opt_overriding()?;
            let values = if columns.is_empty() && self.eat_all(&[K::Default, K::Values]) {
                None
            } else {
                self.expect(K::Values)?;
                Some(self.paren_list(Self::parse_expr)?)
            };
            MergeAction::Insert { columns, overriding, values }
        } else if self.eat(K::Delete) {
            MergeAction::Delete
        } else {
            self.expect_all(&[K::Update, K::Set])?;
            MergeAction::Update(self.comma_separated(Self::parse_assignment)?)
        };
        Ok(MergeClause { matched, condition, action })
    }

    pub(super) fn parse_truncate(&mut self) -> Result<StatementKind> {
        self.expect(K::Truncate)?;
        self.eat(K::Table);
        let tables = self.comma_separated(Self::parse_relation_ref)?;
        let restart_identity = self.eat_all(&[K::Restart, K::Identity]);
        if !restart_identity {
            self.eat_all(&[K::Continue, K::Identity]);
        }
        let cascade = self.opt_cascade();
        Ok(StatementKind::Truncate(Truncate { tables, restart_identity, cascade }))
    }

    /// `CASCADE` or the default, `RESTRICT`.
    pub(super) fn opt_cascade(&mut self) -> bool {
        let cascade = self.eat(K::Cascade);
        if !cascade {
            self.eat(K::Restrict);
        }
        cascade
    }
}
