//! `INSERT`, `UPDATE`, `DELETE`, `MERGE` and `TRUNCATE`.

use super::*;

impl Display for Insert {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        if let Some(with) = &self.with {
            write!(f, "{with} ")?;
        }
        write!(f, "INSERT INTO {}", self.table)?;
        clause(f, " AS ", &self.alias)?;
        paren_clause(f, " ", &self.columns)?;
        clause(f, " ", &self.overriding)?;
        match &self.source {
            InsertSource::DefaultValues => f.write_str(" DEFAULT VALUES")?,
            InsertSource::Query(query) => write!(f, " {query}")?,
        }
        clause(f, " ", &self.on_conflict)?;
        clause(f, " ", &self.returning)
    }
}

impl Display for Overriding {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Overriding::SystemValue => "OVERRIDING SYSTEM VALUE",
            Overriding::UserValue => "OVERRIDING USER VALUE",
        })
    }
}

impl Display for OnConflict {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("ON CONFLICT")?;
        match &self.target {
            Some(ConflictTarget::Columns { elements, filter }) => {
                write!(f, " ({})", List(elements))?;
                clause(f, " WHERE ", filter)?;
            }
            Some(ConflictTarget::Constraint(name)) => write!(f, " ON CONSTRAINT {name}")?,
            None => {}
        }
        match &self.action {
            ConflictAction::DoNothing => f.write_str(" DO NOTHING"),
            ConflictAction::DoUpdate { assignments, filter } => {
                write!(f, " DO UPDATE SET {}", List(assignments))?;
                clause(f, " WHERE ", filter)
            }
        }
    }
}

impl Display for AssignmentTarget {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        self.column.fmt(f)?;
        separated(f, &self.path, "")
    }
}

impl Display for Assignment {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Assignment::Single { target, value } => write!(f, "{target} = {value}"),
            Assignment::Multiple { targets, value } => write!(f, "({}) = {value}", List(targets)),
        }
    }
}

impl Display for Returning {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("RETURNING ")?;
        match (&self.old_alias, &self.new_alias) {
            (Some(old), Some(new)) => write!(f, "WITH (OLD AS {old}, NEW AS {new}) ")?,
            (Some(old), None) => write!(f, "WITH (OLD AS {old}) ")?,
            (None, Some(new)) => write!(f, "WITH (NEW AS {new}) ")?,
            (None, None) => {}
        }
        List(&self.items).fmt(f)
    }
}

impl Display for Update {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        if let Some(with) = &self.with {
            write!(f, "{with} ")?;
        }
        write!(f, "UPDATE {}", self.table)?;
        clause(f, " AS ", &self.alias)?;
        write!(f, " SET {}", List(&self.assignments))?;
        list_clause(f, " FROM ", &self.from)?;
        clause(f, " WHERE ", &self.filter)?;
        clause(f, " ", &self.returning)
    }
}

impl Display for Delete {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        if let Some(with) = &self.with {
            write!(f, "{with} ")?;
        }
        write!(f, "DELETE FROM {}", self.table)?;
        clause(f, " AS ", &self.alias)?;
        list_clause(f, " USING ", &self.using)?;
        clause(f, " WHERE ", &self.filter)?;
        clause(f, " ", &self.returning)
    }
}

impl Display for Merge {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        if let Some(with) = &self.with {
            write!(f, "{with} ")?;
        }
        write!(f, "MERGE INTO {}", self.table)?;
        clause(f, " AS ", &self.alias)?;
        write!(f, " USING {} ON {} ", self.source, self.on)?;
        separated(f, &self.clauses, " ")?;
        clause(f, " ", &self.returning)
    }
}

impl Display for MergeClause {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self.matched {
            MergeMatch::Matched => "WHEN MATCHED",
            MergeMatch::NotMatchedBySource => "WHEN NOT MATCHED BY SOURCE",
            // `BY TARGET` is the default, and older versions do not know it.
            MergeMatch::NotMatchedByTarget => "WHEN NOT MATCHED",
        })?;
        clause(f, " AND ", &self.condition)?;
        write!(f, " THEN {}", self.action)
    }
}

impl Display for MergeAction {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            MergeAction::DoNothing => f.write_str("DO NOTHING"),
            MergeAction::Delete => f.write_str("DELETE"),
            MergeAction::Update(assignments) => write!(f, "UPDATE SET {}", List(assignments)),
            MergeAction::Insert { columns, overriding, values } => {
                f.write_str("INSERT")?;
                paren_clause(f, " ", columns)?;
                clause(f, " ", overriding)?;
                match values {
                    Some(values) => write!(f, " VALUES ({})", List(values)),
                    None => f.write_str(" DEFAULT VALUES"),
                }
            }
        }
    }
}

impl Display for Truncate {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "TRUNCATE TABLE {}", List(&self.tables))?;
        flag(f, self.restart_identity, " RESTART IDENTITY")?;
        flag(f, self.cascade, " CASCADE")
    }
}
