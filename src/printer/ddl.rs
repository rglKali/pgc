//! Schema definitions and changes.

use super::expr::Restricted;
use super::*;

// ---------------------------------------------------------------- shared bits

/// Includes a trailing space, unless it is empty.
impl Display for Persistence {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Persistence::Permanent => "",
            Persistence::Temporary => "TEMPORARY ",
            Persistence::Unlogged => "UNLOGGED ",
        })
    }
}

impl Display for Parameter {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        self.name.fmt(f)?;
        clause(f, " = ", &self.value)
    }
}

impl Display for ParameterValue {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            ParameterValue::Literal(literal) => literal.fmt(f),
            // Keywords such as `true` are values of their own here.
            ParameterValue::Word(word) if Keyword::lookup(word).is_some() => f.write_str(word),
            ParameterValue::Word(word) => write_ident(f, word, &[]),
            ParameterValue::Type(data_type) => data_type.fmt(f),
            ParameterValue::Operator(op) => op.fmt(f),
        }
    }
}

impl Display for Role {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Role::Name(name) => name.fmt(f),
            Role::Public => f.write_str("PUBLIC"),
            Role::CurrentUser => f.write_str("CURRENT_USER"),
            Role::CurrentRole => f.write_str("CURRENT_ROLE"),
            Role::SessionUser => f.write_str("SESSION_USER"),
        }
    }
}

const IF_NOT_EXISTS: &str = "IF NOT EXISTS ";
const IF_EXISTS: &str = "IF EXISTS ";

// --------------------------------------------------------------------- tables

/// A parenthesized list with one item per line.
fn block<T: Display>(f: &mut Formatter<'_>, items: &[T]) -> fmt::Result {
    if items.is_empty() {
        return f.write_str("()");
    }
    f.write_str("(\n    ")?;
    separated(f, items, ",\n    ")?;
    f.write_str("\n)")
}

impl Display for CreateTable {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "CREATE {}TABLE ", self.persistence)?;
        flag(f, self.if_not_exists, IF_NOT_EXISTS)?;
        self.name.fmt(f)?;
        clause(f, " OF ", &self.of_type)?;
        clause(f, " PARTITION OF ", &self.partition_of.as_ref().map(|p| &p.parent))?;
        let typed = self.of_type.is_some() || self.partition_of.is_some();
        if !typed || !self.elements.is_empty() {
            f.write_str(" ")?;
            block(f, &self.elements)?;
        }
        clause(f, " ", &self.partition_of.as_ref().map(|p| &p.bound))?;
        paren_clause(f, " INHERITS ", &self.inherits)?;
        if let Some(PartitionBy { strategy, keys }) = &self.partition_by {
            let strategy = match strategy {
                PartitionStrategy::Range => "RANGE",
                PartitionStrategy::List => "LIST",
                PartitionStrategy::Hash => "HASH",
            };
            write!(f, " PARTITION BY {strategy} ({})", List(keys))?;
        }
        self.options.fmt(f)
    }
}

/// Includes a leading space, unless it is empty.
impl Display for TableOptions {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        clause(f, " USING ", &self.access_method)?;
        paren_clause(f, " WITH ", &self.parameters)?;
        f.write_str(match self.on_commit {
            Some(OnCommit::PreserveRows) => " ON COMMIT PRESERVE ROWS",
            Some(OnCommit::DeleteRows) => " ON COMMIT DELETE ROWS",
            Some(OnCommit::Drop) => " ON COMMIT DROP",
            None => "",
        })?;
        clause(f, " TABLESPACE ", &self.tablespace)
    }
}

impl Display for TableElement {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            TableElement::Column(column) => column.fmt(f),
            TableElement::Constraint(constraint) => constraint.fmt(f),
            TableElement::Like { table, options } => {
                write!(f, "LIKE {table}")?;
                options.iter().try_for_each(|option| write!(f, " {option}"))
            }
        }
    }
}

impl Display for LikeOption {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(if self.including { "INCLUDING " } else { "EXCLUDING " })?;
        f.write_str(match self.property {
            LikeProperty::Comments => "COMMENTS",
            LikeProperty::Compression => "COMPRESSION",
            LikeProperty::Constraints => "CONSTRAINTS",
            LikeProperty::Defaults => "DEFAULTS",
            LikeProperty::Generated => "GENERATED",
            LikeProperty::Identity => "IDENTITY",
            LikeProperty::Indexes => "INDEXES",
            LikeProperty::Statistics => "STATISTICS",
            LikeProperty::Storage => "STORAGE",
            LikeProperty::All => "ALL",
        })
    }
}

impl Display for ColumnDef {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        self.name.fmt(f)?;
        clause(f, " ", &self.data_type)?;
        clause(f, " STORAGE ", &self.storage)?;
        clause(f, " COMPRESSION ", &self.compression)?;
        clause(f, " COLLATE ", &self.collation)?;
        self.constraints.iter().try_for_each(|constraint| write!(f, " {constraint}"))
    }
}

impl Display for ColumnConstraint {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        if let Some(name) = &self.name {
            write!(f, "CONSTRAINT {name} ")?;
        }
        match &self.kind {
            ColumnConstraintKind::NotNull => f.write_str("NOT NULL")?,
            ColumnConstraintKind::Null => f.write_str("NULL")?,
            ColumnConstraintKind::Default(expr) => write!(f, "DEFAULT {}", Restricted(expr))?,
            ColumnConstraintKind::Check(expr) => write!(f, "CHECK ({expr})")?,
            ColumnConstraintKind::Unique { nulls_not_distinct, index } => {
                f.write_str("UNIQUE")?;
                flag(f, *nulls_not_distinct, " NULLS NOT DISTINCT")?;
                index.fmt_constraint(f)?;
            }
            ColumnConstraintKind::PrimaryKey { index } => {
                f.write_str("PRIMARY KEY")?;
                index.fmt_constraint(f)?;
            }
            ColumnConstraintKind::References(target) => target.fmt(f)?,
            ColumnConstraintKind::Generated { expr, storage } => {
                write!(f, "GENERATED ALWAYS AS ({expr})")?;
                f.write_str(match storage {
                    GeneratedStorage::Stored => " STORED",
                    GeneratedStorage::Virtual => " VIRTUAL",
                })?;
            }
            ColumnConstraintKind::Identity { always, options } => {
                write!(f, "GENERATED {} AS IDENTITY", generated_when(*always))?;
                fmt_identity_options(f, options)?;
            }
        }
        self.attributes.fmt(f)
    }
}

fn generated_when(always: bool) -> &'static str {
    if always { "ALWAYS" } else { "BY DEFAULT" }
}

fn fmt_identity_options(f: &mut Formatter<'_>, options: &[SequenceOption]) -> fmt::Result {
    if options.is_empty() {
        return Ok(());
    }
    f.write_str(" (")?;
    separated(f, options, " ")?;
    f.write_str(")")
}

/// Includes a leading space, unless it is empty.
impl Display for ConstraintAttributes {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        flag(f, self.no_inherit, " NO INHERIT")?;
        f.write_str(match self.deferrable {
            Some(true) => " DEFERRABLE",
            Some(false) => " NOT DEFERRABLE",
            None => "",
        })?;
        f.write_str(match self.initially_deferred {
            Some(true) => " INITIALLY DEFERRED",
            Some(false) => " INITIALLY IMMEDIATE",
            None => "",
        })?;
        f.write_str(match self.enforced {
            Some(true) => " ENFORCED",
            Some(false) => " NOT ENFORCED",
            None => "",
        })?;
        flag(f, self.not_valid, " NOT VALID")
    }
}

impl Display for TableConstraint {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        if let Some(name) = &self.name {
            write!(f, "CONSTRAINT {name} ")?;
        }
        match &self.kind {
            TableConstraintKind::Check(expr) => write!(f, "CHECK ({expr})")?,
            TableConstraintKind::NotNull(column) => write!(f, "NOT NULL {column}")?,
            TableConstraintKind::Unique { nulls_not_distinct, key, index } => {
                f.write_str("UNIQUE")?;
                flag(f, *nulls_not_distinct, " NULLS NOT DISTINCT")?;
                write!(f, " {key}")?;
                index.fmt_constraint(f)?;
            }
            TableConstraintKind::PrimaryKey { key, index } => {
                write!(f, "PRIMARY KEY {key}")?;
                index.fmt_constraint(f)?;
            }
            TableConstraintKind::ForeignKey { columns, period, target } => {
                f.write_str("FOREIGN KEY ")?;
                fmt_key_columns(f, columns, *period)?;
                write!(f, " {target}")?;
            }
            TableConstraintKind::Exclude { method, elements, index, filter } => {
                f.write_str("EXCLUDE")?;
                clause(f, " USING ", method)?;
                write!(f, " ({})", List(elements))?;
                index.fmt_constraint(f)?;
                if let Some(filter) = filter {
                    write!(f, " WHERE ({filter})")?;
                }
            }
        }
        self.attributes.fmt(f)
    }
}

/// `(a, b)`, or `(a, PERIOD b)`
fn fmt_key_columns(f: &mut Formatter<'_>, columns: &[Ident], period: bool) -> fmt::Result {
    match columns {
        [columns @ .., last] if period => write!(f, "({}, PERIOD {last})", List(columns)),
        _ => write!(f, "({})", List(columns)),
    }
}

impl Display for ConstraintKey {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            ConstraintKey::Columns { columns, without_overlaps } => {
                write!(f, "({}", List(columns))?;
                flag(f, *without_overlaps, " WITHOUT OVERLAPS")?;
                f.write_str(")")
            }
            ConstraintKey::ExistingIndex(name) => write!(f, "USING INDEX {name}"),
        }
    }
}

impl Display for ExcludeElement {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{} WITH {}", self.element, self.operator)
    }
}

impl Display for ForeignKeyTarget {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "REFERENCES {}", self.table)?;
        if !self.columns.is_empty() {
            f.write_str(" ")?;
            fmt_key_columns(f, &self.columns, self.period)?;
        }
        f.write_str(match self.match_type {
            Some(MatchType::Full) => " MATCH FULL",
            Some(MatchType::Partial) => " MATCH PARTIAL",
            Some(MatchType::Simple) => " MATCH SIMPLE",
            None => "",
        })?;
        clause(f, " ON DELETE ", &self.on_delete)?;
        clause(f, " ON UPDATE ", &self.on_update)
    }
}

impl Display for ReferentialAction {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            ReferentialAction::NoAction => f.write_str("NO ACTION"),
            ReferentialAction::Restrict => f.write_str("RESTRICT"),
            ReferentialAction::Cascade => f.write_str("CASCADE"),
            ReferentialAction::SetNull(columns) => {
                f.write_str("SET NULL")?;
                paren_clause(f, " ", columns)
            }
            ReferentialAction::SetDefault(columns) => {
                f.write_str("SET DEFAULT")?;
                paren_clause(f, " ", columns)
            }
        }
    }
}

/// Expressions in an index or partition key need parentheses, unless they are
/// a column or a plain function call.
struct KeyExpr<'a>(&'a Expr);

impl Display for KeyExpr<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match &self.0.kind {
            ExprKind::Column(name) if name.0.len() == 1 => name.fmt(f),
            ExprKind::Function(call)
                if call.over.is_none() && call.filter.is_none() && call.within_group.is_empty() =>
            {
                call.fmt(f)
            }
            _ => write!(f, "({})", self.0),
        }
    }
}

impl Display for PartitionKey {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        KeyExpr(&self.expr).fmt(f)?;
        clause(f, " COLLATE ", &self.collation)?;
        clause(f, " ", &self.opclass)
    }
}

impl Display for PartitionBound {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            PartitionBound::Default => f.write_str("DEFAULT"),
            PartitionBound::In(values) => write!(f, "FOR VALUES IN ({})", List(values)),
            PartitionBound::Range { from, to } => {
                write!(f, "FOR VALUES FROM ({}) TO ({})", List(from), List(to))
            }
            PartitionBound::Hash { modulus, remainder } => {
                write!(f, "FOR VALUES WITH (MODULUS {modulus}, REMAINDER {remainder})")
            }
        }
    }
}

impl Display for CreateTableAs {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "CREATE {}TABLE ", self.persistence)?;
        flag(f, self.if_not_exists, IF_NOT_EXISTS)?;
        self.name.fmt(f)?;
        paren_clause(f, " ", &self.columns)?;
        write!(f, "{} AS {}", self.options, self.query)?;
        flag(f, !self.with_data, " WITH NO DATA")
    }
}

// -------------------------------------------------------------------- indexes

impl Display for CreateIndex {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("CREATE ")?;
        flag(f, self.unique, "UNIQUE ")?;
        f.write_str("INDEX ")?;
        flag(f, self.concurrently, "CONCURRENTLY ")?;
        flag(f, self.if_not_exists, IF_NOT_EXISTS)?;
        if let Some(name) = &self.name {
            write!(f, "{name} ")?;
        }
        f.write_str("ON ")?;
        flag(f, self.only, "ONLY ")?;
        self.table.fmt(f)?;
        clause(f, " USING ", &self.method)?;
        write!(f, " ({})", List(&self.elements))?;
        paren_clause(f, " INCLUDE ", &self.options.include)?;
        flag(f, self.nulls_not_distinct, " NULLS NOT DISTINCT")?;
        paren_clause(f, " WITH ", &self.options.parameters)?;
        clause(f, " TABLESPACE ", &self.options.tablespace)?;
        clause(f, " WHERE ", &self.filter)
    }
}

impl Display for IndexElement {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        KeyExpr(&self.expr).fmt(f)?;
        clause(f, " COLLATE ", &self.collation)?;
        clause(f, " ", &self.opclass)?;
        paren_clause(f, " ", &self.opclass_parameters)?;
        clause(f, " ", &self.direction)?;
        clause(f, " ", &self.nulls)
    }
}

impl IndexOptions {
    /// The spelling used by constraints, which differs from `CREATE INDEX`.
    fn fmt_constraint(&self, f: &mut Formatter<'_>) -> fmt::Result {
        paren_clause(f, " INCLUDE ", &self.include)?;
        paren_clause(f, " WITH ", &self.parameters)?;
        clause(f, " USING INDEX TABLESPACE ", &self.tablespace)
    }
}

// ---------------------------------------------------------------------- views

impl Display for CreateView {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("CREATE ")?;
        flag(f, self.or_replace, "OR REPLACE ")?;
        self.persistence.fmt(f)?;
        flag(f, self.recursive, "RECURSIVE ")?;
        write!(f, "VIEW {}", self.name)?;
        paren_clause(f, " ", &self.columns)?;
        paren_clause(f, " WITH ", &self.parameters)?;
        write!(f, " AS {}", self.query)?;
        f.write_str(match self.check_option {
            Some(CheckOption::Local) => " WITH LOCAL CHECK OPTION",
            Some(CheckOption::Cascaded) => " WITH CASCADED CHECK OPTION",
            None => "",
        })
    }
}

impl Display for CreateMaterializedView {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("CREATE MATERIALIZED VIEW ")?;
        flag(f, self.if_not_exists, IF_NOT_EXISTS)?;
        self.name.fmt(f)?;
        paren_clause(f, " ", &self.columns)?;
        write!(f, "{} AS {}", self.options, self.query)?;
        flag(f, !self.with_data, " WITH NO DATA")
    }
}

// ---------------------------------------- schemas, sequences, types, domains

impl Display for CreateSchema {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("CREATE SCHEMA")?;
        flag(f, self.if_not_exists, " IF NOT EXISTS")?;
        clause(f, " ", &self.name)?;
        clause(f, " AUTHORIZATION ", &self.owner)?;
        self.elements.iter().try_for_each(|element| write!(f, "\n{element}"))
    }
}

impl Display for CreateSequence {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "CREATE {}SEQUENCE ", self.persistence)?;
        flag(f, self.if_not_exists, IF_NOT_EXISTS)?;
        self.name.fmt(f)?;
        self.options.iter().try_for_each(|option| write!(f, " {option}"))
    }
}

impl Display for SequenceOption {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            SequenceOption::As(data_type) => write!(f, "AS {data_type}"),
            SequenceOption::Increment(by) => write!(f, "INCREMENT BY {by}"),
            SequenceOption::MinValue(Some(value)) => write!(f, "MINVALUE {value}"),
            SequenceOption::MinValue(None) => f.write_str("NO MINVALUE"),
            SequenceOption::MaxValue(Some(value)) => write!(f, "MAXVALUE {value}"),
            SequenceOption::MaxValue(None) => f.write_str("NO MAXVALUE"),
            SequenceOption::Start(value) => write!(f, "START WITH {value}"),
            SequenceOption::Restart(Some(value)) => write!(f, "RESTART WITH {value}"),
            SequenceOption::Restart(None) => f.write_str("RESTART"),
            SequenceOption::Cache(size) => write!(f, "CACHE {size}"),
            SequenceOption::Cycle(true) => f.write_str("CYCLE"),
            SequenceOption::Cycle(false) => f.write_str("NO CYCLE"),
            SequenceOption::OwnedBy(Some(column)) => write!(f, "OWNED BY {column}"),
            SequenceOption::OwnedBy(None) => f.write_str("OWNED BY NONE"),
            SequenceOption::SequenceName(name) => write!(f, "SEQUENCE NAME {name}"),
            SequenceOption::Logged(true) => f.write_str("LOGGED"),
            SequenceOption::Logged(false) => f.write_str("UNLOGGED"),
        }
    }
}

impl Display for CreateType {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "CREATE TYPE {}", self.name)?;
        match &self.definition {
            TypeDefinition::Enum(labels) => {
                let labels: Vec<_> = labels.iter().map(|label| Quoted(label)).collect();
                write!(f, " AS ENUM ({})", List(&labels))
            }
            TypeDefinition::Composite(attributes) => {
                f.write_str(" AS ")?;
                block(f, attributes)
            }
            TypeDefinition::Range(parameters) => write!(f, " AS RANGE ({})", List(parameters)),
            TypeDefinition::Base(parameters) => write!(f, " ({})", List(parameters)),
            TypeDefinition::Shell => Ok(()),
        }
    }
}

impl Display for CompositeAttribute {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.name, self.data_type)?;
        clause(f, " COLLATE ", &self.collation)
    }
}

impl Display for CreateDomain {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "CREATE DOMAIN {} AS {}", self.name, self.data_type)?;
        clause(f, " COLLATE ", &self.collation)?;
        self.constraints.iter().try_for_each(|constraint| write!(f, " {constraint}"))
    }
}

impl Display for CreateExtension {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("CREATE EXTENSION ")?;
        flag(f, self.if_not_exists, IF_NOT_EXISTS)?;
        self.name.fmt(f)?;
        clause(f, " SCHEMA ", &self.schema)?;
        clause(f, " VERSION ", &self.version.as_deref().map(Quoted))?;
        flag(f, self.cascade, " CASCADE")
    }
}

// ----------------------------------------------------------------- functions

impl Display for CreateFunction {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("CREATE ")?;
        flag(f, self.or_replace, "OR REPLACE ")?;
        f.write_str(if self.procedure { "PROCEDURE " } else { "FUNCTION " })?;
        write!(f, "{}({})", FunctionName(&self.name), List(&self.params))?;
        match &self.returns {
            Some(FunctionReturns::Type(data_type)) => write!(f, " RETURNS {data_type}")?,
            Some(FunctionReturns::Table(columns)) => {
                let columns: Vec<_> = columns.iter().map(|(name, ty)| format!("{name} {ty}")).collect();
                write!(f, " RETURNS TABLE ({})", List(&columns))?;
            }
            None => {}
        }
        clause(f, " LANGUAGE ", &self.language)?;
        for data_type in self.transforms.iter().take(1) {
            write!(f, " TRANSFORM FOR TYPE {data_type}")?;
        }
        for data_type in self.transforms.iter().skip(1) {
            write!(f, ", FOR TYPE {data_type}")?;
        }
        flag(f, self.window, " WINDOW")?;
        f.write_str(match self.volatility {
            Some(Volatility::Immutable) => " IMMUTABLE",
            Some(Volatility::Stable) => " STABLE",
            Some(Volatility::Volatile) => " VOLATILE",
            None => "",
        })?;
        f.write_str(match self.leakproof {
            Some(true) => " LEAKPROOF",
            Some(false) => " NOT LEAKPROOF",
            None => "",
        })?;
        f.write_str(match self.strict {
            Some(true) => " STRICT",
            Some(false) => " CALLED ON NULL INPUT",
            None => "",
        })?;
        f.write_str(match self.security_definer {
            Some(true) => " SECURITY DEFINER",
            Some(false) => " SECURITY INVOKER",
            None => "",
        })?;
        clause(f, " PARALLEL ", &self.parallel)?;
        clause(f, " COST ", &self.cost)?;
        clause(f, " ROWS ", &self.rows)?;
        clause(f, " SUPPORT ", &self.support)?;
        for setting in &self.settings {
            match setting {
                FunctionSetting::Set(set) => write!(f, " SET {set}")?,
                FunctionSetting::FromCurrent(name) => write!(f, " SET {name} FROM CURRENT")?,
            }
        }
        clause(f, " ", &self.body)
    }
}

impl Display for FunctionParam {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self.mode {
            Some(ParamMode::In) => "IN ",
            Some(ParamMode::Out) => "OUT ",
            Some(ParamMode::InOut) => "INOUT ",
            Some(ParamMode::Variadic) => "VARIADIC ",
            None => "",
        })?;
        if let Some(name) = &self.name {
            write!(f, "{name} ")?;
        }
        self.data_type.fmt(f)?;
        clause(f, " DEFAULT ", &self.default)
    }
}

impl Display for FunctionBody {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            FunctionBody::Source { definition, link_symbol: Some(symbol) } => {
                write!(f, "AS {}, {}", Quoted(definition), Quoted(symbol))
            }
            FunctionBody::Source { definition, link_symbol: None } => {
                write!(f, "AS {}", DollarQuoted(definition))
            }
            FunctionBody::Return(expr) => write!(f, "RETURN {expr}"),
            FunctionBody::Atomic(statements) => {
                f.write_str("BEGIN ATOMIC\n")?;
                for statement in statements {
                    match statement {
                        AtomicStatement::Return(expr) => writeln!(f, "    RETURN {expr};")?,
                        AtomicStatement::Statement(statement) => writeln!(f, "    {statement};")?,
                    }
                }
                f.write_str("END")
            }
        }
    }
}

// ------------------------------------------------------ triggers and policies

impl Display for CreateTrigger {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("CREATE ")?;
        flag(f, self.or_replace, "OR REPLACE ")?;
        flag(f, self.constraint, "CONSTRAINT ")?;
        write!(f, "TRIGGER {}", self.name)?;
        f.write_str(match self.timing {
            TriggerTiming::Before => " BEFORE ",
            TriggerTiming::After => " AFTER ",
            TriggerTiming::InsteadOf => " INSTEAD OF ",
        })?;
        separated(f, &self.events, " OR ")?;
        write!(f, " ON {}", self.table)?;
        clause(f, " FROM ", &self.from)?;
        self.attributes.fmt(f)?;
        flag(f, self.old_table.is_some() || self.new_table.is_some(), " REFERENCING")?;
        clause(f, " OLD TABLE AS ", &self.old_table)?;
        clause(f, " NEW TABLE AS ", &self.new_table)?;
        f.write_str(if self.for_each_row { " FOR EACH ROW" } else { " FOR EACH STATEMENT" })?;
        if let Some(when) = &self.when {
            write!(f, " WHEN ({when})")?;
        }
        let args: Vec<_> = self.args.iter().map(|arg| Quoted(arg)).collect();
        write!(f, " EXECUTE FUNCTION {}({})", FunctionName(&self.function), List(&args))
    }
}

impl Display for TriggerEvent {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            TriggerEvent::Insert => f.write_str("INSERT"),
            TriggerEvent::Delete => f.write_str("DELETE"),
            TriggerEvent::Truncate => f.write_str("TRUNCATE"),
            TriggerEvent::Update(columns) => {
                f.write_str("UPDATE")?;
                list_clause(f, " OF ", columns)
            }
        }
    }
}

impl Display for CreatePolicy {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "CREATE POLICY {} ON {}", self.name, self.table)?;
        flag(f, !self.permissive, " AS RESTRICTIVE")?;
        f.write_str(match self.command {
            PolicyCommand::All => "",
            PolicyCommand::Select => " FOR SELECT",
            PolicyCommand::Insert => " FOR INSERT",
            PolicyCommand::Update => " FOR UPDATE",
            PolicyCommand::Delete => " FOR DELETE",
        })?;
        fmt_policy_clauses(f, &self.roles, &self.using, &self.with_check)
    }
}

impl Display for AlterPolicy {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "ALTER POLICY {} ON {}", self.name, self.table)?;
        fmt_policy_clauses(f, &self.roles, &self.using, &self.with_check)
    }
}

fn fmt_policy_clauses(
    f: &mut Formatter<'_>,
    roles: &[Role],
    using: &Option<Expr>,
    with_check: &Option<Expr>,
) -> fmt::Result {
    list_clause(f, " TO ", roles)?;
    if let Some(using) = using {
        write!(f, " USING ({using})")?;
    }
    if let Some(with_check) = with_check {
        write!(f, " WITH CHECK ({with_check})")?;
    }
    Ok(())
}

// ---------------------------------------------------------------------- alter

impl Display for AlterTable {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "ALTER {} ", self.kind)?;
        flag(f, self.if_exists, IF_EXISTS)?;
        flag(f, self.only, "ONLY ")?;
        write!(f, "{} {}", self.name, List(&self.actions))
    }
}

impl Display for AlterTableAction {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            AlterTableAction::AddColumn { if_not_exists, column } => {
                f.write_str("ADD COLUMN ")?;
                flag(f, *if_not_exists, IF_NOT_EXISTS)?;
                column.fmt(f)
            }
            AlterTableAction::DropColumn { if_exists, name, cascade } => {
                fmt_drop(f, "COLUMN", *if_exists, name, *cascade)
            }
            AlterTableAction::AlterColumn { name, action } => write!(f, "ALTER COLUMN {name} {action}"),
            AlterTableAction::AddConstraint(constraint) => write!(f, "ADD {constraint}"),
            AlterTableAction::AlterConstraint { name, attributes, inherit } => {
                write!(f, "ALTER CONSTRAINT {name}{attributes}")?;
                flag(f, *inherit, " INHERIT")
            }
            AlterTableAction::ValidateConstraint(name) => write!(f, "VALIDATE CONSTRAINT {name}"),
            AlterTableAction::DropConstraint { if_exists, name, cascade } => {
                fmt_drop(f, "CONSTRAINT", *if_exists, name, *cascade)
            }
            AlterTableAction::RenameTo(name) => write!(f, "RENAME TO {name}"),
            AlterTableAction::RenameColumn { from, to } => write!(f, "RENAME COLUMN {from} TO {to}"),
            AlterTableAction::RenameConstraint { from, to } => {
                write!(f, "RENAME CONSTRAINT {from} TO {to}")
            }
            AlterTableAction::SetSchema(schema) => write!(f, "SET SCHEMA {schema}"),
            AlterTableAction::OwnerTo(role) => write!(f, "OWNER TO {role}"),
            AlterTableAction::AttachPartition { partition, bound } => {
                write!(f, "ATTACH PARTITION {partition}")?;
                clause(f, " ", bound)
            }
            AlterTableAction::DetachPartition { partition, concurrently, finalize } => {
                write!(f, "DETACH PARTITION {partition}")?;
                flag(f, *concurrently, " CONCURRENTLY")?;
                flag(f, *finalize, " FINALIZE")
            }
            AlterTableAction::Inherit(parent) => write!(f, "INHERIT {parent}"),
            AlterTableAction::NoInherit(parent) => write!(f, "NO INHERIT {parent}"),
            AlterTableAction::RowLevelSecurity(state) => f.write_str(match state {
                RowLevelSecurity::Enable => "ENABLE ROW LEVEL SECURITY",
                RowLevelSecurity::Disable => "DISABLE ROW LEVEL SECURITY",
                RowLevelSecurity::Force => "FORCE ROW LEVEL SECURITY",
                RowLevelSecurity::NoForce => "NO FORCE ROW LEVEL SECURITY",
            }),
            AlterTableAction::Trigger { name, state } => {
                f.write_str(match state {
                    TriggerState::Enable => "ENABLE TRIGGER ",
                    TriggerState::EnableReplica => "ENABLE REPLICA TRIGGER ",
                    TriggerState::EnableAlways => "ENABLE ALWAYS TRIGGER ",
                    TriggerState::Disable => "DISABLE TRIGGER ",
                })?;
                match name {
                    TriggerSelector::Name(name) => name.fmt(f),
                    TriggerSelector::All => f.write_str("ALL"),
                    TriggerSelector::User => f.write_str("USER"),
                }
            }
            AlterTableAction::SetParameters(parameters) => write!(f, "SET ({})", List(parameters)),
            AlterTableAction::ResetParameters(parameters) => write!(f, "RESET ({})", List(parameters)),
            AlterTableAction::SetTablespace(name) => write!(f, "SET TABLESPACE {name}"),
            AlterTableAction::SetAccessMethod(Some(name)) => write!(f, "SET ACCESS METHOD {name}"),
            AlterTableAction::SetAccessMethod(None) => f.write_str("SET ACCESS METHOD DEFAULT"),
            AlterTableAction::SetLogged(true) => f.write_str("SET LOGGED"),
            AlterTableAction::SetLogged(false) => f.write_str("SET UNLOGGED"),
            AlterTableAction::ClusterOn(index) => write!(f, "CLUSTER ON {index}"),
            AlterTableAction::SetWithoutCluster => f.write_str("SET WITHOUT CLUSTER"),
            AlterTableAction::ReplicaIdentity(identity) => {
                f.write_str("REPLICA IDENTITY ")?;
                match identity {
                    ReplicaIdentity::Default => f.write_str("DEFAULT"),
                    ReplicaIdentity::Full => f.write_str("FULL"),
                    ReplicaIdentity::Nothing => f.write_str("NOTHING"),
                    ReplicaIdentity::UsingIndex(index) => write!(f, "USING INDEX {index}"),
                }
            }
        }
    }
}

fn fmt_drop(f: &mut Formatter<'_>, what: &str, if_exists: bool, name: &Ident, cascade: bool) -> fmt::Result {
    write!(f, "DROP {what} ")?;
    flag(f, if_exists, IF_EXISTS)?;
    name.fmt(f)?;
    flag(f, cascade, " CASCADE")
}

impl Display for AlterColumnAction {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            AlterColumnAction::SetDefault(expr) => write!(f, "SET DEFAULT {expr}"),
            AlterColumnAction::DropDefault => f.write_str("DROP DEFAULT"),
            AlterColumnAction::SetNotNull => f.write_str("SET NOT NULL"),
            AlterColumnAction::DropNotNull => f.write_str("DROP NOT NULL"),
            AlterColumnAction::SetType { data_type, collation, using } => {
                write!(f, "TYPE {data_type}")?;
                clause(f, " COLLATE ", collation)?;
                clause(f, " USING ", using)
            }
            AlterColumnAction::SetExpression(expr) => write!(f, "SET EXPRESSION AS ({expr})"),
            AlterColumnAction::DropExpression { if_exists } => {
                f.write_str("DROP EXPRESSION")?;
                flag(f, *if_exists, " IF EXISTS")
            }
            AlterColumnAction::AddIdentity { always, options } => {
                write!(f, "ADD GENERATED {} AS IDENTITY", generated_when(*always))?;
                fmt_identity_options(f, options)
            }
            AlterColumnAction::SetIdentity { always, options } => {
                let mut parts = Vec::new();
                if let Some(always) = always {
                    parts.push(format!("SET GENERATED {}", generated_when(*always)));
                }
                parts.extend(options.iter().map(|option| match option {
                    SequenceOption::Restart(_) => option.to_string(),
                    _ => format!("SET {option}"),
                }));
                separated(f, &parts, " ")
            }
            AlterColumnAction::DropIdentity { if_exists } => {
                f.write_str("DROP IDENTITY")?;
                flag(f, *if_exists, " IF EXISTS")
            }
            AlterColumnAction::SetStatistics(Some(target)) => write!(f, "SET STATISTICS {target}"),
            AlterColumnAction::SetStatistics(None) => f.write_str("SET STATISTICS DEFAULT"),
            AlterColumnAction::SetStorage(storage) => write!(f, "SET STORAGE {storage}"),
            AlterColumnAction::SetCompression(method) => write!(f, "SET COMPRESSION {method}"),
            AlterColumnAction::SetParameters(parameters) => write!(f, "SET ({})", List(parameters)),
            AlterColumnAction::ResetParameters(parameters) => write!(f, "RESET ({})", List(parameters)),
        }
    }
}

impl Display for AlterSequence {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("ALTER SEQUENCE ")?;
        flag(f, self.if_exists, IF_EXISTS)?;
        self.name.fmt(f)?;
        self.options.iter().try_for_each(|option| write!(f, " {option}"))
    }
}

impl Display for AlterType {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "ALTER TYPE {} {}", self.name, List(&self.actions))
    }
}

impl Display for AlterTypeAction {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            AlterTypeAction::AddValue { if_not_exists, value, position } => {
                f.write_str("ADD VALUE ")?;
                flag(f, *if_not_exists, IF_NOT_EXISTS)?;
                Quoted(value).fmt(f)?;
                match position {
                    Some(EnumPosition::Before(label)) => write!(f, " BEFORE {}", Quoted(label)),
                    Some(EnumPosition::After(label)) => write!(f, " AFTER {}", Quoted(label)),
                    None => Ok(()),
                }
            }
            AlterTypeAction::RenameValue { from, to } => {
                write!(f, "RENAME VALUE {} TO {}", Quoted(from), Quoted(to))
            }
            AlterTypeAction::AddAttribute { attribute, cascade } => {
                write!(f, "ADD ATTRIBUTE {attribute}")?;
                flag(f, *cascade, " CASCADE")
            }
            AlterTypeAction::DropAttribute { if_exists, name, cascade } => {
                fmt_drop(f, "ATTRIBUTE", *if_exists, name, *cascade)
            }
            AlterTypeAction::AlterAttribute { attribute, cascade } => {
                write!(f, "ALTER ATTRIBUTE {} TYPE {}", attribute.name, attribute.data_type)?;
                clause(f, " COLLATE ", &attribute.collation)?;
                flag(f, *cascade, " CASCADE")
            }
            AlterTypeAction::RenameAttribute { from, to, cascade } => {
                write!(f, "RENAME ATTRIBUTE {from} TO {to}")?;
                flag(f, *cascade, " CASCADE")
            }
            AlterTypeAction::RenameTo(name) => write!(f, "RENAME TO {name}"),
            AlterTypeAction::SetSchema(schema) => write!(f, "SET SCHEMA {schema}"),
            AlterTypeAction::OwnerTo(role) => write!(f, "OWNER TO {role}"),
        }
    }
}

impl Display for AlterDomain {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "ALTER DOMAIN {} ", self.name)?;
        match &self.action {
            AlterDomainAction::SetDefault(expr) => write!(f, "SET DEFAULT {expr}"),
            AlterDomainAction::DropDefault => f.write_str("DROP DEFAULT"),
            AlterDomainAction::SetNotNull => f.write_str("SET NOT NULL"),
            AlterDomainAction::DropNotNull => f.write_str("DROP NOT NULL"),
            AlterDomainAction::AddConstraint(constraint) => write!(f, "ADD {constraint}"),
            AlterDomainAction::DropConstraint { if_exists, name, cascade } => {
                fmt_drop(f, "CONSTRAINT", *if_exists, name, *cascade)
            }
            AlterDomainAction::ValidateConstraint(name) => write!(f, "VALIDATE CONSTRAINT {name}"),
            AlterDomainAction::RenameConstraint { from, to } => {
                write!(f, "RENAME CONSTRAINT {from} TO {to}")
            }
            AlterDomainAction::RenameTo(name) => write!(f, "RENAME TO {name}"),
            AlterDomainAction::SetSchema(schema) => write!(f, "SET SCHEMA {schema}"),
            AlterDomainAction::OwnerTo(role) => write!(f, "OWNER TO {role}"),
        }
    }
}

impl Display for AlterObject {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "ALTER {} {} ", self.object.kind(), self.object)?;
        match &self.action {
            AlterObjectAction::RenameTo(name) => write!(f, "RENAME TO {name}"),
            AlterObjectAction::SetSchema(schema) => write!(f, "SET SCHEMA {schema}"),
            AlterObjectAction::OwnerTo(role) => write!(f, "OWNER TO {role}"),
        }
    }
}

// -------------------------------------------------- drop, comment, privileges

impl Display for ObjectKind {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ObjectKind::Table => "TABLE",
            ObjectKind::ForeignTable => "FOREIGN TABLE",
            ObjectKind::Index => "INDEX",
            ObjectKind::View => "VIEW",
            ObjectKind::MaterializedView => "MATERIALIZED VIEW",
            ObjectKind::Sequence => "SEQUENCE",
            ObjectKind::Schema => "SCHEMA",
            ObjectKind::Type => "TYPE",
            ObjectKind::Domain => "DOMAIN",
            ObjectKind::Extension => "EXTENSION",
            ObjectKind::Collation => "COLLATION",
            ObjectKind::Statistics => "STATISTICS",
            ObjectKind::Database => "DATABASE",
            ObjectKind::Role => "ROLE",
            ObjectKind::Tablespace => "TABLESPACE",
            ObjectKind::Language => "LANGUAGE",
            ObjectKind::Function => "FUNCTION",
            ObjectKind::Procedure => "PROCEDURE",
            ObjectKind::Routine => "ROUTINE",
            ObjectKind::Aggregate => "AGGREGATE",
            ObjectKind::Trigger => "TRIGGER",
            ObjectKind::Policy => "POLICY",
            ObjectKind::Rule => "RULE",
            ObjectKind::Constraint => "CONSTRAINT",
            ObjectKind::Column => "COLUMN",
        })
    }
}

impl ObjectRef {
    pub fn kind(&self) -> ObjectKind {
        match self {
            ObjectRef::Named { kind, .. }
            | ObjectRef::Routine { kind, .. }
            | ObjectRef::OnTable { kind, .. } => *kind,
            ObjectRef::DomainConstraint { .. } => ObjectKind::Constraint,
        }
    }
}

/// Does not include the kind.
impl Display for ObjectRef {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            ObjectRef::Named { name, .. } => name.fmt(f),
            ObjectRef::Routine { kind, signature: RoutineSignature { name, params } } => {
                FunctionName(name).fmt(f)?;
                match params {
                    Some(params) if params.is_empty() && *kind == ObjectKind::Aggregate => f.write_str("(*)"),
                    Some(params) => write!(f, "({})", List(params)),
                    None => Ok(()),
                }
            }
            ObjectRef::OnTable { name, table, .. } => write!(f, "{name} ON {table}"),
            ObjectRef::DomainConstraint { name, domain } => write!(f, "{name} ON DOMAIN {domain}"),
        }
    }
}

impl Display for Drop {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("DROP ")?;
        if let Some(object) = self.objects.first() {
            write!(f, "{} ", object.kind())?;
        }
        flag(f, self.concurrently, "CONCURRENTLY ")?;
        flag(f, self.if_exists, IF_EXISTS)?;
        List(&self.objects).fmt(f)?;
        flag(f, self.cascade, " CASCADE")
    }
}

impl Display for Comment {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "COMMENT ON {} {} IS ", self.object.kind(), self.object)?;
        match &self.text {
            Some(text) => Quoted(text).fmt(f),
            None => f.write_str("NULL"),
        }
    }
}

impl Display for Grant {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("GRANT ")?;
        self.privileges.fmt_for(f, &self.target)?;
        write!(f, " TO {}", List(&self.grantees))?;
        if self.with_grant_option {
            let membership = self.target.is_none();
            f.write_str(if membership { " WITH ADMIN OPTION" } else { " WITH GRANT OPTION" })?;
        }
        clause(f, " GRANTED BY ", &self.granted_by)
    }
}

impl Display for Revoke {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("REVOKE ")?;
        if self.grant_option_for {
            let membership = self.target.is_none();
            f.write_str(if membership { "ADMIN OPTION FOR " } else { "GRANT OPTION FOR " })?;
        }
        self.privileges.fmt_for(f, &self.target)?;
        write!(f, " FROM {}", List(&self.grantees))?;
        clause(f, " GRANTED BY ", &self.granted_by)?;
        flag(f, self.cascade, " CASCADE")
    }
}

impl Privileges {
    /// Without a target, the privileges are names of roles.
    fn fmt_for(&self, f: &mut Formatter<'_>, target: &Option<GrantTarget>) -> fmt::Result {
        match self {
            Privileges::All(columns) => {
                f.write_str("ALL")?;
                paren_clause(f, " ", columns)?;
            }
            Privileges::List(privileges) => {
                for (i, Privilege { name, columns }) in privileges.iter().enumerate() {
                    flag(f, i > 0, ", ")?;
                    if target.is_some() && is_plain_word(&name.name) {
                        f.write_str(&name.name.to_uppercase())?;
                    } else {
                        name.fmt(f)?;
                    }
                    paren_clause(f, " ", columns)?;
                }
            }
        }
        clause(f, " ON ", target)
    }
}

impl Display for GrantTarget {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            GrantTarget::Objects(objects) => {
                if let Some(object) = objects.first() {
                    write!(f, "{} ", object.kind())?;
                }
                List(objects).fmt(f)
            }
            GrantTarget::AllInSchema { kind, schemas } => {
                write!(f, "ALL {kind}S IN SCHEMA {}", List(schemas))
            }
            GrantTarget::Future(kind) => write!(f, "{kind}S"),
        }
    }
}

impl Display for AlterDefaultPrivileges {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("ALTER DEFAULT PRIVILEGES")?;
        list_clause(f, " FOR ROLE ", &self.for_roles)?;
        list_clause(f, " IN SCHEMA ", &self.in_schemas)?;
        match &self.action {
            DefaultPrivilegesAction::Grant(grant) => write!(f, " {grant}"),
            DefaultPrivilegesAction::Revoke(revoke) => write!(f, " {revoke}"),
        }
    }
}
