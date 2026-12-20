//! TypeScript code for node-postgres (pg): an async function per query, and
//! an interface per result row.
//!
//! Every value arrives as PostgreSQL's text (`pgc.types`), and the generated
//! code converts each column by its type, with the parsers of pgc.ts. pg's
//! own parsers are global, guess from type OIDs, and get dates, `int8` and
//! arrays of enums wrong; these are exact, and need nothing set up.

use pgc::query::{Analysis, Type};
use pgc::schema::QualifiedName;

use super::names::{camel, pascal, typescript_function, unique};
use super::source::{Kind, Query};

/// Prettier's default line length.
const WIDTH: usize = 80;

/// How a type is written, read and sent.
struct TsType {
    /// The type of a result column.
    name: String,
    /// The type a parameter takes: wider where a value converts exactly,
    /// as a `number` to `int8`.
    param: String,
    /// The function that reads the column's text.
    parser: String,
    /// The function that turns a parameter into what pg sends, if pg does
    /// not send it right itself.
    send: Option<&'static str>,
}

fn ts_type(ty: &Type) -> Result<TsType, String> {
    let of = |name: &str, parser: &str| TsType {
        name: name.into(),
        param: name.into(),
        parser: format!("pgc.{parser}"),
        send: None,
    };
    Ok(match ty {
        Type::Builtin(name) => match name.as_str() {
            "bool" => of("boolean", "bool"),
            "int2" | "int4" | "oid" | "float4" | "float8" => of("number", "number"),
            "int8" => TsType { param: "bigint | number".into(), ..of("bigint", "int8") },
            // Exact, as a string: a number would round it.
            "numeric" => TsType { param: "string | number".into(), ..of("string", "text") },
            "money" | "text" | "varchar" | "bpchar" | "char" | "name" | "xml" | "bit" | "varbit"
            | "tsvector" | "tsquery" | "regclass" | "regtype" | "uuid" | "inet" | "cidr" | "macaddr"
            | "macaddr8" | "time" | "timetz" | "interval" => of("string", "text"),
            // A Date would read it in the local time zone, and dates without
            // a time would shift a day: as PostgreSQL writes them.
            "timestamp" | "date" => of("string", "text"),
            "timestamptz" => of("Date", "timestamptz"),
            // pg would send an array as a PostgreSQL array, not as JSON.
            "json" | "jsonb" => TsType { send: Some("pgc.jsonParam"), ..of("unknown", "json") },
            "bytea" => of("Uint8Array", "bytea"),
            other => {
                return Err(format!("pgc has no TypeScript type for {other} yet; cast it, such as ::text"));
            }
        },
        Type::Enum { name, .. } => {
            let name = format!("pgc.{}", enum_name(name));
            TsType { parser: format!("pgc.text<{name}>"), ..of(&name, "text") }
        }
        Type::Array(element) => {
            let element = ts_type(element)?;
            let wrap = |t: &str| if t.contains(' ') { format!("({t})") } else { t.to_string() };
            TsType {
                name: format!("{}[]", wrap(&element.name)),
                param: format!("readonly {}[]", wrap(&element.param)),
                parser: format!("pgc.array({})", element.parser),
                send: None,
            }
        }
        Type::Extension(name) if name == "hstore" => {
            TsType { send: Some("pgc.hstoreParam"), ..of("Record<string, string | null>", "hstore") }
        }
        // Other extension types travel as text: citext, ltree and the like.
        Type::Extension(_) | Type::Other(_) | Type::Unknown => of("string", "text"),
        Type::Composite(name) => {
            return Err(format!(
                "pgc cannot return the composite type {name} yet; select its fields instead"
            ));
        }
    })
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

/// A template literal of the SQL.
fn template(sql: &str) -> String {
    let escaped = sql.replace('\\', "\\\\").replace('`', "\\`").replace("${", "\\${");
    format!("`{escaped}`")
}

/// A string literal, as JSON writes it, which TypeScript reads the same.
fn string(text: &str) -> String {
    serde_json::to_string(text).expect("a string")
}

/// A field or parameter name: TypeScript takes any identifier there, even
/// a reserved word.
fn field(name: &str) -> String {
    camel(name)
}

/// The queries of one query file, written as one TypeScript module.
pub struct File<'a> {
    /// The module's path: `["users"]` for users.sql, `["admin", "users"]`
    /// for admin/users.sql.
    pub module: Vec<String>,
    /// Each query, with its index among all the queries, for errors.
    pub queries: Vec<(usize, &'a Query, &'a Analysis)>,
}

/// The generated files, as paths and texts: `pgc.ts` with what the modules
/// share, and a module per query file.
pub fn generate(files: &[File]) -> Result<Vec<(String, String)>, (usize, String)> {
    let mut all_enums = Vec::new();
    let mut out = Vec::new();
    let mut listens = false;
    for file in files {
        let body = module_body(&file.queries, &mut all_enums, &mut listens)?;
        // From the root of the out directory: ./pgc.js, or ../pgc.js below it.
        let from = match file.module.len() {
            1 => "./pgc.js".to_string(),
            n => format!("{}pgc.js", "../".repeat(n - 1)),
        };
        let mut text = super::generated_line("//");
        text.push_str(&format!("\nimport * as pgc from \"{from}\";\n\n"));
        text.push_str(body.trim_end());
        text.push('\n');
        out.push((format!("{}.ts", file.module.join("/")), text));
    }
    out.insert(0, ("pgc.ts".into(), shared(&all_enums, listens)));
    Ok(out)
}

/// Lines of `items` between `open` and `close`: on one line if it fits
/// after `indent`, else one item a line, each followed by `separator`.
fn list(open: &str, items: &[String], close: &str, separator: &str, indent: usize) -> String {
    let inner = if separator == ";" { items.join("; ") } else { items.join(", ") };
    let padded = if open.ends_with('{') && !items.is_empty() { format!(" {inner} ") } else { inner };
    let line = format!("{open}{padded}{close}");
    if indent + line.len() <= WIDTH {
        return line;
    }
    let pad = " ".repeat(indent);
    let mut out = format!("{open}\n");
    for item in items {
        out.push_str(&format!("{pad}  {item}{separator}\n"));
    }
    out.push_str(&format!("{pad}{close}"));
    out
}

fn module_body(
    queries: &[(usize, &Query, &Analysis)],
    enum_types: &mut Vec<(QualifiedName, Vec<String>)>,
    listens: &mut bool,
) -> Result<String, (usize, String)> {
    let mut body = String::new();
    for &(index, query, analysis) in queries {
        let fail = |message: String| (index, message);
        let function = typescript_function(&query.name);
        if let Some(channel) = &query.channel {
            let mut doc: Vec<String> = query.doc.iter().map(|l| l.replace("*/", "*\\/")).collect();
            if !doc.is_empty() {
                doc.push(String::new());
            }
            doc.extend([
                format!("Listens on the channel {channel}, on client: a Client, or a PoolClient"),
                "kept out of the pool while it listens, as a Pool's connections are shared.".into(),
                "handle gets the payload of each notification. Returns stop, which stops".into(),
                "listening.".into(),
            ]);
            body.push_str("/**\n");
            for line in &doc {
                body.push_str(&if line.is_empty() { " *\n".to_string() } else { format!(" * {line}\n") });
            }
            body.push_str(" */\n");
            let line = format!(
                "export async function {function}(client: pgc.Listener, handle: pgc.Handler): Promise<pgc.Stop> {{"
            );
            if line.len() <= WIDTH {
                body.push_str(&line);
            } else {
                body.push_str(&format!(
                    "export async function {function}(\n  client: pgc.Listener,\n  handle: pgc.Handler,\n): Promise<pgc.Stop> {{"
                ));
            }
            body.push('\n');
            let args = ["client".to_string(), string(channel), "handle".to_string()];
            let line = format!("  return pgc.listen({});", args.join(", "));
            if line.len() <= WIDTH {
                body.push_str(&format!("{line}\n"));
            } else {
                body.push_str(&format!("  return pgc.listen(\n    {},\n  );\n", args.join(",\n    ")));
            }
            body.push_str("}\n\n");
            *listens = true;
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
                    field(&name.unwrap_or_else(|| format!("arg{}", i + 1)))
                })
                .collect(),
        );
        let mut arg_types = Vec::new();
        let mut values = Vec::new();
        for (param, name) in analysis.params.iter().zip(&param_names) {
            let ty = ts_type(&param.ty).map_err(|e| fail(format!("{name}: {e}")))?;
            let nullable = if param.nullable && ty.param != "unknown" { " | null" } else { "" };
            arg_types.push(format!("{name}: {}{nullable}", ty.param));
            values.push(match ty.send {
                Some(send) => format!("{send}(args.{name})"),
                None => format!("args.{name}"),
            });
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
        let field_names = unique(columns.iter().map(|c| field(&c.name)).collect());
        let mut fields = Vec::new();
        let mut reads = Vec::new();
        for (i, (column, name)) in columns.iter().zip(&field_names).enumerate() {
            let ty = ts_type(&column.ty).map_err(|e| fail(format!("column {}: {e}", column.name)))?;
            let value = format!("r[{i}]");
            if column.nullable {
                // `unknown` has null in it already.
                let name_type =
                    if ty.name == "unknown" { ty.name.clone() } else { format!("{} | null", ty.name) };
                fields.push((name.clone(), name_type));
                reads.push(format!("pgc.orNull({value}, {})", ty.parser));
            } else {
                fields.push((name.clone(), ty.name));
                reads.push(format!("{}({value})", ty.parser));
            }
        }
        // A `:one` query that may find no row returns null then, so a single
        // column that may be NULL needs a row around it, to tell the two apart.
        let ambiguous = query.kind == Kind::One && !analysis.one_row && columns[0].nullable;
        let single = columns.len() == 1 && !ambiguous;
        let row_interface = format!("{}Row", pascal(&query.name));
        let row_type = if single { fields[0].1.clone() } else { row_interface.clone() };

        if returns_rows && !single {
            body.push_str(&format!("export interface {row_interface} {{\n"));
            for (name, ty) in &fields {
                body.push_str(&format!("  {name}: {ty};\n"));
            }
            body.push_str("}\n\n");
        }

        let result = match query.kind {
            Kind::One if analysis.one_row => row_type.clone(),
            Kind::One => format!("{row_type} | null"),
            Kind::Many if row_type.contains(' ') => format!("({row_type})[]"),
            Kind::Many => format!("{row_type}[]"),
            Kind::Exec => "void".into(),
            Kind::ExecRows => "number".into(),
            Kind::Listen => unreachable!("listeners are written above"),
        };
        if !query.doc.is_empty() {
            let doc: Vec<String> = query.doc.iter().map(|l| l.replace("*/", "*\\/")).collect();
            if doc.len() == 1 {
                body.push_str(&format!("/** {} */\n", doc[0]));
            } else {
                body.push_str("/**\n");
                for line in &doc {
                    body.push_str(&if line.is_empty() { " *\n".to_string() } else { format!(" * {line}\n") });
                }
                body.push_str(" */\n");
            }
        }
        let mut params = vec!["db: pgc.Queryable".to_string()];
        if !arg_types.is_empty() {
            params.push(format!("args: {}", list("{", &arg_types, "}", ";", 2)));
        }
        let start = format!("export async function {function}(");
        let end = format!("): Promise<{result}> {{");
        let line = format!("{start}{}{end}", params.join(", "));
        if line.len() <= WIDTH && !line.contains('\n') {
            body.push_str(&line);
        } else {
            body.push_str(&start);
            body.push('\n');
            for param in &params {
                body.push_str(&format!("  {param},\n"));
            }
            body.push_str(&end);
        }
        body.push('\n');

        let values_line = format!("    values: [{}],", values.join(", "));
        let values = if values_line.len() <= WIDTH {
            values_line
        } else {
            let mut out = "    values: [\n".to_string();
            for value in &values {
                out.push_str(&format!("      {value},\n"));
            }
            out + "    ],"
        };
        let call = format!(
            "await db.query({{\n    text: {},\n{values}\n    rowMode: \"array\",\n    types: pgc.types,\n  }});\n",
            template(&query.sql),
        );
        // The row, built from `r`, at an indent.
        let build = |indent: usize| -> String {
            if single {
                return reads[0].clone();
            }
            let pad = " ".repeat(indent);
            let mut out = "{\n".to_string();
            for (name, read) in field_names.iter().zip(&reads) {
                out.push_str(&format!("{pad}  {name}: {read},\n"));
            }
            out.push_str(&format!("{pad}}}"));
            out
        };
        match query.kind {
            Kind::One => {
                body.push_str(&format!("  const {{ rows }} = {call}"));
                body.push_str("  const r = rows[0];\n  if (r === undefined) {\n");
                if analysis.one_row {
                    let message =
                        string(&format!("{} returned no row, though it always returns one", query.name));
                    let line = format!("    throw new Error({message});");
                    if line.len() <= WIDTH {
                        body.push_str(&format!("{line}\n"));
                    } else {
                        body.push_str(&format!("    throw new Error(\n      {message},\n    );\n"));
                    }
                } else {
                    body.push_str("    return null;\n");
                }
                body.push_str(&format!("  }}\n  return {};\n", build(2)));
            }
            Kind::Many => {
                body.push_str(&format!("  const {{ rows }} = {call}"));
                if single {
                    body.push_str(&format!("  return rows.map((r) => {});\n", build(2)));
                } else {
                    body.push_str(&format!("  return rows.map((r) => ({}));\n", build(2)));
                }
            }
            Kind::Exec => body.push_str(&format!("  {call}")),
            Kind::ExecRows => {
                body.push_str(&format!("  const {{ rowCount }} = {call}"));
                body.push_str("  return rowCount ?? 0;\n");
            }
            Kind::Listen => {}
        }
        body.push_str("}\n\n");
    }
    Ok(body)
}

/// What every pgc.ts has: the connection type, and the parsers.
const SHARED: &str = r#"/**
 * Where queries run: a Pool, a Client or a PoolClient of node-postgres (pg).
 * A Pool runs each call on a connection of its own, outside any transaction:
 * for queries in one transaction, pass the client that runs it.
 */
export interface Queryable {
  query(config: {
    text: string;
    values: unknown[];
    rowMode: "array";
    types: typeof types;
  }): Promise<{ rows: unknown[][]; rowCount: number | null }>;
}

/**
 * Every value arrives as PostgreSQL writes it, and the functions below read
 * it by its type: pg's own parsers are global, and guess from type OIDs.
 */
export const types = {
  getTypeParser: () => (value: unknown) => value,
};

export function text<T extends string = string>(value: unknown): T {
  return value as T;
}

export function number(value: unknown): number {
  return Number(value);
}

export function int8(value: unknown): bigint {
  return BigInt(value as string);
}

export function bool(value: unknown): boolean {
  return value === "t";
}

export function json(value: unknown): unknown {
  return JSON.parse(value as string);
}

export function bytea(value: unknown): Uint8Array {
  // Hex, as \x0102ff: PostgreSQL's default output.
  const hex = (value as string).slice(2);
  const bytes = new Uint8Array(hex.length / 2);
  for (let i = 0; i < bytes.length; i++) {
    bytes[i] = parseInt(hex.slice(i * 2, i * 2 + 2), 16);
  }
  return bytes;
}

const TIMESTAMPTZ =
  /^(\d{4,})-(\d\d)-(\d\d) (\d\d):(\d\d):(\d\d)(\.\d+)?([+-])(\d\d)(?::(\d\d))?(?::(\d\d))?( BC)?$/;

export function timestamptz(value: unknown): Date {
  const text = value as string;
  if (text === "infinity") {
    return new Date(8.64e15);
  }
  if (text === "-infinity") {
    return new Date(-8.64e15);
  }
  // Such as 2026-12-18 10:00:00.123456+01, with DateStyle ISO, the default.
  const m = TIMESTAMPTZ.exec(text);
  if (m === null) {
    throw new Error(
      `pgc cannot read the timestamptz ${text}: set DateStyle to ISO`,
    );
  }
  const n = (i: number) => Number(m[i] ?? 0);
  const year = m[12] === undefined ? n(1) : 1 - n(1);
  const ms = Math.floor(Number(m[7] ?? 0) * 1000);
  const offset = (n(9) * 3600 + n(10) * 60 + n(11)) * (m[8] === "-" ? -1 : 1);
  const date = new Date(0);
  date.setUTCFullYear(year, n(2) - 1, n(3));
  date.setUTCHours(n(4), n(5), n(6) - offset, ms);
  return date;
}

export function hstore(value: unknown): Record<string, string | null> {
  // Such as "a"=>"1", "b"=>NULL.
  const text = value as string;
  const out: Record<string, string | null> = {};
  let i = 0;
  const quoted = () => {
    let s = "";
    for (i++; text[i] !== '"'; i++) {
      if (text[i] === "\\") {
        i++;
      }
      s += text[i];
    }
    i++;
    return s;
  };
  while (i < text.length) {
    if (text[i] === " " || text[i] === ",") {
      i++;
      continue;
    }
    const key = quoted();
    i += 2;
    if (text.startsWith("NULL", i)) {
      out[key] = null;
      i += 4;
    } else {
      out[key] = quoted();
    }
  }
  return out;
}

/** Reads a PostgreSQL array, each element with `element`. */
export function array<T>(
  element: (text: string) => T,
): (value: unknown) => T[] {
  return (value) => {
    let text = value as string;
    // [0:1]={...}, when the array does not start at 1.
    if (text.startsWith("[")) {
      text = text.slice(text.indexOf("=") + 1);
    }
    let i = 0;
    const items = (): unknown[] => {
      const out: unknown[] = [];
      i++;
      if (text[i] === "}") {
        i++;
        return out;
      }
      for (;;) {
        if (text[i] === "{") {
          out.push(items());
        } else if (text[i] === '"') {
          let s = "";
          for (i++; text[i] !== '"'; i++) {
            if (text[i] === "\\") {
              i++;
            }
            s += text[i];
          }
          i++;
          out.push(element(s));
        } else {
          let end = i;
          while (text[end] !== "," && text[end] !== "}") {
            end++;
          }
          const s = text.slice(i, end);
          i = end;
          out.push(s === "NULL" ? null : element(s));
        }
        if (text[i++] === "}") {
          return out;
        }
      }
    };
    return items() as T[];
  };
}

export function orNull<T>(
  value: unknown,
  read: (value: string) => T,
): T | null {
  return value === null ? null : read(value as string);
}

/** JSON as text: pg would send an array as a PostgreSQL array. */
export function jsonParam(value: unknown): string | null {
  return value === null || value === undefined ? null : JSON.stringify(value);
}

export function hstoreParam(
  value: Record<string, string | null> | null,
): string | null {
  if (value === null) {
    return null;
  }
  const quote = (s: string) => `"${s.replace(/["\\]/g, "\\$&")}"`;
  return Object.entries(value)
    .map(([k, v]) => `${quote(k)}=>${v === null ? "NULL" : quote(v)}`)
    .join(", ");
}
"#;

/// What pgc.ts has for listeners.
const LISTEN: &str = r#"
/** A notification, as pg gives it. */
export interface Notification {
  channel: string;
  payload?: string | undefined;
}

/**
 * A connection that listens: a Client, or a PoolClient kept out of the pool
 * while it listens. A Pool's connections are shared.
 */
export interface Listener {
  query(text: string): Promise<unknown>;
  on(event: "notification", listener: (message: Notification) => void): unknown;
  off(
    event: "notification",
    listener: (message: Notification) => void,
  ): unknown;
}

/** What a listener calls with the payload of each notification. */
export type Handler = (payload: string) => void;

/** What stops a listener. */
export type Stop = () => Promise<void>;

/** Calls handle with the payload of each notification on channel. */
export async function listen(
  client: Listener,
  channel: string,
  handle: Handler,
): Promise<Stop> {
  const name = `"${channel.replaceAll('"', '""')}"`;
  const listener = (message: Notification) => {
    if (message.channel === channel) {
      handle(message.payload ?? "");
    }
  };
  client.on("notification", listener);
  try {
    await client.query(`listen ${name}`);
  } catch (error) {
    client.off("notification", listener);
    throw error;
  }
  return async () => {
    client.off("notification", listener);
    await client.query(`unlisten ${name}`);
  };
}
"#;

/// `pgc.ts`: the connection type, the parsers, the enums the modules use,
/// and what listeners need, if a query listens.
fn shared(enum_types: &[(QualifiedName, Vec<String>)], listens: bool) -> String {
    let mut out = super::generated_line("//") + "\n" + SHARED;
    if listens {
        out.push_str(LISTEN);
    }
    for (name, labels) in enum_types {
        let members: Vec<String> = labels.iter().map(|l| string(l)).collect();
        let line = format!("export type {} = {};", enum_name(name), members.join(" | "));
        out.push_str(&format!("\n/** The enum {name}. */\n"));
        if line.len() <= WIDTH {
            out.push_str(&line);
            out.push('\n');
        } else {
            out.push_str(&format!("export type {} =\n", enum_name(name)));
            for member in &members {
                out.push_str(&format!("  | {member}\n"));
            }
            let trimmed = out.trim_end().to_string();
            out = trimmed + ";\n";
        }
    }
    out
}
