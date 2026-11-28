//! The database client against real servers, directly and through an SSH
//! tunnel. Ignored unless run on purpose, with throwaway containers on one
//! Docker network (see each test for its variables):
//!
//! ```sh
//! docker network create ffdb-net
//! docker run -d --name ffdb-mysql --network ffdb-net -p 127.0.0.1:19501:3306 -e MYSQL_ROOT_PASSWORD=rootpw mysql:8
//! docker run -d --name ffdb-mariadb --network ffdb-net -p 127.0.0.1:19502:3306 -e MARIADB_ROOT_PASSWORD=rootpw mariadb:11
//! docker run -d --name ffdb-postgres --network ffdb-net -p 127.0.0.1:19503:5432 -e POSTGRES_PASSWORD=rootpw postgres:17
//! docker run -d --name ffdb-mongo --network ffdb-net -p 127.0.0.1:19504:27017 \
//!   -e MONGO_INITDB_ROOT_USERNAME=root -e MONGO_INITDB_ROOT_PASSWORD=rootpw mongo:8
//! docker run -d --name ffdb-ssh --network ffdb-net -p 127.0.0.1:19505:2222 -e PASSWORD_ACCESS=true \
//!   -e USER_NAME=dev -e USER_PASSWORD=devpass123 linuxserver/openssh-server
//! # then allow tunnels in /config/sshd/sshd_config (AllowTcpForwarding yes) and restart sshd
//! S3V_TEST_DB="mysql=root:rootpw@127.0.0.1:19501/ffdb-mysql:3306,mariadb=root:rootpw@127.0.0.1:19502/ffdb-mariadb:3306,\
//! postgres=postgres:rootpw@127.0.0.1:19503/ffdb-postgres:5432,mongo=root:rootpw@127.0.0.1:19504/ffdb-mongo:27017" \
//! S3V_TEST_DB_SSH="dev:devpass123@127.0.0.1:19505" cargo test --features db-ring -- --ignored live_
//! ```
//!
//! Each entry of `S3V_TEST_DB` is `kind=user:password@host:port/host:port
//! seen from the SSH server`.

use std::sync::Arc;
use std::time::{Duration, Instant};

use super::*;

fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// The direct target and the one through the tunnel of a kind of server.
fn targets(name: &str, kind: Kind) -> Option<(Target, Target)> {
    let spec = std::env::var("S3V_TEST_DB").ok()?;
    let entry = spec.split(',').find_map(|entry| entry.trim().strip_prefix(&format!("{name}=")))?;
    let (credentials, rest) = entry.rsplit_once('@')?;
    let (user, password) = credentials.split_once(':')?;
    let (here, there) = rest.split_once('/')?;
    let (host, port) = here.rsplit_once(':')?;
    let (far_host, far_port) = there.rsplit_once(':')?;
    let direct = Target {
        kind: Some(kind),
        host: host.to_owned(),
        port: port.parse().ok()?,
        user: user.to_owned(),
        password: password.to_owned(),
        tls: Tls::Off,
        ..Target::default()
    };
    let ssh = std::env::var("S3V_TEST_DB_SSH").ok()?;
    let (ssh_credentials, ssh_address) = ssh.rsplit_once('@')?;
    let (ssh_user, ssh_password) = ssh_credentials.split_once(':')?;
    let (ssh_host, ssh_port) = ssh_address.rsplit_once(':')?;
    let tunneled = Target {
        host: far_host.to_owned(),
        port: far_port.parse().ok()?,
        via: Some(crate::ssh::Target {
            host: ssh_host.to_owned(),
            port: ssh_port.parse().ok()?,
            user: ssh_user.to_owned(),
            password: ssh_password.to_owned(),
            ..crate::ssh::Target::default()
        }),
        ..direct.clone()
    };
    Some((direct, tunneled))
}

fn unique(prefix: &str) -> String {
    format!("{prefix}_{}", &crate::doc::new_device_id()[..8])
}

fn run(session: &Session, action: &Admin) -> Vec<Outcome> {
    let plan = session.plan_admin(action).unwrap_or_else(|error| panic!("{action:?}: {error}"));
    session.execute(&plan).unwrap_or_else(|error| panic!("{plan:?}: {error}"))
}

/// Everything an SQL server does for the apps, on a database of its own.
fn sql_round(target: &Target, label: &str) {
    let kind = target.kind.unwrap();
    let session = connect(target, provider()).unwrap_or_else(|error| panic!("{label}: {error}"));
    assert!(!session.version().is_empty(), "{label}");
    if target.via.is_some() {
        assert!(session.host_key().unwrap().starts_with("SHA256:"), "{label}");
    }
    let database = unique("ffdb");
    run(&session, &Admin::CreateDatabase { name: database.clone() });
    assert!(session.databases().unwrap().iter().any(|info| info.name == database), "{label}");

    let items = TableRef::new(&database, "items");
    run(
        &session,
        &Admin::CreateTable {
            table: items.clone(),
            columns: vec![
                ColumnDef {
                    name: "id".to_owned(),
                    data_type: "integer".to_owned(),
                    nullable: false,
                    auto_increment: true,
                    ..ColumnDef::default()
                },
                ColumnDef {
                    name: "label".to_owned(),
                    data_type: "varchar(80)".to_owned(),
                    nullable: false,
                    comment: Some("shown to clients".to_owned()),
                    ..ColumnDef::default()
                },
                ColumnDef {
                    name: "note".to_owned(),
                    data_type: "text".to_owned(),
                    nullable: true,
                    ..ColumnDef::default()
                },
            ],
            primary_key: vec!["id".to_owned()],
        },
    );
    let columns = session.columns(&items).unwrap();
    assert!(columns[0].primary_key && columns[0].auto_increment, "{label}: {columns:?}");
    assert_eq!(columns[1].comment, "shown to clients", "{label}");

    // Rows in, with values that must come back exactly.
    let hostile = vec![
        ("it's".to_owned(), None),
        ("C:\\temp\\new".to_owned(), Some(String::new())),
        ("日本 😀".to_owned(), Some("x'); DROP TABLE items; --".to_owned())),
    ];
    let inserts: Vec<Change> = hostile
        .iter()
        .map(|(label, note)| Change::Insert {
            values: vec![
                ("label".to_owned(), Cell::Text(label.clone())),
                ("note".to_owned(), note.clone().map_or(Cell::Null, Cell::Text)),
            ],
        })
        .collect();
    session.execute(&session.plan(&items, &inserts).unwrap()).unwrap();
    let grid = session.browse(&items, &Browse::default()).unwrap();
    assert_eq!(grid.rows.len(), 3, "{label}");
    assert!(grid.columns[0].primary_key, "{label}");
    for (row, (label_value, note)) in grid.rows.iter().zip(&hostile) {
        assert_eq!(row[1].as_deref(), Some(label_value.as_str()), "{label}");
        assert_eq!(row[2], *note, "{label}: NULL and empty stay apart");
    }

    // A change and a removal, found by the key.
    let first = grid.rows[0][0].clone().unwrap();
    let second = grid.rows[1][0].clone().unwrap();
    let plan = session
        .plan(
            &items,
            &[
                Change::Update {
                    key: vec![("id".to_owned(), Cell::Text(first.clone()))],
                    set: vec![("note".to_owned(), Cell::Text("edited".to_owned()))],
                },
                Change::Delete {
                    key: vec![("id".to_owned(), Cell::Text(second))],
                },
            ],
        )
        .unwrap();
    let outcomes = session.execute(&plan).unwrap();
    assert_eq!(outcomes.iter().map(|outcome| outcome.affected).collect::<Vec<_>>(), vec![Some(1), Some(1)], "{label}");
    let grid = session
        .browse(
            &items,
            &Browse {
                filter: "note = 'edited'".to_owned(),
                ..Browse::default()
            },
        )
        .unwrap();
    assert_eq!(grid.rows.len(), 1, "{label}");
    assert_eq!(grid.rows[0][0].as_deref(), Some(first.as_str()));

    // A failure in a transaction leaves nothing behind.
    let mut bad = session
        .plan(
            &items,
            &[Change::Insert {
                values: vec![("label".to_owned(), Cell::Text("kept?".to_owned()))],
            }],
        )
        .unwrap();
    bad.push(Statement {
        text: "INSERT INTO nowhere VALUES (1)".to_owned(),
        database: database.clone(),
        transactional: true,
    });
    assert!(matches!(session.execute(&bad), Err(DbError::Statement { .. })), "{label}");
    let count = session.query(&database, "SELECT count(*) FROM items", 0).unwrap();
    assert_eq!(count[0].grid.as_ref().unwrap().rows[0][0].as_deref(), Some("2"), "{label}: rolled back");

    // Several statements at once, and an error with its code.
    let outcomes = session
        .query(&database, "SELECT 1 AS one; SELECT label FROM items ORDER BY id; UPDATE items SET note = note", 0)
        .unwrap();
    assert_eq!(outcomes.len(), 3, "{label}: {outcomes:?}");
    assert_eq!(outcomes[1].grid.as_ref().unwrap().rows.len(), 2, "{label}");
    assert!(outcomes[2].affected.is_some(), "{label}");
    match session.query(&database, "SELECT * FROM missing_table", 0) {
        Err(DbError::Statement { code, .. }) => assert!(!code.is_empty(), "{label}"),
        other => panic!("{label}: {other:?}"),
    }

    // Structure: a column added and renamed, an index, a foreign key.
    run(
        &session,
        &Admin::AlterTable {
            table: items.clone(),
            operations: vec![
                AlterOp::AddColumn(ColumnDef {
                    name: "price".to_owned(),
                    data_type: "numeric(10,2)".to_owned(),
                    nullable: true,
                    default: Some("0".to_owned()),
                    ..ColumnDef::default()
                }),
                AlterOp::ModifyColumn {
                    name: "label".to_owned(),
                    column: ColumnDef {
                        name: "title".to_owned(),
                        data_type: "varchar(120)".to_owned(),
                        nullable: false,
                        ..ColumnDef::default()
                    },
                },
            ],
        },
    );
    let names: Vec<String> = session.columns(&items).unwrap().into_iter().map(|column| column.name).collect();
    assert_eq!(names, vec!["id", "title", "note", "price"], "{label}");
    run(
        &session,
        &Admin::CreateIndex {
            table: items.clone(),
            index: IndexDef {
                name: "by_title".to_owned(),
                columns: vec!["title".to_owned()],
                unique: true,
            },
        },
    );
    let indexes = session.indexes(&items).unwrap();
    assert!(indexes.iter().any(|index| index.name == "by_title" && index.unique), "{label}: {indexes:?}");
    assert!(indexes.iter().any(|index| index.primary), "{label}");
    let lines = TableRef::new(&database, "lines");
    run(
        &session,
        &Admin::CreateTable {
            table: lines.clone(),
            columns: vec![
                ColumnDef {
                    name: "item".to_owned(),
                    data_type: "integer".to_owned(),
                    nullable: false,
                    ..ColumnDef::default()
                },
                ColumnDef {
                    name: "qty".to_owned(),
                    data_type: "integer".to_owned(),
                    nullable: true,
                    ..ColumnDef::default()
                },
            ],
            primary_key: Vec::new(),
        },
    );
    run(
        &session,
        &Admin::AddForeignKey {
            table: lines.clone(),
            key: ForeignKeyDef {
                name: "fk_item".to_owned(),
                columns: vec!["item".to_owned()],
                references: items.clone(),
                referenced_columns: vec!["id".to_owned()],
                on_delete: "cascade".to_owned(),
                on_update: String::new(),
            },
        },
    );
    let keys = session.foreign_keys(&lines).unwrap();
    assert_eq!(keys.len(), 1, "{label}");
    assert_eq!(keys[0].references.name, "items", "{label}");
    assert_eq!(keys[0].on_delete, "CASCADE", "{label}");
    // A table without a key cannot be edited, and says so.
    let refused = session.plan(
        &lines,
        &[Change::Delete {
            key: vec![("item".to_owned(), Cell::Text("1".to_owned()))],
        }],
    );
    assert!(matches!(refused, Err(DbError::Refused(ref why)) if why.contains("primary key")), "{label}");
    let definition = session.definition(&items).unwrap();
    assert!(definition.contains("CREATE TABLE") && definition.contains("title"), "{label}: {definition}");
    let tables = session.tables(&database, None).unwrap();
    assert_eq!(tables.iter().map(|table| table.name.as_str()).collect::<Vec<_>>(), vec!["items", "lines"], "{label}");

    // A user, granted, logging in with its password.
    let user = UserRef {
        name: unique("ffdb_user"),
        host: "%".to_owned(),
        database: String::new(),
    };
    let password = "p'w\\d \"x\"".to_owned();
    run(&session, &Admin::CreateUser { user: user.clone(), password: password.clone() });
    let on = match kind {
        Kind::Postgres => GrantTarget::Schema {
            database: database.clone(),
            schema: "public".to_owned(),
        },
        _ => GrantTarget::Database(database.clone()),
    };
    run(
        &session,
        &Admin::Grant {
            user: user.clone(),
            privileges: vec!["SELECT".to_owned(), "USAGE".to_owned()]
                .into_iter()
                .filter(|privilege| kind == Kind::Postgres || privilege != "USAGE")
                .collect(),
            on,
        },
    );
    if kind == Kind::Postgres {
        run(
            &session,
            &Admin::Grant {
                user: user.clone(),
                privileges: vec!["CONNECT".to_owned()],
                on: GrantTarget::Database(database.clone()),
            },
        );
    }
    assert!(session.users().unwrap().iter().any(|info| info.user.name == user.name), "{label}");
    let privileges = session
        .privileges(&UserRef {
            database: database.clone(),
            ..user.clone()
        })
        .unwrap();
    assert!(privileges.iter().any(|line| line.contains("SELECT")), "{label}: {privileges:?}");
    let as_user = Target {
        user: user.name.clone(),
        password: password.clone(),
        database: database.clone(),
        ..target.clone()
    };
    let theirs = connect(&as_user, provider()).unwrap_or_else(|error| panic!("{label}: the new user logs in: {error}"));
    let seen = theirs.query(&database, "SELECT count(*) FROM items", 0).unwrap();
    assert_eq!(seen[0].grid.as_ref().unwrap().rows[0][0].as_deref(), Some("2"), "{label}");
    drop(theirs);

    // Export, then everything goes.
    let grid = session.browse(&items, &Browse::default()).unwrap();
    assert!(export::csv(&grid).starts_with("id,title,note,price\r\n"), "{label}");
    assert!(export::json(&grid).contains("\"title\""), "{label}");
    drop(session);
    // PostgreSQL drops a database nobody is connected to, and a role once
    // nothing is granted to it any more.
    let session = connect(target, provider()).unwrap();
    run(&session, &Admin::DropDatabase { name: database.clone() });
    assert!(!session.databases().unwrap().iter().any(|info| info.name == database), "{label}");
    run(&session, &Admin::DropUser { user: user.clone() });
    assert!(!session.users().unwrap().iter().any(|info| info.user.name == user.name), "{label}");
}

#[test]
#[ignore]
fn live_mysql_directly_and_through_a_tunnel() {
    let (direct, tunneled) = targets("mysql", Kind::MySql).expect("S3V_TEST_DB with mysql=…");
    sql_round(&direct, "mysql");
    sql_round(&tunneled, "mysql through SSH");
}

#[test]
#[ignore]
fn live_mariadb_directly_and_through_a_tunnel() {
    let (direct, tunneled) = targets("mariadb", Kind::MySql).expect("S3V_TEST_DB with mariadb=…");
    sql_round(&direct, "mariadb");
    sql_round(&tunneled, "mariadb through SSH");
}

#[test]
#[ignore]
fn live_postgres_directly_and_through_a_tunnel() {
    let (direct, tunneled) = targets("postgres", Kind::Postgres).expect("S3V_TEST_DB with postgres=…");
    sql_round(&direct, "postgres");
    sql_round(&tunneled, "postgres through SSH");
}

/// A long query stops when cancelled from another thread.
#[test]
#[ignore]
fn live_queries_can_be_cancelled() {
    for (name, kind, sleep) in [
        ("postgres", Kind::Postgres, "SELECT pg_sleep(20)"),
        ("mysql", Kind::MySql, "SELECT SLEEP(20)"),
    ] {
        let Some((direct, _)) = targets(name, kind) else { continue };
        let session = Arc::new(connect(&direct, provider()).unwrap());
        let worker = session.clone();
        let start = Instant::now();
        let running = std::thread::spawn(move || worker.query("", sleep, 0));
        std::thread::sleep(Duration::from_millis(800));
        session.cancel().unwrap();
        let result = running.join().unwrap();
        assert!(start.elapsed() < Duration::from_secs(10), "{name}: {result:?}");
    }
}

#[test]
#[ignore]
fn live_mongo_directly_and_through_a_tunnel() {
    let (direct, tunneled) = targets("mongo", Kind::Mongo).expect("S3V_TEST_DB with mongo=…");
    for (target, label) in [(direct, "mongo"), (tunneled, "mongo through SSH")] {
        let session = connect(&target, provider()).unwrap_or_else(|error| panic!("{label}: {error}"));
        assert!(!session.version().is_empty(), "{label}");
        let database = unique("ffdb");
        let items = TableRef::new(&database, "items");
        run(&session, &Admin::CreateTable { table: items.clone(), columns: Vec::new(), primary_key: Vec::new() });
        let plan = session
            .plan_documents(
                &items,
                &[
                    DocumentChange::Insert {
                        document: "{_id: 1, item: 'pen', qty: NumberLong(5), tags: ['a', 'b']}".to_owned(),
                    },
                    DocumentChange::Insert {
                        document: "{_id: 2, item: \"it's\", qty: 1, at: ISODate('2024-01-31T10:00:00Z')}".to_owned(),
                    },
                ],
            )
            .unwrap();
        session.execute(&plan).unwrap();
        assert!(session.databases().unwrap().iter().any(|info| info.name == database), "{label}");
        let tables = session.tables(&database, None).unwrap();
        assert_eq!(tables[0].name, "items");
        let grid = session.browse(&items, &Browse::default()).unwrap();
        assert_eq!(grid.rows.len(), 2, "{label}");
        assert_eq!(grid.columns[0].name, "_id");
        let documents = session
            .find(
                &items,
                &Find {
                    filter: "{qty: {$gt: 2}}".to_owned(),
                    ..Find::default()
                },
            )
            .unwrap();
        assert_eq!(documents.len(), 1, "{label}");
        assert!(documents[0].contains("NumberLong(5)"), "{label}: the long stays a long: {}", documents[0]);
        let outcomes = session
            .query(&database, "db.items.find({qty: {$lt: 10}}).sort({_id: -1}).limit(1)", 0)
            .unwrap();
        assert_eq!(outcomes[0].grid.as_ref().unwrap().rows[0][0].as_deref(), Some("2"), "{label}");
        let count = session.query(&database, "db.items.countDocuments({})", 0).unwrap();
        assert_eq!(count[0].documents, vec!["2"], "{label}");
        let edited = documents[0].replace("\"pen\"", "\"ink\"");
        let plan = session
            .plan_documents(
                &items,
                &[
                    DocumentChange::Replace {
                        id: "1".to_owned(),
                        document: edited,
                    },
                    DocumentChange::Delete { id: "2".to_owned() },
                ],
            )
            .unwrap();
        session.execute(&plan).unwrap();
        let left = session.find(&items, &Find::default()).unwrap();
        assert_eq!(left.len(), 1, "{label}");
        assert!(left[0].contains("ink") && left[0].contains("NumberLong(5)"), "{label}: {}", left[0]);
        run(
            &session,
            &Admin::CreateIndex {
                table: items.clone(),
                index: IndexDef {
                    name: "by_item".to_owned(),
                    columns: vec!["item".to_owned(), "-qty".to_owned()],
                    unique: false,
                },
            },
        );
        let indexes = session.indexes(&items).unwrap();
        assert!(indexes.iter().any(|index| index.name == "by_item" && index.columns == ["item", "-qty"]), "{label}");
        assert!(session.definition(&items).unwrap().contains("by_item"), "{label}");
        let fields: Vec<String> = session.columns(&items).unwrap().into_iter().map(|column| column.name).collect();
        assert_eq!(fields, vec!["_id", "item", "qty", "tags"], "{label}");

        let user = UserRef {
            name: unique("ffdb_user"),
            host: String::new(),
            database: database.clone(),
        };
        run(&session, &Admin::CreateUser { user: user.clone(), password: "p'w\"d".to_owned() });
        run(
            &session,
            &Admin::Grant {
                user: user.clone(),
                privileges: vec!["readWrite".to_owned()],
                on: GrantTarget::Database(database.clone()),
            },
        );
        let users = session.users().unwrap();
        assert!(
            users
                .iter()
                .any(|info| info.user.name == user.name && info.roles.contains(&format!("readWrite@{database}"))),
            "{label}: {users:?}"
        );
        assert!(session.privileges(&user).unwrap().iter().any(|line| line.contains("readWrite")), "{label}");
        let as_user = Target {
            user: user.name.clone(),
            password: "p'w\"d".to_owned(),
            database: database.clone(),
            ..target.clone()
        };
        let theirs = connect(&as_user, provider()).unwrap_or_else(|error| panic!("{label}: the new user logs in: {error}"));
        assert_eq!(theirs.find(&items, &Find::default()).unwrap().len(), 1, "{label}");
        drop(theirs);
        run(&session, &Admin::DropUser { user });
        run(&session, &Admin::DropDatabase { name: database.clone() });
        assert!(!session.databases().unwrap().iter().any(|info| info.name == database), "{label}");
    }
}

/// A wrong password and a host that is not there say what they are.
#[test]
#[ignore]
fn live_failures_are_told_apart() {
    for (name, kind) in [("mysql", Kind::MySql), ("postgres", Kind::Postgres), ("mongo", Kind::Mongo)] {
        let Some((direct, tunneled)) = targets(name, kind) else { continue };
        let wrong = Target {
            password: "wrong".to_owned(),
            ..direct.clone()
        };
        assert!(matches!(connect(&wrong, provider()), Err(DbError::AuthRefused(_))), "{name}");
        let nowhere = Target {
            host: "127.0.0.1".to_owned(),
            port: 1,
            ..direct.clone()
        };
        assert!(matches!(connect(&nowhere, provider()), Err(DbError::Unreachable(_))), "{name}");
        let far = Target {
            host: "no-such-host.invalid".to_owned(),
            ..tunneled
        };
        assert!(matches!(connect(&far, provider()), Err(DbError::TunnelRefused(_))), "{name}");
    }
}
