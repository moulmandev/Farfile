//! The database client of the desktop: the tab of a MySQL / MariaDB,
//! PostgreSQL or MongoDB connection, over the shared engine
//! (`farfile_core::db`).
//!
//! Each tab has a thread of its own ([`Client`]): the engine's calls block,
//! and must not run on the worker's Tokio runtime. The window sends it
//! jobs and reads what came back once a frame; a job's reply carries the
//! ticket it was sent with, so that a page asked for twice only shows the
//! last one. Through an SSH tunnel, the tunnel is the desktop's own (see
//! [`tunnel`]), and the engine connects to this computer's end of it.
//!
//! Nothing changes on the server without being shown first: edits, forms
//! and drops all go through the engine's `plan`, whose statements the user
//! reads before [`DbTab::execute`] runs them.

pub mod forms;
pub mod highlight;
pub mod tunnel;

#[cfg(test)]
mod live_tests;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

use farfile_core::db::{
    self, Browse, Cell, Change, ColumnInfo, DatabaseInfo, DbError, DocumentChange, Find, ForeignKeyInfo, Grid,
    IndexInfo, Kind, Order, Outcome, Session, Statement, TableInfo, TableRef, UserInfo, UserRef,
};

use crate::profiles::Profile;

/// Rows of a page of the data view.
pub const PAGE: u64 = 100;
/// Rows a query keeps.
pub const QUERY_LIMIT: usize = 2000;

/// What a session is asked to do.
pub enum Job {
    Connect(Box<Connecting>),
    Databases,
    Schemas(String),
    Tables { database: String, schema: Option<String> },
    Inspect(TableRef),
    Browse(TableRef, Browse),
    Find(TableRef, Find),
    Query { database: String, text: String },
    PlanChanges(TableRef, Vec<Change>),
    PlanDocuments(TableRef, Vec<DocumentChange>),
    PlanAdmin(db::Admin),
    Execute(Vec<Statement>),
    Users,
    Privileges(UserRef),
}

/// How to connect: the target, once the tunnel (when there is one) says on
/// which port of this computer it listens.
pub struct Connecting {
    pub target: Box<dyn FnOnce(Option<u16>) -> db::Target + Send>,
    pub tunnel: Option<tunnel::Opening>,
}

/// What a job gave.
pub enum Done {
    Connected { version: String },
    Databases(Vec<DatabaseInfo>),
    Schemas(Vec<String>),
    Tables(Vec<TableInfo>),
    Inspected(Box<Inspection>),
    Page(Grid),
    Documents(Vec<String>),
    Results(Vec<Outcome>),
    Plan(Vec<Statement>),
    Executed(Vec<Outcome>),
    Users(Vec<UserInfo>),
    Privileges(Vec<String>),
}

/// A table's structure.
#[derive(Clone, Debug, Default)]
pub struct Inspection {
    pub columns: Vec<ColumnInfo>,
    pub indexes: Vec<IndexInfo>,
    pub foreign_keys: Vec<ForeignKeyInfo>,
    pub definition: String,
}

pub struct Reply {
    ticket: u64,
    result: Result<Done, DbError>,
}

/// The thread of a tab's session.
pub struct Client {
    jobs: Sender<(u64, Job)>,
    replies: Receiver<Reply>,
    next: u64,
    /// The session, for [`Session::cancel`] from another thread.
    session: Arc<Mutex<Option<Arc<Session>>>>,
}

impl Client {
    pub fn start(ctx: &egui::Context) -> Self {
        let (jobs, inbox) = channel::<(u64, Job)>();
        let (outbox, replies) = channel();
        let session = Arc::new(Mutex::new(None));
        let (shared, ctx) = (session.clone(), ctx.clone());
        let _ = std::thread::Builder::new()
            .name("database".to_owned())
            .spawn(move || run(inbox, outbox, shared, ctx));
        Self {
            jobs,
            replies,
            next: 1,
            session,
        }
    }

    fn send(&mut self, job: Job) -> u64 {
        let ticket = self.next;
        self.next += 1;
        let _ = self.jobs.send((ticket, job));
        ticket
    }

    /// Stops what runs now (PostgreSQL and MySQL), from a thread of its own.
    fn cancel(&self) {
        let session = self
            .session
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        if let Some(session) = session {
            let _ = std::thread::Builder::new()
                .name("database-cancel".to_owned())
                .spawn(move || {
                    let _ = session.cancel();
                });
        }
    }
}

fn run(
    jobs: Receiver<(u64, Job)>,
    replies: Sender<Reply>,
    shared: Arc<Mutex<Option<Arc<Session>>>>,
    ctx: egui::Context,
) {
    let mut session: Option<Arc<Session>> = None;
    for (ticket, job) in jobs {
        let result = match job {
            Job::Connect(connecting) => connect(*connecting).map(|opened| {
                let version = opened.version().to_owned();
                let opened = Arc::new(opened);
                *shared.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(opened.clone());
                session = Some(opened);
                Done::Connected { version }
            }),
            job => match &session {
                Some(session) => perform(session, job),
                None => Err(DbError::Other(tr!("pas connecté").to_owned())),
            },
        };
        if replies.send(Reply { ticket, result }).is_err() {
            return;
        }
        ctx.request_repaint();
    }
}

fn connect(connecting: Connecting) -> Result<Session, DbError> {
    let (port, refused) = match connecting.tunnel {
        Some(opening) => match opening.port.recv_timeout(std::time::Duration::from_secs(60)) {
            Ok(Ok(port)) => (Some(port), Some(opening.refused)),
            Ok(Err(why)) => return Err(DbError::Other(tr!("Tunnel SSH impossible : {why}", why))),
            Err(_) => {
                return Err(DbError::Unreachable(
                    tr!("le tunnel SSH ne s'est pas ouvert").to_owned(),
                ));
            }
        },
        None => (None, None),
    };
    let target = (connecting.target)(port);
    db::connect(&target, crate::sync::provider()).map_err(|error| {
        // The driver only saw its connection close: the SSH server says why.
        let told = refused.and_then(|refused| refused.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take());
        match told {
            Some(why) if !matches!(error, DbError::AuthRefused(_)) => DbError::TunnelRefused(why),
            _ => error,
        }
    })
}

fn perform(session: &Session, job: Job) -> Result<Done, DbError> {
    Ok(match job {
        Job::Connect(_) => unreachable!("handled by the loop"),
        Job::Databases => Done::Databases(session.databases()?),
        Job::Schemas(database) => Done::Schemas(session.schemas(&database)?),
        Job::Tables { database, schema } => Done::Tables(session.tables(&database, schema.as_deref())?),
        Job::Inspect(table) => {
            let columns = session.columns(&table)?;
            // What a view or a collection does not have is left empty.
            let indexes = session.indexes(&table).unwrap_or_default();
            let foreign_keys = session.foreign_keys(&table).unwrap_or_default();
            let definition = session.definition(&table).unwrap_or_default();
            Done::Inspected(Box::new(Inspection {
                columns,
                indexes,
                foreign_keys,
                definition,
            }))
        }
        Job::Browse(table, request) => Done::Page(session.browse(&table, &request)?),
        Job::Find(table, request) => Done::Documents(session.find(&table, &request)?),
        Job::Query { database, text } => Done::Results(session.query(&database, &text, QUERY_LIMIT)?),
        Job::PlanChanges(table, changes) => Done::Plan(session.plan(&table, &changes)?),
        Job::PlanDocuments(table, changes) => Done::Plan(session.plan_documents(&table, &changes)?),
        Job::PlanAdmin(admin) => Done::Plan(session.plan_admin(&admin)?),
        Job::Execute(statements) => Done::Executed(session.execute(&statements)?),
        Job::Users => Done::Users(session.users()?),
        Job::Privileges(user) => Done::Privileges(session.privileges(&user)?),
    })
}

/// What the tab shows of its connection.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Status {
    #[default]
    Idle,
    Connecting,
    Ready,
    Failed(String),
}

/// The four views of a table, or of the server.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    Data,
    Structure,
    Query,
    Admin,
}

/// A database of the tree, with what was read of it.
#[derive(Clone, Debug, Default)]
pub struct DbNode {
    pub info: DatabaseInfo,
    pub open: bool,
    /// PostgreSQL: its schemas, each with its tables.
    pub schemas: Option<Vec<SchemaNode>>,
    /// The others: its tables or collections.
    pub tables: Option<Vec<TableInfo>>,
    pub loading: bool,
}

#[derive(Clone, Debug, Default)]
pub struct SchemaNode {
    pub name: String,
    pub open: bool,
    pub tables: Option<Vec<TableInfo>>,
    pub loading: bool,
}

/// A value typed into a cell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    /// The column's default (a new row's blank cell).
    Default,
    Null,
    Text(String),
}

impl Value {
    pub fn shown(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }
}

/// A row of the data view: one read from the server, or one being added.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RowRef {
    Read(usize),
    Added(usize),
}

/// What the user changed in the page, not yet applied.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Edits {
    /// Cells of rows read, by (row, column).
    pub cells: BTreeMap<(usize, usize), Value>,
    /// New rows, a value per column.
    pub added: Vec<Vec<Value>>,
    /// Rows read, to delete.
    pub deleted: BTreeSet<usize>,
}

impl Edits {
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty() && self.added.is_empty() && self.deleted.is_empty()
    }

    pub fn count(&self) -> usize {
        let rows: BTreeSet<usize> = self
            .cells
            .keys()
            .map(|(row, _)| *row)
            .filter(|row| !self.deleted.contains(row))
            .collect();
        rows.len() + self.added.len() + self.deleted.len()
    }

    /// The changes to plan, from the page they were made on. Rows are found
    /// by their primary key, as they were read.
    pub fn changes(&self, grid: &Grid) -> Result<Vec<Change>, String> {
        let key: Vec<usize> = (0..grid.columns.len())
            .filter(|index| grid.columns[*index].primary_key)
            .collect();
        if key.is_empty() && (!self.cells.is_empty() || !self.deleted.is_empty()) {
            return Err(tr!(
                "cette table n'a pas de clé primaire : ses lignes ne peuvent pas être retrouvées à coup sûr, \
                 modifiez-les avec une requête"
            )
            .to_owned());
        }
        let key_of = |row: usize| -> Vec<(String, Cell)> {
            key.iter()
                .map(|&column| {
                    let value = grid
                        .rows
                        .get(row)
                        .and_then(|cells| cells.get(column))
                        .cloned()
                        .flatten();
                    let cell = match value {
                        Some(text) => cell(&grid.columns[column].data_type, &text),
                        None => Cell::Null,
                    };
                    (grid.columns[column].name.clone(), cell)
                })
                .collect()
        };
        let mut changes = Vec::new();
        let mut updated: BTreeMap<usize, Vec<(String, Cell)>> = BTreeMap::new();
        for ((row, column), value) in &self.cells {
            if self.deleted.contains(row) {
                continue;
            }
            let Some(info) = grid.columns.get(*column) else {
                continue;
            };
            updated
                .entry(*row)
                .or_default()
                .push((info.name.clone(), to_cell(&info.data_type, value)));
        }
        for (row, set) in updated {
            changes.push(Change::Update { key: key_of(row), set });
        }
        for row in &self.added {
            let values: Vec<(String, Cell)> = row
                .iter()
                .zip(&grid.columns)
                .filter(|(value, _)| **value != Value::Default)
                .map(|(value, column)| (column.name.clone(), to_cell(&column.data_type, value)))
                .collect();
            changes.push(Change::Insert { values });
        }
        for row in &self.deleted {
            changes.push(Change::Delete { key: key_of(*row) });
        }
        Ok(changes)
    }
}

fn to_cell(data_type: &str, value: &Value) -> Cell {
    match value {
        Value::Default => Cell::Default,
        Value::Null => Cell::Null,
        Value::Text(text) => cell(data_type, text),
    }
}

/// A value typed for a column: binary columns take `0x…` hexadecimal as
/// bytes, everything else is text the server converts.
fn cell(data_type: &str, text: &str) -> Cell {
    let binary = ["blob", "binary", "bytea"]
        .iter()
        .any(|kind| data_type.to_lowercase().contains(kind));
    if binary
        && let Some(hex) = text.strip_prefix("0x")
        && let Some(bytes) = from_hex(hex)
    {
        return Cell::Bytes(bytes);
    }
    Cell::Text(text.to_owned())
}

fn from_hex(hex: &str) -> Option<Vec<u8>> {
    if !hex.len().is_multiple_of(2) || !hex.is_ascii() {
        return None;
    }
    (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).ok())
        .collect()
}

/// The data view: a page of a table, or of a collection's documents.
#[derive(Default)]
pub struct Data {
    pub table: Option<TableRef>,
    pub grid: Option<Grid>,
    pub documents: Vec<String>,
    pub loading: bool,
    pub offset: u64,
    pub order: Vec<Order>,
    /// The filter as typed, and as last applied.
    pub filter: String,
    pub applied: String,
    /// MongoDB: the sort document.
    pub sort: String,
    pub edits: Edits,
    pub selection: BTreeSet<RowRef>,
    /// The cell being typed into, and what it holds.
    pub editing: Option<(RowRef, usize, String)>,
    /// MongoDB: documents shown whole.
    pub expanded: BTreeSet<usize>,
    pub error: Option<String>,
}

#[derive(Default)]
pub struct Structure {
    pub table: Option<TableRef>,
    pub inspection: Option<Inspection>,
    pub loading: bool,
    pub error: Option<String>,
}

#[derive(Default)]
pub struct Query {
    pub text: String,
    pub running: bool,
    pub results: Vec<Outcome>,
    /// The result shown, when there are several.
    pub shown: usize,
    pub error: Option<String>,
    /// What ran in this session, the latest last.
    pub history: Vec<String>,
}

#[derive(Default)]
pub struct Users {
    pub list: Vec<UserInfo>,
    pub loaded: bool,
    pub loading: bool,
    pub selected: Option<UserRef>,
    pub privileges: Vec<String>,
    pub error: Option<String>,
}

/// What to read again once statements ran.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum After {
    /// The page, edits forgotten.
    Data,
    /// The table's structure, its page, and the tables of its database.
    Table(TableRef),
    /// The table is gone: the tables of its database.
    TableGone(TableRef),
    /// The list of databases.
    Databases,
    Users,
    /// A document changed: the page of documents.
    Documents,
}

/// A window over the tab.
pub enum Modal {
    /// Statements to read before they run.
    Preview {
        title: String,
        statements: Vec<Statement>,
        after: After,
        /// Something goes for good: the button says so.
        danger: bool,
        running: bool,
        error: Option<String>,
    },
    Form {
        form: Box<forms::Form>,
        error: Option<String>,
    },
    /// MongoDB: a document to add (None) or to replace (its row).
    Document {
        row: Option<usize>,
        text: String,
        error: Option<String>,
    },
}

/// What a job's reply is for.
#[derive(Clone, Debug)]
enum Purpose {
    Connect,
    Databases,
    Schemas(String),
    Tables(String, Option<String>),
    Inspect(TableRef),
    Page(TableRef),
    Query,
    Plan { title: String, after: After, danger: bool },
    Execute(After),
    Users,
    Privileges(UserRef),
}

/// A database connection's tab.
pub struct DbTab {
    pub kind: Kind,
    pub status: Status,
    pub version: String,
    client: Client,
    tunnel: Option<tunnel::Tunnel>,
    pub databases: Vec<DbNode>,
    /// Narrows the tree.
    pub filter: String,
    /// The database the query editor runs in.
    pub database: String,
    pub selected: Option<TableRef>,
    pub view: View,
    pub data: Data,
    pub structure: Structure,
    pub query: Query,
    pub users: Users,
    pub modal: Option<Modal>,
    /// The last thing worth saying, and whether it went wrong.
    pub notice: Option<(String, bool)>,
    pending: HashMap<u64, Purpose>,
}

impl DbTab {
    pub fn new(ctx: &egui::Context, kind: Kind, database: &str) -> Self {
        Self {
            kind,
            status: Status::Idle,
            version: String::new(),
            client: Client::start(ctx),
            tunnel: None,
            databases: Vec::new(),
            filter: String::new(),
            database: database.trim().to_owned(),
            selected: None,
            view: View::Data,
            data: Data::default(),
            structure: Structure::default(),
            query: Query::default(),
            users: Users::default(),
            modal: None,
            notice: None,
            pending: HashMap::new(),
        }
    }

    pub fn sql(&self) -> bool {
        self.kind != Kind::Mongo
    }

    /// Connects, through `tunnel` when the connection goes through an SSH
    /// server, then reads the list of databases.
    pub fn connect(
        &mut self,
        target: impl FnOnce(Option<u16>) -> db::Target + Send + 'static,
        tunnel: Option<(tunnel::Tunnel, tunnel::Opening)>,
    ) {
        let (kept, port) = match tunnel {
            Some((kept, opening)) => (Some(kept), Some(opening)),
            None => (None, None),
        };
        self.tunnel = kept;
        self.status = Status::Connecting;
        let ticket = self.client.send(Job::Connect(Box::new(Connecting {
            target: Box::new(target),
            tunnel: port,
        })));
        self.pending.insert(ticket, Purpose::Connect);
    }

    /// A job sent now; nothing is shown until it comes back.
    fn ask(&mut self, job: Job, purpose: Purpose) {
        let ticket = self.client.send(job);
        self.pending.insert(ticket, purpose);
    }

    /// Something still running.
    pub fn busy(&self) -> bool {
        !self.pending.is_empty()
    }

    pub fn refresh_databases(&mut self) {
        self.ask(Job::Databases, Purpose::Databases);
    }

    /// Opens or closes a database of the tree, reading what it holds the
    /// first time.
    pub fn toggle_database(&mut self, name: &str) {
        let postgres = self.kind == Kind::Postgres;
        let Some(node) = self.databases.iter_mut().find(|node| node.info.name == name) else {
            return;
        };
        node.open = !node.open;
        if node.open && node.schemas.is_none() && node.tables.is_none() && !node.loading {
            node.loading = true;
            let name = name.to_owned();
            if postgres {
                self.ask(Job::Schemas(name.clone()), Purpose::Schemas(name));
            } else {
                self.ask(
                    Job::Tables {
                        database: name.clone(),
                        schema: None,
                    },
                    Purpose::Tables(name, None),
                );
            }
        }
        if self.database.is_empty() {
            self.database = name.to_owned();
        }
    }

    /// PostgreSQL: opens or closes a schema.
    pub fn toggle_schema(&mut self, database: &str, schema: &str) {
        let Some(node) = self
            .databases
            .iter_mut()
            .find(|node| node.info.name == database)
            .and_then(|node| node.schemas.as_mut())
            .and_then(|schemas| schemas.iter_mut().find(|node| node.name == schema))
        else {
            return;
        };
        node.open = !node.open;
        if node.open && node.tables.is_none() && !node.loading {
            node.loading = true;
            self.ask(
                Job::Tables {
                    database: database.to_owned(),
                    schema: Some(schema.to_owned()),
                },
                Purpose::Tables(database.to_owned(), Some(schema.to_owned())),
            );
        }
    }

    /// Reads the tables of a database (and schema) again.
    pub fn refresh_tables(&mut self, database: &str, schema: Option<&str>) {
        self.ask(
            Job::Tables {
                database: database.to_owned(),
                schema: schema.map(str::to_owned),
            },
            Purpose::Tables(database.to_owned(), schema.map(str::to_owned)),
        );
    }

    /// Shows a table: its first page, and its structure.
    pub fn select(&mut self, table: TableRef) {
        if self.selected.as_ref() == Some(&table) {
            return;
        }
        self.database.clone_from(&table.database);
        self.selected = Some(table.clone());
        self.data = Data {
            table: Some(table.clone()),
            ..Data::default()
        };
        self.structure = Structure {
            table: Some(table.clone()),
            ..Structure::default()
        };
        if matches!(self.view, View::Admin) {
            self.view = View::Data;
        }
        self.load_page();
        self.inspect();
    }

    /// Reads the page of the data view again (edits are kept apart).
    pub fn load_page(&mut self) {
        let Some(table) = self.data.table.clone() else { return };
        self.data.loading = true;
        self.data.error = None;
        if self.sql() {
            let request = Browse {
                filter: self.data.applied.clone(),
                order: self.data.order.clone(),
                limit: PAGE,
                offset: self.data.offset,
            };
            self.ask(Job::Browse(table.clone(), request), Purpose::Page(table));
        } else {
            let request = Find {
                filter: self.data.applied.clone(),
                sort: self.data.sort.clone(),
                projection: String::new(),
                limit: PAGE,
                skip: self.data.offset,
            };
            self.ask(Job::Find(table.clone(), request), Purpose::Page(table));
        }
    }

    pub fn inspect(&mut self) {
        let Some(table) = self.structure.table.clone() else {
            return;
        };
        self.structure.loading = true;
        self.structure.error = None;
        self.ask(Job::Inspect(table.clone()), Purpose::Inspect(table));
    }

    /// Sorts the page by a column: ascending, then descending, then not.
    pub fn sort_by(&mut self, column: &str) {
        let order = &mut self.data.order;
        match order.first() {
            Some(first) if first.column == column && !first.descending => {
                order[0].descending = true;
            }
            Some(first) if first.column == column => order.clear(),
            _ => {
                *order = vec![Order {
                    column: column.to_owned(),
                    descending: false,
                }];
            }
        }
        self.data.offset = 0;
        self.load_page();
    }

    pub fn apply_filter(&mut self) {
        self.data.applied = self.data.filter.trim().to_owned();
        self.data.offset = 0;
        self.load_page();
    }

    pub fn page(&mut self, forward: bool) {
        self.data.offset = if forward {
            self.data.offset + PAGE
        } else {
            self.data.offset.saturating_sub(PAGE)
        };
        self.load_page();
    }

    /// Runs the query editor's text, or `selection` of it.
    pub fn run_query(&mut self, text: &str) {
        let text = text.trim();
        if text.is_empty() || self.query.running {
            return;
        }
        self.query.running = true;
        self.query.error = None;
        if self.query.history.last().map(String::as_str) != Some(text) {
            self.query.history.push(text.to_owned());
        }
        self.ask(
            Job::Query {
                database: self.database.clone(),
                text: text.to_owned(),
            },
            Purpose::Query,
        );
    }

    pub fn cancel_query(&self) {
        if self.query.running {
            self.client.cancel();
        }
    }

    /// Plans the edits of the page, to show them.
    pub fn review_edits(&mut self) {
        let (Some(table), Some(grid)) = (self.data.table.clone(), self.data.grid.as_ref()) else {
            return;
        };
        match self.data.edits.changes(grid) {
            Ok(changes) if changes.is_empty() => {}
            Ok(changes) => self.ask(
                Job::PlanChanges(table, changes),
                Purpose::Plan {
                    title: tr!("Appliquer les modifications").to_owned(),
                    after: After::Data,
                    danger: !self.data.edits.deleted.is_empty(),
                },
            ),
            Err(why) => self.notice = Some((why, true)),
        }
    }

    /// MongoDB: plans a document added or replaced, or documents deleted.
    pub fn review_documents(&mut self, changes: Vec<DocumentChange>, title: String, danger: bool) {
        let Some(table) = self.data.table.clone() else { return };
        self.ask(
            Job::PlanDocuments(table, changes),
            Purpose::Plan {
                title,
                after: After::Documents,
                danger,
            },
        );
    }

    /// Plans a change of structure or of users, to show it.
    pub fn review(&mut self, admin: db::Admin, title: String, after: After, danger: bool) {
        self.ask(Job::PlanAdmin(admin), Purpose::Plan { title, after, danger });
    }

    /// Runs the statements of the preview.
    pub fn execute(&mut self) {
        let Some(Modal::Preview {
            statements,
            after,
            running,
            error,
            ..
        }) = &mut self.modal
        else {
            return;
        };
        if *running {
            return;
        }
        *running = true;
        *error = None;
        let (statements, after) = (statements.clone(), after.clone());
        self.ask(Job::Execute(statements), Purpose::Execute(after));
    }

    pub fn load_users(&mut self) {
        self.users.loading = true;
        self.users.error = None;
        self.ask(Job::Users, Purpose::Users);
    }

    pub fn select_user(&mut self, user: UserRef) {
        self.users.selected = Some(user.clone());
        self.users.privileges.clear();
        self.ask(Job::Privileges(user.clone()), Purpose::Privileges(user));
    }

    /// The MongoDB document of a row, and its `_id` as Extended JSON.
    pub fn document_id(&self, row: usize) -> Option<String> {
        let text = self.data.documents.get(row)?;
        let document = db::mongo_json::parse(text).ok()?;
        Some(db::mongo_json::render(document.get("_id")?, false))
    }

    /// Takes in what the session sent back. Called once a frame.
    pub fn poll(&mut self) {
        let replies: Vec<Reply> = self.client.replies.try_iter().collect();
        for reply in replies {
            let Some(purpose) = self.pending.remove(&reply.ticket) else {
                continue;
            };
            self.take(purpose, reply.result);
        }
    }

    fn take(&mut self, purpose: Purpose, result: Result<Done, DbError>) {
        match (purpose, result) {
            (Purpose::Connect, Ok(Done::Connected { version })) => {
                self.status = Status::Ready;
                self.version = version;
                self.refresh_databases();
            }
            (Purpose::Connect, Err(error)) => {
                self.status = Status::Failed(describe(&error));
                self.tunnel = None;
            }
            (Purpose::Databases, Ok(Done::Databases(list))) => {
                // What was open stays open.
                let before = std::mem::take(&mut self.databases);
                self.databases = list
                    .into_iter()
                    .map(|info| match before.iter().find(|node| node.info.name == info.name) {
                        Some(node) => DbNode { info, ..node.clone() },
                        None => DbNode {
                            info,
                            ..DbNode::default()
                        },
                    })
                    .collect();
                // The connection's own database opens by itself.
                let start = self.database.clone();
                if !start.is_empty() && self.databases.iter().any(|node| node.info.name == start && !node.open) {
                    self.toggle_database(&start);
                }
            }
            (Purpose::Schemas(database), Ok(Done::Schemas(schemas))) => {
                if let Some(node) = self.databases.iter_mut().find(|node| node.info.name == database) {
                    node.loading = false;
                    let open_public = schemas.len() == 1 || schemas.iter().any(|schema| schema == "public");
                    node.schemas = Some(
                        schemas
                            .into_iter()
                            .map(|name| SchemaNode {
                                name,
                                ..SchemaNode::default()
                            })
                            .collect(),
                    );
                    if open_public {
                        let first = node.schemas.as_ref().and_then(|schemas| {
                            schemas
                                .iter()
                                .find(|schema| schema.name == "public")
                                .or_else(|| schemas.first())
                                .map(|schema| schema.name.clone())
                        });
                        if let Some(schema) = first {
                            self.toggle_schema(&database, &schema);
                        }
                    }
                }
            }
            (Purpose::Tables(database, schema), Ok(Done::Tables(tables))) => {
                if let Some(node) = self.databases.iter_mut().find(|node| node.info.name == database) {
                    node.loading = false;
                    match &schema {
                        Some(schema) => {
                            if let Some(schemas) = &mut node.schemas
                                && let Some(found) = schemas.iter_mut().find(|node| node.name == *schema)
                            {
                                found.loading = false;
                                found.tables = Some(tables);
                            }
                        }
                        None => node.tables = Some(tables),
                    }
                }
            }
            (Purpose::Inspect(table), Ok(Done::Inspected(inspection))) => {
                if self.structure.table.as_ref() == Some(&table) {
                    self.structure.loading = false;
                    self.structure.inspection = Some(*inspection);
                }
            }
            (Purpose::Page(table), Ok(done)) => {
                if self.data.table.as_ref() == Some(&table) {
                    self.data.loading = false;
                    match done {
                        Done::Page(grid) => {
                            self.data.grid = Some(grid);
                            self.data.documents.clear();
                        }
                        Done::Documents(documents) => {
                            self.data.documents = documents;
                            self.data.grid = None;
                        }
                        _ => {}
                    }
                    self.data.edits = Edits::default();
                    self.data.selection.clear();
                    self.data.editing = None;
                    self.data.expanded.clear();
                }
            }
            (Purpose::Query, Ok(Done::Results(results))) => {
                self.query.running = false;
                self.query.results = results;
                self.query.shown = 0;
            }
            (Purpose::Query, Err(error)) => {
                self.query.running = false;
                self.query.error = Some(describe(&error));
            }
            (Purpose::Plan { title, after, danger }, Ok(Done::Plan(statements))) => {
                if statements.is_empty() {
                    self.notice = Some((tr!("Rien à changer.").to_owned(), false));
                } else {
                    self.modal = Some(Modal::Preview {
                        title,
                        statements,
                        after,
                        danger,
                        running: false,
                        error: None,
                    });
                }
            }
            (Purpose::Plan { .. }, Err(error)) => {
                // A form stays open with its error; otherwise a notice.
                match &mut self.modal {
                    Some(Modal::Form { error: shown, .. }) | Some(Modal::Document { error: shown, .. }) => {
                        *shown = Some(describe(&error))
                    }
                    _ => self.notice = Some((describe(&error), true)),
                }
            }
            (Purpose::Execute(after), Ok(Done::Executed(outcomes))) => {
                let affected: u64 = outcomes.iter().filter_map(|outcome| outcome.affected).sum();
                self.modal = None;
                self.notice = Some((
                    trn!(outcomes.len(), "{n} instruction exécutée", "{n} instructions exécutées")
                        + &if affected > 0 {
                            trn!(affected, " · {n} ligne touchée", " · {n} lignes touchées")
                        } else {
                            String::new()
                        },
                    false,
                ));
                self.after(after);
            }
            (Purpose::Execute(_), Err(error)) => {
                if let Some(Modal::Preview {
                    running, error: shown, ..
                }) = &mut self.modal
                {
                    *running = false;
                    *shown = Some(describe(&error));
                } else {
                    self.notice = Some((describe(&error), true));
                }
            }
            (Purpose::Users, Ok(Done::Users(list))) => {
                self.users.loading = false;
                self.users.loaded = true;
                self.users.list = list;
            }
            (Purpose::Users, Err(error)) => {
                self.users.loading = false;
                self.users.loaded = true;
                self.users.error = Some(describe(&error));
            }
            (Purpose::Privileges(user), Ok(Done::Privileges(privileges))) => {
                if self.users.selected.as_ref() == Some(&user) {
                    self.users.privileges = privileges;
                }
            }
            (Purpose::Privileges(_), Err(error)) => self.users.error = Some(describe(&error)),
            (Purpose::Databases, Err(error)) => self.notice = Some((describe(&error), true)),
            (Purpose::Schemas(database) | Purpose::Tables(database, _), Err(error)) => {
                if let Some(node) = self.databases.iter_mut().find(|node| node.info.name == database) {
                    node.loading = false;
                    if let Some(schemas) = &mut node.schemas {
                        for schema in schemas {
                            schema.loading = false;
                        }
                    }
                }
                self.notice = Some((describe(&error), true));
            }
            (Purpose::Inspect(table), Err(error)) => {
                if self.structure.table.as_ref() == Some(&table) {
                    self.structure.loading = false;
                    self.structure.error = Some(describe(&error));
                }
            }
            (Purpose::Page(table), Err(error)) if self.data.table.as_ref() == Some(&table) => {
                self.data.loading = false;
                self.data.error = Some(describe(&error));
            }
            // A reply of another shape than asked: nothing to show.
            _ => {}
        }
    }

    /// Reads again what statements changed.
    fn after(&mut self, after: After) {
        match after {
            After::Data | After::Documents => self.load_page(),
            After::Table(table) => {
                self.refresh_tables(&table.database, table.schema.as_deref());
                if self.data.table.as_ref() == Some(&table) {
                    self.load_page();
                    self.inspect();
                }
            }
            After::TableGone(table) => {
                self.refresh_tables(&table.database, table.schema.as_deref());
                if self.selected.as_ref() == Some(&table) {
                    self.selected = None;
                    self.data = Data::default();
                    self.structure = Structure::default();
                }
            }
            After::Databases => self.refresh_databases(),
            After::Users => {
                self.load_users();
                if let Some(user) = self.users.selected.clone() {
                    self.select_user(user);
                }
            }
        }
    }
}

/// The words of a failure.
pub fn describe(error: &DbError) -> String {
    match error {
        DbError::Unreachable(why) => tr!("Serveur injoignable : {why}", why),
        DbError::AuthRefused(why) => tr!("Connexion refusée : {why}", why),
        DbError::Tls(why) => tr!("Chiffrement impossible : {why}", why),
        DbError::HostKeyChanged { expected, seen } => tr!(
            "La clé du serveur SSH a changé ({seen} au lieu de {expected}) : connexion refusée.",
            seen,
            expected
        ),
        DbError::SshLoginRefused => tr!("Le serveur SSH a refusé la connexion.").to_owned(),
        DbError::TunnelRefused(why) => tr!("Le serveur SSH ne peut pas joindre la base : {why}", why),
        DbError::Statement {
            code,
            message,
            position,
        } => {
            let mut text = message.clone();
            if !code.is_empty() {
                text = format!("{text} ({code})");
            }
            if let Some(position) = position {
                text = tr!("{text} — position {position}", text, position);
            }
            text
        }
        DbError::Refused(why) | DbError::Other(why) => why.clone(),
        DbError::Cancelled => tr!("Requête annulée.").to_owned(),
    }
}

/// The parts of a MongoDB connection string: the string without its
/// password, and the user and password it held. The password goes to the
/// credential store, never to the settings file.
pub fn split_uri(uri: &str) -> (String, Option<String>, Option<String>) {
    let uri = uri.trim();
    let Some((scheme, rest)) = uri.split_once("://") else {
        return (uri.to_owned(), None, None);
    };
    let (authority, tail) = match rest.find(['/', '?']) {
        Some(at) => rest.split_at(at),
        None => (rest, ""),
    };
    let Some((credentials, hosts)) = authority.rsplit_once('@') else {
        return (uri.to_owned(), None, None);
    };
    let (user, password) = match credentials.split_once(':') {
        Some((user, password)) => (user, Some(password)),
        None => (credentials, None),
    };
    let decode = |text: &str| percent_decode(text);
    (
        format!("{scheme}://{hosts}{tail}"),
        Some(decode(user)).filter(|user| !user.is_empty()),
        password.map(decode),
    )
}

/// The string with `user` and `password` put in, encoded.
pub fn with_credentials(uri: &str, user: &str, password: &str) -> String {
    let uri = uri.trim();
    let Some((scheme, rest)) = uri.split_once("://") else {
        return uri.to_owned();
    };
    if user.is_empty()
        || rest
            .split(['/', '?'])
            .next()
            .is_some_and(|authority| authority.contains('@'))
    {
        return uri.to_owned();
    }
    let credentials = if password.is_empty() {
        percent_encode(user)
    } else {
        format!("{}:{}", percent_encode(user), percent_encode(password))
    };
    format!("{scheme}://{credentials}@{rest}")
}

fn percent_encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

pub(crate) fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%'
            && let Some(hex) = text.get(at + 1..at + 3)
            && let Ok(byte) = u8::from_str_radix(hex, 16)
        {
            out.push(byte);
            at += 3;
            continue;
        }
        out.push(bytes[at]);
        at += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Where the engine connects for `profile`: its server directly, or this
/// computer's end of the tunnel (`port`).
pub fn target(profile: &Profile, secret: &str, port: Option<u16>) -> db::Target {
    let kind = profile.protocol.database();
    let uri = profile.db_uri.trim();
    // A connection string of its own goes as it is (never through a
    // tunnel: it names its own hosts).
    if kind == Some(Kind::Mongo) && !uri.is_empty() {
        return db::Target {
            kind,
            uri: with_credentials(uri, profile.user.trim(), secret),
            user: profile.user.trim().to_owned(),
            password: secret.to_owned(),
            database: profile.initial_path.trim().to_owned(),
            tls: profile.db_tls,
            ..db::Target::default()
        };
    }
    match port {
        // MongoDB through the tunnel: one server, as it is, never the
        // members it would name (which this computer cannot reach).
        Some(port) if kind == Some(Kind::Mongo) => {
            let auth = match profile.initial_path.trim() {
                "" => "admin",
                database => database,
            };
            let mut uri = format!(
                "mongodb://127.0.0.1:{port}/?directConnection=true&authSource={}",
                percent_encode(auth)
            );
            if matches!(profile.db_tls, db::Tls::Require | db::Tls::Verify) {
                uri.push_str("&tls=true");
            }
            if profile.db_tls == db::Tls::Require {
                uri.push_str("&tlsInsecure=true");
            }
            db::Target {
                kind,
                uri: with_credentials(&uri, profile.user.trim(), secret),
                user: profile.user.trim().to_owned(),
                password: secret.to_owned(),
                database: profile.initial_path.trim().to_owned(),
                tls: profile.db_tls,
                ..db::Target::default()
            }
        }
        Some(port) => db::Target {
            kind,
            host: "127.0.0.1".to_owned(),
            port,
            user: profile.user.trim().to_owned(),
            password: secret.to_owned(),
            database: profile.initial_path.trim().to_owned(),
            tls: profile.db_tls,
            ..db::Target::default()
        },
        None => db::Target {
            kind,
            host: profile.host().to_owned(),
            port: profile.port(),
            user: profile.user.trim().to_owned(),
            password: secret.to_owned(),
            database: profile.initial_path.trim().to_owned(),
            tls: profile.db_tls,
            ..db::Target::default()
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use farfile_core::db::GridColumn;

    fn grid() -> Grid {
        Grid {
            columns: vec![
                GridColumn {
                    name: "id".to_owned(),
                    data_type: "int".to_owned(),
                    primary_key: true,
                },
                GridColumn {
                    name: "name".to_owned(),
                    data_type: "varchar(50)".to_owned(),
                    primary_key: false,
                },
                GridColumn {
                    name: "photo".to_owned(),
                    data_type: "blob".to_owned(),
                    primary_key: false,
                },
            ],
            rows: vec![
                vec![Some("1".to_owned()), Some("Zoé".to_owned()), None],
                vec![Some("2".to_owned()), None, Some("0x00ff".to_owned())],
            ],
            total_estimate: Some(2),
            truncated: false,
        }
    }

    #[test]
    fn edits_become_changes_by_primary_key() {
        let mut edits = Edits::default();
        edits.cells.insert((0, 1), Value::Text("Zoe".to_owned()));
        edits.cells.insert((0, 2), Value::Text("0xCAFE".to_owned()));
        edits.cells.insert((1, 1), Value::Null);
        edits.deleted.insert(1);
        edits
            .added
            .push(vec![Value::Default, Value::Text("new".to_owned()), Value::Null]);
        assert_eq!(edits.count(), 3);
        let changes = edits.changes(&grid()).unwrap();
        assert_eq!(
            changes,
            vec![
                Change::Update {
                    key: vec![("id".to_owned(), Cell::Text("1".to_owned()))],
                    set: vec![
                        ("name".to_owned(), Cell::Text("Zoe".to_owned())),
                        ("photo".to_owned(), Cell::Bytes(vec![0xca, 0xfe])),
                    ],
                },
                // The deleted row's edit is left out; a blank cell keeps its default.
                Change::Insert {
                    values: vec![
                        ("name".to_owned(), Cell::Text("new".to_owned())),
                        ("photo".to_owned(), Cell::Null),
                    ],
                },
                Change::Delete {
                    key: vec![("id".to_owned(), Cell::Text("2".to_owned()))],
                },
            ]
        );
    }

    #[test]
    fn a_table_without_a_key_is_only_added_to() {
        let mut keyless = grid();
        for column in &mut keyless.columns {
            column.primary_key = false;
        }
        let mut edits = Edits::default();
        edits
            .added
            .push(vec![Value::Text("3".to_owned()), Value::Default, Value::Default]);
        assert_eq!(edits.changes(&keyless).unwrap().len(), 1);
        edits.deleted.insert(0);
        assert!(edits.changes(&keyless).is_err());
    }

    #[test]
    fn passwords_leave_connection_strings() {
        let (uri, user, password) =
            split_uri("mongodb+srv://app:p%40ss%3Aw@cluster0.example.net/shop?retryWrites=true");
        assert_eq!(uri, "mongodb+srv://cluster0.example.net/shop?retryWrites=true");
        assert_eq!((user.as_deref(), password.as_deref()), (Some("app"), Some("p@ss:w")));
        assert_eq!(
            with_credentials(&uri, "app", "p@ss:w"),
            "mongodb+srv://app:p%40ss%3Aw@cluster0.example.net/shop?retryWrites=true"
        );
        // Nothing to take, nothing to add twice.
        assert_eq!(split_uri("mongodb://h:27017").0, "mongodb://h:27017");
        assert_eq!(with_credentials("mongodb://u@h", "x", "y"), "mongodb://u@h");
    }

    #[test]
    fn a_tunnel_leads_to_this_computer() {
        let profile = Profile {
            protocol: crate::profiles::Protocol::Postgres,
            endpoint: "db.internal".to_owned(),
            user: "app".to_owned(),
            initial_path: "shop".to_owned(),
            ..Profile::default()
        };
        let direct = target(&profile, "pw", None);
        assert_eq!(
            (direct.host.as_str(), direct.port(), direct.database.as_str()),
            ("db.internal", 5432, "shop")
        );
        let tunnelled = target(&profile, "pw", Some(41234));
        assert_eq!((tunnelled.host.as_str(), tunnelled.port), ("127.0.0.1", 41234));

        let mongo = Profile {
            protocol: crate::profiles::Protocol::Mongo,
            user: "root".to_owned(),
            ..profile
        };
        let tunnelled = target(&mongo, "p w", Some(41235));
        assert_eq!(
            tunnelled.uri,
            "mongodb://root:p%20w@127.0.0.1:41235/?directConnection=true&authSource=shop"
        );
    }
}
