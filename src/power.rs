//! Binding powers of operators, from the precedence table in PostgreSQL's
//! `gram.y`. Shared by the parser and the printer.

pub const LOWEST: u8 = 0;
pub const OR: u8 = 1;
pub const AND: u8 = 2;
pub const NOT: u8 = 3;
pub const IS: u8 = 4;
pub const COMPARISON: u8 = 5;
/// `BETWEEN`, `IN`, `LIKE`, `ILIKE`, `SIMILAR`
pub const PATTERN: u8 = 6;
/// Every operator not listed separately.
pub const OTHER: u8 = 7;
pub const ADD: u8 = 8;
pub const MULTIPLY: u8 = 9;
pub const POWER: u8 = 10;
pub const AT: u8 = 11;
pub const COLLATE: u8 = 12;
pub const SIGN: u8 = 13;
pub const CAST: u8 = 14;

/// The power of an infix operator that is not schema-qualified.
pub fn of_operator(symbol: &str) -> u8 {
    match symbol {
        "<" | ">" | "=" | "<=" | ">=" | "<>" => COMPARISON,
        "+" | "-" => ADD,
        "*" | "/" | "%" => MULTIPLY,
        "^" => POWER,
        _ => OTHER,
    }
}
