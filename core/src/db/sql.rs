//! The SQL that edits rows and changes structure and users, for MySQL and
//! MariaDB, and PostgreSQL: pure functions, so that every statement can be
//! shown before it runs (and tested here).
//!
//! What the user types on purpose goes in as typed, after a check that it
//! holds a single piece of a statement (no `;`, no comment): a column's type
//! and default expression. Everything else is quoted ([`super::dialect`]).

use std::collections::BTreeSet;

use super::dialect::{self, Dialect, ident};
use super::{Admin, AlterOp, Cell, Change, ColumnDef, ColumnInfo, GrantTarget, Statement, TableRef, UserRef};

/// The statements of `changes` to the rows of `table`, whose primary key is
/// `key` (in order). Rows are found by their whole primary key, so a table
/// without one cannot be edited here.
pub fn plan_edits(dialect: Dialect, table: &TableRef, key: &[String], changes: &[Change]) -> Result<Vec<String>, String> {
    let name = dialect::table(dialect, table);
    let wanted: BTreeSet<&str> = key.iter().map(String::as_str).collect();
    let mut statements = Vec::new();
    let condition = |values: &[(String, Cell)]| -> Result<String, String> {
        if key.is_empty() {
            return Err(format!(
                "{} has no primary key: its rows cannot be told apart, so they cannot be edited here \
                 (the query editor can)",
                table.name
            ));
        }
        let given: BTreeSet<&str> = values.iter().map(|(column, _)| column.as_str()).collect();
        if given != wanted {
            return Err(format!(
                "a row of {} is found by its primary key ({}), not by {}",
                table.name,
                key.join(", "),
                values.iter().map(|(column, _)| column.as_str()).collect::<Vec<_>>().join(", ")
            ));
        }
        let parts: Result<Vec<String>, String> = key
            .iter()
            .map(|column| {
                let (_, value) = values.iter().find(|(name, _)| name == column).expect("checked above");
                match value {
                    Cell::Null => Err(format!("a primary key has no NULL value ({column})")),
                    Cell::Default => Err(format!("a primary key value cannot be DEFAULT ({column})")),
                    value => Ok(format!("{} = {}", ident(dialect, column), dialect::cell(dialect, value))),
                }
            })
            .collect();
        Ok(parts?.join(" AND "))
    };
    let limit = match dialect {
        Dialect::MySql => " LIMIT 1",
        Dialect::Postgres => "",
    };
    for change in changes {
        match change {
            Change::Update { key, set } => {
                if set.is_empty() {
                    continue;
                }
                let assignments: Vec<String> = set
                    .iter()
                    .map(|(column, value)| format!("{} = {}", ident(dialect, column), dialect::cell(dialect, value)))
                    .collect();
                statements.push(format!(
                    "UPDATE {name} SET {} WHERE {}{limit}",
                    assignments.join(", "),
                    condition(key)?
                ));
            }
            Change::Insert { values } => {
                let given: Vec<&(String, Cell)> = values.iter().filter(|(_, value)| *value != Cell::Default).collect();
                if given.is_empty() {
                    statements.push(match dialect {
                        Dialect::MySql => format!("INSERT INTO {name} () VALUES ()"),
                        Dialect::Postgres => format!("INSERT INTO {name} DEFAULT VALUES"),
                    });
                    continue;
                }
                let columns: Vec<String> = given.iter().map(|(column, _)| ident(dialect, column)).collect();
                let cells: Vec<String> = given.iter().map(|(_, value)| dialect::cell(dialect, value)).collect();
                statements.push(format!(
                    "INSERT INTO {name} ({}) VALUES ({})",
                    columns.join(", "),
                    cells.join(", ")
                ));
            }
            Change::Delete { key } => {
                statements.push(format!("DELETE FROM {name} WHERE {}{limit}", condition(key)?));
            }
        }
    }
    Ok(statements)
}

/// Refuses what would end the statement or hide the rest of it: a typed
/// type or expression is one piece of a statement.
fn typed(what: &str, text: &str) -> Result<String, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err(format!("the {what} is empty"));
    }
    if text.contains(';') || text.contains("--") || text.contains("/*") || text.contains('#') && !text.contains('\'') {
        return Err(format!("the {what} cannot hold `;`, `--`, `/*` or `#`: {text}"));
    }
    Ok(text.to_owned())
}

fn name(what: &str, value: &str) -> Result<String, String> {
    if value.trim().is_empty() {
        return Err(format!("the {what} has no name"));
    }
    Ok(value.to_owned())
}

/// The actions of a foreign key, checked against the ones SQL has.
fn key_action(value: &str) -> Result<Option<String>, String> {
    let value = value.trim().to_uppercase();
    if value.is_empty() {
        return Ok(None);
    }
    const ACTIONS: [&str; 5] = ["CASCADE", "SET NULL", "SET DEFAULT", "RESTRICT", "NO ACTION"];
    if ACTIONS.contains(&value.as_str()) {
        Ok(Some(value))
    } else {
        Err(format!("unknown foreign key action: {value} (one of {})", ACTIONS.join(", ")))
    }
}

fn column_sql(dialect: Dialect, column: &ColumnDef) -> Result<String, String> {
    let mut sql = format!(
        "{} {}",
        ident(dialect, &name("column", &column.name)?),
        typed("type", &column.data_type)?
    );
    match dialect {
        Dialect::MySql => {
            sql.push_str(if column.nullable { " NULL" } else { " NOT NULL" });
            if let Some(default) = &column.default {
                sql.push_str(&format!(" DEFAULT {}", typed("default", default)?));
            }
            if column.auto_increment {
                sql.push_str(" AUTO_INCREMENT");
            }
            if let Some(comment) = &column.comment {
                sql.push_str(&format!(" COMMENT {}", dialect::text(dialect, comment)));
            }
        }
        Dialect::Postgres => {
            if column.auto_increment {
                sql.push_str(" GENERATED BY DEFAULT AS IDENTITY");
            }
            if !column.nullable {
                sql.push_str(" NOT NULL");
            }
            if let (Some(default), false) = (&column.default, column.auto_increment) {
                sql.push_str(&format!(" DEFAULT {}", typed("default", default)?));
            }
        }
    }
    Ok(sql)
}

fn columns_list(dialect: Dialect, columns: &[String]) -> Result<String, String> {
    if columns.is_empty() {
        return Err("no column given".to_owned());
    }
    Ok(columns.iter().map(|column| ident(dialect, column)).collect::<Vec<_>>().join(", "))
}

fn comment_sql(dialect: Dialect, table: &TableRef, column: &str, comment: &str) -> String {
    format!(
        "COMMENT ON COLUMN {}.{} IS {}",
        dialect::table(dialect, table),
        ident(dialect, column),
        if comment.is_empty() { "NULL".to_owned() } else { dialect::text(dialect, comment) }
    )
}

/// Privileges checked against the dialect's list, in its words.
fn privilege_list(dialect: Dialect, privileges: &[String]) -> Result<String, String> {
    if privileges.is_empty() {
        return Err("no privilege chosen".to_owned());
    }
    let known = dialect::privileges(dialect);
    let mut chosen = Vec::new();
    for privilege in privileges {
        let mut word = privilege.trim().to_uppercase();
        if word == "ALL" {
            word = "ALL PRIVILEGES".to_owned();
        }
        if !known.contains(&word.as_str()) {
            return Err(format!("unknown privilege: {privilege}"));
        }
        if !chosen.contains(&word) {
            chosen.push(word);
        }
    }
    Ok(chosen.join(", "))
}

fn mysql_account(user: &UserRef) -> String {
    let host = if user.host.trim().is_empty() { "%" } else { user.host.trim() };
    format!("{}@{}", ident(Dialect::MySql, &user.name), ident(Dialect::MySql, host))
}

/// A password as a literal. MySQL: its usual settings take a backslash as
/// an escape, which is doubled; `IDENTIFIED BY` takes no other form.
fn password(dialect: Dialect, value: &str) -> String {
    match dialect {
        Dialect::MySql => format!("'{}'", value.replace('\\', "\\\\").replace('\'', "''")),
        Dialect::Postgres => dialect::text(dialect, value),
    }
}

fn statement(text: String, database: &str, transactional: bool) -> Statement {
    Statement {
        text,
        database: database.to_owned(),
        transactional,
    }
}

/// The statements of a change of structure or of users.
///
/// `primary_key` is the name of the table's primary key constraint when it
/// has one (MySQL: `PRIMARY`), and `current` its columns as they are: what
/// an [`Admin::AlterTable`] needs to drop the key and to change only what
/// changed in a column.
pub fn plan_admin(
    dialect: Dialect,
    action: &Admin,
    primary_key: Option<&str>,
    current: &[ColumnInfo],
) -> Result<Vec<Statement>, String> {
    // MySQL commits its DDL by itself: those statements run on their own.
    let ddl = dialect == Dialect::Postgres;
    let table_sql = |table: &TableRef| dialect::table(dialect, table);
    Ok(match action {
        Admin::CreateDatabase { name: database } => vec![statement(
            format!("CREATE DATABASE {}", ident(dialect, &name("database", database)?)),
            "",
            false,
        )],
        Admin::DropDatabase { name: database } => vec![statement(
            format!("DROP DATABASE {}", ident(dialect, &name("database", database)?)),
            "",
            false,
        )],
        Admin::CreateTable {
            table,
            columns,
            primary_key: key,
        } => {
            if columns.is_empty() {
                return Err("a table needs at least one column".to_owned());
            }
            let mut lines: Vec<String> = columns
                .iter()
                .map(|column| column_sql(dialect, column).map(|sql| format!("  {sql}")))
                .collect::<Result<_, _>>()?;
            if !key.is_empty() {
                lines.push(format!("  PRIMARY KEY ({})", columns_list(dialect, key)?));
            }
            let mut statements = vec![statement(
                format!(
                    "CREATE TABLE {} (\n{}\n)",
                    table_sql(&TableRef {
                        name: name("table", &table.name)?,
                        ..table.clone()
                    }),
                    lines.join(",\n")
                ),
                &table.database,
                ddl,
            )];
            if dialect == Dialect::Postgres {
                for column in columns {
                    if let Some(comment) = column.comment.as_deref().filter(|comment| !comment.is_empty()) {
                        statements.push(statement(comment_sql(dialect, table, &column.name, comment), &table.database, true));
                    }
                }
            }
            statements
        }
        Admin::AlterTable { table, operations } => alter(dialect, table, operations, primary_key, current)?,
        Admin::DropTable { table } => vec![statement(format!("DROP TABLE {}", table_sql(table)), &table.database, ddl)],
        Admin::RenameTable { table, to } => {
            let to = name("table", to)?;
            let text = match dialect {
                Dialect::MySql => format!(
                    "RENAME TABLE {} TO {}",
                    table_sql(table),
                    table_sql(&TableRef {
                        name: to,
                        ..table.clone()
                    })
                ),
                Dialect::Postgres => format!("ALTER TABLE {} RENAME TO {}", table_sql(table), ident(dialect, &to)),
            };
            vec![statement(text, &table.database, ddl)]
        }
        Admin::TruncateTable { table } => {
            vec![statement(format!("TRUNCATE TABLE {}", table_sql(table)), &table.database, ddl)]
        }
        Admin::CreateIndex { table, index } => vec![statement(
            format!(
                "CREATE {}INDEX {} ON {} ({})",
                if index.unique { "UNIQUE " } else { "" },
                ident(dialect, &name("index", &index.name)?),
                table_sql(table),
                columns_list(dialect, &index.columns)?
            ),
            &table.database,
            ddl,
        )],
        Admin::DropIndex { table, name: index } => {
            let index = name("index", index)?;
            let text = match dialect {
                Dialect::MySql => format!("DROP INDEX {} ON {}", ident(dialect, &index), table_sql(table)),
                Dialect::Postgres => format!(
                    "DROP INDEX {}.{}",
                    ident(dialect, table.schema_or_public()),
                    ident(dialect, &index)
                ),
            };
            vec![statement(text, &table.database, ddl)]
        }
        Admin::AddForeignKey { table, key } => {
            let mut text = format!(
                "ALTER TABLE {} ADD CONSTRAINT {} FOREIGN KEY ({}) REFERENCES {} ({})",
                table_sql(table),
                ident(dialect, &name("foreign key", &key.name)?),
                columns_list(dialect, &key.columns)?,
                table_sql(&key.references),
                columns_list(dialect, &key.referenced_columns)?
            );
            if let Some(on_delete) = key_action(&key.on_delete)? {
                text.push_str(&format!(" ON DELETE {on_delete}"));
            }
            if let Some(on_update) = key_action(&key.on_update)? {
                text.push_str(&format!(" ON UPDATE {on_update}"));
            }
            vec![statement(text, &table.database, ddl)]
        }
        Admin::DropForeignKey { table, name: key } => {
            let key = ident(dialect, &name("foreign key", key)?);
            let text = match dialect {
                Dialect::MySql => format!("ALTER TABLE {} DROP FOREIGN KEY {key}", table_sql(table)),
                Dialect::Postgres => format!("ALTER TABLE {} DROP CONSTRAINT {key}", table_sql(table)),
            };
            vec![statement(text, &table.database, ddl)]
        }
        Admin::CreateUser { user, password: secret } => {
            let text = match dialect {
                Dialect::MySql => format!(
                    "CREATE USER {} IDENTIFIED BY {}",
                    mysql_account(user),
                    password(dialect, secret)
                ),
                Dialect::Postgres => format!(
                    "CREATE ROLE {} WITH LOGIN PASSWORD {}",
                    ident(dialect, &name("user", &user.name)?),
                    password(dialect, secret)
                ),
            };
            vec![statement(text, "", false)]
        }
        Admin::DropUser { user } => {
            let text = match dialect {
                Dialect::MySql => format!("DROP USER {}", mysql_account(user)),
                Dialect::Postgres => format!("DROP ROLE {}", ident(dialect, &name("user", &user.name)?)),
            };
            vec![statement(text, "", false)]
        }
        Admin::SetPassword { user, password: secret } => {
            let text = match dialect {
                Dialect::MySql => format!("ALTER USER {} IDENTIFIED BY {}", mysql_account(user), password(dialect, secret)),
                Dialect::Postgres => format!(
                    "ALTER ROLE {} WITH PASSWORD {}",
                    ident(dialect, &name("user", &user.name)?),
                    password(dialect, secret)
                ),
            };
            vec![statement(text, "", false)]
        }
        Admin::Grant { user, privileges, on } => grant(dialect, true, user, privileges, on)?,
        Admin::Revoke { user, privileges, on } => grant(dialect, false, user, privileges, on)?,
    })
}

fn alter(
    dialect: Dialect,
    table: &TableRef,
    operations: &[AlterOp],
    primary_key: Option<&str>,
    current: &[ColumnInfo],
) -> Result<Vec<Statement>, String> {
    if operations.is_empty() {
        return Err("nothing to change".to_owned());
    }
    let target = dialect::table(dialect, table);
    match dialect {
        Dialect::MySql => {
            // One statement: MySQL applies its parts together.
            let mut parts = Vec::new();
            for operation in operations {
                match operation {
                    AlterOp::AddColumn(column) => parts.push(format!("ADD COLUMN {}", column_sql(dialect, column)?)),
                    AlterOp::ModifyColumn { name: old, column } if *old == column.name => {
                        parts.push(format!("MODIFY COLUMN {}", column_sql(dialect, column)?));
                    }
                    AlterOp::ModifyColumn { name: old, column } => parts.push(format!(
                        "CHANGE COLUMN {} {}",
                        ident(dialect, old),
                        column_sql(dialect, column)?
                    )),
                    AlterOp::RenameColumn { from, to } => parts.push(format!(
                        "RENAME COLUMN {} TO {}",
                        ident(dialect, from),
                        ident(dialect, &name("column", to)?)
                    )),
                    AlterOp::DropColumn(column) => parts.push(format!("DROP COLUMN {}", ident(dialect, column))),
                    AlterOp::SetPrimaryKey(columns) => {
                        if primary_key.is_some() {
                            parts.push("DROP PRIMARY KEY".to_owned());
                        }
                        parts.push(format!("ADD PRIMARY KEY ({})", columns_list(dialect, columns)?));
                    }
                    AlterOp::DropPrimaryKey => {
                        if primary_key.is_none() {
                            return Err(format!("{} has no primary key", table.name));
                        }
                        parts.push("DROP PRIMARY KEY".to_owned());
                    }
                }
            }
            Ok(vec![statement(
                format!("ALTER TABLE {target}\n  {}", parts.join(",\n  ")),
                &table.database,
                false,
            )])
        }
        Dialect::Postgres => {
            // One statement each, in one transaction (PostgreSQL's DDL is
            // transactional): RENAME COLUMN cannot share its statement.
            let mut texts = Vec::new();
            for operation in operations {
                match operation {
                    AlterOp::AddColumn(column) => {
                        texts.push(format!("ALTER TABLE {target} ADD COLUMN {}", column_sql(dialect, column)?));
                        if let Some(comment) = column.comment.as_deref().filter(|comment| !comment.is_empty()) {
                            texts.push(comment_sql(dialect, table, &column.name, comment));
                        }
                    }
                    AlterOp::ModifyColumn { name: old, column } => {
                        let was = current.iter().find(|info| info.name == *old);
                        let mut name_now = old.clone();
                        if *old != column.name {
                            texts.push(format!(
                                "ALTER TABLE {target} RENAME COLUMN {} TO {}",
                                ident(dialect, old),
                                ident(dialect, &name("column", &column.name)?)
                            ));
                            name_now = column.name.clone();
                        }
                        let col = ident(dialect, &name_now);
                        let data_type = typed("type", &column.data_type)?;
                        if was.is_none_or(|was| !was.data_type.eq_ignore_ascii_case(&data_type)) {
                            texts.push(format!(
                                "ALTER TABLE {target} ALTER COLUMN {col} TYPE {data_type} USING {col}::{data_type}"
                            ));
                        }
                        if was.is_none_or(|was| was.nullable != column.nullable) {
                            texts.push(format!(
                                "ALTER TABLE {target} ALTER COLUMN {col} {} NOT NULL",
                                if column.nullable { "DROP" } else { "SET" }
                            ));
                        }
                        let default = column.default.as_deref().map(str::trim).filter(|default| !default.is_empty());
                        if was.is_none_or(|was| was.default.as_deref() != default) && !column.auto_increment {
                            match default {
                                Some(default) => texts.push(format!(
                                    "ALTER TABLE {target} ALTER COLUMN {col} SET DEFAULT {}",
                                    typed("default", default)?
                                )),
                                None => texts.push(format!("ALTER TABLE {target} ALTER COLUMN {col} DROP DEFAULT")),
                            }
                        }
                        match (was.map(|was| was.auto_increment), column.auto_increment) {
                            (Some(false) | None, true) => texts.push(format!(
                                "ALTER TABLE {target} ALTER COLUMN {col} ADD GENERATED BY DEFAULT AS IDENTITY"
                            )),
                            (Some(true), false) => {
                                texts.push(format!("ALTER TABLE {target} ALTER COLUMN {col} DROP IDENTITY IF EXISTS"));
                            }
                            _ => {}
                        }
                        let comment = column.comment.clone().unwrap_or_default();
                        if was.is_none_or(|was| was.comment != comment) {
                            texts.push(comment_sql(dialect, table, &name_now, &comment));
                        }
                    }
                    AlterOp::RenameColumn { from, to } => texts.push(format!(
                        "ALTER TABLE {target} RENAME COLUMN {} TO {}",
                        ident(dialect, from),
                        ident(dialect, &name("column", to)?)
                    )),
                    AlterOp::DropColumn(column) => {
                        texts.push(format!("ALTER TABLE {target} DROP COLUMN {}", ident(dialect, column)));
                    }
                    AlterOp::SetPrimaryKey(columns) => {
                        if let Some(key) = primary_key {
                            texts.push(format!("ALTER TABLE {target} DROP CONSTRAINT {}", ident(dialect, key)));
                        }
                        texts.push(format!(
                            "ALTER TABLE {target} ADD PRIMARY KEY ({})",
                            columns_list(dialect, columns)?
                        ));
                    }
                    AlterOp::DropPrimaryKey => match primary_key {
                        Some(key) => texts.push(format!("ALTER TABLE {target} DROP CONSTRAINT {}", ident(dialect, key))),
                        None => return Err(format!("{} has no primary key", table.name)),
                    },
                }
            }
            if texts.is_empty() {
                return Err("nothing changes".to_owned());
            }
            Ok(texts.into_iter().map(|text| statement(text, &table.database, true)).collect())
        }
    }
}

/// PostgreSQL privileges of a schema itself, and of the tables in it.
const SCHEMA_PRIVILEGES: [&str; 2] = ["USAGE", "CREATE"];
const DATABASE_PRIVILEGES: [&str; 4] = ["CONNECT", "CREATE", "TEMPORARY", "ALL PRIVILEGES"];

fn grant(
    dialect: Dialect,
    giving: bool,
    user: &UserRef,
    privileges: &[String],
    on: &GrantTarget,
) -> Result<Vec<Statement>, String> {
    let list = privilege_list(dialect, privileges)?;
    let (verb, word) = if giving { ("GRANT", "TO") } else { ("REVOKE", "FROM") };
    match dialect {
        Dialect::MySql => {
            let target = match on {
                GrantTarget::Global => "*.*".to_owned(),
                GrantTarget::Database(database) => format!("{}.*", ident(dialect, database)),
                GrantTarget::Table(table) => dialect::table(dialect, table),
                GrantTarget::Schema { .. } => return Err("MySQL has no schemas: grant on a database".to_owned()),
            };
            Ok(vec![statement(
                format!("{verb} {list} ON {target} {word} {}", mysql_account(user)),
                "",
                false,
            )])
        }
        Dialect::Postgres => {
            let role = ident(dialect, &name("user", &user.name)?);
            let words: Vec<String> = list.split(", ").map(str::to_owned).collect();
            match on {
                GrantTarget::Global => Err(
                    "PostgreSQL grants per database, schema or table; a superuser is a role's attribute \
                     (ALTER ROLE … SUPERUSER, in the query editor)"
                        .to_owned(),
                ),
                GrantTarget::Database(database) => {
                    if let Some(wrong) = words.iter().find(|word| !DATABASE_PRIVILEGES.contains(&word.as_str())) {
                        return Err(format!(
                            "{wrong} does not apply to a database (only {})",
                            DATABASE_PRIVILEGES.join(", ")
                        ));
                    }
                    Ok(vec![statement(
                        format!("{verb} {list} ON DATABASE {} {word} {role}", ident(dialect, database)),
                        database,
                        true,
                    )])
                }
                GrantTarget::Schema { database, schema } => {
                    // The schema's own privileges, and those of every table
                    // in it.
                    let (own, tables): (Vec<&String>, Vec<&String>) = words
                        .iter()
                        .filter(|word| *word != "ALL PRIVILEGES")
                        .partition(|word| SCHEMA_PRIVILEGES.contains(&word.as_str()));
                    let all = words.iter().any(|word| word == "ALL PRIVILEGES");
                    let schema_sql = ident(dialect, schema);
                    let mut statements = Vec::new();
                    if all || !own.is_empty() {
                        let own = if all { "ALL PRIVILEGES".to_owned() } else { join(&own) };
                        statements.push(statement(
                            format!("{verb} {own} ON SCHEMA {schema_sql} {word} {role}"),
                            database,
                            true,
                        ));
                    }
                    if all || !tables.is_empty() {
                        let tables = if all { "ALL PRIVILEGES".to_owned() } else { join(&tables) };
                        statements.push(statement(
                            format!("{verb} {tables} ON ALL TABLES IN SCHEMA {schema_sql} {word} {role}"),
                            database,
                            true,
                        ));
                    }
                    Ok(statements)
                }
                GrantTarget::Table(table) => Ok(vec![statement(
                    format!("{verb} {list} ON TABLE {} {word} {role}", dialect::table(dialect, table)),
                    &table.database,
                    true,
                )]),
            }
        }
    }
}

fn join(words: &[&String]) -> String {
    words.iter().map(|word| word.as_str()).collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{ForeignKeyDef, IndexDef};

    fn text(value: &str) -> Cell {
        Cell::Text(value.to_owned())
    }

    fn key(value: &str) -> Vec<(String, Cell)> {
        vec![("id".to_owned(), text(value))]
    }

    #[test]
    fn rows_are_edited_by_their_primary_key() {
        let table = TableRef::new("shop", "orders");
        let pk = vec!["id".to_owned()];
        let changes = vec![
            Change::Update {
                key: key("7"),
                set: vec![("name".to_owned(), text("it's")), ("note".to_owned(), Cell::Null)],
            },
            Change::Insert {
                values: vec![("name".to_owned(), text("new")), ("id".to_owned(), Cell::Default)],
            },
            Change::Delete { key: key("9") },
            Change::Update { key: key("1"), set: Vec::new() },
        ];
        assert_eq!(
            plan_edits(Dialect::MySql, &table, &pk, &changes).unwrap(),
            vec![
                "UPDATE `shop`.`orders` SET `name` = 'it''s', `note` = NULL WHERE `id` = '7' LIMIT 1",
                "INSERT INTO `shop`.`orders` (`name`) VALUES ('new')",
                "DELETE FROM `shop`.`orders` WHERE `id` = '9' LIMIT 1",
            ]
        );
        assert_eq!(
            plan_edits(Dialect::Postgres, &table, &pk, &changes).unwrap(),
            vec![
                "UPDATE \"public\".\"orders\" SET \"name\" = 'it''s', \"note\" = NULL WHERE \"id\" = '7'",
                "INSERT INTO \"public\".\"orders\" (\"name\") VALUES ('new')",
                "DELETE FROM \"public\".\"orders\" WHERE \"id\" = '9'",
            ]
        );
        let empty = vec![Change::Insert { values: vec![("id".to_owned(), Cell::Default)] }];
        assert_eq!(plan_edits(Dialect::MySql, &table, &pk, &empty).unwrap(), vec!["INSERT INTO `shop`.`orders` () VALUES ()"]);
        assert_eq!(
            plan_edits(Dialect::Postgres, &table, &pk, &empty).unwrap(),
            vec!["INSERT INTO \"public\".\"orders\" DEFAULT VALUES"]
        );
    }

    #[test]
    fn composite_keys_and_refusals() {
        let table = TableRef::new("shop", "lines");
        let pk = vec!["order_id".to_owned(), "line".to_owned()];
        let both = vec![("line".to_owned(), text("2")), ("order_id".to_owned(), text("7"))];
        let sql = plan_edits(Dialect::MySql, &table, &pk, &[Change::Delete { key: both }]).unwrap();
        assert_eq!(sql, vec!["DELETE FROM `shop`.`lines` WHERE `order_id` = '7' AND `line` = '2' LIMIT 1"]);

        let half = vec![("order_id".to_owned(), text("7"))];
        assert!(plan_edits(Dialect::MySql, &table, &pk, &[Change::Delete { key: half }]).is_err());
        let error = plan_edits(Dialect::Postgres, &table, &[], &[Change::Delete { key: key("1") }]).unwrap_err();
        assert!(error.contains("no primary key"), "{error}");
        let null = vec![("id".to_owned(), Cell::Null)];
        assert!(plan_edits(Dialect::MySql, &table, &["id".to_owned()], &[Change::Delete { key: null }]).is_err());
        // Inserting needs no key.
        let insert = Change::Insert { values: vec![("x".to_owned(), text("1"))] };
        assert!(plan_edits(Dialect::MySql, &table, &[], &[insert]).is_ok());
    }

    #[test]
    fn hostile_values_stay_values() {
        let table = TableRef::new("db", "t");
        let sql = plan_edits(
            Dialect::MySql,
            &table,
            &["id".to_owned()],
            &[Change::Update {
                key: key("1' OR '1'='1"),
                set: vec![("path".to_owned(), text("C:\\x")), ("bin".to_owned(), Cell::Bytes(vec![1, 2]))],
            }],
        )
        .unwrap();
        assert_eq!(
            sql[0],
            "UPDATE `db`.`t` SET `path` = _utf8mb4 0x433A5C78, `bin` = 0x0102 WHERE `id` = '1'' OR ''1''=''1' LIMIT 1"
        );
    }

    fn column(name: &str, data_type: &str) -> ColumnDef {
        ColumnDef {
            name: name.to_owned(),
            data_type: data_type.to_owned(),
            nullable: true,
            ..ColumnDef::default()
        }
    }

    #[test]
    fn tables_are_created_in_each_dialect() {
        let table = TableRef::new("shop", "items");
        let action = Admin::CreateTable {
            table: table.clone(),
            columns: vec![
                ColumnDef {
                    nullable: false,
                    auto_increment: true,
                    ..column("id", "bigint")
                },
                ColumnDef {
                    default: Some("'none'".to_owned()),
                    comment: Some("shown to clients".to_owned()),
                    ..column("label", "varchar(80)")
                },
            ],
            primary_key: vec!["id".to_owned()],
        };
        let mysql = plan_admin(Dialect::MySql, &action, None, &[]).unwrap();
        assert_eq!(
            mysql[0].text,
            "CREATE TABLE `shop`.`items` (\n  `id` bigint NOT NULL AUTO_INCREMENT,\n  \
             `label` varchar(80) NULL DEFAULT 'none' COMMENT 'shown to clients',\n  PRIMARY KEY (`id`)\n)"
        );
        assert!(!mysql[0].transactional);
        let postgres = plan_admin(Dialect::Postgres, &action, None, &[]).unwrap();
        assert_eq!(
            postgres[0].text,
            "CREATE TABLE \"public\".\"items\" (\n  \"id\" bigint GENERATED BY DEFAULT AS IDENTITY NOT NULL,\n  \
             \"label\" varchar(80) DEFAULT 'none',\n  PRIMARY KEY (\"id\")\n)"
        );
        assert_eq!(
            postgres[1].text,
            "COMMENT ON COLUMN \"public\".\"items\".\"label\" IS 'shown to clients'"
        );
        assert!(postgres.iter().all(|statement| statement.transactional && statement.database == "shop"));

        let sneaky = Admin::CreateTable {
            table,
            columns: vec![column("x", "int); DROP TABLE users; --")],
            primary_key: Vec::new(),
        };
        assert!(plan_admin(Dialect::MySql, &sneaky, None, &[]).is_err());
    }

    #[test]
    fn tables_are_altered_in_each_dialect() {
        let table = TableRef::new("shop", "items");
        let operations = vec![
            AlterOp::AddColumn(column("price", "numeric(10,2)")),
            AlterOp::ModifyColumn {
                name: "label".to_owned(),
                column: ColumnDef {
                    nullable: false,
                    ..column("title", "varchar(120)")
                },
            },
            AlterOp::DropColumn("old".to_owned()),
            AlterOp::SetPrimaryKey(vec!["id".to_owned(), "sku".to_owned()]),
        ];
        let action = Admin::AlterTable {
            table: table.clone(),
            operations,
        };
        let mysql = plan_admin(Dialect::MySql, &action, Some("PRIMARY"), &[]).unwrap();
        assert_eq!(
            mysql[0].text,
            "ALTER TABLE `shop`.`items`\n  ADD COLUMN `price` numeric(10,2) NULL,\n  \
             CHANGE COLUMN `label` `title` varchar(120) NOT NULL,\n  DROP COLUMN `old`,\n  DROP PRIMARY KEY,\n  \
             ADD PRIMARY KEY (`id`, `sku`)"
        );
        let current = vec![ColumnInfo {
            name: "label".to_owned(),
            data_type: "varchar(80)".to_owned(),
            nullable: true,
            ..ColumnInfo::default()
        }];
        let texts: Vec<String> = plan_admin(Dialect::Postgres, &action, Some("items_pkey"), &current)
            .unwrap()
            .into_iter()
            .map(|statement| statement.text)
            .collect();
        assert_eq!(
            texts,
            vec![
                "ALTER TABLE \"public\".\"items\" ADD COLUMN \"price\" numeric(10,2)",
                "ALTER TABLE \"public\".\"items\" RENAME COLUMN \"label\" TO \"title\"",
                "ALTER TABLE \"public\".\"items\" ALTER COLUMN \"title\" TYPE varchar(120) USING \"title\"::varchar(120)",
                "ALTER TABLE \"public\".\"items\" ALTER COLUMN \"title\" SET NOT NULL",
                "ALTER TABLE \"public\".\"items\" DROP COLUMN \"old\"",
                "ALTER TABLE \"public\".\"items\" DROP CONSTRAINT \"items_pkey\"",
                "ALTER TABLE \"public\".\"items\" ADD PRIMARY KEY (\"id\", \"sku\")",
            ]
        );
        let drop = Admin::AlterTable {
            table,
            operations: vec![AlterOp::DropPrimaryKey],
        };
        assert!(plan_admin(Dialect::Postgres, &drop, None, &[]).is_err(), "no key to drop");
    }

    #[test]
    fn indexes_keys_and_renames() {
        let table = TableRef::in_schema("shop", "sales", "orders");
        let index = Admin::CreateIndex {
            table: table.clone(),
            index: IndexDef {
                name: "by_client".to_owned(),
                columns: vec!["client".to_owned(), "at".to_owned()],
                unique: true,
            },
        };
        assert_eq!(
            plan_admin(Dialect::Postgres, &index, None, &[]).unwrap()[0].text,
            "CREATE UNIQUE INDEX \"by_client\" ON \"sales\".\"orders\" (\"client\", \"at\")"
        );
        let drop = Admin::DropIndex {
            table: table.clone(),
            name: "by_client".to_owned(),
        };
        assert_eq!(plan_admin(Dialect::Postgres, &drop, None, &[]).unwrap()[0].text, "DROP INDEX \"sales\".\"by_client\"");
        assert_eq!(
            plan_admin(Dialect::MySql, &drop, None, &[]).unwrap()[0].text,
            "DROP INDEX `by_client` ON `shop`.`orders`"
        );
        let key = Admin::AddForeignKey {
            table: table.clone(),
            key: ForeignKeyDef {
                name: "fk_client".to_owned(),
                columns: vec!["client".to_owned()],
                references: TableRef::in_schema("shop", "sales", "clients"),
                referenced_columns: vec!["id".to_owned()],
                on_delete: "cascade".to_owned(),
                on_update: String::new(),
            },
        };
        assert_eq!(
            plan_admin(Dialect::Postgres, &key, None, &[]).unwrap()[0].text,
            "ALTER TABLE \"sales\".\"orders\" ADD CONSTRAINT \"fk_client\" FOREIGN KEY (\"client\") \
             REFERENCES \"sales\".\"clients\" (\"id\") ON DELETE CASCADE"
        );
        let bad = Admin::AddForeignKey {
            table: table.clone(),
            key: ForeignKeyDef {
                on_delete: "DROP EVERYTHING".to_owned(),
                ..match &key {
                    Admin::AddForeignKey { key, .. } => key.clone(),
                    _ => unreachable!(),
                }
            },
        };
        assert!(plan_admin(Dialect::MySql, &bad, None, &[]).is_err());
        let rename = Admin::RenameTable {
            table: TableRef::new("shop", "orders"),
            to: "orders_old".to_owned(),
        };
        assert_eq!(
            plan_admin(Dialect::MySql, &rename, None, &[]).unwrap()[0].text,
            "RENAME TABLE `shop`.`orders` TO `shop`.`orders_old`"
        );
        assert_eq!(
            plan_admin(Dialect::Postgres, &rename, None, &[]).unwrap()[0].text,
            "ALTER TABLE \"public\".\"orders\" RENAME TO \"orders_old\""
        );
    }

    #[test]
    fn users_and_privileges() {
        let user = UserRef {
            name: "app".to_owned(),
            host: String::new(),
            database: String::new(),
        };
        let create = Admin::CreateUser {
            user: user.clone(),
            password: "p'w\\d".to_owned(),
        };
        assert_eq!(
            plan_admin(Dialect::MySql, &create, None, &[]).unwrap()[0].text,
            "CREATE USER `app`@`%` IDENTIFIED BY 'p''w\\\\d'"
        );
        assert_eq!(
            plan_admin(Dialect::Postgres, &create, None, &[]).unwrap()[0].text,
            "CREATE ROLE \"app\" WITH LOGIN PASSWORD E'p''w\\\\d'"
        );
        let grant = Admin::Grant {
            user: user.clone(),
            privileges: vec!["select".to_owned(), "insert".to_owned(), "SELECT".to_owned()],
            on: GrantTarget::Database("shop".to_owned()),
        };
        assert_eq!(
            plan_admin(Dialect::MySql, &grant, None, &[]).unwrap()[0].text,
            "GRANT SELECT, INSERT ON `shop`.* TO `app`@`%`"
        );
        assert!(plan_admin(Dialect::Postgres, &grant, None, &[]).is_err(), "SELECT is not a database privilege");
        let schema = Admin::Revoke {
            user: user.clone(),
            privileges: vec!["usage".to_owned(), "select".to_owned()],
            on: GrantTarget::Schema {
                database: "shop".to_owned(),
                schema: "sales".to_owned(),
            },
        };
        let texts: Vec<String> = plan_admin(Dialect::Postgres, &schema, None, &[])
            .unwrap()
            .into_iter()
            .map(|statement| statement.text)
            .collect();
        assert_eq!(
            texts,
            vec![
                "REVOKE USAGE ON SCHEMA \"sales\" FROM \"app\"",
                "REVOKE SELECT ON ALL TABLES IN SCHEMA \"sales\" FROM \"app\"",
            ]
        );
        let unknown = Admin::Grant {
            user,
            privileges: vec!["SELECT; DROP".to_owned()],
            on: GrantTarget::Global,
        };
        assert!(plan_admin(Dialect::MySql, &unknown, None, &[]).is_err());
    }
}
