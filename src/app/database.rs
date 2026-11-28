//! Database tabs in the app: connecting them when first shown (through the
//! tunnel of their SSH connection when they name one), connecting again,
//! exporting a page or a result, and reading what their sessions sent back
//! once a frame (see `crate::database`).

use std::path::PathBuf;
use std::sync::Arc;

use super::{App, is_dev};
use crate::database::{DbTab, Status, View};
use crate::dev;
use crate::profiles::{Panes, Protocol};
use crate::storage::ssh::SshSettings;
use crate::ui::database::DbAction;

impl App {
    /// A database tab's own state, for a freshly built tab.
    pub(super) fn attach_database(&self, tab: &mut crate::tabs::Tab) {
        let Some(kind) = tab.protocol.database() else { return };
        let database = self
            .profiles
            .iter()
            .find(|profile| profile.id == tab.profile_id)
            .map(|profile| profile.initial_path.clone())
            .unwrap_or_default();
        // MongoDB's own database is where users log in, not where to look.
        let database = if kind == farfile_core::db::Kind::Mongo {
            String::new()
        } else {
            database
        };
        tab.database = Some(Box::new(DbTab::new(&self.worker.ctx(), kind, &database)));
        tab.panes = Panes::Database;
    }

    /// Connects the database tab at `index`, through its SSH connection's
    /// tunnel when it names one.
    pub(super) fn connect_database(&mut self, index: usize) {
        let Some(tab) = self.tabs.get(index) else { return };
        let Some(profile) = self
            .profiles
            .iter()
            .find(|profile| profile.id == tab.profile_id)
            .cloned()
        else {
            if let Some(db) = self.tabs.get_mut(index).and_then(|tab| tab.database.as_mut()) {
                db.status = Status::Failed(tr!("Cette connexion n'existe plus.").to_owned());
            }
            return;
        };
        let secret = self.profile_secret(&profile);
        let tunnel = match profile.jump.trim() {
            "" => None,
            via => match self.database_tunnel(via) {
                Ok(settings) => {
                    let host = match profile.endpoint.trim() {
                        "" => "127.0.0.1".to_owned(),
                        _ => profile.host().to_owned(),
                    };
                    Some(crate::database::tunnel::open(
                        &self.worker,
                        settings,
                        host,
                        profile.port(),
                    ))
                }
                Err(why) => {
                    if let Some(db) = self.tabs.get_mut(index).and_then(|tab| tab.database.as_mut()) {
                        db.status = Status::Failed(why);
                    }
                    return;
                }
            },
        };
        let Some(db) = self.tabs.get_mut(index).and_then(|tab| tab.database.as_mut()) else {
            return;
        };
        db.connect(move |port| crate::database::target(&profile, &secret, port), tunnel);
    }

    /// The SSH settings of the connection a database is reached through.
    fn database_tunnel(&self, id: &str) -> Result<Arc<SshSettings>, String> {
        let Some(via) = self.profiles.iter().find(|profile| profile.id == id) else {
            return Err(tr!("La connexion SSH de ce tunnel n'existe plus : modifiez la connexion.").to_owned());
        };
        if via.protocol != Protocol::Sftp {
            return Err(tr!("Le tunnel doit passer par une connexion SFTP (SSH).").to_owned());
        }
        let secret = self.profile_secret(via);
        // The throwaway connections of tests trust any host and record none.
        let known_hosts = if is_dev(&via.id) || dev::active() {
            None
        } else {
            Some(crate::profiles::known_hosts_path().unwrap_or_else(|| PathBuf::from("known_hosts")))
        };
        Ok(Arc::new(self.ssh_settings(via, &secret, known_hosts)))
    }

    /// Connects what the database tabs on screen have not connected yet.
    pub(super) fn start_databases(&mut self) {
        for side in crate::tabs::Side::BOTH {
            let Some(index) = self.shown_index(side) else { continue };
            let idle = self.tabs[index]
                .database
                .as_ref()
                .is_some_and(|db| db.status == Status::Idle);
            if idle {
                self.connect_database(index);
            }
        }
    }

    pub(super) fn apply_database(&mut self, action: DbAction, now: f64) {
        match action {
            DbAction::Reconnect(id) => {
                let Some(index) = self.tabs.iter().position(|tab| tab.id == id) else {
                    return;
                };
                let protocol = self.tabs[index].protocol;
                let view = self.tabs[index].database.as_ref().map(|db| db.view).unwrap_or_default();
                if let Some(kind) = protocol.database() {
                    let database = self.tabs[index]
                        .database
                        .as_ref()
                        .map(|db| db.database.clone())
                        .unwrap_or_default();
                    let mut fresh = DbTab::new(&self.worker.ctx(), kind, &database);
                    fresh.view = view;
                    self.tabs[index].database = Some(Box::new(fresh));
                    self.connect_database(index);
                }
            }
            DbAction::Export { tab, result, json } => self.export_database(tab, result, json, now),
        }
    }

    fn export_database(&mut self, tab: u64, result: Option<usize>, json: bool, now: f64) {
        let Some(db) = self
            .tabs
            .iter()
            .find(|candidate| candidate.id == tab)
            .and_then(|tab| tab.database.as_ref())
        else {
            return;
        };
        let grid = match result {
            Some(index) => db.query.results.get(index).and_then(|outcome| outcome.grid.clone()),
            None => db.data.grid.clone(),
        };
        let text = match (&grid, result) {
            (Some(grid), _) if json => farfile_core::db::export::json(grid),
            (Some(grid), _) => farfile_core::db::export::csv(grid),
            // A page of documents is JSON already.
            (None, None) if !db.data.documents.is_empty() => format!("[\n{}\n]", db.data.documents.join(",\n")),
            _ => return,
        };
        let name = db
            .data
            .table
            .as_ref()
            .filter(|_| result.is_none())
            .map(|table| table.name.clone())
            .unwrap_or_else(|| "result".to_owned());
        let extension = if json || grid.is_none() { "json" } else { "csv" };
        let file = format!("{}.{extension}", crate::worker::safe_component(&name));
        // Script runs write where they are told, never in the user's folders.
        let path = if dev::active() {
            dev::download_dir().map(|dir| dir.join(&file))
        } else {
            rfd::FileDialog::new().set_file_name(&file).save_file()
        };
        let Some(path) = path else { return };
        match std::fs::write(&path, text) {
            Ok(()) => self.toast(now, tr!("Exporté dans {path}", path = path.display()), false),
            Err(error) => self.toast(now, tr!("Export impossible : {error}", error), true),
        }
    }

    /// Takes in what the sessions of the hidden database tabs sent back
    /// (the one shown does it as it draws).
    pub(super) fn database_frame(&mut self) {
        for tab in &mut self.tabs {
            if let Some(db) = &mut tab.database {
                db.poll();
            }
        }
    }

    /// Script steps for database tabs: `dbview data|structure|query|admin`,
    /// `dbopen database[.schema].table`, `dbquery text`, `dbrun`,
    /// `dbedit row column value`, `dbreview`, `dbexpand row`, `dbdoc row`,
    /// `dbform table|column|index|user|grant`, `dbsubmit`.
    pub(super) fn database_dev_step(&mut self, verb: &str, argument: &str) -> bool {
        let Some(index) = self.shown_index(self.views.focus) else {
            return false;
        };
        let Some(db) = self.tabs.get_mut(index).and_then(|tab| tab.database.as_mut()) else {
            return false;
        };
        match verb {
            "dbview" => {
                db.view = match argument {
                    "structure" => View::Structure,
                    "query" => View::Query,
                    "admin" => {
                        if !db.users.loaded {
                            db.load_users();
                        }
                        View::Admin
                    }
                    _ => View::Data,
                };
            }
            "dbopen" => {
                let parts: Vec<&str> = argument.split('.').collect();
                let table = match parts[..] {
                    [database, schema, table] => farfile_core::db::TableRef::in_schema(database, schema, table),
                    [database, table] => farfile_core::db::TableRef::new(database, table),
                    _ => return true,
                };
                if let Some(node) = db.databases.iter().find(|node| node.info.name == table.database)
                    && !node.open
                {
                    db.toggle_database(&table.database.clone());
                }
                db.select(table);
            }
            // `\n` for a new line, `\x3b` for a semicolon (steps are cut at
            // semicolons).
            "dbquery" => db.query.text = argument.replace("\\n", "\n").replace("\\x3b", ";"),
            "dbrun" => {
                let text = db.query.text.clone();
                db.run_query(&text);
            }
            "dbedit" => {
                // `dbedit row column value`: a cell typed into.
                let mut words = argument.splitn(3, ' ');
                if let (Some(row), Some(column), Some(value)) = (words.next(), words.next(), words.next())
                    && let (Ok(row), Ok(column)) = (row.parse(), column.parse())
                {
                    db.data
                        .edits
                        .cells
                        .insert((row, column), crate::database::Value::Text(value.to_owned()));
                }
            }
            "dbreview" => db.review_edits(),
            "dbexpand" => {
                if let Ok(row) = argument.parse::<usize>() {
                    db.data.expanded.insert(row);
                }
            }
            "dbdoc" => {
                // `dbdoc 0`: a document opened in its editor (`dbdoc new`
                // for a new one).
                let row = argument.parse::<usize>().ok();
                let text = row
                    .and_then(|row| db.data.documents.get(row).cloned())
                    .unwrap_or_else(|| "{\n  \n}".to_owned());
                db.modal = Some(crate::database::Modal::Document { row, text, error: None });
            }
            // `dbform table|column|index|user|grant`: a form opened, filled
            // as the buttons fill it; `dbsubmit` sends it, as its button does.
            "dbform" => {
                use crate::database::forms::{ColumnDraft, Form, Scope};
                use farfile_core::db::Kind;
                let kind = db.kind;
                let table = db.selected.clone();
                let columns: Vec<(String, bool)> = db
                    .structure
                    .inspection
                    .as_ref()
                    .map(|inspection| {
                        inspection
                            .columns
                            .iter()
                            .map(|column| (column.name.clone(), false))
                            .collect()
                    })
                    .unwrap_or_default();
                let form = match (argument, table) {
                    ("table", table) => Form::CreateTable {
                        database: db.database.clone(),
                        schema: table.and_then(|table| table.schema),
                        name: "invoices".to_owned(),
                        columns: if kind == Kind::Mongo {
                            Vec::new()
                        } else {
                            vec![
                                ColumnDraft {
                                    name: "id".to_owned(),
                                    data_type: "bigint".to_owned(),
                                    nullable: false,
                                    auto_increment: true,
                                    primary: true,
                                    ..ColumnDraft::new()
                                },
                                ColumnDraft {
                                    name: "label".to_owned(),
                                    data_type: "varchar(80)".to_owned(),
                                    ..ColumnDraft::new()
                                },
                            ]
                        },
                    },
                    ("column", Some(table)) => Form::AddColumn {
                        table,
                        column: ColumnDraft::new(),
                    },
                    ("index", Some(table)) => Form::AddIndex {
                        table,
                        name: String::new(),
                        columns,
                        fields: String::new(),
                        unique: false,
                    },
                    ("user", _) => Form::CreateUser {
                        name: "analyst".to_owned(),
                        host: if kind == Kind::MySql {
                            "%".to_owned()
                        } else {
                            String::new()
                        },
                        password: String::new(),
                        database: if kind == Kind::Mongo {
                            db.database.clone()
                        } else {
                            String::new()
                        },
                    },
                    ("grant", _) => {
                        let Some(user) = db
                            .users
                            .list
                            .iter()
                            .find(|info| info.user.name == "reporting")
                            .map(|info| info.user.clone())
                        else {
                            return true;
                        };
                        let names: Vec<&str> = match kind.dialect() {
                            Some(dialect) => farfile_core::db::dialect::privileges(dialect).to_vec(),
                            None => farfile_core::db::dialect::MONGO_ROLES.to_vec(),
                        };
                        Form::Privileges {
                            user,
                            revoke: false,
                            names: names
                                .iter()
                                .enumerate()
                                .map(|(index, name)| ((*name).to_owned(), index == 1))
                                .collect(),
                            scope: Scope::Database,
                            database: db.database.clone(),
                            schema: String::new(),
                            table: String::new(),
                        }
                    }
                    _ => return true,
                };
                db.modal = Some(crate::database::Modal::Form {
                    form: Box::new(form),
                    error: None,
                });
            }
            "dbsubmit" => {
                if let Some(crate::database::Modal::Form { form, .. }) = db.modal.take() {
                    crate::ui::database::modals::submit_form(db, *form);
                }
            }
            _ => return false,
        }
        true
    }
}
