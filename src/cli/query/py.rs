//! Python code for asyncpg: an async function per query, and a frozen
//! dataclass per result row.

use std::collections::BTreeSet;

use pgc::query::{Analysis, Type};
use pgc::schema::QualifiedName;

use super::names::{pascal, python_field, python_local, snake, unique, words};
use super::source::{Kind, Query};

/// A Python type, and the modules it needs.
struct PyType {
    name: String,
    imports: Vec<&'static str>,
}

fn py_type(ty: &Type, nullable: bool) -> Result<PyType, String> {
    let plain = |name: &str| PyType { name: name.to_string(), imports: vec![] };
    let with = |name: &str, import: &'static str| PyType { name: name.to_string(), imports: vec![import] };
    let base = match ty {
        Type::Builtin(name) => match name.as_str() {
            "bool" => plain("bool"),
            "int2" | "int4" | "int8" | "oid" => plain("int"),
            "float4" | "float8" => plain("float"),
            "numeric" | "money" => with("decimal.Decimal", "decimal"),
            "text" | "varchar" | "bpchar" | "char" | "name" | "xml" | "bit" | "varbit" | "tsvector"
            | "tsquery" | "regclass" | "regtype" | "macaddr" | "macaddr8" => plain("str"),
            // asyncpg passes JSON as text unless a codec is set.
            "json" | "jsonb" => plain("str"),
            "bytea" => plain("bytes"),
            "uuid" => with("uuid.UUID", "uuid"),
            "timestamp" | "timestamptz" => with("datetime.datetime", "datetime"),
            "date" => with("datetime.date", "datetime"),
            "time" | "timetz" => with("datetime.time", "datetime"),
            "interval" => with("datetime.timedelta", "datetime"),
            "inet" => with("ipaddress.IPv4Interface | ipaddress.IPv6Interface", "ipaddress"),
            "cidr" => with("ipaddress.IPv4Network | ipaddress.IPv6Network", "ipaddress"),
            other => return Err(format!("pgc has no Python type for {other} yet; cast it, such as ::text")),
        },
        Type::Enum { name, .. } => plain(&enum_name(name)),
        Type::Array(element) => {
            let element = py_type(element, false)?;
            PyType { name: format!("list[{}]", element.name), imports: element.imports }
        }
        // asyncpg needs the codec set: see the help.
        Type::Extension(name) if name == "hstore" => plain("dict[str, str | None]"),
        Type::Extension(_) | Type::Other(_) | Type::Unknown => plain("str"),
        Type::Composite(name) => {
            return Err(format!(
                "pgc cannot return the composite type {name} yet; select its fields instead"
            ));
        }
    };
    Ok(if nullable { PyType { name: format!("{} | None", base.name), ..base } } else { base })
}

fn enum_name(name: &QualifiedName) -> String {
    if name.schema == "public" {
        pascal(&name.name)
    } else {
        pascal(&format!("{}_{}", name.schema, name.name))
    }
}

fn enums(ty: &Type, out: &mut Vec<(QualifiedName, Vec<String>)>) {
    match ty {
        Type::Enum { name, labels } if !out.iter().any(|(n, _)| n == name) => {
            out.push((name.clone(), labels.clone()))
        }
        Type::Array(element) => enums(element, out),
        _ => {}
    }
}

/// The expression that turns a value from asyncpg into the declared type:
/// enums arrive as strings.
fn convert(value: &str, ty: &Type, nullable: bool) -> String {
    let converted = match ty {
        Type::Enum { name, .. } => format!("{}({value})", enum_name(name)),
        Type::Array(element) if matches!(**element, Type::Enum { .. }) => {
            format!("[{} for v in {value}]", convert("v", element, false))
        }
        _ => return value.to_string(),
    };
    if nullable { format!("None if {value} is None else {converted}") } else { converted }
}

/// The line length of generated code: ruff's and black's default.
const WIDTH: usize = 88;

/// A call, on one line if it fits after `indent` columns, else as ruff
/// formats it: one argument a line, with a trailing comma.
fn call(function: &str, args: &[String], indent: usize) -> String {
    call_at(function, args, indent, indent)
}

/// A call that starts at column `start`, on a line indented by `indent`, as
/// `r = await conn.fetchrow(...)`: it must fit from `start`, and breaks at
/// `indent`.
fn call_at(function: &str, args: &[String], start: usize, indent: usize) -> String {
    let line = format!("{function}({})", args.join(", "));
    if start + line.len() <= WIDTH && !line.contains('\n') {
        return line;
    }
    let pad = " ".repeat(indent);
    let one_line = format!("{function}(\n{pad}    {}\n{pad})", args.join(", "));
    if one_line.lines().all(|l| l.len() <= WIDTH) {
        return one_line;
    }
    let mut out = format!("{function}(\n");
    for arg in args {
        out.push_str(&format!("{pad}    {arg},\n"));
    }
    out.push_str(&format!("{pad})"));
    out
}

/// A Python string literal of the SQL.
fn string(sql: &str) -> String {
    let escaped = sql.replace('\\', "\\\\").replace("\"\"\"", "\\\"\\\"\\\"");
    // The constant's name and ` = """` take some of the first line.
    // A quote at the end would close the string early.
    if sql.contains('\n') || sql.len() > WIDTH - 40 || sql.ends_with('"') {
        format!("\"\"\"\n{escaped}\n\"\"\"")
    } else {
        format!("\"\"\"{escaped}\"\"\"")
    }
}

fn enum_member(label: &str) -> String {
    let name = words(label).join("_").to_uppercase();
    if name.is_empty() || name.starts_with(|c: char| c.is_ascii_digit()) { format!("V_{name}") } else { name }
}

/// The queries of one query file, written as one Python module.
pub struct File<'a> {
    /// The module's path in the package: `["users"]` for users.sql,
    /// `["admin", "users"]` for admin/users.sql.
    pub module: Vec<String>,
    /// Each query, with its index among all the queries, for errors.
    pub queries: Vec<(usize, &'a Query, &'a Analysis)>,
}

/// The generated files, as paths and texts: `pgc.py` with what the modules
/// share, and a module per query file.
pub fn generate(files: &[File]) -> Result<Vec<(String, String)>, (usize, String)> {
    let mut all_enums = Vec::new();
    let mut out = Vec::new();
    let mut listens = false;
    for file in files {
        let mut enum_types = Vec::new();
        let (imports, body) = module_body(&file.queries, &mut enum_types)?;
        let (listeners, others): (Vec<&_>, Vec<&_>) =
            file.queries.iter().partition(|q| q.1.channel.is_some());
        listens |= !listeners.is_empty();
        if let Some(query) = file.queries.iter().find(|q| python_local(&snake(&q.1.name)) == "listen")
            && !listeners.is_empty()
        {
            return Err((
                query.0,
                "it would make a function named listen, which the listeners of its file import from pgc.py: \
                 rename it"
                    .into(),
            ));
        }
        let mut text = super::generated_line("#") + "\nfrom __future__ import annotations\n\n";
        for import in &imports {
            text.push_str(&format!("import {import}\n"));
        }
        if !imports.is_empty() {
            text.push('\n');
        }
        let mut names = Vec::new();
        if !others.is_empty() {
            names.push("Connection".to_string());
        }
        if !listeners.is_empty() {
            names.extend(["Handler", "Listener", "Stop"].map(String::from));
        }
        names.extend(enum_types.iter().map(|(name, _)| enum_name(name)));
        if !listeners.is_empty() {
            names.push("listen".into());
        }
        // From the package's root: `.pgc`, or `..pgc` in a subpackage.
        let from = format!("{}pgc", ".".repeat(file.module.len()));
        let line = format!("from {from} import {}", names.join(", "));
        if line.len() <= WIDTH {
            text.push_str(&line);
        } else {
            text.push_str(&format!("from {from} import (\n"));
            for name in &names {
                text.push_str(&format!("    {name},\n"));
            }
            text.push(')');
        }
        // Then the first query's SQL constant, after one blank line, as isort
        // has it, or a listener's function, after two.
        text.push_str(if body.starts_with("async def") { "\n\n\n" } else { "\n\n" });
        text.push_str(body.trim_end());
        text.push('\n');
        out.push((format!("{}.py", file.module.join("/")), text));
        for found in enum_types {
            if !all_enums.iter().any(|(name, _)| *name == found.0) {
                all_enums.push(found);
            }
        }
    }
    out.insert(0, ("pgc.py".into(), shared(&all_enums, listens)));
    Ok(out)
}

fn module_body(
    queries: &[(usize, &Query, &Analysis)],
    enum_types: &mut Vec<(QualifiedName, Vec<String>)>,
) -> Result<(BTreeSet<&'static str>, String), (usize, String)> {
    let mut imports: BTreeSet<&'static str> = BTreeSet::new();
    let mut body = String::new();

    for &(index, query, analysis) in queries {
        let fail = |message: String| (index, message);
        let function = python_local(&snake(&query.name));
        let constant = snake(&query.name).to_uppercase();
        if let Some(channel) = &query.channel {
            body.push_str(&format!("async def {function}(conn: Listener, handle: Handler) -> Stop:\n"));
            let mut doc = query.doc.clone();
            if !doc.is_empty() {
                doc.push(String::new());
            }
            doc.extend([
                format!("Listens on the channel {channel}, on conn: a connection of its own, as"),
                "asyncpg's pool removes the listeners of a connection it takes back.".into(),
                "handle gets the payload of each notification. Returns stop, which stops".into(),
                "listening.".into(),
            ]);
            body.push_str(&format!("    \"\"\"{}\n", doc[0]));
            for line in &doc[1..] {
                if line.is_empty() { body.push('\n') } else { body.push_str(&format!("    {line}\n")) }
            }
            body.push_str("    \"\"\"\n");
            body.push_str(&format!(
                "    return await listen(conn, {}, handle)\n\n\n",
                string_literal(channel)
            ));
            continue;
        }
        for param in &analysis.params {
            enums(&param.ty, enum_types);
        }
        for column in &analysis.columns {
            enums(&column.ty, enum_types);
        }

        let param_names = unique(
            analysis
                .params
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let name = query.named_params.get(i).cloned().or_else(|| p.name.clone());
                    python_local(&name.unwrap_or_else(|| format!("arg{}", i + 1)))
                })
                .collect(),
        );
        let mut params = Vec::new();
        for (param, name) in analysis.params.iter().zip(&param_names) {
            let ty = py_type(&param.ty, param.nullable).map_err(|e| fail(format!("{name}: {e}")))?;
            imports.extend(ty.imports);
            params.push(format!("{name}: {}", ty.name));
        }

        let returns_rows = matches!(query.kind, Kind::One | Kind::Many);
        if returns_rows && analysis.columns.is_empty() {
            return Err(fail(format!(
                "{} returns no columns, so it should be :exec or :execrows",
                query.kind.as_str()
            )));
        }
        // The columns of a query that returns no rows are never read.
        let columns = if returns_rows { &analysis.columns[..] } else { &[] };
        let field_names = unique(columns.iter().map(|c| python_field(&c.name)).collect());
        let mut fields = Vec::new();
        for (column, field) in columns.iter().zip(&field_names) {
            let ty = py_type(&column.ty, column.nullable)
                .map_err(|e| fail(format!("column {}: {e}", column.name)))?;
            imports.extend(ty.imports);
            fields.push((field.clone(), ty.name));
        }
        // A `:one` query that may find no row returns None then, so a single
        // column that may be NULL needs a row around it, to tell the two apart.
        let ambiguous = query.kind == Kind::One && !analysis.one_row && columns[0].nullable;
        let single = columns.len() == 1 && !ambiguous;
        let row_class = format!("{}Row", pascal(&query.name));
        let row_type = if single { fields[0].1.clone() } else { row_class.clone() };

        body.push_str(&format!("{constant} = {}\n\n\n", string(&query.sql)));
        if returns_rows && !single {
            imports.insert("dataclasses");
            body.push_str("@dataclasses.dataclass(frozen=True, slots=True)\n");
            body.push_str(&format!("class {row_class}:\n"));
            for (field, ty) in &fields {
                body.push_str(&format!("    {field}: {ty}\n"));
            }
            body.push_str("\n\n");
        }
        // The row, built from a record `r`, at an indent.
        let build = |indent: usize| -> String {
            if single {
                return convert("r[0]", &columns[0].ty, columns[0].nullable);
            }
            let values: Vec<String> = analysis
                .columns
                .iter()
                .enumerate()
                .zip(&field_names)
                .map(|((i, c), field)| format!("{field}={}", convert(&format!("r[{i}]"), &c.ty, c.nullable)))
                .collect();
            call(&row_class, &values, indent)
        };
        let result = match query.kind {
            Kind::One if analysis.one_row => row_type.clone(),
            Kind::One => format!("{row_type} | None"),
            Kind::Many => format!("list[{row_type}]"),
            Kind::Exec => "None".into(),
            Kind::ExecRows => "int".into(),
            Kind::Listen => unreachable!("listeners are written above"),
        };
        let mut signature = vec!["conn: Connection".to_string()];
        if !params.is_empty() {
            signature.push("*".into());
            signature.extend(params);
        }
        let definition = format!("async def {function}({}) -> {result}:", signature.join(", "));
        if definition.len() <= WIDTH {
            body.push_str(&definition);
        } else {
            body.push_str(&format!("async def {function}(\n"));
            for part in &signature {
                body.push_str(&format!("    {part},\n"));
            }
            body.push_str(&format!(") -> {result}:"));
        }
        body.push('\n');
        if !query.doc.is_empty() {
            if query.doc.len() == 1 {
                body.push_str(&format!("    \"\"\"{}\"\"\"\n", query.doc[0]));
            } else {
                body.push_str(&format!("    \"\"\"{}\n", query.doc[0]));
                for line in &query.doc[1..] {
                    if line.is_empty() { body.push('\n') } else { body.push_str(&format!("    {line}\n")) }
                }
                body.push_str("    \"\"\"\n");
            }
        }
        let mut args = vec![constant.clone()];
        args.extend(param_names.iter().cloned());
        let await_call = |method: &str, prefix: &str| {
            format!("    {prefix}{}\n", call_at(&format!("await conn.{method}"), &args, 4 + prefix.len(), 4))
        };
        match query.kind {
            Kind::One => {
                body.push_str(&await_call("fetchrow", "r = "));
                if analysis.one_row {
                    // Not `assert`, which `python -O` leaves out.
                    body.push_str(&format!(
                        "    if r is None:\n        raise RuntimeError(\"{} returned no row, though it always returns one\")\n",
                        query.name
                    ));
                } else {
                    body.push_str("    if r is None:\n        return None\n");
                }
                let line = format!("    return {}", build(11));
                if line.len() <= WIDTH || single {
                    body.push_str(&format!("{line}\n"));
                } else {
                    body.push_str(&format!("    return {}\n", build(4)));
                }
            }
            Kind::Many => {
                body.push_str(&await_call("fetch", "rows = "));
                let line = format!("    return [{} for r in rows]", build(12));
                if line.len() <= WIDTH && !line.contains('\n') {
                    body.push_str(&format!("{line}\n"));
                } else {
                    body.push_str(&format!(
                        "    return [\n        {}\n        for r in rows\n    ]\n",
                        build(8)
                    ));
                }
            }
            Kind::Exec => body.push_str(&await_call("execute", "")),
            Kind::ExecRows => {
                body.push_str(&await_call("execute", "tag = "));
                body.push_str("    # Such as \"UPDATE 3\".\n    return int(tag.rsplit(\" \", 1)[-1])\n");
            }
            Kind::Listen => {}
        }
        body.push_str("\n\n");
    }

    Ok((imports, body))
}

/// A Python string literal, as `repr` writes it for plain text.
fn string_literal(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// What `pgc.py` has for listeners: the connection type, and the function
/// that each listener calls.
const LISTEN: &str = r#"# What asyncpg calls with a notification: the connection, the process that
# notified, the channel and the payload.
Callback = collections.abc.Callable[
    [typing.Any, int, str, object], collections.abc.Awaitable[None]
]

# What a listener calls with the payload of each notification.
Handler = collections.abc.Callable[[str], collections.abc.Awaitable[object]]

# What stops a listener.
Stop = collections.abc.Callable[[], collections.abc.Awaitable[None]]


class Listener(typing.Protocol):
    """A connection that listens: an asyncpg connection of its own, not a pool."""

    async def add_listener(self, channel: str, callback: Callback) -> None: ...

    async def remove_listener(self, channel: str, callback: Callback) -> None: ...


async def listen(conn: Listener, channel: str, handle: Handler) -> Stop:
    """Calls handle with the payload of each notification on channel."""

    async def callback(
        _conn: object, _pid: int, _channel: str, payload: object
    ) -> None:
        await handle(str(payload))

    await conn.add_listener(channel, callback)

    async def stop() -> None:
        await conn.remove_listener(channel, callback)

    return stop


"#;

/// `pgc.py`: the connection type, the enums the modules use, and what
/// listeners need, if a query listens.
fn shared(enum_types: &[(QualifiedName, Vec<String>)], listens: bool) -> String {
    let mut out = super::generated_line("#") + "\nfrom __future__ import annotations\n\n";
    if listens {
        out.push_str("import collections.abc\n");
    }
    if !enum_types.is_empty() {
        out.push_str("import enum\n");
    }
    out.push_str("import typing\n\nimport asyncpg\n\n\n");
    out.push_str(
        "class Connection(typing.Protocol):\n    \
         \"\"\"Where queries run: an asyncpg connection, or a pool.\n\n    \
         A pool runs each call on a connection of its own, outside any transaction:\n    \
         for queries in one transaction, pass the connection that runs it.\n    \
         \"\"\"\n\n    \
         async def execute(self, query: str, *args: typing.Any) -> str: ...\n\n    \
         async def fetch(self, query: str, *args: typing.Any) -> list[asyncpg.Record]: ...\n\n    \
         async def fetchrow(\n        self, query: str, *args: typing.Any\n    ) -> asyncpg.Record | None: ...\n\n\n",
    );
    if listens {
        out.push_str(LISTEN);
    }
    for (name, labels) in enum_types {
        out.push_str(&format!(
            "class {}(enum.StrEnum):\n    \"\"\"The enum {name}.\"\"\"\n\n",
            enum_name(name)
        ));
        let members = unique(labels.iter().map(|l| enum_member(l)).collect());
        for (member, label) in members.iter().zip(labels) {
            out.push_str(&format!("    {member} = {label:?}\n"));
        }
        out.push_str("\n\n");
    }
    let mut out = out.trim_end().to_string();
    out.push('\n');
    out
}
