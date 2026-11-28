//! The windows over a database tab: the statements about to run (every
//! change passes here), the forms of the structure and of the users, and a
//! MongoDB document to write.

use egui::{Align, Id, Label, Layout, Modal as Window, RichText, ScrollArea, TextEdit, Ui};
use farfile_core::db::{DocumentChange, Kind};

use super::{card, mono};
use crate::database::forms::{ACTIONS, ColumnDraft, Form, Scope, applies, foreign_key_name, index_name, scopes};
use crate::database::{After, DbTab, Modal};
use crate::theme::{Palette, semibold};
use crate::ui::widgets::{checkbox, danger_button, icon, icon_button, muted, primary_button, small};

const WIDTH: f32 = 620.0;

pub fn show(ctx: &egui::Context, p: &Palette, db: &mut DbTab) {
    let Some(modal) = &mut db.modal else { return };
    let kind = db.kind;
    let mut close = false;
    let mut confirm = false;
    let frame = egui::Frame::new()
        .fill(p.bg)
        .stroke(egui::Stroke::new(1.0, p.border))
        .corner_radius(12)
        .inner_margin(egui::Margin::same(18))
        .shadow(ctx.global_style().visuals.window_shadow);
    let window = Window::new(Id::new("db-modal")).frame(frame).show(ctx, |ui| {
        ui.set_width(WIDTH);
        match modal {
            Modal::Preview {
                title,
                statements,
                danger,
                running,
                error,
                ..
            } => {
                ui.label(RichText::new(title.as_str()).font(semibold(17.0)).color(p.text));
                ui.add_space(4.0);
                ui.label(muted(
                    p,
                    trn!(
                        statements.len(),
                        "Voici l'instruction qui va s'exécuter :",
                        "Voici les {n} instructions qui vont s'exécuter, dans une transaction quand le serveur le permet :"
                    ),
                ));
                ui.add_space(6.0);
                ScrollArea::vertical().max_height(340.0).show(ui, |ui| {
                    for statement in statements.iter() {
                        card(p).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            if !statement.database.is_empty() {
                                ui.label(small(p, format!("{}  {}", icon::DATABASE, statement.database)));
                            }
                            ui.add(Label::new(RichText::new(&statement.text).font(mono(12.5)).color(p.text)).selectable(true));
                        });
                        ui.add_space(4.0);
                    }
                });
                if let Some(error) = error {
                    ui.add_space(4.0);
                    ui.add(Label::new(RichText::new(format!("{}  {error}", icon::WARNING_CIRCLE)).color(p.danger)).wrap());
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if icon_button(ui, p, icon::COPY, tr!("Copier les instructions"), true).clicked() {
                        let text: Vec<&str> = statements.iter().map(|statement| statement.text.as_str()).collect();
                        ui.ctx().copy_text(text.join(";\n\n"));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if *running {
                            ui.add(egui::Spinner::new().color(p.accent));
                        } else {
                            let go = if *danger {
                                danger_button(ui, p, tr!("Exécuter"))
                            } else {
                                primary_button(ui, p, tr!("Exécuter"), true)
                            };
                            if go.clicked() {
                                confirm = true;
                            }
                        }
                        if ui.button(tr!("Annuler")).clicked() {
                            close = true;
                        }
                    });
                });
            }
            Modal::Form { form, error } => {
                ui.label(RichText::new(form.title(kind)).font(semibold(17.0)).color(p.text));
                ui.add_space(8.0);
                ScrollArea::vertical().max_height(480.0).show(ui, |ui| form_fields(ui, p, kind, form));
                if let Some(error) = error {
                    ui.add_space(4.0);
                    ui.add(Label::new(RichText::new(format!("{}  {error}", icon::WARNING_CIRCLE)).color(p.danger)).wrap());
                }
                ui.add_space(12.0);
                ui.horizontal(|ui| ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if primary_button(ui, p, tr!("Voir les instructions…"), true).clicked() {
                        confirm = true;
                    }
                    if ui.button(tr!("Annuler")).clicked() {
                        close = true;
                    }
                }));
            }
            Modal::Document { row, text, error } => {
                let title = if row.is_some() { tr!("Modifier le document") } else { tr!("Nouveau document") };
                ui.label(RichText::new(title).font(semibold(17.0)).color(p.text));
                ui.label(small(p, tr!("JSON étendu, ou le style du shell : {name: 'x', n: NumberLong(1)}")));
                ui.add_space(6.0);
                ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                    ui.add(
                        TextEdit::multiline(text)
                            .font(mono(13.0))
                            .code_editor()
                            .desired_rows(14)
                            .desired_width(f32::INFINITY),
                    );
                });
                if let Some(error) = error {
                    ui.add_space(4.0);
                    ui.add(Label::new(RichText::new(format!("{}  {error}", icon::WARNING_CIRCLE)).color(p.danger)).wrap());
                }
                ui.add_space(12.0);
                ui.horizontal(|ui| ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if primary_button(ui, p, tr!("Voir la commande…"), true).clicked() {
                        confirm = true;
                    }
                    if ui.button(tr!("Annuler")).clicked() {
                        close = true;
                    }
                }));
            }
        }
    });
    let running = matches!(db.modal, Some(Modal::Preview { running: true, .. }));
    if (window.should_close() || close) && !running {
        db.modal = None;
        return;
    }
    if !confirm {
        return;
    }
    // The preview stays open while its statements run.
    if matches!(db.modal, Some(Modal::Preview { .. })) {
        db.execute();
        return;
    }
    match db.modal.take() {
        Some(Modal::Form { form, .. }) => submit_form(db, *form),
        Some(Modal::Document { row, text, .. }) => submit_document(db, row, text),
        _ => {}
    }
}

pub(crate) fn submit_form(db: &mut DbTab, form: Form) {
    match form.admin(db.kind) {
        Ok(admin) => {
            let after = match &form {
                Form::CreateDatabase { .. } => After::Databases,
                Form::CreateTable {
                    database, schema, name, ..
                } => After::Table(farfile_core::db::TableRef {
                    database: database.clone(),
                    schema: schema.clone(),
                    name: name.trim().to_owned(),
                }),
                Form::RenameTable { table, .. } => After::TableGone(table.clone()),
                Form::AddColumn { table, .. }
                | Form::ModifyColumn { table, .. }
                | Form::PrimaryKey { table, .. }
                | Form::AddIndex { table, .. }
                | Form::AddForeignKey { table, .. } => After::Table(table.clone()),
                Form::CreateUser { .. } | Form::SetPassword { .. } | Form::Privileges { .. } => After::Users,
            };
            let title = form.title(db.kind);
            // The form stays behind the preview, in case it is refused.
            db.modal = Some(Modal::Form {
                form: Box::new(form),
                error: None,
            });
            db.review(admin, title, after, false);
        }
        Err(why) => {
            db.modal = Some(Modal::Form {
                form: Box::new(form),
                error: Some(why),
            })
        }
    }
}

pub(crate) fn submit_document(db: &mut DbTab, row: Option<usize>, text: String) {
    if let Err(why) = farfile_core::db::mongo_json::parse(&text) {
        db.modal = Some(Modal::Document {
            row,
            text,
            error: Some(why),
        });
        return;
    }
    let (change, title) = match row {
        None => (
            DocumentChange::Insert { document: text.clone() },
            tr!("Ajouter le document").to_owned(),
        ),
        Some(index) => match db.document_id(index) {
            Some(id) => (
                DocumentChange::Replace {
                    id,
                    document: text.clone(),
                },
                tr!("Remplacer le document").to_owned(),
            ),
            None => {
                db.modal = Some(Modal::Document {
                    row,
                    text,
                    error: Some(tr!("ce document n'a pas de champ _id").to_owned()),
                });
                return;
            }
        },
    };
    db.modal = Some(Modal::Document { row, text, error: None });
    db.review_documents(vec![change], title, false);
}

/// The column types offered by the forms (any other can be typed).
fn types(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Postgres => &[
            "integer",
            "bigint",
            "text",
            "varchar(255)",
            "boolean",
            "timestamptz",
            "timestamp",
            "date",
            "numeric(12,2)",
            "double precision",
            "jsonb",
            "uuid",
            "bytea",
        ],
        _ => &[
            "int",
            "bigint",
            "bigint unsigned",
            "varchar(255)",
            "text",
            "tinyint(1)",
            "datetime",
            "timestamp",
            "date",
            "decimal(12,2)",
            "double",
            "json",
            "blob",
        ],
    }
}

fn labelled(ui: &mut Ui, p: &Palette, label: &str, add: impl FnOnce(&mut Ui)) {
    ui.label(small(p, label));
    add(ui);
    ui.add_space(6.0);
}

fn text_field(ui: &mut Ui, p: &Palette, label: &str, value: &mut String, hint: &str) {
    labelled(ui, p, label, |ui| {
        ui.add(TextEdit::singleline(value).hint_text(hint).desired_width(WIDTH - 20.0));
    });
}

fn password_field(ui: &mut Ui, p: &Palette, label: &str, value: &mut String) {
    labelled(ui, p, label, |ui| {
        ui.add(TextEdit::singleline(value).password(true).desired_width(WIDTH - 20.0));
    });
}

fn type_field(ui: &mut Ui, kind: Kind, id: egui::Id, value: &mut String, width: f32) {
    ui.horizontal(|ui| {
        ui.add_sized([width - 28.0, 24.0], TextEdit::singleline(value).font(mono(12.5)));
        egui::ComboBox::from_id_salt(id)
            .width(18.0)
            .selected_text("")
            .show_ui(ui, |ui| {
                for name in types(kind) {
                    if ui.selectable_label(value == name, *name).clicked() {
                        *value = (*name).to_owned();
                    }
                }
            });
    });
}

fn ticks(ui: &mut Ui, p: &Palette, items: &mut [(String, bool)]) {
    ui.horizontal_wrapped(|ui| {
        for (name, on) in items.iter_mut() {
            checkbox(ui, p, on, name.as_str());
        }
    });
}

fn column_fields(ui: &mut Ui, p: &Palette, kind: Kind, column: &mut ColumnDraft) {
    text_field(ui, p, tr!("Nom"), &mut column.name, "");
    labelled(ui, p, tr!("Type"), |ui| {
        type_field(
            ui,
            kind,
            egui::Id::new("column-type"),
            &mut column.data_type,
            WIDTH - 20.0,
        )
    });
    text_field(
        ui,
        p,
        tr!("Valeur par défaut (expression SQL)"),
        &mut column.default,
        "0, 'texte', CURRENT_TIMESTAMP",
    );
    text_field(ui, p, tr!("Commentaire"), &mut column.comment, "");
    ui.horizontal(|ui| {
        checkbox(ui, p, &mut column.nullable, tr!("Peut être vide (NULL)"));
        checkbox(ui, p, &mut column.auto_increment, tr!("Auto-incrément"));
    });
}

fn form_fields(ui: &mut Ui, p: &Palette, kind: Kind, form: &mut Form) {
    match form {
        Form::CreateDatabase { name } => text_field(ui, p, tr!("Nom"), name, ""),
        Form::CreateTable {
            name,
            columns,
            database,
            schema,
        } => {
            let place = match schema {
                Some(schema) => format!("{database} › {schema}"),
                None => database.clone(),
            };
            ui.label(small(p, place));
            text_field(ui, p, tr!("Nom"), name, "");
            if kind == Kind::Mongo {
                return;
            }
            ui.label(small(p, tr!("Colonnes")));
            let mut remove = None;
            egui::Grid::new("new-table-columns")
                .num_columns(6)
                .spacing([6.0, 4.0])
                .show(ui, |ui| {
                    for header in [tr!("Nom"), tr!("Type"), tr!("Par défaut"), tr!("Vide"), tr!("Clé"), ""] {
                        ui.label(small(p, header));
                    }
                    ui.end_row();
                    for (index, column) in columns.iter_mut().enumerate() {
                        // Sized: a grid's cells only offer last frame's width.
                        ui.add_sized([130.0, 24.0], TextEdit::singleline(&mut column.name));
                        type_field(ui, kind, egui::Id::new(("type", index)), &mut column.data_type, 170.0);
                        ui.add_sized(
                            [110.0, 24.0],
                            TextEdit::singleline(&mut column.default).font(mono(12.5)),
                        );
                        checkbox(ui, p, &mut column.nullable, "");
                        ui.horizontal(|ui| {
                            checkbox(ui, p, &mut column.primary, "").on_hover_text(tr!("Clé primaire"));
                            checkbox(ui, p, &mut column.auto_increment, "").on_hover_text(tr!("Auto-incrément"));
                        });
                        if ui.button(icon::X).on_hover_text(tr!("Retirer")).clicked() {
                            remove = Some(index);
                        }
                        ui.end_row();
                    }
                });
            if let Some(index) = remove {
                columns.remove(index);
            }
            if ui.button(format!("{}  {}", icon::PLUS, tr!("Colonne"))).clicked() {
                columns.push(ColumnDraft::new());
            }
            ui.label(small(p, tr!("Les deux cases « Clé » : clé primaire, auto-incrément.")));
        }
        Form::AddColumn { column, .. } | Form::ModifyColumn { column, .. } => column_fields(ui, p, kind, column),
        Form::PrimaryKey { columns, .. } => {
            ui.label(muted(
                p,
                tr!("Les colonnes de la clé, dans l'ordre de la table. Aucune : la clé est retirée."),
            ));
            ui.add_space(4.0);
            ticks(ui, p, columns);
        }
        Form::AddIndex {
            table,
            name,
            columns,
            fields,
            unique,
        } => {
            let chosen: Vec<String> = if kind == Kind::Mongo {
                fields
                    .split(',')
                    .map(|field| field.trim().to_owned())
                    .filter(|field| !field.is_empty())
                    .collect()
            } else {
                columns
                    .iter()
                    .filter(|(_, on)| *on)
                    .map(|(name, _)| name.clone())
                    .collect()
            };
            let hint = if chosen.is_empty() {
                String::new()
            } else {
                index_name(kind, &table.name, &chosen, *unique)
            };
            text_field(ui, p, tr!("Nom (facultatif)"), name, &hint);
            if kind == Kind::Mongo {
                text_field(
                    ui,
                    p,
                    tr!("Champs, séparés par des virgules (-champ : décroissant)"),
                    fields,
                    "email, -created",
                );
            } else {
                ui.label(small(p, tr!("Colonnes")));
                ticks(ui, p, columns);
                ui.add_space(6.0);
            }
            checkbox(ui, p, unique, tr!("Unique"));
        }
        Form::AddForeignKey {
            table,
            name,
            columns,
            references,
            referenced_columns,
            on_delete,
            on_update,
        } => {
            let chosen: Vec<String> = columns
                .iter()
                .filter(|(_, on)| *on)
                .map(|(name, _)| name.clone())
                .collect();
            let hint = if chosen.is_empty() {
                String::new()
            } else {
                foreign_key_name(&table.name, &chosen)
            };
            text_field(ui, p, tr!("Nom (facultatif)"), name, &hint);
            ui.label(small(p, tr!("Colonnes")));
            ticks(ui, p, columns);
            ui.add_space(6.0);
            text_field(ui, p, tr!("Table référencée"), references, "");
            text_field(
                ui,
                p,
                tr!("Colonnes référencées, dans le même ordre"),
                referenced_columns,
                "id",
            );
            ui.horizontal(|ui| {
                for (label, value, id) in [
                    (tr!("À la suppression"), on_delete, "on-delete"),
                    (tr!("À la modification"), on_update, "on-update"),
                ] {
                    ui.vertical(|ui| {
                        ui.label(small(p, label));
                        egui::ComboBox::from_id_salt(id)
                            .width(150.0)
                            .selected_text(if value.is_empty() {
                                tr!("(par défaut)").to_owned()
                            } else {
                                value.clone()
                            })
                            .show_ui(ui, |ui| {
                                for action in ACTIONS {
                                    let shown = if action.is_empty() {
                                        tr!("(par défaut)")
                                    } else {
                                        action
                                    };
                                    if ui.selectable_label(value == action, shown).clicked() {
                                        *value = action.to_owned();
                                    }
                                }
                            });
                    });
                }
            });
        }
        Form::RenameTable { to, .. } => text_field(ui, p, tr!("Nouveau nom"), to, ""),
        Form::CreateUser {
            name,
            host,
            password,
            database,
        } => {
            text_field(ui, p, tr!("Nom"), name, "");
            if kind == Kind::MySql {
                text_field(ui, p, tr!("Connexion depuis (% : partout)"), host, "%");
            }
            if kind == Kind::Mongo {
                text_field(ui, p, tr!("Base d'authentification"), database, "admin");
            }
            password_field(ui, p, tr!("Mot de passe"), password);
        }
        Form::SetPassword { password, .. } => password_field(ui, p, tr!("Nouveau mot de passe"), password),
        Form::Privileges {
            names,
            scope,
            database,
            schema,
            table,
            ..
        } => {
            let offered = scopes(kind);
            if !offered.contains(scope) {
                *scope = offered[0];
            }
            ui.horizontal(|ui| {
                for option in offered {
                    let label = match option {
                        Scope::Database => tr!("Une base"),
                        Scope::Schema => tr!("Un schéma"),
                        Scope::Table => tr!("Une table"),
                        Scope::Global => tr!("Tout le serveur"),
                    };
                    ui.radio_value(scope, *option, label);
                }
            });
            ui.add_space(4.0);
            if *scope != Scope::Global {
                text_field(ui, p, tr!("Base"), database, "");
            }
            if kind == Kind::Postgres && matches!(scope, Scope::Schema | Scope::Table) {
                text_field(ui, p, tr!("Schéma"), schema, "public");
            }
            if *scope == Scope::Table {
                text_field(ui, p, tr!("Table"), table, "");
            }
            ui.label(small(
                p,
                if kind == Kind::Mongo {
                    tr!("Rôles")
                } else {
                    tr!("Droits")
                },
            ));
            // Only what means something where the grant goes.
            let scope = *scope;
            ui.horizontal_wrapped(|ui| {
                for (name, on) in names.iter_mut().filter(|(name, _)| applies(kind, scope, name)) {
                    checkbox(ui, p, on, name.as_str());
                }
            });
        }
    }
}
