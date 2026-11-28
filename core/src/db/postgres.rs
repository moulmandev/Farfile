//! PostgreSQL, through `tokio-postgres`. A connection is to one database:
//! the engine keeps one per database used, opened on first use.
//!
//! What the user types runs with the simple query protocol, which gives
//! every value as text (what a grid shows) and takes several statements at
//! once. The catalog is read with parameters, every value cast to text.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use futures_util::{StreamExt, pin_mut};
use rustls::crypto::CryptoProvider;
use tokio::net::TcpStream;
use tokio_postgres::config::SslMode;
use tokio_postgres::tls::MakeTlsConnect;
use tokio_postgres::types::ToSql;
use tokio_postgres::{CancelToken, Client, NoTls, SimpleQueryMessage};

use super::dialect::{self, Dialect};
use super::{
    Browse, ColumnInfo, DatabaseInfo, DbError, ForeignKeyInfo, Grid, GridColumn, IndexInfo, Outcome, Result, Statement,
    TableInfo, TableKind, TableRef, Target, Tls, UserInfo, UserRef, elapsed_ms,
};

/// What separates the items of a list a catalog query joins into one text.
const SEPARATOR: char = '\u{1f}';

pub(crate) struct Engine {
    user: String,
    password: String,
    default_database: String,
    endpoint: (String, u16),
    /// The name the certificate is checked against: the database's host,
    /// also through a tunnel.
    server_name: String,
    tls: Tls,
    provider: Arc<CryptoProvider>,
    clients: tokio::sync::Mutex<HashMap<String, Arc<Client>>>,
    /// The query under way, to cancel.
    running: std::sync::Mutex<Option<CancelToken>>,
}

impl Engine {
    pub(crate) async fn connect(target: &Target, endpoint: &(String, u16), provider: Arc<CryptoProvider>) -> Result<Self> {
        let engine = Self {
            user: target.user.clone(),
            password: target.password.clone(),
            default_database: if target.database.trim().is_empty() {
                "postgres".to_owned()
            } else {
                target.database.trim().to_owned()
            },
            endpoint: endpoint.clone(),
            server_name: target.host.trim().to_owned(),
            tls: target.tls,
            provider,
            clients: tokio::sync::Mutex::new(HashMap::new()),
            running: std::sync::Mutex::new(None),
        };
        // Logging in now tells a wrong password at once.
        engine.client("").await?;
        Ok(engine)
    }

    async fn stream(&self) -> Result<TcpStream> {
        let address = (self.endpoint.0.as_str(), self.endpoint.1);
        let stream = tokio::time::timeout(super::CONNECT_TIMEOUT, TcpStream::connect(address))
            .await
            .map_err(|_| DbError::Unreachable("no answer".to_owned()))?
            .map_err(|error| DbError::Unreachable(error.to_string()))?;
        let _ = stream.set_nodelay(true);
        Ok(stream)
    }

    /// The connection to `database` (the default one when empty).
    async fn client(&self, database: &str) -> Result<Arc<Client>> {
        let database = if database.trim().is_empty() {
            self.default_database.clone()
        } else {
            database.trim().to_owned()
        };
        let mut clients = self.clients.lock().await;
        if let Some(client) = clients.get(&database).filter(|client| !client.is_closed()) {
            return Ok(client.clone());
        }
        let mut config = tokio_postgres::Config::new();
        config
            .user(&self.user)
            .password(&self.password)
            .dbname(&database)
            .application_name("Farfile")
            .connect_timeout(super::CONNECT_TIMEOUT)
            .ssl_mode(match self.tls {
                Tls::Off => SslMode::Disable,
                Tls::Prefer => SslMode::Prefer,
                Tls::Require | Tls::Verify => SslMode::Require,
            });
        let stream = self.stream().await?;
        let client = if self.tls == Tls::Off {
            let (client, connection) = config.connect_raw(stream, NoTls).await.map_err(error)?;
            super::runtime().spawn(async move {
                let _ = connection.await;
            });
            client
        } else {
            let tls_config = super::tls::client_config(self.provider.clone(), self.tls == Tls::Verify)?;
            let mut maker = tokio_postgres_rustls::MakeRustlsConnect::new(tls_config);
            let tls = <tokio_postgres_rustls::MakeRustlsConnect as MakeTlsConnect<TcpStream>>::make_tls_connect(
                &mut maker,
                &self.server_name,
            )
            .map_err(|error| DbError::Tls(error.to_string()))?;
            let (client, connection) = config.connect_raw(stream, tls).await.map_err(error)?;
            super::runtime().spawn(async move {
                let _ = connection.await;
            });
            client
        };
        let client = Arc::new(client);
        clients.insert(database, client.clone());
        Ok(client)
    }

    /// Catalog rows, every value as text.
    async fn rows(&self, database: &str, sql: &str, params: &[&str]) -> Result<Vec<Vec<Option<String>>>> {
        let client = self.client(database).await?;
        let params: Vec<&(dyn ToSql + Sync)> = params.iter().map(|param| param as &(dyn ToSql + Sync)).collect();
        let rows = client.query(sql, &params).await.map_err(error)?;
        Ok(rows
            .iter()
            .map(|row| (0..row.len()).map(|index| row.get::<_, Option<String>>(index)).collect())
            .collect())
    }

    pub(crate) async fn version(&self) -> String {
        self.rows("", "SELECT version()", &[])
            .await
            .ok()
            .and_then(|rows| rows.into_iter().next())
            .and_then(|row| row.into_iter().next().flatten())
            .unwrap_or_default()
    }

    pub(crate) async fn databases(&self) -> Result<Vec<DatabaseInfo>> {
        let rows = self
            .rows(
                "",
                "SELECT datname::text, CASE WHEN has_database_privilege(datname, 'CONNECT') \
                 THEN pg_database_size(datname)::text END FROM pg_database \
                 WHERE NOT datistemplate AND datallowconn ORDER BY 1",
                &[],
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

    pub(crate) async fn schemas(&self, database: &str) -> Result<Vec<String>> {
        let rows = self
            .rows(
                database,
                "SELECT nspname::text FROM pg_namespace WHERE nspname !~ '^pg_' AND nspname <> 'information_schema' \
                 ORDER BY nspname = 'public' DESC, nspname",
                &[],
            )
            .await?;
        Ok(rows.into_iter().map(|row| text(&row, 0)).collect())
    }

    pub(crate) async fn tables(&self, database: &str, schema: &str) -> Result<Vec<TableInfo>> {
        let rows = self
            .rows(
                database,
                "SELECT c.relname::text, c.relkind::text, c.reltuples::bigint::text, \
                 CASE WHEN c.relkind IN ('r', 'm', 'p') THEN pg_total_relation_size(c.oid)::text END, \
                 coalesce(obj_description(c.oid, 'pg_class'), '') \
                 FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
                 WHERE n.nspname = $1 AND c.relkind IN ('r', 'v', 'm', 'p', 'f') ORDER BY c.relname",
                &[schema],
            )
            .await?;
        Ok(rows
            .into_iter()
            .map(|row| TableInfo {
                name: text(&row, 0),
                kind: match text(&row, 1).as_str() {
                    "r" | "p" => TableKind::Table,
                    "v" => TableKind::View,
                    "m" => TableKind::MaterializedView,
                    "f" => TableKind::Other("foreign table".to_owned()),
                    other => TableKind::Other(other.to_owned()),
                },
                // -1 until the table was first analysed.
                rows: number::<i64>(&row, 2).filter(|rows| *rows >= 0),
                size: number(&row, 3),
                comment: text(&row, 4),
            })
            .collect())
    }

    pub(crate) async fn columns(&self, table: &TableRef) -> Result<Vec<ColumnInfo>> {
        let rows = self
            .rows(
                &table.database,
                "SELECT a.attname::text, format_type(a.atttypid, a.atttypmod), (NOT a.attnotnull)::text, \
                 pg_get_expr(d.adbin, d.adrelid), \
                 coalesce(a.attnum = ANY(i.indkey::int2[]), false)::text, \
                 (a.attidentity <> '' OR coalesce(pg_get_expr(d.adbin, d.adrelid) LIKE 'nextval(%', false))::text, \
                 a.attidentity::text, a.attgenerated::text, coalesce(col_description(a.attrelid, a.attnum), '') \
                 FROM pg_attribute a \
                 JOIN pg_class c ON c.oid = a.attrelid JOIN pg_namespace n ON n.oid = c.relnamespace \
                 LEFT JOIN pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum \
                 LEFT JOIN pg_index i ON i.indrelid = c.oid AND i.indisprimary \
                 WHERE n.nspname = $1 AND c.relname = $2 AND a.attnum > 0 AND NOT a.attisdropped \
                 ORDER BY a.attnum",
                &[table.schema_or_public(), &table.name],
            )
            .await?;
        if rows.is_empty() {
            return Err(DbError::Refused(format!("no table {} here", table.name)));
        }
        Ok(rows
            .into_iter()
            .map(|row| {
                let extra = match (text(&row, 6).as_str(), text(&row, 7).as_str()) {
                    ("a", _) => "GENERATED ALWAYS AS IDENTITY".to_owned(),
                    ("d", _) => "GENERATED BY DEFAULT AS IDENTITY".to_owned(),
                    (_, "s") => "GENERATED ALWAYS AS … STORED".to_owned(),
                    _ => String::new(),
                };
                ColumnInfo {
                    name: text(&row, 0),
                    data_type: text(&row, 1),
                    nullable: flag(&row, 2),
                    default: row.get(3).cloned().flatten(),
                    primary_key: flag(&row, 4),
                    auto_increment: flag(&row, 5),
                    extra,
                    comment: text(&row, 8),
                }
            })
            .collect())
    }

    pub(crate) async fn indexes(&self, table: &TableRef) -> Result<Vec<IndexInfo>> {
        let rows = self
            .rows(
                &table.database,
                "SELECT ic.relname::text, i.indisunique::text, i.indisprimary::text, pg_get_indexdef(i.indexrelid), \
                 array_to_string(ARRAY(SELECT pg_get_indexdef(i.indexrelid, k, true) \
                 FROM generate_series(1, i.indnkeyatts) k ORDER BY k), chr(31)) \
                 FROM pg_index i JOIN pg_class c ON c.oid = i.indrelid \
                 JOIN pg_namespace n ON n.oid = c.relnamespace JOIN pg_class ic ON ic.oid = i.indexrelid \
                 WHERE n.nspname = $1 AND c.relname = $2 ORDER BY i.indisprimary DESC, ic.relname",
                &[table.schema_or_public(), &table.name],
            )
            .await?;
        Ok(rows
            .into_iter()
            .map(|row| IndexInfo {
                name: text(&row, 0),
                unique: flag(&row, 1),
                primary: flag(&row, 2),
                definition: text(&row, 3),
                columns: list(&row, 4),
            })
            .collect())
    }

    pub(crate) async fn foreign_keys(&self, table: &TableRef) -> Result<Vec<ForeignKeyInfo>> {
        let rows = self
            .rows(
                &table.database,
                "SELECT con.conname::text, \
                 array_to_string(ARRAY(SELECT a.attname FROM unnest(con.conkey) WITH ORDINALITY k(n, o) \
                 JOIN pg_attribute a ON a.attrelid = con.conrelid AND a.attnum = k.n ORDER BY k.o), chr(31)), \
                 fn.nspname::text, fc.relname::text, \
                 array_to_string(ARRAY(SELECT a.attname FROM unnest(con.confkey) WITH ORDINALITY k(n, o) \
                 JOIN pg_attribute a ON a.attrelid = con.confrelid AND a.attnum = k.n ORDER BY k.o), chr(31)), \
                 con.confupdtype::text, con.confdeltype::text \
                 FROM pg_constraint con JOIN pg_class c ON c.oid = con.conrelid \
                 JOIN pg_namespace n ON n.oid = c.relnamespace \
                 JOIN pg_class fc ON fc.oid = con.confrelid JOIN pg_namespace fn ON fn.oid = fc.relnamespace \
                 WHERE con.contype = 'f' AND n.nspname = $1 AND c.relname = $2 ORDER BY con.conname",
                &[table.schema_or_public(), &table.name],
            )
            .await?;
        let action = |code: String| {
            match code.as_str() {
                "a" => "NO ACTION",
                "r" => "RESTRICT",
                "c" => "CASCADE",
                "n" => "SET NULL",
                "d" => "SET DEFAULT",
                _ => "",
            }
            .to_owned()
        };
        Ok(rows
            .into_iter()
            .map(|row| ForeignKeyInfo {
                name: text(&row, 0),
                columns: list(&row, 1),
                references: TableRef::in_schema(&table.database, &text(&row, 2), &text(&row, 3)),
                referenced_columns: list(&row, 4),
                on_update: action(text(&row, 5)),
                on_delete: action(text(&row, 6)),
            })
            .collect())
    }

    /// The name of the table's primary key constraint, if it has one.
    pub(crate) async fn primary_key_name(&self, table: &TableRef) -> Result<Option<String>> {
        let rows = self
            .rows(
                &table.database,
                "SELECT con.conname::text FROM pg_constraint con JOIN pg_class c ON c.oid = con.conrelid \
                 JOIN pg_namespace n ON n.oid = c.relnamespace \
                 WHERE con.contype = 'p' AND n.nspname = $1 AND c.relname = $2",
                &[table.schema_or_public(), &table.name],
            )
            .await?;
        Ok(rows.into_iter().next().map(|row| text(&row, 0)))
    }

    /// `CREATE VIEW`, or the table rebuilt from the catalog: its columns,
    /// its constraints, its other indexes and its comments.
    pub(crate) async fn definition(&self, table: &TableRef) -> Result<String> {
        let name = dialect::table(Dialect::Postgres, table);
        let kind = self
            .rows(
                &table.database,
                "SELECT c.relkind::text, CASE WHEN c.relkind IN ('v', 'm') THEN pg_get_viewdef(c.oid, true) END \
                 FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace WHERE n.nspname = $1 AND c.relname = $2",
                &[table.schema_or_public(), &table.name],
            )
            .await?;
        let Some(row) = kind.into_iter().next() else {
            return Err(DbError::Refused(format!("no table {} here", table.name)));
        };
        match text(&row, 0).as_str() {
            "v" => return Ok(format!("CREATE VIEW {name} AS\n{}", text(&row, 1).trim_end())),
            "m" => return Ok(format!("CREATE MATERIALIZED VIEW {name} AS\n{}", text(&row, 1).trim_end())),
            _ => {}
        }
        let columns = self.columns(table).await?;
        let mut lines: Vec<String> = columns
            .iter()
            .map(|column| {
                let mut line = format!("  {} {}", dialect::ident(Dialect::Postgres, &column.name), column.data_type);
                if column.extra.starts_with("GENERATED") && column.extra.contains("IDENTITY") {
                    line.push(' ');
                    line.push_str(&column.extra);
                }
                if !column.nullable {
                    line.push_str(" NOT NULL");
                }
                if let Some(default) = &column.default {
                    line.push_str(&format!(" DEFAULT {default}"));
                }
                line
            })
            .collect();
        let constraints = self
            .rows(
                &table.database,
                "SELECT con.conname::text, pg_get_constraintdef(con.oid, true) FROM pg_constraint con \
                 JOIN pg_class c ON c.oid = con.conrelid JOIN pg_namespace n ON n.oid = c.relnamespace \
                 WHERE n.nspname = $1 AND c.relname = $2 AND con.contype IN ('p', 'u', 'f', 'c', 'x') \
                 ORDER BY con.contype = 'p' DESC, con.conname",
                &[table.schema_or_public(), &table.name],
            )
            .await?;
        let mut constrained = Vec::new();
        for row in &constraints {
            constrained.push(text(row, 0));
            lines.push(format!(
                "  CONSTRAINT {} {}",
                dialect::ident(Dialect::Postgres, &text(row, 0)),
                text(row, 1)
            ));
        }
        let mut out = format!("CREATE TABLE {name} (\n{}\n);", lines.join(",\n"));
        for index in self.indexes(table).await? {
            if !constrained.contains(&index.name) {
                out.push_str(&format!("\n{};", index.definition));
            }
        }
        for column in columns.iter().filter(|column| !column.comment.is_empty()) {
            out.push_str(&format!(
                "\nCOMMENT ON COLUMN {name}.{} IS {};",
                dialect::ident(Dialect::Postgres, &column.name),
                dialect::text(Dialect::Postgres, &column.comment)
            ));
        }
        Ok(out)
    }

    pub(crate) async fn browse(&self, table: &TableRef, request: &Browse) -> Result<Grid> {
        let columns = self.columns(table).await?;
        let mut sql = format!("SELECT * FROM {}", dialect::table(Dialect::Postgres, table));
        if !request.filter.trim().is_empty() {
            sql.push_str(&format!(" WHERE {}", request.filter.trim()));
        }
        let order: Vec<String> = if request.order.is_empty() {
            // A stable order for the pages: the primary key's.
            columns
                .iter()
                .filter(|column| column.primary_key)
                .map(|column| dialect::ident(Dialect::Postgres, &column.name))
                .collect()
        } else {
            request
                .order
                .iter()
                .map(|order| {
                    format!(
                        "{}{}",
                        dialect::ident(Dialect::Postgres, &order.column),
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
        let mut outcomes = self.simple(&table.database, &sql, limit as usize).await?;
        let mut grid = outcomes
            .drain(..)
            .find_map(|outcome| outcome.grid)
            .unwrap_or_default();
        // The catalog knows the types and the key; binary as `0x…`.
        for column in &mut grid.columns {
            if let Some(info) = columns.iter().find(|info| info.name == column.name) {
                column.data_type = info.data_type.clone();
                column.primary_key = info.primary_key;
            }
        }
        let binary: Vec<bool> = grid.columns.iter().map(|column| column.data_type == "bytea").collect();
        for row in &mut grid.rows {
            for (cell, binary) in row.iter_mut().zip(&binary) {
                if let (Some(value), true) = (cell.as_mut(), *binary)
                    && let Some(hex) = value.strip_prefix("\\x")
                {
                    *value = format!("0x{hex}");
                }
            }
        }
        grid.total_estimate = self
            .rows(
                &table.database,
                "SELECT c.reltuples::bigint::text FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
                 WHERE n.nspname = $1 AND c.relname = $2",
                &[table.schema_or_public(), &table.name],
            )
            .await?
            .first()
            .and_then(|row| number::<i64>(row, 0))
            .filter(|rows| *rows >= 0);
        Ok(grid)
    }

    /// Runs text with the simple protocol, keeping at most `limit` rows of
    /// each result.
    async fn simple(&self, database: &str, text: &str, limit: usize) -> Result<Vec<Outcome>> {
        let client = self.client(database).await?;
        *self.running.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(client.cancel_token());
        let result = run_simple(&client, text, limit).await;
        *self.running.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        result
    }

    pub(crate) async fn query(&self, database: &str, text: &str, limit: usize) -> Result<Vec<Outcome>> {
        self.simple(database, text, limit).await
    }

    pub(crate) async fn cancel(&self) -> Result<()> {
        let token = self.running.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone();
        let Some(token) = token else {
            return Ok(());
        };
        let stream = self.stream().await?;
        if self.tls == Tls::Off {
            token.cancel_query_raw(stream, NoTls).await.map_err(error)
        } else {
            let tls_config = super::tls::client_config(self.provider.clone(), self.tls == Tls::Verify)?;
            let mut maker = tokio_postgres_rustls::MakeRustlsConnect::new(tls_config);
            let tls = <tokio_postgres_rustls::MakeRustlsConnect as MakeTlsConnect<TcpStream>>::make_tls_connect(
                &mut maker,
                &self.server_name,
            )
            .map_err(|error| DbError::Tls(error.to_string()))?;
            token.cancel_query_raw(stream, tls).await.map_err(error)
        }
    }

    /// Runs statements: the transactional ones of a database together, in
    /// one transaction.
    pub(crate) async fn execute(&self, statements: &[Statement]) -> Result<Vec<Outcome>> {
        let mut outcomes = Vec::new();
        let mut index = 0;
        while index < statements.len() {
            let statement = &statements[index];
            if !statement.transactional {
                outcomes.push(self.one(statement).await?);
                index += 1;
                continue;
            }
            let end = statements[index..]
                .iter()
                .position(|next| !next.transactional || next.database != statement.database)
                .map_or(statements.len(), |offset| index + offset);
            let client = self.client(&statement.database).await?;
            client.batch_execute("BEGIN").await.map_err(error)?;
            for statement in &statements[index..end] {
                match self.one(statement).await {
                    Ok(outcome) => outcomes.push(outcome),
                    Err(failure) => {
                        let _ = client.batch_execute("ROLLBACK").await;
                        return Err(failure);
                    }
                }
            }
            client.batch_execute("COMMIT").await.map_err(error)?;
            index = end;
        }
        Ok(outcomes)
    }

    async fn one(&self, statement: &Statement) -> Result<Outcome> {
        // PostgreSQL drops a database nobody is connected to, this session
        // included: its connections to the other databases close first (the
        // server waits a moment for them to go), and reopen when needed.
        if statement.text.starts_with("DROP DATABASE ") {
            self.clients.lock().await.retain(|database, _| *database == self.default_database);
        }
        let mut outcomes = self
            .simple(&statement.database, &statement.text, super::DEFAULT_LIMIT)
            .await
            .map_err(|failure| in_statement(failure, &statement.text))?;
        let mut outcome = outcomes.pop().unwrap_or_default();
        outcome.statement = statement.text.clone();
        Ok(outcome)
    }

    pub(crate) async fn users(&self) -> Result<Vec<UserInfo>> {
        let rows = self
            .rows(
                "",
                "SELECT r.rolname::text, r.rolcanlogin::text, r.rolsuper::text, \
                 array_to_string(ARRAY(SELECT b.rolname FROM pg_auth_members m JOIN pg_roles b ON m.roleid = b.oid \
                 WHERE m.member = r.oid ORDER BY 1), chr(31)) \
                 FROM pg_roles r WHERE r.rolname !~ '^pg_' ORDER BY r.rolcanlogin DESC, 1",
                &[],
            )
            .await?;
        Ok(rows
            .into_iter()
            .map(|row| UserInfo {
                user: UserRef {
                    name: text(&row, 0),
                    ..UserRef::default()
                },
                can_login: flag(&row, 1),
                superuser: flag(&row, 2),
                roles: list(&row, 3),
            })
            .collect())
    }

    /// Its attributes, its roles, and what it was granted on the databases,
    /// and on the schemas and tables of `user.database` (the default one
    /// when empty).
    pub(crate) async fn privileges(&self, user: &UserRef) -> Result<Vec<String>> {
        let mut lines = Vec::new();
        for row in self
            .rows(
                "",
                "SELECT rolsuper::text, rolcreatedb::text, rolcreaterole::text, rolcanlogin::text FROM pg_roles \
                 WHERE rolname = $1",
                &[&user.name],
            )
            .await?
        {
            let attributes: Vec<&str> = [("SUPERUSER", 0), ("CREATEDB", 1), ("CREATEROLE", 2), ("LOGIN", 3)]
                .into_iter()
                .filter(|(_, index)| flag(&row, *index))
                .map(|(word, _)| word)
                .collect();
            if !attributes.is_empty() {
                lines.push(format!("ROLE {}", attributes.join(" ")));
            }
        }
        for (sql, what, database) in [
            (
                "SELECT d.datname::text, string_agg(a.privilege_type, ', ' ORDER BY a.privilege_type) \
                 FROM pg_database d, aclexplode(d.datacl) a JOIN pg_roles r ON r.oid = a.grantee \
                 WHERE r.rolname = $1 GROUP BY 1 ORDER BY 1",
                "DATABASE",
                "",
            ),
            (
                "SELECT n.nspname::text, string_agg(a.privilege_type, ', ' ORDER BY a.privilege_type) \
                 FROM pg_namespace n, aclexplode(n.nspacl) a JOIN pg_roles r ON r.oid = a.grantee \
                 WHERE r.rolname = $1 GROUP BY 1 ORDER BY 1",
                "SCHEMA",
                user.database.as_str(),
            ),
            (
                "SELECT quote_ident(n.nspname) || '.' || quote_ident(c.relname), \
                 string_agg(a.privilege_type, ', ' ORDER BY a.privilege_type) \
                 FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace, aclexplode(c.relacl) a \
                 JOIN pg_roles r ON r.oid = a.grantee WHERE r.rolname = $1 GROUP BY 1 ORDER BY 1",
                "TABLE",
                user.database.as_str(),
            ),
        ] {
            for row in self.rows(database, sql, &[&user.name]).await? {
                lines.push(format!("GRANT {} ON {what} {}", text(&row, 1), text(&row, 0)));
            }
        }
        for row in self
            .rows(
                "",
                "SELECT b.rolname::text FROM pg_auth_members m JOIN pg_roles b ON m.roleid = b.oid \
                 JOIN pg_roles r ON m.member = r.oid WHERE r.rolname = $1 ORDER BY 1",
                &[&user.name],
            )
            .await?
        {
            lines.push(format!("MEMBER OF {}", text(&row, 0)));
        }
        Ok(lines)
    }
}

async fn run_simple(client: &Client, text: &str, limit: usize) -> Result<Vec<Outcome>> {
    let mut outcomes = Vec::new();
    let mut current = Outcome::default();
    let mut grid: Option<Grid> = None;
    let mut start = Instant::now();
    let stream = client.simple_query_raw(text).await.map_err(error)?;
    pin_mut!(stream);
    while let Some(message) = stream.next().await {
        match message.map_err(error)? {
            SimpleQueryMessage::RowDescription(columns) => {
                grid = Some(Grid {
                    columns: columns
                        .iter()
                        .map(|column| GridColumn {
                            name: column.name().to_owned(),
                            ..GridColumn::default()
                        })
                        .collect(),
                    ..Grid::default()
                });
            }
            SimpleQueryMessage::Row(row) => {
                let grid = grid.get_or_insert_with(|| Grid {
                    columns: row
                        .columns()
                        .iter()
                        .map(|column| GridColumn {
                            name: column.name().to_owned(),
                            ..GridColumn::default()
                        })
                        .collect(),
                    ..Grid::default()
                });
                if grid.rows.len() < limit {
                    grid.rows.push((0..row.len()).map(|index| row.get(index).map(str::to_owned)).collect());
                } else {
                    grid.truncated = true;
                }
            }
            SimpleQueryMessage::CommandComplete(count) => {
                current.duration_ms = elapsed_ms(start);
                match grid.take() {
                    Some(grid) => {
                        current.grid = Some(grid);
                        current.message = format!("{count} rows");
                    }
                    None => current.affected = Some(count),
                }
                outcomes.push(std::mem::take(&mut current));
                start = Instant::now();
            }
            _ => {}
        }
    }
    if outcomes.is_empty() {
        outcomes.push(Outcome {
            message: "nothing to run".to_owned(),
            ..Outcome::default()
        });
    }
    Ok(outcomes)
}

fn in_statement(failure: DbError, statement: &str) -> DbError {
    match failure {
        DbError::Statement { code, message, position } => DbError::Statement {
            code,
            message: format!("{message}\n— in: {}", first_line(statement)),
            position,
        },
        other => other,
    }
}

fn first_line(statement: &str) -> String {
    let line = statement.lines().next().unwrap_or_default();
    if line.chars().count() > 120 {
        format!("{}…", line.chars().take(120).collect::<String>())
    } else {
        line.to_owned()
    }
}

/// What a failure of the driver means here.
fn error(failure: tokio_postgres::Error) -> DbError {
    if let Some(db) = failure.as_db_error() {
        let code = db.code().code().to_owned();
        // Invalid password, or no such role.
        if code == "28P01" || code == "28000" {
            return DbError::AuthRefused(db.message().to_owned());
        }
        if code == "57014" {
            return DbError::Cancelled;
        }
        let position = match db.position() {
            Some(tokio_postgres::error::ErrorPosition::Original(at)) => Some(*at),
            _ => None,
        };
        let mut message = db.message().to_owned();
        if let Some(detail) = db.detail() {
            message.push_str(&format!("\n{detail}"));
        }
        if let Some(hint) = db.hint() {
            message.push_str(&format!("\n{hint}"));
        }
        return DbError::Statement { code, message, position };
    }
    let text = failure.to_string();
    let lower = text.to_lowercase();
    if lower.contains("tls") || lower.contains("ssl") || lower.contains("certificate") {
        return DbError::Tls(text);
    }
    if failure.is_closed() || lower.contains("connection") || lower.contains("timed out") {
        return DbError::Unreachable(text);
    }
    DbError::Other(text)
}

fn text(row: &[Option<String>], index: usize) -> String {
    row.get(index).cloned().flatten().unwrap_or_default()
}

fn flag(row: &[Option<String>], index: usize) -> bool {
    matches!(text(row, index).as_str(), "true" | "t")
}

fn number<T: std::str::FromStr>(row: &[Option<String>], index: usize) -> Option<T> {
    row.get(index)?.as_deref()?.trim().parse().ok()
}

fn list(row: &[Option<String>], index: usize) -> Vec<String> {
    let value = text(row, index);
    if value.is_empty() {
        return Vec::new();
    }
    value.split(SEPARATOR).map(str::to_owned).collect()
}
