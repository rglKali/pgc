//! A recursive descent parser; expressions use precedence climbing.

mod alter;
mod ddl;
mod dml;
mod expr;
mod query;
mod types;

use crate::ast::*;
use crate::error::{ErrorKind, ParseError, Result};
use crate::keywords::{Category, Keyword as K};
use crate::lexer::{Token, TokenKind as T, tokenize};

/// Nesting limit that keeps hostile input from overflowing the stack. At this
/// depth, debug builds still fit in the 2 MiB that Rust gives to new threads.
const MAX_DEPTH: usize = 80;

pub(crate) struct Parser<'a> {
    source: &'a str,
    /// Ends with `Eof`.
    tokens: Vec<Token>,
    pos: usize,
    /// For each `(` token, the index of the matching `)`.
    closing: Vec<usize>,
    depth: usize,
    /// What each word token turned out to be.
    pub(crate) roles: Vec<WordRole>,
}

/// What a word is in the statement: keywords can also be names, as in
/// `SELECT name FROM t`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WordRole {
    Keyword,
    Name,
    /// A name, or a keyword such as `INTEGER`, that is part of a data type.
    Type,
    /// The name of a function, just before its `(`.
    Function,
}

/// Something a single token can be compared with: a keyword, a token kind, or
/// the text of an operator.
trait Pattern {
    fn matches(&self, token: &T) -> bool;
    fn describe(&self) -> String;
}

impl Pattern for K {
    fn matches(&self, token: &T) -> bool {
        matches!(token, T::Keyword(k) if k == self)
    }
    fn describe(&self) -> String {
        self.as_str().to_uppercase()
    }
}

impl Pattern for T {
    fn matches(&self, token: &T) -> bool {
        token == self
    }
    fn describe(&self) -> String {
        let text = match self {
            T::LParen => "(",
            T::RParen => ")",
            T::LBracket => "[",
            T::RBracket => "]",
            T::Comma => ",",
            T::Semicolon => ";",
            T::Dot => ".",
            T::Colon => ":",
            T::Cast => "::",
            T::Assign => ":=",
            T::Arrow => "=>",
            T::Eof => return "end of input".into(),
            _ => return "a different token".into(),
        };
        format!("`{text}`")
    }
}

impl Pattern for &str {
    fn matches(&self, token: &T) -> bool {
        matches!(token, T::Op(op) if op == self)
    }
    fn describe(&self) -> String {
        format!("`{self}`")
    }
}

/// Statements, with the tokens of the source and the role of each.
pub(crate) fn parse_with_roles(source: &str) -> Result<(Vec<Statement>, Vec<Token>, Vec<WordRole>)> {
    let mut parser = Parser::new(source)?;
    let statements = parser.parse_script()?;
    Ok((statements, parser.tokens, parser.roles))
}

/// One statement that is all of `source`, without a `;`: the SQL in
/// PL/pgSQL bodies.
pub(crate) fn parse_one_statement(source: &str) -> Result<Statement> {
    let mut parser = Parser::new(source)?;
    let statement = parser.parse_statement()?;
    parser.expect_end()?;
    Ok(statement)
}

/// One data type that is all of `source`: PL/pgSQL declarations.
pub(crate) fn parse_one_type(source: &str) -> Result<DataType> {
    let mut parser = Parser::new(source)?;
    let data_type = parser.parse_data_type()?;
    parser.expect_end()?;
    Ok(data_type)
}

impl<'a> Parser<'a> {
    pub fn new(source: &'a str) -> Result<Self> {
        let tokens = tokenize(source)?;
        let mut closing = vec![usize::MAX; tokens.len()];
        let mut open = Vec::new();
        for (i, token) in tokens.iter().enumerate() {
            match token.kind {
                T::LParen => open.push(i),
                T::RParen => {
                    if let Some(start) = open.pop() {
                        closing[start] = i;
                    }
                }
                _ => {}
            }
        }
        let roles = tokens
            .iter()
            .map(|t| if matches!(t.kind, T::Ident(_)) { WordRole::Name } else { WordRole::Keyword })
            .collect();
        Ok(Parser { source, tokens, pos: 0, closing, depth: 0, roles })
    }

    pub fn parse_script(&mut self) -> Result<Vec<Statement>> {
        let mut statements = Vec::new();
        loop {
            while self.eat(T::Semicolon) {}
            if self.at(T::Eof) {
                return Ok(statements);
            }
            statements.push(self.parse_statement()?);
            if !self.at(T::Semicolon) && !self.at(T::Eof) {
                return self.unexpected("`;`");
            }
        }
    }

    pub fn parse_standalone_expr(&mut self) -> Result<Expr> {
        let expr = self.parse_expr()?;
        self.expect(T::Eof)?;
        Ok(expr)
    }

    // ------------------------------------------------------------ statements

    fn parse_statement(&mut self) -> Result<Statement> {
        let start = self.start();
        let kind = self.nested(Self::parse_statement_kind)?;
        Ok(Statement { kind, span: self.span_from(start) })
    }

    fn parse_statement_kind(&mut self) -> Result<StatementKind> {
        let T::Keyword(keyword) = *self.peek() else {
            if self.at(T::LParen) {
                return self.parse_dml();
            }
            return self.unexpected("a statement");
        };
        match keyword {
            K::Select | K::Values | K::Table | K::With | K::Insert | K::Update | K::Delete | K::Merge => {
                self.parse_dml()
            }
            K::Truncate => self.parse_truncate(),
            K::Create => self.parse_create(),
            K::Alter => self.parse_alter(),
            K::Drop => self.parse_drop(),
            K::Comment => self.parse_comment(),
            K::Grant => Ok(StatementKind::Grant(self.parse_grant(false)?)),
            K::Revoke => Ok(StatementKind::Revoke(self.parse_revoke(false)?)),
            K::Set => {
                self.bump();
                Ok(StatementKind::Set(self.parse_set_variable()?))
            }
            K::Reset => {
                self.bump();
                Ok(StatementKind::Set(self.parse_reset()?))
            }
            K::Do => self.parse_do(),
            K::Notify => {
                self.bump();
                let channel = self.parse_col_id()?;
                let payload = if self.eat(T::Comma) { Some(self.parse_string()?) } else { None };
                Ok(StatementKind::Notify(Notify { channel, payload }))
            }
            K::Listen => {
                self.bump();
                Ok(StatementKind::Listen(self.parse_col_id()?))
            }
            K::Unlisten => {
                self.bump();
                if self.eat("*") {
                    Ok(StatementKind::Unlisten(None))
                } else {
                    Ok(StatementKind::Unlisten(Some(self.parse_col_id()?)))
                }
            }
            K::Begin | K::Commit | K::End | K::Rollback | K::Abort => {
                self.bump();
                let _ = self.eat(K::Work) || self.eat(K::Transaction);
                self.end_of_transaction_statement()?;
                Ok(match keyword {
                    K::Begin => StatementKind::Begin,
                    K::Commit | K::End => StatementKind::Commit,
                    _ => StatementKind::Rollback,
                })
            }
            K::Start => {
                self.bump();
                self.expect(K::Transaction)?;
                self.end_of_transaction_statement()?;
                Ok(StatementKind::Begin)
            }
            _ if keyword.category() == Category::Unreserved || matches!(keyword, K::Analyze | K::Fetch) => {
                self.unsupported(format!("{} statements", keyword.describe()))
            }
            _ => self.unexpected("a statement"),
        }
    }

    fn end_of_transaction_statement(&self) -> Result<()> {
        if self.at(T::Semicolon) || self.at(T::Eof) {
            return Ok(());
        }
        self.unsupported("transaction options")
    }

    /// After `SET`.
    fn parse_set_variable(&mut self) -> Result<SetVariable> {
        if matches!(self.nth(1), T::Keyword(K::Authorization | K::Characteristics))
            || self.at(K::Transaction)
            || self.at(K::Constraints)
            || self.at_all(&[K::Local, K::Session])
            || self.at_all(&[K::Xml, K::Option])
        {
            return self.unsupported("this form of SET");
        }
        let local = self.eat(K::Local);
        if !local {
            self.eat(K::Session);
        }
        let start = self.start();
        if self.eat_all(&[K::Time, K::Zone]) {
            let name = ObjectName(vec![Ident { name: "timezone".into(), span: self.span_from(start) }]);
            let values = if self.eat(K::Default) || self.eat(K::Local) {
                vec![]
            } else {
                vec![self.parse_set_value()?]
            };
            return Ok(SetVariable { local, name, values });
        }
        if self.at(K::Role) && !matches!(self.nth(1), T::Keyword(K::To)) && !self.nth_at(1, "=") {
            let name = ObjectName(vec![self.parse_col_id()?]);
            return Ok(SetVariable { local, name, values: vec![self.parse_set_value()?] });
        }
        let name = self.parse_object_name()?;
        if !self.eat("=") {
            self.expect(K::To)?;
        }
        let values = if self.eat(K::Default) { vec![] } else { self.comma_separated(Self::parse_set_value)? };
        Ok(SetVariable { local, name, values })
    }

    /// `RESET name`, which is `SET name TO DEFAULT`.
    fn parse_reset(&mut self) -> Result<SetVariable> {
        if self.at(K::All) || self.at_all(&[K::Session, K::Authorization]) {
            return self.unsupported("this form of RESET");
        }
        let start = self.start();
        let name = if self.eat_all(&[K::Time, K::Zone]) {
            ObjectName(vec![Ident { name: "timezone".into(), span: self.span_from(start) }])
        } else {
            self.parse_object_name()?
        };
        Ok(SetVariable { local: false, name, values: vec![] })
    }

    fn parse_set_value(&mut self) -> Result<Literal> {
        match self.peek().clone() {
            T::String(value) => {
                self.bump();
                Ok(Literal::String(value))
            }
            T::Keyword(k @ (K::True | K::False | K::On)) => {
                self.bump();
                Ok(Literal::String(k.as_str().into()))
            }
            T::Ident(_) | T::Keyword(_) => Ok(Literal::String(self.parse_non_reserved()?.name)),
            _ => self.parse_signed_number(),
        }
    }

    fn parse_do(&mut self) -> Result<StatementKind> {
        self.expect(K::Do)?;
        let mut language = None;
        let mut body = None;
        loop {
            if language.is_none() && self.eat(K::Language) {
                language = Some(self.parse_word_or_string()?);
            } else if body.is_none() && matches!(self.peek(), T::String(_)) {
                body = Some(self.parse_string()?);
            } else {
                break;
            }
        }
        match body {
            Some(body) => Ok(StatementKind::Do(DoBlock { language, body })),
            None => self.unexpected("a code string"),
        }
    }

    // ------------------------------------------------------- token navigation

    fn peek(&self) -> &T {
        self.nth(0)
    }

    fn nth(&self, n: usize) -> &T {
        // The last token is always `Eof`.
        &self.tokens[(self.pos + n).min(self.tokens.len() - 1)].kind
    }

    fn bump(&mut self) {
        if self.pos < self.tokens.len() - 1 {
            self.pos += 1;
        }
    }

    fn at(&self, pattern: impl Pattern) -> bool {
        pattern.matches(self.peek())
    }

    fn nth_at(&self, n: usize, pattern: impl Pattern) -> bool {
        pattern.matches(self.nth(n))
    }

    fn at_all(&self, keywords: &[K]) -> bool {
        keywords.iter().enumerate().all(|(i, k)| self.nth_at(i, *k))
    }

    fn eat(&mut self, pattern: impl Pattern) -> bool {
        let found = self.at(pattern);
        if found {
            self.bump();
        }
        found
    }

    /// Consumes the whole keyword sequence, or nothing.
    fn eat_all(&mut self, keywords: &[K]) -> bool {
        let found = self.at_all(keywords);
        if found {
            self.pos += keywords.len();
        }
        found
    }

    fn expect(&mut self, pattern: impl Pattern) -> Result<()> {
        if pattern.matches(self.peek()) {
            self.bump();
            Ok(())
        } else {
            self.unexpected(&pattern.describe())
        }
    }

    fn expect_all(&mut self, keywords: &[K]) -> Result<()> {
        keywords.iter().try_for_each(|k| self.expect(*k))
    }

    /// Matches a word that may or may not be a keyword.
    fn at_word(&self, word: &str) -> bool {
        match self.peek() {
            T::Ident(name) => name == word,
            T::Keyword(k) => k.as_str() == word,
            _ => false,
        }
    }

    fn eat_word(&mut self, word: &str) -> bool {
        let found = self.at_word(word);
        if found {
            self.bump();
        }
        found
    }

    /// Marks the token before the next one, a `(`, as a function name.
    fn mark_function(&mut self) {
        if self.pos > 0 && self.at(T::LParen) {
            self.roles[self.pos - 1] = WordRole::Function;
        }
    }

    /// Marks the tokens from `from` up to the next one as a data type.
    fn mark_type(&mut self, from: usize) {
        for i in from..self.pos {
            if matches!(self.tokens[i].kind, T::Keyword(_) | T::Ident(_)) {
                self.roles[i] = WordRole::Type;
            }
        }
    }

    /// Start offset of the next token.
    fn start(&self) -> usize {
        self.tokens[self.pos].span.start
    }

    fn span_from(&self, start: usize) -> Span {
        let end = if self.pos == 0 { start } else { self.tokens[self.pos - 1].span.end };
        Span { start, end: end.max(start) }
    }

    // ----------------------------------------------------------------- errors

    fn fail<V>(&self, kind: ErrorKind, message: impl Into<String>) -> Result<V> {
        Err(ParseError::new(kind, message, self.source, self.start()))
    }

    fn expect_end(&self) -> Result<()> {
        if self.at(T::Eof) { Ok(()) } else { self.unexpected("end of input") }
    }

    fn unexpected<V>(&self, expected: &str) -> Result<V> {
        let span = self.tokens[self.pos].span;
        if self.at(T::Eof) {
            return self.fail(ErrorKind::Syntax, format!("expected {expected}, found end of input"));
        }
        let mut found: String = self.source[span.start..span.end].chars().take(40).collect();
        if found.len() < span.end - span.start {
            found.push_str("...");
        }
        self.fail(ErrorKind::Syntax, format!("expected {expected}, found `{found}`"))
    }

    fn unsupported<V>(&self, what: impl AsRef<str>) -> Result<V> {
        self.fail(ErrorKind::Unsupported, format!("{} not supported yet", what.as_ref()))
    }

    // ------------------------------------------------------------ combinators

    /// Runs a parser that can end up calling itself.
    fn nested<V>(&mut self, parse: impl FnOnce(&mut Self) -> Result<V>) -> Result<V> {
        if self.depth >= MAX_DEPTH {
            return self.fail(ErrorKind::Unsupported, "nesting too deep");
        }
        self.depth += 1;
        let result = parse(self);
        self.depth -= 1;
        result
    }

    fn comma_separated<V>(&mut self, mut parse: impl FnMut(&mut Self) -> Result<V>) -> Result<Vec<V>> {
        let mut items = vec![parse(self)?];
        while self.eat(T::Comma) {
            items.push(parse(self)?);
        }
        Ok(items)
    }

    fn parenthesized<V>(&mut self, parse: impl FnOnce(&mut Self) -> Result<V>) -> Result<V> {
        self.expect(T::LParen)?;
        let value = parse(self)?;
        self.expect(T::RParen)?;
        Ok(value)
    }

    /// `(a, b, ...)` with at least one item.
    fn paren_list<V>(&mut self, parse: impl FnMut(&mut Self) -> Result<V>) -> Result<Vec<V>> {
        self.parenthesized(|p| p.comma_separated(parse))
    }

    /// Like `paren_list`, or an empty list if there is no `(`.
    fn opt_paren_list<V>(&mut self, parse: impl FnMut(&mut Self) -> Result<V>) -> Result<Vec<V>> {
        if self.at(T::LParen) { self.paren_list(parse) } else { Ok(vec![]) }
    }

    // ------------------------------------------------------------------ names

    /// Whether the nth token is an identifier or a keyword allowed as one.
    fn nth_is_name(&self, n: usize, allowed: &[Category]) -> bool {
        match self.nth(n) {
            T::Ident(_) => true,
            T::Keyword(k) => allowed.contains(&k.category()),
            _ => false,
        }
    }

    fn parse_name(&mut self, allowed: &[Category]) -> Result<Ident> {
        if !self.nth_is_name(0, allowed) {
            return self.unexpected("an identifier");
        }
        let name = match self.peek() {
            T::Ident(name) => name.clone(),
            T::Keyword(k) => k.as_str().into(),
            _ => unreachable!("checked by nth_is_name"),
        };
        let span = self.tokens[self.pos].span;
        self.roles[self.pos] = WordRole::Name;
        self.bump();
        Ok(Ident { name, span })
    }

    fn nth_is_col_id(&self, n: usize) -> bool {
        self.nth_is_name(n, COL_ID)
    }

    /// A column or table name.
    fn parse_col_id(&mut self) -> Result<Ident> {
        self.parse_name(COL_ID)
    }

    /// Any word, as allowed after `AS` and `.`.
    fn parse_label(&mut self) -> Result<Ident> {
        self.parse_name(LABEL)
    }

    fn parse_non_reserved(&mut self) -> Result<Ident> {
        self.parse_name(NON_RESERVED)
    }

    fn parse_object_name(&mut self) -> Result<ObjectName> {
        let first = self.parse_col_id()?;
        self.parse_name_rest(first)
    }

    fn parse_name_rest(&mut self, first: Ident) -> Result<ObjectName> {
        let mut parts = vec![first];
        while self.eat(T::Dot) {
            parts.push(self.parse_label()?);
        }
        Ok(ObjectName(parts))
    }

    fn parse_column_list(&mut self) -> Result<Vec<Ident>> {
        self.paren_list(Self::parse_col_id)
    }

    fn opt_column_list(&mut self) -> Result<Vec<Ident>> {
        self.opt_paren_list(Self::parse_col_id)
    }

    fn parse_role(&mut self) -> Result<Role> {
        for (keyword, role) in [
            (K::CurrentUser, Role::CurrentUser),
            (K::CurrentRole, Role::CurrentRole),
            (K::SessionUser, Role::SessionUser),
        ] {
            if self.eat(keyword) {
                return Ok(role);
            }
        }
        if self.at(K::None) {
            return self.unexpected("a role name");
        }
        let name = self.parse_non_reserved()?;
        Ok(if name == "public" { Role::Public } else { Role::Name(name) })
    }

    // --------------------------------------------------------------- literals

    fn parse_string(&mut self) -> Result<String> {
        let T::String(value) = self.peek() else {
            return self.unexpected("a string");
        };
        let value = value.clone();
        self.bump();
        Ok(value)
    }

    /// Language names and the like can be given either way.
    fn parse_word_or_string(&mut self) -> Result<Ident> {
        if !matches!(self.peek(), T::String(_)) {
            return self.parse_non_reserved();
        }
        let span = self.tokens[self.pos].span;
        Ok(Ident { name: self.parse_string()?, span })
    }

    fn parse_signed_number(&mut self) -> Result<Literal> {
        let negative = self.eat("-");
        if !negative {
            self.eat("+");
        }
        let literal = match self.peek() {
            T::Integer(value) => Literal::Integer(if negative { -value } else { *value }),
            T::Number(text) if negative => {
                // i64::MIN has no positive counterpart, so it arrives here.
                let text = format!("-{text}");
                text.parse().map_or(Literal::Number(text), Literal::Integer)
            }
            T::Number(text) => Literal::Number(text.clone()),
            _ => return self.unexpected("a number"),
        };
        self.bump();
        Ok(literal)
    }

    fn parse_signed_integer(&mut self) -> Result<i64> {
        let pos = self.pos;
        match self.parse_signed_number()? {
            Literal::Integer(value) => Ok(value),
            _ => {
                self.pos = pos;
                self.unexpected("a 64-bit integer")
            }
        }
    }
}

const COL_ID: &[Category] = &[Category::Unreserved, Category::ColumnName];
const TYPE_FUNC_NAME: &[Category] = &[Category::Unreserved, Category::TypeFuncName];
const NON_RESERVED: &[Category] = &[Category::Unreserved, Category::ColumnName, Category::TypeFuncName];
const LABEL: &[Category] =
    &[Category::Unreserved, Category::ColumnName, Category::TypeFuncName, Category::Reserved];
