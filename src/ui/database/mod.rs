//! What a database connection's tab draws: the tree of its databases on the
//! left (schemas for PostgreSQL, tables, views, collections), and four
//! views — the rows of a table (`data`), its structure (`structure`), the
//! query editor (`query`), the databases and users of the server (`admin`)
//! — with the windows that show statements before they run (`modals`).
//! The state is `crate::database::DbTab`; what needs the app (connecting
//! again, saving an export) goes out as a [`DbAction`].

mod admin;
mod data;
pub(crate) mod modals;
mod query;
mod structure;

use egui::{
    Align, Color32, Frame, Id, Label, Layout, Margin, Panel, RichText, ScrollArea, Sense, Stroke, TextEdit, Ui,
};
use farfile_core::db::{Admin, Kind, TableInfo, TableKind, TableRef};

use super::Action;
use super::widgets::{icon, icon_button, muted, small};
use crate::database::forms::{ColumnDraft, Form};
use crate::database::{After, DbTab, Modal, Status, View};
use crate::format;
use crate::theme::{Palette, RADIUS, semibold};

/// What the tab asks of the app.
#[derive(Clone, Debug, PartialEq)]
pub enum DbAction {
    /// Connect again (after a failure, or to take a changed password).
    Reconnect(u64),
    /// Save the page shown, or a result of the query editor (by index), as
    /// CSV or JSON.
    Export {
        tab: u64,
        result: Option<usize>,
        json: bool,
    },
}

/// The tab of a database connection.
pub fn show(ui: &mut Ui, p: &Palette, tab_id: u64, title: &str, db: &mut DbTab, actions: &mut Vec<Action>) {
    db.poll();
    header(ui, p, tab_id, title, db, actions);
    match &db.status {
        Status::Ready => {}
        Status::Idle | Status::Connecting => {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.add(egui::Spinner::new().size(22.0).color(p.accent));
                ui.add_space(8.0);
                ui.label(muted(p, tr!("Connexion…")));
            });
            return;
        }
        Status::Failed(why) => {
            let why = why.clone();
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(icon::WARNING_CIRCLE).size(28.0).color(p.danger));
                ui.add_space(6.0);
                ui.add(Label::new(RichText::new(why).color(p.text)).wrap());
                ui.add_space(10.0);
                if ui
                    .button(format!("{}  {}", icon::ARROW_CLOCKWISE, tr!("Réessayer")))
                    .clicked()
                {
                    actions.push(Action::Database(DbAction::Reconnect(tab_id)));
                }
            });
            return;
        }
    }

    Panel::left(Id::new(("db-tree", tab_id)))
        .resizable(true)
        .default_size(250.0)
        .size_range(170.0..=460.0)
        .show_separator_line(true)
        .frame(Frame::new().fill(p.bg).inner_margin(Margin {
            right: 8,
            ..Margin::ZERO
        }))
        .show(ui, |ui| tree(ui, p, db));

    ui.add_space(2.0);
    views_bar(ui, p, db);
    ui.add_space(6.0);
    match db.view {
        View::Data => data::show(ui, p, tab_id, db, actions),
        View::Structure => structure::show(ui, p, db),
        View::Query => query::show(ui, p, tab_id, db, actions),
        View::Admin => admin::show(ui, p, db),
    }
    modals::show(ui.ctx(), p, db);
}

fn header(ui: &mut Ui, p: &Palette, tab_id: u64, title: &str, db: &mut DbTab, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        let glyph = if db.kind == Kind::Mongo {
            icon::LEAF
        } else {
            icon::DATABASE
        };
        ui.label(RichText::new(glyph).size(17.0).color(p.accent));
        ui.label(RichText::new(title).font(semibold(15.0)).color(p.text));
        if !db.version.is_empty() {
            ui.label(small(p, short_version(&db.version)));
        }
        if db.busy() {
            ui.add(egui::Spinner::new().size(13.0).color(p.muted));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if db.status == Status::Ready
                && icon_button(ui, p, icon::ARROW_CLOCKWISE, tr!("Se reconnecter"), true).clicked()
            {
                actions.push(Action::Database(DbAction::Reconnect(tab_id)));
            }
            if let Some((text, failed)) = db.notice.clone() {
                if icon_button(ui, p, icon::X, tr!("Masquer"), true).clicked() {
                    db.notice = None;
                }
                let color = if failed { p.danger } else { p.success };
                let glyph = if failed {
                    icon::WARNING_CIRCLE
                } else {
                    icon::CHECK_CIRCLE
                };
                ui.add(Label::new(RichText::new(format!("{glyph}  {text}")).color(color)).truncate())
                    .on_hover_text(text);
            }
        });
    });
    ui.add_space(4.0);
}

/// `8.4.3`, `PostgreSQL 17.2`: the start of what the server says.
fn short_version(version: &str) -> String {
    version
        .split(" on ")
        .next()
        .unwrap_or(version)
        .split(" (")
        .next()
        .unwrap_or(version)
        .to_owned()
}

fn views_bar(ui: &mut Ui, p: &Palette, db: &mut DbTab) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let data = if db.sql() { tr!("Données") } else { tr!("Documents") };
        let views = [
            (View::Data, icon::ROWS, data),
            (View::Structure, icon::TREE_STRUCTURE, tr!("Structure")),
            (View::Query, icon::CODE, tr!("Requête")),
            (View::Admin, icon::USERS, tr!("Bases et utilisateurs")),
        ];
        for (view, glyph, label) in views {
            let selected = db.view == view;
            let text = RichText::new(format!("{glyph}  {label}")).color(if selected { p.on_accent } else { p.text });
            let mut button = egui::Button::new(text);
            if selected {
                button = button.fill(p.accent);
            }
            if ui.add(button).clicked() {
                db.view = view;
                if view == View::Admin && !db.users.loaded && !db.users.loading {
                    db.load_users();
                }
            }
        }
        if let Some(table) = &db.selected {
            ui.add_space(8.0);
            let place = match &table.schema {
                Some(schema) => format!("{} › {schema} › {}", table.database, table.name),
                None => format!("{} › {}", table.database, table.name),
            };
            ui.add(Label::new(muted(p, place)).truncate());
        }
    });
}

/// Whether a name passes the tree's filter.
fn passes(filter: &str, name: &str) -> bool {
    filter.is_empty() || crate::profiles::fold(name).contains(&crate::profiles::fold(filter))
}

/// `950`, `12 k`, `3,4 M`: a row count at a glance.
pub(crate) fn compact(count: u64) -> String {
    match count {
        0..=999 => count.to_string(),
        1_000..=999_999 => format!(
            "{} k",
            format::decimal(count as f64 / 1_000.0, if count < 10_000 { 1 } else { 0 })
        ),
        _ => format!("{} M", format::decimal(count as f64 / 1_000_000.0, 1)),
    }
}

fn tree(ui: &mut Ui, p: &Palette, db: &mut DbTab) {
    // The buttons first, the filter in what is left: never wider than the
    // panel, which would otherwise grow a little every frame.
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if icon_button(ui, p, icon::PLUS, tr!("Nouvelle base de données…"), true).clicked() {
                db.modal = Some(Modal::Form {
                    form: Box::new(Form::CreateDatabase { name: String::new() }),
                    error: None,
                });
            }
            if icon_button(ui, p, icon::ARROW_CLOCKWISE, tr!("Actualiser"), true).clicked() {
                db.refresh_databases();
                for node in db.databases.clone() {
                    if node.open {
                        if db.kind == Kind::Postgres {
                            for schema in node.schemas.iter().flatten().filter(|schema| schema.open) {
                                db.refresh_tables(&node.info.name, Some(&schema.name));
                            }
                        } else {
                            db.refresh_tables(&node.info.name, None);
                        }
                    }
                }
            }
            ui.add(
                TextEdit::singleline(&mut db.filter)
                    .hint_text(format!("{}  {}", icon::MAGNIFYING_GLASS, tr!("Filtrer")))
                    .desired_width(ui.available_width()),
            );
        })
    });
    ui.add_space(4.0);
    let filter = db.filter.trim().to_owned();
    let mut toggle_db: Option<String> = None;
    let mut toggle_schema: Option<(String, String)> = None;
    let mut select: Option<TableRef> = None;
    let mut ask: Vec<TreeAsk> = Vec::new();
    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        for node in &db.databases {
            let name = &node.info.name;
            let tables_match = node.tables.iter().flatten().any(|table| passes(&filter, &table.name))
                || node
                    .schemas
                    .iter()
                    .flatten()
                    .flat_map(|schema| schema.tables.iter().flatten())
                    .any(|table| passes(&filter, &table.name));
            if !passes(&filter, name) && !tables_match {
                continue;
            }
            let caret = if node.open { icon::CARET_DOWN } else { icon::CARET_RIGHT };
            let current = db.database == *name;
            let response = row(
                ui,
                p,
                caret,
                icon::DATABASE,
                name,
                node.info.size.map(format::size),
                current,
                false,
            );
            if response.clicked() {
                toggle_db = Some(name.clone());
            }
            response.context_menu(|ui| {
                if ui.button(tr!("Requête dans cette base")).clicked() {
                    ask.push(TreeAsk::QueryIn(name.clone()));
                    ui.close();
                }
                let label = if db.kind == Kind::Mongo {
                    tr!("Nouvelle collection…")
                } else {
                    tr!("Nouvelle table…")
                };
                if ui.button(label).clicked() {
                    ask.push(TreeAsk::NewTable(name.clone(), None));
                    ui.close();
                }
                ui.separator();
                if ui
                    .button(RichText::new(tr!("Supprimer la base…")).color(p.danger))
                    .clicked()
                {
                    ask.push(TreeAsk::DropDatabase(name.clone()));
                    ui.close();
                }
            });
            if !node.open {
                continue;
            }
            if node.loading {
                ui.horizontal(|ui| {
                    ui.add_space(26.0);
                    ui.add(egui::Spinner::new().size(12.0).color(p.muted));
                });
            }
            if let Some(schemas) = &node.schemas {
                for schema in schemas {
                    let caret = if schema.open {
                        icon::CARET_DOWN
                    } else {
                        icon::CARET_RIGHT
                    };
                    let response = indented(ui, 14.0, |ui| {
                        row(ui, p, caret, icon::FOLDER_SIMPLE, &schema.name, None, false, false)
                    });
                    if response.clicked() {
                        toggle_schema = Some((name.clone(), schema.name.clone()));
                    }
                    response.context_menu(|ui| {
                        if ui.button(tr!("Nouvelle table…")).clicked() {
                            ask.push(TreeAsk::NewTable(name.clone(), Some(schema.name.clone())));
                            ui.close();
                        }
                    });
                    if schema.open {
                        if schema.loading {
                            indented(ui, 40.0, |ui| ui.add(egui::Spinner::new().size(12.0).color(p.muted)));
                        }
                        for table in schema.tables.iter().flatten() {
                            let reference = TableRef::in_schema(name, &schema.name, &table.name);
                            table_row(ui, p, 28.0, db, &filter, table, reference, &mut select, &mut ask);
                        }
                    }
                }
            }
            for table in node.tables.iter().flatten() {
                let reference = TableRef::new(name, &table.name);
                table_row(ui, p, 14.0, db, &filter, table, reference, &mut select, &mut ask);
            }
        }
        if db.databases.is_empty() {
            ui.label(muted(p, tr!("Aucune base visible pour cet utilisateur.")));
        }
    });

    if let Some(name) = toggle_db {
        db.toggle_database(&name);
    }
    if let Some((database, schema)) = toggle_schema {
        db.toggle_schema(&database, &schema);
    }
    if let Some(table) = select {
        db.select(table);
    }
    for request in ask {
        tree_request(db, request);
    }
}

/// What a menu of the tree asked for.
enum TreeAsk {
    QueryIn(String),
    NewTable(String, Option<String>),
    DropDatabase(String),
    Rename(TableRef),
    Truncate(TableRef),
    Drop(TableRef),
}

fn tree_request(db: &mut DbTab, request: TreeAsk) {
    match request {
        TreeAsk::QueryIn(database) => {
            db.database = database;
            db.view = View::Query;
        }
        TreeAsk::NewTable(database, schema) => {
            let columns = if db.kind == Kind::Mongo {
                Vec::new()
            } else {
                vec![ColumnDraft {
                    name: "id".to_owned(),
                    data_type: match db.kind {
                        Kind::Postgres => "bigint".to_owned(),
                        _ => "bigint unsigned".to_owned(),
                    },
                    nullable: false,
                    auto_increment: true,
                    primary: true,
                    ..ColumnDraft::new()
                }]
            };
            db.modal = Some(Modal::Form {
                form: Box::new(Form::CreateTable {
                    database,
                    schema,
                    name: String::new(),
                    columns,
                }),
                error: None,
            });
        }
        TreeAsk::DropDatabase(name) => db.review(
            Admin::DropDatabase { name: name.clone() },
            tr!("Supprimer la base « {name} »", name),
            After::Databases,
            true,
        ),
        TreeAsk::Rename(table) => {
            db.modal = Some(Modal::Form {
                form: Box::new(Form::RenameTable {
                    to: table.name.clone(),
                    table,
                }),
                error: None,
            });
        }
        TreeAsk::Truncate(table) => db.review(
            Admin::TruncateTable { table: table.clone() },
            tr!("Vider « {name} »", name = table.name),
            After::Table(table),
            true,
        ),
        TreeAsk::Drop(table) => db.review(
            Admin::DropTable { table: table.clone() },
            tr!("Supprimer « {name} »", name = table.name),
            After::TableGone(table),
            true,
        ),
    }
}

#[allow(clippy::too_many_arguments)]
fn table_row(
    ui: &mut Ui,
    p: &Palette,
    indent: f32,
    db: &DbTab,
    filter: &str,
    table: &TableInfo,
    reference: TableRef,
    select: &mut Option<TableRef>,
    ask: &mut Vec<TreeAsk>,
) {
    if !passes(filter, &table.name) {
        return;
    }
    let glyph = match table.kind {
        TableKind::View | TableKind::MaterializedView => icon::EYE,
        TableKind::Collection => icon::BRACKETS_CURLY,
        _ => icon::TABLE,
    };
    let selected = db.selected.as_ref() == Some(&reference);
    let detail = table.rows.map(|rows| compact(rows.max(0) as u64));
    let response = indented(ui, indent, |ui| {
        row(ui, p, "", glyph, &table.name, detail, selected, true)
    });
    let response = match (&table.size, table.comment.is_empty()) {
        (Some(size), true) => response.on_hover_text(format::size(*size)),
        (Some(size), false) => response.on_hover_text(format!("{}\n{}", format::size(*size), table.comment)),
        (None, false) => response.on_hover_text(&table.comment),
        (None, true) => response,
    };
    if response.clicked() {
        *select = Some(reference.clone());
    }
    response.context_menu(|ui| {
        if ui.button(tr!("Renommer…")).clicked() {
            ask.push(TreeAsk::Rename(reference.clone()));
            ui.close();
        }
        if ui.button(tr!("Vider…")).clicked() {
            ask.push(TreeAsk::Truncate(reference.clone()));
            ui.close();
        }
        ui.separator();
        if ui.button(RichText::new(tr!("Supprimer…")).color(p.danger)).clicked() {
            ask.push(TreeAsk::Drop(reference.clone()));
            ui.close();
        }
    });
}

fn indented<R>(ui: &mut Ui, by: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.add_space(by);
        add(ui)
    })
    .inner
}

/// A line of the tree: a caret (or room for one), an icon, a name, and a
/// figure on the right.
#[allow(clippy::too_many_arguments)]
fn row(
    ui: &mut Ui,
    p: &Palette,
    caret: &str,
    glyph: &str,
    name: &str,
    detail: Option<String>,
    selected: bool,
    leaf: bool,
) -> egui::Response {
    let height = 24.0;
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if selected {
            painter.rect_filled(rect, RADIUS, p.selection);
        } else if response.hovered() {
            painter.rect_filled(rect, RADIUS, p.surface_hover);
        }
        let mut x = rect.left() + 4.0;
        let y = rect.center().y;
        if !leaf {
            painter.text(
                egui::pos2(x + 6.0, y),
                egui::Align2::CENTER_CENTER,
                caret,
                egui::FontId::proportional(12.0),
                p.muted,
            );
            x += 14.0;
        }
        painter.text(
            egui::pos2(x + 8.0, y),
            egui::Align2::CENTER_CENTER,
            glyph,
            egui::FontId::proportional(14.0),
            if leaf { p.muted } else { p.accent },
        );
        x += 20.0;
        let right = match &detail {
            Some(detail) => {
                let galley = painter.layout_no_wrap(detail.clone(), egui::FontId::proportional(11.5), p.faint);
                let at = egui::pos2(rect.right() - galley.size().x - 6.0, y - galley.size().y / 2.0);
                let left = at.x;
                painter.galley(at, galley, p.faint);
                left - 6.0
            }
            None => rect.right() - 4.0,
        };
        let text = painter.layout(
            name.to_owned(),
            egui::FontId::proportional(13.0),
            p.text,
            (right - x).max(10.0),
        );
        // One line: what does not fit is cut, the whole name is in the tooltip.
        let clip = egui::Rect::from_min_max(egui::pos2(x, rect.top()), egui::pos2(right, rect.bottom()));
        painter.with_clip_rect(clip).galley(
            egui::pos2(x, y - text.rows.first().map_or(7.0, |row| row.height() / 2.0)),
            text,
            p.text,
        );
    }
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(name)
}

/// A frame for the cards and lists of the views.
fn card(p: &Palette) -> Frame {
    Frame::new()
        .fill(p.surface)
        .corner_radius(RADIUS)
        .inner_margin(Margin::same(10))
        .stroke(Stroke::new(1.0, p.border))
}

/// A section title of a view.
fn heading(ui: &mut Ui, p: &Palette, text: &str) {
    ui.label(RichText::new(text).font(semibold(14.0)).color(p.text));
    ui.add_space(4.0);
}

/// The look of NULL in grids: faint, in italics, never mistaken for text.
fn null_text(p: &Palette) -> RichText {
    RichText::new("NULL").italics().color(p.faint)
}

/// A monospace font of the editor's size.
fn mono(size: f32) -> egui::FontId {
    egui::FontId::monospace(size)
}

/// The colour of a stretch of the query editor.
fn token_color(p: &Palette, token: crate::database::highlight::Token) -> Color32 {
    use crate::database::highlight::Token;
    match token {
        Token::Plain => p.text,
        Token::Keyword => p.accent,
        Token::Text => p.success,
        Token::Number => p.folder,
        Token::Comment => p.faint,
        Token::Name => {
            if p.dark {
                Color32::from_rgb(0xd5, 0x8f, 0xe6)
            } else {
                Color32::from_rgb(0x8a, 0x3f, 0xb0)
            }
        }
    }
}
