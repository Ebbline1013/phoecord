//! Settings, the "Profiles" group: a second Discord Phoenix with its own account
//! (`phoecord_core::profile`): add, open, make a shortcut, remove.

use super::super::app::App;
use crate::backend::Msg;
use crate::theme::{self, color};
use crate::widgets::{self, Button, Kind, Tone};
use eframe::egui::{self, Id};
use phoecord_installer::profiles::ProfileError;

/// What the group remembers between frames.
#[derive(Default)]
pub struct State {
    /// The name being typed.
    name: String,
    /// The profiles, read when first shown and after a job.
    list: Option<Vec<String>>,
    /// The profile asked about before it is deleted.
    asking: Option<String>,
    /// The generation of the job running now, if any. One job at a time: a second
    /// click while one runs starts nothing, and a job that ends after a newer one
    /// was started (its generation no longer matches) changes nothing.
    active: Option<u64>,
    /// The last generation handed out; only ever grows.
    generation: u64,
}

impl State {
    fn busy(&self) -> bool {
        self.active.is_some()
    }

    /// Claim the one job slot; `None` when a job is already running.
    fn begin(&mut self) -> Option<u64> {
        if self.busy() {
            return None;
        }
        self.generation = self.generation.wrapping_add(1);
        self.active = Some(self.generation);
        Some(self.generation)
    }

    /// Release the job slot when `generation` is the job running now. `false` for
    /// a stale job: its result must not clear the newer job's busy state, list or
    /// typed name, nor toast over it.
    fn finish(&mut self, generation: u64) -> bool {
        if self.active != Some(generation) {
            return false;
        }
        self.active = None;
        true
    }
}

/// What a job on a profile was, and how it went. The generation is the one
/// [`State::begin`] handed the job when it started.
#[derive(Debug)]
pub enum Done {
    Added(u64, String, Result<(), Failure>),
    Removed(u64, String, Result<(), Failure>),
    Shortcut(u64, String, Result<(), Failure>),
}

impl Done {
    fn generation(&self) -> u64 {
        match self {
            Done::Added(g, ..) | Done::Removed(g, ..) | Done::Shortcut(g, ..) => *g,
        }
    }
}

/// Why a job failed: the message key, or the words of an error without one.
#[derive(Debug)]
pub enum Failure {
    Known(&'static str),
    Other(String),
}

impl From<ProfileError> for Failure {
    fn from(e: ProfileError) -> Self {
        match e {
            ProfileError::BadName => Failure::Known("gui-profiles-bad-name"),
            ProfileError::Exists => Failure::Known("gui-profiles-exists"),
            ProfileError::Running => Failure::Known("gui-profiles-running"),
            other => Failure::Other(other.to_string()),
        }
    }
}

impl From<anyhow::Error> for Failure {
    fn from(e: anyhow::Error) -> Self {
        Failure::Other(format!("{e:#}"))
    }
}

impl App {
    pub(super) fn profiles_setting(&mut self, ui: &mut egui::Ui) {
        // PhoeCord Portable keeps one Discord in its folder.
        if self.backend.mode.portable() {
            return;
        }
        let t = self.tr.t("gui-profiles");
        let h = self.tr.t("gui-profiles-hint");
        self.setting(ui, &t, &h, |app, ui| {
            let list = app
                .profiles
                .list
                .get_or_insert_with(|| app.backend.profiles())
                .clone();
            for name in list {
                app.profile_row(ui, &name);
            }
            let label = app.tr.t("gui-profiles-name");
            ui.scope(|ui| {
                ui.set_max_width(260.0);
                widgets::field(ui, &label, &mut app.profiles.name, "");
            });
            ui.add_space(theme::S2);
            let add = app.tr.t("gui-profiles-add");
            let mut button = Button::new(&add, Kind::Secondary).busy(app.profiles.busy());
            button.enabled = !app.profiles.name.trim().is_empty();
            if button.show(ui).clicked()
                && let Some(generation) = app.profiles.begin()
            {
                let name = app.profiles.name.trim().to_string();
                app.backend.add_profile(generation, name);
            }
        });
    }

    fn profile_row(&mut self, ui: &mut egui::Ui, name: &str) {
        ui.push_id(Id::new(("profile", name)), |ui| {
            widgets::body(ui, name.to_string());
            ui.horizontal_wrapped(|ui| {
                if self.profiles.asking.as_deref() == Some(name) {
                    let ask = self.tr.f("gui-profiles-remove-confirm", &[("name", name)]);
                    widgets::text(ui, ask, theme::regular(theme::T_CAPTION), color::DANGER);
                    let yes = self.tr.t("gui-profiles-remove-yes");
                    if Button::new(&yes, Kind::Danger)
                        .busy(self.profiles.busy())
                        .show(ui)
                        .clicked()
                        && let Some(generation) = self.profiles.begin()
                    {
                        self.profiles.asking = None;
                        self.backend.remove_profile(generation, name.to_string());
                    }
                    let keep = self.tr.t("gui-profiles-cancel");
                    if Button::new(&keep, Kind::Ghost).show(ui).clicked() {
                        self.profiles.asking = None;
                    }
                    return;
                }
                let open = self.tr.t("gui-profiles-open");
                let mut button = Button::new(&open, Kind::Secondary);
                button.enabled = !self.launching;
                if button.show(ui).clicked() {
                    self.launching = true;
                    self.backend.launch_profile(name.to_string());
                }
                let shortcut = self.tr.t("gui-profiles-shortcut");
                if Button::new(&shortcut, Kind::Ghost)
                    .busy(self.profiles.busy())
                    .show(ui)
                    .clicked()
                    && let Some(generation) = self.profiles.begin()
                {
                    self.backend.profile_shortcut(generation, name.to_string());
                }
                let remove = self.tr.t("gui-profiles-remove");
                if Button::new(&remove, Kind::Danger)
                    .enabled(!self.profiles.busy())
                    .show(ui)
                    .clicked()
                {
                    self.profiles.asking = Some(name.to_string());
                }
            });
            ui.add_space(theme::S2);
        });
    }

    pub(crate) fn profile_done(&mut self, ctx: &egui::Context, done: Done) {
        // A stale job (a newer one owns the slot now) must not clear the newer
        // job's busy state or list, nor toast over it.
        if !self.profiles.finish(done.generation()) {
            return;
        }
        self.profiles.list = None;
        let (name, result, ok) = match done {
            Done::Added(_, name, r) => {
                // Only the name that was added: a new one typed meanwhile stays.
                if r.is_ok() && self.profiles.name.trim() == name {
                    self.profiles.name.clear();
                }
                (name, r, "gui-profiles-added")
            }
            Done::Removed(_, name, r) => (name, r, "gui-profiles-removed"),
            Done::Shortcut(_, name, r) => (name, r, "gui-profiles-shortcut-done"),
        };
        match result {
            Ok(()) => {
                let text = self.tr.f(ok, &[("name", &name)]);
                self.toast(ctx, text, Tone::Ok);
            }
            Err(Failure::Known(key)) => {
                let text = self.tr.t(key);
                self.toast(ctx, text, Tone::Danger);
            }
            Err(Failure::Other(why)) => {
                let text = self.tr.f("gui-err-io", &[("why", &why)]);
                self.toast(ctx, text, Tone::Danger);
            }
        }
    }
}

impl crate::backend::Backend {
    fn profile_done(&self, done: Done) {
        self.send(Msg::Profile(done));
    }

    pub fn profiles(&self) -> Vec<String> {
        phoecord_installer::profiles::list(&self.mode.main_paths().data)
    }

    pub fn add_profile(&self, generation: u64, name: String) {
        self.spawn("profile-add", move |b| {
            let r = (|| -> Result<(), Failure> {
                let paths = b.mode.main_paths();
                phoecord_installer::profiles::create(&paths.config, &paths.data, &name)?;
                b.make_profile_shortcut(&name)?;
                Ok(())
            })();
            b.profile_done(Done::Added(generation, name, r));
        });
    }

    pub fn profile_shortcut(&self, generation: u64, name: String) {
        self.spawn("profile-shortcut", move |b| {
            let r = b.make_profile_shortcut(&name).map_err(Failure::from);
            b.profile_done(Done::Shortcut(generation, name, r));
        });
    }

    pub fn remove_profile(&self, generation: u64, name: String) {
        self.spawn("profile-remove", move |b| {
            let r = (|| -> Result<(), Failure> {
                let paths = b.mode.main_paths();
                phoecord_installer::profiles::remove(&paths.data, &name)?;
                phoecord_installer::profiles::remove_shortcut(&b.mode.env()?, &name)?;
                Ok(())
            })();
            b.profile_done(Done::Removed(generation, name, r));
        });
    }

    fn make_profile_shortcut(&self, name: &str) -> anyhow::Result<()> {
        let mut env = self.mode.env()?;
        env.data_dir = self.mode.main_paths().data;
        if !self.mode.is_dry() && !env.phoecord_exe.is_file() {
            anyhow::bail!("{}: not there", env.phoecord_exe.display());
        }
        std::fs::create_dir_all(&env.data_dir)?;
        let log = phoecord_installer::log::InstallLog::in_dir(&env.data_dir);
        let sys = self.mode.system();
        phoecord_installer::profiles::install_shortcut(&env, sys.as_ref(), &log, name)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stale_job_does_not_release_the_newer_one() {
        let mut st = State::default();
        let first = st.begin().unwrap();
        // One at a time: a second click while busy starts nothing.
        assert_eq!(st.begin(), None);
        assert!(st.finish(first));
        let second = st.begin().unwrap();
        assert_ne!(first, second);
        // The old job ending late changes nothing; the new one still owns busy.
        assert!(!st.finish(first));
        assert!(st.busy());
        assert!(st.finish(second));
        assert!(!st.busy());
    }

    #[test]
    fn each_known_failure_has_its_own_words() {
        for (e, key) in [
            (ProfileError::BadName, "gui-profiles-bad-name"),
            (ProfileError::Exists, "gui-profiles-exists"),
            (ProfileError::Running, "gui-profiles-running"),
        ] {
            assert!(matches!(Failure::from(e), Failure::Known(k) if k == key));
        }
    }
}
