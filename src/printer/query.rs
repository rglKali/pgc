//! Queries and their clauses.

use super::*;

impl Display for Query {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        if let Some(with) = &self.with {
            write!(f, "{with} ")?;
        }
        self.body.fmt(f)?;
        list_clause(f, " ORDER BY ", &self.order_by)?;
        // FETCH has to come after OFFSET in standard SQL, LIMIT before it by convention.
        match &self.limit {
            Some(Limit { count, with_ties: true }) => {
                clause(f, " OFFSET ", &self.offset)?;
                write!(f, " FETCH FIRST ({count}) ROWS WITH TIES")?;
            }
            limit => {
                clause(f, " LIMIT ", &limit.as_ref().map(|limit| &limit.count))?;
                clause(f, " OFFSET ", &self.offset)?;
            }
        }
        self.locking.iter().try_for_each(|locking| write!(f, " {locking}"))
    }
}

impl SetOperator {
    fn power(self) -> u8 {
        match self {
            SetOperator::Union | SetOperator::Except => 1,
            SetOperator::Intersect => 2,
        }
    }
}

impl Display for SetExpr {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        fn operand(f: &mut Formatter<'_>, operand: &SetExpr, min: u8) -> fmt::Result {
            match operand {
                SetExpr::SetOperation { op, .. } if op.power() < min => write!(f, "({operand})"),
                _ => operand.fmt(f),
            }
        }
        match self {
            SetExpr::Select(select) => select.fmt(f),
            SetExpr::Values(rows) => {
                f.write_str("VALUES ")?;
                for (i, row) in rows.iter().enumerate() {
                    flag(f, i > 0, ", ")?;
                    write!(f, "({})", List(row))?;
                }
                Ok(())
            }
            SetExpr::Table(table) => write!(f, "TABLE {table}"),
            SetExpr::Query(query) => write!(f, "({query})"),
            SetExpr::SetOperation { op, all, left, right } => {
                operand(f, left, op.power())?;
                f.write_str(match op {
                    SetOperator::Union => " UNION ",
                    SetOperator::Intersect => " INTERSECT ",
                    SetOperator::Except => " EXCEPT ",
                })?;
                flag(f, *all, "ALL ")?;
                operand(f, right, op.power() + 1)
            }
        }
    }
}

impl Display for Select {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("SELECT")?;
        match &self.distinct {
            Some(Distinct::All) => f.write_str(" DISTINCT")?,
            Some(Distinct::On(exprs)) => write!(f, " DISTINCT ON ({})", List(exprs))?,
            None => {}
        }
        list_clause(f, " ", &self.items)?;
        if let Some(into) = &self.into {
            write!(f, " INTO {}TABLE {}", into.persistence, into.name)?;
        }
        list_clause(f, " FROM ", &self.from)?;
        clause(f, " WHERE ", &self.filter)?;
        if let Some(GroupBy { distinct, items }) = &self.group_by {
            f.write_str(" GROUP BY ")?;
            flag(f, *distinct, "DISTINCT ")?;
            List(items).fmt(f)?;
        }
        clause(f, " HAVING ", &self.having)?;
        list_clause(f, " WINDOW ", &self.windows)
    }
}

impl Display for SelectItem {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        self.expr.fmt(f)?;
        clause(f, " AS ", &self.alias)
    }
}

impl Display for GroupByItem {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            GroupByItem::Expr(expr) => expr.fmt(f),
            GroupByItem::Empty => f.write_str("()"),
            GroupByItem::Rollup(exprs) => write!(f, "ROLLUP ({})", List(exprs)),
            GroupByItem::Cube(exprs) => write!(f, "CUBE ({})", List(exprs)),
            GroupByItem::GroupingSets(sets) => write!(f, "GROUPING SETS ({})", List(sets)),
        }
    }
}

impl Display for OrderBy {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        self.expr.fmt(f)?;
        clause(f, " ", &self.direction)?;
        clause(f, " ", &self.nulls)
    }
}

impl Display for SortDirection {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            SortDirection::Asc => f.write_str("ASC"),
            SortDirection::Desc => f.write_str("DESC"),
            SortDirection::Using(op) => write!(f, "USING {op}"),
        }
    }
}

impl Display for NullsOrder {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            NullsOrder::First => "NULLS FIRST",
            NullsOrder::Last => "NULLS LAST",
        })
    }
}

impl Display for Locking {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self.strength {
            LockStrength::Update => "FOR UPDATE",
            LockStrength::NoKeyUpdate => "FOR NO KEY UPDATE",
            LockStrength::Share => "FOR SHARE",
            LockStrength::KeyShare => "FOR KEY SHARE",
        })?;
        list_clause(f, " OF ", &self.of)?;
        f.write_str(match self.wait {
            LockWait::Block => "",
            LockWait::NoWait => " NOWAIT",
            LockWait::SkipLocked => " SKIP LOCKED",
        })
    }
}

// ------------------------------------------------------------------------ WITH

impl Display for With {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("WITH ")?;
        flag(f, self.recursive, "RECURSIVE ")?;
        List(&self.ctes).fmt(f)
    }
}

impl Display for Cte {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        self.name.fmt(f)?;
        paren_clause(f, " ", &self.columns)?;
        f.write_str(match self.materialized {
            Some(true) => " AS MATERIALIZED ",
            Some(false) => " AS NOT MATERIALIZED ",
            None => " AS ",
        })?;
        write!(f, "({})", self.statement)?;
        if let Some(CteSearch { breadth_first, columns, sequence_column }) = &self.search {
            let order = if *breadth_first { "BREADTH" } else { "DEPTH" };
            write!(f, " SEARCH {order} FIRST BY {} SET {sequence_column}", List(columns))?;
        }
        if let Some(CteCycle { columns, mark_column, mark_values, path_column }) = &self.cycle {
            write!(f, " CYCLE {} SET {mark_column}", List(columns))?;
            if let Some((value, default)) = mark_values {
                write!(f, " TO {} DEFAULT {}", Constant(value), Constant(default))?;
            }
            write!(f, " USING {path_column}")?;
        }
        Ok(())
    }
}

/// Where only constants are allowed, `'x'::t` has to be written as `t 'x'`.
struct Constant<'a>(&'a Expr);

impl Display for Constant<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match &self.0.kind {
            ExprKind::Cast { expr, data_type } => write!(f, "{data_type} {expr}"),
            _ => self.0.fmt(f),
        }
    }
}

// --------------------------------------------------------------------- windows

impl Display for NamedWindow {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{} AS {}", self.name, self.spec)
    }
}

impl Display for WindowSpec {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let mut parts = Vec::new();
        if let Some(base) = &self.base {
            // Quotes keep a window named `rows` from being read as a clause.
            let mut name = base.to_string();
            if Keyword::lookup(&name).is_some() {
                name = format!("\"{name}\"");
            }
            parts.push(name);
        }
        if !self.partition_by.is_empty() {
            parts.push(format!("PARTITION BY {}", List(&self.partition_by)));
        }
        if !self.order_by.is_empty() {
            parts.push(format!("ORDER BY {}", List(&self.order_by)));
        }
        if let Some(frame) = &self.frame {
            parts.push(frame.to_string());
        }
        write!(f, "({})", parts.join(" "))
    }
}

impl Display for WindowFrame {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self.unit {
            FrameUnit::Rows => "ROWS ",
            FrameUnit::Range => "RANGE ",
            FrameUnit::Groups => "GROUPS ",
        })?;
        match &self.end {
            Some(end) => write!(f, "BETWEEN {} AND {end}", self.start)?,
            None => self.start.fmt(f)?,
        }
        f.write_str(match self.exclude {
            Some(FrameExclusion::CurrentRow) => " EXCLUDE CURRENT ROW",
            Some(FrameExclusion::Group) => " EXCLUDE GROUP",
            Some(FrameExclusion::Ties) => " EXCLUDE TIES",
            Some(FrameExclusion::NoOthers) => " EXCLUDE NO OTHERS",
            None => "",
        })
    }
}

impl Display for FrameBound {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            FrameBound::UnboundedPreceding => f.write_str("UNBOUNDED PRECEDING"),
            FrameBound::Preceding(offset) => write!(f, "{offset} PRECEDING"),
            FrameBound::CurrentRow => f.write_str("CURRENT ROW"),
            FrameBound::Following(offset) => write!(f, "{offset} FOLLOWING"),
            FrameBound::UnboundedFollowing => f.write_str("UNBOUNDED FOLLOWING"),
        }
    }
}

// ------------------------------------------------------------------------ FROM

impl Display for RelationRef {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        flag(f, self.only, "ONLY ")?;
        self.name.fmt(f)
    }
}

impl Display for TableAlias {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        self.name.fmt(f)?;
        paren_clause(f, " ", &self.columns)
    }
}

impl Display for TableRef {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            TableRef::Table { relation, alias, sample } => {
                relation.fmt(f)?;
                clause(f, " AS ", alias)?;
                clause(f, " TABLESAMPLE ", sample)
            }
            TableRef::Subquery { lateral, query, alias } => {
                flag(f, *lateral, "LATERAL ")?;
                write!(f, "({query})")?;
                clause(f, " AS ", alias)
            }
            TableRef::Function(function) => function.fmt(f),
            TableRef::Join(join) => match &join.alias {
                Some(alias) => write!(f, "({join}) AS {alias}"),
                None => join.fmt(f),
            },
        }
    }
}

/// Does not include the alias, which needs parentheses.
impl Display for Join {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        self.left.fmt(f)?;
        flag(f, self.condition == JoinCondition::Natural, " NATURAL")?;
        f.write_str(match self.kind {
            JoinKind::Inner => " JOIN ",
            JoinKind::Left => " LEFT JOIN ",
            JoinKind::Right => " RIGHT JOIN ",
            JoinKind::Full => " FULL JOIN ",
            JoinKind::Cross => " CROSS JOIN ",
        })?;
        match &self.right {
            TableRef::Join(right) if right.alias.is_none() => write!(f, "({right})")?,
            right => right.fmt(f)?,
        }
        match &self.condition {
            JoinCondition::None | JoinCondition::Natural => Ok(()),
            JoinCondition::On(condition) => write!(f, " ON {condition}"),
            JoinCondition::Using { columns, alias } => {
                write!(f, " USING ({})", List(columns))?;
                clause(f, " AS ", alias)
            }
        }
    }
}

impl Display for TableSample {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.method, List(&self.args))?;
        match &self.repeatable {
            Some(seed) => write!(f, " REPEATABLE ({seed})"),
            None => Ok(()),
        }
    }
}

impl Display for TableFunction {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        flag(f, self.lateral, "LATERAL ")?;
        let renames_columns = self.alias.as_ref().is_some_and(|alias| !alias.columns.is_empty());
        match &self.functions[..] {
            // `f() AS t (a int)`, unless the parentheses are needed for something else.
            [TableFunctionItem { call, columns }]
                if columns.is_empty() || !(self.with_ordinality || renames_columns) =>
            {
                call.fmt(f)?;
                flag(f, self.with_ordinality, " WITH ORDINALITY")?;
                clause(f, " AS ", &self.alias)?;
                let prefix = if self.alias.is_some() { " " } else { " AS " };
                paren_clause(f, prefix, columns)
            }
            functions => {
                write!(f, "ROWS FROM ({})", List(functions))?;
                flag(f, self.with_ordinality, " WITH ORDINALITY")?;
                clause(f, " AS ", &self.alias)
            }
        }
    }
}

impl Display for TableFunctionItem {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        self.call.fmt(f)?;
        paren_clause(f, " AS ", &self.columns)
    }
}

impl Display for TableFunctionCall {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            TableFunctionCall::Call(call) => call.fmt(f),
            // Only the function-like spelling is allowed in FROM.
            TableFunctionCall::Expr(Expr { kind: ExprKind::Cast { expr, data_type }, .. }) => {
                write!(f, "CAST({expr} AS {data_type})")
            }
            TableFunctionCall::Expr(expr) => expr.fmt(f),
        }
    }
}

impl Display for TableFunctionColumn {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.name, self.data_type)?;
        clause(f, " COLLATE ", &self.collation)
    }
}
