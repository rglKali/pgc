//! Splits SQL text into tokens, following the rules of PostgreSQL's `scan.l`.

use crate::ast::Span;
use crate::error::{ErrorKind, ParseError, Result};
use crate::keywords::Keyword;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum TokenKind {
    /// A quoted identifier, or an unquoted one that is not a keyword.
    Ident(String),
    Keyword(Keyword),
    String(String),
    BitString(String),
    HexString(String),
    Integer(i64),
    Number(String),
    Param(u32),
    Op(String),
    LParen,
    RParen,
    LBracket,
    RBracket,
    Comma,
    Semicolon,
    Dot,
    /// `..`, for the ranges of PL/pgSQL's `for` loops.
    DotDot,
    Colon,
    /// `::`
    Cast,
    /// `:=`
    Assign,
    /// `=>`
    Arrow,
    Eof,
}

/// The result always ends with an `Eof` token.
pub(crate) fn tokenize(source: &str) -> Result<Vec<Token>> {
    let mut lexer = Lexer { source, bytes: source.as_bytes(), pos: 0 };
    let mut tokens = Vec::new();
    loop {
        lexer.skip_whitespace()?;
        let start = lexer.pos;
        let kind = lexer.next_token()?;
        let done = kind == TokenKind::Eof;
        tokens.push(Token { kind, span: Span { start, end: lexer.pos } });
        if done {
            return Ok(tokens);
        }
    }
}

struct Lexer<'a> {
    source: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b >= 0x80
}

fn is_ident_part(b: u8) -> bool {
    is_ident_start(b) || b.is_ascii_digit() || b == b'$'
}

fn is_op_char(b: u8) -> bool {
    b"~!@#^&|`?+-*/%<>=".contains(&b)
}

fn is_space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

impl<'a> Lexer<'a> {
    fn peek(&self, n: usize) -> u8 {
        self.bytes.get(self.pos + n).copied().unwrap_or(0)
    }

    fn rest(&self) -> &'a [u8] {
        &self.bytes[self.pos..]
    }

    fn error<T>(&self, message: impl Into<String>, offset: usize) -> Result<T> {
        Err(ParseError::new(ErrorKind::Syntax, message, self.source, offset))
    }

    fn skip_whitespace(&mut self) -> Result<()> {
        loop {
            if self.rest().starts_with(b"--") {
                self.skip_line_comment();
            } else if self.rest().starts_with(b"/*") {
                self.skip_block_comment()?;
            } else if self.pos < self.bytes.len() && is_space(self.peek(0)) {
                self.pos += 1;
            } else {
                return Ok(());
            }
        }
    }

    fn skip_line_comment(&mut self) {
        while self.pos < self.bytes.len() && !matches!(self.peek(0), b'\n' | b'\r') {
            self.pos += 1;
        }
    }

    fn skip_block_comment(&mut self) -> Result<()> {
        let start = self.pos;
        let mut depth = 0;
        while self.pos < self.bytes.len() {
            if self.rest().starts_with(b"/*") {
                depth += 1;
                self.pos += 2;
            } else if self.rest().starts_with(b"*/") {
                depth -= 1;
                self.pos += 2;
                if depth == 0 {
                    return Ok(());
                }
            } else {
                self.pos += 1;
            }
        }
        self.error("unterminated comment", start)
    }

    fn next_token(&mut self) -> Result<TokenKind> {
        if self.pos >= self.bytes.len() {
            return Ok(TokenKind::Eof);
        }
        let b = self.peek(0);

        if self.peek(1) == b'\'' {
            match b.to_ascii_lowercase() {
                b'e' => {
                    self.pos += 1;
                    return self.quoted_string(true).map(TokenKind::String);
                }
                b'b' => return self.bit_string(2, "binary").map(TokenKind::BitString),
                b'x' => return self.bit_string(16, "hexadecimal").map(TokenKind::HexString),
                b'n' => {
                    self.pos += 1;
                    return self.quoted_string(false).map(TokenKind::String);
                }
                _ => {}
            }
        }
        if b.eq_ignore_ascii_case(&b'u') && self.peek(1) == b'&' {
            let start = self.pos;
            if self.peek(2) == b'\'' {
                self.pos += 2;
                let raw = self.quoted_string(false)?;
                return self.unicode_escapes(&raw, start).map(TokenKind::String);
            }
            if self.peek(2) == b'"' {
                self.pos += 2;
                let raw = self.quoted_ident()?;
                return self.unicode_escapes(&raw, start).map(TokenKind::Ident);
            }
        }

        let single = match b {
            b'(' => Some(TokenKind::LParen),
            b')' => Some(TokenKind::RParen),
            b'[' => Some(TokenKind::LBracket),
            b']' => Some(TokenKind::RBracket),
            b',' => Some(TokenKind::Comma),
            b';' => Some(TokenKind::Semicolon),
            b'.' if self.peek(1) == b'.' => {
                self.pos += 2;
                return Ok(TokenKind::DotDot);
            }
            b'.' if !self.peek(1).is_ascii_digit() => Some(TokenKind::Dot),
            b':' => {
                let (kind, width) = match self.peek(1) {
                    b':' => (TokenKind::Cast, 2),
                    b'=' => (TokenKind::Assign, 2),
                    _ => (TokenKind::Colon, 1),
                };
                self.pos += width;
                return Ok(kind);
            }
            _ => None,
        };
        if let Some(kind) = single {
            self.pos += 1;
            return Ok(kind);
        }

        match b {
            b'\'' => self.quoted_string(false).map(TokenKind::String),
            b'"' => self.quoted_ident().map(TokenKind::Ident),
            b'$' => self.dollar(),
            b'0'..=b'9' | b'.' => self.number(),
            _ if is_ident_start(b) => Ok(self.word()),
            _ if is_op_char(b) => Ok(self.operator()),
            _ => {
                let c = self.source[self.pos..].chars().next().unwrap_or_default();
                self.error(format!("unexpected character {c:?}"), self.pos)
            }
        }
    }

    fn word(&mut self) -> TokenKind {
        let start = self.pos;
        while is_ident_part(self.peek(0)) {
            self.pos += 1;
        }
        // Like PostgreSQL with UTF-8, only ASCII letters are folded.
        let word = self.source[start..self.pos].to_ascii_lowercase();
        Keyword::lookup(&word).map_or(TokenKind::Ident(word), TokenKind::Keyword)
    }

    fn operator(&mut self) -> TokenKind {
        let start = self.pos;
        let mut len = 0;
        while is_op_char(self.peek(len)) {
            // A comment start ends the operator.
            if matches!((self.peek(len), self.peek(len + 1)), (b'-', b'-') | (b'/', b'*')) {
                break;
            }
            len += 1;
        }
        // A multi-character operator may only end in + or - if it contains a
        // character that no standard operator has, so that `a=-1` works.
        let op = &self.bytes[start..start + len];
        if !op.iter().any(|b| b"~!@#^&|`?%".contains(b)) {
            while len > 1 && matches!(self.bytes[start + len - 1], b'+' | b'-') {
                len -= 1;
            }
        }
        self.pos += len;
        match &self.source[start..self.pos] {
            "=>" => TokenKind::Arrow,
            "!=" => TokenKind::Op("<>".into()),
            op => TokenKind::Op(op.into()),
        }
    }

    fn number(&mut self) -> Result<TokenKind> {
        let start = self.pos;
        let radix = match (self.peek(0), self.peek(1).to_ascii_lowercase()) {
            (b'0', b'x') => 16,
            (b'0', b'o') => 8,
            (b'0', b'b') => 2,
            _ => 10,
        };
        let mut integer = true;
        if radix != 10 {
            self.pos += 2;
            if self.peek(0) == b'_' {
                self.pos += 1;
            }
            if !self.digits(radix) {
                return self.error("invalid integer literal", start);
            }
        } else {
            self.digits(10);
            // `1..2` is an integer followed by two dots.
            if self.peek(0) == b'.' && self.peek(1) != b'.' {
                integer = false;
                self.pos += 1;
                self.digits(10);
            }
            if self.peek(0).eq_ignore_ascii_case(&b'e') {
                let sign = usize::from(matches!(self.peek(1), b'+' | b'-'));
                if self.peek(1 + sign).is_ascii_digit() {
                    integer = false;
                    self.pos += 1 + sign;
                    self.digits(10);
                }
            }
        }
        if is_ident_part(self.peek(0)) {
            return self.error("trailing junk after numeric literal", start);
        }

        let text = self.source[start..self.pos].replace('_', "");
        if integer {
            let digits = if radix == 10 { &text[..] } else { &text[2..] };
            if let Ok(value) = i64::from_str_radix(digits, radix) {
                return Ok(TokenKind::Integer(value));
            }
        }
        Ok(TokenKind::Number(text))
    }

    /// Consumes digits, with single underscores allowed between them.
    fn digits(&mut self, radix: u32) -> bool {
        let start = self.pos;
        let is_digit = |b: u8| char::from(b).is_digit(radix);
        while is_digit(self.peek(0)) || (self.pos > start && self.peek(0) == b'_' && is_digit(self.peek(1))) {
            self.pos += 1;
        }
        self.pos > start
    }

    /// `$1` or `$tag$...$tag$`
    fn dollar(&mut self) -> Result<TokenKind> {
        let start = self.pos;
        if self.peek(1).is_ascii_digit() {
            self.pos += 1;
            let digits = self.pos;
            while self.peek(0).is_ascii_digit() {
                self.pos += 1;
            }
            if is_ident_part(self.peek(0)) {
                return self.error("trailing junk after parameter", start);
            }
            return match self.source[digits..self.pos].parse::<i32>() {
                Ok(number) => Ok(TokenKind::Param(number.unsigned_abs())),
                Err(_) => self.error("parameter number too large", start),
            };
        }

        let mut len = 1;
        while is_ident_part(self.peek(len)) && self.peek(len) != b'$' {
            len += 1;
        }
        if self.peek(len) != b'$' {
            return self.error("unexpected character '$'", start);
        }
        let tag = &self.source[start..start + len + 1];
        let body = start + tag.len();
        match self.source[body..].find(tag) {
            Some(length) => {
                self.pos = body + length + tag.len();
                Ok(TokenKind::String(self.source[body..body + length].into()))
            }
            None => self.error("unterminated dollar-quoted string", start),
        }
    }

    fn quoted_ident(&mut self) -> Result<String> {
        let start = self.pos;
        self.pos += 1;
        let mut name = String::new();
        loop {
            let Some(length) = self.source[self.pos..].find('"') else {
                return self.error("unterminated quoted identifier", start);
            };
            name.push_str(&self.source[self.pos..self.pos + length]);
            self.pos += length + 1;
            if self.peek(0) != b'"' {
                break;
            }
            name.push('"');
            self.pos += 1;
        }
        if name.is_empty() {
            return self.error("zero-length quoted identifier", start);
        }
        Ok(name)
    }

    /// Scans from the opening quote. `escapes` enables backslash escapes.
    fn quoted_string(&mut self, escapes: bool) -> Result<String> {
        let start = self.pos;
        self.pos += 1;
        // Bytes, because \x escapes can spell out parts of a UTF-8 sequence.
        let mut value = Vec::new();
        loop {
            match self.bytes.get(self.pos) {
                None => return self.error("unterminated quoted string", start),
                Some(b'\'') if self.peek(1) == b'\'' => {
                    value.push(b'\'');
                    self.pos += 2;
                }
                Some(b'\'') => {
                    self.pos += 1;
                    if !self.continue_string() {
                        break;
                    }
                }
                Some(b'\\') if escapes => self.escape(&mut value)?,
                Some(&b) => {
                    value.push(b);
                    self.pos += 1;
                }
            }
        }
        match String::from_utf8(value) {
            Ok(value) if !value.contains('\0') => Ok(value),
            _ => self.error("string escapes do not form valid UTF-8 text", start),
        }
    }

    /// String literals separated only by whitespace with a newline are one
    /// literal. Moves past the next opening quote if that is the case.
    fn continue_string(&mut self) -> bool {
        let end = self.pos;
        let mut newline = false;
        loop {
            match self.peek(0) {
                b'\'' if newline => {
                    self.pos += 1;
                    return true;
                }
                b'-' if self.peek(1) == b'-' => self.skip_line_comment(),
                b if is_space(b) => {
                    newline |= matches!(b, b'\n' | b'\r');
                    self.pos += 1;
                }
                _ => {
                    self.pos = end;
                    return false;
                }
            }
        }
    }

    fn escape(&mut self, value: &mut Vec<u8>) -> Result<()> {
        let start = self.pos;
        let kind = self.peek(1);
        if self.pos + 1 >= self.bytes.len() {
            return self.error("unterminated quoted string", start);
        }
        self.pos += 2;
        match kind {
            b'b' => value.push(0x08),
            b'f' => value.push(0x0c),
            b'n' => value.push(b'\n'),
            b'r' => value.push(b'\r'),
            b't' => value.push(b'\t'),
            b'v' => value.push(0x0b),
            b'0'..=b'7' => {
                self.pos -= 1;
                value.push(self.code(8, 3) as u8);
            }
            b'x' if self.peek(0).is_ascii_hexdigit() => value.push(self.code(16, 2) as u8),
            b'u' | b'U' => {
                let digits = if kind == b'u' { 4 } else { 8 };
                let mut code = self.fixed_code(digits, start)?;
                if (0xD800..0xDC00).contains(&code) && self.peek(0) == b'\\' {
                    let digits = match self.peek(1) {
                        b'u' => 4,
                        b'U' => 8,
                        _ => return self.error("invalid Unicode surrogate pair", start),
                    };
                    self.pos += 2;
                    code = combine_surrogates(code, self.fixed_code(digits, start)?);
                }
                match char::from_u32(code) {
                    Some(c) => value.extend(c.encode_utf8(&mut [0; 4]).bytes()),
                    None => return self.error("invalid Unicode escape value", start),
                }
            }
            other => value.push(other),
        }
        Ok(())
    }

    /// Reads up to `max` digits.
    fn code(&mut self, radix: u32, max: usize) -> u32 {
        let mut code = 0;
        for _ in 0..max {
            let Some(digit) = char::from(self.peek(0)).to_digit(radix) else { break };
            code = code * radix + digit;
            self.pos += 1;
        }
        code
    }

    fn fixed_code(&mut self, digits: usize, start: usize) -> Result<u32> {
        let from = self.pos;
        let code = self.code(16, digits);
        if self.pos - from != digits {
            return self.error("invalid Unicode escape", start);
        }
        Ok(code)
    }

    fn bit_string(&mut self, radix: u32, what: &str) -> Result<String> {
        let start = self.pos;
        self.pos += 1;
        let value = self.quoted_string(false)?;
        if !value.chars().all(|c| c.is_digit(radix)) {
            return self.error(format!("invalid {what} digit in bit string"), start);
        }
        Ok(value)
    }

    /// Decodes `\XXXX` and `\+XXXXXX` in a `U&` literal, honouring `UESCAPE`.
    fn unicode_escapes(&mut self, raw: &str, start: usize) -> Result<String> {
        let mut escape = '\\';
        let end = self.pos;
        self.skip_whitespace()?;
        let has_uescape = self.rest().get(..7).is_some_and(|w| w.eq_ignore_ascii_case(b"uescape"))
            && !is_ident_part(self.peek(7));
        if has_uescape {
            self.pos += 7;
            self.skip_whitespace()?;
            let at = self.pos;
            let value = if self.peek(0) == b'\'' { self.quoted_string(false)? } else { String::new() };
            let mut chars = value.chars();
            escape = match (chars.next(), chars.next()) {
                (Some(c), None) if !c.is_ascii_hexdigit() && !"+'\" \t\n\r".contains(c) => c,
                _ => return self.error("invalid Unicode escape character", at),
            };
        } else {
            self.pos = end;
        }

        let mut value = String::new();
        let mut high = None;
        let mut rest = raw;
        while let Some(c) = rest.chars().next() {
            rest = &rest[c.len_utf8()..];
            if c != escape || rest.starts_with(escape) {
                if high.is_some() {
                    return self.error("invalid Unicode surrogate pair", start);
                }
                if c == escape {
                    rest = &rest[c.len_utf8()..];
                }
                value.push(c);
                continue;
            }
            let (skip, digits) = if rest.starts_with('+') { (1, 6) } else { (0, 4) };
            let hex = rest.get(skip..skip + digits).filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()));
            let Some(mut code) = hex.and_then(|hex| u32::from_str_radix(hex, 16).ok()) else {
                return self.error("invalid Unicode escape", start);
            };
            rest = &rest[skip + digits..];
            if let Some(high) = high.take() {
                code = combine_surrogates(high, code);
            } else if (0xD800..0xDC00).contains(&code) {
                high = Some(code);
                continue;
            }
            match char::from_u32(code) {
                Some(c) if c != '\0' => value.push(c),
                _ => return self.error("invalid Unicode escape value", start),
            }
        }
        if high.is_some() {
            return self.error("invalid Unicode surrogate pair", start);
        }
        Ok(value)
    }
}

/// Returns an invalid code point if `low` is not a low surrogate.
fn combine_surrogates(high: u32, low: u32) -> u32 {
    if (0xDC00..0xE000).contains(&low) {
        0x10000 + ((high - 0xD800) << 10) + (low - 0xDC00)
    } else {
        u32::MAX
    }
}
