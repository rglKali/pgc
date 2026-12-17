//! Walks the expressions and queries of a statement.

use super::*;

/// Called for each node, outermost first. The default does nothing.
pub trait Visitor {
    fn expr(&mut self, _expr: &Expr) {}
    fn query(&mut self, _query: &Query) {}
    fn select(&mut self, _select: &Select) {}
    fn table_ref(&mut self, _table: &TableRef) {}
}

/// Visits what queries and data changes contain, and the expressions in
/// tables, indexes and policies.
pub fn walk_statement(v: &mut impl Visitor, statement: &Statement) {
    match &statement.kind {
        StatementKind::Query(query) => walk_query(v, query),
        StatementKind::Insert(insert) => {
            walk_with(v, &insert.with);
            if let InsertSource::Query(query) = &insert.source {
                walk_query(v, query);
            }
            if let Some(on_conflict) = &insert.on_conflict {
                if let Some(ConflictTarget::Columns { elements, filter }) = &on_conflict.target {
                    elements.iter().for_each(|e| walk_expr(v, &e.expr));
                    walk_opt(v, filter);
                }
                if let ConflictAction::DoUpdate { assignments, filter } = &on_conflict.action {
                    walk_assignments(v, assignments);
                    walk_opt(v, filter);
                }
            }
            walk_returning(v, &insert.returning);
        }
        StatementKind::Update(update) => {
            walk_with(v, &update.with);
            walk_assignments(v, &update.assignments);
            update.from.iter().for_each(|t| walk_table_ref(v, t));
            walk_opt(v, &update.filter);
            walk_returning(v, &update.returning);
        }
        StatementKind::Delete(delete) => {
            walk_with(v, &delete.with);
            delete.using.iter().for_each(|t| walk_table_ref(v, t));
            walk_opt(v, &delete.filter);
            walk_returning(v, &delete.returning);
        }
        StatementKind::Merge(merge) => {
            walk_with(v, &merge.with);
            walk_table_ref(v, &merge.source);
            walk_expr(v, &merge.on);
            for clause in &merge.clauses {
                walk_opt(v, &clause.condition);
                match &clause.action {
                    MergeAction::Update(assignments) => walk_assignments(v, assignments),
                    MergeAction::Insert { values: Some(values), .. } => {
                        values.iter().for_each(|e| walk_expr(v, e))
                    }
                    _ => {}
                }
            }
            walk_returning(v, &merge.returning);
        }
        StatementKind::CreateView(view) => walk_query(v, &view.query),
        StatementKind::CreateMaterializedView(view) => walk_query(v, &view.query),
        StatementKind::CreateTableAs(table) => walk_query(v, &table.query),
        StatementKind::CreateTable(table) => {
            for element in &table.elements {
                match element {
                    TableElement::Column(column) => walk_column(v, column),
                    TableElement::Constraint(constraint) => walk_table_constraint(v, &constraint.kind),
                    TableElement::Like { .. } => {}
                }
            }
        }
        StatementKind::AlterTable(alter) => {
            for action in &alter.actions {
                match action {
                    AlterTableAction::AddColumn { column, .. } => walk_column(v, column),
                    AlterTableAction::AddConstraint(constraint) => walk_table_constraint(v, &constraint.kind),
                    _ => {}
                }
            }
        }
        StatementKind::CreateIndex(index) => {
            index.elements.iter().for_each(|e| walk_expr(v, &e.expr));
            walk_opt(v, &index.filter);
        }
        StatementKind::CreatePolicy(policy) => {
            walk_opt(v, &policy.using);
            walk_opt(v, &policy.with_check);
        }
        _ => {}
    }
}

fn walk_column(v: &mut impl Visitor, column: &ColumnDef) {
    for constraint in &column.constraints {
        match &constraint.kind {
            ColumnConstraintKind::Default(e) | ColumnConstraintKind::Check(e) => walk_expr(v, e),
            ColumnConstraintKind::Generated { expr, .. } => walk_expr(v, expr),
            _ => {}
        }
    }
}

fn walk_table_constraint(v: &mut impl Visitor, kind: &TableConstraintKind) {
    if let TableConstraintKind::Check(e) = kind {
        walk_expr(v, e);
    }
}

fn walk_opt(v: &mut impl Visitor, expr: &Option<Expr>) {
    if let Some(expr) = expr {
        walk_expr(v, expr);
    }
}

fn walk_with(v: &mut impl Visitor, with: &Option<With>) {
    if let Some(with) = with {
        for cte in &with.ctes {
            walk_statement(v, &cte.statement);
        }
    }
}

fn walk_returning(v: &mut impl Visitor, returning: &Option<Returning>) {
    if let Some(returning) = returning {
        returning.items.iter().for_each(|item| walk_expr(v, &item.expr));
    }
}

fn walk_assignments(v: &mut impl Visitor, assignments: &[Assignment]) {
    for assignment in assignments {
        match assignment {
            Assignment::Single { value, .. } | Assignment::Multiple { value, .. } => walk_expr(v, value),
        }
    }
}

pub fn walk_query(v: &mut impl Visitor, query: &Query) {
    v.query(query);
    walk_with(v, &query.with);
    walk_set_expr(v, &query.body);
    walk_order_by(v, &query.order_by);
    if let Some(limit) = &query.limit {
        walk_expr(v, &limit.count);
    }
    walk_opt(v, &query.offset);
}

fn walk_order_by(v: &mut impl Visitor, order_by: &[OrderBy]) {
    order_by.iter().for_each(|o| walk_expr(v, &o.expr));
}

pub fn walk_set_expr(v: &mut impl Visitor, body: &SetExpr) {
    match body {
        SetExpr::Select(select) => {
            v.select(select);
            if let Some(Distinct::On(exprs)) = &select.distinct {
                exprs.iter().for_each(|e| walk_expr(v, e));
            }
            select.items.iter().for_each(|item| walk_expr(v, &item.expr));
            select.from.iter().for_each(|t| walk_table_ref(v, t));
            walk_opt(v, &select.filter);
            if let Some(group_by) = &select.group_by {
                group_by.items.iter().for_each(|item| walk_group_by(v, item));
            }
            walk_opt(v, &select.having);
            for window in &select.windows {
                walk_window(v, &window.spec);
            }
        }
        SetExpr::Values(rows) => rows.iter().flatten().for_each(|e| walk_expr(v, e)),
        SetExpr::Table(_) => {}
        SetExpr::Query(query) => walk_query(v, query),
        SetExpr::SetOperation { left, right, .. } => {
            walk_set_expr(v, left);
            walk_set_expr(v, right);
        }
    }
}

fn walk_group_by(v: &mut impl Visitor, item: &GroupByItem) {
    match item {
        GroupByItem::Expr(e) => walk_expr(v, e),
        GroupByItem::Empty => {}
        GroupByItem::Rollup(exprs) | GroupByItem::Cube(exprs) => exprs.iter().for_each(|e| walk_expr(v, e)),
        GroupByItem::GroupingSets(items) => items.iter().for_each(|i| walk_group_by(v, i)),
    }
}

fn walk_window(v: &mut impl Visitor, spec: &WindowSpec) {
    spec.partition_by.iter().for_each(|e| walk_expr(v, e));
    walk_order_by(v, &spec.order_by);
}

pub fn walk_table_ref(v: &mut impl Visitor, table: &TableRef) {
    v.table_ref(table);
    match table {
        TableRef::Table { .. } => {}
        TableRef::Subquery { query, .. } => walk_query(v, query),
        TableRef::Function(function) => {
            for item in &function.functions {
                match &item.call {
                    TableFunctionCall::Call(call) => walk_call(v, call),
                    TableFunctionCall::Expr(e) => walk_expr(v, e),
                }
            }
        }
        TableRef::Join(join) => {
            walk_table_ref(v, &join.left);
            walk_table_ref(v, &join.right);
            if let JoinCondition::On(e) = &join.condition {
                walk_expr(v, e);
            }
        }
    }
}

fn walk_call(v: &mut impl Visitor, call: &FunctionCall) {
    call.args.iter().for_each(|arg| walk_expr(v, &arg.value));
    walk_order_by(v, &call.order_by);
    walk_order_by(v, &call.within_group);
    walk_opt(v, &call.filter);
    if let Some(Over::Spec(spec)) = &call.over {
        walk_window(v, spec);
    }
}

pub fn walk_expr(v: &mut impl Visitor, expr: &Expr) {
    v.expr(expr);
    let each = |exprs: &[Expr], v: &mut _| exprs.iter().for_each(|e| walk_expr(v, e));
    match &expr.kind {
        ExprKind::Literal(_)
        | ExprKind::Param(_)
        | ExprKind::Column(_)
        | ExprKind::Wildcard(_)
        | ExprKind::Default
        | ExprKind::SqlValue { .. } => {}
        ExprKind::Indirection { base, path } => {
            walk_expr(v, base);
            for step in path {
                match step {
                    Indirection::Subscript(e) => walk_expr(v, e),
                    Indirection::Slice { lower, upper } => {
                        lower.iter().chain(upper).for_each(|e| walk_expr(v, e));
                    }
                    Indirection::Field(_) | Indirection::Wildcard => {}
                }
            }
        }
        ExprKind::Not(e) | ExprKind::Unary { expr: e, .. } | ExprKind::Is { expr: e, .. } => walk_expr(v, e),
        ExprKind::Cast { expr: e, .. } | ExprKind::Collate { expr: e, .. } => walk_expr(v, e),
        ExprKind::And(a, b)
        | ExprKind::Or(a, b)
        | ExprKind::Binary { left: a, right: b, .. }
        | ExprKind::IsDistinctFrom { left: a, right: b, .. }
        | ExprKind::NullIf(a, b) => {
            walk_expr(v, a);
            walk_expr(v, b);
        }
        ExprKind::Quantified { left, right, .. } => {
            walk_expr(v, left);
            match right {
                QuantifiedOperand::Subquery(query) => walk_query(v, query),
                QuantifiedOperand::Array(e) => walk_expr(v, e),
            }
        }
        ExprKind::Between { expr, low, high, .. } => {
            walk_expr(v, expr);
            walk_expr(v, low);
            walk_expr(v, high);
        }
        ExprKind::InList { expr, list, .. } => {
            walk_expr(v, expr);
            each(list, v);
        }
        ExprKind::InSubquery { expr, query, .. } => {
            walk_expr(v, expr);
            walk_query(v, query);
        }
        ExprKind::Like { expr, pattern, escape, .. } => {
            walk_expr(v, expr);
            walk_expr(v, pattern);
            if let Some(escape) = escape {
                walk_expr(v, escape);
            }
        }
        ExprKind::AtTimeZone { expr, zone } => {
            walk_expr(v, expr);
            if let Some(zone) = zone {
                walk_expr(v, zone);
            }
        }
        ExprKind::Case { operand, branches, otherwise } => {
            if let Some(operand) = operand {
                walk_expr(v, operand);
            }
            for branch in branches {
                walk_expr(v, &branch.when);
                walk_expr(v, &branch.then);
            }
            if let Some(otherwise) = otherwise {
                walk_expr(v, otherwise);
            }
        }
        ExprKind::Function(call) => walk_call(v, call),
        ExprKind::Coalesce(items)
        | ExprKind::Greatest(items)
        | ExprKind::Least(items)
        | ExprKind::Grouping(items)
        | ExprKind::Array(items)
        | ExprKind::Row { items, .. } => each(items, v),
        ExprKind::ArraySubquery(query) | ExprKind::Subquery(query) | ExprKind::Exists(query) => {
            walk_query(v, query)
        }
    }
}
