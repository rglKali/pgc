//! A PostgreSQL parser for DDL and DML, following the PostgreSQL 18 grammar.
//!
//! ```
//! use pgc::ast::StatementKind;
//!
//! let statements = pgc::parse("CREATE TABLE users (id bigint PRIMARY KEY, name text)")?;
//! let StatementKind::CreateTable(table) = &statements[0].kind else { panic!() };
//! assert_eq!(table.name.name(), "users");
//! assert_eq!(table.elements.len(), 2);
//! # Ok::<(), pgc::ParseError>(())
//! ```

pub mod ast;
mod error;
pub mod format;
mod keywords;
mod lexer;
pub mod lint;
mod parser;
pub mod plpgsql;
mod power;
mod printer;
pub mod query;
pub mod schema;
pub mod suggest;

pub use error::{ErrorKind, ParseError};

/// Parses a script of semicolon-separated statements.
pub fn parse(sql: &str) -> Result<Vec<ast::Statement>, ParseError> {
    parser::Parser::new(sql)?.parse_script()
}

/// Writes a script that `parse` turns back into the same statements.
pub fn to_sql(statements: &[ast::Statement]) -> String {
    statements.iter().map(|statement| format!("{statement};\n")).collect()
}

/// Parses a single standalone expression.
pub fn parse_expr(sql: &str) -> Result<ast::Expr, ParseError> {
    parser::Parser::new(sql)?.parse_standalone_expr()
}
