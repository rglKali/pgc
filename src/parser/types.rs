//! Data types.

use super::*;

impl Parser<'_> {
    pub(super) fn parse_data_type(&mut self) -> Result<DataType> {
        let setof = self.eat(K::Setof);
        let mut data_type = match self.parse_builtin_type(false)? {
            Some(data_type) => data_type,
            None => {
                let from = self.pos;
                let first = self.parse_name(TYPE_FUNC_NAME)?;
                let name = self.parse_name_rest(first)?;
                self.mark_type(from);
                let modifiers = self.opt_paren_list(Self::parse_expr)?;
                DataType { modifiers, ..plain(name) }
            }
        };
        data_type.setof = setof;
        self.parse_array_dims(&mut data_type)?;
        Ok(data_type)
    }

    /// A data type in a function signature, where `tbl.col%TYPE` is allowed.
    pub(super) fn parse_function_type(&mut self) -> Result<DataType> {
        let mut data_type = self.parse_data_type()?;
        if data_type.name.0.len() > 1 && self.at("%") && self.nth_at(1, K::Type) {
            self.pos += 2;
            data_type.column_type = true;
        }
        Ok(data_type)
    }

    fn parse_array_dims(&mut self, data_type: &mut DataType) -> Result<()> {
        if self.eat(K::Array) {
            let size = if self.eat(T::LBracket) {
                let size = self.parse_signed_integer()?;
                self.expect(T::RBracket)?;
                Some(size)
            } else {
                None
            };
            data_type.array_dims.push(size);
            return Ok(());
        }
        while self.eat(T::LBracket) {
            let size = if self.at(T::RBracket) { None } else { Some(self.parse_signed_integer()?) };
            self.expect(T::RBracket)?;
            data_type.array_dims.push(size);
        }
        Ok(())
    }

    /// Types spelled with keywords. `constant` is set for the type of a typed
    /// literal, where `char 'abc'` does not mean `char(1)`.
    pub(super) fn parse_builtin_type(&mut self, constant: bool) -> Result<Option<DataType>> {
        let from = self.pos;
        let data_type = self.parse_builtin_type_words(constant)?;
        if data_type.is_some() {
            self.mark_type(from);
        }
        Ok(data_type)
    }

    fn parse_builtin_type_words(&mut self, constant: bool) -> Result<Option<DataType>> {
        let start = self.start();
        let T::Keyword(keyword) = *self.peek() else { return Ok(None) };
        if keyword == K::Double && !self.nth_at(1, K::Precision) {
            return Ok(None);
        }

        let mut modifiers = Vec::new();
        let mut interval_fields = None;
        let fixed = |p: &mut Self, name| {
            p.bump();
            name
        };
        let name = match keyword {
            K::Int | K::Integer => fixed(self, "int4"),
            K::Smallint => fixed(self, "int2"),
            K::Bigint => fixed(self, "int8"),
            K::Real => fixed(self, "float4"),
            K::Boolean => fixed(self, "bool"),
            K::Json => fixed(self, "json"),
            K::Double => {
                self.expect_all(&[K::Double, K::Precision])?;
                "float8"
            }
            K::Float => {
                self.bump();
                if self.eat(T::LParen) {
                    let name = match self.peek() {
                        T::Integer(1..=24) => "float4",
                        T::Integer(25..=53) => "float8",
                        _ => return self.unexpected("a precision between 1 and 53"),
                    };
                    self.bump();
                    self.expect(T::RParen)?;
                    name
                } else {
                    "float8"
                }
            }
            K::Decimal | K::Dec | K::Numeric => {
                self.bump();
                modifiers = self.opt_paren_list(Self::parse_expr)?;
                "numeric"
            }
            K::Bit => {
                self.bump();
                let varying = self.eat(K::Varying);
                modifiers = self.opt_paren_list(Self::parse_expr)?;
                if !varying && modifiers.is_empty() && !constant {
                    modifiers.push(self.implied_one(start));
                }
                if varying { "varbit" } else { "bit" }
            }
            K::Varchar | K::Character | K::Char | K::Nchar | K::National => {
                self.bump();
                if keyword == K::National && !self.eat(K::Character) {
                    self.expect(K::Char)?;
                }
                let varying = keyword == K::Varchar || self.eat(K::Varying);
                if self.at(T::LParen) {
                    modifiers.push(self.parenthesized(Self::parse_integer_expr)?);
                } else if !varying && !constant {
                    modifiers.push(self.implied_one(start));
                }
                if varying { "varchar" } else { "bpchar" }
            }
            K::Time | K::Timestamp => {
                self.bump();
                if self.at(T::LParen) {
                    modifiers.push(self.parenthesized(Self::parse_integer_expr)?);
                }
                let zoned = self.eat_all(&[K::With, K::Time, K::Zone]);
                if !zoned {
                    self.eat_all(&[K::Without, K::Time, K::Zone]);
                }
                match (keyword, zoned) {
                    (K::Time, false) => "time",
                    (K::Time, true) => "timetz",
                    (_, false) => "timestamp",
                    (_, true) => "timestamptz",
                }
            }
            K::Interval => {
                self.bump();
                if self.at(T::LParen) {
                    modifiers.push(self.parenthesized(Self::parse_integer_expr)?);
                } else if !constant {
                    (interval_fields, modifiers) = self.parse_interval_fields()?;
                }
                "interval"
            }
            _ => return Ok(None),
        };

        let span = self.span_from(start);
        let ident = |name: &str| Ident { name: name.into(), span };
        let name = ObjectName(vec![ident("pg_catalog"), ident(name)]);
        Ok(Some(DataType { modifiers, interval_fields, ..plain(name) }))
    }

    /// `YEAR TO MONTH`, `SECOND(3)`, ...
    pub(super) fn parse_interval_fields(&mut self) -> Result<(Option<IntervalFields>, Vec<Expr>)> {
        use IntervalFields::*;
        let fields = [
            (&[K::Year, K::To, K::Month][..], YearToMonth),
            (&[K::Day, K::To, K::Hour], DayToHour),
            (&[K::Day, K::To, K::Minute], DayToMinute),
            (&[K::Day, K::To, K::Second], DayToSecond),
            (&[K::Hour, K::To, K::Minute], HourToMinute),
            (&[K::Hour, K::To, K::Second], HourToSecond),
            (&[K::Minute, K::To, K::Second], MinuteToSecond),
            (&[K::Year], Year),
            (&[K::Month], Month),
            (&[K::Day], Day),
            (&[K::Hour], Hour),
            (&[K::Minute], Minute),
            (&[K::Second], Second),
        ];
        let Some((_, found)) = fields.into_iter().find(|(words, _)| self.eat_all(words)) else {
            return Ok((None, vec![]));
        };
        let mut modifiers = Vec::new();
        let has_seconds = matches!(found, Second | DayToSecond | HourToSecond | MinuteToSecond);
        if has_seconds && self.at(T::LParen) {
            modifiers.push(self.parenthesized(Self::parse_integer_expr)?);
        }
        Ok((Some(found), modifiers))
    }

    fn parse_integer_expr(&mut self) -> Result<Expr> {
        let start = self.start();
        let T::Integer(value) = *self.peek() else { return self.unexpected("an integer") };
        self.bump();
        Ok(Expr { kind: ExprKind::Literal(Literal::Integer(value)), span: self.span_from(start) })
    }

    fn implied_one(&self, start: usize) -> Expr {
        Expr { kind: ExprKind::Literal(Literal::Integer(1)), span: self.span_from(start) }
    }
}

pub(super) fn plain(name: ObjectName) -> DataType {
    DataType {
        name,
        modifiers: vec![],
        interval_fields: None,
        array_dims: vec![],
        setof: false,
        column_type: false,
    }
}
