//! The query editor: SQL (or the MongoDB shell's commands) in colours,
//! Ctrl+Enter to run all of it or the selection, then each statement's
//! result: rows, documents, rows changed, what the server said.

use std::sync::Arc;

use egui::text::{LayoutJob, TextFormat};
use egui::{Align, Key, Label, Layout, Modifiers, RichText, ScrollArea, TextEdit, Ui};
use farfile_core::db::Kind;

use super::{DbAction, card, mono, token_color};
use crate::database::DbTab;
use crate::database::highlight;
use crate::theme::Palette;
use crate::ui::Action;
use crate::ui::widgets::{icon, icon_button, muted, primary_button, small};

pub fn show(ui: &mut Ui, p: &Palette, tab_id: u64, db: &mut DbTab, actions: &mut Vec<Action>) {
    let sql = db.sql();
    let mut run: Option<String> = None;

    // Where it runs, and what to do.
    ui.horizontal(|ui| {
        ui.label(muted(p, tr!("Base")));
        let databases: Vec<String> = db.databases.iter().map(|node| node.info.name.clone()).collect();
        egui::ComboBox::from_id_salt(("query-db", tab_id))
            .width(180.0)
            .selected_text(if db.database.is_empty() {
                tr!("(aucune)").to_owned()
            } else {
                db.database.clone()
            })
            .show_ui(ui, |ui| {
                for name in databases {
                    ui.selectable_value(&mut db.database, name.clone(), name);
                }
            });
        if db.query.running {
            ui.add(egui::Spinner::new().size(14.0).color(p.accent));
            let cancellable = db.kind != Kind::Mongo;
            if ui
                .add_enabled(
                    cancellable,
                    egui::Button::new(format!("{}  {}", icon::STOP, tr!("Annuler"))),
                )
                .on_disabled_hover_text(tr!("MongoDB ne permet pas d'arrêter une commande en cours."))
                .clicked()
            {
                db.cancel_query();
            }
        } else if primary_button(
            ui,
            p,
            &format!("{}  {}", icon::PLAY, tr!("Exécuter")),
            !db.query.text.trim().is_empty(),
        )
        .on_hover_text(tr!("Ctrl+Entrée : tout, ou la sélection"))
        .clicked()
        {
            run = Some(db.query.text.clone());
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let history = db.query.history.clone();
            ui.add_enabled_ui(!history.is_empty(), |ui| {
                ui.menu_button(icon::CLOCK_COUNTER_CLOCKWISE.to_string(), |ui| {
                    ui.set_max_width(460.0);
                    for text in history.iter().rev().take(30) {
                        let line: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
                        if ui
                            .add(egui::Button::new(RichText::new(line).font(mono(12.0))).truncate())
                            .clicked()
                        {
                            db.query.text = text.clone();
                            ui.close();
                        }
                    }
                })
                .response
                .on_hover_text(tr!("Historique"));
            });
            if icon_button(ui, p, icon::X, tr!("Effacer"), !db.query.text.is_empty()).clicked() {
                db.query.text.clear();
            }
        });
    });
    ui.add_space(6.0);

    // The editor, in colours.
    let editor_height = (ui.available_height() * 0.38).clamp(120.0, 360.0);
    let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, wrap: f32| -> Arc<egui::Galley> {
        let text = text.as_str();
        let mut job = LayoutJob::default();
        for (range, token) in highlight::tokens(text, sql) {
            job.append(
                &text[range],
                0.0,
                TextFormat {
                    font_id: mono(13.0),
                    color: token_color(p, token),
                    ..Default::default()
                },
            );
        }
        job.wrap.max_width = wrap;
        ui.fonts_mut(|fonts| fonts.layout_job(job))
    };
    let hint = if sql {
        "SELECT * FROM … WHERE …;"
    } else {
        "db.collection.find({ … }).sort({ _id: -1 }).limit(20)"
    };
    let output = card(p).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ScrollArea::vertical()
            .id_salt(("query-editor", tab_id))
            .max_height(editor_height)
            .min_scrolled_height(editor_height)
            .show(ui, |ui| {
                TextEdit::multiline(&mut db.query.text)
                    .font(mono(13.0))
                    .code_editor()
                    .hint_text(hint)
                    .desired_width(f32::INFINITY)
                    .desired_rows(8)
                    .frame(egui::Frame::NONE)
                    .layouter(&mut layouter)
                    .show(ui)
            })
            .inner
    });
    let editor = output.inner;
    if editor.response.has_focus()
        && ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::Enter))
        && !db.query.running
    {
        // The selection when there is one, all of it otherwise.
        let chosen = editor.cursor_range.and_then(|range| {
            let [start, end] = range.sorted_cursors();
            let (start, end): (usize, usize) = (start.index.into(), end.index.into());
            (start != end).then(|| db.query.text.chars().skip(start).take(end - start).collect::<String>())
        });
        run = Some(chosen.unwrap_or_else(|| db.query.text.clone()));
    }
    if let Some(text) = run {
        db.run_query(&text);
    }
    ui.add_space(8.0);

    // The results.
    if let Some(error) = &db.query.error {
        ui.add(Label::new(RichText::new(format!("{}  {error}", icon::WARNING_CIRCLE)).color(p.danger)).wrap());
        return;
    }
    let results = &db.query.results;
    if results.is_empty() {
        if !db.query.running {
            ui.label(muted(p, tr!("Les résultats s'affichent ici.")));
        }
        return;
    }
    if results.len() > 1 {
        ui.horizontal_wrapped(|ui| {
            for index in 0..results.len() {
                let label = tr!("Résultat {n}", n = index + 1);
                if ui.selectable_label(db.query.shown == index, label).clicked() {
                    db.query.shown = index;
                }
            }
        });
        ui.add_space(4.0);
    }
    let index = db.query.shown.min(results.len() - 1);
    let outcome = &results[index];
    ui.horizontal(|ui| {
        let mut parts = Vec::new();
        // MongoDB's documents also come as a grid of their fields.
        if !outcome.documents.is_empty() {
            parts.push(trn!(outcome.documents.len(), "{n} document", "{n} documents"));
        } else if let Some(grid) = &outcome.grid {
            parts.push(trn!(grid.rows.len(), "{n} ligne", "{n} lignes"));
        }
        if let Some(affected) = outcome.affected {
            parts.push(trn!(affected, "{n} ligne touchée", "{n} lignes touchées"));
        }
        parts.push(format!("{} ms", outcome.duration_ms));
        ui.label(small(p, parts.join(" · ")));
        if outcome.grid.as_ref().is_some_and(|grid| grid.truncated) {
            ui.label(small(p, tr!("(la suite est laissée de côté)")));
        }
        if outcome.grid.is_some() {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.menu_button(icon::DOWNLOAD_SIMPLE.to_string(), |ui| {
                    if ui.button(tr!("Exporter en CSV…")).clicked() {
                        actions.push(Action::Database(DbAction::Export {
                            tab: tab_id,
                            result: Some(index),
                            json: false,
                        }));
                        ui.close();
                    }
                    if ui.button(tr!("Exporter en JSON…")).clicked() {
                        actions.push(Action::Database(DbAction::Export {
                            tab: tab_id,
                            result: Some(index),
                            json: true,
                        }));
                        ui.close();
                    }
                })
                .response
                .on_hover_text(tr!("Exporter"));
            });
        }
    });
    // What the server said besides, but not the count already shown.
    let said = outcome.message.trim();
    let count_only = said.split_once(' ').is_some_and(|(count, what)| {
        count.parse::<u64>().is_ok() && ["rows", "row", "documents", "document"].contains(&what)
    });
    if !said.is_empty() && !count_only {
        ui.add(Label::new(RichText::new(said).color(p.muted)).wrap());
    }
    if !outcome.statement.trim().is_empty() && results.len() > 1 {
        ui.add(Label::new(RichText::new(outcome.statement.trim()).font(mono(12.0)).color(p.faint)).truncate());
    }
    ui.add_space(4.0);
    if let Some(grid) = &outcome.grid {
        super::data::result_grid(ui, p, egui::Id::new(("result", tab_id, index)), grid);
    } else if !outcome.documents.is_empty() {
        ScrollArea::vertical()
            .id_salt(("documents", tab_id, index))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for document in &outcome.documents {
                    card(p).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(Label::new(RichText::new(document).font(mono(12.5)).color(p.text)).selectable(true));
                    });
                    ui.add_space(4.0);
                }
            });
    }
}
