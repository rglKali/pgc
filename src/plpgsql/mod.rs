//! PL/pgSQL, the language of most functions that triggers call: the body of
//! a function read into blocks and statements, as PostgreSQL's `pl_gram.y`
//! reads it. The SQL inside (expressions and queries) is kept as ranges of
//! the body; [`check`] parses and analyses it against the schema.
//!
//! ```
//! let body = "begin new.updated_at := now(); return new; end";
//! let block = pgc::plpgsql::parse(body).unwrap();
//! assert_eq!(block.body.len(), 2);
//! ```

mod check;

pub use check::{Finding, Severity, check};

use crate::ast::{FunctionBody, Span, StatementKind as SqlStatementKind};
use crate::lexer::{Token, TokenKind as T, tokenize};
use crate::query::Conflict;

/// What is wrong in a body, and where: `span` is relative to the body.
#[derive(Debug, Clone, PartialEq)]
pub struct SyntaxError {
    pub message: String,
    pub span: Span,
}

type Result<V> = std::result::Result<V, SyntaxError>;

/// A name such as `total`, `new.updated_at` or `outer_block.total`.
#[derive(Debug, Clone, PartialEq)]
pub struct Name {
    pub parts: Vec<String>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    /// `#variable_conflict`, given at the top of the body; the default in
    /// inner blocks, where it cannot be.
    pub conflict: Conflict,
    pub label: Option<String>,
    pub declarations: Vec<Declaration>,
    pub body: Vec<Statement>,
    pub handlers: Vec<Handler>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Declaration {
    pub name: String,
    pub span: Span,
    pub kind: DeclarationKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DeclarationKind {
    /// `name [constant] type [not null] [:= default]`; `data_type` is the
    /// range of the type, with any `%type` or `%rowtype`.
    Variable { data_type: Span, default: Option<Span> },
    /// `name alias for other`
    Alias(Name),
    /// `name cursor for query`: its query, which may use the cursor's
    /// arguments, is not checked.
    Cursor,
}

/// `when condition [or ...] then statements`, in `exception`.
#[derive(Debug, Clone, PartialEq)]
pub struct Handler {
    pub body: Vec<Statement>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Statement {
    pub kind: StatementKind,
    pub span: Span,
}

/// A range of the body that holds SQL: an expression, or a statement.
pub type Sql = Span;

#[derive(Debug, Clone, PartialEq)]
pub enum StatementKind {
    Block(Block),
    /// `target := value`
    Assign {
        target: Name,
        value: Sql,
    },
    If {
        branches: Vec<(Sql, Vec<Statement>)>,
        otherwise: Option<Vec<Statement>>,
    },
    /// `case [subject] when values then ...`; each branch has a list of
    /// values, or conditions without a subject.
    Case {
        subject: Option<Sql>,
        branches: Vec<(Sql, Vec<Statement>)>,
        otherwise: Option<Vec<Statement>>,
    },
    Loop {
        kind: LoopKind,
        body: Vec<Statement>,
    },
    /// `exit` and `continue`, with their `when`.
    Exit {
        when: Option<Sql>,
    },
    /// `return [value]` and `return next [value]`.
    Return(Option<Sql>),
    /// `return query select ...`
    ReturnQuery(Sql),
    /// `raise [level] 'format', args using option = value`; the format is
    /// `None` for a condition name, a `sqlstate`, or a plain `raise`.
    Raise {
        format: Option<(String, Span)>,
        args: Vec<Sql>,
        options: Vec<Sql>,
    },
    Assert {
        condition: Sql,
        message: Option<Sql>,
    },
    /// `perform query`: the query as a `select`, its result thrown away.
    Perform(Sql),
    /// `execute text [into targets] [using values]`: dynamic SQL, of which
    /// only the expressions are checked.
    Execute {
        query: Sql,
        into: Vec<Name>,
        using: Vec<Sql>,
    },
    /// A SQL statement; `into` is taken out of `text`, which `blank` says
    /// where it was.
    Sql {
        text: Sql,
        into: Vec<Name>,
        blank: Option<Span>,
    },
    GetDiagnostics {
        targets: Vec<Name>,
    },
    /// `null`, `commit`, `rollback`, and the statements on cursors.
    Other,
}

#[derive(Debug, Clone, PartialEq)]
pub enum LoopKind {
    Plain,
    While(Sql),
    /// `for i in [reverse] low..high [by step]`
    Range {
        var: String,
        low: Sql,
        high: Sql,
        by: Option<Sql>,
    },
    /// `for targets in query`
    Query {
        targets: Vec<Name>,
        query: Sql,
    },
    /// `for targets in execute text [using values]`
    Execute {
        targets: Vec<Name>,
        query: Sql,
        using: Vec<Sql>,
    },
    /// `for record in cursor`
    Cursor {
        var: String,
    },
    /// `foreach targets [slice n] in array value`
    Foreach {
        targets: Vec<Name>,
        array: Sql,
    },
}

/// Checks the body of a statement that creates a PL/pgSQL function, or of
/// a `do` block, with
/// the spans of the findings in `source`, the text the statement is in,
/// and their messages naming the function. Other statements have none.
pub fn check_in_file(
    catalog: &crate::schema::Catalog,
    source: &str,
    statement: &crate::ast::Statement,
) -> Vec<Finding> {
    let do_block;
    let (function, definition, label) = match &statement.kind {
        SqlStatementKind::CreateFunction(function) => {
            let plpgsql = function.language.as_ref().is_some_and(|l| l.name.eq_ignore_ascii_case("plpgsql"));
            let Some(FunctionBody::Source { definition, .. }) = &function.body else { return vec![] };
            if !plpgsql {
                return vec![];
            }
            (&**function, definition, format!("in {}()", function.name.name()))
        }
        // A `do` block is PL/pgSQL unless it says otherwise: a function of
        // no arguments that returns nothing, run once.
        SqlStatementKind::Do(block) => {
            if block.language.as_ref().is_some_and(|l| !l.name.eq_ignore_ascii_case("plpgsql")) {
                return vec![];
            }
            do_block = anonymous_function();
            (&do_block, &block.body, "in the do block".to_string())
        }
        _ => return vec![],
    };
    // The string token that holds the body, and where each byte of the body
    // is in the file.
    let text = &source[statement.span.start..statement.span.end];
    let Ok(tokens) = tokenize(text) else { return vec![] };
    let Some(token) = tokens.iter().find(|t| matches!(&t.kind, T::String(value) if value == definition))
    else {
        return vec![];
    };
    let start = statement.span.start + token.span.start;
    let offsets = body_offsets(&text[token.span.start..token.span.end], start);
    let end = statement.span.start + token.span.end;
    let at = |offset: usize| offsets.get(offset).copied().unwrap_or(end);
    check(catalog, function, definition)
        .into_iter()
        .map(|finding| Finding {
            message: format!("{label}: {}", finding.message),
            span: Span {
                start: at(finding.span.start),
                end: at(finding.span.end).max(at(finding.span.start)),
            },
            severity: finding.severity,
        })
        .collect()
}

/// What a `do` block is checked as.
fn anonymous_function() -> crate::ast::CreateFunction {
    crate::ast::CreateFunction {
        or_replace: false,
        procedure: false,
        name: crate::ast::ObjectName(vec![crate::ast::Ident { name: "do".into(), span: Span::default() }]),
        params: vec![],
        returns: None,
        language: None,
        volatility: None,
        strict: None,
        security_definer: None,
        leakproof: None,
        window: false,
        parallel: None,
        cost: None,
        rows: None,
        support: None,
        transforms: vec![],
        settings: vec![],
        body: None,
    }
}

/// Where each byte of a string's value is in the file, for a string token
/// at `start`: `$$` strings hold their value as it is, and quoted ones
/// double their quotes. One more offset, for the end of the value.
fn body_offsets(raw: &str, start: usize) -> Vec<usize> {
    if let Some(tag) = raw.strip_prefix('$') {
        let open = tag.find('$').map_or(1, |i| i + 2);
        return (0..=raw.len() - 2 * open).map(|i| start + open + i).collect();
    }
    let open = raw.find('\'').map_or(0, |i| i + 1);
    let bytes = raw.as_bytes();
    let mut offsets = Vec::new();
    let mut i = open;
    while i < raw.len().saturating_sub(1) {
        offsets.push(start + i);
        i += if bytes[i] == b'\'' { 2 } else { 1 };
    }
    offsets.push(start + raw.len() - 1);
    offsets
}

/// Reads a function body.
pub fn parse(body: &str) -> Result<Block> {
    let (blanked, conflict) = directives(body)?;
    let tokens = tokenize(&blanked)
        .map_err(|e| SyntaxError { message: e.message, span: Span { start: e.offset, end: e.offset } })?;
    let mut parser = Parser { source: body, tokens, pos: 0 };
    let label = parser.label()?;
    if !parser.is("declare") && !parser.is("begin") {
        return parser.unexpected("BEGIN");
    }
    let mut block = parser.block(label)?;
    block.conflict = conflict;
    parser.eat_token(T::Semicolon);
    if !parser.at(T::Eof) {
        return parser.unexpected("the end of the body");
    }
    Ok(block)
}

/// Reads the directives at the top of a body (`#variable_conflict
/// use_column`, `#print_strict_params on`, `#option dump`), and gives the
/// body with them blanked out, so that offsets stay the same.
fn directives(body: &str) -> Result<(String, Conflict)> {
    let mut blanked = body.to_string();
    let mut conflict = Conflict::default();
    let bytes = body.as_bytes();
    let mut i = 0;
    let word = |from: usize| {
        let start = (from..bytes.len()).find(|&j| !bytes[j].is_ascii_whitespace()).unwrap_or(bytes.len());
        let end = (start..bytes.len())
            .find(|&j| !(bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_'))
            .unwrap_or(bytes.len());
        (start, end)
    };
    loop {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if body[i..].starts_with("--") {
            i = body[i..].find('\n').map_or(bytes.len(), |n| i + n);
            continue;
        }
        if body[i..].starts_with("/*") {
            i = body[i..].find("*/").map_or(bytes.len(), |n| i + n + 2);
            continue;
        }
        if i >= bytes.len() || bytes[i] != b'#' {
            break;
        }
        let (name_start, name_end) = word(i + 1);
        let (value_start, value_end) = word(name_end);
        let span = |start, end| Span { start, end };
        let name = body[name_start..name_end].to_ascii_lowercase();
        let value = body[value_start..value_end].to_ascii_lowercase();
        let bad = |message: String| Err(SyntaxError { message, span: span(i, value_end.max(name_end)) });
        match (name.as_str(), value.as_str()) {
            ("variable_conflict", "error") => conflict = Conflict::Error,
            ("variable_conflict", "use_variable") => conflict = Conflict::UseVariable,
            ("variable_conflict", "use_column") => conflict = Conflict::UseColumn,
            ("variable_conflict", _) => {
                return bad("#variable_conflict is error, use_variable or use_column".into());
            }
            ("print_strict_params", "on" | "off") | ("option", "dump") => {}
            ("print_strict_params", _) => return bad("#print_strict_params is on or off".into()),
            ("option", _) => return bad("#option takes dump".into()),
            _ => {
                return Err(SyntaxError {
                    message: format!(
                        "unknown directive #{name}: PL/pgSQL has #variable_conflict, #print_strict_params \
                         and #option"
                    ),
                    span: span(i, name_end),
                });
            }
        }
        blanked.replace_range(i..value_end, &" ".repeat(value_end - i));
        i = value_end;
    }
    Ok((blanked, conflict))
}

struct Parser<'a> {
    source: &'a str,
    /// Ends with `Eof`.
    tokens: Vec<Token>,
    pos: usize,
}

const LEVELS: &[&str] = &["debug", "log", "info", "notice", "warning", "exception"];

impl Parser<'_> {
    // ------------------------------------------------------------ tokens

    fn token(&self, i: usize) -> &Token {
        &self.tokens[(self.pos + i).min(self.tokens.len() - 1)]
    }

    fn at(&self, kind: T) -> bool {
        self.token(0).kind == kind
    }

    /// The word at `i` tokens ahead, in lower case: a keyword, or a name
    /// that is not quoted.
    fn word_at(&self, i: usize) -> Option<String> {
        let token = self.token(i);
        match &token.kind {
            T::Keyword(_) => Some(self.source[token.span.start..token.span.end].to_lowercase()),
            T::Ident(name) if !self.source[token.span.start..token.span.end].contains('"') => {
                Some(name.clone())
            }
            _ => None,
        }
    }

    fn is(&self, word: &str) -> bool {
        self.word_at(0).as_deref() == Some(word)
    }

    fn eat(&mut self, word: &str) -> bool {
        let found = self.is(word);
        if found {
            self.pos += 1;
        }
        found
    }

    fn eat_token(&mut self, kind: T) -> bool {
        let found = self.at(kind);
        if found {
            self.pos += 1;
        }
        found
    }

    fn expect(&mut self, word: &str) -> Result<()> {
        if self.eat(word) { Ok(()) } else { self.unexpected(&word.to_uppercase()) }
    }

    fn expect_token(&mut self, kind: T, text: &str) -> Result<()> {
        if self.eat_token(kind) { Ok(()) } else { self.unexpected(&format!("`{text}`")) }
    }

    fn unexpected<V>(&self, expected: &str) -> Result<V> {
        let token = self.token(0);
        let message = if token.kind == T::Eof {
            format!("expected {expected}, found the end of the body")
        } else {
            let found: String = self.source[token.span.start..token.span.end].chars().take(40).collect();
            format!("expected {expected}, found `{found}`")
        };
        Err(SyntaxError { message, span: token.span })
    }

    /// A name, the target of an assignment or `into`: words joined by dots,
    /// with any subscripts.
    fn name(&mut self) -> Result<Name> {
        let start = self.token(0).span.start;
        let mut parts = Vec::new();
        loop {
            match &self.token(0).kind {
                T::Ident(name) => parts.push(name.clone()),
                T::Keyword(_) => parts.push(self.word_at(0).unwrap()),
                _ => return self.unexpected("a name"),
            }
            self.pos += 1;
            while self.at(T::LBracket) {
                self.skip_group()?;
            }
            if !self.eat_token(T::Dot) {
                break;
            }
        }
        Ok(Name { parts, span: Span { start, end: self.tokens[self.pos - 1].span.end } })
    }

    fn names(&mut self) -> Result<Vec<Name>> {
        let mut names = vec![self.name()?];
        while self.eat_token(T::Comma) {
            names.push(self.name()?);
        }
        Ok(names)
    }

    /// Skips a group in parentheses or brackets, with what it holds.
    fn skip_group(&mut self) -> Result<()> {
        let mut depth = 0usize;
        loop {
            match self.token(0).kind {
                T::LParen | T::LBracket => depth += 1,
                T::RParen | T::RBracket => depth -= 1,
                T::Eof => return self.unexpected("`)`"),
                _ => {}
            }
            self.pos += 1;
            if depth == 0 {
                return Ok(());
            }
        }
    }

    /// The SQL from here to the first of `stops` outside parentheses, or to
    /// `;`. A word in `stops` stops it; so do `,` and `..` when listed.
    fn sql_until(&mut self, stops: &[&str], what: &str) -> Result<Sql> {
        let start = self.pos;
        let mut depth = 0usize;
        loop {
            let token = &self.token(0).kind;
            if depth == 0 {
                let stop = match token {
                    T::Semicolon | T::Eof => true,
                    T::Comma => stops.contains(&","),
                    T::DotDot => stops.contains(&".."),
                    _ => self.word_at(0).is_some_and(|w| stops.contains(&w.as_str())),
                };
                if stop {
                    break;
                }
            }
            match token {
                T::LParen | T::LBracket => depth += 1,
                T::RParen | T::RBracket => depth = depth.saturating_sub(1),
                _ => {}
            }
            self.pos += 1;
        }
        if self.pos == start {
            return self.unexpected(what);
        }
        Ok(Span { start: self.tokens[start].span.start, end: self.tokens[self.pos - 1].span.end })
    }

    /// `<<label>>`, if there is one.
    fn label(&mut self) -> Result<Option<String>> {
        if !matches!(&self.token(0).kind, T::Op(op) if op == "<<") {
            return Ok(None);
        }
        self.pos += 1;
        let name = self.name()?;
        if !matches!(&self.token(0).kind, T::Op(op) if op == ">>") {
            return self.unexpected("`>>`");
        }
        self.pos += 1;
        Ok(name.parts.into_iter().next())
    }

    /// The label after `end` or `end loop`, if any.
    fn end_label(&mut self) {
        if !self.at(T::Semicolon) && self.word_at(0).is_some() {
            self.pos += 1;
        }
    }

    // ------------------------------------------------------------ blocks

    fn block(&mut self, label: Option<String>) -> Result<Block> {
        let mut declarations = Vec::new();
        while self.eat("declare") {
            while !self.is("begin") {
                if self.eat("declare") || self.label()?.is_some() {
                    continue;
                }
                declarations.push(self.declaration()?);
            }
        }
        self.expect("begin")?;
        let body = self.statements(&["end", "exception"])?;
        let mut handlers = Vec::new();
        if self.eat("exception") {
            if !self.is("when") {
                return self.unexpected("WHEN");
            }
            while self.eat("when") {
                // Conditions: names, or `sqlstate 'code'`, joined by `or`.
                while !self.is("then") {
                    if self.at(T::Eof) || self.at(T::Semicolon) {
                        return self.unexpected("THEN");
                    }
                    self.pos += 1;
                }
                self.pos += 1;
                handlers.push(Handler { body: self.statements(&["when", "end"])? });
            }
        }
        self.expect("end")?;
        self.end_label();
        Ok(Block { conflict: Conflict::default(), label, declarations, body, handlers })
    }

    fn declaration(&mut self) -> Result<Declaration> {
        let span = self.token(0).span;
        let name = match self.name()? {
            Name { parts, .. } if parts.len() == 1 => parts.into_iter().next().unwrap(),
            _ => return Err(SyntaxError { message: "expected a variable name".into(), span }),
        };
        if self.eat("alias") {
            self.expect("for")?;
            let target = if let T::Param(n) = self.token(0).kind {
                let span = self.token(0).span;
                self.pos += 1;
                Name { parts: vec![format!("${n}")], span }
            } else {
                self.name()?
            };
            self.expect_token(T::Semicolon, ";")?;
            return Ok(Declaration { name, span, kind: DeclarationKind::Alias(target) });
        }
        let cursor = (self.is("cursor"))
            || (self.is("scroll") && self.word_at(1).as_deref() == Some("cursor"))
            || (self.is("no") && self.word_at(2).as_deref() == Some("cursor"));
        if cursor {
            while !self.eat("cursor") {
                self.pos += 1;
            }
            if self.at(T::LParen) {
                self.skip_group()?;
            }
            if !self.eat("for") {
                self.expect("is")?;
            }
            self.sql_until(&[], "a query")?;
            self.expect_token(T::Semicolon, ";")?;
            return Ok(Declaration { name, span, kind: DeclarationKind::Cursor });
        }
        self.eat("constant");
        let data_type = self.type_until()?;
        if self.eat("collate") {
            self.name()?;
        }
        if self.eat("not") {
            self.expect("null")?;
        }
        let default = if self.eat("default")
            || self.eat_token(T::Assign)
            || matches!(&self.token(0).kind, T::Op(op) if op == "=") && {
                self.pos += 1;
                true
            } {
            Some(self.sql_until(&[], "a value")?)
        } else {
            None
        };
        self.expect_token(T::Semicolon, ";")?;
        Ok(Declaration { name, span, kind: DeclarationKind::Variable { data_type, default } })
    }

    /// The type of a declaration: up to `not null`, `collate`, a default
    /// or `;`.
    fn type_until(&mut self) -> Result<Span> {
        let start = self.pos;
        let mut depth = 0usize;
        loop {
            let token = &self.token(0).kind;
            if depth == 0 {
                let stop = matches!(token, T::Semicolon | T::Eof | T::Assign)
                    || matches!(token, T::Op(op) if op == "=")
                    || self.is("not")
                    || self.is("default")
                    || self.is("collate");
                if stop {
                    break;
                }
            }
            match token {
                T::LParen | T::LBracket => depth += 1,
                T::RParen | T::RBracket => depth = depth.saturating_sub(1),
                _ => {}
            }
            self.pos += 1;
        }
        if self.pos == start {
            return self.unexpected("a type");
        }
        Ok(Span { start: self.tokens[start].span.start, end: self.tokens[self.pos - 1].span.end })
    }

    // ------------------------------------------------------------ statements

    /// Statements up to one of the words in `stops`.
    fn statements(&mut self, stops: &[&str]) -> Result<Vec<Statement>> {
        let mut statements = Vec::new();
        loop {
            if self.at(T::Eof) {
                return self.unexpected(&stops[0].to_uppercase());
            }
            if self.word_at(0).is_some_and(|w| stops.contains(&w.as_str())) {
                // `end` ends the list only when it is not the start of a
                // statement: no statement starts with it.
                return Ok(statements);
            }
            statements.push(self.statement()?);
        }
    }

    fn statement(&mut self) -> Result<Statement> {
        let start = self.token(0).span.start;
        let kind = self.statement_kind()?;
        // Every statement ends with `;`, which `statement_kind` leaves.
        let end = self.token(0).span.end;
        self.expect_token(T::Semicolon, ";")?;
        Ok(Statement { kind, span: Span { start, end } })
    }

    fn statement_kind(&mut self) -> Result<StatementKind> {
        let label = self.label()?;
        let word = self.word_at(0).unwrap_or_default();
        if label.is_some() && !matches!(&word[..], "declare" | "begin" | "loop" | "while" | "for" | "foreach")
        {
            return self.unexpected("a block or a loop after the label");
        }
        match &word[..] {
            "declare" | "begin" => return Ok(StatementKind::Block(self.block(label)?)),
            "if" => return self.if_statement(),
            "case" => return self.case_statement(),
            "loop" | "while" | "for" | "foreach" => return self.loop_statement(),
            _ => {}
        }
        if let Some(assign) = self.assignment()? {
            return Ok(assign);
        }
        match &word[..] {
            "exit" | "continue" => {
                self.pos += 1;
                if !self.at(T::Semicolon) && !self.is("when") {
                    self.pos += 1;
                }
                let when = if self.eat("when") { Some(self.sql_until(&[], "a condition")?) } else { None };
                Ok(StatementKind::Exit { when })
            }
            "return" => {
                self.pos += 1;
                if self.eat("query") {
                    if self.eat("execute") {
                        let query = self.sql_until(&["using"], "a query")?;
                        let using = self.using()?;
                        return Ok(StatementKind::Execute { query, into: vec![], using });
                    }
                    return Ok(StatementKind::ReturnQuery(self.sql_until(&[], "a query")?));
                }
                self.eat("next");
                let value = if self.at(T::Semicolon) { None } else { Some(self.sql_until(&[], "a value")?) };
                Ok(StatementKind::Return(value))
            }
            "raise" => self.raise(),
            "assert" => {
                self.pos += 1;
                let condition = self.sql_until(&[","], "a condition")?;
                let message =
                    if self.eat_token(T::Comma) { Some(self.sql_until(&[], "a message")?) } else { None };
                Ok(StatementKind::Assert { condition, message })
            }
            "perform" => {
                self.pos += 1;
                Ok(StatementKind::Perform(self.sql_until(&[], "a query")?))
            }
            "execute" => {
                self.pos += 1;
                let query = self.sql_until(&["into", "using"], "a query")?;
                let (mut into, mut using) = (Vec::new(), Vec::new());
                loop {
                    if self.eat("into") {
                        self.eat("strict");
                        into = self.names()?;
                    } else if self.is("using") {
                        using = self.using()?;
                    } else {
                        break;
                    }
                }
                Ok(StatementKind::Execute { query, into, using })
            }
            "get" => {
                self.pos += 1;
                if !self.eat("current") {
                    self.eat("stacked");
                }
                self.expect("diagnostics")?;
                let mut targets = Vec::new();
                loop {
                    targets.push(self.name()?);
                    if !self.eat_token(T::Assign) {
                        match &self.token(0).kind {
                            T::Op(op) if op == "=" => self.pos += 1,
                            _ => return self.unexpected("`:=`"),
                        }
                    }
                    self.name()?;
                    if !self.eat_token(T::Comma) {
                        break;
                    }
                }
                Ok(StatementKind::GetDiagnostics { targets })
            }
            "null" if self.token(1).kind == T::Semicolon => {
                self.pos += 1;
                Ok(StatementKind::Other)
            }
            "commit" | "rollback" | "open" | "fetch" | "move" | "close" => {
                self.sql_until(&[], "a statement")?;
                Ok(StatementKind::Other)
            }
            _ => self.sql_statement(),
        }
    }

    /// `target := value`, or `target = value`, if the statement is one.
    fn assignment(&mut self) -> Result<Option<StatementKind>> {
        if !matches!(self.token(0).kind, T::Ident(_) | T::Keyword(_)) {
            return Ok(None);
        }
        let start = self.pos;
        let target = match self.name() {
            Ok(name) => name,
            Err(_) => {
                self.pos = start;
                return Ok(None);
            }
        };
        let assigns = self.at(T::Assign) || matches!(&self.token(0).kind, T::Op(op) if op == "=");
        if !assigns {
            self.pos = start;
            return Ok(None);
        }
        self.pos += 1;
        let value = self.sql_until(&[], "a value")?;
        Ok(Some(StatementKind::Assign { target, value }))
    }

    fn using(&mut self) -> Result<Vec<Sql>> {
        let mut values = Vec::new();
        if self.eat("using") {
            loop {
                values.push(self.sql_until(&[",", "into", "loop"], "a value")?);
                if !self.eat_token(T::Comma) {
                    break;
                }
            }
        }
        Ok(values)
    }

    fn if_statement(&mut self) -> Result<StatementKind> {
        self.expect("if")?;
        let mut branches = Vec::new();
        let mut otherwise = None;
        loop {
            let condition = self.sql_until(&["then"], "a condition")?;
            self.expect("then")?;
            branches.push((condition, self.statements(&["elsif", "elseif", "else", "end"])?));
            if self.eat("elsif") || self.eat("elseif") {
                continue;
            }
            if self.eat("else") {
                otherwise = Some(self.statements(&["end"])?);
            }
            break;
        }
        self.expect("end")?;
        self.expect("if")?;
        Ok(StatementKind::If { branches, otherwise })
    }

    fn case_statement(&mut self) -> Result<StatementKind> {
        self.expect("case")?;
        let subject = if self.is("when") { None } else { Some(self.sql_until(&["when"], "a value")?) };
        let mut branches = Vec::new();
        if !self.is("when") {
            return self.unexpected("WHEN");
        }
        while self.eat("when") {
            let values = self.sql_until(&["then"], "a value")?;
            self.expect("then")?;
            branches.push((values, self.statements(&["when", "else", "end"])?));
        }
        let otherwise = if self.eat("else") { Some(self.statements(&["end"])?) } else { None };
        self.expect("end")?;
        self.expect("case")?;
        Ok(StatementKind::Case { subject, branches, otherwise })
    }

    fn loop_statement(&mut self) -> Result<StatementKind> {
        let kind = if self.eat("while") {
            LoopKind::While(self.sql_until(&["loop"], "a condition")?)
        } else if self.eat("for") {
            self.for_loop()?
        } else if self.eat("foreach") {
            let targets = self.names()?;
            if self.eat("slice") {
                self.pos += 1;
            }
            self.expect("in")?;
            self.expect("array")?;
            LoopKind::Foreach { targets, array: self.sql_until(&["loop"], "an array")? }
        } else {
            LoopKind::Plain
        };
        self.expect("loop")?;
        let body = self.statements(&["end"])?;
        self.expect("end")?;
        self.expect("loop")?;
        self.end_label();
        Ok(StatementKind::Loop { kind, body })
    }

    fn for_loop(&mut self) -> Result<LoopKind> {
        let targets = self.names()?;
        self.expect("in")?;
        let reverse = self.eat("reverse");
        if self.eat("execute") {
            let query = self.sql_until(&["loop", "using"], "a query")?;
            let using = self.using()?;
            return Ok(LoopKind::Execute { targets, query, using });
        }
        // A range has `..` before `loop`.
        let mut depth = 0usize;
        let mut range = false;
        for token in &self.tokens[self.pos..] {
            match &token.kind {
                T::LParen | T::LBracket => depth += 1,
                T::RParen | T::RBracket => depth = depth.saturating_sub(1),
                T::DotDot if depth == 0 => {
                    range = true;
                    break;
                }
                T::Semicolon | T::Eof => break,
                T::Keyword(_) | T::Ident(_)
                    if depth == 0
                        && self.source[token.span.start..token.span.end].eq_ignore_ascii_case("loop") =>
                {
                    break;
                }
                _ => {}
            }
        }
        if range || reverse {
            let [Name { parts, .. }] = &targets[..] else {
                return Err(SyntaxError {
                    message: "a loop over a range has one variable".into(),
                    span: targets[1].span,
                });
            };
            let var = parts[0].clone();
            let low = self.sql_until(&[".."], "a lower bound")?;
            self.expect_token(T::DotDot, "..")?;
            let high = self.sql_until(&["by", "loop"], "an upper bound")?;
            let by = if self.eat("by") { Some(self.sql_until(&["loop"], "a step")?) } else { None };
            return Ok(LoopKind::Range { var, low, high, by });
        }
        // A cursor is one name, with any arguments, before `loop`.
        let cursor = matches!(self.token(0).kind, T::Ident(_))
            && (self.word_at(1).as_deref() == Some("loop") || self.token(1).kind == T::LParen)
            && !self.is("values");
        if cursor && let [Name { parts, .. }] = &targets[..] {
            let var = parts[0].clone();
            self.pos += 1;
            if self.at(T::LParen) {
                self.skip_group()?;
            }
            return Ok(LoopKind::Cursor { var });
        }
        Ok(LoopKind::Query { targets, query: self.sql_until(&["loop"], "a query")? })
    }

    fn raise(&mut self) -> Result<StatementKind> {
        self.expect("raise")?;
        if let Some(word) = self.word_at(0)
            && LEVELS.contains(&word.as_str())
        {
            self.pos += 1;
        }
        let mut format = None;
        let mut args = Vec::new();
        if let T::String(text) = &self.token(0).kind {
            format = Some((text.clone(), self.token(0).span));
            self.pos += 1;
            while self.eat_token(T::Comma) {
                args.push(self.sql_until(&[",", "using"], "a value")?);
            }
        } else if !self.at(T::Semicolon) && !self.is("using") {
            // A condition name, or `sqlstate 'code'`.
            if self.eat("sqlstate") {
                self.pos += 1;
            } else {
                self.name()?;
            }
        }
        let mut options = Vec::new();
        if self.eat("using") {
            loop {
                self.name()?;
                if !self.eat_token(T::Assign) {
                    match &self.token(0).kind {
                        T::Op(op) if op == "=" => self.pos += 1,
                        _ => return self.unexpected("`=`"),
                    }
                }
                options.push(self.sql_until(&[","], "a value")?);
                if !self.eat_token(T::Comma) {
                    break;
                }
            }
        }
        Ok(StatementKind::Raise { format, args, options })
    }

    /// Any other statement is SQL, up to `;`. Its `into`, if any, is taken
    /// out, as PL/pgSQL does: the first `into` that does not follow `insert`
    /// or `merge`.
    fn sql_statement(&mut self) -> Result<StatementKind> {
        let start = self.pos;
        let import = self.is("import");
        let mut into = Vec::new();
        let mut blank = None;
        let mut depth = 0usize;
        while !self.at(T::Semicolon) && !self.at(T::Eof) {
            match self.token(0).kind {
                T::LParen | T::LBracket => depth += 1,
                T::RParen | T::RBracket => depth = depth.saturating_sub(1),
                _ => {}
            }
            let after = self.pos.checked_sub(1).and_then(|i| {
                let token = &self.tokens[i];
                matches!(token.kind, T::Keyword(_) | T::Ident(_))
                    .then(|| self.source[token.span.start..token.span.end].to_lowercase())
            });
            let takes_into = depth == 0
                && blank.is_none()
                && !import
                && self.pos > start
                && self.is("into")
                && !matches!(after.as_deref(), Some("insert" | "merge"));
            if takes_into {
                let from = self.token(0).span.start;
                self.pos += 1;
                self.eat("strict");
                into = self.names()?;
                blank = Some(Span { start: from, end: self.tokens[self.pos - 1].span.end });
                continue;
            }
            self.pos += 1;
        }
        if self.pos == start {
            return self.unexpected("a statement");
        }
        let text = Span { start: self.tokens[start].span.start, end: self.tokens[self.pos - 1].span.end };
        Ok(StatementKind::Sql { text, into, blank })
    }
}
