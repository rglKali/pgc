//! Turns the syntax tree back into SQL, through `Display`.
//!
//! The output parses to an equal tree. Everything is printed on one line,
//! except for the bodies of `CREATE TABLE` and composite types.

mod ddl;
mod dml;
mod expr;
mod query;

use std::fmt::{self, Display, Formatter};

use crate::ast::*;
use crate::keywords::{Category, Keyword};

// --------------------------------------------------------------------- helpers

/// Items separated by commas.
struct List<'a, T>(&'a [T]);

impl<T: Display> Display for List<'_, T> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        separated(f, self.0, ", ")
    }
}

/// A quoted string literal.
struct Quoted<'a>(&'a str);

impl Display for Quoted<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "'{}'", self.0.replace('\'', "''"))
    }
}

/// A dollar-quoted string literal, for code.
struct DollarQuoted<'a>(&'a str);

impl Display for DollarQuoted<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let mut tag = String::from("$$");
        let mut attempt = 0;
        // Appending `$` covers a body whose end would run into the closing tag.
        while format!("{}$", self.0).contains(&tag) {
            attempt += 1;
            tag = format!("$body{attempt}$");
        }
        write!(f, "{tag}{}{tag}", self.0)
    }
}

fn separated<T: Display>(f: &mut Formatter<'_>, items: &[T], separator: &str) -> fmt::Result {
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            f.write_str(separator)?;
        }
        write!(f, "{item}")?;
    }
    Ok(())
}

/// Writes `text` if the condition holds.
fn flag(f: &mut Formatter<'_>, condition: bool, text: &str) -> fmt::Result {
    if condition { f.write_str(text) } else { Ok(()) }
}

/// Writes the prefix and the value, if there is one.
fn clause<T: Display>(f: &mut Formatter<'_>, prefix: &str, value: &Option<T>) -> fmt::Result {
    match value {
        Some(value) => write!(f, "{prefix}{value}"),
        None => Ok(()),
    }
}

/// Writes the prefix and the comma-separated items, if there are any.
fn list_clause<T: Display>(f: &mut Formatter<'_>, prefix: &str, items: &[T]) -> fmt::Result {
    if items.is_empty() { Ok(()) } else { write!(f, "{prefix}{}", List(items)) }
}

/// Like `list_clause`, with parentheses around the items.
fn paren_clause<T: Display>(f: &mut Formatter<'_>, prefix: &str, items: &[T]) -> fmt::Result {
    if items.is_empty() { Ok(()) } else { write!(f, "{prefix}({})", List(items)) }
}

// ----------------------------------------------------------------------- names

/// Whether the name can be written without quotes, if it is not a keyword.
fn is_plain_word(name: &str) -> bool {
    let starts_well = name.starts_with(|c: char| c.is_ascii_lowercase() || c == '_');
    starts_well && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_$".contains(c))
}

/// Writes an identifier, unquoted if it is a plain word and not a keyword
/// outside of the allowed categories.
fn write_ident(f: &mut Formatter<'_>, name: &str, allowed: &[Category]) -> fmt::Result {
    let allowed = Keyword::lookup(name).is_none_or(|k| allowed.contains(&k.category()));
    if allowed && is_plain_word(name) {
        f.write_str(name)
    } else {
        write!(f, "\"{}\"", name.replace('"', "\"\""))
    }
}

impl Display for Ident {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write_ident(f, &self.name, &[Category::Unreserved])
    }
}

impl Display for ObjectName {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        separated(f, &self.0, ".")
    }
}

/// A function name, which follows different keyword rules than other names.
struct FunctionName<'a>(&'a ObjectName);

impl Display for FunctionName<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match &self.0.0[..] {
            [name] => write_ident(f, &name.name, &[Category::Unreserved, Category::TypeFuncName]),
            // Mostly calls that were written with special syntax, such as
            // `pg_catalog.position`. Any keyword is fine after a dot.
            [schema, name] if *schema == "pg_catalog" => {
                f.write_str("pg_catalog.")?;
                let any =
                    [Category::Unreserved, Category::ColumnName, Category::TypeFuncName, Category::Reserved];
                write_ident(f, &name.name, &any)
            }
            _ => self.0.fmt(f),
        }
    }
}

// ------------------------------------------------------------------ statements

impl Display for Statement {
    /// Does not include a terminating semicolon.
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        self.kind.fmt(f)
    }
}

impl Display for StatementKind {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            StatementKind::Query(x) => x.fmt(f),
            StatementKind::Insert(x) => x.fmt(f),
            StatementKind::Update(x) => x.fmt(f),
            StatementKind::Delete(x) => x.fmt(f),
            StatementKind::Merge(x) => x.fmt(f),
            StatementKind::Truncate(x) => x.fmt(f),
            StatementKind::CreateSchema(x) => x.fmt(f),
            StatementKind::CreateTable(x) => x.fmt(f),
            StatementKind::CreateTableAs(x) => x.fmt(f),
            StatementKind::CreateIndex(x) => x.fmt(f),
            StatementKind::CreateView(x) => x.fmt(f),
            StatementKind::CreateMaterializedView(x) => x.fmt(f),
            StatementKind::CreateSequence(x) => x.fmt(f),
            StatementKind::CreateType(x) => x.fmt(f),
            StatementKind::CreateDomain(x) => x.fmt(f),
            StatementKind::CreateExtension(x) => x.fmt(f),
            StatementKind::CreateFunction(x) => x.fmt(f),
            StatementKind::CreateTrigger(x) => x.fmt(f),
            StatementKind::CreatePolicy(x) => x.fmt(f),
            StatementKind::AlterTable(x) => x.fmt(f),
            StatementKind::AlterSequence(x) => x.fmt(f),
            StatementKind::AlterType(x) => x.fmt(f),
            StatementKind::AlterDomain(x) => x.fmt(f),
            StatementKind::AlterPolicy(x) => x.fmt(f),
            StatementKind::AlterObject(x) => x.fmt(f),
            StatementKind::Drop(x) => x.fmt(f),
            StatementKind::Comment(x) => x.fmt(f),
            StatementKind::Grant(x) => x.fmt(f),
            StatementKind::Revoke(x) => x.fmt(f),
            StatementKind::AlterDefaultPrivileges(x) => x.fmt(f),
            StatementKind::Notify(x) => {
                write!(f, "NOTIFY {}", x.channel)?;
                match &x.payload {
                    Some(payload) => write!(f, ", {}", Literal::String(payload.clone())),
                    None => Ok(()),
                }
            }
            StatementKind::Listen(channel) => write!(f, "LISTEN {channel}"),
            StatementKind::Unlisten(Some(channel)) => write!(f, "UNLISTEN {channel}"),
            StatementKind::Unlisten(None) => f.write_str("UNLISTEN *"),
            StatementKind::Set(x) => write!(f, "SET {x}"),
            StatementKind::Do(x) => x.fmt(f),
            StatementKind::Begin => f.write_str("BEGIN"),
            StatementKind::Commit => f.write_str("COMMIT"),
            StatementKind::Rollback => f.write_str("ROLLBACK"),
        }
    }
}

/// The part after `SET`.
impl Display for SetVariable {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        flag(f, self.local, "LOCAL ")?;
        write!(f, "{} = ", self.name)?;
        if self.values.is_empty() {
            return f.write_str("DEFAULT");
        }
        for (i, value) in self.values.iter().enumerate() {
            if i > 0 {
                f.write_str(", ")?;
            }
            match value {
                // A word reads the same as a string here, as in `search_path = public`.
                Literal::String(word) if is_set_word(word) => f.write_str(word)?,
                other => other.fmt(f)?,
            }
        }
        Ok(())
    }
}

/// Whether a `SET` value can be written as a bare word.
fn is_set_word(word: &str) -> bool {
    let category = Keyword::lookup(word).map(|k| k.category());
    let allowed =
        matches!(category, None | Some(Category::Unreserved | Category::ColumnName | Category::TypeFuncName))
            || matches!(word, "true" | "false" | "on");
    allowed && is_plain_word(word)
}

impl Display for DoBlock {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str("DO ")?;
        if let Some(language) = &self.language {
            write!(f, "LANGUAGE {language} ")?;
        }
        DollarQuoted(&self.body).fmt(f)
    }
}
