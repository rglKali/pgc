//! Go code for pgx/v5: a `Queries` type with a method per query.

use std::collections::BTreeSet;

use pgc::query::{Analysis, Type};
use pgc::schema::QualifiedName;

use super::names::{go_exported, go_local, unique};
use super::source::{Kind, Query};

/// A Go type, and the imports it needs.
struct GoType {
    name: String,
    imports: Vec<&'static str>,
}

fn go_type(ty: &Type, nullable: bool) -> Result<GoType, String> {
    let plain = |name: &str| GoType { name: name.to_string(), imports: vec![] };
    let with = |name: &str, import: &'static str| GoType { name: name.to_string(), imports: vec![import] };
    // Types with a NULL of their own: slices and pgtype's.
    let (base, nullable_itself) = match ty {
        Type::Builtin(name) => match name.as_str() {
            "bool" => (plain("bool"), false),
            "int2" => (plain("int16"), false),
            "int4" => (plain("int32"), false),
            "int8" => (plain("int64"), false),
            "float4" => (plain("float32"), false),
            "float8" => (plain("float64"), false),
            "numeric" => (with("pgtype.Numeric", "github.com/jackc/pgx/v5/pgtype"), true),
            "text" | "varchar" | "bpchar" | "char" | "name" | "xml" | "bit" | "varbit" | "money"
            | "tsvector" | "tsquery" | "regclass" | "regtype" => (plain("string"), false),
            "bytea" => (plain("[]byte"), true),
            "json" | "jsonb" => (plain("[]byte"), true),
            "uuid" => (with("uuid.UUID", "github.com/google/uuid"), false),
            "timestamp" | "timestamptz" | "date" => (with("time.Time", "time"), false),
            "time" => (with("pgtype.Time", "github.com/jackc/pgx/v5/pgtype"), true),
            "interval" => (with("pgtype.Interval", "github.com/jackc/pgx/v5/pgtype"), true),
            "inet" | "cidr" => (with("netip.Prefix", "net/netip"), false),
            "macaddr" | "macaddr8" => (with("net.HardwareAddr", "net"), true),
            "oid" => (plain("uint32"), false),
            other => return Err(format!("pgc has no Go type for {other} yet; cast it, such as ::text")),
        },
        Type::Enum { name, .. } => (plain(&enum_name(name)), false),
        Type::Array(element) => {
            let element = go_type(element, false)?;
            (GoType { name: format!("[]{}", element.name), imports: element.imports }, true)
        }
        // A map, which is NULL when nil. pgx needs the type registered: see the help.
        Type::Extension(name) if name == "hstore" => {
            (with("pgtype.Hstore", "github.com/jackc/pgx/v5/pgtype"), true)
        }
        // Other extension types travel as text: citext, ltree and the like.
        Type::Extension(_) | Type::Other(_) => (plain("string"), false),
        Type::Composite(name) => {
            return Err(format!(
                "pgc cannot return the composite type {name} yet; select its fields instead"
            ));
        }
        Type::Unknown => (plain("string"), false),
    };
    Ok(if nullable && !nullable_itself { GoType { name: format!("*{}", base.name), ..base } } else { base })
}

fn enum_name(name: &QualifiedName) -> String {
    if name.schema == "public" {
        go_exported(&name.name)
    } else {
        go_exported(&format!("{}_{}", name.schema, name.name))
    }
}

/// Collects the enums that types use.
fn enums(ty: &Type, out: &mut Vec<(QualifiedName, Vec<String>)>) {
    match ty {
        Type::Enum { name, labels } if !out.iter().any(|(n, _)| n == name) => {
            out.push((name.clone(), labels.clone()))
        }
        Type::Array(element) => enums(element, out),
        _ => {}
    }
}

/// Lines with their columns aligned as gofmt aligns them: `parts` are the
/// columns of each line.
fn aligned(lines: &[Vec<String>], indent: &str) -> String {
    let columns = lines.iter().map(Vec::len).max().unwrap_or(0);
    let mut widths = vec![0; columns];
    for line in lines {
        for (i, part) in line.iter().enumerate().take(line.len().saturating_sub(1)) {
            widths[i] = widths[i].max(part.chars().count());
        }
    }
    let mut out = String::new();
    for line in lines {
        out.push_str(indent);
        for (i, part) in line.iter().enumerate() {
            out.push_str(part);
            if i + 1 < line.len() {
                out.push_str(&" ".repeat(widths[i] - part.chars().count() + 1));
            }
        }
        out.push('\n');
    }
    out
}

/// A Go raw string of the SQL.
fn raw_string(sql: &str) -> String {
    format!("`{}`", sql.replace('`', "` + \"`\" + `"))
}

fn doc_comment(name: &str, doc: &[String], out: &mut String) {
    for (i, line) in doc.iter().enumerate() {
        let line = if i == 0 && !line.starts_with(name) {
            format!("{name} {}", lower_first(line))
        } else {
            line.clone()
        };
        if line.is_empty() { out.push_str("//\n") } else { out.push_str(&format!("// {line}\n")) }
    }
}

fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_lowercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The queries of one query file, written as one Go file.
pub struct File<'a> {
    /// The Go file's name, without `.go`: `users` for users.sql.
    pub stem: String,
    /// The query file, for the interface's documentation.
    pub source: String,
    /// Each query, with its index among all the queries, for errors.
    pub queries: Vec<(usize, &'a Query, &'a Analysis)>,
}

/// The generated files, as names and texts: `pgc.go` with what they share,
/// and a file per query file, each with an interface of its queries.
pub fn generate(package: &str, files: &[File]) -> Result<Vec<(String, String)>, (usize, String)> {
    let mut enum_types = Vec::new();
    let mut out = Vec::new();
    let mut taken: BTreeSet<String> = ["DBTX", "Queries", "New"].into_iter().map(String::from).collect();
    for file in files {
        let part = queries_part(&file.queries, &mut enum_types)?;
        for (index, name) in &part.types {
            if !taken.insert(name.clone()) {
                return Err((
                    *index,
                    format!("it would make {name}, which another generated name is: rename it"),
                ));
            }
        }
        let interface = go_exported(&file.stem);
        if !taken.insert(interface.clone()) {
            let index = file.queries.first().map_or(0, |q| q.0);
            return Err((
                index,
                format!(
                    "{} would name the interface of its queries {interface}, which another generated name \
                     has: rename the file",
                    file.source
                ),
            ));
        }
        let mut text = header(package, &part.imports);
        // Listeners are functions, not methods: a file of them alone has no interface.
        if !part.signatures.is_empty() {
            text.push_str(&format!(
                "// {interface} has the queries in {}.\ntype {interface} interface {{\n",
                file.source
            ));
            for signature in &part.signatures {
                text.push_str(&format!("\t{signature}\n"));
            }
            text.push_str(&format!("}}\n\nvar _ {interface} = (*Queries)(nil)\n\n"));
        }
        text.push_str(part.body.trim_end());
        text.push('\n');
        out.push((format!("{}.go", file.stem), text));
    }
    for (name, _) in &enum_types {
        let type_name = enum_name(name);
        if taken.contains(&type_name) {
            let file = files.iter().find(|f| go_exported(&f.stem) == type_name);
            let index = file.and_then(|f| f.queries.first()).map_or(0, |q| q.0);
            let what = file.map_or("a row type".to_string(), |f| format!("the interface of {}", f.source));
            return Err((index, format!("the enum {name} and {what} would both be named {type_name}")));
        }
    }
    out.insert(0, ("pgc.go".into(), shared(package, &enum_types)));
    Ok(out)
}

/// What a file of queries holds, before its header.
struct Part {
    imports: BTreeSet<&'static str>,
    body: String,
    /// The method signatures, for the file's interface.
    signatures: Vec<String>,
    /// The names it declares in the package, with the query of each: row
    /// types, and listeners and their channels.
    types: Vec<(usize, String)>,
}

/// The start of a Go file: the package and its imports.
fn header(package: &str, imports: &BTreeSet<&'static str>) -> String {
    let mut out = super::generated_line("//") + "\n";
    out.push_str(&format!("package {package}\n\n"));
    let (standard, others): (Vec<&str>, Vec<&str>) = imports.iter().partition(|i| !i.contains('.'));
    if imports.len() == 1 {
        out.push_str(&format!("import \"{}\"\n\n", imports.iter().next().expect("one")));
        return out;
    }
    out.push_str("import (\n");
    for import in &standard {
        out.push_str(&format!("\t\"{import}\"\n"));
    }
    if !standard.is_empty() && !others.is_empty() {
        out.push('\n');
    }
    for import in &others {
        out.push_str(&format!("\t\"{import}\"\n"));
    }
    out.push_str(")\n\n");
    out
}

fn queries_part(
    queries: &[(usize, &Query, &Analysis)],
    enum_types: &mut Vec<(QualifiedName, Vec<String>)>,
) -> Result<Part, (usize, String)> {
    let mut imports: BTreeSet<&'static str> = ["context"].into();
    let mut body = String::new();
    let mut signatures = Vec::new();
    let mut types = Vec::new();

    for &(index, query, analysis) in queries {
        let fail = |message: String| (index, message);
        let name = go_exported(&query.name);
        let constant = go_local(&query.name);
        if let Some(channel) = &query.channel {
            imports.insert("github.com/jackc/pgx/v5");
            // Functions, not methods: they share the package's names.
            types.push((index, name.clone()));
            types.push((index, format!("{name}Channel")));
            listener(&name, &constant, channel, query, &mut body);
            continue;
        }
        for param in &analysis.params {
            enums(&param.ty, enum_types);
        }
        for column in &analysis.columns {
            enums(&column.ty, enum_types);
        }

        // Parameters: `@name`, or a name from where they are used.
        let param_names = unique(
            analysis
                .params
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let name = query.named_params.get(i).cloned().or_else(|| p.name.clone());
                    go_local(&name.unwrap_or_else(|| format!("arg{}", i + 1)))
                })
                .collect(),
        );
        let mut params = Vec::new();
        for (param, name) in analysis.params.iter().zip(&param_names) {
            let ty = go_type(&param.ty, param.nullable).map_err(|e| fail(format!("{name}: {e}")))?;
            imports.extend(ty.imports);
            params.push(format!("{name} {}", ty.name));
        }
        let args: String = param_names.iter().map(|n| format!(", {n}")).collect();

        body.push_str(&format!("const {constant} = {}\n\n", raw_string(&query.sql)));

        let returns_rows = matches!(query.kind, Kind::One | Kind::Many);
        if returns_rows && analysis.columns.is_empty() {
            return Err(fail(format!(
                "{} returns no columns, so it should be :exec or :execrows",
                query.kind.as_str()
            )));
        }
        // The columns of a query that returns no rows are never read.
        let columns = if returns_rows { &analysis.columns[..] } else { &[] };
        let field_names = unique(columns.iter().map(|c| go_exported(&c.name)).collect());
        let mut fields = Vec::new();
        for (column, field) in columns.iter().zip(&field_names) {
            let ty = go_type(&column.ty, column.nullable)
                .map_err(|e| fail(format!("column {}: {e}", column.name)))?;
            imports.extend(ty.imports);
            fields.push(vec![field.clone(), ty.name]);
        }
        let single = columns.len() == 1;
        let row_type = if single { fields[0][1].clone() } else { format!("{name}Row") };
        if returns_rows && !single {
            types.push((index, row_type.clone()));
        }
        if returns_rows && !single {
            body.push_str(&format!("type {row_type} struct {{\n"));
            body.push_str(&aligned(&fields, "\t"));
            body.push_str("}\n\n");
        }
        let targets = if single {
            "&r".to_string()
        } else {
            field_names.iter().map(|f| format!("&r.{f}")).collect::<Vec<_>>().join(", ")
        };

        let mut doc = query.doc.clone();
        if query.kind == Kind::One && !analysis.one_row {
            if doc.is_empty() {
                doc.push(format!("{name} returns pgx.ErrNoRows when there is no row."));
            } else {
                doc.push(String::new());
                doc.push("It returns pgx.ErrNoRows when there is no row.".into());
            }
        }
        doc_comment(&name, &doc, &mut body);
        let params = params.join(", ");
        let params = if params.is_empty() { String::new() } else { format!(", {params}") };
        let result = match query.kind {
            Kind::One => format!("({row_type}, error)"),
            Kind::Many => format!("([]{row_type}, error)"),
            Kind::Exec => "error".to_string(),
            Kind::ExecRows => "(int64, error)".to_string(),
            Kind::Listen => unreachable!("listeners are written above"),
        };
        signatures.push(format!("{name}(ctx context.Context{params}) {result}"));
        match query.kind {
            Kind::One => body.push_str(&format!(
                "func (q *Queries) {name}(ctx context.Context{params}) ({row_type}, error) {{\n\
                 \tvar r {row_type}\n\
                 \terr := q.db.QueryRow(ctx, {constant}{args}).Scan({targets})\n\
                 \treturn r, err\n\
                 }}\n\n"
            )),
            Kind::Many => body.push_str(&format!(
                "func (q *Queries) {name}(ctx context.Context{params}) ([]{row_type}, error) {{\n\
                 \trows, err := q.db.Query(ctx, {constant}{args})\n\
                 \tif err != nil {{\n\
                 \t\treturn nil, err\n\
                 \t}}\n\
                 \tdefer rows.Close()\n\
                 \tvar items []{row_type}\n\
                 \tfor rows.Next() {{\n\
                 \t\tvar r {row_type}\n\
                 \t\tif err := rows.Scan({targets}); err != nil {{\n\
                 \t\t\treturn nil, err\n\
                 \t\t}}\n\
                 \t\titems = append(items, r)\n\
                 \t}}\n\
                 \treturn items, rows.Err()\n\
                 }}\n\n"
            )),
            Kind::Exec => body.push_str(&format!(
                "func (q *Queries) {name}(ctx context.Context{params}) error {{\n\
                 \t_, err := q.db.Exec(ctx, {constant}{args})\n\
                 \treturn err\n\
                 }}\n\n"
            )),
            Kind::ExecRows => body.push_str(&format!(
                "func (q *Queries) {name}(ctx context.Context{params}) (int64, error) {{\n\
                 \ttag, err := q.db.Exec(ctx, {constant}{args})\n\
                 \tif err != nil {{\n\
                 \t\treturn 0, err\n\
                 \t}}\n\
                 \treturn tag.RowsAffected(), nil\n\
                 }}\n\n"
            )),
            Kind::Listen => {}
        }
    }

    Ok(Part { imports, body, signatures, types })
}

/// A `:listen` query: a function that listens on a connection, and the
/// channel's name, to tell its notifications from others'.
fn listener(name: &str, constant: &str, channel: &str, query: &Query, body: &mut String) {
    let unlisten = format!("unlisten {}", super::quoted_name(channel));
    body.push_str(&format!("const {constant} = {}\n\n", raw_string(&query.sql)));
    body.push_str(&format!(
        "// {name}Channel is the channel {name} listens on: the Channel of its notifications.\n\
         const {name}Channel = {channel:?}\n\n"
    ));
    let mut doc = query.doc.clone();
    if !doc.is_empty() {
        doc.push(String::new());
    }
    doc.extend([
        format!("{name} listens on the channel {channel}, on conn: a connection of its own,"),
        "as a pool's connections are shared. conn.WaitForNotification waits for the".into(),
        format!("next notification. stop stops listening; {name} undoes nothing else."),
    ]);
    doc_comment(name, &doc, body);
    body.push_str(&format!(
        "func {name}(ctx context.Context, conn *pgx.Conn) (stop func(context.Context) error, err error) {{\n\
         \tif _, err := conn.Exec(ctx, {constant}); err != nil {{\n\
         \t\treturn nil, err\n\
         \t}}\n\
         \treturn func(ctx context.Context) error {{\n\
         \t\t_, err := conn.Exec(ctx, {})\n\
         \t\treturn err\n\
         \t}}, nil\n\
         }}\n\n",
        raw_string(&unlisten)
    ));
}

/// `pgc.go`: what the files of queries share.
fn shared(package: &str, enum_types: &[(QualifiedName, Vec<String>)]) -> String {
    let imports: BTreeSet<&'static str> =
        ["context", "github.com/jackc/pgx/v5", "github.com/jackc/pgx/v5/pgconn"].into();
    let mut out = header(package, &imports);
    out.push_str(
        "// DBTX runs queries: *pgx.Conn, *pgxpool.Pool and pgx.Tx all do.\n\
         type DBTX interface {\n\
         \tExec(ctx context.Context, sql string, arguments ...any) (pgconn.CommandTag, error)\n\
         \tQuery(ctx context.Context, sql string, args ...any) (pgx.Rows, error)\n\
         \tQueryRow(ctx context.Context, sql string, args ...any) pgx.Row\n\
         }\n\n\
         // Queries has a method for each query. Each file of queries has an interface\n\
         // with its own, such as Users for users.sql, for code that needs only those.\n\
         type Queries struct {\n\
         \tdb DBTX\n\
         }\n\n\
         // New returns the queries, run on db: a pool, a connection, or a transaction.\n\
         func New(db DBTX) *Queries {\n\
         \treturn &Queries{db: db}\n\
         }\n",
    );
    for (name, labels) in enum_types {
        let type_name = enum_name(name);
        out.push_str(&format!("\n// {type_name} is the enum {name}.\ntype {type_name} string\n\n"));
        let constants = unique(labels.iter().map(|l| format!("{type_name}{}", go_exported(l))).collect());
        let lines: Vec<Vec<String>> = constants
            .iter()
            .zip(labels)
            .map(|(constant, label)| vec![constant.clone(), type_name.clone(), format!("= {label:?}")])
            .collect();
        out.push_str("const (\n");
        out.push_str(&aligned(&lines, "\t"));
        out.push_str(")\n");
    }
    out
}
