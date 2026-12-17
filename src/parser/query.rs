//! Queries: `SELECT`, `VALUES`, `TABLE`, set operations and their clauses.

use super::*;

impl Parser<'_> {
    /// Whether the `(` at the current position encloses a query, rather than
    /// an expression or a join.
    ///
    /// `((SELECT 1) UNION SELECT 2)` and `((SELECT 1) + 2)` only differ after
    /// the inner parentheses, so look at what follows those.
    pub(super) fn at_query_parens(&self) -> bool {
        let mut open = self.pos;
        while self.tokens[open].kind == T::LParen {
            open += 1;
        }
        let starts_query = match &self.tokens[open].kind {
            T::Keyword(K::Select | K::With | K::Table) => true,
            // `values` can also be a column name.
            T::Keyword(K::Values) => self.tokens[open + 1].kind == T::LParen,
            _ => false,
        };
        open > self.pos
            && starts_query
            && (self.pos + 1..open).all(|inner| {
                let close = self.closing[inner];
                // Unbalanced input fails later with a better message.
                close == usize::MAX
                    || matches!(
                        self.tokens[close + 1].kind,
                        T::RParen
                            | T::Keyword(
                                K::Union
                                    | K::Intersect
                                    | K::Except
                                    | K::Order
                                    | K::Limit
                                    | K::Offset
                                    | K::Fetch
                                    | K::For
                            )
                    )
            })
    }

    pub(super) fn parse_parenthesized_query(&mut self) -> Result<Box<Query>> {
        self.parenthesized(Self::parse_query).map(Box::new)
    }

    pub(super) fn parse_query(&mut self) -> Result<Query> {
        let with = self.opt_with()?;
        self.parse_query_after_with(with)
    }

    pub(super) fn parse_query_after_with(&mut self, with: Option<With>) -> Result<Query> {
        self.nested(|p| {
            let body = p.parse_set_expr(0)?;
            let mut query =
                Query { with, body, order_by: vec![], limit: None, offset: None, locking: vec![] };
            query.order_by = p.opt_order_by()?;
            // LIMIT, OFFSET and locking clauses come in any order, but the
            // locking clauses have to stay together.
            p.parse_limit(&mut query)?;
            p.parse_locking(&mut query)?;
            if query.limit.is_none() && query.offset.is_none() {
                p.parse_limit(&mut query)?;
            }
            // Drop redundant parentheses around the whole query.
            if query.with.is_none()
                && has_only_body(&query)
                && let SetExpr::Query(inner) = query.body
            {
                return Ok(*inner);
            }
            Ok(query)
        })
    }

    fn parse_set_expr(&mut self, min: u8) -> Result<SetExpr> {
        let mut left = self.parse_set_operand()?;
        loop {
            let (op, bp) = match self.peek() {
                T::Keyword(K::Union) => (SetOperator::Union, 1),
                T::Keyword(K::Except) => (SetOperator::Except, 1),
                T::Keyword(K::Intersect) => (SetOperator::Intersect, 2),
                _ => return Ok(left),
            };
            if bp <= min {
                return Ok(left);
            }
            self.bump();
            let all = self.eat(K::All);
            if !all {
                self.eat(K::Distinct);
            }
            let right = Box::new(self.parse_set_expr(bp)?);
            left = SetExpr::SetOperation { op, all, left: Box::new(left), right };
        }
    }

    fn parse_set_operand(&mut self) -> Result<SetExpr> {
        match self.peek() {
            T::LParen => {
                let query = self.parse_parenthesized_query()?;
                Ok(if query.with.is_none() && has_only_body(&query) {
                    query.body
                } else {
                    SetExpr::Query(query)
                })
            }
            T::Keyword(K::Select) => self.parse_select().map(|select| SetExpr::Select(Box::new(select))),
            T::Keyword(K::Values) => {
                self.bump();
                let rows = self.comma_separated(|p| p.paren_list(Self::parse_expr))?;
                Ok(SetExpr::Values(rows))
            }
            T::Keyword(K::Table) => {
                self.bump();
                self.parse_relation_ref().map(SetExpr::Table)
            }
            _ => self.unexpected("SELECT, VALUES, TABLE or `(`"),
        }
    }

    fn parse_select(&mut self) -> Result<Select> {
        self.expect(K::Select)?;
        let distinct = if self.eat(K::Distinct) {
            Some(if self.eat(K::On) {
                Distinct::On(self.paren_list(Self::parse_expr)?)
            } else {
                Distinct::All
            })
        } else {
            self.eat(K::All);
            None
        };
        let items = if distinct.is_none() && self.at_end_of_select_list() {
            vec![]
        } else {
            self.comma_separated(Self::parse_select_item)?
        };
        let into = if self.eat(K::Into) { Some(self.parse_select_into()?) } else { None };
        let from = if self.eat(K::From) { self.comma_separated(Self::parse_table_ref)? } else { vec![] };
        let filter = self.opt_where()?;
        let group_by = if self.eat_all(&[K::Group, K::By]) {
            let distinct = self.eat(K::Distinct);
            if !distinct {
                self.eat(K::All);
            }
            Some(GroupBy { distinct, items: self.comma_separated(Self::parse_group_by_item)? })
        } else {
            None
        };
        let having = if self.eat(K::Having) { Some(self.parse_expr()?) } else { None };
        let windows = if self.eat(K::Window) {
            self.comma_separated(|p| {
                let name = p.parse_col_id()?;
                p.expect(K::As)?;
                Ok(NamedWindow { name, spec: p.parse_window_spec()? })
            })?
        } else {
            vec![]
        };
        Ok(Select { distinct, items, into, from, filter, group_by, having, windows })
    }

    fn at_end_of_select_list(&self) -> bool {
        matches!(
            self.peek(),
            T::Eof
                | T::Semicolon
                | T::RParen
                | T::Keyword(
                    K::Into
                        | K::From
                        | K::Where
                        | K::Group
                        | K::Having
                        | K::Window
                        | K::Union
                        | K::Intersect
                        | K::Except
                        | K::Order
                        | K::Limit
                        | K::Offset
                        | K::Fetch
                        | K::For
                        | K::On
                        | K::Returning
                )
        )
    }

    pub(super) fn parse_select_item(&mut self) -> Result<SelectItem> {
        let start = self.start();
        if self.eat("*") {
            let expr = Expr { kind: ExprKind::Wildcard(None), span: self.span_from(start) };
            return Ok(SelectItem { expr, alias: None });
        }
        let expr = self.parse_expr()?;
        let bare_label = match self.peek() {
            T::Ident(_) => true,
            T::Keyword(k) => k.is_bare_label(),
            _ => false,
        };
        let alias = if self.eat(K::As) || bare_label { Some(self.parse_label()?) } else { None };
        Ok(SelectItem { expr, alias })
    }

    fn parse_select_into(&mut self) -> Result<SelectInto> {
        let persistence = if self.eat(K::Temporary) || self.eat(K::Temp) {
            Persistence::Temporary
        } else if self.at(K::Unlogged) {
            self.bump();
            Persistence::Unlogged
        } else {
            Persistence::Permanent
        };
        self.eat(K::Table);
        Ok(SelectInto { persistence, name: self.parse_object_name()? })
    }

    pub(super) fn opt_where(&mut self) -> Result<Option<Expr>> {
        if self.eat(K::Where) { self.parse_expr().map(Some) } else { Ok(None) }
    }

    fn parse_group_by_item(&mut self) -> Result<GroupByItem> {
        if self.at(T::LParen) && self.nth_at(1, T::RParen) {
            self.pos += 2;
            return Ok(GroupByItem::Empty);
        }
        if self.eat_all(&[K::Grouping, K::Sets]) {
            let sets = self.nested(|p| p.paren_list(Self::parse_group_by_item))?;
            return Ok(GroupByItem::GroupingSets(sets));
        }
        if self.nth_at(1, T::LParen) {
            if self.eat(K::Rollup) {
                return self.paren_list(Self::parse_expr).map(GroupByItem::Rollup);
            }
            if self.eat(K::Cube) {
                return self.paren_list(Self::parse_expr).map(GroupByItem::Cube);
            }
        }
        self.parse_expr().map(GroupByItem::Expr)
    }

    // ------------------------------------------------------ trailing clauses

    pub(super) fn opt_order_by(&mut self) -> Result<Vec<OrderBy>> {
        if self.eat_all(&[K::Order, K::By]) {
            self.comma_separated(Self::parse_order_by_item)
        } else {
            Ok(vec![])
        }
    }

    pub(super) fn parse_order_by_item(&mut self) -> Result<OrderBy> {
        let expr = self.parse_expr()?;
        let direction = if self.eat(K::Using) {
            Some(SortDirection::Using(self.parse_sort_operator()?))
        } else {
            self.opt_sort_direction()
        };
        Ok(OrderBy { expr, direction, nulls: self.opt_nulls_order() })
    }

    /// `op` or `OPERATOR(schema.op)`
    pub(super) fn parse_sort_operator(&mut self) -> Result<Operator> {
        if self.eat(K::Operator) {
            self.parenthesized(Self::parse_any_operator)
        } else {
            self.parse_any_operator()
        }
    }

    pub(super) fn opt_sort_direction(&mut self) -> Option<SortDirection> {
        if self.eat(K::Asc) {
            Some(SortDirection::Asc)
        } else if self.eat(K::Desc) {
            Some(SortDirection::Desc)
        } else {
            None
        }
    }

    pub(super) fn opt_nulls_order(&mut self) -> Option<NullsOrder> {
        if self.eat_all(&[K::Nulls, K::First]) {
            Some(NullsOrder::First)
        } else if self.eat_all(&[K::Nulls, K::Last]) {
            Some(NullsOrder::Last)
        } else {
            None
        }
    }

    fn parse_limit(&mut self, query: &mut Query) -> Result<()> {
        let (mut seen_limit, mut seen_offset) = (false, false);
        loop {
            if !seen_limit && self.eat(K::Limit) {
                seen_limit = true;
                if !self.eat(K::All) {
                    query.limit = Some(Limit { count: self.parse_expr()?, with_ties: false });
                }
            } else if !seen_limit && self.eat(K::Fetch) {
                seen_limit = true;
                query.limit = Some(self.parse_fetch()?);
            } else if !seen_offset && self.eat(K::Offset) {
                seen_offset = true;
                query.offset = Some(self.parse_expr()?);
                let _ = self.eat(K::Row) || self.eat(K::Rows);
            } else {
                return Ok(());
            }
        }
    }

    /// After `FETCH`.
    fn parse_fetch(&mut self) -> Result<Limit> {
        if !self.eat(K::First) {
            self.expect(K::Next)?;
        }
        let start = self.start();
        let count = if self.at(K::Row) || self.at(K::Rows) {
            let kind = ExprKind::Literal(Literal::Integer(1));
            Expr { kind, span: Span { start, end: start } }
        } else if self.at("-") || self.at("+") {
            // Only a constant is allowed, but that is not worth checking.
            self.parse_expr()?
        } else {
            self.parse_primary()?
        };
        if !self.eat(K::Row) {
            self.expect(K::Rows)?;
        }
        let with_ties = self.eat_all(&[K::With, K::Ties]);
        if !with_ties {
            self.expect(K::Only)?;
        }
        Ok(Limit { count, with_ties })
    }

    fn parse_locking(&mut self, query: &mut Query) -> Result<()> {
        if self.eat_all(&[K::For, K::Read, K::Only]) {
            return Ok(());
        }
        while self.eat(K::For) {
            let strength = if self.eat(K::Update) {
                LockStrength::Update
            } else if self.eat(K::Share) {
                LockStrength::Share
            } else if self.eat(K::No) {
                self.expect_all(&[K::Key, K::Update])?;
                LockStrength::NoKeyUpdate
            } else {
                self.expect_all(&[K::Key, K::Share])?;
                LockStrength::KeyShare
            };
            let of = if self.eat(K::Of) { self.comma_separated(Self::parse_object_name)? } else { vec![] };
            let wait = if self.eat(K::Nowait) {
                LockWait::NoWait
            } else if self.eat_all(&[K::Skip, K::Locked]) {
                LockWait::SkipLocked
            } else {
                LockWait::Block
            };
            query.locking.push(Locking { strength, of, wait });
        }
        Ok(())
    }

    // ------------------------------------------------------------------- WITH

    pub(super) fn opt_with(&mut self) -> Result<Option<With>> {
        if !self.eat(K::With) {
            return Ok(None);
        }
        let recursive = self.eat(K::Recursive);
        Ok(Some(With { recursive, ctes: self.comma_separated(Self::parse_cte)? }))
    }

    fn parse_cte(&mut self) -> Result<Cte> {
        let name = self.parse_col_id()?;
        let columns = self.opt_column_list()?;
        self.expect(K::As)?;
        let materialized = if self.eat(K::Materialized) {
            Some(true)
        } else if self.eat_all(&[K::Not, K::Materialized]) {
            Some(false)
        } else {
            None
        };
        let statement = self.parenthesized(|p| {
            let start = p.start();
            let kind = p.parse_dml()?;
            Ok(Box::new(Statement { kind, span: p.span_from(start) }))
        })?;
        let search = if self.eat(K::Search) { Some(self.parse_cte_search()?) } else { None };
        let cycle = if self.eat(K::Cycle) { Some(self.parse_cte_cycle()?) } else { None };
        Ok(Cte { name, columns, materialized, statement, search, cycle })
    }

    fn parse_cte_search(&mut self) -> Result<CteSearch> {
        let breadth_first = self.eat(K::Breadth);
        if !breadth_first {
            self.expect(K::Depth)?;
        }
        self.expect_all(&[K::First, K::By])?;
        let columns = self.comma_separated(Self::parse_col_id)?;
        self.expect(K::Set)?;
        Ok(CteSearch { breadth_first, columns, sequence_column: self.parse_col_id()? })
    }

    fn parse_cte_cycle(&mut self) -> Result<CteCycle> {
        let columns = self.comma_separated(Self::parse_col_id)?;
        self.expect(K::Set)?;
        let mark_column = self.parse_col_id()?;
        let mark_values = if self.eat(K::To) {
            let value = self.parse_primary()?;
            self.expect(K::Default)?;
            Some((value, self.parse_primary()?))
        } else {
            None
        };
        self.expect(K::Using)?;
        Ok(CteCycle { columns, mark_column, mark_values, path_column: self.parse_col_id()? })
    }

    // ---------------------------------------------------------------- windows

    pub(super) fn parse_window_spec(&mut self) -> Result<WindowSpec> {
        self.expect(T::LParen)?;
        let at_clause = matches!(self.peek(), T::Keyword(K::Partition | K::Range | K::Rows | K::Groups));
        let base = if !at_clause && self.nth_is_col_id(0) { Some(self.parse_col_id()?) } else { None };
        let partition_by = if self.eat_all(&[K::Partition, K::By]) {
            self.comma_separated(Self::parse_expr)?
        } else {
            vec![]
        };
        let order_by = self.opt_order_by()?;
        let unit = if self.eat(K::Rows) {
            Some(FrameUnit::Rows)
        } else if self.eat(K::Range) {
            Some(FrameUnit::Range)
        } else if self.eat(K::Groups) {
            Some(FrameUnit::Groups)
        } else {
            None
        };
        let frame = match unit {
            Some(unit) => Some(self.parse_window_frame(unit)?),
            None => None,
        };
        self.expect(T::RParen)?;
        Ok(WindowSpec { base, partition_by, order_by, frame })
    }

    fn parse_window_frame(&mut self, unit: FrameUnit) -> Result<WindowFrame> {
        let (start, end) = if self.eat(K::Between) {
            let start = self.parse_frame_bound()?;
            self.expect(K::And)?;
            (start, Some(self.parse_frame_bound()?))
        } else {
            (self.parse_frame_bound()?, None)
        };
        let exclude = if self.eat(K::Exclude) {
            Some(if self.eat_all(&[K::Current, K::Row]) {
                FrameExclusion::CurrentRow
            } else if self.eat(K::Group) {
                FrameExclusion::Group
            } else if self.eat(K::Ties) {
                FrameExclusion::Ties
            } else {
                self.expect_all(&[K::No, K::Others])?;
                FrameExclusion::NoOthers
            })
        } else {
            None
        };
        Ok(WindowFrame { unit, start, end, exclude })
    }

    fn parse_frame_bound(&mut self) -> Result<FrameBound> {
        if self.eat_all(&[K::Current, K::Row]) {
            return Ok(FrameBound::CurrentRow);
        }
        if self.eat_all(&[K::Unbounded, K::Preceding]) {
            return Ok(FrameBound::UnboundedPreceding);
        }
        if self.eat_all(&[K::Unbounded, K::Following]) {
            return Ok(FrameBound::UnboundedFollowing);
        }
        let offset = self.parse_expr()?;
        if self.eat(K::Preceding) {
            return Ok(FrameBound::Preceding(offset));
        }
        self.expect(K::Following)?;
        Ok(FrameBound::Following(offset))
    }

    // ------------------------------------------------------------------- FROM

    /// `name`, `name *`, `ONLY name` or `ONLY (name)`
    pub(super) fn parse_relation_ref(&mut self) -> Result<RelationRef> {
        if self.eat(K::Only) {
            let name = if self.at(T::LParen) {
                self.parenthesized(Self::parse_object_name)?
            } else {
                self.parse_object_name()?
            };
            return Ok(RelationRef { name, only: true });
        }
        let name = self.parse_object_name()?;
        self.eat("*");
        Ok(RelationRef { name, only: false })
    }

    pub(super) fn parse_table_ref(&mut self) -> Result<TableRef> {
        let left = self.nested(Self::parse_table_primary)?;
        self.parse_joins(left, false)
    }

    /// With `nested`, stops at the condition of an enclosing join, as in
    /// `a JOIN b JOIN c ON ... ON ...`.
    fn parse_joins(&mut self, mut left: TableRef, nested: bool) -> Result<TableRef> {
        loop {
            if nested && (self.at(K::On) || self.at(K::Using)) {
                return Ok(left);
            }
            let (kind, condition, right);
            if self.eat(K::Cross) {
                self.expect(K::Join)?;
                kind = JoinKind::Cross;
                condition = JoinCondition::None;
                right = self.nested(Self::parse_table_primary)?;
            } else if self.eat(K::Natural) {
                kind = match self.parse_join_kind()? {
                    Some(kind) => kind,
                    None => return self.unexpected("JOIN"),
                };
                condition = JoinCondition::Natural;
                right = self.nested(Self::parse_table_primary)?;
            } else if let Some(found) = self.parse_join_kind()? {
                kind = found;
                right = self.nested(|p| {
                    let right = p.parse_table_primary()?;
                    p.parse_joins(right, true)
                })?;
                condition = self.parse_join_condition()?;
            } else {
                return Ok(left);
            }
            left = TableRef::Join(Box::new(Join { left, right, kind, condition, alias: None }));
        }
    }

    /// Consumes `[INNER | {LEFT | RIGHT | FULL} [OUTER]] JOIN`.
    fn parse_join_kind(&mut self) -> Result<Option<JoinKind>> {
        let kind = match self.peek() {
            T::Keyword(K::Join) => {
                self.bump();
                return Ok(Some(JoinKind::Inner));
            }
            T::Keyword(K::Inner) => JoinKind::Inner,
            T::Keyword(K::Left) => JoinKind::Left,
            T::Keyword(K::Right) => JoinKind::Right,
            T::Keyword(K::Full) => JoinKind::Full,
            _ => return Ok(None),
        };
        self.bump();
        if kind != JoinKind::Inner {
            self.eat(K::Outer);
        }
        self.expect(K::Join)?;
        Ok(Some(kind))
    }

    fn parse_join_condition(&mut self) -> Result<JoinCondition> {
        if self.eat(K::Using) {
            let columns = self.parse_column_list()?;
            let alias = if self.eat(K::As) { Some(self.parse_col_id()?) } else { None };
            return Ok(JoinCondition::Using { columns, alias });
        }
        self.expect(K::On)?;
        self.parse_expr().map(JoinCondition::On)
    }

    fn parse_table_primary(&mut self) -> Result<TableRef> {
        let lateral = self.eat(K::Lateral);
        if self.at_query_parens() {
            let query = self.parse_parenthesized_query()?;
            return Ok(TableRef::Subquery { lateral, query, alias: self.opt_table_alias()? });
        }
        if self.at(T::LParen) && !lateral {
            let inner = self.parenthesized(Self::parse_table_ref)?;
            let TableRef::Join(mut join) = inner else {
                return self.fail(ErrorKind::Syntax, "only a join or a query can be parenthesized in FROM");
            };
            if let Some(alias) = self.opt_table_alias()? {
                if join.alias.is_some() {
                    return self.fail(ErrorKind::Syntax, "this join already has an alias");
                }
                join.alias = Some(alias);
            }
            return Ok(TableRef::Join(join));
        }
        if self.at_all(&[K::Rows, K::From]) && self.nth_at(2, T::LParen) {
            self.pos += 2;
            let functions = self.paren_list(|p| {
                let call = p.parse_table_function_call()?;
                let columns =
                    if p.eat(K::As) { p.paren_list(Self::parse_table_function_column)? } else { vec![] };
                Ok(TableFunctionItem { call, columns })
            })?;
            let with_ordinality = self.eat_all(&[K::With, K::Ordinality]);
            let alias = self.opt_table_alias()?;
            return Ok(TableRef::Function(Box::new(TableFunction {
                lateral,
                functions,
                with_ordinality,
                alias,
            })));
        }
        if lateral || self.at_table_function() {
            return self.parse_table_function(lateral);
        }

        let relation = self.parse_relation_ref()?;
        let alias = self.opt_table_alias()?;
        let sample = if self.eat(K::Tablesample) {
            let first = self.parse_non_reserved()?;
            let method = self.parse_name_rest(first)?;
            let args = self.paren_list(Self::parse_expr)?;
            let repeatable =
                if self.eat(K::Repeatable) { Some(self.parenthesized(Self::parse_expr)?) } else { None };
            Some(Box::new(TableSample { method, args, repeatable }))
        } else {
            None
        };
        Ok(TableRef::Table { relation, alias, sample })
    }

    fn at_table_function(&self) -> bool {
        if let T::Keyword(k) = self.peek() {
            let reserved = k.category() == Category::Reserved;
            if reserved || k.category() == Category::TypeFuncName {
                return *k != K::Only;
            }
        }
        // A possibly qualified name followed by `(`.
        let mut n = 1;
        while self.nth_at(n, T::Dot) {
            n += 2;
        }
        self.nth_is_col_id(0) && self.nth_at(n, T::LParen)
    }

    fn parse_table_function(&mut self, lateral: bool) -> Result<TableRef> {
        let call = self.parse_table_function_call()?;
        let with_ordinality = self.eat_all(&[K::With, K::Ordinality]);
        let mut columns = vec![];
        let mut alias = None;
        if self.at(K::As) && self.nth_at(1, T::LParen) {
            self.bump();
            columns = self.paren_list(Self::parse_table_function_column)?;
        } else if self.eat(K::As) || self.nth_is_col_id(0) {
            let name = self.parse_col_id()?;
            let only_names = matches!(self.nth(2), T::Comma | T::RParen);
            let mut names = vec![];
            if self.at(T::LParen) && only_names {
                names = self.parse_column_list()?;
            } else if self.at(T::LParen) {
                columns = self.paren_list(Self::parse_table_function_column)?;
            }
            alias = Some(TableAlias { name, columns: names });
        }
        let functions = vec![TableFunctionItem { call, columns }];
        Ok(TableRef::Function(Box::new(TableFunction { lateral, functions, with_ordinality, alias })))
    }

    fn parse_table_function_call(&mut self) -> Result<TableFunctionCall> {
        let expr = self.parse_primary()?;
        match expr.kind {
            ExprKind::Function(call)
                if call.over.is_some() || call.filter.is_some() || !call.within_group.is_empty() =>
            {
                self.fail(ErrorKind::Syntax, "aggregate and window clauses are not allowed in FROM")
            }
            ExprKind::Function(call) => Ok(TableFunctionCall::Call(call)),
            ExprKind::SqlValue { .. }
            | ExprKind::Coalesce(_)
            | ExprKind::NullIf(..)
            | ExprKind::Greatest(_)
            | ExprKind::Least(_)
            | ExprKind::Cast { .. } => Ok(TableFunctionCall::Expr(expr)),
            _ => self.fail(ErrorKind::Syntax, "expected a function call in FROM"),
        }
    }

    fn parse_table_function_column(&mut self) -> Result<TableFunctionColumn> {
        let name = self.parse_col_id()?;
        let data_type = self.parse_data_type()?;
        Ok(TableFunctionColumn { name, data_type, collation: self.opt_collate()? })
    }

    pub(super) fn opt_collate(&mut self) -> Result<Option<ObjectName>> {
        if self.eat(K::Collate) { self.parse_object_name().map(Some) } else { Ok(None) }
    }

    fn opt_table_alias(&mut self) -> Result<Option<TableAlias>> {
        if !self.eat(K::As) && !self.nth_is_col_id(0) {
            return Ok(None);
        }
        let name = self.parse_col_id()?;
        Ok(Some(TableAlias { name, columns: self.opt_column_list()? }))
    }
}

/// Whether nothing but the body (and maybe `WITH`) is set.
fn has_only_body(query: &Query) -> bool {
    query.order_by.is_empty() && query.limit.is_none() && query.offset.is_none() && query.locking.is_empty()
}
