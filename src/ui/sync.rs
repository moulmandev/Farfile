//! The dialog of the synchronisation and the phone app: setting it up (a
//! new one in a bucket, or joining one with a pairing code), then where it
//! stands, the devices, and the QR code that pairs a phone (see
//! `crate::sync` for what travels, and `crate::app::sync` for what the app
//! does with the answers).

use egui::{Align, Button, Color32, ComboBox, Frame, Label, Layout, Rect, RichText, Sense, TextEdit, Ui, vec2};

use super::dialogs::Outcome;
use super::widgets::{checkbox, danger_button, icon, muted, primary_button, small};
use crate::sync::{Peer, Status};
use crate::theme::{Palette, RADIUS, semibold};

#[derive(Clone, Debug, PartialEq)]
pub enum SyncAction {
    /// Show the dialog: the set-up, or where it stands.
    Open,
}

pub enum SyncDialog {
    Setup(Box<SetupForm>),
    Status(Box<StatusView>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetupMode {
    /// A new synchronisation, its file in a bucket of the user's.
    Create,
    /// The one of another computer, with its pairing code.
    Join,
}

/// A connection that can hold the file.
#[derive(Clone, Debug, PartialEq)]
pub struct StoreChoice {
    pub id: String,
    pub name: String,
    /// SFTP rather than S3.
    pub sftp: bool,
    /// Why it cannot hold the file, when it cannot: a login only through the
    /// SSH agent, a jump host…
    pub problem: Option<String>,
}

pub struct SetupForm {
    pub mode: SetupMode,
    /// The S3 and SFTP connections to choose from.
    pub connections: Vec<StoreChoice>,
    pub profile: String,
    pub bucket: String,
    pub prefix: String,
    pub phone_alerts: bool,
    pub server: String,
    pub code: String,
    /// Why the last try failed.
    pub error: Option<String>,
}

/// Where it stands; the app brings `status` and `peers` up to date every
/// frame.
pub struct StatusView {
    /// Where the file is, without credentials.
    pub store: String,
    pub key_id: String,
    pub status: Status,
    pub peers: Vec<Peer>,
    pub phone_alerts: bool,
    /// The ntfy server of the alerts; empty when they were never set up.
    pub server: String,
    /// The pairing code, while it shows.
    pub code: Option<String>,
    /// What the last test said, and whether it failed.
    pub note: Option<(String, bool)>,
    pub choice: Option<StatusChoice>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StatusChoice {
    SyncNow,
    ShowCode,
    HideCode,
    CopyCode,
    SendTest,
    /// Alerts on or off, through this server.
    SetPhoneAlerts(bool, String),
    Disable,
}

const WIDTH: f32 = 500.0;

pub fn dialog(ui: &mut Ui, p: &Palette, dialog: &mut SyncDialog, outcome: &mut Outcome) {
    ui.set_width(WIDTH);
    ui.label(
        RichText::new(tr!("Synchronisation et téléphone"))
            .font(semibold(17.0))
            .color(p.text),
    );
    ui.add_space(4.0);
    match dialog {
        SyncDialog::Setup(form) => setup(ui, p, form, outcome),
        SyncDialog::Status(view) => status(ui, p, view, outcome),
    }
}

fn setup(ui: &mut Ui, p: &Palette, form: &mut SetupForm, outcome: &mut Outcome) {
    ui.add(
        Label::new(muted(
            p,
            tr!(
                "Gardez les mêmes connexions sur vos ordinateurs et dans l'app mobile de Farfile, et recevez les \
                 alertes du tableau de bord sur votre téléphone. Tout est chiffré de bout en bout : l'emplacement \
                 choisi ne voit qu'un fichier illisible."
            ),
        ))
        .wrap(),
    );
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.radio_value(&mut form.mode, SetupMode::Create, tr!("Créer dans un bucket ou sur un serveur"));
        ui.radio_value(&mut form.mode, SetupMode::Join, tr!("Rejoindre avec un code"));
    });
    ui.add_space(8.0);

    match form.mode {
        SetupMode::Create => {
            if form.connections.is_empty() {
                ui.add(
                    Label::new(muted(
                        p,
                        tr!(
                            "Ajoutez d'abord une connexion S3 (AWS, Wasabi, MinIO…) ou SFTP : le fichier de \
                             synchronisation y sera rangé."
                        ),
                    ))
                    .wrap(),
                );
            } else {
                ui.label(small(p, tr!("Connexion")));
                let label = |choice: &StoreChoice| format!("{}  ·  {}", choice.name, if choice.sftp { "SFTP" } else { "S3" });
                let chosen = form
                    .connections
                    .iter()
                    .find(|choice| choice.id == form.profile)
                    .map_or_else(|| tr!("Choisir…").to_owned(), label);
                ComboBox::from_id_salt("sync-connection")
                    .width(WIDTH - 20.0)
                    .selected_text(chosen)
                    .show_ui(ui, |ui| {
                        for choice in &form.connections {
                            ui.selectable_value(&mut form.profile, choice.id.clone(), label(choice));
                        }
                    });
                ui.add_space(6.0);
                let chosen = form.connections.iter().find(|choice| choice.id == form.profile).cloned();
                let sftp = chosen.as_ref().is_some_and(|choice| choice.sftp);
                if sftp {
                    ui.label(small(p, tr!("Dossier sur le serveur")));
                    ui.add(
                        TextEdit::singleline(&mut form.prefix)
                            .desired_width(WIDTH - 20.0)
                            .margin(egui::Margin::symmetric(10, 7)),
                    );
                    ui.label(small(p, tr!("Depuis le dossier personnel du compte, sauf s'il commence par /.")));
                } else {
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.label(small(p, tr!("Bucket")));
                            ui.add(TextEdit::singleline(&mut form.bucket).desired_width(230.0).margin(egui::Margin::symmetric(10, 7)));
                        });
                        ui.vertical(|ui| {
                            ui.label(small(p, tr!("Dossier")));
                            ui.add(TextEdit::singleline(&mut form.prefix).desired_width(230.0).margin(egui::Margin::symmetric(10, 7)));
                        });
                    });
                }
                ui.add_space(4.0);
                let note = if sftp {
                    tr!(
                        "Le code d'appairage contiendra le mot de passe ou la clé privée de cette connexion : un \
                         compte limité à ce dossier est préférable."
                    )
                } else {
                    tr!(
                        "Le code d'appairage contiendra la clé d'accès de cette connexion : une clé limitée à ce \
                         bucket est préférable."
                    )
                };
                ui.add(Label::new(small(p, note)).wrap());
                if let Some(problem) = chosen.as_ref().and_then(|choice| choice.problem.as_ref()) {
                    ui.add_space(4.0);
                    ui.add(Label::new(RichText::new(format!("{}  {problem}", icon::WARNING_CIRCLE)).color(p.danger)).wrap());
                }
                ui.add_space(8.0);
                checkbox(ui, p, &mut form.phone_alerts, tr!("Envoyer les alertes du tableau de bord au téléphone"));
                if form.phone_alerts {
                    ui.add_space(4.0);
                    ui.label(small(p, tr!("Serveur ntfy")));
                    ui.add(TextEdit::singleline(&mut form.server).desired_width(WIDTH - 20.0).margin(egui::Margin::symmetric(10, 7)));
                    ui.add(
                        Label::new(small(
                            p,
                            tr!("Les alertes y passent chiffrées. ntfy.sh est gratuit ; vous pouvez aussi héberger le vôtre."),
                        ))
                        .wrap(),
                    );
                }
            }
        }
        SetupMode::Join => {
            ui.add(
                Label::new(muted(
                    p,
                    tr!("Sur l'autre ordinateur, ouvrez ce même dialogue, affichez le code d'appairage et copiez-le ici."),
                ))
                .wrap(),
            );
            ui.add_space(6.0);
            ui.add(
                TextEdit::multiline(&mut form.code)
                    .desired_width(WIDTH - 20.0)
                    .desired_rows(4)
                    .hint_text("farfile://pair#…")
                    .margin(egui::Margin::symmetric(10, 7)),
            );
        }
    }

    if let Some(error) = &form.error {
        ui.add_space(8.0);
        ui.add(Label::new(RichText::new(format!("{}  {error}", icon::WARNING_CIRCLE)).color(p.danger)).wrap());
    }

    ui.add_space(14.0);
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let ready = match form.mode {
            SetupMode::Create => match form.connections.iter().find(|choice| choice.id == form.profile) {
                Some(choice) if choice.sftp => choice.problem.is_none(),
                Some(_) => !form.bucket.trim().is_empty(),
                None => false,
            },
            SetupMode::Join => !form.code.trim().is_empty(),
        };
        if primary_button(ui, p, tr!("Activer"), ready).clicked() {
            *outcome = Outcome::Confirmed;
        }
        if ui.button(tr!("Annuler")).clicked() {
            *outcome = Outcome::Cancelled;
        }
    });
}

fn status(ui: &mut Ui, p: &Palette, view: &mut StatusView, outcome: &mut Outcome) {
    let choose = |choice: StatusChoice, outcome: &mut Outcome, view_choice: &mut Option<StatusChoice>| {
        *view_choice = Some(choice);
        *outcome = Outcome::Confirmed;
    };

    ui.label(muted(p, tr!("Fichier chiffré dans {store}", store = view.store)));
    // The same on every paired device: tells two set-ups apart.
    ui.label(small(p, tr!("Clé {id}", id = view.key_id)));
    ui.add_space(6.0);
    let line = match &view.status {
        Status::Off => RichText::new(tr!("En attente…")).color(p.muted),
        Status::Running => RichText::new(format!("{}  {}", icon::ARROWS_CLOCKWISE, tr!("Synchronisation…"))).color(p.muted),
        Status::Done { at, changes: 0 } => RichText::new(format!(
            "{}  {}",
            icon::CHECK_CIRCLE,
            tr!("Synchronisé à {time}", time = at.format("%H:%M"))
        ))
        .color(p.success),
        Status::Done { at, changes } => RichText::new(format!(
            "{}  {}",
            icon::CHECK_CIRCLE,
            trn!(
                *changes,
                "Synchronisé à {time} · {n} changement reçu",
                "Synchronisé à {time} · {n} changements reçus",
                time = at.format("%H:%M")
            )
        ))
        .color(p.success),
        Status::Failed { at, message } => RichText::new(format!(
            "{}  {}",
            icon::WARNING_CIRCLE,
            tr!("Échec à {time} : {message}", time = at.format("%H:%M"), message)
        ))
        .color(p.danger),
    };
    ui.add(Label::new(line).wrap());

    if !view.peers.is_empty() {
        ui.add_space(10.0);
        ui.label(small(p, tr!("Appareils")));
        Frame::new().fill(p.surface).corner_radius(RADIUS).inner_margin(10).show(ui, |ui| {
            ui.set_width(ui.available_width());
            for peer in &view.peers {
                let glyph = match peer.platform.as_str() {
                    "android" | "ios" => icon::DEVICE_MOBILE,
                    _ => icon::DESKTOP,
                };
                let name = if peer.this_one {
                    tr!("{name} (cet ordinateur)", name = peer.name)
                } else {
                    peer.name.clone()
                };
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{glyph}  {name}")).color(p.text));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let seen = peer.seen.format(tr!("%d/%m/%Y à %H:%M")).to_string();
                        ui.label(small(p, seen));
                    });
                });
            }
        });
    }

    // The phone.
    ui.add_space(12.0);
    ui.label(RichText::new(tr!("Téléphone")).strong().color(p.text));
    ui.add_space(2.0);
    let mut alerts = view.phone_alerts;
    if checkbox(ui, p, &mut alerts, tr!("Envoyer les alertes du tableau de bord au téléphone")).changed() {
        let server = if view.server.trim().is_empty() {
            farfile_core::push::DEFAULT_SERVER.to_owned()
        } else {
            view.server.clone()
        };
        choose(StatusChoice::SetPhoneAlerts(alerts, server), outcome, &mut view.choice);
    }
    if view.phone_alerts {
        ui.label(small(p, tr!("Par {server}, chiffrées de bout en bout.", server = view.server)));
        if let Some((note, failed)) = &view.note {
            let color = if *failed { p.danger } else { p.success };
            ui.add(Label::new(RichText::new(note).size(12.0).color(color)).wrap());
        }
    }

    ui.add_space(8.0);
    match &view.code {
        None => {
            ui.horizontal(|ui| {
                if ui.button(format!("{}  {}", icon::QR_CODE, tr!("Associer un téléphone…"))).clicked() {
                    choose(StatusChoice::ShowCode, outcome, &mut view.choice);
                }
                if view.phone_alerts && ui.button(tr!("Envoyer une alerte de test")).clicked() {
                    choose(StatusChoice::SendTest, outcome, &mut view.choice);
                }
            });
        }
        Some(code) => {
            Frame::new().fill(p.surface).corner_radius(RADIUS).inner_margin(12).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.vertical_centered(|ui| {
                    qr_code(ui, code, 300.0);
                });
                ui.add_space(8.0);
                ui.add(
                    Label::new(muted(
                        p,
                        tr!(
                            "Dans l'app Farfile du téléphone, touchez « Scanner le QR code ». Un autre ordinateur \
                             peut coller le code avec « Rejoindre avec un code »."
                        ),
                    ))
                    .wrap(),
                );
                ui.add(
                    Label::new(
                        RichText::new(format!(
                            "{}  {}",
                            icon::WARNING,
                            tr!("Ce code donne accès à vos connexions et à leurs mots de passe : ne le partagez pas.")
                        ))
                        .size(12.0)
                        .color(p.text),
                    )
                    .wrap(),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.button(format!("{}  {}", icon::COPY, tr!("Copier le code"))).clicked() {
                        choose(StatusChoice::CopyCode, outcome, &mut view.choice);
                    }
                    if ui.button(tr!("Masquer")).clicked() {
                        choose(StatusChoice::HideCode, outcome, &mut view.choice);
                    }
                });
            });
        }
    }

    ui.add_space(14.0);
    ui.horizontal(|ui| {
        if danger_button(ui, p, tr!("Désactiver")).clicked() {
            choose(StatusChoice::Disable, outcome, &mut view.choice);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.button(tr!("Fermer")).clicked() {
                *outcome = Outcome::Cancelled;
            }
            let running = view.status == Status::Running;
            if ui.add_enabled(!running, Button::new(tr!("Synchroniser maintenant"))).clicked() {
                choose(StatusChoice::SyncNow, outcome, &mut view.choice);
            }
        });
    });
}

/// Draws `text` as a QR code, dark on white whatever the theme (what
/// cameras read best), with its quiet zone.
pub fn qr_code(ui: &mut Ui, text: &str, size: f32) {
    let Ok(code) = qrcode::QrCode::with_error_correction_level(text.as_bytes(), qrcode::EcLevel::L) else {
        ui.label(tr!("Code trop long pour un QR code"));
        return;
    };
    let width = code.width();
    let colors = code.to_colors();
    const QUIET: usize = 4;
    let modules = width + 2 * QUIET;
    let cell = (size / modules as f32).floor().max(1.0);
    let side = cell * modules as f32;
    let (rect, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, Color32::WHITE);
    let origin = rect.min.round() + vec2((QUIET as f32) * cell, (QUIET as f32) * cell);
    for y in 0..width {
        // One rectangle per run of dark modules: far fewer shapes.
        let mut x = 0;
        while x < width {
            if colors[y * width + x] != qrcode::Color::Dark {
                x += 1;
                continue;
            }
            let start = x;
            while x < width && colors[y * width + x] == qrcode::Color::Dark {
                x += 1;
            }
            let min = origin + vec2(start as f32 * cell, y as f32 * cell);
            painter.rect_filled(Rect::from_min_size(min, vec2((x - start) as f32 * cell, cell)), 0.0, Color32::BLACK);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_pairing_code_fits_a_qr_code() {
        let key = farfile_core::crypto::SyncKey::generate().unwrap();
        let pairing = farfile_core::pairing::Pairing::new(
            "A-RATHER-LONG-COMPUTER-NAME".to_owned(),
            farfile_core::store::StoreSpec::S3 {
                endpoint: "https://s3.eu-west-2.wasabisys.com".to_owned(),
                region: "eu-west-2".to_owned(),
                bucket: "a-bucket.with.dots.example.com".to_owned(),
                prefix: "apps/farfile".to_owned(),
                access_key: "ABCDEFGHIJKLMNOPQRST".to_owned(),
                secret_key: "abcdefghijklmnopqrstuvwxyz0123456789ABCD".to_owned(),
                path_style: true,
            },
            &key,
            Some(farfile_core::pairing::PushSpec {
                server: "https://ntfy.example.org".to_owned(),
            }),
        );
        let code = qrcode::QrCode::with_error_correction_level(pairing.encode().as_bytes(), qrcode::EcLevel::L).unwrap();
        // Version 20 or below: modules large enough at 300 points.
        assert!(code.width() <= 97, "{} modules", code.width());
    }
}
