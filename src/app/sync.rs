//! The synchronisation in the app: rounds started from the frame loop,
//! what they bring applied to the connections and preferences, the dialog's
//! answers, and where phone alerts go (see `crate::sync`).

use farfile_core::doc::Device;
use farfile_core::pairing::{Pairing, PushSpec};

use super::{App, is_dev};
use crate::profiles::{self, Protocol};
use crate::sync::{self, Changes, Report, Snapshot, Status, phone};
use crate::ui::dialogs::Dialog;
use crate::ui::sync::{SetupForm, SetupMode, StatusChoice, StatusView, SyncAction, SyncDialog};

/// The app's side of the synchronisation.
pub struct SyncState {
    pub syncer: sync::Syncer,
    /// Read once from the credential store, then kept.
    pairing: Option<Pairing>,
}

impl SyncState {
    pub fn new(ctx: &egui::Context, settings: &sync::SyncSettings) -> Self {
        // A script run brings its own pairing (`S3V_DEV_SYNC`), never the
        // user's.
        let pairing = if settings.enabled || crate::dev::active() { sync::load_pairing() } else { None };
        let state = Self {
            syncer: sync::Syncer::new(ctx),
            pairing,
        };
        state.route_alerts(settings);
        state
    }

    /// Phones get the dashboard's alerts while the synchronisation is on,
    /// alerts are wanted, and the pairing names an ntfy server.
    fn route_alerts(&self, settings: &sync::SyncSettings) {
        let on = settings.enabled || crate::dev::active();
        let target = self.pairing.as_ref().filter(|_| on && settings.phone_alerts).and_then(|pairing| {
            Some(phone::Target {
                key: pairing.key()?,
                server: pairing.push.as_ref()?.server.clone(),
                device: settings.name(),
            })
        });
        phone::configure(target);
    }

    /// Something that travels was saved.
    pub fn touch(&self) {
        self.syncer.touch();
    }
}

impl App {
    /// Once a frame: what finished, the dialog kept up to date, the next
    /// round when it is due.
    pub(super) fn sync_frame(&mut self, ctx: &egui::Context, now: f64) {
        let was_failing = matches!(self.sync.syncer.status, Status::Failed { .. });
        for report in self.sync.syncer.reports() {
            match report {
                Report::Done { changes, .. } => self.apply_sync(changes, now),
                Report::Failed(message) => {
                    // Said once, not at every round while it lasts.
                    if !was_failing && !matches!(self.dialog, Some(Dialog::Sync(_))) {
                        self.toast(now, tr!("Synchronisation impossible : {message}", message), true);
                    }
                }
                Report::TestSent => self.sync_note(tr!("Alerte de test envoyée.").to_owned(), false, now),
                Report::TestFailed(message) => {
                    self.sync_note(tr!("Alerte de test non envoyée : {message}", message), true, now)
                }
            }
        }
        if let Some(Dialog::Sync(SyncDialog::Status(view))) = &mut self.dialog {
            view.status = self.sync.syncer.status.clone();
            view.peers = self.sync.syncer.peers.clone();
        }

        if !self.sync_on() {
            return;
        }
        let Some(pairing) = self.sync.pairing.clone() else {
            return;
        };
        if self.sync.syncer.due(now) {
            let me = Device {
                name: self.settings.sync.name(),
                platform: sync::platform().to_owned(),
                seen: 0,
            };
            let snapshot = self.sync_snapshot();
            self.sync.syncer.start(pairing, me, snapshot, now);
        }
        // Frames only come with events: ask for one when the next round
        // is due.
        let wait = (self.sync.syncer.next() - now).clamp(0.2, sync::EVERY.as_secs_f64());
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
    }

    /// Set up and on; a script run is on with the pairing it brings.
    fn sync_on(&self) -> bool {
        self.sync.pairing.is_some() && (self.settings.sync.enabled || crate::dev::active())
    }

    fn sync_snapshot(&self) -> Snapshot {
        Snapshot {
            profiles: self
                .profiles
                .iter()
                .filter(|profile| !is_dev(&profile.id) && profile.protocol != Protocol::Local)
                .cloned()
                .collect(),
            folders: self.settings.folders.clone(),
            monitor: sync::SharedMonitor::of(&self.settings.monitor),
        }
    }

    /// What another device changed, applied here.
    fn apply_sync(&mut self, changes: Changes, now: f64) {
        let count = changes.count();
        if count == 0 {
            return;
        }
        let mut profiles_changed = false;
        for (id, profile) in changes.profiles {
            if is_dev(&id) {
                continue;
            }
            match profile {
                Some(profile) => match self.profiles.iter_mut().find(|existing| existing.id == id) {
                    Some(existing) => *existing = profile,
                    None => self.profiles.push(profile),
                },
                None => {
                    // Its tabs stay open, as after a crash of the list: the
                    // user closes them.
                    self.profiles.retain(|existing| existing.id != id);
                }
            }
            profiles_changed = true;
        }
        if profiles_changed && let Err(error) = self.persist_profiles() {
            self.toast(now, super::save_failed(&error), true);
        }
        let mut settings_changed = false;
        if let Some(folders) = changes.folders {
            self.settings.folders = folders;
            settings_changed = true;
        }
        if let Some(monitor) = changes.monitor {
            let mine = &mut self.settings.monitor;
            mine.watched = monitor.watched;
            mine.rules = monitor.rules;
            mine.overrides = monitor.overrides;
            self.monitor.monitor.apply(&self.settings.monitor);
            settings_changed = true;
        }
        if settings_changed {
            self.save_settings();
        }
        self.toast(
            now,
            trn!(count, "Synchronisation : {n} changement reçu", "Synchronisation : {n} changements reçus"),
            false,
        );
    }

    fn sync_note(&mut self, text: String, failed: bool, now: f64) {
        if let Some(Dialog::Sync(SyncDialog::Status(view))) = &mut self.dialog {
            view.note = Some((text, failed));
        } else {
            self.toast(now, text, failed);
        }
    }

    pub(super) fn apply_sync_action(&mut self, action: SyncAction) {
        match action {
            SyncAction::Open => {
                let dialog = self.sync_dialog();
                self.open_dialog(Dialog::Sync(dialog));
            }
        }
    }

    fn sync_dialog(&self) -> SyncDialog {
        match (&self.sync.pairing, self.sync_on()) {
            (Some(pairing), true) => SyncDialog::Status(Box::new(self.status_view(pairing))),
            _ => {
                let connections: Vec<(String, String)> = self
                    .profiles
                    .iter()
                    // A script's own connections are offered too: they only
                    // exist in its runs.
                    .filter(|profile| profile.protocol == Protocol::S3)
                    .map(|profile| (profile.id.clone(), profile.title().to_owned()))
                    .collect();
                let profile = connections.first().map(|(id, _)| id.clone()).unwrap_or_default();
                let mut form = SetupForm {
                    mode: SetupMode::Create,
                    connections,
                    profile: String::new(),
                    bucket: String::new(),
                    prefix: sync::DEFAULT_PREFIX.to_owned(),
                    phone_alerts: true,
                    server: farfile_core::push::DEFAULT_SERVER.to_owned(),
                    code: String::new(),
                    error: None,
                };
                self.choose_sync_connection(&mut form, profile);
                SyncDialog::Setup(Box::new(form))
            }
        }
    }

    /// The bucket offered is the one the connection opens on, if any.
    fn choose_sync_connection(&self, form: &mut SetupForm, id: String) {
        if let Some(profile) = self.profiles.iter().find(|profile| profile.id == id)
            && form.bucket.trim().is_empty()
        {
            form.bucket = profile
                .initial_path
                .trim_matches('/')
                .split('/')
                .next()
                .unwrap_or_default()
                .to_owned();
        }
        form.profile = id;
    }

    fn status_view(&self, pairing: &Pairing) -> StatusView {
        StatusView {
            store: pairing.store.describe(),
            key_id: pairing.key().map(|key| key.id_hex()).unwrap_or_default(),
            status: self.sync.syncer.status.clone(),
            peers: self.sync.syncer.peers.clone(),
            phone_alerts: self.settings.sync.phone_alerts && pairing.push.is_some(),
            server: pairing.push.as_ref().map(|push| push.server.clone()).unwrap_or_default(),
            code: None,
            note: None,
            choice: None,
        }
    }

    /// The dialog was answered: set up, or one of the buttons of where it
    /// stands (which keep the dialog open).
    pub(super) fn sync_dialog_done(&mut self, dialog: SyncDialog, ctx: &egui::Context, now: f64) {
        match dialog {
            SyncDialog::Setup(mut form) => match self.set_up_sync(&form) {
                Ok(pairing) => {
                    self.sync.pairing = Some(pairing.clone());
                    self.settings.sync.enabled = true;
                    self.settings.sync.phone_alerts = pairing.push.is_some();
                    self.save_settings();
                    self.sync.route_alerts(&self.settings.sync);
                    self.sync.syncer.soon();
                    let view = self.status_view(&pairing);
                    self.dialog = Some(Dialog::Sync(SyncDialog::Status(Box::new(view))));
                }
                Err(error) => {
                    form.error = Some(format!("{error:#}"));
                    self.dialog = Some(Dialog::Sync(SyncDialog::Setup(form)));
                }
            },
            SyncDialog::Status(mut view) => {
                let Some(choice) = view.choice.take() else { return };
                match choice {
                    StatusChoice::SyncNow => self.sync.syncer.soon(),
                    StatusChoice::ShowCode => view.code = self.sync.pairing.as_ref().map(Pairing::encode),
                    StatusChoice::HideCode => view.code = None,
                    StatusChoice::CopyCode => {
                        if let Some(code) = &view.code {
                            ctx.copy_text(code.clone());
                            self.toast(now, tr!("Code d'appairage copié"), false);
                        }
                    }
                    StatusChoice::SendTest => {
                        if let Some(pairing) = self.sync.pairing.clone() {
                            view.note = Some((tr!("Envoi…").to_owned(), false));
                            let alert = phone::test_alert(&self.settings.sync.name());
                            self.sync.syncer.send_test(pairing, alert);
                        }
                    }
                    StatusChoice::SetPhoneAlerts(on, server) => self.set_phone_alerts(&mut view, on, server, now),
                    StatusChoice::Disable => {
                        sync::forget_pairing();
                        self.sync.pairing = None;
                        self.settings.sync.enabled = false;
                        self.save_settings();
                        self.sync.route_alerts(&self.settings.sync);
                        self.sync.syncer.stop();
                        self.toast(
                            now,
                            tr!("Synchronisation désactivée sur cet ordinateur : le fichier reste en place pour les autres appareils."),
                            false,
                        );
                        return;
                    }
                }
                self.dialog = Some(Dialog::Sync(SyncDialog::Status(view)));
            }
        }
    }

    fn set_up_sync(&self, form: &SetupForm) -> anyhow::Result<Pairing> {
        let pairing = match form.mode {
            SetupMode::Create => {
                let profile = self
                    .profiles
                    .iter()
                    .find(|profile| profile.id == form.profile)
                    .ok_or_else(|| anyhow::anyhow!(tr!("choisissez une connexion S3")))?;
                let secret = if crate::dev::active() {
                    self.dev_secrets.get(&profile.id).cloned().unwrap_or_default()
                } else {
                    profiles::secret(&profile.id).unwrap_or_default()
                };
                if secret.is_empty() {
                    anyhow::bail!(tr!("la clé secrète de cette connexion n'est pas enregistrée : ouvrez-la une fois"));
                }
                let server = form.phone_alerts.then_some(form.server.as_str()).filter(|server| !server.trim().is_empty());
                sync::create(profile, &secret, &form.bucket, &form.prefix, server)?
            }
            SetupMode::Join => Pairing::decode(&form.code).map_err(|error| match error {
                farfile_core::pairing::PairingError::TooNew(_) => {
                    anyhow::anyhow!(tr!("ce code vient d'une version plus récente de Farfile : mettez Farfile à jour"))
                }
                _ => anyhow::anyhow!(tr!("ce n'est pas un code d'appairage complet de Farfile")),
            })?,
        };
        sync::save_pairing(&pairing).map_err(|error| anyhow::anyhow!(tr!("enregistrement impossible : {error}", error)))?;
        Ok(pairing)
    }

    /// Alerts on or off. Turning them on for a pairing made without them
    /// adds the server to it: phones paired before must scan it again.
    fn set_phone_alerts(&mut self, view: &mut StatusView, on: bool, server: String, now: f64) {
        if on && let Some(pairing) = &mut self.sync.pairing
            && pairing.push.is_none()
        {
            pairing.push = Some(PushSpec { server: server.clone() });
            if let Err(error) = sync::save_pairing(pairing) {
                self.toast(now, tr!("enregistrement impossible : {error}", error), true);
            }
            view.server = server;
            view.note = Some((
                tr!("Les téléphones associés avant ce changement doivent scanner à nouveau le code.").to_owned(),
                false,
            ));
        }
        self.settings.sync.phone_alerts = on;
        self.save_settings();
        self.sync.route_alerts(&self.settings.sync);
        view.phone_alerts = on && self.sync.pairing.as_ref().is_some_and(|pairing| pairing.push.is_some());
    }
}
