//! The window: header with tabs, the tab content with its transition, dialogs, toasts, the terms
//! gate, and the messages coming back from background jobs.

use crate::backend::{Backend, Msg, Pick, Status};
use crate::motion::{self, dur};
use crate::text::Tr;
use crate::theme::{self, color};
use crate::widgets::{self, Button, Kind, Tone};
use eframe::egui::{self, Align2, Id, Rect, Sense, StrokeKind, pos2, vec2};
use egui_phosphor::regular as icon;
use phoecord_installer::Channel;
use phoecord_installer::discover::Client;
use phoecord_installer::install::{Phase, PhaseState};
use phoecord_installer::shortcut::Target;
use phoecord_installer::uninstall::UninstallReport;
use phoecord_transport::config::Config;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Install,
    Themes,
    Settings,
    About,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Install, Tab::Themes, Tab::Settings, Tab::About];
    fn index(self) -> usize {
        Tab::ALL.iter().position(|t| *t == self).unwrap()
    }
    fn icon(self) -> &'static str {
        match self {
            Tab::Install => icon::DOWNLOAD_SIMPLE,
            Tab::Themes => icon::PALETTE,
            Tab::Settings => icon::GEAR_SIX,
            Tab::About => icon::INFO,
        }
    }
    fn key(self) -> &'static str {
        match self {
            Tab::Install => "gui-tab-install",
            Tab::Themes => "gui-tab-themes",
            Tab::Settings => "gui-tab-settings",
            Tab::About => "gui-tab-about",
        }
    }
}

/// One install step as the window shows it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PState {
    Waiting,
    Running,
    Done,
    Skipped,
    Failed,
}

/// Where the Install tab is.
pub enum Flow {
    Idle,
    Installing {
        channel: Option<Channel>,
        repair: bool,
        phases: [PState; Phase::ALL.len()],
    },
    Ready {
        channel: Option<Channel>,
        repair: bool,
    },
    Failed {
        channel: Option<Channel>,
        repair: bool,
        phases: [PState; Phase::ALL.len()],
        error: String,
        failed: Option<Phase>,
    },
    Uninstalling,
    Removed(UninstallReport),
    RemoveFailed(String),
}

pub enum Dialog {
    Uninstall,
    /// "Open Discord" failed: what `phoecord launch` said.
    StartFailed(Box<crate::backend::LaunchFailure>),
    /// Reset the theme project to PDSTheme's defaults.
    ResetTheme,
    /// Delete one of the user's saved PhoeCord themes (its folder file).
    DeleteTheme {
        id: String,
        name: String,
    },
    /// Install a PhoeCord theme from a link (`tabs/theme_link.rs`).
    ThemeLink(crate::tabs::theme_link::State),
}

pub struct Toast {
    pub id: u64,
    pub text: String,
    pub tone: Tone,
    pub born: f64,
    pub ttl: f64,
}

pub struct App {
    pub backend: Backend,
    /// Frames spent fitting the window to the screen (`crate::window::fit`).
    window_tries: u8,
    rx: Receiver<Msg>,
    pub tr: Tr,
    pub status: Option<Status>,
    pub tab: Tab,
    prev_tab: Tab,
    pub terms_needed: bool,
    /// First start: the onboarding step shown instead of the window (`crate::onboarding`).
    pub onboarding: Option<u8>,
    /// The last onboarding move went back (the screens slide the other way).
    pub onboard_back: bool,
    pub terms_viewing: bool,
    pub terms_at_end: bool,
    pub flow: Flow,
    /// The card picked on the Install tab: one exact install (channel and folder).
    pub selected: Option<Pick>,
    /// What the running (or last) install makes a shortcut for, kept for "Try again" and "Open".
    pub install_target: Option<Target>,
    pub config: Config,
    /// Why `config.toml` could not be read, while that lasts: shown once
    /// per distinct failure instead of silently running on defaults.
    config_error: Option<String>,
    /// The "Profiles" group of Settings.
    pub profiles: crate::tabs::profiles::State,
    /// "Open Discord" was clicked and its first seconds are being watched.
    pub launching: bool,
    /// "Collect logs" is running (`tabs/logs.rs`).
    pub collecting_logs: bool,
    pub reduce_motion: bool,
    /// PDSTheme's UI sounds, played by the themes tab (`crate::sound`).
    pub sounds: crate::sound::Sounds,
    /// The themes tab (`tabs/themes.rs`).
    pub themes: crate::tabs::themes::State,
    /// PhoeCord's own updates: the latest note and the last error (`crate::update`).
    pub update_note: Option<crate::update::Note>,
    pub update_error: Option<String>,
    /// The "Check for updates" button's state (`crate::update::check_now`).
    pub update_check: crate::update::CheckState,
    /// "Update now" is installing on a worker (`crate::update::install_now`):
    /// the button waits, and the window does not close under it.
    pub update_installing: bool,
    /// The Discord build check failed to run at all and is held back until this
    /// window time before it is tried again, with why it failed: without the
    /// hold, the row would start it again every frame (a network request and a
    /// panic each time). `discord.step` stays `Checking` while it is held, so
    /// the row starts nothing else either.
    discord_check_retry: Option<(f64, String)>,
    /// When the Discord build check's failure was last toasted, so a check that
    /// keeps failing says so once in a while, not every retry.
    discord_check_toasted: Option<f64>,
    /// What the window offers (portable mode hides what would write to the PC).
    pub actions: crate::portable_ui::Actions,
    /// Phoenix Stable and Canary and their downloads (`crate::discord_build`).
    pub discord: crate::discord_build::State,
    pub dialog: Option<Dialog>,
    closing: Option<Dialog>,
    pub toasts: Vec<Toast>,
    next_toast: u64,
}

/// Where "Reduce motion" is kept in eframe storage; the update splash reads
/// the same key from the same file (`crate::update_splash`).
pub(crate) const REDUCE_KEY: &str = "reduce_motion";
/// The age of the open tab (`motion::age`), for staggered entrances; reset on every tab change.
pub const TAB_AGE: &str = "tab-age";
/// The sounds switch; on unless it was turned off (PDSTheme's `sound` setting, default true).
const SOUNDS_KEY: &str = "ui_sounds";

impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        mode: crate::backend::Mode,
        notes: Vec<crate::update::Note>,
    ) -> App {
        let paths = mode.paths();
        let (config, config_error) = match Config::load(&paths.config) {
            Ok(c) => (c, None),
            Err(e) => (Config::default(), Some(format!("{e:#}"))),
        };
        theme::set_font_choice(
            &cc.egui_ctx,
            theme::FontChoice::from_config(config.font.as_deref()),
        );
        theme::apply(&cc.egui_ctx);
        let reduce_motion = cc
            .storage
            .and_then(|s| s.get_string(REDUCE_KEY))
            .is_some_and(|v| v == "true");
        motion::set_reduced(&cc.egui_ctx, reduce_motion);
        let sounds_on = cc
            .storage
            .and_then(|s| s.get_string(SOUNDS_KEY))
            .is_none_or(|v| v != "false");
        let tr = Tr::new(config.effective_language(phoecord_i18n::detect_os_language().as_deref()));
        let env = mode.env().ok();
        let terms_needed = env
            .as_ref()
            .is_none_or(phoecord_installer::terms::needs_acceptance);
        // The first start of this version, even when the terms were accepted before (an earlier
        // build, the CLI): the terms screen is skipped then (owner, PR #66 review).
        let onboarding =
            crate::onboarding::needed(&paths.data).then_some(crate::onboarding::WELCOME);
        let actions = crate::portable_ui::Actions::new(mode.portable());
        let (backend, rx) = Backend::start(mode, cc.egui_ctx.clone());
        let mut app = App {
            backend,
            rx,
            tr,
            status: None,
            tab: Tab::Install,
            prev_tab: Tab::Install,
            terms_needed,
            onboarding,
            onboard_back: false,
            terms_viewing: false,
            terms_at_end: false,
            flow: Flow::Idle,
            selected: None,
            install_target: None,
            config,
            config_error,
            profiles: Default::default(),
            launching: false,
            collecting_logs: false,
            window_tries: 0,
            reduce_motion,
            sounds: crate::sound::Sounds::new(sounds_on),
            themes: crate::tabs::themes::State::load(
                cc.storage
                    .and_then(|s| s.get_string(crate::tabs::themes::STORE_KEY)),
            ),
            update_note: None,
            update_error: None,
            update_check: crate::update::CheckState::Idle,
            update_installing: false,
            discord_check_retry: None,
            discord_check_toasted: None,
            actions,
            discord: crate::discord_build::State::default(),
            dialog: None,
            closing: None,
            toasts: Vec::new(),
            next_toast: 0,
        };
        app.reload_config();
        if let Some(why) = app.config_error.clone() {
            let t = app.tr.f("gui-err-io", &[("why", &why)]);
            app.toast(&cc.egui_ctx, t, Tone::Danger);
        }
        #[cfg(debug_assertions)]
        {
            if let Some(i) = crate::devshot::tab() {
                let tabs = app.tabs();
                app.tab = tabs[i.min(tabs.len() - 1)];
            }
            if crate::devshot::main_window() {
                app.onboarding = None;
                app.terms_needed = false;
            }
            if let Some(n) = crate::devshot::update() {
                app.update_noted(&cc.egui_ctx, n);
            }
            if let Some(s) = crate::devshot::step() {
                app.onboarding = Some(s.min(crate::onboarding::DONE));
            }
        }
        app.update_error = crate::update::last_error(&app.backend.mode);
        for n in notes {
            app.update_noted(&cc.egui_ctx, n);
        }
        crate::update::check_in_background(&app.backend);
        app
    }

    /// Show an update note as a toast and keep it for the Settings line.
    fn update_noted(&mut self, ctx: &egui::Context, n: crate::update::Note) {
        use crate::update::Note;
        if self.update_note.as_ref().is_some_and(|had| had.covers(&n)) {
            return;
        }
        let (text, tone) = match &n {
            Note::Applied { from, to } => (
                self.tr
                    .f("gui-update-applied", &[("from", from), ("to", to)]),
                Tone::Ok,
            ),
            Note::Failed(why) => (
                self.tr.f("gui-update-failed", &[("why", why)]),
                Tone::Danger,
            ),
            Note::Ready(v) => (
                self.tr.f("gui-update-ready", &[("version", v)]),
                Tone::Neutral,
            ),
            Note::Waiting(v) => (
                self.tr.f("gui-update-waiting", &[("version", v)]),
                Tone::Warn,
            ),
            Note::Manual { version, .. } => (
                self.tr.f("gui-update-manual", &[("version", version)]),
                Tone::Neutral,
            ),
        };
        if let Note::Failed(why) = &n {
            self.update_error = Some(why.clone());
        }
        if matches!(n, Note::Applied { .. }) {
            // The update went in: an error kept from before it is settled.
            self.update_error = None;
        }
        self.toast(ctx, text, tone);
        // Two sentences with something to do: longer on the screen than a plain word.
        if matches!(n, Note::Waiting(_))
            && let Some(t) = self.toasts.last_mut()
        {
            t.ttl = 9.0;
        }
        self.update_note = Some(n);
    }

    /// "Update now", in Settings and in the sidebar. It runs on a worker
    /// (`crate::update::install_now`); the answer comes back as
    /// [`Msg::UpdateInstalled`], and on success this process exits instead.
    /// One at a time: a second click while it runs starts nothing.
    pub fn update_now(&mut self, _ctx: &egui::Context) {
        if self.update_installing {
            return;
        }
        self.update_installing = true;
        crate::update::install_now(&self.backend);
    }

    /// The sidebar's word about a downloaded update, with "Update now", above `bottom` and below
    /// `top` (the last tab). In a low window the words go first, then the button (Settings has
    /// both).
    fn sidebar_update(&mut self, ui: &mut egui::Ui, side: Rect, rail: bool, top: f32, bottom: f32) {
        use crate::update::Note;
        let Some(note) = &self.update_note else {
            return;
        };
        let Some(v) = note.installable() else {
            return;
        };
        let (short, long) = if matches!(note, Note::Waiting(_)) {
            ("gui-update-waiting-short", "gui-update-waiting")
        } else {
            ("gui-update-ready-short", "gui-update-ready")
        };
        let words = self.tr.f(short, &[("version", v)]);
        let tip = self.tr.f(long, &[("version", v)]);
        let label = self.tr.t("gui-settings-update-now");
        let button_h = if rail { 32.0 } else { 36.0 };
        if bottom - button_h < top {
            return;
        }
        let x = if rail {
            side.center().x - button_h / 2.0
        } else {
            side.left() + 18.0
        };
        let at = Rect::from_min_max(pos2(x, bottom - button_h), pos2(side.right(), bottom));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(at));
        let resp = if rail {
            widgets::icon_button(&mut child, icon::ARROW_CIRCLE_UP, &label, false)
        } else {
            Button::new(&label, Kind::Primary)
                .busy(self.update_installing)
                .show(&mut child)
        };
        if resp.on_hover_text(tip).clicked() {
            self.update_now(&ui.ctx().clone());
        }
        if rail {
            return;
        }
        let g = ui.painter().layout(
            words,
            theme::regular(theme::T_CAPTION),
            color::MUTED,
            side.width() - 36.0,
        );
        let y = at.top() - 8.0 - g.size().y;
        if y >= top {
            ui.painter().galley(pos2(x, y), g, color::MUTED);
        }
    }

    /// The tabs this window has, in order.
    fn tabs(&self) -> Vec<Tab> {
        Tab::ALL.into_iter().collect()
    }

    /// Read `config.toml` again (the settings and themes tabs write it).
    pub fn reload_config(&mut self) {
        match Config::load(&self.backend.mode.paths().config) {
            Ok(c) => {
                self.config = c;
                self.config_error = None;
            }
            Err(e) => {
                // Keep the last good config, and say so once per distinct
                // failure (this runs on every status refresh).
                let why = format!("{e:#}");
                if self.config_error.as_deref() != Some(why.as_str()) {
                    self.config_error = Some(why.clone());
                    let ctx = self.backend.ctx_clone();
                    let t = self.tr.f("gui-err-io", &[("why", &why)]);
                    self.toast(&ctx, t, Tone::Danger);
                }
            }
        }
    }

    pub fn toast(&mut self, ctx: &egui::Context, text: impl Into<String>, tone: Tone) {
        self.next_toast += 1;
        self.toasts.push(Toast {
            id: self.next_toast,
            text: text.into(),
            tone,
            born: ctx.input(|i| i.time),
            // Errors carry the reason and what to do next: four seconds
            // is not long enough to read one, let alone copy it.
            ttl: match tone {
                Tone::Danger => 10.0,
                Tone::Warn => 7.0,
                _ => 4.0,
            },
        });
        if self.toasts.len() > 3 {
            self.toasts.remove(0);
        }
    }

    pub fn open_dialog(&mut self, d: Dialog) {
        self.closing = None;
        self.dialog = Some(d);
    }

    /// Start `c` through PhoeCord, once at a time; the answer comes as [`Msg::Launched`].
    pub fn open_discord(&mut self, c: Channel, client: Option<PathBuf>) {
        if !self.launching {
            self.launching = true;
            self.backend.launch(c, client);
        }
    }

    pub fn close_dialog(&mut self) {
        self.closing = self.dialog.take();
    }

    pub fn go(&mut self, ctx: &egui::Context, tab: Tab) {
        if tab != self.tab {
            self.prev_tab = self.tab;
            self.tab = tab;
            motion::forget(ctx, Id::new("tab-enter"));
            motion::forget(ctx, Id::new(TAB_AGE));
        }
    }

    fn handle(&mut self, ctx: &egui::Context, m: Msg) {
        match m {
            Msg::Update(n) => self.update_noted(ctx, n),
            Msg::LogsCollected(r) => self.logs_collected(ctx, r),
            Msg::Profile(done) => self.profile_done(ctx, done),
            Msg::UpdateChecked(st) => {
                // No toast: the answer is on the button's line in Settings.
                match &st {
                    crate::update::CheckState::Available(v) => {
                        self.update_note = Some(crate::update::Note::Ready(v.clone()));
                        self.update_error = None;
                    }
                    crate::update::CheckState::Manual { version, page } => {
                        self.update_note = Some(crate::update::Note::Manual {
                            version: version.clone(),
                            page: page.clone(),
                        });
                    }
                    // A check asked for by hand that came back clean settles an
                    // error kept from an earlier background check.
                    crate::update::CheckState::UpToDate(_) => self.update_error = None,
                    _ => {}
                }
                self.update_check = st;
            }
            Msg::UpdateInstalled(r) => {
                self.update_installing = false;
                match r {
                    Ok(()) => {
                        // Nothing was left to install: the note was stale, or
                        // another start is installing it. The offer goes away
                        // instead of inviting a click that does nothing again.
                        if self
                            .update_note
                            .as_ref()
                            .is_some_and(|n| n.installable().is_some())
                        {
                            self.update_note = None;
                        }
                    }
                    Err(why) => {
                        let t = self.tr.f("gui-update-failed", &[("why", &why)]);
                        self.toast(ctx, t, Tone::Danger);
                        self.update_error = Some(why);
                    }
                }
            }
            Msg::UpdateFailed(why) => {
                // The background check failed: no toast, the Settings line.
                self.update_error = Some(why);
            }
            Msg::JobFailed { name, why } => self.job_failed(ctx, &name, why),
            Msg::DiscordBuild(e) => {
                let now = ctx.input(|i| i.time);
                if let Some(v) = self.discord.handle(e, now) {
                    let t = self.tr.f("gui-dbuild-downloaded", &[("version", &v)]);
                    self.toast(ctx, t, Tone::Ok);
                    self.backend.refresh();
                }
            }
            Msg::Status(s) => {
                let s = *s;
                self.selected = keep_pick(self.selected.take(), &s);
                self.status = Some(s);
                self.reload_config();
            }
            Msg::Install(p, st) => {
                if let Flow::Installing { phases, .. } = &mut self.flow {
                    let i = Phase::ALL.iter().position(|x| *x == p).unwrap();
                    phases[i] = match st {
                        PhaseState::Started => PState::Running,
                        PhaseState::Done => PState::Done,
                        PhaseState::Skipped => PState::Skipped,
                        PhaseState::Failed(_) => PState::Failed,
                    };
                }
            }
            Msg::InstallDone(r) => {
                // A done-message for a job the window is no longer showing
                // (a duplicate, or one overtaken by an uninstall) must not
                // replace the current screen.
                let (channel, repair, phases) = match &self.flow {
                    Flow::Installing {
                        channel,
                        repair,
                        phases,
                    } => (*channel, *repair, *phases),
                    _ => return,
                };
                self.flow = match r {
                    Ok(()) => Flow::Ready { channel, repair },
                    Err(error) => Flow::Failed {
                        channel,
                        repair,
                        failed: phases
                            .iter()
                            .position(|p| *p == PState::Failed || *p == PState::Running)
                            .map(|i| Phase::ALL[i]),
                        phases: phases.map(|p| {
                            if p == PState::Running {
                                PState::Failed
                            } else {
                                p
                            }
                        }),
                        error,
                    },
                };
            }
            Msg::DiscordAutostart(r) | Msg::DiscordShortcuts(r) => {
                // The answer is in: the switch must not stay busy towards
                // a state that never arrived until its timeout.
                for id in ["discord-autostart", "discord-shortcuts"] {
                    ctx.data_mut(|d| d.remove::<(bool, f64)>(Id::new(("switch-pending", id))));
                }
                if let Err(e) = r {
                    let t = self.tr.f("gui-err-io", &[("why", &e)]);
                    self.toast(ctx, t, Tone::Danger);
                }
            }
            Msg::UninstallDone(r) => {
                if !matches!(self.flow, Flow::Uninstalling) {
                    return;
                }
                self.flow = match r {
                    Ok(rep) => Flow::Removed(*rep),
                    Err(e) => Flow::RemoveFailed(e),
                };
            }
            Msg::Launched(r) => {
                self.launching = false;
                match r {
                    // macOS: the first-start splash says it already; a toast over the new
                    // window a moment later only pops up.
                    #[cfg(target_os = "macos")]
                    Ok(()) => {}
                    #[cfg(not(target_os = "macos"))]
                    Ok(()) => {
                        let t = self.tr.t("gui-toast-starting");
                        self.toast(ctx, t, Tone::Ok)
                    }
                    Err(e) => self.open_dialog(Dialog::StartFailed(e)),
                }
            }
            Msg::Theme(done) => self.theme_fetched(ctx, done),
        }
    }

    /// A job that could not report in its own shape (its thread could not be
    /// started, or it panicked): fold it into that job's own failure state, so
    /// no busy flag is left standing, and say why. The names are the ones given
    /// to `Backend::spawn_job` / `Backend::spawn` at each call site.
    fn job_failed(&mut self, ctx: &egui::Context, name: &str, why: String) {
        use crate::discord_build::{Fail, Step};
        let err_toast = |app: &mut App| {
            let t = app.tr.f("gui-err-io", &[("why", &why)]);
            app.toast(ctx, t, Tone::Danger);
        };
        match name {
            "discord-build-check" => {
                // Held back before the row tries again (see
                // `discord_check_retry`); the step stays `Checking` meanwhile.
                let now = ctx.input(|i| i.time);
                self.discord.step = Step::Checking;
                self.discord_check_retry = Some((now + 30.0, why.clone()));
                if self
                    .discord_check_toasted
                    .is_none_or(|at| now - at >= 300.0)
                {
                    self.discord_check_toasted = Some(now);
                    err_toast(self);
                }
            }
            "discord-build-download" | "discord-phoenix-install" => {
                self.discord.cancelling = false;
                self.discord.step = Step::Failed(Fail::Other(why));
            }
            "discord-build-remove" => {
                // Shown on the row, like a removal that answered with an error.
                self.discord.removing = None;
                self.discord.remove_error = Some(why);
                self.discord.stale = true;
            }
            "theme-link" => {
                // The dialog's own busy state cannot be reached from here, and
                // the fetch it waits for is gone: close it and say why. A fetch
                // whose dialog was already closed stays silent, like its answer
                // would have.
                if matches!(self.dialog, Some(Dialog::ThemeLink(_))) {
                    self.close_dialog();
                    err_toast(self);
                }
            }
            "theme-update" => {
                // Which theme it was is not in the message, and the queued
                // updates behind it still run and write their files: clear the
                // whole busy map (their answers then read as stale and change
                // nothing) rather than leave one theme busy for good.
                self.themes.updating_themes.clear();
                self.themes.cards.stale();
                err_toast(self);
            }
            "report" => self.logs_collected(ctx, Err(why)),
            "profile-add" | "profile-shortcut" | "profile-remove" => {
                // The profile job slot cannot be reached from here either. Only
                // one profile job runs at a time and the dead one sends nothing
                // else, so starting the group over (the typed name goes with
                // it) cannot be answered by a stale job.
                self.profiles = Default::default();
                err_toast(self);
            }
            "update-check" => self.update_error = Some(why),
            "update-check-now" => {
                self.update_check = crate::update::CheckState::Failed(why);
            }
            "update-install" => {
                self.update_installing = false;
                let t = self.tr.f("gui-update-failed", &[("why", &why)]);
                self.toast(ctx, t, Tone::Danger);
                self.update_error = Some(why);
            }
            _ => err_toast(self),
        }
    }

    /// The name of one client: Phoenix that lives anywhere but Discord's own early-access folder
    /// (PhoeCord's `DiscordPhoenix\app`, a folder the user chose) says so.
    pub fn client_name(&self, c: &Client) -> String {
        if c.channel == Channel::Phoenix && !is_early_access_phoenix(c) {
            self.tr.t("gui-client-phoenix-elsewhere")
        } else {
            self.channel_name(c.channel)
        }
    }

    pub fn channel_name(&self, c: Channel) -> String {
        self.tr.t(match c {
            Channel::Phoenix => "gui-client-phoenix",
        })
    }

    // -----------------------------------------------------------------------------------------
    // Frame
    // -----------------------------------------------------------------------------------------

    /// The tabs as a sidebar on the left (an icon rail on narrow windows): the mark and name at
    /// the top, the tabs, and the version at the bottom. Returns its rect.
    fn sidebar(&mut self, ui: &mut egui::Ui, full: Rect) -> Rect {
        let ctx = ui.ctx().clone();
        let rail = full.width() < theme::SIDEBAR_BREAK;
        let w = if rail {
            theme::RAIL_W
        } else {
            theme::SIDEBAR_W
        };
        let side = Rect::from_min_size(full.min, vec2(w, full.height()));
        let p = ui.painter().clone();
        p.rect_filled(side, 0.0, theme::fade(color::SIDEBAR, theme::SIDEBAR_ALPHA));
        // A faint garnet wash from the top: the window's light reaching into the sidebar.
        let wash = Rect::from_min_size(side.min, vec2(w, 180.0f32.min(side.height())));
        let mut mesh = egui::epaint::Mesh::default();
        let top = theme::fade(color::ACCENT, 0.10);
        let clear = egui::Color32::TRANSPARENT;
        mesh.colored_vertex(wash.left_top(), top);
        mesh.colored_vertex(wash.right_top(), top);
        mesh.colored_vertex(wash.right_bottom(), clear);
        mesh.colored_vertex(wash.left_bottom(), clear);
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        p.add(mesh);
        p.line_segment(
            [side.right_top(), side.right_bottom()],
            theme::stroke(1.0, color::LINE),
        );

        // Brand.
        let mark = theme::brand_rect(full);
        if !crate::splash::mark_in_flight(&ctx) {
            theme::paint_mark(&p, mark);
        }
        if !rail {
            p.text(
                pos2(mark.right() + 10.0, mark.center().y),
                Align2::LEFT_CENTER,
                "PhoeCord",
                theme::semibold(16.0),
                color::TEXT,
            );
        }

        // Tabs.
        let item_h = 40.0;
        let gap = 4.0;
        let inset = 10.0;
        let first = full.top() + 76.0;
        let item = |i: usize| {
            Rect::from_min_size(
                pos2(side.left() + inset, first + i as f32 * (item_h + gap)),
                vec2(w - inset * 2.0, item_h),
            )
        };
        let tabs = self.tabs();
        let sel = tabs.iter().position(|t| *t == self.tab).unwrap_or(0);
        let target = item(sel);
        let id = Id::new("sidebar");
        let y = motion::tween(
            &ctx,
            id.with("y"),
            target.top(),
            dur::TAB,
            motion::in_out_cubic,
        );
        let pill = Rect::from_min_size(pos2(target.left(), y), target.size());
        p.rect(
            pill,
            theme::radius(theme::R_CONTROL),
            color::RAISED,
            theme::stroke(1.0, color::LINE_STRONG),
            StrokeKind::Inside,
        );
        // The rose bar stretches towards the new tab and then catches up: its leading edge
        // moves faster than its trailing one.
        let down = target.top() >= y;
        let (lead, trail) = (dur::TAB * 0.75, dur::TAB * 1.3);
        let bar_top = motion::tween(
            &ctx,
            id.with("bt"),
            target.top() + 11.0,
            if down { trail } else { lead },
            motion::out_cubic,
        );
        let bar_bottom = motion::tween(
            &ctx,
            id.with("bb"),
            target.bottom() - 11.0,
            if down { lead } else { trail },
            motion::out_cubic,
        );
        p.rect_filled(
            Rect::from_x_y_ranges(
                (target.left() + 1.0)..=(target.left() + 4.0),
                bar_top..=bar_bottom.max(bar_top + 2.0),
            ),
            theme::radius(2),
            color::ROSE,
        );
        let mut picked = None;
        for (i, tab) in tabs.iter().enumerate() {
            let r = item(i);
            let label = self.tr.t(tab.key());
            let resp = ui.interact(r, id.with(i), Sense::click());
            resp.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::SelectableLabel,
                    true,
                    i == sel,
                    &label,
                )
            });
            if resp.clicked() && i != sel {
                picked = Some(i);
            }
            let on = motion::tween(
                &ctx,
                id.with(("on", i)),
                (i == sel) as u8 as f32,
                dur::TAB,
                motion::out_cubic,
            );
            let hov = motion::tween(
                &ctx,
                id.with(("h", i)),
                resp.hovered() as u8 as f32,
                dur::HOVER,
                motion::out_cubic,
            );
            if i != sel {
                p.rect_filled(
                    r,
                    theme::radius(theme::R_CONTROL),
                    theme::fade(color::SURFACE, hov),
                );
            }
            let fg = theme::lerp_color(
                theme::lerp_color(color::MUTED, color::TEXT, hov * 0.7),
                color::TEXT,
                on,
            );
            let glyph_col = theme::lerp_color(fg, color::ROSE, on);
            let icon_x = if rail {
                r.center().x
            } else {
                r.left() + 16.0 + 9.0
            };
            p.text(
                pos2(icon_x, r.center().y),
                Align2::CENTER_CENTER,
                tab.icon(),
                theme::icon(18.0),
                glyph_col,
            );
            if rail {
                if resp.hovered() {
                    resp.clone().on_hover_text(&label);
                }
            } else {
                let font = theme::medium(theme::T_BODY);
                let room = r.right() - (r.left() + 42.0) - 8.0;
                let text = crate::dialogs::elide_text(&p, &label, font.clone(), room);
                p.text(
                    pos2(r.left() + 42.0, r.center().y),
                    Align2::LEFT_CENTER,
                    text,
                    font,
                    fg,
                );
            }
            widgets::focus_ring(ui, &resp, r, theme::R_CONTROL);
        }
        // Up and down move between tabs when one has focus; Ctrl (Cmd) + 1-4 from anywhere.
        let focused = (0..tabs.len()).any(|i| ctx.memory(|m| m.has_focus(id.with(i))));
        if focused {
            let (up, dn) = ctx.input(|i| {
                (
                    i.key_pressed(egui::Key::ArrowUp),
                    i.key_pressed(egui::Key::ArrowDown),
                )
            });
            if up && sel > 0 {
                picked = Some(sel - 1);
            }
            if dn && sel + 1 < tabs.len() {
                picked = Some(sel + 1);
            }
            let (home, end) = ctx.input(|i| {
                (
                    i.key_pressed(egui::Key::Home),
                    i.key_pressed(egui::Key::End),
                )
            });
            if home {
                picked = Some(0);
            }
            if end {
                picked = Some(tabs.len() - 1);
            }
            if let Some(n) = picked {
                ctx.memory_mut(|m| m.request_focus(id.with(n)));
            }
        }
        if !ctx.wants_keyboard_input() && self.dialog.is_none() {
            let keys = [
                egui::Key::Num1,
                egui::Key::Num2,
                egui::Key::Num3,
                egui::Key::Num4,
            ];
            for (i, k) in keys.iter().enumerate().take(tabs.len()) {
                if ctx.input_mut(|inp| inp.consume_key(egui::Modifiers::COMMAND, *k)) {
                    picked = Some(i);
                }
            }
        }
        if let Some(i) = picked {
            self.go(&ctx, tabs[i]);
        }

        // Footer: the dry-run badge and the version.
        let mut y = side.bottom() - 18.0;
        if !rail {
            let v = p.layout_no_wrap(
                self.tr.f(
                    "gui-about-version",
                    &[("version", env!("CARGO_PKG_VERSION"))],
                ),
                theme::regular(theme::T_CAPTION),
                color::MUTED,
            );
            y -= v.size().y;
            p.galley(pos2(side.left() + 20.0, y), v, color::MUTED);
            y -= 8.0;
        }
        if self.backend.mode.is_dry() {
            let t = self.tr.t("gui-dry-run");
            if rail {
                let r = Rect::from_center_size(pos2(side.center().x, y - 12.0), vec2(28.0, 24.0));
                p.rect_filled(r, theme::radius(theme::R_CONTROL), color::WARN_BG);
                p.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    icon::FLASK,
                    theme::icon(15.0),
                    color::WARN,
                );
                ui.interact(r, Id::new("dry-chip"), Sense::hover())
                    .on_hover_text(t);
                y = r.top() - 10.0;
            } else {
                let g = p.layout_no_wrap(t, theme::medium(theme::T_CAPTION), color::WARN);
                let r = Rect::from_min_size(
                    pos2(side.left() + 18.0, y - 22.0),
                    vec2(g.size().x + 18.0, 22.0),
                );
                p.rect_filled(r, theme::radius(11), color::WARN_BG);
                p.galley(
                    pos2(r.left() + 9.0, r.center().y - g.size().y / 2.0),
                    g,
                    color::WARN,
                );
                y = r.top() - 10.0;
            }
        }
        let last_tab = item(tabs.len().saturating_sub(1)).bottom();
        self.sidebar_update(ui, side, rail, last_tab + 8.0, y - 4.0);
        side
    }

    fn content(&mut self, ui: &mut egui::Ui, area: Rect) {
        let ctx = ui.ctx().clone();
        let t = motion::tween_from(
            &ctx,
            Id::new("tab-enter"),
            0.0,
            1.0,
            dur::TAB,
            motion::out_quint,
        );
        // The tabs are stacked vertically, so the new one comes from the side it sits on.
        let dir = if self.tab.index() >= self.prev_tab.index() {
            1.0
        } else {
            -1.0
        };
        let dy = dir * 14.0 * (1.0 - t);
        let shifted = area.translate(vec2(0.0, dy));
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(shifted)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.set_clip_rect(area);
        child.set_opacity(t);
        if self.tab == Tab::Themes {
            // Editors and preview side by side, each with its own scrolling.
            self.themes_tab(&mut child, shifted);
            return;
        }
        egui::ScrollArea::vertical()
            .id_salt(("tab-scroll", self.tab.index()))
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                let w = ui.available_width();
                let gutter = if w < 640.0 { theme::S5 } else { theme::S7 };
                let col = theme::CONTENT_MAX.min(w - 2.0 * gutter);
                ui.add_space(40.0);
                ui.horizontal_top(|ui| {
                    ui.add_space(gutter);
                    ui.vertical(|ui| {
                        ui.set_width(col);
                        match self.tab {
                            Tab::Install => self.install_tab(ui),
                            Tab::Settings => self.settings_tab(ui),
                            Tab::About => self.about_tab(ui),
                            Tab::Themes => {}
                        }
                    });
                });
                ui.add_space(32.0);
            });
    }

    fn toasts(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        self.toasts.retain(|t| now - t.born < t.ttl + 0.3);
        let screen = ctx.content_rect();
        let mut y = screen.bottom() - 24.0;
        for t in self.toasts.iter().rev() {
            let id = Id::new(("toast", t.id));
            let alive = now - t.born < t.ttl;
            let a = motion::presence(ctx, id, alive, dur::ENTER, dur::EXIT);
            if !alive {
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after_secs((t.ttl - (now - t.born)) as f32);
            }
            let (fg, _) = t.tone.colors();
            let font = theme::medium(theme::T_BODY);
            let g = ctx.fonts_mut(|f| f.layout(t.text.clone(), font, color::TEXT, 460.0));
            let size = vec2(g.size().x + 54.0, g.size().y + 22.0);
            let rect = Rect::from_min_size(
                pos2(
                    screen.center().x - size.x / 2.0,
                    y - size.y + 12.0 * (1.0 - a),
                ),
                size,
            );
            let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, id));
            p.rect(
                rect,
                theme::radius(theme::R_TILE),
                theme::fade(color::RAISED, a),
                theme::stroke(1.0, theme::fade(color::LINE_STRONG, a)),
                StrokeKind::Inside,
            );
            let glyph = match t.tone {
                Tone::Ok => icon::CHECK_CIRCLE,
                Tone::Danger => icon::WARNING_CIRCLE,
                Tone::Warn => icon::WARNING,
                Tone::Neutral => icon::INFO,
            };
            p.text(
                pos2(rect.left() + 16.0, rect.center().y),
                Align2::LEFT_CENTER,
                glyph,
                theme::icon(18.0),
                theme::fade(fg, a),
            );
            p.galley(
                pos2(rect.left() + 42.0, rect.center().y - g.size().y / 2.0),
                g,
                theme::fade(color::TEXT, a),
            );
            y = rect.top() - 8.0;
        }
    }

    /// The dialog layer: a scrim that takes every click, and the card sliding up into place.
    fn dialogs(&mut self, ctx: &egui::Context) {
        let open = self.dialog.is_some();
        let t = motion::presence(ctx, Id::new("dialog"), open, dur::ENTER, dur::EXIT);
        if !open && t <= 0.001 {
            self.closing = None;
            return;
        }
        let screen = ctx.content_rect();
        egui::Area::new(Id::new("scrim"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (r, _) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter()
                    .rect_filled(r, 0.0, theme::fade(color::SCRIM, 0.72 * t));
            });
        let width = 460.0f32.min((screen.width() - 48.0).max(0.0));
        egui::Area::new(Id::new("dialog-card"))
            .order(egui::Order::Tooltip)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 14.0 * (1.0 - t)))
            .show(ctx, |ui| {
                ui.set_opacity(t);
                egui::Frame::new()
                    .fill(color::SURFACE)
                    .stroke(theme::stroke(1.0, color::LINE_STRONG))
                    .corner_radius(theme::radius(theme::R_DIALOG))
                    .inner_margin(egui::Margin::same(24))
                    .show(ui, |ui| {
                        ui.set_width(width);
                        egui::ScrollArea::vertical()
                            .max_height((screen.height() - 96.0).max(0.0))
                            .show(ui, |ui| {
                                ui.set_width(width);
                                if self.dialog.is_some() {
                                    let mut d = self.dialog.take();
                                    let keep = self.dialog_body(ui, d.as_mut().unwrap());
                                    if keep && self.dialog.is_none() {
                                        self.dialog = d;
                                    } else if !keep {
                                        self.closing = d;
                                    }
                                } else if let Some(mut d) = self.closing.take() {
                                    // Draw the closing dialog once more while it fades; ignore input.
                                    ui.disable();
                                    let _ = self.dialog_body(ui, &mut d);
                                    self.closing = Some(d);
                                }
                            });
                    });
            });
        if open && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.close_dialog();
        }
    }

    /// Ask before closing the window while a job changes the machine. Every
    /// user-started job counts, queued ones too (`protected_jobs`): install,
    /// uninstall, the update install, a Discord build download or removal, a
    /// profile or theme job, collecting logs, a launch being watched. The
    /// jobs the window starts by itself (the update check, the Discord build
    /// check) do not: abandoning them loses nothing. The flags beside the
    /// count cover the same jobs from the window's side, so a job whose
    /// message has not been folded in yet still holds the window.
    fn busy(&self) -> bool {
        use crate::discord_build::Step;
        self.backend.protected_jobs() > 0
            || matches!(self.flow, Flow::Installing { .. } | Flow::Uninstalling)
            || self.launching
            || self.collecting_logs
            || self.update_check.is_checking()
            || self.update_installing
            || self.discord.removing.is_some()
            || matches!(
                self.discord.step,
                Step::Downloading { .. } | Step::Unpacking
            )
            || !self.themes.updating_themes.is_empty()
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Debug screenshots fix the size themselves (`PHOECORD_GUI_SIZE`).
        #[cfg(debug_assertions)]
        let fit = crate::devshot::size().is_none();
        #[cfg(not(debug_assertions))]
        let fit = true;
        if fit {
            crate::window::fit(ctx, &mut self.window_tries);
        }
        // A status poller that died comes back instead of the status quietly
        // going stale for the rest of the run.
        self.backend.ensure_status_poller();
        while let Ok(m) = self.rx.try_recv() {
            self.handle(ctx, m);
        }
        // The Discord build check's hold is over: its failure stands on the
        // row, and the row tries again where nothing was found yet.
        if let Some((at, why)) = &self.discord_check_retry
            && ctx.input(|i| i.time) >= *at
        {
            let why = why.clone();
            self.discord_check_retry = None;
            self.discord.step =
                crate::discord_build::Step::Failed(crate::discord_build::Fail::Other(why));
        }
        if ctx.input(|i| i.viewport().close_requested()) && self.busy() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            let t = self.tr.t("gui-toast-wait");
            self.toast(ctx, t, Tone::Warn);
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(color::BG))
            .show(ctx, |ui| {
                // Modal: while a dialog is open the screen behind it takes
                // no clicks and no keyboard focus (Tab used to walk it).
                if self.dialog.is_some() {
                    ui.disable();
                }
                let full = ui.max_rect();
                // The window's light: where it sits depends on the screen (backdrop.rs).
                let light = match self.onboarding {
                    Some(step) => crate::backdrop::step_light(step),
                    None if self.terms_needed || self.terms_viewing => {
                        crate::backdrop::step_light(crate::onboarding::TERMS)
                    }
                    None => crate::backdrop::tab_light(self.tab.index()),
                };
                crate::backdrop::paint(ctx, ui.painter(), full, "window", light);
                // Below the strip the traffic lights sit in (macOS).
                let full = Rect::from_min_max(full.min + vec2(0.0, theme::TOP_INSET), full.max);
                // Under the opening animation the window comes in after the mark: the header
                // first, the rest a beat later (`crate::splash`).
                let entering = |ui: &mut egui::Ui, content: bool| {
                    let (alpha, rise) = crate::splash::reveal(ui.ctx(), content);
                    let mut child = ui.new_child(
                        egui::UiBuilder::new().max_rect(full.translate(vec2(0.0, rise))),
                    );
                    child.set_clip_rect(full);
                    child.set_opacity(alpha);
                    child
                };
                let mut whole = entering(ui, true);
                let ui = &mut whole;
                if let Some(step) = self.onboarding {
                    // The terms step moves on by itself once they are accepted.
                    if step == crate::onboarding::TERMS && !self.terms_needed {
                        self.onboard_to(ctx, crate::onboarding::PICK);
                    }
                    let step = self.onboarding.unwrap_or(step);
                    self.onboarding_screen(ui, full, step);
                    return;
                }
                if self.terms_needed || self.terms_viewing {
                    self.terms_screen(ui, full);
                    return;
                }
                // The sidebar slides in from the left under the opening animation.
                let (alpha, off) = crate::splash::reveal(ui.ctx(), false);
                let mut side_ui =
                    ui.new_child(egui::UiBuilder::new().max_rect(full.translate(vec2(-off, 0.0))));
                side_ui.set_clip_rect(full);
                side_ui.set_opacity(alpha);
                let side = self.sidebar(&mut side_ui, full.translate(vec2(-off, 0.0)));
                let area = Rect::from_min_max(pos2(side.right() + off, full.top()), full.max);
                self.content(ui, area);
            });
        self.dialogs(ctx);
        self.toasts(ctx);
        crate::splash::show(ctx);
        crate::update_splash::overlay(ctx, &self.backend.mode.paths().data, &self.tr);
        #[cfg(debug_assertions)]
        crate::devshot::frame(ctx);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string(REDUCE_KEY, self.reduce_motion.to_string());
        storage.set_string(SOUNDS_KEY, self.sounds.enabled().to_string());
        // A kept project that could not be read is put aside whole before the
        // defaults standing in for it replace it, even if the themes tab was
        // never opened (opening it writes the same text to a `.bak` file).
        if let Some(t) = self.themes.corrupt_backup() {
            storage.set_string(crate::tabs::themes::STORE_BAK_KEY, t.to_string());
        }
        storage.set_string(
            crate::tabs::themes::STORE_KEY,
            self.themes.project.to_json(),
        );
    }

    /// Scroll positions and the like start fresh on every start.
    fn persist_egui_memory(&self) -> bool {
        false
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        color::BG.to_normalized_gamma_f32()
    }
}

/// A row of buttons laid out left to right; returns which one was clicked.
pub fn button_row(ui: &mut egui::Ui, buttons: Vec<Button<'_>>) -> Option<usize> {
    let mut hit = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(theme::S2, theme::S2);
        for (i, b) in buttons.into_iter().enumerate() {
            if b.show(ui).clicked() {
                hit = Some(i);
            }
        }
    });
    hit
}

/// The pick after a refresh: the same card when it is still listed, else the first card with
/// PhoeCord on, else the first card.
pub fn keep_pick(current: Option<Pick>, s: &Status) -> Option<Pick> {
    if let Some(p) = current
        && s.client_of(&p).is_some()
    {
        return Some(p);
    }
    s.clients
        .iter()
        .find(|c| s.is_client_on(c))
        .or(s.clients.first())
        .map(|c| Pick::of(&c.client))
}

/// Whether this client is the Phoenix that Discord installs itself (Settings, Phoenix, Switch to
/// Phoenix): `%LOCALAPPDATA%\Discord\phoenix-<version>`. Derived from the discovered path only.
pub fn is_early_access_phoenix(c: &Client) -> bool {
    // On Linux: `~/.config/discord*/phoenix-<version>`, whichever channel's folder.
    c.channel == Channel::Phoenix
        && c.root
            .to_string_lossy()
            .replace('\\', "/")
            .rsplit('/')
            .next()
            .is_some_and(phoecord_loader::version::is_early_access_dir)
}

#[cfg(test)]
mod early_access_tests {
    use super::*;

    fn phoenix(root: &str) -> Client {
        Client {
            channel: Channel::Phoenix,
            source: phoecord_installer::discover::Source::Native,
            root: root.into(),
            exe: format!("{root}\\Discord.exe").into(),
            version: None,
        }
    }

    #[test]
    fn early_access_is_the_discord_phoenix_folder() {
        assert!(is_early_access_phoenix(&phoenix(
            r"C:\Users\a\AppData\Local\Discord\phoenix-1.0.12"
        )));
        assert!(!is_early_access_phoenix(&phoenix(
            r"C:\Users\a\AppData\Local\DiscordPhoenix\app"
        )));
        assert!(!is_early_access_phoenix(&phoenix(r"D:\Games\Phoenix")));
        // Linux: any channel's config folder; PhoeCord's own install is "elsewhere".
        assert!(is_early_access_phoenix(&phoenix(
            "/home/a/.config/discordptb/phoenix-2.0.101321"
        )));
        assert!(!is_early_access_phoenix(&phoenix(
            "/home/a/.local/share/phoecord-phoenix/app"
        )));
    }
}
