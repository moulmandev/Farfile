//! The database client shared by the desktop and the phone: MySQL and
//! MariaDB, PostgreSQL, MongoDB, reached directly or through an SSH tunnel
//! over one of the user's saved connections.
//!
//! Everything here blocks, like [`crate::ssh`]: the calls run on one small
//! Tokio runtime owned by this module ([`runtime`]), so the apps need none.
//! They must not be made from inside a Tokio runtime of their own (a thread
//! of the desktop's worker, say): call them from a plain thread.
//!
//! - [`connect`] opens a [`Session`] (and its tunnel, when the target goes
//!   [`Target::via`] an SSH server);
//! - navigation: [`Session::databases`], [`Session::schemas`],
//!   [`Session::tables`], [`Session::columns`], [`Session::indexes`],
//!   [`Session::foreign_keys`], [`Session::definition`];
//! - data: [`Session::browse`] (a page of a table as a [`Grid`]),
//!   [`Session::query`] (what the user typed, several statements at once),
//!   [`Session::cancel`];
//! - changes, always in two steps so that the user sees what will run:
//!   [`Session::plan`] (cells edited, rows added or deleted),
//!   [`Session::plan_documents`] (MongoDB), [`Session::plan_admin`]
//!   (databases, tables, columns, indexes, foreign keys, users and their
//!   privileges, collections) give [`Statement`]s, which
//!   [`Session::execute`] runs;
//! - [`export`]: a grid as CSV or JSON.
//!
//! Every name and value that goes into a statement is quoted by
//! [`dialect`]. What the user types on purpose (a `WHERE` filter, a column
//! type, a default expression, the query editor) goes in as typed: they see
//! it in the preview before it runs.

pub mod dialect;
pub mod export;
mod mongo;
pub mod mongo_json;
mod mysql;
mod postgres;
pub mod sql;
mod tls;
mod tunnel;

#[cfg(test)]
mod live_tests;

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use crate::ssh;

/// How long connecting may take.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
/// The rows a query keeps by default; more are left out ([`Grid::truncated`]).
pub const DEFAULT_LIMIT: usize = 1000;

/// The one runtime of the database client.
pub(crate) fn runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("farfile-db")
            .enable_all()
            .build()
            .expect("starting the database runtime")
    })
}

/// The kind of server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// MySQL and MariaDB.
    MySql,
    Postgres,
    Mongo,
}

impl Kind {
    pub fn default_port(self) -> u16 {
        match self {
            Self::MySql => 3306,
            Self::Postgres => 5432,
            Self::Mongo => 27017,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::MySql => "MySQL / MariaDB",
            Self::Postgres => "PostgreSQL",
            Self::Mongo => "MongoDB",
        }
    }

    /// The SQL dialect, none for MongoDB.
    pub fn dialect(self) -> Option<dialect::Dialect> {
        match self {
            Self::MySql => Some(dialect::Dialect::MySql),
            Self::Postgres => Some(dialect::Dialect::Postgres),
            Self::Mongo => None,
        }
    }
}

/// Encryption of the connection to the database.
///
/// As `libpq` does, [`Tls::Prefer`] and [`Tls::Require`] encrypt without
/// checking the server's certificate (self-signed ones are the rule on
/// self-hosted databases); [`Tls::Verify`] checks it against the usual
/// authorities and the host name. Through an SSH tunnel the tunnel itself
/// is encrypted, and [`Tls::Off`] is the usual choice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tls {
    Off,
    /// Encrypt when the server offers it.
    #[default]
    Prefer,
    Require,
    Verify,
}

/// Where a database is, and how to log in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Target {
    pub kind: Option<Kind>,
    /// As seen from the SSH server when [`Target::via`] is set (often
    /// `127.0.0.1`), from here otherwise.
    pub host: String,
    /// 0 for [`Kind::default_port`].
    pub port: u16,
    pub user: String,
    pub password: String,
    /// The database to start in: needed by PostgreSQL (a connection is to
    /// one database; `postgres` when empty), the authentication database of
    /// MongoDB (`admin` when empty), optional for MySQL.
    pub database: String,
    pub tls: Tls,
    /// MongoDB only: a whole connection string (`mongodb://…` or
    /// `mongodb+srv://…`), used instead of the fields above when set (not
    /// through a tunnel).
    pub uri: String,
    /// The SSH server to go through, when the database only listens there.
    pub via: Option<ssh::Target>,
}

impl Target {
    pub fn port(&self) -> u16 {
        match (self.port, self.kind) {
            (0, Some(kind)) => kind.default_port(),
            (port, _) => port,
        }
    }
}

/// Why a call failed, for the apps to word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DbError {
    /// The database (or the SSH server) could not be reached.
    Unreachable(String),
    /// The database refused the user or the password.
    AuthRefused(String),
    /// Encryption failed: no TLS on the server while required, a
    /// certificate that does not check out.
    Tls(String),
    /// The SSH server shows another key than the one trusted.
    HostKeyChanged { expected: String, seen: String },
    /// The SSH server refused the login.
    SshLoginRefused,
    /// The tunnel could not reach the database from the SSH server.
    TunnelRefused(String),
    /// The database refused a statement: its code (`42P01`, `1146`…), its
    /// message, and where in the statement when it says so (1-based).
    Statement {
        code: String,
        message: String,
        position: Option<u32>,
    },
    /// Refused here, before anything was sent: a table without a primary
    /// key to edit, an action this kind of database does not have…
    Refused(String),
    /// The query was cancelled.
    Cancelled,
    Other(String),
}

impl std::fmt::Display for DbError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unreachable(why) => write!(f, "out of reach: {why}"),
            Self::AuthRefused(why) => write!(f, "login refused: {why}"),
            Self::Tls(why) => write!(f, "encryption failed: {why}"),
            Self::HostKeyChanged { expected, seen } => {
                write!(f, "the SSH server's key changed: {seen} instead of {expected}")
            }
            Self::SshLoginRefused => f.write_str("the SSH server refused the login"),
            Self::TunnelRefused(why) => write!(f, "the SSH server cannot reach the database: {why}"),
            Self::Statement { code, message, .. } if code.is_empty() => f.write_str(message),
            Self::Statement { code, message, .. } => write!(f, "{message} ({code})"),
            Self::Refused(why) => f.write_str(why),
            Self::Cancelled => f.write_str("cancelled"),
            Self::Other(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for DbError {}

impl DbError {
    /// What an SSH failure means here.
    pub(crate) fn from_ssh(error: &anyhow::Error) -> Self {
        match error.downcast_ref::<ssh::SshError>() {
            Some(ssh::SshError::HostKeyChanged { expected, seen }) => Self::HostKeyChanged {
                expected: expected.clone(),
                seen: seen.clone(),
            },
            Some(ssh::SshError::LoginRefused) => Self::SshLoginRefused,
            Some(ssh::SshError::Unreachable(why)) => Self::Unreachable(why.clone()),
            None => Self::Unreachable(format!("{error:#}")),
        }
    }
}

pub type Result<T> = std::result::Result<T, DbError>;

/// A database of the server.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DatabaseInfo {
    pub name: String,
    /// In bytes, when the server says.
    pub size: Option<u64>,
}

/// A table, view or collection.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TableRef {
    pub database: String,
    /// PostgreSQL only (`public` when none).
    pub schema: Option<String>,
    pub name: String,
}

impl TableRef {
    pub fn new(database: &str, name: &str) -> Self {
        Self {
            database: database.to_owned(),
            schema: None,
            name: name.to_owned(),
        }
    }

    pub fn in_schema(database: &str, schema: &str, name: &str) -> Self {
        Self {
            database: database.to_owned(),
            schema: Some(schema.to_owned()),
            name: name.to_owned(),
        }
    }

    /// The schema of a PostgreSQL table.
    pub fn schema_or_public(&self) -> &str {
        self.schema.as_deref().filter(|schema| !schema.is_empty()).unwrap_or("public")
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum TableKind {
    #[default]
    Table,
    View,
    MaterializedView,
    Collection,
    Other(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TableInfo {
    pub name: String,
    pub kind: TableKind,
    /// The server's estimate of its rows or documents.
    pub rows: Option<i64>,
    /// Data and indexes, in bytes.
    pub size: Option<u64>,
    pub comment: String,
}

/// A column, or a field seen in a sample of a collection's documents.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ColumnInfo {
    pub name: String,
    /// As the server writes it (`varchar(255)`, `integer`…); for MongoDB,
    /// the BSON types seen (`string`, `int`…), joined with `|`.
    pub data_type: String,
    pub nullable: bool,
    /// The default expression, as the server writes it.
    pub default: Option<String>,
    pub primary_key: bool,
    /// `AUTO_INCREMENT`, identity or serial.
    pub auto_increment: bool,
    /// What else the server says (`on update CURRENT_TIMESTAMP`…).
    pub extra: String,
    pub comment: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IndexInfo {
    pub name: String,
    /// In order; for MongoDB, `field` or `-field` for a descending one.
    pub columns: Vec<String>,
    pub unique: bool,
    pub primary: bool,
    /// The server's own definition (`CREATE INDEX …`, the keys as JSON).
    pub definition: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ForeignKeyInfo {
    pub name: String,
    pub columns: Vec<String>,
    pub references: TableRef,
    pub referenced_columns: Vec<String>,
    pub on_update: String,
    pub on_delete: String,
}

/// A column of a [`Grid`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GridColumn {
    pub name: String,
    /// When known (browsing a table): as in [`ColumnInfo::data_type`].
    pub data_type: String,
    pub primary_key: bool,
}

/// Rows as text: every value as the server writes it (`NULL` is None;
/// binary values as `0x…` hexadecimal; MongoDB values as relaxed
/// Extended JSON, strings as they are).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Grid {
    pub columns: Vec<GridColumn>,
    pub rows: Vec<Vec<Option<String>>>,
    /// The rows of the whole table, as the server estimates them (browse).
    pub total_estimate: Option<i64>,
    /// More rows came than the limit: the rest were left out.
    pub truncated: bool,
}

/// A page of a table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Browse {
    /// SQL: what goes after `WHERE`, as typed. MongoDB: a filter document
    /// (Extended JSON, or the shell's `{name: 'x'}` style).
    pub filter: String,
    pub order: Vec<Order>,
    /// 0 for [`DEFAULT_LIMIT`].
    pub limit: u64,
    pub offset: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Order {
    pub column: String,
    pub descending: bool,
}

/// What one statement of [`Session::query`] or [`Session::execute`] gave.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// The statement, when known separately (execute), or empty.
    pub statement: String,
    /// The rows it returned, if any.
    pub grid: Option<Grid>,
    /// MongoDB: the documents themselves, as pretty Extended JSON.
    pub documents: Vec<String>,
    /// Rows changed, when the server says.
    pub affected: Option<u64>,
    /// What the server said besides (warnings, the command's tag…).
    pub message: String,
    pub duration_ms: u64,
}

/// A value to write into a cell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cell {
    Null,
    /// The text of the value, quoted as a string literal: the server turns
    /// it into the column's type (`42`, `2024-01-31`, `true`…).
    Text(String),
    /// Binary data, written as a hexadecimal literal.
    Bytes(Vec<u8>),
    /// The column's default (`DEFAULT`).
    Default,
}

/// A change to the rows of a table. A row is found by its primary key: the
/// values of every key column, as they were before the change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Update {
        key: Vec<(String, Cell)>,
        set: Vec<(String, Cell)>,
    },
    Insert {
        values: Vec<(String, Cell)>,
    },
    Delete {
        key: Vec<(String, Cell)>,
    },
}

/// A change to the documents of a collection, in Extended JSON (or the
/// shell's style).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DocumentChange {
    Insert { document: String },
    /// The document whose `_id` is `id` becomes `document`.
    Replace { id: String, document: String },
    Delete { id: String },
}

/// A statement to run, as shown before it runs: SQL, or a MongoDB command
/// document in Extended JSON (run with `runCommand` on [`Self::database`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Statement {
    pub text: String,
    /// Where it runs: the database of a MySQL `USE`, the database a
    /// PostgreSQL connection is to, the database of a MongoDB command.
    pub database: String,
    /// False for what cannot run inside a transaction (PostgreSQL's
    /// `CREATE DATABASE`, MySQL's DDL commits by itself anyway): run on its
    /// own.
    pub transactional: bool,
}

/// A column of [`Admin::CreateTable`] and [`AlterOp`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ColumnDef {
    pub name: String,
    /// As typed: `varchar(255)`, `integer`, `timestamp with time zone`…
    pub data_type: String,
    pub nullable: bool,
    /// An SQL expression, as typed (`0`, `'none'`, `CURRENT_TIMESTAMP`).
    pub default: Option<String>,
    /// MySQL `AUTO_INCREMENT`, PostgreSQL `GENERATED BY DEFAULT AS
    /// IDENTITY`.
    pub auto_increment: bool,
    pub comment: Option<String>,
}

/// One change of [`Admin::AlterTable`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AlterOp {
    AddColumn(ColumnDef),
    /// The column `name` becomes `column` (its name included).
    ModifyColumn { name: String, column: ColumnDef },
    RenameColumn { from: String, to: String },
    DropColumn(String),
    /// The primary key becomes these columns (the old one goes).
    SetPrimaryKey(Vec<String>),
    DropPrimaryKey,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IndexDef {
    pub name: String,
    /// MongoDB: `-field` for descending.
    pub columns: Vec<String>,
    pub unique: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ForeignKeyDef {
    pub name: String,
    pub columns: Vec<String>,
    pub references: TableRef,
    pub referenced_columns: Vec<String>,
    /// `CASCADE`, `SET NULL`, `SET DEFAULT`, `RESTRICT` or `NO ACTION`;
    /// empty for the server's default.
    pub on_delete: String,
    pub on_update: String,
}

/// A user or role.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct UserRef {
    pub name: String,
    /// MySQL: where it may log in from (`%` for anywhere, `localhost`…).
    pub host: String,
    /// MongoDB: its authentication database (`admin` when empty).
    /// PostgreSQL, for [`Session::privileges`]: the database whose schemas
    /// and tables are looked at (each database has its own; the
    /// connection's when empty).
    pub database: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UserInfo {
    pub user: UserRef,
    /// PostgreSQL: the roles it is a member of; MongoDB: its roles
    /// (`readWrite@shop`).
    pub roles: Vec<String>,
    pub can_login: bool,
    pub superuser: bool,
}

/// What privileges apply to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GrantTarget {
    /// Every database (MySQL `*.*`; MongoDB roles on `admin`).
    Global,
    Database(String),
    /// PostgreSQL: a schema of a database.
    Schema { database: String, schema: String },
    Table(TableRef),
}

/// A change of structure or of users: [`Session::plan_admin`] turns it into
/// statements to show, [`Session::execute`] runs them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Admin {
    CreateDatabase { name: String },
    DropDatabase { name: String },
    /// MongoDB: a collection.
    CreateTable {
        table: TableRef,
        columns: Vec<ColumnDef>,
        primary_key: Vec<String>,
    },
    AlterTable { table: TableRef, operations: Vec<AlterOp> },
    DropTable { table: TableRef },
    RenameTable { table: TableRef, to: String },
    /// Every row (or document) goes; the table stays.
    TruncateTable { table: TableRef },
    CreateIndex { table: TableRef, index: IndexDef },
    DropIndex { table: TableRef, name: String },
    AddForeignKey { table: TableRef, key: ForeignKeyDef },
    DropForeignKey { table: TableRef, name: String },
    CreateUser { user: UserRef, password: String },
    DropUser { user: UserRef },
    SetPassword { user: UserRef, password: String },
    /// Privileges by name (see [`dialect::privileges`]; MongoDB: roles).
    Grant { user: UserRef, privileges: Vec<String>, on: GrantTarget },
    Revoke { user: UserRef, privileges: Vec<String>, on: GrantTarget },
}

/// One per session: the size of its variants does not matter.
#[allow(clippy::large_enum_variant)]
enum Engine {
    MySql(mysql::Engine),
    Postgres(postgres::Engine),
    Mongo(mongo::Engine),
}

/// An open connection to a database server (and its tunnel). Safe to share
/// between threads; the calls of one session run one at a time, except
/// [`Session::cancel`].
pub struct Session {
    kind: Kind,
    engine: Engine,
    version: String,
    /// Kept open as long as the session.
    tunnel: Option<tunnel::Tunnel>,
}

/// Connects to `target`, through its SSH server when it has one. The TLS of
/// the database uses `provider` (the app's: aws-lc-rs on the desktop, ring
/// on phones).
pub fn connect(target: &Target, provider: Arc<rustls::crypto::CryptoProvider>) -> Result<Session> {
    let kind = target
        .kind
        .ok_or_else(|| DbError::Refused("no kind of database given".to_owned()))?;
    runtime().block_on(async {
        let tunnel = match &target.via {
            Some(via) if target.uri.trim().is_empty() || kind != Kind::Mongo => {
                Some(tunnel::Tunnel::open(via, target.host.trim(), target.port()).await?)
            }
            _ => None,
        };
        // Through a tunnel, the driver connects to this computer's end of it.
        let endpoint = match &tunnel {
            Some(tunnel) => ("127.0.0.1".to_owned(), tunnel.port()),
            None => (target.host.trim().to_owned(), target.port()),
        };
        let (engine, version) = match kind {
            Kind::MySql => {
                let engine = mysql::Engine::connect(target, &endpoint, provider).await?;
                let version = engine.version().await;
                (Engine::MySql(engine), version)
            }
            Kind::Postgres => {
                let engine = postgres::Engine::connect(target, &endpoint, provider).await?;
                let version = engine.version().await;
                (Engine::Postgres(engine), version)
            }
            Kind::Mongo => {
                let engine = mongo::Engine::connect(target, &endpoint, tunnel.is_some()).await?;
                let version = engine.version().await;
                (Engine::Mongo(engine), version)
            }
        };
        Ok(Session {
            kind,
            engine,
            version,
            tunnel,
        })
    })
}

impl Session {
    pub fn kind(&self) -> Kind {
        self.kind
    }

    /// The server's version, as it says it (`8.4.3`, `PostgreSQL 17.2 …`).
    pub fn version(&self) -> &str {
        &self.version
    }

    /// The fingerprint of the SSH server's key, through a tunnel: to trust
    /// on first use.
    pub fn host_key(&self) -> Option<&str> {
        self.tunnel.as_ref().map(tunnel::Tunnel::host_key)
    }

    /// The databases of the server.
    pub fn databases(&self) -> Result<Vec<DatabaseInfo>> {
        runtime().block_on(async {
            match &self.engine {
                Engine::MySql(engine) => engine.databases().await,
                Engine::Postgres(engine) => engine.databases().await,
                Engine::Mongo(engine) => engine.databases().await,
            }
        })
    }

    /// The schemas of a PostgreSQL database; none elsewhere.
    pub fn schemas(&self, database: &str) -> Result<Vec<String>> {
        runtime().block_on(async {
            match &self.engine {
                Engine::Postgres(engine) => engine.schemas(database).await,
                _ => Ok(Vec::new()),
            }
        })
    }

    /// The tables and views of a database (PostgreSQL: of `schema`, `public`
    /// when none), or its collections.
    pub fn tables(&self, database: &str, schema: Option<&str>) -> Result<Vec<TableInfo>> {
        runtime().block_on(async {
            match &self.engine {
                Engine::MySql(engine) => engine.tables(database).await,
                Engine::Postgres(engine) => engine.tables(database, schema.unwrap_or("public")).await,
                Engine::Mongo(engine) => engine.tables(database).await,
            }
        })
    }

    /// The columns of a table, in order; for a collection, the fields seen in
    /// a sample of its documents.
    pub fn columns(&self, table: &TableRef) -> Result<Vec<ColumnInfo>> {
        runtime().block_on(self.columns_async(table))
    }

    async fn columns_async(&self, table: &TableRef) -> Result<Vec<ColumnInfo>> {
        match &self.engine {
            Engine::MySql(engine) => engine.columns(table).await,
            Engine::Postgres(engine) => engine.columns(table).await,
            Engine::Mongo(engine) => engine.columns(table).await,
        }
    }

    pub fn indexes(&self, table: &TableRef) -> Result<Vec<IndexInfo>> {
        runtime().block_on(async {
            match &self.engine {
                Engine::MySql(engine) => engine.indexes(table).await,
                Engine::Postgres(engine) => engine.indexes(table).await,
                Engine::Mongo(engine) => engine.indexes(table).await,
            }
        })
    }

    /// The foreign keys of a table; none for MongoDB.
    pub fn foreign_keys(&self, table: &TableRef) -> Result<Vec<ForeignKeyInfo>> {
        runtime().block_on(async {
            match &self.engine {
                Engine::MySql(engine) => engine.foreign_keys(table).await,
                Engine::Postgres(engine) => engine.foreign_keys(table).await,
                Engine::Mongo(_) => Ok(Vec::new()),
            }
        })
    }

    /// The statement that would create the table or view as it is
    /// (`SHOW CREATE TABLE`, rebuilt from the catalog for PostgreSQL); for a
    /// collection, its options and indexes as JSON.
    pub fn definition(&self, table: &TableRef) -> Result<String> {
        runtime().block_on(async {
            match &self.engine {
                Engine::MySql(engine) => engine.definition(table).await,
                Engine::Postgres(engine) => engine.definition(table).await,
                Engine::Mongo(engine) => engine.definition(table).await,
            }
        })
    }

    /// A page of a table, with its columns' types and primary key.
    pub fn browse(&self, table: &TableRef, request: &Browse) -> Result<Grid> {
        runtime().block_on(async {
            match &self.engine {
                Engine::MySql(engine) => engine.browse(table, request).await,
                Engine::Postgres(engine) => engine.browse(table, request).await,
                Engine::Mongo(engine) => engine.browse(table, request).await,
            }
        })
    }

    /// Runs what the user typed in `database`: SQL, one statement or
    /// several; for MongoDB, a command document or the shell's
    /// `db.collection.find({…})` and the like. Each result keeps at most
    /// `limit` rows (0 for [`DEFAULT_LIMIT`]).
    pub fn query(&self, database: &str, text: &str, limit: usize) -> Result<Vec<Outcome>> {
        let limit = if limit == 0 { DEFAULT_LIMIT } else { limit };
        runtime().block_on(async {
            match &self.engine {
                Engine::MySql(engine) => engine.query(database, text, limit).await,
                Engine::Postgres(engine) => engine.query(database, text, limit).await,
                Engine::Mongo(engine) => engine.query(database, text, limit).await,
            }
        })
    }

    /// Stops what [`Session::query`] or [`Session::execute`] is running,
    /// from another thread. MongoDB: not possible (an error says so).
    pub fn cancel(&self) -> Result<()> {
        runtime().block_on(async {
            match &self.engine {
                Engine::MySql(engine) => engine.cancel().await,
                Engine::Postgres(engine) => engine.cancel().await,
                Engine::Mongo(_) => Err(DbError::Refused("MongoDB queries cannot be cancelled".to_owned())),
            }
        })
    }

    /// The statements that make `changes` to the rows of `table`, found by
    /// its primary key: refused for a table without one, or for keys that
    /// are not exactly its primary key.
    pub fn plan(&self, table: &TableRef, changes: &[Change]) -> Result<Vec<Statement>> {
        let Some(dialect) = self.kind.dialect() else {
            return Err(DbError::Refused("MongoDB documents change with plan_documents".to_owned()));
        };
        let columns = self.columns(table)?;
        let key: Vec<String> = columns
            .iter()
            .filter(|column| column.primary_key)
            .map(|column| column.name.clone())
            .collect();
        let texts = sql::plan_edits(dialect, table, &key, changes).map_err(DbError::Refused)?;
        Ok(texts
            .into_iter()
            .map(|text| Statement {
                text,
                database: table.database.clone(),
                transactional: true,
            })
            .collect())
    }

    /// The commands that make `changes` to the documents of a collection.
    pub fn plan_documents(&self, collection: &TableRef, changes: &[DocumentChange]) -> Result<Vec<Statement>> {
        if self.kind != Kind::Mongo {
            return Err(DbError::Refused("only MongoDB has documents".to_owned()));
        }
        mongo::plan_documents(collection, changes)
    }

    /// The statements of a change of structure or of users, to show before
    /// [`Session::execute`] runs them.
    pub fn plan_admin(&self, action: &Admin) -> Result<Vec<Statement>> {
        let Some(dialect) = self.kind.dialect() else {
            return mongo::plan_admin(action);
        };
        // Changing a table needs its columns as they are, and the name of its
        // primary key.
        let (key, current) = match action {
            Admin::AlterTable { table, .. } => {
                let current = self.columns(table)?;
                let key = runtime().block_on(async {
                    match &self.engine {
                        Engine::Postgres(engine) => engine.primary_key_name(table).await,
                        _ => Ok(current.iter().any(|column| column.primary_key).then(|| "PRIMARY".to_owned())),
                    }
                })?;
                (key, current)
            }
            _ => (None, Vec::new()),
        };
        sql::plan_admin(dialect, action, key.as_deref(), &current).map_err(DbError::Refused)
    }

    /// Runs statements given by the plans (or typed): the transactional ones
    /// together in one transaction, which a failure rolls back; the others
    /// each on their own. Stops at the first failure.
    pub fn execute(&self, statements: &[Statement]) -> Result<Vec<Outcome>> {
        runtime().block_on(async {
            match &self.engine {
                Engine::MySql(engine) => engine.execute(statements).await,
                Engine::Postgres(engine) => engine.execute(statements).await,
                Engine::Mongo(engine) => engine.execute(statements).await,
            }
        })
    }

    /// The users or roles of the server (MongoDB: of every database).
    pub fn users(&self) -> Result<Vec<UserInfo>> {
        runtime().block_on(async {
            match &self.engine {
                Engine::MySql(engine) => engine.users().await,
                Engine::Postgres(engine) => engine.users().await,
                Engine::Mongo(engine) => engine.users().await,
            }
        })
    }

    /// What a user may do, as the server words it (`GRANT SELECT ON …`, a
    /// role per line).
    pub fn privileges(&self, user: &UserRef) -> Result<Vec<String>> {
        runtime().block_on(async {
            match &self.engine {
                Engine::MySql(engine) => engine.privileges(user).await,
                Engine::Postgres(engine) => engine.privileges(user).await,
                Engine::Mongo(engine) => engine.privileges(user).await,
            }
        })
    }

    /// MongoDB: documents of a collection, as pretty Extended JSON, with a
    /// filter, a sort and a projection (documents, as in
    /// [`Browse::filter`]).
    pub fn find(&self, collection: &TableRef, request: &Find) -> Result<Vec<String>> {
        runtime().block_on(async {
            match &self.engine {
                Engine::Mongo(engine) => engine.find(collection, request).await,
                _ => Err(DbError::Refused("only MongoDB has documents".to_owned())),
            }
        })
    }

    /// MongoDB: runs a command document on `database`, and gives the answer
    /// as pretty Extended JSON.
    pub fn run_command(&self, database: &str, command: &str) -> Result<String> {
        runtime().block_on(async {
            match &self.engine {
                Engine::Mongo(engine) => engine.run_command_text(database, command).await,
                _ => Err(DbError::Refused("only MongoDB runs commands".to_owned())),
            }
        })
    }
}

/// [`Session::find`]'s request.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Find {
    pub filter: String,
    pub sort: String,
    pub projection: String,
    /// 0 for [`DEFAULT_LIMIT`].
    pub limit: u64,
    pub skip: u64,
}

/// Measures how long an operation took, for [`Outcome::duration_ms`].
pub(crate) fn elapsed_ms(start: std::time::Instant) -> u64 {
    u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// Bytes shown as `0x…`.
pub(crate) fn hex(bytes: &[u8]) -> String {
    format!("0x{}", data_encoding::HEXLOWER.encode(bytes))
}
