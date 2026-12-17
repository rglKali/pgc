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
        // Extension types travel as text: ltree, citext and the like.
        Type::Other(_) => (plain("string"), false),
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

pub fn generate(package: &str, queries: &[(&Query, &Analysis)]) -> Result<String, (usize, String)> {
    let mut imports: BTreeSet<&'static str> = ["context"].into();
    let mut enum_types = Vec::new();
    let mut body = String::new();
    // The method signatures, for the Querier interface.
    let mut signatures = Vec::new();

    for (index, (query, analysis)) in queries.iter().enumerate() {
        let fail = |message: String| (index, message);
        let name = go_exported(&query.name);
        let constant = go_local(&query.name);
        for param in &analysis.params {
            enums(&param.ty, &mut enum_types);
        }
        for column in &analysis.columns {
            enums(&column.ty, &mut enum_types);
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
        let field_names = unique(analysis.columns.iter().map(|c| go_exported(&c.name)).collect());
        let mut fields = Vec::new();
        for (column, field) in analysis.columns.iter().zip(&field_names) {
            let ty = go_type(&column.ty, column.nullable)
                .map_err(|e| fail(format!("column {}: {e}", column.name)))?;
            imports.extend(ty.imports);
            fields.push(vec![field.clone(), ty.name]);
        }
        let single = analysis.columns.len() == 1;
        let row_type = if single { fields[0][1].clone() } else { format!("{name}Row") };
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
        }
    }

    let mut out = String::from("// Code generated by pgc. DO NOT EDIT.\n\n");
    out.push_str(&format!("package {package}\n\n"));
    // DBTX needs both.
    imports.insert("github.com/jackc/pgx/v5");
    imports.insert("github.com/jackc/pgx/v5/pgconn");
    let (standard, others): (Vec<&str>, Vec<&str>) = imports.iter().partition(|i| !i.contains('.'));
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
    out.push_str(
        "// DBTX runs queries: *pgx.Conn, *pgxpool.Pool and pgx.Tx all do.\n\
         type DBTX interface {\n\
         \tExec(ctx context.Context, sql string, arguments ...any) (pgconn.CommandTag, error)\n\
         \tQuery(ctx context.Context, sql string, args ...any) (pgx.Rows, error)\n\
         \tQueryRow(ctx context.Context, sql string, args ...any) pgx.Row\n\
         }\n\n\
         // Queries has a method for each query.\n\
         type Queries struct {\n\
         \tdb DBTX\n\
         }\n\n\
         // New returns the queries, run on db.\n\
         func New(db DBTX) *Queries {\n\
         \treturn &Queries{db: db}\n\
         }\n\n\
         // WithTx returns the queries, run in tx.\n\
         func (q *Queries) WithTx(tx pgx.Tx) *Queries {\n\
         \treturn &Queries{db: tx}\n\
         }\n\n",
    );
    out.push_str(
        "// Querier has a method for each query: for code that takes the queries as a\n\
         // dependency, and for fakes of them in tests.\n\
         type Querier interface {\n",
    );
    for signature in &signatures {
        out.push_str(&format!("\t{signature}\n"));
    }
    out.push_str("}\n\nvar _ Querier = (*Queries)(nil)\n\n");
    for (name, labels) in &enum_types {
        let type_name = enum_name(name);
        out.push_str(&format!("// {type_name} is the enum {name}.\ntype {type_name} string\n\n"));
        let constants = unique(labels.iter().map(|l| format!("{type_name}{}", go_exported(l))).collect());
        let lines: Vec<Vec<String>> = constants
            .iter()
            .zip(labels)
            .map(|(constant, label)| vec![constant.clone(), type_name.clone(), format!("= {label:?}")])
            .collect();
        out.push_str("const (\n");
        out.push_str(&aligned(&lines, "\t"));
        out.push_str(")\n\n");
    }
    out.push_str(body.trim_end());
    out.push('\n');
    Ok(out)
}
