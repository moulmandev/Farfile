//! The database tabs against real servers, directly and through the
//! desktop's own SSH tunnel: what a tab does when the user browses, edits
//! rows, fills the forms of the structure and of the users, and runs
//! queries. Ignored unless run on purpose, with throwaway containers on one
//! Docker network (an explicit subnet, so it does not take one in use):
//!
//! ```sh
//! docker network create --subnet 10.251.78.0/24 ffdesk-db-net
//! docker run -d --name ffdesk-db-mysql --network ffdesk-db-net -p 127.0.0.1:19611:3306 -e MYSQL_ROOT_PASSWORD=rootpw mysql:8
//! docker run -d --name ffdesk-db-mariadb --network ffdesk-db-net -p 127.0.0.1:19612:3306 -e MARIADB_ROOT_PASSWORD=rootpw mariadb:11
//! docker run -d --name ffdesk-db-postgres --network ffdesk-db-net -p 127.0.0.1:19613:5432 -e POSTGRES_PASSWORD=rootpw postgres:17
//! docker run -d --name ffdesk-db-mongo --network ffdesk-db-net -p 127.0.0.1:19614:27017 \
//!   -e MONGO_INITDB_ROOT_USERNAME=root -e MONGO_INITDB_ROOT_PASSWORD=rootpw mongo:8
//! docker run -d --name ffdesk-db-ssh --network ffdesk-db-net -p 127.0.0.1:19615:2222 -e PASSWORD_ACCESS=true \
//!   -e USER_NAME=dev -e USER_PASSWORD=devpass123 linuxserver/openssh-server
//! # then AllowTcpForwarding yes in /config/sshd/sshd_config, and restart it
//! S3V_TEST_DB="mysql=root:rootpw@127.0.0.1:19611/ffdesk-db-mysql:3306,\
//! mariadb=root:rootpw@127.0.0.1:19612/ffdesk-db-mariadb:3306,\
//! postgres=postgres:rootpw@127.0.0.1:19613/ffdesk-db-postgres:5432,\
//! mongo=root:rootpw@127.0.0.1:19614/ffdesk-db-mongo:27017" \
//! S3V_TEST_DB_SSH="dev:devpass123@127.0.0.1:19615" cargo test -- --ignored live_db_
//! ```
//!
//! Each entry of `S3V_TEST_DB` is `kind=user:password@host:port/host:port
//! seen from the SSH server`.

use std::sync::Arc;
use std::time::{Duration, Instant};

use farfile_core::db::{Admin, DocumentChange, GrantTarget, Kind, TableRef, UserRef};

use super::forms::{ColumnDraft, Form, Scope};
use super::{DbTab, Modal, Status, Value, target, tunnel};
use crate::profiles::{Profile, Protocol};
use crate::storage::ssh::SshSettings;
use crate::ui::database::modals::{submit_document, submit_form};
use crate::worker::Worker;

struct Server {
    protocol: Protocol,
    user: String,
    password: String,
    host: String,
    port: u16,
    /// As the SSH server reaches it.
    far_host: String,
    far_port: u16,
}

fn server(name: &str, protocol: Protocol) -> Option<Server> {
    let spec = std::env::var("S3V_TEST_DB").ok()?;
    let entry = spec
        .split(',')
        .find_map(|entry| entry.trim().strip_prefix(&format!("{name}=")))?;
    let (credentials, rest) = entry.rsplit_once('@')?;
    let (user, password) = credentials.split_once(':')?;
    let (here, there) = rest.split_once('/')?;
    let (host, port) = here.rsplit_once(':')?;
    let (far_host, far_port) = there.rsplit_once(':')?;
    Some(Server {
        protocol,
        user: user.to_owned(),
        password: password.to_owned(),
        host: host.to_owned(),
        port: port.parse().ok()?,
        far_host: far_host.to_owned(),
        far_port: far_port.parse().ok()?,
    })
}

fn ssh() -> Option<SshSettings> {
    let spec = std::env::var("S3V_TEST_DB_SSH").ok()?;
    let (credentials, address) = spec.rsplit_once('@')?;
    let (user, password) = credentials.split_once(':')?;
    let (host, port) = address.rsplit_once(':')?;
    Some(SshSettings {
        host: host.to_owned(),
        port: port.parse().ok()?,
        user: user.to_owned(),
        secret: password.to_owned(),
        // A throwaway server: any key, none recorded.
        known_hosts: None,
        ..SshSettings::default()
    })
}

fn unique(prefix: &str) -> String {
    format!("{prefix}_{}", &Profile::new().id[..8])
}

/// A tab connected as the app connects it: the profile's server directly,
/// or through the tunnel of an SSH connection to the server as it sees it.
fn open(server: &Server, through: Option<(&Worker, SshSettings)>, password: &str) -> DbTab {
    let mut profile = Profile::new();
    profile.protocol = server.protocol;
    profile.user = server.user.clone();
    profile.db_tls = farfile_core::db::Tls::Off;
    let tunnel = match through {
        Some((worker, settings)) => {
            profile.endpoint = server.far_host.clone();
            profile.port = server.far_port;
            profile.jump = "the-ssh-connection".to_owned();
            Some(tunnel::open(
                worker,
                Arc::new(settings),
                profile.host().to_owned(),
                profile.port(),
            ))
        }
        None => {
            profile.endpoint = server.host.clone();
            profile.port = server.port;
            None
        }
    };
    let mut db = DbTab::new(&egui::Context::default(), server.protocol.database().unwrap(), "");
    let secret = password.to_owned();
    db.connect(move |port| target(&profile, &secret, port), tunnel);
    wait(&mut db, "connecting", |db| {
        db.status != Status::Connecting && !db.busy()
    });
    db
}

/// Polls the tab as frames do, until `done`.
fn wait(db: &mut DbTab, what: &str, done: impl Fn(&DbTab) -> bool) {
    let start = Instant::now();
    loop {
        db.poll();
        if done(db) {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "{what}: still waiting; status {:?}, notice {:?}",
            db.status,
            db.notice
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn settle(db: &mut DbTab, what: &str) {
    wait(db, what, |db| !db.busy());
}

/// The preview on screen runs, as its button does, and goes.
fn confirm(db: &mut DbTab, what: &str) {
    settle(db, what);
    match &db.modal {
        Some(Modal::Preview { statements, .. }) => assert!(!statements.is_empty(), "{what}: nothing to run"),
        Some(Modal::Form { error, .. }) => panic!("{what}: the form says {error:?}"),
        Some(Modal::Document { error, .. }) => panic!("{what}: the document says {error:?}"),
        None => panic!("{what}: no preview; notice {:?}", db.notice),
    }
    db.execute();
    settle(db, what);
    if let Some(Modal::Preview { error, .. }) = &db.modal {
        panic!("{what}: refused: {error:?}");
    }
    assert!(db.modal.is_none(), "{what}: still open");
    assert!(
        !db.notice.as_ref().is_some_and(|(_, bad)| *bad),
        "{what}: {:?}",
        db.notice
    );
}

/// A form filled in and sent, as its button does, then its preview run.
fn fill(db: &mut DbTab, form: Form) {
    let what = format!("{form:?}");
    submit_form(db, form);
    confirm(db, &what);
}

fn admin(db: &mut DbTab, action: Admin, after: super::After) {
    let what = format!("{action:?}");
    db.review(action, what.clone(), after, true);
    confirm(db, &what);
}

fn column(grid: &farfile_core::db::Grid, name: &str) -> usize {
    grid.columns
        .iter()
        .position(|column| column.name == name)
        .unwrap_or_else(|| panic!("no column {name} in {:?}", grid.columns))
}

fn draft(name: &str, data_type: &str, nullable: bool) -> ColumnDraft {
    ColumnDraft {
        name: name.to_owned(),
        data_type: data_type.to_owned(),
        nullable,
        ..ColumnDraft::new()
    }
}

/// Everything an SQL tab does, on a database of its own that it drops.
fn sql_round(db: &mut DbTab, label: &str) {
    let kind = db.kind;
    let postgres = kind == Kind::Postgres;
    assert_eq!(db.status, Status::Ready, "{label}");
    assert!(!db.version.is_empty(), "{label}");
    assert!(!db.databases.is_empty(), "{label}: no databases");

    // A database, from the form.
    let database = unique("ffdesk");
    fill(db, Form::CreateDatabase { name: database.clone() });
    assert!(
        db.databases.iter().any(|node| node.info.name == database),
        "{label}: {database} not listed"
    );

    // A table in it, with a key that counts by itself.
    let schema = postgres.then(|| "public".to_owned());
    let integer = if postgres { "integer" } else { "int" };
    let mut id = draft("id", integer, false);
    id.primary = true;
    id.auto_increment = true;
    fill(
        db,
        Form::CreateTable {
            database: database.clone(),
            schema: schema.clone(),
            name: "people".to_owned(),
            columns: vec![id, draft("name", "varchar(40)", false), draft("score", integer, true)],
        },
    );
    db.toggle_database(&database);
    settle(db, "the tree");
    let node = db.databases.iter().find(|node| node.info.name == database).unwrap();
    let tables = match &node.schemas {
        Some(schemas) => schemas
            .iter()
            .find(|schema| schema.name == "public")
            .and_then(|schema| schema.tables.clone()),
        None => node.tables.clone(),
    };
    assert!(
        tables.unwrap_or_default().iter().any(|table| table.name == "people"),
        "{label}: people not in the tree"
    );
    let people = TableRef {
        database: database.clone(),
        schema: schema.clone(),
        name: "people".to_owned(),
    };
    db.select(people.clone());
    settle(db, "the table");
    let grid = db
        .data
        .grid
        .clone()
        .unwrap_or_else(|| panic!("{label}: no page: {:?}", db.data.error));
    assert!(grid.rows.is_empty());
    let inspection = db.structure.inspection.clone().expect("structure");
    assert_eq!(inspection.columns.len(), 3, "{label}: {:?}", inspection.columns);
    assert!(
        inspection
            .columns
            .iter()
            .any(|column| column.name == "id" && column.primary_key),
        "{label}"
    );
    assert!(!inspection.definition.is_empty(), "{label}: no definition");

    // Two rows added, the key left to the server, a NULL kept apart.
    db.data.edits.added = vec![
        vec![
            Value::Default,
            Value::Text("Ada".to_owned()),
            Value::Text("36".to_owned()),
        ],
        vec![Value::Default, Value::Text("Linus".to_owned()), Value::Null],
    ];
    db.review_edits();
    confirm(db, "rows added");
    let grid = db.data.grid.clone().unwrap();
    assert_eq!(grid.rows.len(), 2, "{label}: {grid:?}");
    let (name, score) = (column(&grid, "name"), column(&grid, "score"));
    let linus = grid
        .rows
        .iter()
        .position(|row| row[name].as_deref() == Some("Linus"))
        .unwrap();
    let ada = grid
        .rows
        .iter()
        .position(|row| row[name].as_deref() == Some("Ada"))
        .unwrap();
    assert_eq!(grid.rows[linus][score], None, "{label}: NULL read as a value");

    // A cell changed and a row deleted, found by their key.
    db.data.edits.cells.insert((linus, score), Value::Text("51".to_owned()));
    db.data.edits.deleted.insert(ada);
    db.review_edits();
    settle(db, "the plan");
    assert!(
        matches!(db.modal, Some(Modal::Preview { danger: true, .. })),
        "{label}: a delete is dangerous"
    );
    confirm(db, "rows changed");
    let grid = db.data.grid.clone().unwrap();
    assert_eq!(grid.rows.len(), 1, "{label}: {grid:?}");
    assert_eq!(grid.rows[0][score].as_deref(), Some("51"), "{label}");

    // Filtered, then sorted.
    db.data.filter = "score > 100".to_owned();
    db.apply_filter();
    settle(db, "filtered");
    assert_eq!(
        db.data.grid.as_ref().unwrap().rows.len(),
        0,
        "{label}: {:?}",
        db.data.error
    );
    db.data.filter.clear();
    db.apply_filter();
    db.sort_by("name");
    settle(db, "sorted");
    assert!(db.data.error.is_none(), "{label}: {:?}", db.data.error);
    assert_eq!(db.data.grid.as_ref().unwrap().rows.len(), 1);

    // The structure's forms.
    fill(
        db,
        Form::AddColumn {
            table: people.clone(),
            column: draft("email", "varchar(80)", true),
        },
    );
    fill(
        db,
        Form::ModifyColumn {
            table: people.clone(),
            original: "score".to_owned(),
            column: draft("points", integer, true),
        },
    );
    fill(
        db,
        Form::AddIndex {
            table: people.clone(),
            name: "people_name".to_owned(),
            columns: vec![("name".to_owned(), true)],
            fields: String::new(),
            unique: true,
        },
    );
    fill(
        db,
        Form::CreateTable {
            database: database.clone(),
            schema: schema.clone(),
            name: "teams".to_owned(),
            columns: vec![
                ColumnDraft {
                    primary: true,
                    ..draft("id", integer, false)
                },
                draft("label", "varchar(20)", true),
            ],
        },
    );
    fill(
        db,
        Form::AddColumn {
            table: people.clone(),
            column: draft("team", integer, true),
        },
    );
    fill(
        db,
        Form::AddForeignKey {
            table: people.clone(),
            name: "people_team".to_owned(),
            columns: vec![("team".to_owned(), true)],
            references: "teams".to_owned(),
            referenced_columns: "id".to_owned(),
            on_delete: "SET NULL".to_owned(),
            on_update: String::new(),
        },
    );
    settle(db, "the structure");
    let inspection = db.structure.inspection.clone().unwrap();
    let names: Vec<&str> = inspection.columns.iter().map(|column| column.name.as_str()).collect();
    assert!(
        names.contains(&"points") && names.contains(&"email") && !names.contains(&"score"),
        "{label}: {names:?}"
    );
    assert!(
        inspection
            .indexes
            .iter()
            .any(|index| index.name == "people_name" && index.unique),
        "{label}"
    );
    assert!(
        inspection.foreign_keys.iter().any(|key| key.name == "people_team"),
        "{label}: {:?}",
        inspection.foreign_keys
    );
    admin(
        db,
        Admin::DropForeignKey {
            table: people.clone(),
            name: "people_team".to_owned(),
        },
        super::After::Table(people.clone()),
    );
    admin(
        db,
        Admin::DropIndex {
            table: people.clone(),
            name: "people_name".to_owned(),
        },
        super::After::Table(people.clone()),
    );

    // Queries: several statements, each its result.
    db.database.clone_from(&database);
    db.run_query("SELECT 1 AS one; SELECT count(*) FROM people; UPDATE people SET points = points + 1");
    settle(db, "queries");
    assert!(db.query.error.is_none(), "{label}: {:?}", db.query.error);
    let results = &db.query.results;
    assert_eq!(results.len(), 3, "{label}: {results:?}");
    assert_eq!(
        results[0].grid.as_ref().unwrap().rows[0][0].as_deref(),
        Some("1"),
        "{label}"
    );
    assert_eq!(
        results[1].grid.as_ref().unwrap().rows[0][0].as_deref(),
        Some("1"),
        "{label}"
    );
    assert_eq!(results[2].affected, Some(1), "{label}");
    db.run_query("SELECT * FROM missing_table");
    settle(db, "a wrong query");
    assert!(db.query.error.is_some(), "{label}: a missing table is an error");

    // A long query, cancelled.
    let sleep = if postgres {
        "SELECT pg_sleep(20)"
    } else {
        "SELECT SLEEP(20)"
    };
    let start = Instant::now();
    db.run_query(sleep);
    std::thread::sleep(Duration::from_millis(800));
    db.cancel_query();
    wait(db, "the cancelled query", |db| !db.query.running);
    assert!(start.elapsed() < Duration::from_secs(10), "{label}: not cancelled");

    // Renamed, emptied, dropped.
    fill(
        db,
        Form::RenameTable {
            table: people.clone(),
            to: "persons".to_owned(),
        },
    );
    assert!(db.selected.is_none(), "{label}: the renamed table is still shown");
    let persons = TableRef {
        name: "persons".to_owned(),
        ..people
    };
    db.select(persons.clone());
    settle(db, "the renamed table");
    assert_eq!(
        db.data.grid.as_ref().map(|grid| grid.rows.len()),
        Some(1),
        "{label}: {:?}",
        db.data.error
    );
    admin(
        db,
        Admin::TruncateTable { table: persons.clone() },
        super::After::Table(persons.clone()),
    );
    assert_eq!(db.data.grid.as_ref().map(|grid| grid.rows.len()), Some(0), "{label}");
    admin(
        db,
        Admin::DropTable { table: persons.clone() },
        super::After::TableGone(persons.clone()),
    );
    assert!(db.selected.is_none());

    // A user: created, given rights, a new password, dropped.
    db.load_users();
    settle(db, "the users");
    assert!(db.users.error.is_none(), "{label}: {:?}", db.users.error);
    assert!(!db.users.list.is_empty(), "{label}: no users");
    let name = unique("ffdesk_user");
    fill(
        db,
        Form::CreateUser {
            name: name.clone(),
            host: String::new(),
            password: "First-pass-1".to_owned(),
            database: String::new(),
        },
    );
    let user = db
        .users
        .list
        .iter()
        .find(|info| info.user.name == name)
        .unwrap_or_else(|| panic!("{label}: {name} not listed"))
        .user
        .clone();
    if kind == Kind::MySql {
        assert_eq!(user.host, "%", "{label}: logs in from anywhere by default");
    }
    let privilege = if postgres { "CONNECT" } else { "SELECT" };
    fill(
        db,
        Form::Privileges {
            user: user.clone(),
            revoke: false,
            names: vec![(privilege.to_owned(), true)],
            scope: Scope::Database,
            database: database.clone(),
            schema: String::new(),
            table: String::new(),
        },
    );
    let looked_at = UserRef {
        database: if postgres {
            database.clone()
        } else {
            user.database.clone()
        },
        ..user.clone()
    };
    db.select_user(looked_at);
    settle(db, "the privileges");
    assert!(db.users.error.is_none(), "{label}: {:?}", db.users.error);
    assert!(
        db.users
            .privileges
            .iter()
            .any(|line| line.to_uppercase().contains(privilege)),
        "{label}: {:?}",
        db.users.privileges
    );
    fill(
        db,
        Form::SetPassword {
            user: user.clone(),
            password: "Second-pass-2".to_owned(),
        },
    );
    fill(
        db,
        Form::Privileges {
            user: user.clone(),
            revoke: true,
            names: vec![(privilege.to_owned(), true)],
            scope: Scope::Database,
            database: database.clone(),
            schema: String::new(),
            table: String::new(),
        },
    );
    admin(db, Admin::DropUser { user }, super::After::Users);
    assert!(
        !db.users.list.iter().any(|info| info.user.name == name),
        "{label}: {name} still listed"
    );

    admin(
        db,
        Admin::DropDatabase { name: database.clone() },
        super::After::Databases,
    );
    assert!(
        !db.databases.iter().any(|node| node.info.name == database),
        "{label}: {database} still listed"
    );
}

/// Everything a MongoDB tab does, on a database of its own that it drops.
fn mongo_round(db: &mut DbTab, label: &str) {
    assert_eq!(db.status, Status::Ready, "{label}");
    let database = unique("ffdesk");
    fill(
        db,
        Form::CreateTable {
            database: database.clone(),
            schema: None,
            name: "people".to_owned(),
            columns: Vec::new(),
        },
    );
    db.refresh_databases();
    settle(db, "the databases");
    db.toggle_database(&database);
    settle(db, "the tree");
    let node = db
        .databases
        .iter()
        .find(|node| node.info.name == database)
        .unwrap_or_else(|| panic!("{label}: {database}"));
    assert!(
        node.tables
            .as_ref()
            .is_some_and(|tables| tables.iter().any(|table| table.name == "people")),
        "{label}"
    );
    let people = TableRef::new(&database, "people");
    db.select(people.clone());
    settle(db, "the collection");
    assert!(
        db.data.error.is_none() && db.data.documents.is_empty(),
        "{label}: {:?}",
        db.data.error
    );

    // Documents typed in the shell's style.
    for text in [
        "{name: 'Ada', age: 36}",
        "{name: 'Linus', age: NumberLong(51), tags: ['kernel']}",
    ] {
        submit_document(db, None, text.to_owned());
        confirm(db, text);
    }
    assert_eq!(db.data.documents.len(), 2, "{label}: {:?}", db.data.documents);
    submit_document(db, None, "{name: ".to_owned());
    assert!(
        matches!(db.modal, Some(Modal::Document { error: Some(_), .. })),
        "{label}: a broken document is refused"
    );
    db.modal = None;

    // Filtered, then one replaced and one deleted by their _id.
    db.data.filter = "{age: {$gt: 40}}".to_owned();
    db.apply_filter();
    settle(db, "filtered");
    assert_eq!(db.data.documents.len(), 1, "{label}: {:?}", db.data.error);
    db.data.filter.clear();
    db.apply_filter();
    settle(db, "unfiltered");
    let ada = db.data.documents.iter().position(|text| text.contains("Ada")).unwrap();
    let id = db.document_id(ada).expect("_id");
    submit_document(
        db,
        Some(ada),
        format!("{{\"_id\": {id}, \"name\": \"Ada\", \"age\": 37}}"),
    );
    confirm(db, "replaced");
    assert!(
        db.data.documents.iter().any(|text| text.contains("37")),
        "{label}: {:?}",
        db.data.documents
    );
    let linus = db
        .data
        .documents
        .iter()
        .position(|text| text.contains("Linus"))
        .unwrap();
    let id = db.document_id(linus).unwrap();
    db.review_documents(vec![DocumentChange::Delete { id }], "delete".to_owned(), true);
    confirm(db, "deleted");
    assert_eq!(db.data.documents.len(), 1, "{label}");

    // An index, from the fields typed.
    fill(
        db,
        Form::AddIndex {
            table: people.clone(),
            name: String::new(),
            columns: Vec::new(),
            fields: "name, -age".to_owned(),
            unique: false,
        },
    );
    settle(db, "the structure");
    let inspection = db.structure.inspection.clone().unwrap();
    assert!(inspection.indexes.len() >= 2, "{label}: {:?}", inspection.indexes);

    // The shell's commands.
    db.database.clone_from(&database);
    db.run_query("db.people.countDocuments({})");
    settle(db, "a count");
    assert!(db.query.error.is_none(), "{label}: {:?}", db.query.error);
    db.run_query("db.people.find({name: 'Ada'}).limit(5)");
    settle(db, "a find");
    assert!(db.query.error.is_none(), "{label}: {:?}", db.query.error);
    assert_eq!(
        db.query.results.first().map(|outcome| outcome.documents.len()),
        Some(1),
        "{label}"
    );

    // A user of this database, given a role, dropped.
    let name = unique("ffdesk_user");
    fill(
        db,
        Form::CreateUser {
            name: name.clone(),
            host: String::new(),
            password: "First-pass-1".to_owned(),
            database: database.clone(),
        },
    );
    let user = db
        .users
        .list
        .iter()
        .find(|info| info.user.name == name)
        .unwrap_or_else(|| panic!("{label}: {name} not listed"))
        .user
        .clone();
    fill(
        db,
        Form::Privileges {
            user: user.clone(),
            revoke: false,
            names: vec![("read".to_owned(), true)],
            scope: Scope::Database,
            database: database.clone(),
            schema: String::new(),
            table: String::new(),
        },
    );
    db.select_user(user.clone());
    settle(db, "the roles");
    assert!(
        db.users.privileges.iter().any(|role| role.contains("read")),
        "{label}: {:?}",
        db.users.privileges
    );
    admin(db, Admin::DropUser { user }, super::After::Users);

    // Refused by the server: the preview stays, with what it said.
    let nobody = Admin::Grant {
        user: UserRef {
            name: "nobody-at-all".to_owned(),
            ..UserRef::default()
        },
        privileges: vec!["read".to_owned()],
        on: GrantTarget::Database(database.clone()),
    };
    db.review(nobody, "grant".to_owned(), super::After::Users, false);
    settle(db, "a grant to nobody");
    db.execute();
    settle(db, "a grant to nobody");
    assert!(
        matches!(
            &db.modal,
            Some(Modal::Preview {
                error: Some(_),
                running: false,
                ..
            })
        ),
        "{label}: a refusal is shown in the preview"
    );
    db.modal = None;

    admin(
        db,
        Admin::DropDatabase { name: database.clone() },
        super::After::Databases,
    );
    assert!(!db.databases.iter().any(|node| node.info.name == database), "{label}");
}

fn rounds(name: &str, protocol: Protocol) {
    let Some(server) = server(name, protocol) else {
        panic!("S3V_TEST_DB with {name}=…");
    };
    let round = |db: &mut DbTab, label: &str| {
        if protocol == Protocol::Mongo {
            mongo_round(db, label);
        } else {
            sql_round(db, label);
        }
    };
    let mut direct = open(&server, None, &server.password);
    round(&mut direct, name);

    let settings = ssh().expect("S3V_TEST_DB_SSH=user:password@host:port");
    let (worker, _events) = Worker::new(egui::Context::default());
    let mut tunneled = open(&server, Some((&worker, settings)), &server.password);
    round(&mut tunneled, &format!("{name} through SSH"));
}

#[test]
#[ignore]
fn live_db_mysql_directly_and_through_the_tunnel() {
    rounds("mysql", Protocol::MySql);
}

#[test]
#[ignore]
fn live_db_mariadb_directly_and_through_the_tunnel() {
    rounds("mariadb", Protocol::MySql);
}

#[test]
#[ignore]
fn live_db_postgres_directly_and_through_the_tunnel() {
    rounds("postgres", Protocol::Postgres);
}

#[test]
#[ignore]
fn live_db_mongo_directly_and_through_the_tunnel() {
    rounds("mongo", Protocol::Mongo);
}

/// What goes wrong says what it is, and never hangs.
#[test]
#[ignore]
fn live_db_failures_are_told() {
    let (worker, _events) = Worker::new(egui::Context::default());
    for (name, protocol) in [
        ("mysql", Protocol::MySql),
        ("postgres", Protocol::Postgres),
        ("mongo", Protocol::Mongo),
    ] {
        let Some(server) = server(name, protocol) else { continue };
        let refused = open(&server, None, "wrong-password");
        assert!(
            matches!(refused.status, Status::Failed(_)),
            "{name}: {:?}",
            refused.status
        );
        println!("{name}, a wrong password: {:?}", refused.status);

        let mut far = Server { port: 1, ..server };
        let unreachable = open(&far, None, "x");
        assert!(
            matches!(unreachable.status, Status::Failed(_)),
            "{name}: {:?}",
            unreachable.status
        );
        println!("{name}, nobody listening: {:?}", unreachable.status);

        let mut wrong_ssh = ssh().unwrap();
        wrong_ssh.secret = "not-the-password".to_owned();
        let no_tunnel = open(&far, Some((&worker, wrong_ssh)), "x");
        assert!(
            matches!(no_tunnel.status, Status::Failed(_)),
            "{name}: {:?}",
            no_tunnel.status
        );
        println!("{name}, the SSH server refuses: {:?}", no_tunnel.status);

        far.far_host = "nowhere.invalid".to_owned();
        let behind = open(&far, Some((&worker, ssh().unwrap())), "x");
        assert!(
            matches!(behind.status, Status::Failed(_)),
            "{name}: {:?}",
            behind.status
        );
        println!("{name}, the SSH server cannot reach it: {:?}", behind.status);
    }
}
