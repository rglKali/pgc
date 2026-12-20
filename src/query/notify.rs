//! The channels that SQL notifies: `notify channel` and `pg_notify('channel', ...)`,
//! so that a listener on a channel nothing notifies can be reported.

use std::collections::BTreeSet;

use crate::keywords::{Category, Keyword};
use crate::lexer::{TokenKind as T, tokenize};

/// What some SQL notifies.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Notifications {
    /// The channels, as PostgreSQL names them: `notify Jobs` is `jobs`, and
    /// `pg_notify('Jobs', ...)` is `Jobs`.
    pub channels: BTreeSet<String>,
    /// Whether some notification names its channel with an expression, such
    /// as `pg_notify(tg_table_name, ...)`: it may be any channel.
    pub dynamic: bool,
}

impl Notifications {
    /// Adds what `sql`, a script, a query or a function body, notifies.
    /// SQL that does not lex adds nothing.
    pub fn add(&mut self, sql: &str) {
        let Ok(tokens) = tokenize(sql) else { return };
        let kind = |i: usize| tokens.get(i).map(|t| &t.kind);
        for (i, token) in tokens.iter().enumerate() {
            match &token.kind {
                // `notify channel` and then `,`, `;` or the end: not a column
                // that happens to be named notify.
                T::Keyword(Keyword::Notify) => {
                    let channel = match kind(i + 1) {
                        Some(T::Ident(name)) => name.clone(),
                        Some(T::Keyword(k)) if k.category() != Category::Reserved => k.as_str().to_string(),
                        _ => continue,
                    };
                    if matches!(kind(i + 2), None | Some(T::Comma | T::Semicolon | T::Eof)) {
                        self.channels.insert(channel);
                    }
                }
                T::Ident(name) if name == "pg_notify" && matches!(kind(i + 1), Some(T::LParen)) => {
                    match (kind(i + 2), kind(i + 3)) {
                        (Some(T::String(channel)), Some(T::Comma)) => {
                            self.channels.insert(channel.clone());
                        }
                        _ => self.dynamic = true,
                    }
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notified(sql: &str) -> Notifications {
        let mut notifications = Notifications::default();
        notifications.add(sql);
        notifications
    }

    #[test]
    fn channels_are_named_as_postgresql_names_them() {
        let found = notified(
            "begin notify Jobs; notify \"Done\", 'x'; perform pg_notify('Mixed', new.id::text);
             select notify from t; return new; end",
        );
        assert_eq!(found.channels, ["Done", "Mixed", "jobs"].map(String::from).into());
        assert!(!found.dynamic);
        assert!(notified("select pg_notify(tg_table_name, 'x')").dynamic);
        assert!(notified("select pg_catalog.pg_notify($1, 'x')").dynamic);
    }
}
