//! The structure view: a table's columns, indexes, foreign keys and
//! definition (a collection's fields seen, indexes and options), each with
//! what can change it. Every change goes through a form, then its
//! statements, before it runs.

use egui::{Align, Label, Layout, RichText, ScrollArea, Ui};
use egui_extras::{Column, TableBuilder};
use farfile_core::db::{Admin, AlterOp, Kind};

use super::{card, heading, mono};
use crate::database::forms::{ColumnDraft, Form};
use crate::database::{After, DbTab, Modal};
use crate::theme::Palette;
use crate::ui::widgets::{icon, icon_button, muted, small};

pub fn show(ui: &mut Ui, p: &Palette, db: &mut DbTab) {
    let Some(table) = db.structure.table.clone() else {
        crate::ui::widgets::placeholder(
            ui,
            p,
            icon::TREE_STRUCTURE,
            p.faint,
            tr!("Aucune table ouverte"),
            tr!("Choisissez une table dans la liste de gauche."),
        );
        return;
    };
    if let Some(error) = &db.structure.error {
        ui.add(Label::new(RichText::new(format!("{}  {error}", icon::WARNING_CIRCLE)).color(p.danger)).wrap());
    }
    let Some(inspection) = db.structure.inspection.clone() else {
        if db.structure.loading {
            ui.add(egui::Spinner::new().color(p.muted));
        }
        return;
    };
    let mongo = db.kind == Kind::Mongo;
    let mut ask: Option<Ask> = None;

    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        // The table as a whole.
        ui.horizontal(|ui| {
            if ui
                .button(format!("{}  {}", icon::PENCIL_SIMPLE, tr!("Renommer…")))
                .clicked()
            {
                ask = Some(Ask::Form(Form::RenameTable {
                    table: table.clone(),
                    to: table.name.clone(),
                }));
            }
            if ui.button(tr!("Vider…")).clicked() {
                ask = Some(Ask::Plan(
                    Admin::TruncateTable { table: table.clone() },
                    tr!("Vider « {name} »", name = table.name),
                    After::Table(table.clone()),
                    true,
                ));
            }
            if ui
                .button(RichText::new(format!("{}  {}", icon::TRASH, tr!("Supprimer…"))).color(p.danger))
                .clicked()
            {
                ask = Some(Ask::Plan(
                    Admin::DropTable { table: table.clone() },
                    tr!("Supprimer « {name} »", name = table.name),
                    After::TableGone(table.clone()),
                    true,
                ));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(ui, p, icon::ARROW_CLOCKWISE, tr!("Actualiser"), !db.structure.loading).clicked() {
                    ask = Some(Ask::Reload);
                }
            });
        });
        ui.add_space(8.0);

        // Columns, or the fields seen in a sample of the documents.
        ui.horizontal(|ui| {
            heading(
                ui,
                p,
                if mongo {
                    tr!("Champs (sur un échantillon)")
                } else {
                    tr!("Colonnes")
                },
            );
            if !mongo {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button(format!("{}  {}", icon::KEY, tr!("Clé primaire…"))).clicked() {
                        ask = Some(Ask::Form(Form::PrimaryKey {
                            table: table.clone(),
                            columns: inspection
                                .columns
                                .iter()
                                .map(|column| (column.name.clone(), column.primary_key))
                                .collect(),
                        }));
                    }
                    if ui.button(format!("{}  {}", icon::PLUS, tr!("Colonne"))).clicked() {
                        ask = Some(Ask::Form(Form::AddColumn {
                            table: table.clone(),
                            column: ColumnDraft::new(),
                        }));
                    }
                });
            }
        });
        card(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.push_id("columns", |ui| {
                let mut builder = TableBuilder::new(ui)
                    .striped(true)
                    .resizable(true)
                    .cell_layout(Layout::left_to_right(Align::Center))
                    .auto_shrink([false, true])
                    .vscroll(false)
                    .column(Column::initial(170.0).clip(true))
                    .column(Column::initial(170.0).clip(true));
                if !mongo {
                    builder = builder
                        .column(Column::exact(70.0))
                        .column(Column::initial(130.0).clip(true))
                        .column(Column::remainder().clip(true))
                        .column(Column::exact(64.0));
                }
                builder
                    .header(24.0, |mut header| {
                        let names: &[&str] = if mongo {
                            &[tr!("Champ"), tr!("Types vus")]
                        } else {
                            &[
                                tr!("Nom"),
                                tr!("Type"),
                                tr!("Vide"),
                                tr!("Par défaut"),
                                tr!("Autre"),
                                "",
                            ]
                        };
                        for name in names {
                            header.col(|ui| {
                                ui.label(small(p, *name));
                            });
                        }
                    })
                    .body(|mut body| {
                        for column in &inspection.columns {
                            body.row(24.0, |mut row| {
                                row.col(|ui| {
                                    let mut text = String::new();
                                    if column.primary_key {
                                        text.push_str(icon::KEY);
                                        text.push(' ');
                                    }
                                    text.push_str(&column.name);
                                    ui.add(Label::new(RichText::new(text).strong().color(p.text)).truncate())
                                        .on_hover_text(&column.comment);
                                });
                                row.col(|ui| {
                                    ui.add(
                                        Label::new(RichText::new(&column.data_type).font(mono(12.5)).color(p.text))
                                            .truncate(),
                                    );
                                });
                                if mongo {
                                    return;
                                }
                                row.col(|ui| {
                                    ui.label(muted(p, if column.nullable { tr!("oui") } else { tr!("non") }));
                                });
                                row.col(|ui| {
                                    let text = column.default.clone().unwrap_or_default();
                                    ui.add(Label::new(RichText::new(text).font(mono(12.5)).color(p.muted)).truncate());
                                });
                                row.col(|ui| {
                                    let mut extra = column.extra.clone();
                                    if column.auto_increment && !extra.to_lowercase().contains("auto") {
                                        extra = format!("{} {extra}", tr!("auto-incrément")).trim().to_owned();
                                    }
                                    ui.add(Label::new(muted(p, extra)).truncate());
                                });
                                row.col(|ui| {
                                    if icon_button(ui, p, icon::PENCIL_SIMPLE, tr!("Modifier la colonne"), true)
                                        .clicked()
                                    {
                                        ask = Some(Ask::Form(Form::ModifyColumn {
                                            table: table.clone(),
                                            original: column.name.clone(),
                                            column: ColumnDraft::of(column),
                                        }));
                                    }
                                    if icon_button(ui, p, icon::TRASH, tr!("Supprimer la colonne"), true).clicked() {
                                        ask = Some(Ask::Plan(
                                            Admin::AlterTable {
                                                table: table.clone(),
                                                operations: vec![AlterOp::DropColumn(column.name.clone())],
                                            },
                                            tr!("Supprimer la colonne « {name} »", name = column.name),
                                            After::Table(table.clone()),
                                            true,
                                        ));
                                    }
                                });
                            });
                        }
                    });
            });
        });
        ui.add_space(12.0);

        // Indexes.
        ui.horizontal(|ui| {
            heading(ui, p, tr!("Index"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(format!("{}  {}", icon::PLUS, tr!("Index"))).clicked() {
                    ask = Some(Ask::Form(Form::AddIndex {
                        table: table.clone(),
                        name: String::new(),
                        columns: inspection
                            .columns
                            .iter()
                            .map(|column| (column.name.clone(), false))
                            .collect(),
                        fields: String::new(),
                        unique: false,
                    }));
                }
            });
        });
        card(p).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if inspection.indexes.is_empty() {
                ui.label(muted(p, tr!("Aucun index.")));
            }
            for index in &inspection.indexes {
                ui.horizontal(|ui| {
                    let mut flags = Vec::new();
                    if index.primary {
                        flags.push(tr!("primaire"));
                    } else if index.unique {
                        flags.push(tr!("unique"));
                    }
                    ui.label(RichText::new(&index.name).strong().color(p.text));
                    ui.label(
                        RichText::new(format!("({})", index.columns.join(", ")))
                            .font(mono(12.5))
                            .color(p.text),
                    );
                    for flag in flags {
                        ui.label(small(p, flag));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let droppable = !index.primary && !(mongo && index.name == "_id_");
                        if droppable && icon_button(ui, p, icon::TRASH, tr!("Supprimer l'index"), true).clicked() {
                            ask = Some(Ask::Plan(
                                Admin::DropIndex {
                                    table: table.clone(),
                                    name: index.name.clone(),
                                },
                                tr!("Supprimer l'index « {name} »", name = index.name),
                                After::Table(table.clone()),
                                true,
                            ));
                        }
                    });
                })
                .response
                .on_hover_text(&index.definition);
            }
        });
        ui.add_space(12.0);

        // Foreign keys.
        if !mongo {
            ui.horizontal(|ui| {
                heading(ui, p, tr!("Clés étrangères"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button(format!("{}  {}", icon::PLUS, tr!("Clé étrangère"))).clicked() {
                        ask = Some(Ask::Form(Form::AddForeignKey {
                            table: table.clone(),
                            name: String::new(),
                            columns: inspection
                                .columns
                                .iter()
                                .map(|column| (column.name.clone(), false))
                                .collect(),
                            references: String::new(),
                            referenced_columns: String::new(),
                            on_delete: String::new(),
                            on_update: String::new(),
                        }));
                    }
                });
            });
            card(p).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if inspection.foreign_keys.is_empty() {
                    ui.label(muted(p, tr!("Aucune clé étrangère.")));
                }
                for key in &inspection.foreign_keys {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&key.name).strong().color(p.text));
                        ui.label(
                            RichText::new(format!(
                                "({}) → {}({})",
                                key.columns.join(", "),
                                key.references.name,
                                key.referenced_columns.join(", ")
                            ))
                            .font(mono(12.5))
                            .color(p.text),
                        );
                        if !key.on_delete.is_empty() {
                            ui.label(small(p, format!("ON DELETE {}", key.on_delete)));
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon_button(ui, p, icon::TRASH, tr!("Supprimer la clé étrangère"), true).clicked() {
                                ask = Some(Ask::Plan(
                                    Admin::DropForeignKey {
                                        table: table.clone(),
                                        name: key.name.clone(),
                                    },
                                    tr!("Supprimer la clé « {name} »", name = key.name),
                                    After::Table(table.clone()),
                                    true,
                                ));
                            }
                        });
                    });
                }
            });
            ui.add_space(12.0);
        }

        // The definition, as the server gives it.
        if !inspection.definition.trim().is_empty() {
            ui.horizontal(|ui| {
                heading(ui, p, if mongo { tr!("Options") } else { tr!("Définition") });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_button(ui, p, icon::COPY, tr!("Copier"), true).clicked() {
                        ui.ctx().copy_text(inspection.definition.clone());
                    }
                });
            });
            card(p).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(
                    Label::new(RichText::new(&inspection.definition).font(mono(12.5)).color(p.text)).selectable(true),
                );
            });
        }
    });

    match ask {
        Some(Ask::Form(form)) => {
            db.modal = Some(Modal::Form {
                form: Box::new(form),
                error: None,
            })
        }
        Some(Ask::Plan(admin, title, after, danger)) => db.review(admin, title, after, danger),
        Some(Ask::Reload) => db.inspect(),
        None => {}
    }
}

enum Ask {
    Form(Form),
    Plan(Admin, String, After, bool),
    Reload,
}
