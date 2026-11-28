//! MySQL and MariaDB, through `mysql_async`, with its text protocol: every
//! value comes as the server writes it, several statements run at once,
//! and the catalog (`information_schema`) is read with quoted values rather
//! than prepared statements.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

use mysql_async::consts::ColumnType;
use mysql_async::prelude::Queryable;
use mysql_async::{Column, Conn, OptsBuilder, Pool, PoolConstraints, PoolOpts, SslOpts, Value};
use rustls::crypto::CryptoProvider;

use super::dialect::{self, Dialect};
use super::{
    Browse, ColumnInfo, DatabaseInfo, DbError, ForeignKeyInfo, Grid, GridColumn, IndexInfo, Outcome, Result, Statement,
    TableInfo, TableKind, TableRef, Target, Tls, UserInfo, UserRef, elapsed_ms,
};

const DIALECT: Dialect = Dialect::MySql;

pub(crate) struct Engine {
    pool: Pool,
    /// The connection running a query, to cancel (0: none).
    running: AtomicU32,
}

fn builder(target: &Target, endpoint: &(String, u16), ssl: Option<SslOpts>) -> OptsBuilder {
    let database = target.database.trim();
    OptsBuilder::default()
        .ip_or_hostname(endpoint.0.clone())
        .tcp_port(endpoint.1)
        .user(Some(target.user.clone()))
        .pass(Some(target.password.clone()))
        .db_name((!database.is_empty()).then(|| database.to_owned()))
        .prefer_socket(false)
        .stmt_cache_size(0)
        .ssl_opts(ssl)
        .pool_opts(PoolOpts::default().with_constraints(PoolConstraints::new(0, 4).expect("0 to 4")))
}

impl Engine {
    pub(crate) async fn connect(target: &Target, endpoint: &(String, u16), _provider: Arc<CryptoProvider>) -> Result<Self> {
        // mysql_async takes rustls's provider from the process: the app
        // installs its own at start.
        let through_tunnel = endpoint.0 != target.host.trim();
        let encrypt_only = || {
            SslOpts::default()
                .with_danger_accept_invalid_certs(true)
                .with_danger_skip_domain_validation(true)
        };
        let ssl = match target.tls {
            Tls::Off => None,
            Tls::Prefer | Tls::Require => Some(encrypt_only()),
            Tls::Verify if through_tunnel => {
                Some(SslOpts::default().with_danger_tls_hostname_override(Some(target.host.trim().to_owned())))
            }
            Tls::Verify => Some(SslOpts::default()),
        };
        let engine = Self {
            pool: Pool::new(builder(target, endpoint, ssl)),
            running: AtomicU32::new(0),
        };
        match engine.conn().await {
            Ok(_) => Ok(engine),
            // A server without TLS: "prefer" goes on without it.
            Err(DbError::Tls(_)) if target.tls == Tls::Prefer => {
                let _ = engine.pool.disconnect().await;
                let engine = Self {
                    pool: Pool::new(builder(target, endpoint, None)),
                    running: AtomicU32::new(0),
                };
                engine.conn().await?;
                Ok(engine)
            }
            Err(failure) => {
                let _ = engine.pool.disconnect().await;
                Err(failure)
            }
        }
    }

    async fn conn(&self) -> Result<Conn> {
        tokio::time::timeout(super::CONNECT_TIMEOUT, self.pool.get_conn())
            .await
            .map_err(|_| DbError::Unreachable("no answer".to_owned()))?
            .map_err(error)
    }

    /// A connection in `database` (as it was when empty).
    async fn conn_in(&self, database: &str) -> Result<Conn> {
        let mut conn = self.conn().await?;
        if !database.trim().is_empty() {
            conn.query_drop(format!("USE {}", dialect::ident(DIALECT, database.trim())))
                .await
                .map_err(error)?;
        }
        Ok(conn)
    }

    /// Catalog rows, every value as text.
    async fn rows(&self, sql: &str) -> Result<Vec<Vec<Option<String>>>> {
        let mut conn = self.conn().await?;
        let rows: Vec<mysql_async::Row> = conn.query(sql).await.map_err(error)?;
        Ok(rows
            .into_iter()
            .map(|row| {
                let columns = row.columns();
                row.unwrap_raw()
                    .into_iter()
                    .zip(columns.iter())
                    .map(|(value, column)| value.and_then(|value| value_text(value, column)))
                    .collect()
            })
            .collect())
    }

    pub(crate) async fn version(&self) -> String {
        self.rows("SELECT VERSION()")
            .await
            .ok()
            .and_then(|rows| rows.into_iter().next())
            .and_then(|row| row.into_iter().next().flatten())
            .unwrap_or_default()
    }

    pub(crate) async fn databases(&self) -> Result<Vec<DatabaseInfo>> {
        let rows = self
            .rows(
                "SELECT s.SCHEMA_NAME, (SELECT SUM(t.DATA_LENGTH + t.INDEX_LENGTH) FROM information_schema.TABLES t \
                 WHERE t.TABLE_SCHEMA = s.SCHEMA_NAME) FROM information_schema.SCHEMATA s ORDER BY 1",
            )
            .await?;
        Ok(rows
            .into_iter()
            .map(|row| DatabaseInfo {
                name: text(&row, 0),
                size: number(&row, 1),
            })
            .collect())
    }

    pub(crate) async fn tables(&self, database: &str) -> Result<Vec<TableInfo>> {
        let rows = self
            .rows(&format!(
                "SELECT TABLE_NAME, TABLE_TYPE, TABLE_ROWS, DATA_LENGTH + INDEX_LENGTH, TABLE_COMMENT \
                 FROM information_schema.TABLES WHERE TABLE_SCHEMA = {} ORDER BY TABLE_NAME",
                dialect::text(DIALECT, database)
            ))
            .await?;
        Ok(rows
            .into_iter()
            .map(|row| TableInfo {
                name: text(&row, 0),
                kind: match text(&row, 1).as_str() {
                    "BASE TABLE" => TableKind::Table,
                    "VIEW" | "SYSTEM VIEW" => TableKind::View,
                    other => TableKind::Other(other.to_lowercase()),
                },
                rows: number(&row, 2),
                size: number(&row, 3),
                comment: text(&row, 4),
            })
            .collect())
    }

    pub(crate) async fn columns(&self, table: &TableRef) -> Result<Vec<ColumnInfo>> {
        let rows = self
            .rows(&format!(
                "SELECT COLUMN_NAME, COLUMN_TYPE, IS_NULLABLE, COLUMN_DEFAULT, COLUMN_KEY, EXTRA, COLUMN_COMMENT \
                 FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = {} AND TABLE_NAME = {} ORDER BY ORDINAL_POSITION",
                dialect::text(DIALECT, &table.database),
                dialect::text(DIALECT, &table.name)
            ))
            .await?;
        if rows.is_empty() {
            return Err(DbError::Refused(format!("no table {} here", table.name)));
        }
        Ok(rows
            .into_iter()
            .map(|row| {
                let extra = text(&row, 5);
                ColumnInfo {
                    name: text(&row, 0),
                    data_type: text(&row, 1),
                    nullable: text(&row, 2) == "YES",
                    // MariaDB writes a NULL default as the word.
                    default: row.get(3).cloned().flatten().filter(|default| default != "NULL"),
                    primary_key: text(&row, 4) == "PRI",
                    auto_increment: extra.to_lowercase().contains("auto_increment"),
                    extra,
                    comment: text(&row, 6),
                }
            })
            .collect())
    }

    pub(crate) async fn indexes(&self, table: &TableRef) -> Result<Vec<IndexInfo>> {
        let rows = self
            .rows(&format!(
                "SELECT INDEX_NAME, NON_UNIQUE, COLUMN_NAME FROM information_schema.STATISTICS \
                 WHERE TABLE_SCHEMA = {} AND TABLE_NAME = {} ORDER BY INDEX_NAME = 'PRIMARY' DESC, INDEX_NAME, SEQ_IN_INDEX",
                dialect::text(DIALECT, &table.database),
                dialect::text(DIALECT, &table.name)
            ))
            .await?;
        let mut indexes: Vec<IndexInfo> = Vec::new();
        for row in rows {
            let name = text(&row, 0);
            let column = text(&row, 2);
            match indexes.last_mut().filter(|index| index.name == name) {
                Some(index) => index.columns.push(column),
                None => indexes.push(IndexInfo {
                    primary: name == "PRIMARY",
                    unique: text(&row, 1) == "0",
                    name,
                    columns: vec![column],
                    definition: String::new(),
                }),
            }
        }
        for index in &mut indexes {
            let columns = index
                .columns
                .iter()
                .map(|column| dialect::ident(DIALECT, column))
                .collect::<Vec<_>>()
                .join(", ");
            index.definition = if index.primary {
                format!("PRIMARY KEY ({columns})")
            } else {
                format!(
                    "{}KEY {} ({columns})",
                    if index.unique { "UNIQUE " } else { "" },
                    dialect::ident(DIALECT, &index.name)
                )
            };
        }
        Ok(indexes)
    }

    pub(crate) async fn foreign_keys(&self, table: &TableRef) -> Result<Vec<ForeignKeyInfo>> {
        let rows = self
            .rows(&format!(
                "SELECT k.CONSTRAINT_NAME, k.COLUMN_NAME, k.REFERENCED_TABLE_SCHEMA, k.REFERENCED_TABLE_NAME, \
                 k.REFERENCED_COLUMN_NAME, r.UPDATE_RULE, r.DELETE_RULE \
                 FROM information_schema.KEY_COLUMN_USAGE k JOIN information_schema.REFERENTIAL_CONSTRAINTS r \
                 ON r.CONSTRAINT_SCHEMA = k.CONSTRAINT_SCHEMA AND r.CONSTRAINT_NAME = k.CONSTRAINT_NAME \
                 AND r.TABLE_NAME = k.TABLE_NAME \
                 WHERE k.TABLE_SCHEMA = {} AND k.TABLE_NAME = {} AND k.REFERENCED_TABLE_NAME IS NOT NULL \
                 ORDER BY k.CONSTRAINT_NAME, k.ORDINAL_POSITION",
                dialect::text(DIALECT, &table.database),
                dialect::text(DIALECT, &table.name)
            ))
            .await?;
        let mut keys: Vec<ForeignKeyInfo> = Vec::new();
        for row in rows {
            let name = text(&row, 0);
            match keys.last_mut().filter(|key| key.name == name) {
                Some(key) => {
                    key.columns.push(text(&row, 1));
                    key.referenced_columns.push(text(&row, 4));
                }
                None => keys.push(ForeignKeyInfo {
                    name,
                    columns: vec![text(&row, 1)],
                    references: TableRef::new(&text(&row, 2), &text(&row, 3)),
                    referenced_columns: vec![text(&row, 4)],
                    on_update: text(&row, 5),
                    on_delete: text(&row, 6),
                }),
            }
        }
        Ok(keys)
    }

    pub(crate) async fn definition(&self, table: &TableRef) -> Result<String> {
        let rows = self
            .rows(&format!("SHOW CREATE TABLE {}", dialect::table(DIALECT, table)))
            .await?;
        Ok(rows.first().map(|row| text(row, 1)).unwrap_or_default())
    }

    pub(crate) async fn browse(&self, table: &TableRef, request: &Browse) -> Result<Grid> {
        let columns = self.columns(table).await?;
        let mut sql = format!("SELECT * FROM {}", dialect::table(DIALECT, table));
        if !request.filter.trim().is_empty() {
            sql.push_str(&format!(" WHERE {}", request.filter.trim()));
        }
        let order: Vec<String> = if request.order.is_empty() {
            columns
                .iter()
                .filter(|column| column.primary_key)
                .map(|column| dialect::ident(DIALECT, &column.name))
                .collect()
        } else {
            request
                .order
                .iter()
                .map(|order| {
                    format!(
                        "{}{}",
                        dialect::ident(DIALECT, &order.column),
                        if order.descending { " DESC" } else { "" }
                    )
                })
                .collect()
        };
        if !order.is_empty() {
            sql.push_str(&format!(" ORDER BY {}", order.join(", ")));
        }
        let limit = if request.limit == 0 { super::DEFAULT_LIMIT as u64 } else { request.limit };
        sql.push_str(&format!(" LIMIT {limit} OFFSET {}", request.offset));
        let mut outcomes = self.run(&table.database, &sql, limit as usize).await?;
        let mut grid = outcomes.drain(..).find_map(|outcome| outcome.grid).unwrap_or_default();
        for column in &mut grid.columns {
            if let Some(info) = columns.iter().find(|info| info.name == column.name) {
                column.data_type = info.data_type.clone();
                column.primary_key = info.primary_key;
            }
        }
        grid.total_estimate = self
            .rows(&format!(
                "SELECT TABLE_ROWS FROM information_schema.TABLES WHERE TABLE_SCHEMA = {} AND TABLE_NAME = {}",
                dialect::text(DIALECT, &table.database),
                dialect::text(DIALECT, &table.name)
            ))
            .await?
            .first()
            .and_then(|row| number(row, 0));
        Ok(grid)
    }

    /// Runs text (one statement or several) in `database`, keeping at most
    /// `limit` rows of each result.
    async fn run(&self, database: &str, text: &str, limit: usize) -> Result<Vec<Outcome>> {
        let mut conn = self.conn_in(database).await?;
        self.running.store(conn.id(), Ordering::SeqCst);
        let result = run_text(&mut conn, text, limit).await;
        self.running.store(0, Ordering::SeqCst);
        result
    }

    pub(crate) async fn query(&self, database: &str, text: &str, limit: usize) -> Result<Vec<Outcome>> {
        self.run(database, text, limit).await
    }

    pub(crate) async fn cancel(&self) -> Result<()> {
        let id = self.running.load(Ordering::SeqCst);
        if id == 0 {
            return Ok(());
        }
        let mut conn = self.conn().await?;
        conn.query_drop(format!("KILL QUERY {id}")).await.map_err(error)
    }

    /// Runs statements: the transactional ones of a database together, in
    /// one transaction; the others (DDL, which commits by itself) alone.
    pub(crate) async fn execute(&self, statements: &[Statement]) -> Result<Vec<Outcome>> {
        let mut outcomes = Vec::new();
        let mut index = 0;
        while index < statements.len() {
            let statement = &statements[index];
            let mut conn = self.conn_in(&statement.database).await?;
            if !statement.transactional {
                outcomes.push(one(&mut conn, statement, &self.running).await?);
                index += 1;
                continue;
            }
            let end = statements[index..]
                .iter()
                .position(|next| !next.transactional || next.database != statement.database)
                .map_or(statements.len(), |offset| index + offset);
            conn.query_drop("START TRANSACTION").await.map_err(error)?;
            for statement in &statements[index..end] {
                match one(&mut conn, statement, &self.running).await {
                    Ok(outcome) => outcomes.push(outcome),
                    Err(failure) => {
                        let _ = conn.query_drop("ROLLBACK").await;
                        return Err(failure);
                    }
                }
            }
            conn.query_drop("COMMIT").await.map_err(error)?;
            index = end;
        }
        Ok(outcomes)
    }

    pub(crate) async fn users(&self) -> Result<Vec<UserInfo>> {
        let rows = self
            .rows("SELECT User, Host, Super_priv FROM mysql.user ORDER BY User, Host")
            .await?;
        Ok(rows
            .into_iter()
            .map(|row| UserInfo {
                user: UserRef {
                    name: text(&row, 0),
                    host: text(&row, 1),
                    database: String::new(),
                },
                roles: Vec::new(),
                can_login: true,
                superuser: text(&row, 2) == "Y",
            })
            .collect())
    }

    pub(crate) async fn privileges(&self, user: &UserRef) -> Result<Vec<String>> {
        let host = if user.host.trim().is_empty() { "%" } else { user.host.trim() };
        let rows = self
            .rows(&format!(
                "SHOW GRANTS FOR {}@{}",
                dialect::text(DIALECT, &user.name),
                dialect::text(DIALECT, host)
            ))
            .await?;
        Ok(rows.into_iter().map(|row| text(&row, 0)).collect())
    }
}

async fn one(conn: &mut Conn, statement: &Statement, running: &AtomicU32) -> Result<Outcome> {
    running.store(conn.id(), Ordering::SeqCst);
    let result = run_text(conn, &statement.text, super::DEFAULT_LIMIT).await;
    running.store(0, Ordering::SeqCst);
    let mut outcomes = result.map_err(|failure| in_statement(failure, &statement.text))?;
    let mut outcome = outcomes.pop().unwrap_or_default();
    outcome.statement = statement.text.clone();
    Ok(outcome)
}

async fn run_text(conn: &mut Conn, text: &str, limit: usize) -> Result<Vec<Outcome>> {
    let mut outcomes = Vec::new();
    let mut start = Instant::now();
    let mut result = conn.query_iter(text).await.map_err(error)?;
    // A result with no columns is a statement's OK (an UPDATE's count);
    // none at all, the end.
    while let Some(columns) = result.columns() {
        let columns: Option<Arc<[Column]>> = Some(columns).filter(|columns| !columns.is_empty());
        let affected = result.affected_rows();
        let info = result.info().into_owned();
        let warnings = result.warnings();
        let mut grid = columns.as_ref().map(|columns| Grid {
            columns: columns
                .iter()
                .map(|column| GridColumn {
                    name: column.name_str().into_owned(),
                    ..GridColumn::default()
                })
                .collect(),
            ..Grid::default()
        });
        while let Some(row) = result.next().await.map_err(error)? {
            if let Some(grid) = grid.as_mut() {
                if grid.rows.len() < limit {
                    let columns = row.columns();
                    grid.rows.push(
                        row.unwrap_raw()
                            .into_iter()
                            .zip(columns.iter())
                            .map(|(value, column)| value.and_then(|value| value_text(value, column)))
                            .collect(),
                    );
                } else {
                    grid.truncated = true;
                }
            }
        }
        let mut message = info;
        if warnings > 0 {
            message = format!("{message}{}{warnings} warning(s)", if message.is_empty() { "" } else { " · " });
        }
        let rows = grid.as_ref().map(|grid| grid.rows.len());
        outcomes.push(Outcome {
            affected: if grid.is_some() { None } else { Some(affected) },
            message: match rows {
                Some(rows) if message.is_empty() => format!("{rows} rows"),
                _ => message,
            },
            grid,
            duration_ms: elapsed_ms(start),
            ..Outcome::default()
        });
        start = Instant::now();
    }
    if outcomes.is_empty() {
        outcomes.push(Outcome {
            message: "nothing to run".to_owned(),
            ..Outcome::default()
        });
    }
    Ok(outcomes)
}

/// A value as text: binary columns as `0x…`.
fn value_text(value: Value, column: &Column) -> Option<String> {
    match value {
        Value::NULL => None,
        Value::Bytes(bytes) => {
            let binary = column.character_set() == 63
                && matches!(
                    column.column_type(),
                    ColumnType::MYSQL_TYPE_TINY_BLOB
                        | ColumnType::MYSQL_TYPE_MEDIUM_BLOB
                        | ColumnType::MYSQL_TYPE_LONG_BLOB
                        | ColumnType::MYSQL_TYPE_BLOB
                        | ColumnType::MYSQL_TYPE_VAR_STRING
                        | ColumnType::MYSQL_TYPE_STRING
                        | ColumnType::MYSQL_TYPE_VARCHAR
                        | ColumnType::MYSQL_TYPE_GEOMETRY
                        | ColumnType::MYSQL_TYPE_BIT
                );
            match (binary, String::from_utf8(bytes)) {
                (false, Ok(text)) => Some(text),
                (_, Ok(text)) => Some(super::hex(text.as_bytes())),
                (_, Err(failure)) => Some(super::hex(failure.as_bytes())),
            }
        }
        Value::Int(n) => Some(n.to_string()),
        Value::UInt(n) => Some(n.to_string()),
        Value::Float(n) => Some(n.to_string()),
        Value::Double(n) => Some(n.to_string()),
        other => Some(other.as_sql(true).trim_matches('\'').to_owned()),
    }
}

fn in_statement(failure: DbError, statement: &str) -> DbError {
    match failure {
        DbError::Statement { code, message, position } => {
            let line = statement.lines().next().unwrap_or_default();
            DbError::Statement {
                code,
                message: format!("{message}\n— in: {}", line.chars().take(120).collect::<String>()),
                position,
            }
        }
        other => other,
    }
}

/// What a failure of the driver means here.
fn error(failure: mysql_async::Error) -> DbError {
    use mysql_async::{DriverError, Error, IoError};
    match failure {
        Error::Server(server) => match server.code {
            1045 => DbError::AuthRefused(server.message),
            1317 => DbError::Cancelled,
            code => DbError::Statement {
                code: code.to_string(),
                message: server.message,
                position: None,
            },
        },
        Error::Driver(DriverError::NoClientSslFlagFromServer) => DbError::Tls("the server offers no TLS".to_owned()),
        Error::Io(IoError::Tls(tls)) => DbError::Tls(tls.to_string()),
        Error::Io(io) => DbError::Unreachable(io.to_string()),
        Error::Driver(driver) => DbError::Other(driver.to_string()),
        other => DbError::Other(other.to_string()),
    }
}

fn text(row: &[Option<String>], index: usize) -> String {
    row.get(index).cloned().flatten().unwrap_or_default()
}

fn number<T: std::str::FromStr>(row: &[Option<String>], index: usize) -> Option<T> {
    row.get(index)?.as_deref()?.trim().parse().ok()
}
