//! The server as a whole: its databases (created, dropped) and its users or
//! roles (created, dropped, their password, the privileges or roles they
//! are granted).

use egui::{Align, Label, Layout, RichText, ScrollArea, Ui};
use farfile_core::db::{Admin, Kind, UserRef, dialect};

use super::{card, heading};
use crate::database::forms::{Form, Scope};
use crate::database::{After, DbTab, Modal};
use crate::format;
use crate::theme::Palette;
use crate::ui::widgets::{icon, icon_button, muted, small};

pub fn show(ui: &mut Ui, p: &Palette, db: &mut DbTab) {
    let mut ask: Option<Ask> = None;
    let kind = db.kind;
    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        ui.columns(2, |columns| {
            // The databases.
            let ui = &mut columns[0];
            ui.horizontal(|ui| {
                heading(ui, p, tr!("Bases de données"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button(format!("{}  {}", icon::PLUS, tr!("Base"))).clicked() {
                        ask = Some(Ask::Form(Form::CreateDatabase { name: String::new() }));
                    }
                });
            });
            card(p).show(ui, |ui| {
                ui.set_width(ui.available_width());
                for node in &db.databases {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(icon::DATABASE).color(p.accent));
                        ui.add(Label::new(RichText::new(&node.info.name).color(p.text)).truncate());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon_button(ui, p, icon::TRASH, tr!("Supprimer la base"), true).clicked() {
                                ask = Some(Ask::Plan(
                                    Admin::DropDatabase {
                                        name: node.info.name.clone(),
                                    },
                                    tr!("Supprimer la base « {name} »", name = node.info.name),
                                    After::Databases,
                                    true,
                                ));
                            }
                            if let Some(size) = node.info.size {
                                ui.label(small(p, format::size(size)));
                            }
                        });
                    });
                }
            });

            // The users.
            let ui = &mut columns[1];
            ui.horizontal(|ui| {
                heading(
                    ui,
                    p,
                    if kind == Kind::Postgres {
                        tr!("Rôles")
                    } else {
                        tr!("Utilisateurs")
                    },
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_button(ui, p, icon::ARROW_CLOCKWISE, tr!("Actualiser"), !db.users.loading).clicked() {
                        ask = Some(Ask::ReloadUsers);
                    }
                    if ui
                        .button(format!("{}  {}", icon::USER_PLUS, tr!("Utilisateur")))
                        .clicked()
                    {
                        ask = Some(Ask::Form(Form::CreateUser {
                            name: String::new(),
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
                        }));
                    }
                });
            });
            if let Some(error) = &db.users.error {
                ui.add(Label::new(RichText::new(format!("{}  {error}", icon::WARNING_CIRCLE)).color(p.danger)).wrap());
            }
            if db.users.loading {
                ui.add(egui::Spinner::new().color(p.muted));
            }
            card(p).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if db.users.loaded && db.users.list.is_empty() {
                    ui.label(muted(p, tr!("Aucun utilisateur visible.")));
                }
                for info in &db.users.list {
                    let user = &info.user;
                    let selected = db.users.selected.as_ref() == Some(user);
                    let mut name = user.name.clone();
                    match kind {
                        Kind::MySql if !user.host.is_empty() => name = format!("{name}@{}", user.host),
                        Kind::Mongo if !user.database.is_empty() => name = format!("{name} ({})", user.database),
                        _ => {}
                    }
                    let mut flags = Vec::new();
                    if info.superuser {
                        flags.push(tr!("superutilisateur").to_owned());
                    }
                    if !info.can_login && kind == Kind::Postgres {
                        flags.push(tr!("sans connexion").to_owned());
                    }
                    if !info.roles.is_empty() {
                        flags.push(info.roles.join(", "));
                    }
                    // One line each: what it is goes on the right, whole in
                    // the tooltip when it is long.
                    let said = flags.join(" · ");
                    let detail = match said.chars().count() {
                        0 => None,
                        1..=36 => Some(said.clone()),
                        _ => Some(format!("{}…", said.chars().take(35).collect::<String>())),
                    };
                    let mut response = super::row(ui, p, "", icon::USER, &name, detail, selected, true);
                    if !said.is_empty() {
                        response = response.on_hover_text(said);
                    }
                    if response.clicked() {
                        ask = Some(Ask::Select(user.clone()));
                    }
                }
            });

            if let Some(user) = db.users.selected.clone() {
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button(format!("{}  {}", icon::LOCK_KEY, tr!("Mot de passe…")))
                        .clicked()
                    {
                        ask = Some(Ask::Form(Form::SetPassword {
                            user: user.clone(),
                            password: String::new(),
                        }));
                    }
                    let names = |revoke: bool| -> Form {
                        let list: Vec<(String, bool)> = match kind.dialect() {
                            Some(dialect) => dialect::privileges(dialect)
                                .iter()
                                .map(|name| ((*name).to_owned(), false))
                                .collect(),
                            None => dialect::MONGO_ROLES
                                .iter()
                                .map(|name| ((*name).to_owned(), false))
                                .collect(),
                        };
                        Form::Privileges {
                            user: user.clone(),
                            revoke,
                            names: list,
                            scope: Scope::Database,
                            database: db.database.clone(),
                            schema: db
                                .selected
                                .as_ref()
                                .and_then(|table| table.schema.clone())
                                .unwrap_or_default(),
                            table: db.selected.as_ref().map(|table| table.name.clone()).unwrap_or_default(),
                        }
                    };
                    if ui
                        .button(format!("{}  {}", icon::SHIELD_CHECK, tr!("Accorder…")))
                        .clicked()
                    {
                        ask = Some(Ask::Form(names(false)));
                    }
                    if ui.button(tr!("Retirer…")).clicked() {
                        ask = Some(Ask::Form(names(true)));
                    }
                    if ui
                        .button(RichText::new(format!("{}  {}", icon::TRASH, tr!("Supprimer…"))).color(p.danger))
                        .clicked()
                    {
                        ask = Some(Ask::Plan(
                            Admin::DropUser { user: user.clone() },
                            tr!("Supprimer « {name} »", name = user.name),
                            After::Users,
                            true,
                        ));
                    }
                });
                ui.add_space(6.0);
                heading(ui, p, tr!("Droits"));
                card(p).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if db.users.privileges.is_empty() {
                        ui.label(muted(p, tr!("Aucun droit trouvé.")));
                    }
                    for line in &db.users.privileges {
                        ui.add(Label::new(RichText::new(line).font(super::mono(12.0)).color(p.text)).wrap());
                    }
                });
            }
        });
    });

    match ask {
        Some(Ask::Form(form)) => {
            db.modal = Some(Modal::Form {
                form: Box::new(form),
                error: None,
            })
        }
        Some(Ask::Plan(admin, title, after, danger)) => db.review(admin, title, after, danger),
        Some(Ask::Select(user)) => db.select_user(user),
        Some(Ask::ReloadUsers) => db.load_users(),
        None => {}
    }
}

enum Ask {
    Form(Form),
    Plan(Admin, String, After, bool),
    Select(UserRef),
    ReloadUsers,
}
