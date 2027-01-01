//! "From a link" of the PhoeCord themes on the Themes tab: the link is fetched, what it holds and
//! what does not carry over is shown, then it is installed. The logic is the loader's
//! (`phoecord_loader::theme::link`), the same the Themes page in Discord uses.

use crate::app::{App, Dialog, button_row};
use crate::backend::Msg;
use crate::sound::Sfx;
use crate::theme::{self, color};
use crate::widgets::{self, Button, Kind, Tone};
use eframe::egui;
use egui_phosphor::regular as icon;
use phoecord_loader::theme::link::{self, LinkError, Preview, Updated};
use phoecord_loader::theme::{fetch, user_theme_path};

/// Generations for this module's jobs. Process-wide and only growing, so a
/// dialog closed and reopened (a fresh [`State`]) can never be answered by
/// the fetch the closed one started.
fn next_generation() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed) + 1
}

/// What a fetch of this module ended with, and the generation it was started
/// with: an answer whose generation is no longer the current one is dropped.
#[derive(Debug)]
pub enum Done {
    Looked {
        generation: u64,
        url: String,
        result: Result<Box<Preview>, LinkError>,
    },
    Updated {
        generation: u64,
        id: String,
        name: String,
        result: Result<Updated, LinkError>,
    },
}

/// The "From a link" dialog's state.
#[derive(Default)]
pub struct State {
    url: String,
    error: Option<String>,
    busy: bool,
    /// The generation of the fetch running now, if any.
    generation: Option<u64>,
    /// Installing what was found (one click, not two).
    installing: bool,
    /// What the link holds, once it is fetched.
    found: Option<Box<Preview>>,
}

impl App {
    /// How links are fetched: directly, there is no proxy any more.
    fn theme_get(&self) -> impl Fn(&str, u64) -> Result<Vec<u8>, LinkError> + Send + 'static {
        fetch::get
    }

    fn look_at_theme(&self, generation: u64, url: String) {
        let get = self.theme_get();
        self.backend.spawn_job("theme-link", move || {
            let result = link::look(&url, &get).map(Box::new);
            Some(Msg::Theme(Done::Looked {
                generation,
                url,
                result,
            }))
        });
    }

    /// "Check for updates" of a theme that came from a link. One update per
    /// theme at a time: a second click while one runs starts nothing (two
    /// fetches writing the same theme file would race), it only says so.
    pub(crate) fn update_theme(&mut self, ctx: &egui::Context, id: String, name: String) {
        if self.themes.updating_themes.contains_key(&id) {
            let text = self.tr.t("gui-pt-busy");
            self.toast(ctx, text, Tone::Neutral);
            return;
        }
        let generation = next_generation();
        self.themes.updating_themes.insert(id.clone(), generation);
        let paths = self.backend.mode.paths();
        let get = self.theme_get();
        let text = self.tr.t("gui-pt-busy");
        self.toast(ctx, text, Tone::Neutral);
        self.backend.spawn_job("theme-update", move || {
            let (dir, active) = (paths.data.join("themes"), user_theme_path(&paths.config));
            let result = link::update(&dir, &id, &active, false, &get);
            Some(Msg::Theme(Done::Updated {
                generation,
                id,
                name,
                result,
            }))
        });
    }

    pub(crate) fn theme_fetched(&mut self, ctx: &egui::Context, done: Done) {
        match done {
            Done::Looked {
                generation,
                url,
                result,
            } => {
                // A dialog closed meanwhile is not opened again, and a fetch
                // a newer one replaced (or whose link was edited meanwhile)
                // does not fill the dialog with its stale answer.
                if let Some(Dialog::ThemeLink(state)) = &mut self.dialog
                    && state.generation == Some(generation)
                {
                    state.generation = None;
                    state.busy = false;
                    if state.url == url {
                        state.error = match &result {
                            Ok(_) => None,
                            Err(e) => Some(e.text(&|key, args| self.tr.f(key, args))),
                        };
                        state.found = result.ok();
                    }
                }
            }
            Done::Updated {
                generation,
                id,
                name,
                result,
            } => {
                // A stale update (a newer one for this theme owns the slot)
                // neither toasts nor marks the cards stale over it.
                if self.themes.updating_themes.get(&id) != Some(&generation) {
                    return;
                }
                self.themes.updating_themes.remove(&id);
                self.themes.cards.stale();
                let say = |key: &str, args: &[(&str, &str)]| self.tr.f(key, args);
                let (text, tone) = match result {
                    Ok(done) => (done.text(&name, &say), Tone::Ok),
                    Err(e) => (e.text(&say), Tone::Danger),
                };
                self.toast(ctx, text, tone);
            }
        }
    }

    /// The dialog; false when it should close.
    pub(crate) fn theme_link_dialog(&mut self, ui: &mut egui::Ui, state: &mut State) -> bool {
        match state.found.take() {
            Some(found) => {
                let stay = self.found_theme(ui, state, &found);
                state.found = Some(found);
                stay
            }
            None => self.ask_theme_link(ui, state),
        }
    }

    fn ask_theme_link(&mut self, ui: &mut egui::Ui, state: &mut State) -> bool {
        widgets::title(ui, self.tr.t("phoenix-themes-link-title"));
        ui.add_space(theme::S1);
        widgets::muted(ui, self.tr.t("phoenix-themes-link-hint"));
        ui.add_space(theme::S4);
        // The link cannot be edited under a running fetch: its answer would
        // be for the old text.
        let resp = ui
            .add_enabled_ui(!state.busy, |ui| {
                widgets::field(
                    ui,
                    &self.tr.t("gui-link-label"),
                    &mut state.url,
                    "https://…/midnight.theme.css",
                )
            })
            .inner;
        if !state.busy && ui.memory(|m| m.focused().is_none()) {
            resp.request_focus();
        }
        if let Some(e) = &state.error {
            ui.add_space(theme::S1);
            let font = theme::regular(theme::T_CAPTION);
            widgets::text(ui, e.clone(), font, color::DANGER);
        }
        ui.add_space(theme::S4);
        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let (look, cancel) = (
            self.tr.t("phoenix-themes-link-look"),
            self.tr.t("gui-cancel"),
        );
        let hit = button_row(
            ui,
            vec![
                Button::new(&look, Kind::Primary)
                    .icon(icon::DOWNLOAD_SIMPLE)
                    .busy(state.busy)
                    .enabled(!state.url.trim().is_empty()),
                Button::new(&cancel, Kind::Ghost),
            ],
        );
        if (hit == Some(0) || enter) && !state.busy && !state.url.trim().is_empty() {
            state.busy = true;
            state.error = None;
            let generation = next_generation();
            state.generation = Some(generation);
            self.look_at_theme(generation, state.url.clone());
        }
        hit != Some(1)
    }

    /// What the link holds, and the question.
    fn found_theme(&mut self, ui: &mut egui::Ui, state: &mut State, found: &Preview) -> bool {
        let ask = self
            .tr
            .f("phoenix-themes-link-ask", &[("name", &found.name)]);
        widgets::title(ui, ask);
        ui.add_space(theme::S2);
        for line in found.lines(&|key, args| self.tr.f(key, args)) {
            widgets::muted(ui, line);
        }
        ui.add_space(theme::S5);
        let (yes, no) = (
            self.tr.t("phoenix-themes-link-yes"),
            self.tr.t("gui-cancel"),
        );
        let hit = button_row(
            ui,
            vec![
                Button::new(&yes, Kind::Primary)
                    .icon(icon::CHECK)
                    .busy(state.installing),
                Button::new(&no, Kind::Ghost).enabled(!state.installing),
            ],
        );
        if hit == Some(0) && !state.installing {
            state.installing = true;
            let dir = self.backend.mode.paths().data.join("themes");
            let (text, tone, sound, installed) = match link::install(&dir, found) {
                Ok(_) => {
                    let text = self.tr.f("gui-pt-installed", &[("name", &found.name)]);
                    (text, Tone::Ok, Sfx::Success, true)
                }
                Err(e) => {
                    let text = e.text(&|key, args| self.tr.f(key, args));
                    (text, Tone::Danger, Sfx::Error, false)
                }
            };
            self.sounds.play(sound);
            self.themes.cards.stale();
            self.toast(&ui.ctx().clone(), text, tone);
            state.installing = false;
            // A failed install keeps the dialog (and the fetched theme)
            // so it can be retried without fetching the link again.
            return !installed;
        }
        hit.is_none()
    }
}
