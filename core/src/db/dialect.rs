//! Names and values written into SQL, quoted for the dialect: what keeps a
//! table called `a``b` or a value with a quote from becoming part of the
//! statement.
//!
//! - Names: MySQL between backquotes, PostgreSQL between double quotes, the
//!   quote doubled inside. Anything goes in a name, quoted.
//! - Text: between single quotes, the quote doubled. A backslash means
//!   something to MySQL unless `NO_BACKSLASH_ESCAPES` is on, and to
//!   PostgreSQL in `E''` strings only: text holding one is written so that
//!   it reads the same whatever the server's settings (MySQL: the
//!   hexadecimal of its UTF-8, `_utf8mb4 0x…`; PostgreSQL: `E'…'` with the
//!   backslash doubled).
//! - Binary: `0x…` (MySQL), `'\x…'::bytea` (PostgreSQL).

use super::{Cell, TableRef};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dialect {
    MySql,
    Postgres,
}

/// A name, quoted.
pub fn ident(dialect: Dialect, name: &str) -> String {
    match dialect {
        Dialect::MySql => format!("`{}`", name.replace('`', "``")),
        Dialect::Postgres => format!("\"{}\"", name.replace('"', "\"\"")),
    }
}

/// A table with what it belongs to: MySQL `` `db`.`t` `` (the database is a
/// schema there), PostgreSQL `"schema"."t"` (the connection is to the
/// database).
pub fn table(dialect: Dialect, table: &TableRef) -> String {
    match dialect {
        Dialect::MySql if table.database.is_empty() => ident(dialect, &table.name),
        Dialect::MySql => format!("{}.{}", ident(dialect, &table.database), ident(dialect, &table.name)),
        Dialect::Postgres => format!(
            "{}.{}",
            ident(dialect, table.schema_or_public()),
            ident(dialect, &table.name)
        ),
    }
}

/// Text as a string literal.
pub fn text(dialect: Dialect, value: &str) -> String {
    match dialect {
        Dialect::MySql if value.contains(['\\', '\0']) => {
            format!("_utf8mb4 0x{}", data_encoding::HEXUPPER.encode(value.as_bytes()))
        }
        Dialect::MySql => format!("'{}'", value.replace('\'', "''")),
        Dialect::Postgres if value.contains('\\') => {
            format!("E'{}'", value.replace('\\', "\\\\").replace('\'', "''"))
        }
        Dialect::Postgres => format!("'{}'", value.replace('\'', "''")),
    }
}

/// Bytes as a binary literal.
pub fn bytes(dialect: Dialect, value: &[u8]) -> String {
    let hex = data_encoding::HEXUPPER.encode(value);
    match dialect {
        Dialect::MySql if value.is_empty() => "X''".to_owned(),
        Dialect::MySql => format!("0x{hex}"),
        Dialect::Postgres => format!("'\\x{hex}'::bytea"),
    }
}

/// A cell's value as SQL.
pub fn cell(dialect: Dialect, value: &Cell) -> String {
    match value {
        Cell::Null => "NULL".to_owned(),
        Cell::Default => "DEFAULT".to_owned(),
        Cell::Text(value) => text(dialect, value),
        Cell::Bytes(value) => bytes(dialect, value),
    }
}

/// The privileges a user can be granted, by what they apply to.
pub fn privileges(dialect: Dialect) -> &'static [&'static str] {
    match dialect {
        Dialect::MySql => &[
            "ALL PRIVILEGES",
            "SELECT",
            "INSERT",
            "UPDATE",
            "DELETE",
            "CREATE",
            "DROP",
            "ALTER",
            "INDEX",
            "REFERENCES",
            "CREATE VIEW",
            "SHOW VIEW",
            "CREATE ROUTINE",
            "ALTER ROUTINE",
            "EXECUTE",
            "TRIGGER",
            "EVENT",
            "LOCK TABLES",
            "CREATE TEMPORARY TABLES",
            "GRANT OPTION",
            "PROCESS",
            "RELOAD",
            "SHOW DATABASES",
            "SUPER",
            "REPLICATION CLIENT",
            "REPLICATION SLAVE",
            "CREATE USER",
        ],
        Dialect::Postgres => &[
            "ALL PRIVILEGES",
            "SELECT",
            "INSERT",
            "UPDATE",
            "DELETE",
            "TRUNCATE",
            "REFERENCES",
            "TRIGGER",
            "CONNECT",
            "CREATE",
            "TEMPORARY",
            "USAGE",
        ],
    }
}

/// The roles MongoDB has built in, for [`super::Admin::Grant`].
pub const MONGO_ROLES: &[&str] = &[
    "read",
    "readWrite",
    "dbAdmin",
    "dbOwner",
    "userAdmin",
    "clusterMonitor",
    "clusterManager",
    "clusterAdmin",
    "hostManager",
    "backup",
    "restore",
    "readAnyDatabase",
    "readWriteAnyDatabase",
    "userAdminAnyDatabase",
    "dbAdminAnyDatabase",
    "root",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_cannot_break_out() {
        assert_eq!(ident(Dialect::MySql, "users"), "`users`");
        assert_eq!(ident(Dialect::MySql, "a`; DROP TABLE x; --"), "`a``; DROP TABLE x; --`");
        assert_eq!(ident(Dialect::Postgres, "Users"), "\"Users\"");
        assert_eq!(ident(Dialect::Postgres, "a\"; DROP TABLE x; --"), "\"a\"\"; DROP TABLE x; --\"");
        assert_eq!(ident(Dialect::Postgres, "été 😀"), "\"été 😀\"");
        let t = TableRef::new("shop", "order`s");
        assert_eq!(table(Dialect::MySql, &t), "`shop`.`order``s`");
        assert_eq!(table(Dialect::Postgres, &t), "\"public\".\"order`s\"");
        let s = TableRef::in_schema("shop", "sales", "orders");
        assert_eq!(table(Dialect::Postgres, &s), "\"sales\".\"orders\"");
    }

    #[test]
    fn text_reads_the_same_whatever_the_settings() {
        assert_eq!(text(Dialect::MySql, "it's"), "'it''s'");
        assert_eq!(text(Dialect::Postgres, "it's"), "'it''s'");
        assert_eq!(text(Dialect::MySql, ""), "''", "empty is not NULL");
        assert_eq!(text(Dialect::MySql, "C:\\temp"), "_utf8mb4 0x433A5C74656D70");
        assert_eq!(text(Dialect::Postgres, "C:\\temp'"), "E'C:\\\\temp'''");
        assert_eq!(text(Dialect::MySql, "x' OR '1'='1"), "'x'' OR ''1''=''1'");
        assert_eq!(text(Dialect::MySql, "a\0b"), "_utf8mb4 0x610062");
        assert_eq!(text(Dialect::Postgres, "日本"), "'日本'");
    }

    #[test]
    fn cells_and_binary() {
        assert_eq!(cell(Dialect::MySql, &Cell::Null), "NULL");
        assert_eq!(cell(Dialect::Postgres, &Cell::Default), "DEFAULT");
        assert_eq!(cell(Dialect::MySql, &Cell::Bytes(vec![0, 255])), "0x00FF");
        assert_eq!(cell(Dialect::MySql, &Cell::Bytes(Vec::new())), "X''");
        assert_eq!(cell(Dialect::Postgres, &Cell::Bytes(vec![0xde, 0xad])), "'\\xDEAD'::bytea");
        assert_eq!(cell(Dialect::Postgres, &Cell::Text("NULL".to_owned())), "'NULL'", "the word, not the value");
    }
}
