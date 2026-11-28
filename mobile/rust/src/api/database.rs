//! The phone's database client: MySQL/MariaDB, PostgreSQL and MongoDB
//! connections synchronised from the computer, reached directly or through
//! the SSH connection they name (see [`crate::database`]). A session stays
//! open per connection between calls (five minutes unused at most); every
//! call blocks, on flutter_rust_bridge's worker threads.
//!
//! Every change goes in two steps, as on the desktop: a `plan` call turns it
//! into the exact statements, which the screen shows, then [`db_execute`]
//! runs them (in a transaction where the server allows).

// The failure crosses to Dart whole, as one struct the screens read; it is
// built once per failed call, so its size does not matter.
#![allow(clippy::result_large_err)]

use farfile_core::db::{
    self, AlterOp, Browse, Cell, Change, ColumnDef, DocumentChange, Find, ForeignKeyDef,
    GrantTarget, IndexDef, Order, TableRef, UserRef,
};

use crate::database::{self as store, DbFailed};

/// Why a call failed: the kind the screens word, the server's message, and
/// both keys when the tunnel's SSH server shows another key.
#[derive(Clone, Debug, Default)]
pub struct DbFailure {
    /// `unreachable`, `login`, `tls`, `host_key`, `ssh_login`, `tunnel`,
    /// `statement`, `refused`, `cancelled`, `missing`, `not_supported`,
    /// `tunnel_jump`, `tunnel_agent`, `tunnel_no_credentials`,
    /// `tunnel_missing`, `tunnel_not_supported` or `other`.
    pub kind: String,
    pub message: String,
    /// The server's code of a refused statement (`42P01`, `1146`…).
    pub code: String,
    /// Where in the statement, when the server says (1-based).
    pub position: Option<u32>,
    pub expected_key: String,
    pub seen_key: String,
}

impl From<DbFailed> for DbFailure {
    fn from(failed: DbFailed) -> Self {
        Self {
            kind: failed.kind,
            message: failed.message,
            code: failed.code,
            position: failed.position,
            expected_key: failed.expected_key,
            seen_key: failed.seen_key,
        }
    }
}

type Answer<T> = Result<T, DbFailure>;

fn run<T>(
    code: &str,
    data_dir: &str,
    id: &str,
    again: bool,
    work: impl Fn(&db::Session) -> db::Result<T>,
) -> Answer<T> {
    store::run(code, data_dir, id, again, work).map_err(DbFailure::from)
}

/// What the screens need to know of a server, once connected.
#[derive(Clone, Debug)]
pub struct DbServer {
    /// `mysql`, `postgres` or `mongodb`.
    pub kind: String,
    /// What the server says of itself (`8.0.39`, `PostgreSQL 17.2`…).
    pub version: String,
    /// The connection's default database; empty for none.
    pub default_database: String,
    /// PostgreSQL: tables sit in schemas.
    pub has_schemas: bool,
    /// What can be granted: the privileges of the dialect, or MongoDB's
    /// built-in roles.
    pub privileges: Vec<String>,
    /// Reached through an SSH tunnel.
    pub tunnel: bool,
}

fn kind_name(kind: db::Kind) -> String {
    match kind {
        db::Kind::MySql => "mysql",
        db::Kind::Postgres => "postgres",
        db::Kind::Mongo => "mongodb",
    }
    .to_owned()
}

/// Connects (or takes the session already open) and says what the server
/// is.
pub fn db_open(code: String, data_dir: String, id: String) -> Answer<DbServer> {
    let session = store::session(&code, &data_dir, &id).map_err(DbFailure::from)?;
    let items = crate::remote::items(&code, &data_dir)
        .map_err(|failed| DbFailure::from(DbFailed::from(failed)))?;
    let default_database = items
        .get(&format!("{}{id}", farfile_core::items::PROFILE))
        .and_then(|profile| profile.get("initial_path"))
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_owned();
    let kind = session.kind();
    let privileges = match kind.dialect() {
        Some(dialect) => db::dialect::privileges(dialect),
        None => db::dialect::MONGO_ROLES,
    }
    .iter()
    .map(|privilege| (*privilege).to_owned())
    .collect();
    Ok(DbServer {
        kind: kind_name(kind),
        version: session.version().to_owned(),
        default_database,
        has_schemas: kind == db::Kind::Postgres,
        privileges,
        tunnel: store::tunnel_of(&items, &id).is_some(),
    })
}

/// Closes the session of `id` (or all of them): the screens are gone.
pub fn db_close(id: Option<String>) {
    store::close(id.as_deref());
}

/// Trusts the key the tunnel's SSH server now shows, after the user saw
/// both.
pub fn db_trust_host_key(
    code: String,
    data_dir: String,
    id: String,
    fingerprint: String,
) -> Answer<()> {
    store::trust(&code, &data_dir, &id, &fingerprint).map_err(DbFailure::from)
}

pub struct DbDatabase {
    pub name: String,
    /// In bytes, when the server tells.
    pub size: Option<u64>,
}

pub fn db_databases(code: String, data_dir: String, id: String) -> Answer<Vec<DbDatabase>> {
    let list = run(&code, &data_dir, &id, true, |session| session.databases())?;
    Ok(list
        .into_iter()
        .map(|database| DbDatabase {
            name: database.name,
            size: database.size,
        })
        .collect())
}

/// PostgreSQL: the schemas of a database.
pub fn db_schemas(
    code: String,
    data_dir: String,
    id: String,
    database: String,
) -> Answer<Vec<String>> {
    run(&code, &data_dir, &id, true, |session| {
        session.schemas(&database)
    })
}

/// A table, view or collection, as the other calls take it.
#[derive(Clone, Debug, Default)]
pub struct DbTableRef {
    pub database: String,
    /// PostgreSQL only.
    pub schema: Option<String>,
    pub name: String,
}

impl DbTableRef {
    fn engine(&self) -> TableRef {
        TableRef {
            database: self.database.clone(),
            schema: self.schema.clone().filter(|schema| !schema.is_empty()),
            name: self.name.clone(),
        }
    }
}

pub struct DbTable {
    pub name: String,
    /// `table`, `view`, `materialized_view`, `collection` or `other`.
    pub kind: String,
    /// An estimate.
    pub rows: Option<i64>,
    /// In bytes.
    pub size: Option<u64>,
    pub comment: String,
}

pub fn db_tables(
    code: String,
    data_dir: String,
    id: String,
    database: String,
    schema: Option<String>,
) -> Answer<Vec<DbTable>> {
    let list = run(&code, &data_dir, &id, true, |session| {
        session.tables(
            &database,
            schema.as_deref().filter(|schema| !schema.is_empty()),
        )
    })?;
    Ok(list
        .into_iter()
        .map(|table| DbTable {
            name: table.name,
            kind: match table.kind {
                db::TableKind::Table => "table",
                db::TableKind::View => "view",
                db::TableKind::MaterializedView => "materialized_view",
                db::TableKind::Collection => "collection",
                db::TableKind::Other(_) => "other",
            }
            .to_owned(),
            rows: table.rows,
            size: table.size,
            comment: table.comment,
        })
        .collect())
}

pub struct DbColumn {
    pub name: String,
    pub data_type: String,
    pub nullable: bool,
    pub default_value: Option<String>,
    pub primary_key: bool,
    pub auto_increment: bool,
    pub extra: String,
    pub comment: String,
}

pub fn db_columns(
    code: String,
    data_dir: String,
    id: String,
    table: DbTableRef,
) -> Answer<Vec<DbColumn>> {
    let list = run(&code, &data_dir, &id, true, |session| {
        session.columns(&table.engine())
    })?;
    Ok(list
        .into_iter()
        .map(|column| DbColumn {
            name: column.name,
            data_type: column.data_type,
            nullable: column.nullable,
            default_value: column.default,
            primary_key: column.primary_key,
            auto_increment: column.auto_increment,
            extra: column.extra,
            comment: column.comment,
        })
        .collect())
}

pub struct DbIndex {
    pub name: String,
    pub columns: Vec<String>,
    pub unique: bool,
    pub primary: bool,
    pub definition: String,
}

pub fn db_indexes(
    code: String,
    data_dir: String,
    id: String,
    table: DbTableRef,
) -> Answer<Vec<DbIndex>> {
    let list = run(&code, &data_dir, &id, true, |session| {
        session.indexes(&table.engine())
    })?;
    Ok(list
        .into_iter()
        .map(|index| DbIndex {
            name: index.name,
            columns: index.columns,
            unique: index.unique,
            primary: index.primary,
            definition: index.definition,
        })
        .collect())
}

pub struct DbForeignKey {
    pub name: String,
    pub columns: Vec<String>,
    pub references: DbTableRef,
    pub referenced_columns: Vec<String>,
    pub on_update: String,
    pub on_delete: String,
}

pub fn db_foreign_keys(
    code: String,
    data_dir: String,
    id: String,
    table: DbTableRef,
) -> Answer<Vec<DbForeignKey>> {
    let list = run(&code, &data_dir, &id, true, |session| {
        session.foreign_keys(&table.engine())
    })?;
    Ok(list
        .into_iter()
        .map(|key| DbForeignKey {
            name: key.name,
            columns: key.columns,
            references: DbTableRef {
                database: key.references.database,
                schema: key.references.schema,
                name: key.references.name,
            },
            referenced_columns: key.referenced_columns,
            on_update: key.on_update,
            on_delete: key.on_delete,
        })
        .collect())
}

/// The table's `CREATE` statement (MongoDB: its options and indexes).
pub fn db_definition(
    code: String,
    data_dir: String,
    id: String,
    table: DbTableRef,
) -> Answer<String> {
    run(&code, &data_dir, &id, true, |session| {
        session.definition(&table.engine())
    })
}

#[derive(Clone, Debug)]
pub struct DbGridColumn {
    pub name: String,
    pub data_type: String,
    pub primary_key: bool,
}

/// Rows, every value as text (binary as `0x…`); None is NULL.
#[derive(Clone, Debug)]
pub struct DbGrid {
    pub columns: Vec<DbGridColumn>,
    pub rows: Vec<Vec<Option<String>>>,
    pub total_estimate: Option<i64>,
    /// More rows than were kept.
    pub truncated: bool,
}

fn grid(grid: db::Grid) -> DbGrid {
    DbGrid {
        columns: grid
            .columns
            .into_iter()
            .map(|column| DbGridColumn {
                name: column.name,
                data_type: column.data_type,
                primary_key: column.primary_key,
            })
            .collect(),
        rows: grid.rows,
        total_estimate: grid.total_estimate,
        truncated: grid.truncated,
    }
}

fn engine_grid(grid: &DbGrid) -> db::Grid {
    db::Grid {
        columns: grid
            .columns
            .iter()
            .map(|column| db::GridColumn {
                name: column.name.clone(),
                data_type: column.data_type.clone(),
                primary_key: column.primary_key,
            })
            .collect(),
        rows: grid.rows.clone(),
        total_estimate: grid.total_estimate,
        truncated: grid.truncated,
    }
}

/// A page of a table: `filter` is a WHERE condition (MongoDB: a filter
/// document), ordered by `order_by` when given, else by the primary key.
#[allow(clippy::too_many_arguments)]
pub fn db_browse(
    code: String,
    data_dir: String,
    id: String,
    table: DbTableRef,
    filter: String,
    order_by: Option<String>,
    descending: bool,
    limit: u64,
    offset: u64,
) -> Answer<DbGrid> {
    let request = Browse {
        filter,
        order: order_by
            .filter(|column| !column.is_empty())
            .map(|column| Order { column, descending })
            .into_iter()
            .collect(),
        limit,
        offset,
    };
    Ok(grid(run(&code, &data_dir, &id, true, |session| {
        session.browse(&table.engine(), &request)
    })?))
}

/// MongoDB: documents of a collection, each as relaxed Extended JSON.
#[allow(clippy::too_many_arguments)]
pub fn db_find(
    code: String,
    data_dir: String,
    id: String,
    table: DbTableRef,
    filter: String,
    sort: String,
    limit: u64,
    skip: u64,
) -> Answer<Vec<String>> {
    let request = Find {
        filter,
        sort,
        projection: String::new(),
        limit,
        skip,
    };
    run(&code, &data_dir, &id, true, |session| {
        session.find(&table.engine(), &request)
    })
}

/// What a statement did.
#[derive(Clone, Debug)]
pub struct DbOutcome {
    pub statement: String,
    pub grid: Option<DbGrid>,
    /// MongoDB: the documents it returned, as Extended JSON.
    pub documents: Vec<String>,
    pub affected: Option<u64>,
    pub message: String,
    pub duration_ms: u64,
}

fn outcome(outcome: db::Outcome) -> DbOutcome {
    DbOutcome {
        statement: outcome.statement,
        grid: outcome.grid.map(grid),
        documents: outcome.documents,
        affected: outcome.affected,
        message: outcome.message,
        duration_ms: outcome.duration_ms,
    }
}

/// Runs what was typed in the console (several statements, or MongoDB's
/// commands) in `database`; grids keep `limit` rows at most.
pub fn db_query(
    code: String,
    data_dir: String,
    id: String,
    database: String,
    text: String,
    limit: u64,
) -> Answer<Vec<DbOutcome>> {
    let limit = usize::try_from(limit).unwrap_or(db::DEFAULT_LIMIT);
    let outcomes = run(&code, &data_dir, &id, false, |session| {
        session.query(&database, &text, limit)
    })?;
    Ok(outcomes.into_iter().map(outcome).collect())
}

/// Stops the statement running on `id`'s session (PostgreSQL and MySQL).
pub fn db_cancel(id: String) -> Answer<()> {
    store::cancel(&id).map_err(DbFailure::from)
}

/// A value to write: `null`, `default`, or `text` with its text.
#[derive(Clone, Debug, Default)]
pub struct DbCell {
    pub column: String,
    /// `null`, `default` or `text`.
    pub kind: String,
    pub text: String,
}

fn cells(cells: &[DbCell]) -> Vec<(String, Cell)> {
    cells
        .iter()
        .map(|cell| {
            let value = match cell.kind.as_str() {
                "null" => Cell::Null,
                "default" => Cell::Default,
                _ => Cell::Text(cell.text.clone()),
            };
            (cell.column.clone(), value)
        })
        .collect()
}

/// A change to a row, found by its primary key as it was.
#[derive(Clone, Debug, Default)]
pub struct DbRowChange {
    /// `update`, `insert` or `delete`.
    pub kind: String,
    pub key: Vec<DbCell>,
    pub values: Vec<DbCell>,
}

/// The statements that make these changes; refused for a table without a
/// primary key (the reason is in the failure).
pub fn db_plan(
    code: String,
    data_dir: String,
    id: String,
    table: DbTableRef,
    changes: Vec<DbRowChange>,
) -> Answer<Vec<DbStatement>> {
    let changes: Vec<Change> = changes
        .iter()
        .map(|change| match change.kind.as_str() {
            "insert" => Change::Insert {
                values: cells(&change.values),
            },
            "delete" => Change::Delete {
                key: cells(&change.key),
            },
            _ => Change::Update {
                key: cells(&change.key),
                set: cells(&change.values),
            },
        })
        .collect();
    let planned = run(&code, &data_dir, &id, true, |session| {
        session.plan(&table.engine(), &changes)
    })?;
    Ok(planned.into_iter().map(statement).collect())
}

/// A change to a MongoDB document.
#[derive(Clone, Debug, Default)]
pub struct DbDocumentChange {
    /// `insert`, `replace` or `delete`.
    pub kind: String,
    /// The `_id` as Extended JSON (`{"$oid": "…"}`, `42`…), for `replace` and
    /// `delete`.
    pub id: String,
    pub document: String,
}

pub fn db_plan_documents(
    code: String,
    data_dir: String,
    id: String,
    table: DbTableRef,
    changes: Vec<DbDocumentChange>,
) -> Answer<Vec<DbStatement>> {
    let changes: Vec<DocumentChange> = changes
        .iter()
        .map(|change| match change.kind.as_str() {
            "insert" => DocumentChange::Insert {
                document: change.document.clone(),
            },
            "delete" => DocumentChange::Delete {
                id: change.id.clone(),
            },
            _ => DocumentChange::Replace {
                id: change.id.clone(),
                document: change.document.clone(),
            },
        })
        .collect();
    let planned = run(&code, &data_dir, &id, true, |session| {
        session.plan_documents(&table.engine(), &changes)
    })?;
    Ok(planned.into_iter().map(statement).collect())
}

/// The `_id` of a document as [`db_find`] gives them (the shell's Extended
/// JSON: `ObjectId("…")`, `ISODate(…)`, which Dart cannot read), written the
/// same way for a replace or a delete; empty when it has none or does not
/// read.
#[flutter_rust_bridge::frb(sync)]
pub fn db_document_id(document: String) -> String {
    db::mongo_json::parse(&document)
        .ok()
        .and_then(|document| {
            document
                .get("_id")
                .map(|id| db::mongo_json::render(id, false))
        })
        .unwrap_or_default()
}

/// A statement, as shown before it runs.
#[derive(Clone, Debug, Default)]
pub struct DbStatement {
    pub text: String,
    pub database: String,
    pub transactional: bool,
}

fn statement(statement: db::Statement) -> DbStatement {
    DbStatement {
        text: statement.text,
        database: statement.database,
        transactional: statement.transactional,
    }
}

/// Runs statements planned before (and shown): together in a transaction
/// where they can be, undone on a failure.
pub fn db_execute(
    code: String,
    data_dir: String,
    id: String,
    statements: Vec<DbStatement>,
) -> Answer<Vec<DbOutcome>> {
    let statements: Vec<db::Statement> = statements
        .into_iter()
        .map(|statement| db::Statement {
            text: statement.text,
            database: statement.database,
            transactional: statement.transactional,
        })
        .collect();
    let outcomes = run(&code, &data_dir, &id, false, |session| {
        session.execute(&statements)
    })?;
    Ok(outcomes.into_iter().map(outcome).collect())
}

/// A column of a table to create, or as it becomes.
#[derive(Clone, Debug, Default)]
pub struct DbColumnDef {
    pub name: String,
    pub data_type: String,
    pub nullable: bool,
    pub default_value: Option<String>,
    pub auto_increment: bool,
    pub comment: Option<String>,
}

impl DbColumnDef {
    fn engine(&self) -> ColumnDef {
        ColumnDef {
            name: self.name.trim().to_owned(),
            data_type: self.data_type.trim().to_owned(),
            nullable: self.nullable,
            default: self
                .default_value
                .clone()
                .filter(|default| !default.trim().is_empty()),
            auto_increment: self.auto_increment,
            comment: self
                .comment
                .clone()
                .filter(|comment| !comment.trim().is_empty()),
        }
    }
}

/// One change of a table's structure.
#[derive(Clone, Debug, Default)]
pub struct DbAlterOp {
    /// `add_column`, `modify_column`, `rename_column`, `drop_column`,
    /// `set_primary_key` or `drop_primary_key`.
    pub kind: String,
    /// The column it is about (`modify_column`, `rename_column`,
    /// `drop_column`).
    pub name: String,
    /// The column as it becomes (`add_column`, `modify_column`).
    pub column: Option<DbColumnDef>,
    /// `rename_column`: the new name.
    pub to: String,
    /// `set_primary_key`.
    pub columns: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct DbIndexDef {
    pub name: String,
    /// MongoDB: `-field` for descending.
    pub columns: Vec<String>,
    pub unique: bool,
}

#[derive(Clone, Debug, Default)]
pub struct DbForeignKeyDef {
    pub name: String,
    pub columns: Vec<String>,
    pub references: DbTableRef,
    pub referenced_columns: Vec<String>,
    pub on_delete: String,
    pub on_update: String,
}

/// A user or role: its host on MySQL, its authentication database on
/// MongoDB; on PostgreSQL, for [`db_privileges`], the database looked at.
#[derive(Clone, Debug, Default)]
pub struct DbUserRef {
    pub name: String,
    pub host: String,
    pub database: String,
}

impl DbUserRef {
    fn engine(&self) -> UserRef {
        UserRef {
            name: self.name.trim().to_owned(),
            host: self.host.trim().to_owned(),
            database: self.database.trim().to_owned(),
        }
    }
}

/// What privileges apply to.
#[derive(Clone, Debug, Default)]
pub struct DbGrantTarget {
    /// `global`, `database`, `schema` or `table`.
    pub kind: String,
    pub database: String,
    pub schema: String,
    pub table: String,
}

impl DbGrantTarget {
    fn engine(&self) -> GrantTarget {
        match self.kind.as_str() {
            "database" => GrantTarget::Database(self.database.clone()),
            "schema" => GrantTarget::Schema {
                database: self.database.clone(),
                schema: self.schema.clone(),
            },
            "table" => GrantTarget::Table(TableRef {
                database: self.database.clone(),
                schema: Some(self.schema.clone()).filter(|schema| !schema.is_empty()),
                name: self.table.clone(),
            }),
            _ => GrantTarget::Global,
        }
    }
}

/// A change of structure or of users, flattened for the bridge: `action`
/// says which, and only its fields are read.
#[derive(Clone, Debug, Default)]
pub struct DbAdmin {
    /// `create_database`, `drop_database`, `create_table`, `alter_table`,
    /// `drop_table`, `rename_table`, `truncate_table`, `create_index`,
    /// `drop_index`, `add_foreign_key`, `drop_foreign_key`, `create_user`,
    /// `drop_user`, `set_password`, `grant` or `revoke`.
    pub action: String,
    /// The database (`create_database`, `drop_database`), the index or
    /// foreign key (`drop_index`, `drop_foreign_key`).
    pub name: String,
    pub table: Option<DbTableRef>,
    /// `rename_table`: the new name.
    pub to: String,
    /// `create_table`.
    pub columns: Vec<DbColumnDef>,
    pub primary_key: Vec<String>,
    /// `alter_table`.
    pub operations: Vec<DbAlterOp>,
    pub index: Option<DbIndexDef>,
    pub foreign_key: Option<DbForeignKeyDef>,
    pub user: Option<DbUserRef>,
    /// `create_user`, `set_password`.
    pub password: String,
    /// `grant`, `revoke`: privileges by name (MongoDB: roles).
    pub privileges: Vec<String>,
    pub on: Option<DbGrantTarget>,
}

fn admin(request: &DbAdmin) -> Result<db::Admin, DbFailure> {
    let refused = |what: &str| DbFailure {
        kind: "refused".to_owned(),
        message: format!("{what} missing"),
        ..DbFailure::default()
    };
    let table = || {
        request
            .table
            .as_ref()
            .map(DbTableRef::engine)
            .ok_or_else(|| refused("table"))
    };
    let user = || {
        request
            .user
            .as_ref()
            .map(DbUserRef::engine)
            .ok_or_else(|| refused("user"))
    };
    Ok(match request.action.as_str() {
        "create_database" => db::Admin::CreateDatabase {
            name: request.name.trim().to_owned(),
        },
        "drop_database" => db::Admin::DropDatabase {
            name: request.name.trim().to_owned(),
        },
        "create_table" => db::Admin::CreateTable {
            table: table()?,
            columns: request.columns.iter().map(DbColumnDef::engine).collect(),
            primary_key: request.primary_key.clone(),
        },
        "alter_table" => db::Admin::AlterTable {
            table: table()?,
            operations: request
                .operations
                .iter()
                .map(|operation| {
                    let column = || {
                        operation
                            .column
                            .as_ref()
                            .map(DbColumnDef::engine)
                            .ok_or_else(|| refused("column"))
                    };
                    Ok(match operation.kind.as_str() {
                        "add_column" => AlterOp::AddColumn(column()?),
                        "modify_column" => AlterOp::ModifyColumn {
                            name: operation.name.clone(),
                            column: column()?,
                        },
                        "rename_column" => AlterOp::RenameColumn {
                            from: operation.name.clone(),
                            to: operation.to.trim().to_owned(),
                        },
                        "drop_column" => AlterOp::DropColumn(operation.name.clone()),
                        "set_primary_key" => AlterOp::SetPrimaryKey(operation.columns.clone()),
                        "drop_primary_key" => AlterOp::DropPrimaryKey,
                        other => return Err(refused(&format!("operation {other}"))),
                    })
                })
                .collect::<Result<_, _>>()?,
        },
        "drop_table" => db::Admin::DropTable { table: table()? },
        "rename_table" => db::Admin::RenameTable {
            table: table()?,
            to: request.to.trim().to_owned(),
        },
        "truncate_table" => db::Admin::TruncateTable { table: table()? },
        "create_index" => {
            let index = request.index.as_ref().ok_or_else(|| refused("index"))?;
            db::Admin::CreateIndex {
                table: table()?,
                index: IndexDef {
                    name: index.name.trim().to_owned(),
                    columns: index.columns.clone(),
                    unique: index.unique,
                },
            }
        }
        "drop_index" => db::Admin::DropIndex {
            table: table()?,
            name: request.name.clone(),
        },
        "add_foreign_key" => {
            let key = request
                .foreign_key
                .as_ref()
                .ok_or_else(|| refused("foreign key"))?;
            db::Admin::AddForeignKey {
                table: table()?,
                key: ForeignKeyDef {
                    name: key.name.trim().to_owned(),
                    columns: key.columns.clone(),
                    references: key.references.engine(),
                    referenced_columns: key.referenced_columns.clone(),
                    on_delete: key.on_delete.clone(),
                    on_update: key.on_update.clone(),
                },
            }
        }
        "drop_foreign_key" => db::Admin::DropForeignKey {
            table: table()?,
            name: request.name.clone(),
        },
        "create_user" => db::Admin::CreateUser {
            user: user()?,
            password: request.password.clone(),
        },
        "drop_user" => db::Admin::DropUser { user: user()? },
        "set_password" => db::Admin::SetPassword {
            user: user()?,
            password: request.password.clone(),
        },
        action @ ("grant" | "revoke") => {
            let on = request
                .on
                .as_ref()
                .map(DbGrantTarget::engine)
                .unwrap_or(GrantTarget::Global);
            let (user, privileges) = (user()?, request.privileges.clone());
            if action == "grant" {
                db::Admin::Grant {
                    user,
                    privileges,
                    on,
                }
            } else {
                db::Admin::Revoke {
                    user,
                    privileges,
                    on,
                }
            }
        }
        other => return Err(refused(&format!("action {other}"))),
    })
}

/// The statements of a change of structure or of users.
pub fn db_plan_admin(
    code: String,
    data_dir: String,
    id: String,
    request: DbAdmin,
) -> Answer<Vec<DbStatement>> {
    let action = admin(&request)?;
    let planned = run(&code, &data_dir, &id, true, |session| {
        session.plan_admin(&action)
    })?;
    Ok(planned.into_iter().map(statement).collect())
}

pub struct DbUser {
    pub name: String,
    pub host: String,
    pub database: String,
    /// PostgreSQL: the roles it belongs to; MongoDB: `role@database`.
    pub roles: Vec<String>,
    pub can_login: bool,
    pub superuser: bool,
}

pub fn db_users(code: String, data_dir: String, id: String) -> Answer<Vec<DbUser>> {
    let list = run(&code, &data_dir, &id, true, |session| session.users())?;
    Ok(list
        .into_iter()
        .map(|user| DbUser {
            name: user.user.name,
            host: user.user.host,
            database: user.user.database,
            roles: user.roles,
            can_login: user.can_login,
            superuser: user.superuser,
        })
        .collect())
}

/// What a user may do, one line each, as the server words it.
pub fn db_privileges(
    code: String,
    data_dir: String,
    id: String,
    user: DbUserRef,
) -> Answer<Vec<String>> {
    let user = user.engine();
    run(&code, &data_dir, &id, true, |session| {
        session.privileges(&user)
    })
}

/// MongoDB: runs a command document in `database`, its answer as JSON.
pub fn db_run_command(
    code: String,
    data_dir: String,
    id: String,
    database: String,
    command: String,
) -> Answer<String> {
    run(&code, &data_dir, &id, false, |session| {
        session.run_command(&database, &command)
    })
}

/// Writes rows to `path` as `csv` or `json`, to share them.
pub fn db_export(grid: DbGrid, format: String, path: String) -> Answer<()> {
    let grid = engine_grid(&grid);
    let text = match format.as_str() {
        "json" => db::export::json(&grid),
        _ => db::export::csv(&grid),
    };
    std::fs::write(&path, text).map_err(|error| DbFailure {
        kind: "other".to_owned(),
        message: format!("{path}: {error}"),
        ..DbFailure::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_admin_requests_become_the_engines() {
        let table = DbTableRef {
            database: "shop".to_owned(),
            schema: Some(String::new()),
            name: "orders".to_owned(),
        };
        let request = DbAdmin {
            action: "alter_table".to_owned(),
            table: Some(table.clone()),
            operations: vec![
                DbAlterOp {
                    kind: "add_column".to_owned(),
                    column: Some(DbColumnDef {
                        name: " note ".to_owned(),
                        data_type: "text".to_owned(),
                        nullable: true,
                        default_value: Some(" ".to_owned()),
                        ..DbColumnDef::default()
                    }),
                    ..DbAlterOp::default()
                },
                DbAlterOp {
                    kind: "rename_column".to_owned(),
                    name: "qty".to_owned(),
                    to: "quantity".to_owned(),
                    ..DbAlterOp::default()
                },
            ],
            ..DbAdmin::default()
        };
        let db::Admin::AlterTable { table, operations } = admin(&request).unwrap() else {
            panic!("an alter table");
        };
        assert_eq!(table.schema, None, "an empty schema is none");
        assert_eq!(
            operations[0],
            AlterOp::AddColumn(ColumnDef {
                name: "note".to_owned(),
                data_type: "text".to_owned(),
                nullable: true,
                default: None,
                ..ColumnDef::default()
            })
        );
        assert_eq!(
            operations[1],
            AlterOp::RenameColumn {
                from: "qty".to_owned(),
                to: "quantity".to_owned()
            }
        );
        let grant = DbAdmin {
            action: "grant".to_owned(),
            user: Some(DbUserRef {
                name: "app".to_owned(),
                host: "%".to_owned(),
                ..DbUserRef::default()
            }),
            privileges: vec!["SELECT".to_owned()],
            on: Some(DbGrantTarget {
                kind: "database".to_owned(),
                database: "shop".to_owned(),
                ..DbGrantTarget::default()
            }),
            ..DbAdmin::default()
        };
        assert!(matches!(
            admin(&grant).unwrap(),
            db::Admin::Grant { on: GrantTarget::Database(ref name), .. } if name == "shop"
        ));
        assert_eq!(
            admin(&DbAdmin {
                action: "drop_table".to_owned(),
                ..DbAdmin::default()
            })
            .unwrap_err()
            .kind,
            "refused"
        );
        assert_eq!(
            admin(&DbAdmin {
                action: "nope".to_owned(),
                ..DbAdmin::default()
            })
            .unwrap_err()
            .kind,
            "refused"
        );
    }

    #[test]
    fn cells_say_null_default_or_text() {
        let list = cells(&[
            DbCell {
                column: "a".to_owned(),
                kind: "null".to_owned(),
                text: String::new(),
            },
            DbCell {
                column: "b".to_owned(),
                kind: "default".to_owned(),
                text: String::new(),
            },
            DbCell {
                column: "c".to_owned(),
                kind: "text".to_owned(),
                text: String::new(),
            },
        ]);
        assert_eq!(list[0].1, Cell::Null);
        assert_eq!(list[1].1, Cell::Default);
        assert_eq!(
            list[2].1,
            Cell::Text(String::new()),
            "an empty string is not NULL"
        );
    }

    #[test]
    fn a_documents_id_reads_as_the_shell_writes_it() {
        let shown = "{\n  \"_id\": ObjectId(\"6b0b2180cbc4ec03b9a1f1ee\"),\n  \"at\": ISODate(\"2026-11-28T18:46:24.932Z\")\n}";
        assert_eq!(
            db_document_id(shown.to_owned()),
            "ObjectId(\"6b0b2180cbc4ec03b9a1f1ee\")"
        );
        assert_eq!(
            db_document_id(r#"{"_id": 42, "name": "Ada"}"#.to_owned()),
            "42"
        );
        assert_eq!(db_document_id(r#"{"name": "Ada"}"#.to_owned()), "");
        assert_eq!(db_document_id("not a document".to_owned()), "");
    }

    /// The phone's calls against real servers, from synchronised items,
    /// directly and through the SSH connection they name. The containers of
    /// `core/src/db/live_tests.rs`, with the same variables:
    /// `S3V_TEST_DB="mysql=root:rootpw@127.0.0.1:19601/ffphone-db-mysql:3306,…"`
    /// (`mysql`, `mariadb`, `postgres`, `mongo`) and
    /// `S3V_TEST_DB_SSH="dev:devpass123@127.0.0.1:19605"`.
    #[test]
    #[ignore]
    fn live_phone_database_calls() {
        use farfile_core::crypto::SyncKey;
        use farfile_core::pairing::Pairing;
        use farfile_core::store::StoreSpec;
        use serde_json::json;

        let spec = std::env::var("S3V_TEST_DB").expect("S3V_TEST_DB");
        let ssh = std::env::var("S3V_TEST_DB_SSH").expect("S3V_TEST_DB_SSH");
        let (ssh_credentials, ssh_address) = ssh.rsplit_once('@').unwrap();
        let (ssh_user, ssh_password) = ssh_credentials.split_once(':').unwrap();
        let (ssh_host, ssh_port) = ssh_address.rsplit_once(':').unwrap();

        let mut items = farfile_core::doc::Items::new();
        items.insert(
            "profile/ssh".to_owned(),
            json!({"id": "ssh", "protocol": "sftp", "endpoint": ssh_host,
                "port": ssh_port.parse::<u16>().unwrap(), "access_key": ssh_user}),
        );
        items.insert("secret/ssh".to_owned(), json!(ssh_password));
        let mut ids = Vec::new();
        for entry in spec.split(',') {
            let (name, rest) = entry.trim().split_once('=').unwrap();
            let (credentials, rest) = rest.rsplit_once('@').unwrap();
            let (user, password) = credentials.split_once(':').unwrap();
            let (here, there) = rest.split_once('/').unwrap();
            let (host, port) = here.rsplit_once(':').unwrap();
            let (far_host, far_port) = there.rsplit_once(':').unwrap();
            let protocol = match name {
                "mysql" | "mariadb" => "mysql",
                "postgres" => "postgres",
                _ => "mongodb",
            };
            for (id, endpoint, port, jump) in [
                (name.to_owned(), host, port, ""),
                (format!("{name}-tunnel"), far_host, far_port, "ssh"),
            ] {
                items.insert(
                    format!("profile/{id}"),
                    json!({"id": id, "protocol": protocol, "endpoint": endpoint,
                        "port": port.parse::<u16>().unwrap(), "access_key": user,
                        "db_tls": "off", "jump": jump}),
                );
                items.insert(format!("secret/{id}"), json!(password));
                ids.push((id, protocol.to_owned()));
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let data_dir = dir.path().to_str().unwrap().to_owned();
        let key = SyncKey::generate().unwrap();
        crate::local::Local::new(&data_dir, key.clone())
            .save_items(&items)
            .unwrap();
        let store = StoreSpec::S3 {
            endpoint: "http://127.0.0.1:1".to_owned(),
            region: String::new(),
            bucket: "unused".to_owned(),
            prefix: String::new(),
            access_key: String::new(),
            secret_key: String::new(),
            path_style: true,
        };
        let code = Pairing::new("TEST".to_owned(), store, &key, None).encode();
        let call = |id: &str| (code.clone(), data_dir.clone(), id.to_owned());

        for (id, protocol) in &ids {
            let started = std::time::Instant::now();
            let (c, d, i) = call(id);
            let server = db_open(c.clone(), d.clone(), i.clone())
                .unwrap_or_else(|failure| panic!("{id}: {failure:?}"));
            assert_eq!(&server.kind, protocol, "{id}");
            assert!(
                !server.version.is_empty() && !server.privileges.is_empty(),
                "{id}"
            );
            assert_eq!(server.tunnel, id.ends_with("-tunnel"), "{id}");
            let name = format!("ffphone_{}", &farfile_core::doc::new_device_id()[..6]);
            let plan_run = |request: DbAdmin| {
                let plan = db_plan_admin(c.clone(), d.clone(), i.clone(), request.clone())
                    .unwrap_or_else(|failure| panic!("{id} {}: {failure:?}", request.action));
                db_execute(c.clone(), d.clone(), i.clone(), plan)
                    .unwrap_or_else(|failure| panic!("{id} {}: {failure:?}", request.action))
            };
            let column = |name: &str, data_type: &str, nullable: bool| DbColumnDef {
                name: name.to_owned(),
                data_type: data_type.to_owned(),
                nullable,
                ..DbColumnDef::default()
            };
            let (database, schema) = match protocol.as_str() {
                "postgres" => ("postgres".to_owned(), Some("public".to_owned())),
                _ => (name.clone(), None),
            };
            // MongoDB's database comes with its first collection.
            if protocol == "mysql" {
                plan_run(DbAdmin {
                    action: "create_database".to_owned(),
                    name: name.clone(),
                    ..DbAdmin::default()
                });
            }
            let table = DbTableRef {
                database: database.clone(),
                schema: schema.clone(),
                name: if protocol == "postgres" {
                    name.clone()
                } else {
                    "people".to_owned()
                },
            };
            plan_run(DbAdmin {
                action: "create_table".to_owned(),
                table: Some(table.clone()),
                columns: vec![
                    column("id", "integer", false),
                    column("name", "varchar(100)", true),
                ],
                primary_key: vec!["id".to_owned()],
                ..DbAdmin::default()
            });
            let listed = db_tables(
                c.clone(),
                d.clone(),
                i.clone(),
                database.clone(),
                schema.clone(),
            )
            .unwrap();
            assert!(
                listed.iter().any(|listed| listed.name == table.name),
                "{id}: {}",
                table.name
            );

            if protocol == "mongodb" {
                let plan = db_plan_documents(
                    c.clone(),
                    d.clone(),
                    i.clone(),
                    table.clone(),
                    vec![
                        DbDocumentChange {
                            kind: "insert".to_owned(),
                            document: r#"{"_id": 1, "name": "Ada"}"#.to_owned(),
                            ..DbDocumentChange::default()
                        },
                        DbDocumentChange {
                            kind: "insert".to_owned(),
                            document: r#"{"_id": 2, "name": "Linus"}"#.to_owned(),
                            ..DbDocumentChange::default()
                        },
                    ],
                )
                .unwrap();
                db_execute(c.clone(), d.clone(), i.clone(), plan).unwrap();
                let replace = db_plan_documents(
                    c.clone(),
                    d.clone(),
                    i.clone(),
                    table.clone(),
                    vec![DbDocumentChange {
                        kind: "replace".to_owned(),
                        id: "1".to_owned(),
                        document: r#"{"_id": 1, "name": "Ada L."}"#.to_owned(),
                    }],
                )
                .unwrap();
                db_execute(c.clone(), d.clone(), i.clone(), replace).unwrap();
                let found = db_find(
                    c.clone(),
                    d.clone(),
                    i.clone(),
                    table.clone(),
                    r#"{"_id": 1}"#.to_owned(),
                    String::new(),
                    10,
                    0,
                )
                .unwrap();
                assert!(
                    found.len() == 1 && found[0].contains("Ada L."),
                    "{id}: {found:?}"
                );
                let outcomes = db_query(
                    c.clone(),
                    d.clone(),
                    i.clone(),
                    database.clone(),
                    "db.people.find({})".to_owned(),
                    100,
                )
                .unwrap();
                assert_eq!(outcomes[0].documents.len(), 2, "{id}");
            } else {
                let cell = |column: &str, text: &str| DbCell {
                    column: column.to_owned(),
                    kind: "text".to_owned(),
                    text: text.to_owned(),
                };
                let plan = db_plan(
                    c.clone(),
                    d.clone(),
                    i.clone(),
                    table.clone(),
                    vec![
                        DbRowChange {
                            kind: "insert".to_owned(),
                            values: vec![cell("id", "1"), cell("name", "O'Brien")],
                            ..DbRowChange::default()
                        },
                        DbRowChange {
                            kind: "insert".to_owned(),
                            values: vec![
                                cell("id", "2"),
                                DbCell {
                                    column: "name".to_owned(),
                                    kind: "null".to_owned(),
                                    text: String::new(),
                                },
                            ],
                            ..DbRowChange::default()
                        },
                    ],
                )
                .unwrap();
                db_execute(c.clone(), d.clone(), i.clone(), plan).unwrap();
                let update = db_plan(
                    c.clone(),
                    d.clone(),
                    i.clone(),
                    table.clone(),
                    vec![DbRowChange {
                        kind: "update".to_owned(),
                        key: vec![cell("id", "1")],
                        values: vec![cell("name", "Ada")],
                    }],
                )
                .unwrap();
                assert!(update[0].text.contains("UPDATE"), "{id}: {update:?}");
                db_execute(c.clone(), d.clone(), i.clone(), update).unwrap();
                let rows = db_browse(
                    c.clone(),
                    d.clone(),
                    i.clone(),
                    table.clone(),
                    String::new(),
                    Some("id".to_owned()),
                    false,
                    50,
                    0,
                )
                .unwrap();
                assert_eq!(rows.rows.len(), 2, "{id}");
                assert_eq!(rows.rows[0][1].as_deref(), Some("Ada"), "{id}");
                assert_eq!(rows.rows[1][1], None, "{id}: NULL stays NULL");
                plan_run(DbAdmin {
                    action: "alter_table".to_owned(),
                    table: Some(table.clone()),
                    operations: vec![DbAlterOp {
                        kind: "add_column".to_owned(),
                        column: Some(column("note", "varchar(50)", true)),
                        ..DbAlterOp::default()
                    }],
                    ..DbAdmin::default()
                });
                let columns = db_columns(c.clone(), d.clone(), i.clone(), table.clone()).unwrap();
                assert!(columns.iter().any(|column| column.name == "note"), "{id}");
                let quoted = if protocol == "postgres" {
                    format!("\"{}\"", table.name)
                } else {
                    "people".to_owned()
                };
                let outcomes = db_query(
                    c.clone(),
                    d.clone(),
                    i.clone(),
                    database.clone(),
                    format!("SELECT count(*) FROM {quoted}"),
                    100,
                )
                .unwrap();
                assert_eq!(
                    outcomes[0].grid.as_ref().unwrap().rows[0][0].as_deref(),
                    Some("2"),
                    "{id}"
                );
                let failure = db_query(
                    c.clone(),
                    d.clone(),
                    i.clone(),
                    database.clone(),
                    "SELECT * FROM no_such_table".to_owned(),
                    100,
                )
                .unwrap_err();
                assert_eq!(failure.kind, "statement", "{id}: {failure:?}");
                let path = dir.path().join(format!("{id}.csv"));
                db_export(rows, "csv".to_owned(), path.to_str().unwrap().to_owned()).unwrap();
                assert!(
                    std::fs::read_to_string(&path)
                        .unwrap()
                        .starts_with("id,name"),
                    "{id}"
                );
            }
            plan_run(DbAdmin {
                action: "create_index".to_owned(),
                table: Some(table.clone()),
                index: Some(DbIndexDef {
                    name: format!("{}_name", table.name),
                    columns: vec!["name".to_owned()],
                    unique: false,
                }),
                ..DbAdmin::default()
            });
            assert!(
                db_indexes(c.clone(), d.clone(), i.clone(), table.clone())
                    .unwrap()
                    .len()
                    >= 2,
                "{id}"
            );

            // A user, granted on the database, then gone.
            let user = DbUserRef {
                name: format!("{name}_u"),
                host: if protocol == "mysql" {
                    "%".to_owned()
                } else {
                    String::new()
                },
                database: if protocol == "mongodb" {
                    "admin".to_owned()
                } else {
                    String::new()
                },
            };
            plan_run(DbAdmin {
                action: "create_user".to_owned(),
                user: Some(user.clone()),
                password: "S3cret-pass!".to_owned(),
                ..DbAdmin::default()
            });
            plan_run(DbAdmin {
                action: "grant".to_owned(),
                user: Some(user.clone()),
                privileges: vec![match protocol.as_str() {
                    "mongodb" => "read".to_owned(),
                    "postgres" => "CONNECT".to_owned(),
                    _ => "SELECT".to_owned(),
                }],
                on: Some(DbGrantTarget {
                    kind: "database".to_owned(),
                    database: database.clone(),
                    ..DbGrantTarget::default()
                }),
                ..DbAdmin::default()
            });
            assert!(
                db_users(c.clone(), d.clone(), i.clone())
                    .unwrap()
                    .iter()
                    .any(|listed| listed.name == user.name),
                "{id}"
            );
            if protocol == "postgres" {
                plan_run(DbAdmin {
                    action: "drop_table".to_owned(),
                    table: Some(table.clone()),
                    ..DbAdmin::default()
                });
                plan_run(DbAdmin {
                    action: "revoke".to_owned(),
                    user: Some(user.clone()),
                    privileges: vec!["ALL PRIVILEGES".to_owned()],
                    on: Some(DbGrantTarget {
                        kind: "database".to_owned(),
                        database: database.clone(),
                        ..DbGrantTarget::default()
                    }),
                    ..DbAdmin::default()
                });
            }
            plan_run(DbAdmin {
                action: "drop_user".to_owned(),
                user: Some(user),
                ..DbAdmin::default()
            });
            if protocol != "postgres" {
                plan_run(DbAdmin {
                    action: "drop_database".to_owned(),
                    name: name.clone(),
                    ..DbAdmin::default()
                });
            }
            db_close(Some(i.clone()));
            eprintln!("{id}: ok in {:?}", started.elapsed());
        }

        // A wrong password says so.
        let mut wrong = items.clone();
        let first = &ids[0].0;
        wrong.insert(format!("secret/{first}"), json!("wrong"));
        crate::local::Local::new(&data_dir, key)
            .save_items(&wrong)
            .unwrap();
        db_close(None);
        let failure = db_open(code.clone(), data_dir.clone(), first.clone()).unwrap_err();
        assert_eq!(failure.kind, "login", "{failure:?}");
    }

    /// For trying the database client on an emulator: MySQL and MongoDB
    /// reached directly, MariaDB, PostgreSQL and MongoDB through the SSH
    /// server, kept in an SFTP store on that server. The containers of
    /// [`live_phone_database_calls`]; `S3V_DEV_DATABASES` = `host from
    /// here,host from the phone,ssh port,ssh user,ssh password,database
    /// password,code file`.
    #[test]
    #[ignore]
    fn dev_seed_databases() {
        use farfile_core::crypto::SyncKey;
        use farfile_core::doc::{Doc, Entry};
        use farfile_core::pairing::Pairing;
        use farfile_core::store::{Store, StoreSpec};

        let spec = std::env::var("S3V_DEV_DATABASES").expect("S3V_DEV_DATABASES");
        let [here, phone, ssh_port, user, password, db_password, file] =
            spec.split(',').collect::<Vec<_>>()[..]
        else {
            panic!("seven fields expected");
        };
        let ssh_port: u16 = ssh_port.parse().unwrap();
        let store = |host: &str| StoreSpec::Sftp {
            host: host.to_owned(),
            port: ssh_port,
            user: user.to_owned(),
            password: password.to_owned(),
            private_key: String::new(),
            host_key: String::new(),
            path: "farfile-databases".to_owned(),
        };
        let profile = |id: &str,
                       name: &str,
                       protocol: &str,
                       host: &str,
                       port: u16,
                       login: &str,
                       database: &str,
                       jump: &str| {
            let mut profile = serde_json::json!({"id": id, "name": name, "protocol": protocol,
                "endpoint": host, "port": port, "access_key": login, "initial_path": database,
                "db_tls": "prefer", "folder": "Bases"});
            if !jump.is_empty() {
                profile["jump"] = serde_json::json!(jump);
            }
            profile
        };
        let key = SyncKey::generate().unwrap();
        let mut doc = Doc::new();
        let mut items = vec![
            (
                "profile/ssh".to_owned(),
                serde_json::json!({"id": "ssh", "name": "Serveur SSH", "protocol": "sftp",
                    "endpoint": phone, "port": ssh_port, "access_key": user, "folder": "Bases"}),
            ),
            ("secret/ssh".to_owned(), serde_json::json!(password)),
        ];
        for (id, name, protocol, host, port, login, database, jump) in [
            ("my", "MySQL", "mysql", phone, 19601, "root", "shop", ""),
            (
                "maria",
                "MariaDB (SSH)",
                "mysql",
                "ffphone-db-mariadb",
                3306,
                "root",
                "shop",
                "ssh",
            ),
            (
                "pg",
                "PostgreSQL (SSH)",
                "postgres",
                "ffphone-db-postgres",
                5432,
                "postgres",
                "shop",
                "ssh",
            ),
            ("mongo", "MongoDB", "mongodb", phone, 19604, "root", "", ""),
            (
                "mongo-ssh",
                "MongoDB (SSH)",
                "mongodb",
                "ffphone-db-mongo",
                27017,
                "root",
                "",
                "ssh",
            ),
        ] {
            items.push((
                format!("profile/{id}"),
                profile(id, name, protocol, host, port, login, database, jump),
            ));
            items.push((format!("secret/{id}"), serde_json::json!(db_password)));
        }
        for (name, value) in items {
            doc.items.insert(
                name,
                Entry {
                    at: farfile_core::now_ms(),
                    by: "dev".to_owned(),
                    value: Some(value),
                },
            );
        }
        Store::open(store(here), crate::local::provider(), "test")
            .unwrap()
            .write_doc(&key, &doc)
            .unwrap();
        let code = Pairing::new("DEV-PC".to_owned(), store(phone), &key, None).encode();
        std::fs::write(file, &code).unwrap();
    }
}
