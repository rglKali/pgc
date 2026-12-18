//! Checks a PL/pgSQL body against the schema, as PostgreSQL would when the
//! function runs: every expression and query is analysed with the
//! function's variables in scope. `new` and `old` have the columns of each
//! table whose triggers call the function.

use super::{Block, DeclarationKind, LoopKind, Name, Sql, Statement, StatementKind, parse};
use crate::ast::{CreateFunction, FunctionReturns, ParamMode, Span};
use crate::error::ErrorKind;
use crate::query::{Column, Type, Variable, Variables, analyze_with};
use crate::schema::{Catalog, QualifiedName};

/// A problem in a body; `span` is relative to the body.
#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    pub message: String,
    pub span: Span,
    pub severity: Severity,
}

/// How sure it is that a finding is a mistake.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// It may fail: a table that does not exist may be one the function
    /// makes, such as a temporary table.
    May,
    /// It fails every time it runs: a column or field that the table does
    /// not have, a name that is both a column and a variable.
    Fails,
    /// PostgreSQL rejects the function when it creates it with its body
    /// checked: bad syntax, an unknown variable, a RAISE with the wrong
    /// number of values.
    Rejected,
}

/// Checks the body of `function`, a PL/pgSQL function, given as `body`.
/// The catalog is the schema it runs with.
pub fn check(catalog: &Catalog, function: &CreateFunction, body: &str) -> Vec<Finding> {
    let block = match parse(body) {
        Ok(block) => block,
        Err(error) => {
            return vec![Finding { message: error.message, span: error.span, severity: Severity::Rejected }];
        }
    };
    let trigger = matches!(&function.returns, Some(FunctionReturns::Type(t)) if t.name.name() == "trigger");
    // A trigger function is checked with the rows of each table whose
    // triggers call it, or with rows of unknown fields if none do.
    let tables = if trigger { trigger_tables(catalog, function) } else { vec![] };
    let runs: Vec<Option<TriggerTable>> =
        if tables.is_empty() { vec![None] } else { tables.into_iter().map(Some).collect() };
    let mut found: Vec<Finding> = Vec::new();
    for table in runs {
        let name = table.as_ref().map(|t| t.name.clone());
        let mut scope = function_scope(catalog, function, trigger, table.as_ref().map(|t| t.columns.clone()));
        scope.variables.conflict = block.conflict;
        if let Some(table) = table {
            scope.variables.tables =
                table.transition.iter().map(|n| (n.clone(), table.columns.clone())).collect();
        }
        let mut checker = Checker { catalog, body, scope, found: vec![] };
        checker.block(&block);
        for mut finding in checker.found {
            if let Some(name) = &name
                && let Some(record @ ("new" | "old")) =
                    finding.message.strip_prefix("record ").and_then(|m| m.split(' ').next())
            {
                let rest = &finding.message["record ".len() + record.len()..];
                finding.message = format!("record {record} (a row of {name}){rest}");
            }
            if !found.contains(&finding) {
                found.push(finding);
            }
        }
    }
    found.sort_by_key(|f| f.span.start);
    found
}

/// A table or view whose triggers call a function.
struct TriggerTable {
    name: QualifiedName,
    columns: Vec<Column>,
    /// The names its triggers give their transition tables.
    transition: Vec<String>,
}

/// The tables and views whose triggers call `function`.
fn trigger_tables(catalog: &Catalog, function: &CreateFunction) -> Vec<TriggerTable> {
    let name = function.name.name();
    let schema = match &function.name.0[..] {
        [schema, _] => Some(schema.name.as_str()),
        _ => None,
    };
    let calls = |called: &crate::ast::ObjectName| {
        called.name() == name
            && match (&called.0[..], schema) {
                ([called_schema, _], Some(schema)) => called_schema.name == schema,
                _ => true,
            }
    };
    let mut tables = Vec::new();
    for (schema_name, schema) in &catalog.schemas {
        let relations = schema
            .tables
            .iter()
            .map(|(name, table)| (name, &table.triggers))
            .chain(schema.views.iter().map(|(name, view)| (name, &view.triggers)));
        for (relation, triggers) in relations {
            let calling: Vec<_> = triggers.values().filter(|t| calls(&t.definition.function)).collect();
            if calling.is_empty() {
                continue;
            }
            let name = QualifiedName::new(schema_name.clone(), relation.clone());
            let transition = calling
                .iter()
                .flat_map(|t| [&t.definition.old_table, &t.definition.new_table])
                .flatten()
                .map(|i| i.name.clone())
                .collect();
            tables.push(TriggerTable { columns: relation_columns(catalog, &name), name, transition });
        }
    }
    tables
}

fn relation_columns(catalog: &Catalog, name: &QualifiedName) -> Vec<Column> {
    crate::query::relation_columns(catalog, name).unwrap_or_default()
}

/// The variables a function starts with: its arguments, `found`, and in
/// triggers `new`, `old` and the `tg_` ones.
fn function_scope(
    catalog: &Catalog,
    function: &CreateFunction,
    trigger: bool,
    row: Option<Vec<Column>>,
) -> Scope {
    let mut scope = Scope::default();
    for param in &function.params {
        let ty = crate::query::resolve_type(catalog, &param.data_type);
        if !matches!(param.mode, Some(ParamMode::Out)) {
            scope.variables.params.push(ty.clone());
        }
        if let Some(name) = &param.name {
            scope.add(&name.name, ty, None);
        }
    }
    if let Some(FunctionReturns::Table(columns)) = &function.returns {
        for (name, data_type) in columns {
            scope.add(&name.name, crate::query::resolve_type(catalog, data_type), None);
        }
    }
    scope.add("found", Type::builtin("bool"), None);
    if trigger {
        let record = Type::Other("record".into());
        scope.add("new", record.clone(), row.clone());
        scope.add("old", record, row);
        for (name, ty) in [
            ("tg_name", "name"),
            ("tg_when", "text"),
            ("tg_level", "text"),
            ("tg_op", "text"),
            ("tg_relid", "oid"),
            ("tg_relname", "name"),
            ("tg_table_name", "name"),
            ("tg_table_schema", "name"),
            ("tg_nargs", "int4"),
        ] {
            scope.add(name, Type::builtin(ty), None);
        }
        scope.add("tg_argv", Type::Array(Box::new(Type::builtin("text"))), None);
    }
    scope
}

#[derive(Default, Clone)]
struct Scope {
    variables: Variables,
}

impl Scope {
    fn add(&mut self, name: &str, ty: Type, fields: Option<Vec<Column>>) {
        self.variables.names.push(Variable { name: name.into(), ty, fields });
    }

    fn get(&self, name: &str) -> Option<&Variable> {
        self.variables.names.iter().rev().find(|v| v.name == name)
    }
}

struct Checker<'a> {
    catalog: &'a Catalog,
    body: &'a str,
    scope: Scope,
    found: Vec<Finding>,
}

impl Checker<'_> {
    fn report(&mut self, message: impl Into<String>, span: Span) {
        self.found.push(Finding { message: message.into(), span, severity: Severity::May });
    }

    fn fails(&mut self, message: impl Into<String>, span: Span) {
        self.found.push(Finding { message: message.into(), span, severity: Severity::Fails });
    }

    fn reject(&mut self, message: impl Into<String>, span: Span) {
        self.found.push(Finding { message: message.into(), span, severity: Severity::Rejected });
    }

    /// Runs `f` in a scope of its own: declarations in it end with it.
    fn nested(&mut self, f: impl FnOnce(&mut Self)) {
        let saved = self.scope.variables.names.len();
        f(self);
        self.scope.variables.names.truncate(saved);
    }

    fn block(&mut self, block: &Block) {
        self.nested(|this| {
            for declaration in &block.declarations {
                match &declaration.kind {
                    DeclarationKind::Variable { data_type, default } => {
                        if let Some(default) = default {
                            this.expression(*default);
                        }
                        let (ty, fields) = this.declared_type(*data_type);
                        this.scope.add(&declaration.name, ty, fields);
                    }
                    DeclarationKind::Alias(target) => {
                        let found = this.scope.get(&target.parts[0]).cloned();
                        match found {
                            Some(found) => this.scope.add(&declaration.name, found.ty, found.fields),
                            None if target.parts[0].starts_with('$') => {
                                let n: usize = target.parts[0][1..].parse().unwrap_or(0);
                                let ty = this.scope.variables.params.get(n.wrapping_sub(1)).cloned();
                                this.scope.add(&declaration.name, ty.unwrap_or(Type::Unknown), None);
                            }
                            None => this.unknown_variable(target),
                        }
                    }
                    DeclarationKind::Cursor => {
                        this.scope.add(&declaration.name, Type::builtin("refcursor"), None);
                    }
                }
            }
            this.statements(&block.body);
            for handler in &block.handlers {
                this.nested(|this| {
                    this.scope.add("sqlstate", Type::builtin("text"), None);
                    this.scope.add("sqlerrm", Type::builtin("text"), None);
                    this.statements(&handler.body);
                });
            }
        });
    }

    /// The type of a declaration, and the fields of a record or row type.
    fn declared_type(&mut self, span: Span) -> (Type, Option<Vec<Column>>) {
        let text = &self.body[span.start..span.end];
        let lower = text.to_lowercase();
        let unknown = (Type::Unknown, None);
        if let Some(name) = lower.strip_suffix("%rowtype").map(str::trim) {
            return match self.relation(name) {
                Some(columns) => (Type::Other("record".into()), Some(columns)),
                None => unknown,
            };
        }
        if let Some(name) = lower.strip_suffix("%type").map(str::trim) {
            let parts: Vec<&str> = name.split('.').map(str::trim).collect();
            if let [variable] = parts[..]
                && let Some(found) = self.scope.get(variable)
            {
                return (found.ty.clone(), found.fields.clone());
            }
            if let Some((column, relation)) = parts.split_last()
                && let Some(columns) = self.relation(&relation.join("."))
                && let Some(found) = columns.iter().find(|c| c.name == *column)
            {
                return (found.ty.clone(), None);
            }
            return unknown;
        }
        if lower == "record" {
            return (Type::Other("record".into()), None);
        }
        let Ok(data_type) = crate::parser::parse_one_type(text) else { return unknown };
        // A table's name is the type of its rows.
        if data_type.array_dims.is_empty()
            && let Some(columns) = self.relation(&data_type.name.to_string())
        {
            return (Type::Other("record".into()), Some(columns));
        }
        (crate::query::resolve_type(self.catalog, &data_type), None)
    }

    /// The columns of a table or view, by its name as written.
    fn relation(&self, name: &str) -> Option<Vec<Column>> {
        let parts: Vec<&str> = name.split('.').collect();
        let qualified = match parts[..] {
            [schema, name] => QualifiedName::new(schema, name),
            // As queries have it.
            [name] => QualifiedName::new("public", name),
            _ => return None,
        };
        crate::query::relation_columns(self.catalog, &qualified)
    }

    fn statements(&mut self, statements: &[Statement]) {
        for statement in statements {
            self.statement(statement);
        }
    }

    fn statement(&mut self, statement: &Statement) {
        match &statement.kind {
            StatementKind::Block(block) => self.block(block),
            StatementKind::Assign { target, value } => {
                self.target(target);
                self.expression(*value);
            }
            StatementKind::If { branches, otherwise } => {
                for (condition, body) in branches {
                    self.expression(*condition);
                    self.statements(body);
                }
                if let Some(otherwise) = otherwise {
                    self.statements(otherwise);
                }
            }
            StatementKind::Case { subject, branches, otherwise } => {
                if let Some(subject) = subject {
                    self.expression(*subject);
                }
                for (values, body) in branches {
                    // `when a, b` is a list; check it as one.
                    self.sql("select ", *values);
                    self.statements(body);
                }
                if let Some(otherwise) = otherwise {
                    self.statements(otherwise);
                }
            }
            StatementKind::Loop { kind, body } => self.nested(|this| {
                this.loop_kind(kind);
                this.statements(body);
            }),
            StatementKind::Exit { when } => {
                if let Some(when) = when {
                    self.expression(*when);
                }
            }
            StatementKind::Return(value) => {
                if let Some(value) = value {
                    self.expression(*value);
                }
            }
            StatementKind::ReturnQuery(query) => {
                self.sql("", *query);
            }
            StatementKind::Raise { format, args, options } => {
                if let Some((format, span)) = format {
                    let wanted = placeholders(format);
                    if wanted != args.len() {
                        let many = if wanted > args.len() { "few" } else { "many" };
                        let given = match args.len() {
                            1 => "1 value follows it".to_string(),
                            n => format!("{n} values follow it"),
                        };
                        self.reject(
                            format!("too {many} values for RAISE: its message has {wanted} %, and {given}"),
                            *span,
                        );
                    }
                }
                for value in args.iter().chain(options) {
                    self.expression(*value);
                }
            }
            StatementKind::Assert { condition, message } => {
                self.expression(*condition);
                if let Some(message) = message {
                    self.expression(*message);
                }
            }
            StatementKind::Perform(query) => {
                self.sql("select ", *query);
            }
            StatementKind::Execute { query, into, using } => {
                self.expression(*query);
                for value in using {
                    self.expression(*value);
                }
                for target in into {
                    self.target(target);
                }
            }
            StatementKind::Sql { text, into, blank } => {
                let mut sql = self.body[text.start..text.end].to_string();
                if let Some(blank) = blank {
                    let (from, to) = (blank.start - text.start, blank.end - text.start);
                    sql.replace_range(from..to, &" ".repeat(to - from));
                }
                let columns = self.sql_text(&sql, text.start, true);
                for target in into {
                    self.target(target);
                }
                // `select ... into record`: the record has the columns.
                if let ([target], Some(columns)) = (&into[..], columns) {
                    self.fill_record(target, columns);
                }
            }
            StatementKind::GetDiagnostics { targets } => {
                for target in targets {
                    self.target(target);
                }
            }
            StatementKind::Other => {}
        }
    }

    fn loop_kind(&mut self, kind: &LoopKind) {
        match kind {
            LoopKind::Plain => {}
            LoopKind::While(condition) => self.expression(*condition),
            LoopKind::Range { var, low, high, by } => {
                for bound in [Some(low), Some(high), by.as_ref()].into_iter().flatten() {
                    self.expression(*bound);
                }
                self.scope.add(var, Type::builtin("int4"), None);
            }
            LoopKind::Query { targets, query } => {
                let columns = self.sql("", *query);
                for target in targets {
                    self.target(target);
                }
                if let ([target], Some(columns)) = (&targets[..], columns) {
                    self.fill_record(target, columns);
                }
            }
            LoopKind::Execute { targets, query, using } => {
                self.expression(*query);
                for value in using {
                    self.expression(*value);
                }
                for target in targets {
                    self.target(target);
                }
            }
            LoopKind::Cursor { var } => self.scope.add(var, Type::Other("record".into()), None),
            LoopKind::Foreach { targets, array } => {
                self.expression(*array);
                for target in targets {
                    self.target(target);
                }
            }
        }
    }

    /// A record that a query fills gets the query's columns as fields.
    fn fill_record(&mut self, target: &Name, columns: Vec<Column>) {
        let [name] = &target.parts[..] else { return };
        if let Some(found) = self.scope.get(name)
            && found.ty == Type::Other("record".into())
            && found.fields.is_none()
        {
            self.scope.add(name, Type::Other("record".into()), Some(columns));
        }
    }

    /// Where a value goes: a variable, or a field of a record.
    fn target(&mut self, target: &Name) {
        let Some(variable) = self.scope.get(&target.parts[0]).cloned() else {
            // `label.variable`
            if target.parts.len() == 2 && self.scope.get(&target.parts[1]).is_some() {
                return;
            }
            return self.unknown_variable(target);
        };
        if let [record, field] = &target.parts[..]
            && let Some(fields) = &variable.fields
            && !fields.iter().any(|c| c.name == *field)
        {
            let hint = crate::suggest::hint(field, fields.iter().map(|c| c.name.as_str()));
            self.fails(format!("record {record} has no field {field}{hint}"), target.span);
        }
    }

    fn unknown_variable(&mut self, target: &Name) {
        let names: Vec<&str> = self.scope.variables.names.iter().map(|v| v.name.as_str()).collect();
        let hint = crate::suggest::hint(&target.parts[0], names);
        self.reject(format!("{} is not a known variable{hint}", target.parts[0]), target.span);
    }

    /// An expression: PL/pgSQL runs it as `select expression`.
    fn expression(&mut self, span: Sql) {
        self.sql("select ", span);
    }

    /// Analyses the SQL at `span`, after `prefix`; its columns, if it could.
    fn sql(&mut self, prefix: &str, span: Sql) -> Option<Vec<Column>> {
        let text = format!("{prefix}{}", &self.body[span.start..span.end]);
        // Offsets in `text` are those of the body, less the prefix.
        let at = span.start as isize - prefix.len() as isize;
        self.sql_at(&text, at, prefix.is_empty())
    }

    fn sql_text(&mut self, text: &str, start: usize, statement: bool) -> Option<Vec<Column>> {
        self.sql_at(text, start as isize, statement)
    }

    fn sql_at(&mut self, text: &str, at: isize, statement: bool) -> Option<Vec<Column>> {
        let shift = |offset: usize| (offset as isize + at).max(0) as usize;
        let parsed = match crate::parser::parse_one_statement(text) {
            Ok(parsed) => parsed,
            Err(error) => {
                // What pgc's parser does not handle is not a mistake.
                // A statement whose first word is no SQL is a mistake too,
                // such as `retrun 1`.
                let first_word = statement && error.offset == text.len() - text.trim_start().len();
                if error.kind == ErrorKind::Syntax && (!statement || is_dml(text) || first_word) {
                    let mut span = Span { start: shift(error.offset), end: shift(error.offset) };
                    let mut message = error.message;
                    // The SQL ends where PL/pgSQL took over: name what
                    // follows it in the body, such as `then`.
                    if let Some(expected) = message.strip_suffix(", found end of input") {
                        let rest = &self.body[span.start.min(self.body.len())..];
                        let skipped = rest.len() - rest.trim_start().len();
                        let next: String =
                            rest.trim_start().chars().take_while(|c| !c.is_whitespace()).take(40).collect();
                        if !next.is_empty() {
                            span =
                                Span { start: span.start + skipped, end: span.start + skipped + next.len() };
                            message = format!("{expected}, found `{next}`");
                        }
                    }
                    // Mark the word it is at, not just where it starts.
                    if span.start == span.end {
                        let word = self.body[span.start.min(self.body.len())..]
                            .chars()
                            .take_while(|c| c.is_alphanumeric() || *c == '_')
                            .map(char::len_utf8)
                            .sum::<usize>();
                        span.end += word;
                    }
                    self.reject(message, span);
                }
                return None;
            }
        };
        if !is_dml(text) {
            return None;
        }
        let (result, name_errors) = analyze_with(self.catalog, &parsed, &self.scope.variables);
        // Columns of a query with wrong names would only echo them, as the
        // fields of a record it fills.
        let clean = name_errors.is_empty();
        for error in name_errors {
            let span = Span { start: shift(error.span.start), end: shift(error.span.end) };
            self.fails(error.message, span);
        }
        match result {
            Ok(analysis) => clean.then_some(analysis.columns),
            Err(error) if error.is_inference_gap() => None,
            Err(error) => {
                let span = Span { start: shift(error.span.start), end: shift(error.span.end) };
                self.report(error.message, span);
                None
            }
        }
    }
}

/// Whether a statement is one the query analyser knows.
fn is_dml(text: &str) -> bool {
    let first = text.trim_start().split(|c: char| !c.is_ascii_alphabetic()).next().unwrap_or("");
    matches!(
        &first.to_lowercase()[..],
        "select" | "with" | "insert" | "update" | "delete" | "values" | "table"
    ) || text.trim_start().starts_with('(')
}

/// The number of `%` in a RAISE message, without `%%`.
fn placeholders(format: &str) -> usize {
    let mut count = 0;
    let mut chars = format.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '%' {
            if chars.peek() == Some(&'%') {
                chars.next();
            } else {
                count += 1;
            }
        }
    }
    count
}
