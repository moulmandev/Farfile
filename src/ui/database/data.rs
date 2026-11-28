//! The data view: a page of a table (a grid edited in place) or of a
//! collection (its documents as JSON), and the read-only grid of the query
//! editor's results.

use egui::{Align, Key, Label, Layout, RichText, ScrollArea, Sense, TextEdit, Ui};
use egui_extras::{Column, TableBuilder};
use farfile_core::db::{DocumentChange, Grid};

use super::{DbAction, mono, null_text};
use crate::database::{DbTab, Modal, PAGE, RowRef, Value};
use crate::theme::Palette;
use crate::ui::Action;
use crate::ui::widgets::{checkbox, icon, icon_button, muted, primary_button, small};

const ROW_HEIGHT: f32 = 26.0;

pub fn show(ui: &mut Ui, p: &Palette, tab_id: u64, db: &mut DbTab, actions: &mut Vec<Action>) {
    if db.data.table.is_none() {
        let hint = if db.sql() {
            tr!("Choisissez une table dans la liste de gauche.")
        } else {
            tr!("Choisissez une collection dans la liste de gauche.")
        };
        crate::ui::widgets::placeholder(ui, p, icon::TABLE, p.faint, tr!("Aucune table ouverte"), hint);
        return;
    }
    toolbar(ui, p, tab_id, db, actions);
    if let Some(error) = &db.data.error {
        ui.add(Label::new(RichText::new(format!("{}  {error}", icon::WARNING_CIRCLE)).color(p.danger)).wrap());
        ui.add_space(4.0);
    }
    if !db.data.edits.is_empty() {
        pending_bar(ui, p, db);
    }
    if db.sql() {
        match db.data.grid.clone() {
            Some(grid) => editable_grid(ui, p, db, &grid),
            None if db.data.loading => {
                ui.add(egui::Spinner::new().color(p.muted));
            }
            None => {}
        }
    } else {
        documents(ui, p, db);
    }
}

fn toolbar(ui: &mut Ui, p: &Palette, tab_id: u64, db: &mut DbTab, actions: &mut Vec<Action>) {
    // The filter (and MongoDB's sort), as wide as there is room.
    let sql = db.sql();
    ui.horizontal(|ui| {
        let (prefix, hint) = if sql {
            ("WHERE", tr!("filtre SQL, ex. : status = 'active' AND id > 10"))
        } else {
            ("{ }", tr!("filtre, ex. : {age: {$gt: 30}}"))
        };
        ui.label(RichText::new(prefix).font(mono(12.0)).color(p.muted));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if icon_button(ui, p, icon::ARROW_CLOCKWISE, tr!("Actualiser"), !db.data.loading).clicked() {
                db.load_page();
            }
            let mut apply = ui.button(format!("{}  {}", icon::FUNNEL, tr!("Filtrer"))).clicked();
            if !sql {
                let sort = ui.add(
                    TextEdit::singleline(&mut db.data.sort)
                        .font(mono(12.5))
                        .hint_text("{_id: -1}")
                        .desired_width((ui.available_width() * 0.3).clamp(90.0, 220.0)),
                );
                apply |= sort.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
                ui.label(RichText::new(tr!("tri")).color(p.muted));
            }
            let filter = ui.add(
                TextEdit::singleline(&mut db.data.filter)
                    .font(mono(12.5))
                    .hint_text(hint)
                    .desired_width(ui.available_width()),
            );
            apply |= filter.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
            if apply {
                db.apply_filter();
            }
        });
    });
    ui.add_space(4.0);

    // What to do with the rows, and where the page is.
    ui.horizontal(|ui| {
        let add = if sql { tr!("Ligne") } else { tr!("Document") };
        if ui.button(format!("{}  {add}", icon::PLUS)).clicked() {
            if sql {
                if let Some(grid) = &db.data.grid {
                    db.data.edits.added.push(vec![Value::Default; grid.columns.len()]);
                }
            } else {
                db.modal = Some(Modal::Document {
                    row: None,
                    text: "{\n  \n}".to_owned(),
                    error: None,
                });
            }
        }
        let selected = db.data.selection.len();
        let delete = ui.add_enabled(
            selected > 0,
            egui::Button::new(format!("{}  {}", icon::TRASH, tr!("Supprimer"))),
        );
        if delete.clicked() {
            delete_selection(db);
        }
        ui.menu_button(icon::DOWNLOAD_SIMPLE.to_string(), |ui| {
            if ui.button(tr!("Exporter la page en CSV…")).clicked() {
                actions.push(Action::Database(DbAction::Export {
                    tab: tab_id,
                    result: None,
                    json: false,
                }));
                ui.close();
            }
            if ui.button(tr!("Exporter la page en JSON…")).clicked() {
                actions.push(Action::Database(DbAction::Export {
                    tab: tab_id,
                    result: None,
                    json: true,
                }));
                ui.close();
            }
        })
        .response
        .on_hover_text(tr!("Exporter"));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let count = if db.sql() {
                db.data.grid.as_ref().map_or(0, |grid| grid.rows.len())
            } else {
                db.data.documents.len()
            };
            let more = count as u64 >= PAGE;
            if icon_button(ui, p, icon::CARET_RIGHT, tr!("Page suivante"), more && !db.data.loading).clicked() {
                db.page(true);
            }
            let from = db.data.offset + u64::from(count > 0);
            let to = db.data.offset + count as u64;
            let total = db.data.grid.as_ref().and_then(|grid| grid.total_estimate);
            let range = match total {
                Some(total) => tr!(
                    "{from}–{to} sur ~{total}",
                    from,
                    to,
                    total = super::compact(total.max(0) as u64)
                ),
                None => tr!("{from}–{to}", from, to),
            };
            ui.label(small(p, range));
            if icon_button(
                ui,
                p,
                icon::CARET_LEFT,
                tr!("Page précédente"),
                db.data.offset > 0 && !db.data.loading,
            )
            .clicked()
            {
                db.page(false);
            }
            if db.data.loading {
                ui.add(egui::Spinner::new().size(13.0).color(p.muted));
            }
        });
    });
    ui.add_space(6.0);
}

fn delete_selection(db: &mut DbTab) {
    let selection = std::mem::take(&mut db.data.selection);
    if db.sql() {
        let mut added_gone = Vec::new();
        for row in selection {
            match row {
                RowRef::Read(index) => {
                    db.data.edits.deleted.insert(index);
                }
                RowRef::Added(index) => added_gone.push(index),
            }
        }
        added_gone.sort_unstable_by(|a, b| b.cmp(a));
        for index in added_gone {
            if index < db.data.edits.added.len() {
                db.data.edits.added.remove(index);
            }
        }
    } else {
        let ids: Vec<DocumentChange> = selection
            .into_iter()
            .filter_map(|row| match row {
                RowRef::Read(index) => db.document_id(index),
                RowRef::Added(_) => None,
            })
            .map(|id| DocumentChange::Delete { id })
            .collect();
        if !ids.is_empty() {
            let title = trn!(ids.len(), "Supprimer {n} document", "Supprimer {n} documents");
            db.review_documents(ids, title, true);
        }
    }
}

fn pending_bar(ui: &mut Ui, p: &Palette, db: &mut DbTab) {
    let count = db.data.edits.count();
    egui::Frame::new()
        .fill(p.selection)
        .corner_radius(crate::theme::RADIUS)
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // The buttons first: the sentence takes what is left.
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if primary_button(ui, p, tr!("Vérifier et appliquer…"), true).clicked() {
                        db.review_edits();
                    }
                    if ui.button(tr!("Annuler les modifications")).clicked() {
                        db.data.edits = Default::default();
                        db.data.editing = None;
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.label(RichText::new(icon::PENCIL_SIMPLE).color(p.accent));
                        let text = trn!(
                            count,
                            "{n} ligne modifiée, pas encore appliquée",
                            "{n} lignes modifiées, pas encore appliquées"
                        );
                        ui.add(Label::new(RichText::new(text).color(p.text)).truncate());
                    });
                })
            });
        });
    ui.add_space(6.0);
}

/// A first width for a column: enough for its name and its first values.
fn width_of(grid: &Grid, column: usize) -> f32 {
    let longest = grid
        .rows
        .iter()
        .take(40)
        .filter_map(|row| row.get(column).cloned().flatten())
        .map(|value| value.chars().take(60).count())
        .max()
        .unwrap_or(4)
        .max(grid.columns[column].name.chars().count() + 3);
    (longest as f32 * 7.4 + 22.0).clamp(70.0, 340.0)
}

/// What a cell of the page shows now: the edit, else what was read.
fn value_of(db: &DbTab, grid: &Grid, row: RowRef, column: usize) -> (Option<String>, bool) {
    match row {
        RowRef::Read(index) => match db.data.edits.cells.get(&(index, column)) {
            Some(value) => (value.shown().map(str::to_owned), true),
            None => (
                grid.rows
                    .get(index)
                    .and_then(|cells| cells.get(column))
                    .cloned()
                    .flatten(),
                false,
            ),
        },
        RowRef::Added(index) => {
            let value = db.data.edits.added.get(index).and_then(|row| row.get(column));
            match value {
                Some(Value::Text(text)) => (Some(text.clone()), true),
                Some(Value::Null) => (None, true),
                _ => (Some(String::new()), false),
            }
        }
    }
}

fn editable_grid(ui: &mut Ui, p: &Palette, db: &mut DbTab, grid: &Grid) {
    let keyed = grid.columns.iter().any(|column| column.primary_key);
    if !keyed && !grid.columns.is_empty() {
        ui.label(small(
            p,
            tr!("Sans clé primaire, les lignes de cette table ne peuvent qu'être ajoutées ici ; modifiez-les avec une requête."),
        ));
        ui.add_space(4.0);
    }
    if grid.columns.is_empty() {
        ui.label(muted(p, tr!("Aucune colonne.")));
        return;
    }
    let read = grid.rows.len();
    let rows: Vec<RowRef> = (0..read)
        .map(RowRef::Read)
        .chain((0..db.data.edits.added.len()).map(RowRef::Added))
        .collect();
    let mut start_edit: Option<(RowRef, usize, String)> = None;
    let mut commit: Option<(RowRef, usize, Value)> = None;
    let mut cancel_edit = false;
    let mut toggle_row: Option<(RowRef, bool)> = None;
    let mut sort: Option<String> = None;
    let mut menu: Option<CellAsk> = None;

    ScrollArea::horizontal().id_salt("db-grid-h").auto_shrink([false, false]).show(ui, |ui| {
        let mut builder = TableBuilder::new(ui)
            .striped(true)
            .resizable(true)
            .sense(Sense::click())
            .cell_layout(Layout::left_to_right(Align::Center))
            .auto_shrink([false, false])
            .min_scrolled_height(0.0)
            .column(Column::exact(44.0));
        for column in 0..grid.columns.len() {
            builder = builder.column(Column::initial(width_of(grid, column)).at_least(48.0).clip(true));
        }
        builder
            .header(28.0, |mut header| {
                header.col(|ui| {
                    ui.label(small(p, "#"));
                });
                for column in &grid.columns {
                    header.col(|ui| {
                        let mut text = String::new();
                        if column.primary_key {
                            text.push_str(icon::KEY);
                            text.push(' ');
                        }
                        text.push_str(&column.name);
                        if let Some(order) = db.data.order.first().filter(|order| order.column == column.name) {
                            text.push_str(if order.descending { " ↓" } else { " ↑" });
                        }
                        let response = ui
                            .add(Label::new(RichText::new(text).strong().color(p.text)).sense(Sense::click()).truncate())
                            .on_hover_text(format!("{}\n{}", column.name, column.data_type));
                        if response.clicked() {
                            sort = Some(column.name.clone());
                        }
                    });
                }
            })
            .body(|body| {
                body.rows(ROW_HEIGHT, rows.len(), |mut table_row| {
                    let row = rows[table_row.index()];
                    let deleted = matches!(row, RowRef::Read(index) if db.data.edits.deleted.contains(&index));
                    table_row.set_selected(db.data.selection.contains(&row));
                    let (_, response) = table_row.col(|ui| {
                        let label = match row {
                            RowRef::Read(index) => (db.data.offset + index as u64 + 1).to_string(),
                            RowRef::Added(_) => "+".to_owned(),
                        };
                        ui.label(small(p, label));
                    });
                    if response.clicked() {
                        let more = response.ctx.input(|input| input.modifiers.command || input.modifiers.shift);
                        toggle_row = Some((row, more));
                    }
                    for column in 0..grid.columns.len() {
                        let editing_here = matches!(&db.data.editing, Some((at, col, _)) if *at == row && *col == column);
                        let (_, response) = table_row.col(|ui| {
                            if editing_here {
                                if let Some((_, _, buffer)) = &mut db.data.editing {
                                    let edit = ui.add(TextEdit::singleline(buffer).font(mono(12.5)).desired_width(f32::INFINITY));
                                    if !edit.has_focus() && !edit.lost_focus() {
                                        edit.request_focus();
                                    }
                                    if ui.input(|input| input.key_pressed(Key::Escape)) {
                                        cancel_edit = true;
                                    } else if edit.lost_focus() {
                                        commit = Some((row, column, Value::Text(buffer.clone())));
                                    }
                                }
                                return;
                            }
                            let (value, edited) = value_of(db, grid, row, column);
                            if edited {
                                let rect = ui.max_rect();
                                ui.painter().rect_filled(rect, 0.0, p.accent.gamma_multiply(0.16));
                            }
                            let text = match &value {
                                None => null_text(p),
                                Some(text) => {
                                    let shown: String = text.chars().take(300).map(|c| if c == '\n' { '⏎' } else { c }).collect();
                                    let mut text = RichText::new(shown).font(mono(12.5)).color(p.text);
                                    if deleted {
                                        text = text.strikethrough().color(p.danger);
                                    }
                                    text
                                }
                            };
                            ui.add(Label::new(text).truncate().selectable(false));
                        });
                        if editing_here {
                            continue;
                        }
                        if response.double_clicked() && !deleted && (keyed || matches!(row, RowRef::Added(_))) {
                            let (value, _) = value_of(db, grid, row, column);
                            start_edit = Some((row, column, value.unwrap_or_default()));
                        }
                        let value = value_of(db, grid, row, column).0;
                        response.context_menu(|ui| {
                            if ui.button(format!("{}  {}", icon::COPY, tr!("Copier la valeur"))).clicked() {
                                ui.ctx().copy_text(value.clone().unwrap_or_else(|| "NULL".to_owned()));
                                ui.close();
                            }
                            let editable = !deleted && (keyed || matches!(row, RowRef::Added(_)));
                            if editable {
                                if ui.button(format!("{}  {}", icon::PENCIL_SIMPLE, tr!("Modifier"))).clicked() {
                                    menu = Some(CellAsk::Edit(row, column, value.clone().unwrap_or_default()));
                                    ui.close();
                                }
                                if ui.button(tr!("Mettre à NULL")).clicked() {
                                    menu = Some(CellAsk::Set(row, column, Value::Null));
                                    ui.close();
                                }
                                if matches!(row, RowRef::Added(_)) && ui.button(tr!("Valeur par défaut")).clicked() {
                                    menu = Some(CellAsk::Set(row, column, Value::Default));
                                    ui.close();
                                }
                                if matches!(row, RowRef::Read(index) if db.data.edits.cells.contains_key(&(index, column)))
                                    && ui.button(tr!("Rétablir la valeur lue")).clicked()
                                {
                                    menu = Some(CellAsk::Revert(row, column));
                                    ui.close();
                                }
                            }
                            ui.separator();
                            match row {
                                RowRef::Read(index) if deleted => {
                                    if ui.button(tr!("Ne plus supprimer la ligne")).clicked() {
                                        menu = Some(CellAsk::Undelete(index));
                                        ui.close();
                                    }
                                }
                                _ if (keyed || matches!(row, RowRef::Added(_)))
                                    && ui.button(RichText::new(tr!("Supprimer la ligne")).color(p.danger)).clicked() => {
                                        menu = Some(CellAsk::Delete(row));
                                        ui.close();
                                    }
                                _ => {}
                            }
                        });
                    }
                });
            });
    });

    if let Some(column) = sort {
        if db.data.edits.is_empty() {
            db.sort_by(&column);
        } else {
            db.notice = Some((
                tr!("Appliquez ou annulez les modifications avant de trier.").to_owned(),
                true,
            ));
        }
    }
    if let Some((row, more)) = toggle_row {
        if !more {
            let only = db.data.selection.len() == 1 && db.data.selection.contains(&row);
            db.data.selection.clear();
            if !only {
                db.data.selection.insert(row);
            }
        } else if !db.data.selection.remove(&row) {
            db.data.selection.insert(row);
        }
    }
    if cancel_edit {
        db.data.editing = None;
    } else if let Some((row, column, value)) = commit {
        set_cell(db, grid, row, column, value);
        db.data.editing = None;
    }
    if let Some(edit) = start_edit {
        db.data.editing = Some(edit);
    }
    match menu {
        Some(CellAsk::Edit(row, column, value)) => db.data.editing = Some((row, column, value)),
        Some(CellAsk::Set(row, column, value)) => set_cell(db, grid, row, column, value),
        Some(CellAsk::Revert(RowRef::Read(index), column)) => {
            db.data.edits.cells.remove(&(index, column));
        }
        Some(CellAsk::Undelete(index)) => {
            db.data.edits.deleted.remove(&index);
        }
        Some(CellAsk::Delete(RowRef::Read(index))) => {
            db.data.edits.deleted.insert(index);
        }
        Some(CellAsk::Delete(RowRef::Added(index))) if index < db.data.edits.added.len() => {
            db.data.edits.added.remove(index);
        }
        _ => {}
    }
}

enum CellAsk {
    Edit(RowRef, usize, String),
    Set(RowRef, usize, Value),
    Revert(RowRef, usize),
    Undelete(usize),
    Delete(RowRef),
}

/// A value typed into a cell: an edit, unless it is what was read.
fn set_cell(db: &mut DbTab, grid: &Grid, row: RowRef, column: usize, value: Value) {
    match row {
        RowRef::Read(index) => {
            let read = grid
                .rows
                .get(index)
                .and_then(|cells| cells.get(column))
                .cloned()
                .flatten();
            let same = match (&value, &read) {
                (Value::Text(text), Some(read)) => text == read,
                (Value::Null, None) => true,
                _ => false,
            };
            if same {
                db.data.edits.cells.remove(&(index, column));
            } else {
                db.data.edits.cells.insert((index, column), value);
            }
        }
        RowRef::Added(index) => {
            if let Some(cell) = db.data.edits.added.get_mut(index).and_then(|row| row.get_mut(column)) {
                *cell = value;
            }
        }
    }
}

/// MongoDB: the page's documents, one per card, folded to a line.
fn documents(ui: &mut Ui, p: &Palette, db: &mut DbTab) {
    if db.data.documents.is_empty() {
        if db.data.loading {
            ui.add(egui::Spinner::new().color(p.muted));
        } else {
            ui.label(muted(p, tr!("Aucun document.")));
        }
        return;
    }
    let mut edit: Option<usize> = None;
    let mut toggle: Option<usize> = None;
    let mut select: Option<(usize, bool)> = None;
    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        for (index, document) in db.data.documents.iter().enumerate() {
            let open = db.data.expanded.contains(&index);
            let mut selected = db.data.selection.contains(&RowRef::Read(index));
            egui::Frame::new()
                .fill(if selected { p.selection } else { p.surface })
                .corner_radius(crate::theme::RADIUS)
                .inner_margin(egui::Margin::symmetric(8, 2))
                .stroke(egui::Stroke::new(1.0, p.border))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    // The button on the right first: the line takes what is left.
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon_button(ui, p, icon::PENCIL_SIMPLE, tr!("Modifier le document"), true).clicked() {
                                edit = Some(index);
                            }
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                if checkbox(ui, p, &mut selected, "").changed() {
                                    select = Some((index, selected));
                                }
                                let caret = if open { icon::CARET_DOWN } else { icon::CARET_RIGHT };
                                if ui
                                    .add(egui::Button::new(RichText::new(caret).color(p.muted)).frame(false))
                                    .clicked()
                                {
                                    toggle = Some(index);
                                }
                                let line: String = document.split_whitespace().collect::<Vec<_>>().join(" ");
                                let response = ui.add(
                                    Label::new(RichText::new(line).font(mono(12.5)).color(p.text))
                                        .truncate()
                                        .sense(Sense::click()),
                                );
                                if response.double_clicked() {
                                    edit = Some(index);
                                } else if response.clicked() {
                                    toggle = Some(index);
                                }
                            });
                        });
                    });
                    if open {
                        ui.add_space(2.0);
                        ui.add(Label::new(RichText::new(document).font(mono(12.5)).color(p.text)).selectable(true));
                        ui.add_space(6.0);
                    }
                });
            ui.add_space(3.0);
        }
    });
    if let Some(index) = toggle
        && !db.data.expanded.remove(&index)
    {
        db.data.expanded.insert(index);
    }
    if let Some((index, on)) = select {
        if on {
            db.data.selection.insert(RowRef::Read(index));
        } else {
            db.data.selection.remove(&RowRef::Read(index));
        }
    }
    if let Some(index) = edit
        && let Some(text) = db.data.documents.get(index).cloned()
    {
        db.modal = Some(Modal::Document {
            row: Some(index),
            text,
            error: None,
        });
    }
}

/// A grid read only: a result of the query editor.
pub fn result_grid(ui: &mut Ui, p: &Palette, id: egui::Id, grid: &Grid) {
    if grid.columns.is_empty() {
        return;
    }
    ui.push_id(id, |ui| {
        ScrollArea::horizontal()
            .id_salt("result-h")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut builder = TableBuilder::new(ui)
                    .striped(true)
                    .resizable(true)
                    .cell_layout(Layout::left_to_right(Align::Center))
                    .auto_shrink([false, false])
                    .min_scrolled_height(0.0)
                    .column(Column::exact(44.0));
                for column in 0..grid.columns.len() {
                    builder = builder.column(Column::initial(width_of(grid, column)).at_least(48.0).clip(true));
                }
                builder
                    .header(26.0, |mut header| {
                        header.col(|ui| {
                            ui.label(small(p, "#"));
                        });
                        for column in &grid.columns {
                            header.col(|ui| {
                                ui.add(Label::new(RichText::new(&column.name).strong().color(p.text)).truncate())
                                    .on_hover_text(&column.data_type);
                            });
                        }
                    })
                    .body(|body| {
                        body.rows(ROW_HEIGHT, grid.rows.len(), |mut row| {
                            let index = row.index();
                            row.col(|ui| {
                                ui.label(small(p, (index + 1).to_string()));
                            });
                            for value in &grid.rows[index] {
                                let (_, response) = row.col(|ui| {
                                    let text = match value {
                                        None => null_text(p),
                                        Some(text) => {
                                            let shown: String = text
                                                .chars()
                                                .take(300)
                                                .map(|c| if c == '\n' { '⏎' } else { c })
                                                .collect();
                                            RichText::new(shown).font(mono(12.5)).color(p.text)
                                        }
                                    };
                                    ui.add(Label::new(text).truncate().selectable(false));
                                });
                                response.context_menu(|ui| {
                                    if ui
                                        .button(format!("{}  {}", icon::COPY, tr!("Copier la valeur")))
                                        .clicked()
                                    {
                                        ui.ctx().copy_text(value.clone().unwrap_or_else(|| "NULL".to_owned()));
                                        ui.close();
                                    }
                                });
                            }
                        });
                    });
            });
    });
}
