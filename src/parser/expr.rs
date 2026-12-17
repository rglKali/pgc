//! Expressions.

use super::types::plain;
use super::*;
use crate::power;

/// Which grammar rule an expression follows.
#[derive(Clone, Copy, PartialEq)]
enum Mode {
    /// `a_expr`
    Full,
    /// `b_expr`: no `AND`, `OR`, `NOT`, `IN`, `LIKE`, `IS NULL`, ... outside
    /// of parentheses. Used where those words would be ambiguous.
    Restricted,
}

/// An operator-like construct that follows a complete operand.
enum Infix {
    Or,
    And,
    Operator(String),
    QualifiedOperator,
    Is,
    IsNull(bool),
    In,
    Between,
    Like(LikeKind),
    Overlaps,
    At,
    Collate,
    Cast,
}

fn operator(symbol: impl Into<String>) -> Operator {
    Operator { schema: None, symbol: symbol.into() }
}

impl Parser<'_> {
    pub(super) fn parse_expr(&mut self) -> Result<Expr> {
        self.parse_expr_bp(power::LOWEST, Mode::Full)
    }

    /// See [`Mode::Restricted`].
    pub(super) fn parse_restricted_expr(&mut self) -> Result<Expr> {
        self.parse_expr_bp(power::LOWEST, Mode::Restricted)
    }

    pub(super) fn parse_boxed_expr(&mut self) -> Result<Box<Expr>> {
        self.parse_expr().map(Box::new)
    }

    fn expr(&self, start: usize, kind: ExprKind) -> Expr {
        Expr { kind, span: self.span_from(start) }
    }

    /// Parses an expression made of constructs that bind at least as tightly
    /// as `min`.
    fn parse_expr_bp(&mut self, min: u8, mode: Mode) -> Result<Expr> {
        self.nested(|p| {
            let start = p.start();
            let mut left = p.parse_prefix(mode)?;
            // Comparisons and the like do not associate: after `a < b`, only a
            // looser construct may follow.
            let mut limit = u8::MAX;
            while let Some((infix, negated, bp)) = p.peek_infix(mode) {
                if bp < min {
                    break;
                }
                // Not just a `break`: in `NOT a < b < c`, the caller would go
                // on to parse `(NOT a < b) < c`.
                if bp >= limit {
                    return p.fail(ErrorKind::Syntax, "comparisons cannot be chained without parentheses");
                }
                let open_ended;
                (left, open_ended) = p.parse_infix(start, left, infix, negated, mode)?;
                let associates = !matches!(bp, power::IS | power::COMPARISON | power::PATTERN);
                limit = if associates || !open_ended { u8::MAX } else { bp };
            }
            Ok(left)
        })
    }

    fn parse_operand(&mut self, min: u8, mode: Mode) -> Result<Box<Expr>> {
        self.parse_expr_bp(min, mode).map(Box::new)
    }

    fn parse_prefix(&mut self, mode: Mode) -> Result<Expr> {
        let start = self.start();
        if mode == Mode::Full && self.eat(K::Not) {
            let operand = self.parse_operand(power::NOT, mode)?;
            return Ok(self.expr(start, ExprKind::Not(operand)));
        }
        if mode == Mode::Full && self.eat(K::Default) {
            return Ok(self.expr(start, ExprKind::Default));
        }
        let (op, bp) = match self.peek() {
            T::Op(symbol) if matches!(&symbol[..], "+" | "-") => {
                let op = operator(symbol.clone());
                self.bump();
                (op, power::SIGN)
            }
            T::Op(symbol) if power::of_operator(symbol) == power::OTHER => {
                let op = operator(symbol.clone());
                self.bump();
                (op, power::OTHER + 1)
            }
            T::Keyword(K::Operator) if self.nth_at(1, T::LParen) => {
                (self.parse_qualified_operator()?, power::OTHER + 1)
            }
            _ => return self.parse_primary(),
        };
        let expr = self.parse_operand(bp, mode)?;
        Ok(self.expr(start, ExprKind::Unary { op, expr }))
    }

    /// The infix construct at the current position, whether it starts with
    /// `NOT`, and its binding power. Consumes nothing.
    fn peek_infix(&self, mode: Mode) -> Option<(Infix, bool, u8)> {
        let common = match self.peek() {
            T::Cast => Some((Infix::Cast, power::CAST)),
            T::Op(symbol) => Some((Infix::Operator(symbol.clone()), power::of_operator(symbol))),
            T::Keyword(K::Operator) if self.nth_at(1, T::LParen) => {
                Some((Infix::QualifiedOperator, power::OTHER))
            }
            T::Keyword(K::Is) => {
                let test = self.nth(if self.nth_at(1, K::Not) { 2 } else { 1 });
                let restricted = matches!(test, T::Keyword(K::Distinct | K::Document));
                (mode == Mode::Full || restricted).then_some((Infix::Is, power::IS))
            }
            _ => None,
        };
        if let Some((infix, bp)) = common {
            return Some((infix, false, bp));
        }
        if mode == Mode::Restricted {
            return None;
        }

        let negated = self.at(K::Not);
        let T::Keyword(keyword) = self.nth(usize::from(negated)) else { return None };
        let (infix, bp) = match keyword {
            K::In => (Infix::In, power::PATTERN),
            K::Between => (Infix::Between, power::PATTERN),
            K::Like => (Infix::Like(LikeKind::Like), power::PATTERN),
            K::Ilike => (Infix::Like(LikeKind::ILike), power::PATTERN),
            // `substring(a SIMILAR b ESCAPE c)` has no `TO`.
            K::Similar if self.nth_at(usize::from(negated) + 1, K::To) => {
                (Infix::Like(LikeKind::SimilarTo), power::PATTERN)
            }
            _ if negated => return None,
            K::Or => (Infix::Or, power::OR),
            K::And => (Infix::And, power::AND),
            K::Isnull => (Infix::IsNull(true), power::IS),
            K::Notnull => (Infix::IsNull(false), power::IS),
            K::Overlaps => (Infix::Overlaps, power::OTHER),
            K::At if matches!(self.nth(1), T::Keyword(K::Time | K::Local)) => (Infix::At, power::AT),
            K::Collate => (Infix::Collate, power::COLLATE),
            _ => return None,
        };
        Some((infix, negated, bp))
    }

    /// Also returns whether the construct ends with an operand, as opposed to
    /// a fixed token such as `NULL` or `)`.
    fn parse_infix(
        &mut self,
        start: usize,
        left: Expr,
        infix: Infix,
        negated: bool,
        mode: Mode,
    ) -> Result<(Expr, bool)> {
        let left = Box::new(left);
        if negated {
            self.bump();
        }
        if !matches!(infix, Infix::QualifiedOperator) {
            self.bump();
        }
        let mut open_ended = true;
        let kind = match infix {
            Infix::Or => ExprKind::Or(left, self.parse_operand(power::OR + 1, mode)?),
            Infix::And => ExprKind::And(left, self.parse_operand(power::AND + 1, mode)?),
            Infix::Operator(symbol) => {
                let bp = power::of_operator(&symbol);
                return self.parse_operator_operand(start, left, operator(symbol), bp, mode);
            }
            Infix::QualifiedOperator => {
                let op = self.parse_qualified_operator()?;
                return self.parse_operator_operand(start, left, op, power::OTHER, mode);
            }
            Infix::Is => {
                let negated = self.eat(K::Not);
                if self.eat(K::Distinct) {
                    self.expect(K::From)?;
                    let right = self.parse_operand(power::IS + 1, mode)?;
                    ExprKind::IsDistinctFrom { left, right, negated }
                } else {
                    open_ended = false;
                    ExprKind::Is { expr: left, test: self.parse_is_test()?, negated }
                }
            }
            Infix::IsNull(is_null) => {
                open_ended = false;
                ExprKind::Is { expr: left, test: IsTest::Null, negated: !is_null }
            }
            Infix::In => {
                open_ended = false;
                if self.at_query_parens() {
                    let query = self.parse_parenthesized_query()?;
                    ExprKind::InSubquery { expr: left, query, negated }
                } else {
                    let list = self.paren_list(Self::parse_expr)?;
                    ExprKind::InList { expr: left, list, negated }
                }
            }
            Infix::Between => {
                let symmetric = self.eat(K::Symmetric);
                if !symmetric {
                    self.eat(K::Asymmetric);
                }
                let low = self.parse_operand(power::LOWEST, Mode::Restricted)?;
                self.expect(K::And)?;
                let high = self.parse_operand(power::PATTERN + 1, mode)?;
                ExprKind::Between { expr: left, low, high, symmetric, negated }
            }
            Infix::Like(kind) => {
                if kind == LikeKind::SimilarTo {
                    self.expect(K::To)?;
                } else if let Some(quantifier) = self.eat_quantifier() {
                    let symbol = match (kind, negated) {
                        (LikeKind::Like, false) => "~~",
                        (LikeKind::Like, true) => "!~~",
                        (_, false) => "~~*",
                        (_, true) => "!~~*",
                    };
                    let right = self.parse_quantified_operand()?;
                    let kind = ExprKind::Quantified { left, op: operator(symbol), quantifier, right };
                    return Ok((self.expr(start, kind), false));
                }
                let pattern = self.parse_operand(power::PATTERN + 1, mode)?;
                let escape = if self.eat(K::Escape) {
                    Some(self.parse_operand(power::PATTERN + 1, mode)?)
                } else {
                    None
                };
                ExprKind::Like { expr: left, kind, pattern, escape, negated }
            }
            Infix::Overlaps => {
                let right = self.parse_primary()?;
                match (left.kind, right.kind) {
                    (ExprKind::Row { items: mut args, .. }, ExprKind::Row { items: right, .. })
                        if args.len() == 2 && right.len() == 2 =>
                    {
                        args.extend(right);
                        self.catalog_call(start, "overlaps", args)
                    }
                    _ => {
                        return self.fail(ErrorKind::Syntax, "OVERLAPS needs a pair of values on each side");
                    }
                }
            }
            Infix::At => {
                // `AT` is consumed; the next token is `TIME` or `LOCAL`.
                let zone = if self.eat(K::Local) {
                    open_ended = false;
                    None
                } else {
                    self.expect_all(&[K::Time, K::Zone])?;
                    Some(self.parse_operand(power::AT + 1, mode)?)
                };
                ExprKind::AtTimeZone { expr: left, zone }
            }
            Infix::Collate => ExprKind::Collate { expr: left, collation: self.parse_object_name()? },
            Infix::Cast => ExprKind::Cast { expr: left, data_type: Box::new(self.parse_data_type()?) },
        };
        Ok((self.expr(start, kind), open_ended))
    }

    /// The right side of a binary operator, possibly `ANY (...)` or `ALL (...)`.
    fn parse_operator_operand(
        &mut self,
        start: usize,
        left: Box<Expr>,
        op: Operator,
        bp: u8,
        mode: Mode,
    ) -> Result<(Expr, bool)> {
        if mode == Mode::Full
            && let Some(quantifier) = self.eat_quantifier()
        {
            let right = self.parse_quantified_operand()?;
            let kind = ExprKind::Quantified { left, op, quantifier, right };
            return Ok((self.expr(start, kind), false));
        }
        let right = self.parse_operand(bp + 1, mode)?;
        Ok((self.expr(start, ExprKind::Binary { left, op, right }), true))
    }

    fn eat_quantifier(&mut self) -> Option<Quantifier> {
        if self.eat(K::Any) || self.eat(K::Some) {
            Some(Quantifier::Any)
        } else if self.eat(K::All) {
            Some(Quantifier::All)
        } else {
            None
        }
    }

    fn parse_quantified_operand(&mut self) -> Result<QuantifiedOperand> {
        if self.at_query_parens() {
            return Ok(QuantifiedOperand::Subquery(self.parse_parenthesized_query()?));
        }
        Ok(QuantifiedOperand::Array(self.parenthesized(Self::parse_boxed_expr)?))
    }

    /// `OPERATOR(schema.op)`
    fn parse_qualified_operator(&mut self) -> Result<Operator> {
        self.expect(K::Operator)?;
        self.parenthesized(Self::parse_any_operator)
    }

    /// `op` or `schema.op`
    pub(super) fn parse_any_operator(&mut self) -> Result<Operator> {
        let mut schema = Vec::new();
        while !matches!(self.peek(), T::Op(_)) {
            schema.push(self.parse_col_id()?);
            self.expect(T::Dot)?;
        }
        let T::Op(symbol) = self.peek().clone() else { return self.unexpected("an operator") };
        self.bump();
        let schema = if schema.is_empty() { None } else { Some(ObjectName(schema)) };
        Ok(Operator { schema, symbol })
    }

    fn parse_is_test(&mut self) -> Result<IsTest> {
        for (keyword, test) in [
            (K::Null, IsTest::Null),
            (K::True, IsTest::True),
            (K::False, IsTest::False),
            (K::Unknown, IsTest::Unknown),
            (K::Document, IsTest::Document),
            (K::Normalized, IsTest::Normalized(None)),
        ] {
            if self.eat(keyword) {
                return Ok(test);
            }
        }
        if let Some(form) = self.eat_normal_form() {
            self.expect(K::Normalized)?;
            return Ok(IsTest::Normalized(Some(form)));
        }
        if !self.eat(K::Json) {
            return self.unexpected("NULL, TRUE, FALSE, UNKNOWN, DISTINCT FROM or another IS test");
        }
        let kind = if self.eat(K::Array) {
            JsonKind::Array
        } else if self.eat(K::Object) {
            JsonKind::Object
        } else if self.eat(K::Scalar) {
            JsonKind::Scalar
        } else {
            self.eat(K::Value);
            JsonKind::Value
        };
        let unique_keys = self.eat_all(&[K::With, K::Unique]);
        if unique_keys || self.eat_all(&[K::Without, K::Unique]) {
            self.eat(K::Keys);
        }
        Ok(IsTest::Json { kind, unique_keys })
    }

    fn eat_normal_form(&mut self) -> Option<NormalForm> {
        let forms = [
            (K::Nfc, NormalForm::Nfc),
            (K::Nfd, NormalForm::Nfd),
            (K::Nfkc, NormalForm::Nfkc),
            (K::Nfkd, NormalForm::Nfkd),
        ];
        forms.into_iter().find_map(|(keyword, form)| self.eat(keyword).then_some(form))
    }

    // --------------------------------------------------------------- primaries

    /// An operand without any operators around it (`c_expr`).
    pub(super) fn parse_primary(&mut self) -> Result<Expr> {
        let start = self.start();
        let literal = match self.peek().clone() {
            T::Integer(value) => Literal::Integer(value),
            T::Number(text) => Literal::Number(text),
            T::String(value) => Literal::String(value),
            T::BitString(value) => Literal::Bit(value),
            T::HexString(value) => Literal::Hex(value),
            T::Keyword(K::Null) => Literal::Null,
            T::Keyword(K::True) => Literal::Bool(true),
            T::Keyword(K::False) => Literal::Bool(false),
            T::Param(number) => {
                self.bump();
                let param = self.expr(start, ExprKind::Param(number));
                return self.parse_indirection(start, param);
            }
            T::LParen => return self.parse_parens(),
            T::Keyword(keyword) => {
                return match self.parse_keyword_expr(keyword)? {
                    Some(kind) => Ok(self.expr(start, kind)),
                    None => self.parse_name_expr(),
                };
            }
            T::Ident(_) => return self.parse_name_expr(),
            T::Op(op) if op == "*" => {
                return self.fail(ErrorKind::Syntax, "`*` is not allowed here");
            }
            _ => return self.unexpected("an expression"),
        };
        self.bump();
        Ok(self.expr(start, ExprKind::Literal(literal)))
    }

    /// `(expr)`, `(a, b)` or `(SELECT ...)`
    fn parse_parens(&mut self) -> Result<Expr> {
        let start = self.start();
        if self.at_query_parens() {
            let query = self.parse_parenthesized_query()?;
            let query = self.expr(start, ExprKind::Subquery(query));
            return self.parse_indirection(start, query);
        }
        let mut items = self.paren_list(Self::parse_expr)?;
        if items.len() > 1 {
            return Ok(self.expr(start, ExprKind::Row { items, explicit: false }));
        }
        let mut inner = items.remove(0);
        inner.span = self.span_from(start);
        self.parse_indirection(start, inner)
    }

    /// Subscripts and field accesses after `base`.
    fn parse_indirection(&mut self, start: usize, base: Expr) -> Result<Expr> {
        let path = self.parse_indirection_path()?;
        if path.is_empty() {
            return Ok(base);
        }
        Ok(self.expr(start, ExprKind::Indirection { base: Box::new(base), path }))
    }

    pub(super) fn parse_indirection_path(&mut self) -> Result<Vec<Indirection>> {
        let mut path = Vec::new();
        loop {
            if self.eat(T::Dot) {
                if self.eat("*") {
                    path.push(Indirection::Wildcard);
                    return Ok(path);
                }
                path.push(Indirection::Field(self.parse_label()?));
            } else if self.eat(T::LBracket) {
                let lower = if self.at(T::Colon) { None } else { Some(self.parse_expr()?) };
                if self.eat(T::Colon) {
                    let upper = if self.at(T::RBracket) { None } else { Some(self.parse_expr()?) };
                    path.push(Indirection::Slice { lower, upper });
                } else if let Some(index) = lower {
                    path.push(Indirection::Subscript(index));
                }
                self.expect(T::RBracket)?;
            } else {
                return Ok(path);
            }
        }
    }

    /// Column references, function calls, and `type 'literal'`.
    fn parse_name_expr(&mut self) -> Result<Expr> {
        let start = self.start();
        if !self.nth_is_name(0, NON_RESERVED) {
            return self.unexpected("an expression");
        }
        // With a single part, the category of the keyword matters.
        let is_function = self.nth_is_name(0, TYPE_FUNC_NAME);
        let is_column = self.nth_is_name(0, COL_ID);

        let mut parts = vec![self.parse_non_reserved()?];
        while self.at(T::Dot) {
            if !is_column {
                return self.unexpected("`(`");
            }
            self.bump();
            if self.eat("*") {
                return Ok(self.expr(start, ExprKind::Wildcard(Some(ObjectName(parts)))));
            }
            parts.push(self.parse_label()?);
        }
        let callable = is_function || parts.len() > 1;
        let name = ObjectName(parts);

        match self.peek() {
            T::LParen if callable => {
                let call = self.parse_call(name)?;
                let plain_call = call.args.iter().all(|arg| arg.name.is_none() && !arg.variadic)
                    && !(call.args.is_empty() || call.distinct)
                    && call.order_by.is_empty();
                if plain_call && matches!(self.peek(), T::String(_)) {
                    let modifiers = call.args.into_iter().map(|arg| arg.value).collect();
                    return self.parse_typed_literal(start, DataType { modifiers, ..plain(call.name) });
                }
                Ok(self.expr(start, ExprKind::Function(Box::new(call))))
            }
            T::LParen => self.unsupported(format!("{}(...)", name.name().to_uppercase())),
            T::String(_) if callable => self.parse_typed_literal(start, plain(name)),
            _ if is_column => {
                let column = self.expr(start, ExprKind::Column(name));
                self.parse_indirection(start, column)
            }
            _ => self.unexpected("`(`"),
        }
    }

    fn parse_typed_literal(&mut self, start: usize, data_type: DataType) -> Result<Expr> {
        let literal_start = self.start();
        let value = Literal::String(self.parse_string()?);
        let expr = Box::new(self.expr(literal_start, ExprKind::Literal(value)));
        Ok(self.expr(start, ExprKind::Cast { expr, data_type: Box::new(data_type) }))
    }

    /// The arguments and trailing clauses of a function call.
    pub(super) fn parse_call(&mut self, name: ObjectName) -> Result<FunctionCall> {
        let mut call = function_call(name, vec![]);
        self.mark_function();
        self.expect(T::LParen)?;
        if self.at("*") && self.nth_at(1, T::RParen) {
            self.bump();
            call.star = true;
        } else if !self.at(T::RParen) {
            call.distinct = self.eat(K::Distinct);
            if !call.distinct {
                self.eat(K::All);
            }
            call.args = self.parse_call_args()?;
            call.order_by = self.opt_order_by()?;
        }
        self.expect(T::RParen)?;

        if self.eat_all(&[K::Within, K::Group]) {
            call.within_group = self.parenthesized(|p| {
                p.expect_all(&[K::Order, K::By])?;
                p.comma_separated(Self::parse_order_by_item)
            })?;
        }
        if self.at(K::Filter) && self.nth_at(1, T::LParen) {
            self.bump();
            call.filter = Some(self.parenthesized(|p| {
                p.expect(K::Where)?;
                p.parse_expr()
            })?);
        }
        if self.at(K::Over) && (self.nth_at(1, T::LParen) || self.nth_is_col_id(1)) {
            self.bump();
            call.over = Some(if self.at(T::LParen) {
                Over::Spec(Box::new(self.parse_window_spec()?))
            } else {
                Over::Named(self.parse_col_id()?)
            });
        }
        Ok(call)
    }

    fn parse_call_args(&mut self) -> Result<Vec<FunctionArg>> {
        let mut args = Vec::new();
        loop {
            let variadic = self.eat(K::Variadic);
            let named = self.nth_is_name(0, TYPE_FUNC_NAME) && matches!(self.nth(1), T::Arrow | T::Assign);
            let name = if named {
                let name = self.parse_name(TYPE_FUNC_NAME)?;
                self.bump();
                Some(name)
            } else {
                None
            };
            args.push(FunctionArg { name, value: self.parse_expr()?, variadic });
            // VARIADIC is only allowed on the last argument.
            if variadic || !self.eat(T::Comma) {
                return Ok(args);
            }
        }
    }

    /// Expressions introduced by a keyword. `None` means that the keyword is
    /// used as an ordinary name.
    fn parse_keyword_expr(&mut self, keyword: K) -> Result<Option<ExprKind>> {
        let start = self.start();
        if let Some(kind) = self.parse_sql_value(keyword)? {
            return Ok(Some(kind));
        }
        if self.at_typed_literal(keyword)
            && let Some(mut data_type) = self.parse_builtin_type(true)?
        {
            let mut cast = self.parse_typed_literal(start, data_type.clone())?.kind;
            if keyword == K::Interval && data_type.modifiers.is_empty() {
                (data_type.interval_fields, data_type.modifiers) = self.parse_interval_fields()?;
                if let ExprKind::Cast { data_type: target, .. } = &mut cast {
                    **target = data_type;
                }
            }
            return Ok(Some(cast));
        }

        // Constructs that do not start with `KEYWORD (`.
        match keyword {
            K::Case => return self.parse_case().map(Some),
            K::Array => {
                self.bump();
                return Ok(Some(if self.at(T::LBracket) {
                    self.parse_array_elements()?
                } else if self.at_query_parens() {
                    ExprKind::ArraySubquery(self.parse_parenthesized_query()?)
                } else {
                    return self.unexpected("`[` or a subquery");
                }));
            }
            K::Collation if self.nth_at(1, K::For) => {
                self.pos += 2;
                let arg = self.parenthesized(Self::parse_expr)?;
                return Ok(Some(self.catalog_call(start, "pg_collation_for", vec![arg])));
            }
            _ => {}
        }
        if !self.nth_at(1, T::LParen) {
            return Ok(None);
        }

        let kind = match keyword {
            K::Exists => {
                self.bump();
                if !self.at_query_parens() {
                    self.bump();
                    return self.unexpected("a subquery");
                }
                ExprKind::Exists(self.parse_parenthesized_query()?)
            }
            K::Row => {
                self.bump();
                self.expect(T::LParen)?;
                let items = if self.at(T::RParen) { vec![] } else { self.comma_separated(Self::parse_expr)? };
                self.expect(T::RParen)?;
                ExprKind::Row { items, explicit: true }
            }
            K::Cast => {
                self.bump();
                self.expect(T::LParen)?;
                let expr = self.parse_boxed_expr()?;
                self.expect(K::As)?;
                let data_type = Box::new(self.parse_data_type()?);
                self.expect(T::RParen)?;
                ExprKind::Cast { expr, data_type }
            }
            K::Coalesce => ExprKind::Coalesce(self.parse_keyword_args()?),
            K::Greatest => ExprKind::Greatest(self.parse_keyword_args()?),
            K::Least => ExprKind::Least(self.parse_keyword_args()?),
            K::Grouping => ExprKind::Grouping(self.parse_keyword_args()?),
            K::Nullif => {
                self.bump();
                self.expect(T::LParen)?;
                let left = self.parse_boxed_expr()?;
                self.expect(T::Comma)?;
                let right = self.parse_boxed_expr()?;
                self.expect(T::RParen)?;
                ExprKind::NullIf(left, right)
            }
            K::Extract | K::Position | K::Overlay | K::Substring | K::Trim | K::Normalize => {
                self.bump();
                self.expect(T::LParen)?;
                let kind = self.parse_special_call(start, keyword)?;
                self.expect(T::RParen)?;
                kind
            }
            // These can also be called like ordinary functions.
            K::JsonObject | K::JsonArray | K::JsonScalar | K::MergeAction => {
                let name = self.parse_non_reserved()?;
                match self.parse_call(ObjectName(vec![name])) {
                    Ok(call) => ExprKind::Function(Box::new(call)),
                    Err(_) if self.at_json_syntax() => {
                        return self.unsupported("SQL/JSON constructor syntax");
                    }
                    Err(error) => return Err(error),
                }
            }
            _ => return Ok(None),
        };
        Ok(Some(kind))
    }

    /// Whether parsing stopped at something like `JSON_OBJECT('a': 1 ABSENT ON NULL)`.
    fn at_json_syntax(&self) -> bool {
        matches!(
            self.peek(),
            T::Colon
                | T::Keyword(
                    K::Value
                        | K::Format
                        | K::Null
                        | K::Absent
                        | K::Returning
                        | K::Select
                        | K::With
                        | K::Without
                )
        )
    }

    fn parse_keyword_args(&mut self) -> Result<Vec<Expr>> {
        self.bump();
        self.paren_list(Self::parse_expr)
    }

    fn catalog_call(&self, start: usize, name: &str, args: Vec<Expr>) -> ExprKind {
        let span = self.span_from(start);
        let ident = |name: &str| Ident { name: name.into(), span };
        let name = ObjectName(vec![ident("pg_catalog"), ident(name)]);
        let args = args.into_iter().map(|value| FunctionArg { name: None, value, variadic: false });
        ExprKind::Function(Box::new(function_call(name, args.collect())))
    }

    fn unqualified_call(&self, start: usize, name: &str, args: Vec<FunctionArg>) -> ExprKind {
        let name = ObjectName(vec![Ident { name: name.into(), span: self.span_from(start) }]);
        ExprKind::Function(Box::new(function_call(name, args)))
    }

    /// Functions whose arguments are separated by keywords, after the `(`.
    fn parse_special_call(&mut self, start: usize, keyword: K) -> Result<ExprKind> {
        let mut name = keyword.as_str();
        let args = match keyword {
            K::Extract => {
                let field_start = self.start();
                let field = match self.peek() {
                    T::String(_) => self.parse_string()?,
                    _ => self.parse_label()?.name,
                };
                let field = self.expr(field_start, ExprKind::Literal(Literal::String(field)));
                self.expect(K::From)?;
                vec![field, self.parse_expr()?]
            }
            K::Position => {
                let needle = self.parse_restricted_expr()?;
                self.expect(K::In)?;
                vec![self.parse_restricted_expr()?, needle]
            }
            K::Normalize => {
                let mut args = vec![self.parse_expr()?];
                if self.eat(T::Comma) {
                    let form_start = self.start();
                    if self.eat_normal_form().is_none() {
                        return self.unexpected("NFC, NFD, NFKC or NFKD");
                    }
                    let form = self.source[form_start..self.span_from(form_start).end].to_uppercase();
                    args.push(self.expr(form_start, ExprKind::Literal(Literal::String(form))));
                }
                args
            }
            K::Trim => {
                name = "btrim";
                if self.eat(K::Leading) {
                    name = "ltrim";
                } else if self.eat(K::Trailing) {
                    name = "rtrim";
                } else {
                    self.eat(K::Both);
                }
                // trim([chars] FROM text) or trim(text, chars)
                let chars = if self.at(K::From) { None } else { Some(self.parse_expr()?) };
                if self.eat(K::From) {
                    let mut args = self.comma_separated(Self::parse_expr)?;
                    args.extend(chars);
                    args
                } else {
                    let mut args: Vec<_> = chars.into_iter().collect();
                    while self.eat(T::Comma) {
                        args.push(self.parse_expr()?);
                    }
                    args
                }
            }
            K::Overlay | K::Substring => {
                let named = matches!(self.nth(1), T::Arrow | T::Assign);
                if self.at(T::RParen) || self.at(K::Variadic) || named {
                    let args = if self.at(T::RParen) { vec![] } else { self.parse_call_args()? };
                    return Ok(self.unqualified_call(start, name, args));
                }
                let text = self.parse_expr()?;
                if self.at(T::Comma) || self.at(T::RParen) {
                    // Without the special syntax, this is an ordinary call.
                    let mut args = vec![FunctionArg { name: None, value: text, variadic: false }];
                    if self.eat(T::Comma) {
                        args.extend(self.parse_call_args()?);
                    }
                    return Ok(self.unqualified_call(start, name, args));
                }
                if keyword == K::Substring {
                    self.parse_substring_args(text)?
                } else {
                    self.expect(K::Placing)?;
                    let mut args = vec![text, self.parse_expr()?];
                    self.expect(K::From)?;
                    args.push(self.parse_expr()?);
                    if self.eat(K::For) {
                        args.push(self.parse_expr()?);
                    }
                    args
                }
            }
            _ => unreachable!("only called for the keywords above"),
        };
        Ok(self.catalog_call(start, name, args))
    }

    fn parse_substring_args(&mut self, text: Expr) -> Result<Vec<Expr>> {
        if self.eat(K::Similar) {
            let pattern = self.parse_expr()?;
            self.expect(K::Escape)?;
            return Ok(vec![text, pattern, self.parse_expr()?]);
        }
        let (mut from, mut count) = (None, None);
        loop {
            if from.is_none() && self.eat(K::From) {
                from = Some(self.parse_expr()?);
            } else if count.is_none() && self.eat(K::For) {
                count = Some(self.parse_expr()?);
            } else {
                break;
            }
        }
        if from.is_none() && count.is_none() {
            return self.unexpected("FROM, FOR or SIMILAR");
        }
        let from = from.unwrap_or(Expr {
            // `substring(x FOR n)` starts at the first character.
            kind: ExprKind::Literal(Literal::Integer(1)),
            span: text.span,
        });
        Ok([text, from].into_iter().chain(count).collect())
    }

    fn parse_case(&mut self) -> Result<ExprKind> {
        self.expect(K::Case)?;
        let operand = if self.at(K::When) { None } else { Some(self.parse_boxed_expr()?) };
        let mut branches = Vec::new();
        while branches.is_empty() || self.at(K::When) {
            self.expect(K::When)?;
            let when = self.parse_expr()?;
            self.expect(K::Then)?;
            branches.push(CaseBranch { when, then: self.parse_expr()? });
        }
        let otherwise = if self.eat(K::Else) { Some(self.parse_boxed_expr()?) } else { None };
        self.expect(K::End)?;
        Ok(ExprKind::Case { operand, branches, otherwise })
    }

    /// `[1, 2]` or `[[1, 2], [3, 4]]`
    fn parse_array_elements(&mut self) -> Result<ExprKind> {
        self.expect(T::LBracket)?;
        let elements = if self.at(T::RBracket) {
            vec![]
        } else if self.at(T::LBracket) {
            self.comma_separated(|p| {
                let start = p.start();
                let kind = p.nested(Self::parse_array_elements)?;
                Ok(p.expr(start, kind))
            })?
        } else {
            self.comma_separated(Self::parse_expr)?
        };
        self.expect(T::RBracket)?;
        Ok(ExprKind::Array(elements))
    }

    /// `CURRENT_DATE` and the like, which look like names but are calls.
    fn parse_sql_value(&mut self, keyword: K) -> Result<Option<ExprKind>> {
        use SqlValueFunction::*;
        let (function, has_precision) = match keyword {
            K::CurrentDate => (CurrentDate, false),
            K::CurrentTime => (CurrentTime, true),
            K::CurrentTimestamp => (CurrentTimestamp, true),
            K::Localtime => (LocalTime, true),
            K::Localtimestamp => (LocalTimestamp, true),
            K::CurrentRole => (CurrentRole, false),
            K::CurrentUser => (CurrentUser, false),
            K::SessionUser => (SessionUser, false),
            K::SystemUser => (SystemUser, false),
            K::User => (User, false),
            K::CurrentCatalog => (CurrentCatalog, false),
            // `current_schema()` is an ordinary function call.
            K::CurrentSchema if !self.nth_at(1, T::LParen) => (CurrentSchema, false),
            _ => return Ok(None),
        };
        self.bump();
        let precision = if has_precision && self.at(T::LParen) {
            Some(self.parenthesized(|p| match *p.peek() {
                T::Integer(value) if u32::try_from(value).is_ok() => {
                    p.bump();
                    Ok(value as u32)
                }
                _ => p.unexpected("an integer"),
            })?)
        } else {
            None
        };
        Ok(Some(ExprKind::SqlValue { function, precision }))
    }

    /// Whether a type keyword starts a typed literal such as
    /// `timestamp with time zone '...'`, as opposed to being a column name.
    fn at_typed_literal(&self, keyword: K) -> bool {
        let next = self.nth(1);
        let literal_follows = matches!(next, T::String(_) | T::LParen);
        match keyword {
            K::Int | K::Integer | K::Smallint | K::Bigint | K::Real | K::Boolean | K::Json => {
                matches!(next, T::String(_))
            }
            K::Float | K::Decimal | K::Dec | K::Numeric | K::Interval | K::Varchar => literal_follows,
            K::Double => self.nth_at(1, K::Precision) && matches!(self.nth(2), T::String(_)),
            K::Bit | K::Char | K::Character | K::Nchar => literal_follows || self.nth_at(1, K::Varying),
            K::National => matches!(next, T::Keyword(K::Char | K::Character)),
            K::Time | K::Timestamp => {
                literal_follows || matches!(next, T::Keyword(K::With | K::Without)) && self.nth_at(2, K::Time)
            }
            _ => false,
        }
    }
}

fn function_call(name: ObjectName, args: Vec<FunctionArg>) -> FunctionCall {
    FunctionCall {
        name,
        args,
        star: false,
        distinct: false,
        order_by: vec![],
        within_group: vec![],
        filter: None,
        over: None,
    }
}
