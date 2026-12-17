//! Walking and rewriting expressions.

use crate::ast::{Expr, ExprKind, FunctionArg, Indirection, Over, QuantifiedOperand};

/// Calls `visit` on every expression in `expr`, outermost first. Does not go
/// into subqueries.
pub(super) fn walk(expr: &Expr, visit: &mut impl FnMut(&Expr)) {
    visit(expr);
    for child in children(expr) {
        walk(child, visit);
    }
}

/// Like `walk`, with mutable access.
pub(super) fn walk_mut(expr: &mut Expr, visit: &mut impl FnMut(&mut Expr)) {
    visit(expr);
    for child in children_mut(expr) {
        walk_mut(child, visit);
    }
}

/// The column names referenced by `expr`, without duplicates, in order.
pub(super) fn columns(expr: &Expr) -> Vec<String> {
    let mut columns = Vec::new();
    walk(expr, &mut |expr| {
        if let ExprKind::Column(name) = &expr.kind {
            let name = name.name().to_string();
            if !columns.contains(&name) {
                columns.push(name);
            }
        }
    });
    columns
}

/// Renames unqualified references to a column, and references qualified
/// with one of `qualifiers`, such as `new` and `old` in triggers.
pub(super) fn rename_column(expr: &mut Expr, from: &str, to: &str, qualifiers: &[&str]) {
    walk_mut(expr, &mut |expr| {
        if let ExprKind::Column(name) = &mut expr.kind {
            let matches = match &name.0[..] {
                [column] => *column == from,
                [qualifier, column] => qualifiers.iter().any(|q| *qualifier == *q) && *column == from,
                _ => false,
            };
            if matches {
                name.0.last_mut().expect("names are not empty").name = to.into();
            }
        }
    });
}

/// The name PostgreSQL gives the result of an expression, as its
/// `FigureColname` does, with how sure it is: 2 for a name from the
/// expression itself, 1 for a fallback such as a type name.
pub(super) fn figure_colname(expr: &Expr) -> Option<(String, u8)> {
    let name = |text: &str, strength| Some((text.to_string(), strength));
    match &expr.kind {
        ExprKind::Column(name) if !name.0.is_empty() => Some((name.name().to_string(), 2)),
        ExprKind::Indirection { base, path } => {
            let field = path.iter().rev().find_map(|step| match step {
                Indirection::Field(field) => Some(field.name.clone()),
                _ => None,
            });
            match field {
                Some(field) => Some((field, 2)),
                None => figure_colname(base),
            }
        }
        ExprKind::Function(call) => Some((call.name.name().to_string(), 2)),
        ExprKind::Cast { expr, data_type } => match figure_colname(expr) {
            Some((found, 2)) => Some((found, 2)),
            _ => Some((data_type.name.name().to_string(), 1)),
        },
        ExprKind::Collate { expr, .. } => figure_colname(expr),
        ExprKind::AtTimeZone { .. } => name("timezone", 2),
        ExprKind::Case { .. } => name("case", 1),
        ExprKind::Array(_) | ExprKind::ArraySubquery(_) => name("array", 2),
        ExprKind::Row { explicit: true, .. } => name("row", 2),
        ExprKind::Coalesce(_) => name("coalesce", 2),
        ExprKind::Greatest(_) => name("greatest", 2),
        ExprKind::Least(_) => name("least", 2),
        ExprKind::NullIf(..) => name("nullif", 2),
        ExprKind::Grouping(_) => name("grouping", 2),
        ExprKind::Exists(_) => name("exists", 2),
        ExprKind::SqlValue { function, .. } => {
            let text = crate::ast::Expr {
                kind: ExprKind::SqlValue { function: *function, precision: None },
                span: expr.span,
            }
            .to_string()
            .to_lowercase();
            Some((text, 2))
        }
        _ => None,
    }
}

/// Defines a function that lists the direct subexpressions, by reference or
/// by mutable reference.
macro_rules! children {
    ($name:ident, $as_deref:ident $(, $mut:ident)?) => {
        fn $name(expr: &$($mut)? Expr) -> Vec<&$($mut)? Expr> {
            let mut out: Vec<&$($mut)? Expr> = Vec::new();
            match &$($mut)? expr.kind {
                ExprKind::Literal(_)
                | ExprKind::Param(_)
                | ExprKind::Column(_)
                | ExprKind::Wildcard(_)
                | ExprKind::Default
                | ExprKind::SqlValue { .. }
                | ExprKind::Subquery(_)
                | ExprKind::Exists(_)
                | ExprKind::ArraySubquery(_) => {}
                ExprKind::Indirection { base, path } => {
                    out.push(base);
                    for step in path {
                        match step {
                            Indirection::Subscript(index) => out.push(index),
                            Indirection::Slice { lower, upper } => {
                                out.extend(lower);
                                out.extend(upper);
                            }
                            Indirection::Field(_) | Indirection::Wildcard => {}
                        }
                    }
                }
                ExprKind::Not(expr) | ExprKind::Unary { expr, .. } => out.push(expr),
                ExprKind::And(left, right)
                | ExprKind::Or(left, right)
                | ExprKind::NullIf(left, right)
                | ExprKind::Binary { left, right, .. }
                | ExprKind::IsDistinctFrom { left, right, .. } => {
                    out.push(left);
                    out.push(right);
                }
                ExprKind::Quantified { left, right, .. } => {
                    out.push(left);
                    if let QuantifiedOperand::Array(array) = right {
                        out.push(array);
                    }
                }
                ExprKind::Is { expr, .. }
                | ExprKind::Cast { expr, .. }
                | ExprKind::Collate { expr, .. }
                | ExprKind::InSubquery { expr, .. } => out.push(expr),
                ExprKind::Between { expr, low, high, .. } => {
                    out.push(expr);
                    out.push(low);
                    out.push(high);
                }
                ExprKind::InList { expr, list, .. } => {
                    out.push(expr);
                    out.extend(list);
                }
                ExprKind::Like { expr, pattern, escape, .. } => {
                    out.push(expr);
                    out.push(pattern);
                    out.extend(escape.$as_deref());
                }
                ExprKind::AtTimeZone { expr, zone } => {
                    out.push(expr);
                    out.extend(zone.$as_deref());
                }
                ExprKind::Case { operand, branches, otherwise } => {
                    out.extend(operand.$as_deref());
                    for branch in branches {
                        out.push(&$($mut)? branch.when);
                        out.push(&$($mut)? branch.then);
                    }
                    out.extend(otherwise.$as_deref());
                }
                ExprKind::Function(call) => {
                    for FunctionArg { value, .. } in &$($mut)? call.args {
                        out.push(value);
                    }
                    for order in &$($mut)? call.order_by {
                        out.push(&$($mut)? order.expr);
                    }
                    for order in &$($mut)? call.within_group {
                        out.push(&$($mut)? order.expr);
                    }
                    out.extend(&$($mut)? call.filter);
                    if let Some(Over::Spec(spec)) = &$($mut)? call.over {
                        out.extend(&$($mut)? spec.partition_by);
                        for order in &$($mut)? spec.order_by {
                            out.push(&$($mut)? order.expr);
                        }
                    }
                }
                ExprKind::Coalesce(items)
                | ExprKind::Greatest(items)
                | ExprKind::Least(items)
                | ExprKind::Grouping(items)
                | ExprKind::Array(items)
                | ExprKind::Row { items, .. } => out.extend(items),
            }
            out
        }
    };
}

children!(children, as_deref);
children!(children_mut, as_deref_mut, mut);
