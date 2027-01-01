//! Settings (language, motion, folders), About, and the terms screen.

use crate::app::{App, button_row};
use crate::motion;
use crate::onboarding::LIST_W;
use crate::sound::Sfx;
use crate::text::{self, Tr};
use crate::theme::{self, color};
use crate::widgets::{self, Button, Kind, Tone};
use eframe::egui::{self, Id, Rect, Sense, vec2};
use egui_phosphor::regular as icon;
use phoecord_transport::config::Config;

const REPO: &str = "https://github.com/Ebbline1013/phoecord";
/// PDSTheme, whose theme core the setup carries (3.1.1, 3.1.5).
const PDSTHEME: &str = "https://github.com/PrikolProvider/PDSTheme";
/// Midnight, whose palette is a built-in theme.
const MIDNIGHT: &str = "https://github.com/refact0r/midnight-discord";
/// Catppuccin for Discord, whose four flavours are built-in themes.
const CATPPUCCIN: &str = "https://github.com/catppuccin/discord";
/// ClearVision v7, a built-in theme.
const CLEARVISION: &str = "https://github.com/ClearVision/ClearVision-v7";
/// Dark Matter, a built-in theme.
const DARK_MATTER: &str = "https://github.com/DiscordStyles/DarkMatter";
/// Discord+, a built-in theme.
const DISCORD_PLUS: &str = "https://github.com/PlusInsta/discord-plus";
/// NotAnotherAnimeTheme, a built-in theme.
const ANIME: &str = "https://github.com/puckzxz/NotAnotherAnimeTheme";
const SIMPLE_ICONS: &str = "https://github.com/simple-icons/simple-icons";

/// How long a switch whose change runs on a worker stays busy before it is
/// given up on (the job's answer or the next status read normally lands far
/// sooner; a lost answer must not leave the switch stuck for good).
const SWITCH_PENDING_SECS: f64 = 20.0;

/// The state a pending switch is still moving to, if it is: the status has not
/// caught up with the target yet and the wait has not run out.
fn pending_target(pending: Option<(bool, f64)>, on: bool, now: f64) -> Option<bool> {
    match pending {
        Some((target, since)) if target != on && now - since < SWITCH_PENDING_SECS => Some(target),
        _ => None,
    }
}

impl App {
    /// A switch whose change runs on a worker (`set_discord_autostart` and
    /// kin): while it runs the switch shows the state being moved to, busy and
    /// unclickable, so a second click cannot race the first job and the old
    /// state is not shown as if nothing had been asked. Returns the state to
    /// move to on the click that starts the job. The pending mark lives in the
    /// egui memory, keyed by `id`: the window's own state is the app's, and
    /// this is only the switch's.
    fn async_switch(&mut self, ui: &mut egui::Ui, id: &str, on: bool, label: &str) -> Option<bool> {
        let now = ui.ctx().input(|i| i.time);
        let key = Id::new(("switch-pending", id));
        let pending = ui.ctx().data(|d| d.get_temp::<(bool, f64)>(key));
        if let Some(target) = pending_target(pending, on, now) {
            widgets::switch_busy(ui, target, label);
            return None;
        }
        if let Some((target, since)) = pending {
            ui.ctx().data_mut(|d| d.remove::<(bool, f64)>(key));
            if target != on && now - since >= SWITCH_PENDING_SECS {
                // Given up on: say so instead of quietly flipping back.
                let t = self.tr.t("gui-err-generic-title");
                self.toast(ui.ctx(), t, Tone::Danger);
            }
        }
        if widgets::switch(ui, on, label).clicked() {
            let target = !on;
            ui.ctx().data_mut(|d| d.insert_temp(key, (target, now)));
            return Some(target);
        }
        None
    }

    /// A settings group: title and hint on the left, the control below on narrow windows.
    pub(super) fn setting(
        &mut self,
        ui: &mut egui::Ui,
        title: &str,
        hint: &str,
        control: impl FnOnce(&mut App, &mut egui::Ui),
    ) {
        // Groups come in one after another when the tab opens.
        let n = ui.ctx().data_mut(|d| {
            let k = d.get_temp_mut_or_default::<usize>(Id::new("setting-n"));
            *k += 1;
            *k - 1
        });
        let s = motion::stagger_in(ui.ctx(), Id::new(crate::app::TAB_AGE), n);
        ui.scope(|ui| {
            ui.set_opacity(s);
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
            ui.painter().rect_filled(r, 0.0, color::LINE);
            ui.add_space(theme::S4);
            let wide = ui.available_width() >= 620.0;
            if wide {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(260.0);
                        widgets::text(ui, title, theme::semibold(theme::T_BODY), color::TEXT);
                        widgets::caption(ui, hint);
                    });
                    ui.add_space(theme::S5);
                    ui.vertical(|ui| control(self, ui));
                });
            } else {
                widgets::text(ui, title, theme::semibold(theme::T_BODY), color::TEXT);
                widgets::caption(ui, hint);
                ui.add_space(theme::S2);
                control(self, ui);
            }
            ui.add_space(theme::S5);
        });
    }

    pub(crate) fn settings_tab(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        ctx.data_mut(|d| d.insert_temp(Id::new("setting-n"), 0usize));
        widgets::h1(ui, self.tr.t("gui-settings-title"));
        ui.add_space(theme::S6);

        // Language.
        let t = self.tr.t("gui-settings-lang");
        let h = self.tr.t("gui-settings-lang-hint");
        self.setting(ui, &t, &h, |app, ui| {
            let width = ui.available_width().min(260.0);
            app.language_list(ui, "lang-pick", width);
        });

        // Font.
        let t = self.tr.t("gui-settings-font");
        let h = self.tr.t("gui-settings-font-hint");
        self.setting(ui, &t, &h, |app, ui| {
            use crate::theme::FontChoice;
            let opts = [
                (FontChoice::Auto, app.tr.t("gui-settings-font-auto")),
                (FontChoice::SfPro, "SF Pro".to_string()),
                (FontChoice::FluxerSans, "Fluxer Sans".to_string()),
                (FontChoice::Onest, "Onest".to_string()),
            ];
            let cur = FontChoice::from_config(app.config.font.as_deref());
            let idx = opts.iter().position(|(v, _)| *v == cur).unwrap_or(0);
            let labels: Vec<String> = opts.iter().map(|o| o.1.clone()).collect();
            if let Some(i) = widgets::tabs(ui, Id::new("font-seg"), &labels, idx, 16.0) {
                let v = opts[i].0;
                match app.save_config(|c| c.font = v.config_value().map(str::to_string)) {
                    Ok(()) => crate::theme::set_font_choice(ui.ctx(), v),
                    Err(e) => {
                        let t = app.tr.f("gui-err-io", &[("why", &e)]);
                        app.toast(ui.ctx(), t, Tone::Danger);
                    }
                }
            }
        });

        // Motion.
        let t = self.tr.t("gui-settings-motion");
        let h = self.tr.t("gui-settings-motion-hint");
        self.setting(ui, &t, &h, |app, ui| {
            ui.horizontal(|ui| {
                let label = app.tr.t("gui-settings-motion-switch");
                if widgets::switch(ui, app.reduce_motion, &label).clicked() {
                    app.reduce_motion = !app.reduce_motion;
                    motion::set_reduced(ui.ctx(), app.reduce_motion);
                }
                ui.add_space(theme::S2);
                widgets::body(ui, label);
            });
        });

        // Gate-only (2.4.30): Discord Phoenix with the access gate's bypass and nothing else.
        let t = self.tr.t("gui-settings-gate-only");
        let h = self.tr.t("gui-settings-gate-only-hint");
        self.setting(ui, &t, &h, |app, ui| {
            use phoecord_transport::config::GateOnly;
            let opts = [
                (GateOnly::Auto, app.tr.t("gui-settings-gate-only-auto")),
                (GateOnly::On, app.tr.t("gui-settings-gate-only-on")),
                (GateOnly::Off, app.tr.t("gui-settings-gate-only-off")),
            ];
            let cur = app.config.phoenix.gate_only;
            let idx = opts.iter().position(|(v, _)| *v == cur).unwrap_or(0);
            let labels: Vec<String> = opts.iter().map(|o| o.1.clone()).collect();
            if let Some(i) = widgets::tabs(ui, Id::new("gate-only-seg"), &labels, idx, 16.0) {
                let v = opts[i].0;
                if let Err(e) = app.save_config(|c| c.phoenix.gate_only = v) {
                    let t = app.tr.f("gui-err-io", &[("why", &e)]);
                    app.toast(ui.ctx(), t, Tone::Danger);
                }
            }
        });

        self.profiles_setting(ui);

        // PDSTheme's UI sounds in the themes tab (3.1.2).
        let t = self.tr.t("gui-settings-sounds");
        let h = self.tr.t("gui-settings-sounds-hint");
        self.setting(ui, &t, &h, |app, ui| {
            ui.horizontal(|ui| {
                let label = app.tr.t("gui-settings-sounds-switch");
                let on = app.sounds.enabled();
                if widgets::switch(ui, on, &label).clicked() {
                    // PDSTheme: the "on" sound after turning them on, the "off" one before
                    // turning them off.
                    if on {
                        app.sounds.play(Sfx::ToggleOff);
                        app.sounds.set_enabled(false);
                    } else {
                        app.sounds.set_enabled(true);
                        app.sounds.play(Sfx::ToggleOn);
                    }
                }
                ui.add_space(theme::S2);
                widgets::body(ui, label);
            });
        });

        // PhoeCord's own updates (2.4.5).
        let t = self.tr.t("gui-settings-update");
        let h = self.tr.t("gui-settings-update-hint");
        self.setting(ui, &t, &h, |app, ui| {
            if !app.actions.self_update {
                // Portable mode: the launcher updates PhoeCord; no switch, no button.
                widgets::caption(ui, app.tr.t("gui-settings-update-portable"));
                return;
            }
            ui.horizontal(|ui| {
                let label = app.tr.t("gui-settings-update-switch");
                let on = phoecord_installer::update::auto_enabled(&app.config.extra);
                if widgets::switch(ui, on, &label).clicked()
                    && let Err(e) =
                        app.save_config(|c| phoecord_installer::update::set_auto(&mut c.extra, !on))
                {
                    let t = app.tr.f("gui-err-io", &[("why", &e)]);
                    app.toast(ui.ctx(), t, Tone::Danger);
                }
                ui.add_space(theme::S2);
                widgets::body(ui, label);
            });
            ui.add_space(theme::S1);
            let version = phoecord_installer::update::current_version().to_string();
            let mut line = app
                .tr
                .f("gui-settings-update-version", &[("version", &version)]);
            match &app.update_note {
                Some(crate::update::Note::Ready(v)) => {
                    line = app.tr.f("gui-update-ready", &[("version", v)]);
                }
                Some(crate::update::Note::Waiting(v)) => {
                    line = app.tr.f("gui-update-waiting", &[("version", v)]);
                }
                Some(crate::update::Note::Manual { version, page }) => {
                    line = app.tr.f(
                        "gui-settings-update-manual",
                        &[("version", version), ("page", page)],
                    );
                }
                _ => {}
            }
            let checked = match &app.update_check {
                crate::update::CheckState::Checking => {
                    Some(app.tr.t("gui-settings-update-checking"))
                }
                crate::update::CheckState::UpToDate(v) => {
                    Some(app.tr.f("gui-settings-update-uptodate", &[("version", v)]))
                }
                crate::update::CheckState::Available(v) => {
                    Some(app.tr.f("gui-settings-update-available", &[("version", v)]))
                }
                crate::update::CheckState::Portable => {
                    Some(app.tr.t("gui-settings-update-portable"))
                }
                crate::update::CheckState::Failed(why) => Some(
                    app.tr
                        .f("gui-settings-update-check-failed", &[("why", why)]),
                ),
                _ => None,
            };
            widgets::caption(ui, checked.as_deref().unwrap_or(&line));
            ui.add_space(theme::S1);
            let label = app.tr.t("gui-settings-update-check");
            if Button::new(&label, Kind::Secondary)
                .busy(app.update_check.is_checking())
                .show(ui)
                .clicked()
            {
                app.update_check = crate::update::CheckState::Checking;
                crate::update::check_now(&app.backend);
            }
            if app
                .update_note
                .as_ref()
                .is_some_and(|n| n.installable().is_some())
            {
                // A newer release is downloaded and checked: install it now.
                let label = app.tr.t("gui-settings-update-now");
                ui.add_space(theme::S1);
                if Button::new(&label, Kind::Primary)
                    .busy(app.update_installing)
                    .show(ui)
                    .clicked()
                {
                    app.update_now(&ui.ctx().clone());
                }
            }
            if let Some(e) = &app.update_error {
                let col = Tone::Danger.colors().0;
                let msg = app.tr.f("gui-update-failed", &[("why", e)]);
                widgets::text(ui, msg, theme::regular(theme::T_CAPTION), col);
            }
        });

        // Open Discord with PhoeCord at sign-in (Windows).
        if phoecord_installer::system::Os::current() == phoecord_installer::system::Os::Windows {
            let t = self.tr.t("gui-settings-discord-autostart");
            let h = self.tr.t("gui-settings-discord-autostart-hint");
            self.setting(ui, &t, &h, |app, ui| {
                if !app.actions.discord_autostart {
                    widgets::caption(ui, app.tr.t("gui-portable-note"));
                    return;
                }
                ui.horizontal(|ui| {
                    let label = app.tr.t("gui-settings-discord-autostart-switch");
                    let on = app.status.as_ref().is_some_and(|s| s.discord_autostart);
                    if let Some(want) = app.async_switch(ui, "discord-autostart", on, &label) {
                        // The install the Run value starts: the picked one, else the first.
                        let target = app.status.as_ref().and_then(|s| {
                            app.selected
                                .as_ref()
                                .and_then(|p| s.target_of(p))
                                .or_else(|| {
                                    let listed: Vec<_> =
                                        s.clients.iter().map(|c| c.client.clone()).collect();
                                    phoecord_installer::discord_autostart::default_target(&listed)
                                })
                        });
                        app.backend.set_discord_autostart(want, target);
                    }
                    ui.add_space(theme::S2);
                    widgets::body(ui, label);
                });
            });
        }

        // Discord's own shortcuts start PhoeCord too (Windows).
        if phoecord_installer::system::Os::current() == phoecord_installer::system::Os::Windows {
            let t = self.tr.t("gui-settings-discord-shortcuts");
            let h = self.tr.t("gui-settings-discord-shortcuts-hint");
            self.setting(ui, &t, &h, |app, ui| {
                if !app.actions.discord_autostart {
                    widgets::caption(ui, app.tr.t("gui-portable-note"));
                    return;
                }
                ui.horizontal(|ui| {
                    let label = app.tr.t("gui-settings-discord-shortcuts-switch");
                    let on = app.status.as_ref().is_some_and(|s| s.discord_shortcuts);
                    if let Some(want) = app.async_switch(ui, "discord-shortcuts", on, &label) {
                        app.backend.set_discord_shortcuts(want);
                    }
                    ui.add_space(theme::S2);
                    widgets::body(ui, label);
                });
            });
        }

        // Desktop shortcut for "Discord Phoenix (PhoeCord)" (Windows; #845).
        if phoecord_installer::system::Os::current() == phoecord_installer::system::Os::Windows {
            let t = self.tr.t("gui-settings-desktop-shortcut");
            let h = self.tr.t("gui-settings-desktop-shortcut-hint");
            self.setting(ui, &t, &h, |app, ui| {
                ui.horizontal(|ui| {
                    let label = app.tr.t("gui-settings-desktop-shortcut-switch");
                    let on = phoecord_installer::early_access::desktop_shortcut_enabled(
                        &app.config.extra,
                    );
                    if widgets::switch(ui, on, &label).clicked()
                        && let Err(e) = app.save_config(|c| {
                            phoecord_installer::early_access::set_desktop_shortcut_enabled(
                                &mut c.extra,
                                !on,
                            )
                        })
                    {
                        let t = app.tr.f("gui-err-io", &[("why", &e)]);
                        app.toast(ui.ctx(), t, Tone::Danger);
                    }
                    ui.add_space(theme::S2);
                    widgets::body(ui, label);
                });
            });
        }

        // Folders.
        let t = self.tr.t("gui-settings-files");
        let h = self.tr.t("gui-settings-files-hint");
        self.setting(ui, &t, &h, |app, ui| {
            let data = app.backend.mode.paths().data;
            let cfg = app.backend.mode.paths().config;
            let a = app.tr.t("gui-settings-open-data");
            let b = app.tr.t("gui-settings-open-config");
            let hit = button_row(
                ui,
                vec![
                    Button::new(&a, Kind::Secondary).icon(icon::FOLDER_OPEN),
                    Button::new(&b, Kind::Secondary).icon(icon::FILE_TEXT),
                ],
            );
            let target = match hit {
                Some(0) => Some(data),
                Some(1) => cfg.parent().map(|p| p.to_path_buf()),
                _ => None,
            };
            if let Some(p) = target {
                if let Err(e) = std::fs::create_dir_all(&p)
                    .map_err(anyhow::Error::from)
                    .and_then(|()| crate::backend::open_path(&p))
                {
                    let t = app.tr.f("gui-err-io", &[("why", &format!("{e:#}"))]);
                    app.toast(ui.ctx(), t, Tone::Danger);
                }
            }
        });
        let _ = ctx;
    }

    /// Change and save `config.toml`.
    pub(crate) fn save_config(&mut self, f: impl FnOnce(&mut Config)) -> Result<(), String> {
        let path = self.backend.mode.paths().config;
        let mut c = Config::load_or_init(&path).map_err(|e| format!("{e:#}"))?;
        f(&mut c);
        c.save(&path).map_err(|e| format!("{e:#}"))?;
        self.config = c;
        Ok(())
    }

    /// The language list: "System", then every language, with the current choice shown. Settings,
    /// the welcome screen and the terms screen use the same one. `true`: the language changed.
    pub(crate) fn language_list(&mut self, ui: &mut egui::Ui, id: &str, width: f32) -> bool {
        let opts = text::language_options(&self.tr);
        let idx = text::language_index(
            self.config
                .effective_language(phoecord_i18n::detect_os_language().as_deref()),
        );
        let name = self.tr.t("gui-settings-lang");
        let mut picked = None;
        // As tall as the buttons, so that it stands in line with them on the bottom bar.
        ui.spacing_mut().interact_size.y = 36.0;
        // Every language in view without scrolling, however many there are: a row is
        // the interact height plus the item spacing, and the list stops short of the
        // window's height so it always fits on screen.
        let row = ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
        let height = (opts.len() as f32 * row + 16.0).min(ui.ctx().content_rect().height() * 0.85);
        let list = egui::ComboBox::from_id_salt(id)
            .selected_text(&opts[idx].1)
            .width(width)
            .height(height)
            .show_ui(ui, |ui| {
                for (i, (_, label)) in opts.iter().enumerate() {
                    if ui.selectable_label(i == idx, label.as_str()).clicked() {
                        picked = Some(i);
                    }
                }
            });
        list.response.widget_info(|| {
            let mut info = egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, true, &name);
            info.current_text_value = Some(opts[idx].1.clone());
            info
        });
        let Some(i) = picked else {
            return false;
        };
        let v = opts[i].0.map(str::to_string);
        // Compared with the pick in effect, not the stored one: picking the stored
        // language again after it stopped holding this system must still record it.
        let current = self
            .config
            .effective_language(phoecord_i18n::detect_os_language().as_deref())
            .map(str::to_string);
        if v == current {
            return false;
        }
        match self.save_config(|c| c.set_language(v.clone())) {
            Ok(()) => {
                self.tr = Tr::new(v.as_deref());
                true
            }
            Err(e) => {
                let t = self.tr.f("gui-err-io", &[("why", &e)]);
                self.toast(ui.ctx(), t, Tone::Danger);
                false
            }
        }
    }

    pub(crate) fn about_tab(&mut self, ui: &mut egui::Ui) {
        let (r, _) = ui.allocate_exact_size(vec2(56.0, 56.0), Sense::hover());
        theme::paint_mark(ui.painter(), r);
        ui.add_space(theme::S4);
        widgets::h1(ui, "PhoeCord");
        widgets::muted(
            ui,
            self.tr.f(
                "gui-about-version",
                &[("version", env!("CARGO_PKG_VERSION"))],
            ),
        );
        ui.add_space(theme::S3);
        ui.scope(|ui| {
            ui.set_max_width(560.0f32.min(ui.available_width()));
            widgets::body(ui, self.tr.t("gui-about-body"));
        });
        ui.add_space(theme::S5);
        let source = self.tr.t("gui-about-source");
        let issue = self.tr.t("gui-about-report");
        let terms = self.tr.t("gui-about-terms");
        match button_row(
            ui,
            vec![
                Button::new(&source, Kind::Secondary).icon(icon::GITHUB_LOGO),
                Button::new(&issue, Kind::Secondary).icon(icon::BUG),
                Button::new(&terms, Kind::Secondary).icon(icon::FILE_TEXT),
            ],
        ) {
            Some(0) => ui.ctx().open_url(egui::OpenUrl::new_tab(REPO)),
            Some(1) => ui
                .ctx()
                .open_url(egui::OpenUrl::new_tab(format!("{REPO}/issues"))),
            Some(2) => {
                self.terms_viewing = true;
                self.terms_at_end = false;
            }
            _ => {}
        }
        ui.add_space(theme::S6);
        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
        ui.painter().rect_filled(line, 0.0, color::LINE);
        ui.add_space(theme::S5);
        self.credits(ui);
    }

    /// Credits: the repository link, PDSTheme (whose theme core the setup carries, 3.1.5) and Midnight. The
    /// licences ship as files in the installers instead of being listed here.
    fn credits(&mut self, ui: &mut egui::Ui) {
        widgets::title(ui, self.tr.t("gui-credits"));
        ui.add_space(theme::S2);
        let repo = REPO.trim_start_matches("https://");
        if Button::new(repo, Kind::Ghost)
            .icon(icon::GITHUB_LOGO)
            .show(ui)
            .clicked()
        {
            ui.ctx().open_url(egui::OpenUrl::new_tab(REPO));
        }
        ui.add_space(theme::S1);
        if Button::new(&self.tr.t("gui-credits-pdstheme"), Kind::Ghost)
            .icon(icon::GITHUB_LOGO)
            .show(ui)
            .clicked()
        {
            ui.ctx().open_url(egui::OpenUrl::new_tab(PDSTHEME));
        }
        ui.add_space(theme::S1);
        if Button::new(&self.tr.t("gui-credits-midnight"), Kind::Ghost)
            .icon(icon::GITHUB_LOGO)
            .show(ui)
            .clicked()
        {
            ui.ctx().open_url(egui::OpenUrl::new_tab(MIDNIGHT));
        }
        ui.add_space(theme::S1);
        if Button::new(&self.tr.t("gui-credits-catppuccin"), Kind::Ghost)
            .icon(icon::GITHUB_LOGO)
            .show(ui)
            .clicked()
        {
            ui.ctx().open_url(egui::OpenUrl::new_tab(CATPPUCCIN));
        }
        ui.add_space(theme::S1);
        if Button::new(&self.tr.t("gui-credits-clearvision"), Kind::Ghost)
            .icon(icon::GITHUB_LOGO)
            .show(ui)
            .clicked()
        {
            ui.ctx().open_url(egui::OpenUrl::new_tab(CLEARVISION));
        }
        for (line, url) in [
            ("gui-credits-dark-matter", DARK_MATTER),
            ("gui-credits-discord-plus", DISCORD_PLUS),
            ("gui-credits-anime", ANIME),
        ] {
            ui.add_space(theme::S1);
            if Button::new(&self.tr.t(line), Kind::Ghost)
                .icon(icon::GITHUB_LOGO)
                .show(ui)
                .clicked()
            {
                ui.ctx().open_url(egui::OpenUrl::new_tab(url));
            }
        }
        ui.add_space(theme::S1);
        if Button::new(&self.tr.t("gui-credits-simple-icons"), Kind::Ghost)
            .icon(icon::GITHUB_LOGO)
            .show(ui)
            .clicked()
        {
            ui.ctx().open_url(egui::OpenUrl::new_tab(SIMPLE_ICONS));
        }
    }

    /// The terms of use, before anything else on first start (and from About later).
    pub(crate) fn terms_screen(&mut self, ui: &mut egui::Ui, full: Rect) {
        let ctx = ui.ctx().clone();
        let lang = self.tr.lang().to_string();
        let md = phoecord_installer::terms::text(&lang);
        let w = 640.0f32.min(full.width() - 48.0);
        let left = full.center().x - w / 2.0;
        let bar_h = 84.0;
        let top = Rect::from_min_max(
            egui::pos2(left, full.top() + 36.0),
            egui::pos2(left + w, full.bottom()),
        );
        // Title block; its height decides where the text starts.
        let mut head = ui.new_child(egui::UiBuilder::new().max_rect(top));
        // In the onboarding the mark is on its top bar already.
        if self.onboarding.is_none() {
            let (mark, _) = head.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
            theme::paint_mark(head.painter(), mark);
            head.add_space(theme::S3);
        }
        widgets::h1(
            &mut head,
            self.tr.t(if self.terms_viewing {
                "gui-terms-title-view"
            } else {
                "gui-terms-title"
            }),
        );
        head.add_space(2.0);
        widgets::muted(
            &mut head,
            self.tr.f(
                "gui-terms-sub",
                &[(
                    "version",
                    &phoecord_installer::terms::TERMS_VERSION.to_string(),
                )],
            ),
        );
        let top = head.min_rect();
        let text_rect = Rect::from_min_max(
            egui::pos2(left, top.bottom() + 18.0),
            egui::pos2(left + w, full.bottom() - bar_h),
        );
        ui.painter().line_segment(
            [
                text_rect.left_top() - vec2(0.0, 1.0),
                text_rect.right_top() - vec2(0.0, 1.0),
            ],
            theme::stroke(1.0, color::LINE),
        );
        let mut body = ui.new_child(egui::UiBuilder::new().max_rect(text_rect));
        body.set_clip_rect(text_rect.expand2(vec2(12.0, 0.0)));
        let out = egui::ScrollArea::vertical()
            .id_salt(("terms", &lang))
            .auto_shrink([false, false])
            .max_width(text_rect.width())
            .max_height(text_rect.height())
            .show(&mut body, |ui| {
                ui.set_width(text_rect.width() - 14.0);
                ui.add_space(theme::S3);
                crate::terms::show(ui, md, text_rect.width() - 14.0);
                ui.add_space(theme::S5);
            });
        let at_end = out.state.offset.y + out.inner_rect.height() >= out.content_size.y - 8.0;
        if at_end {
            self.terms_at_end = true;
        }
        // Fade the bottom edge of the text while there is more to read.
        if !at_end {
            let fade = Rect::from_min_max(
                egui::pos2(text_rect.left(), text_rect.bottom() - 36.0),
                text_rect.max,
            );
            let mut mesh = egui::epaint::Mesh::default();
            mesh.colored_vertex(fade.left_top(), egui::Color32::TRANSPARENT);
            mesh.colored_vertex(fade.right_top(), egui::Color32::TRANSPARENT);
            mesh.colored_vertex(fade.right_bottom(), color::BG);
            mesh.colored_vertex(fade.left_bottom(), color::BG);
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(0, 2, 3);
            ui.painter().add(mesh);
        }
        // Bottom bar.
        let bar = Rect::from_min_max(
            egui::pos2(left, full.bottom() - bar_h),
            egui::pos2(left + w, full.bottom()),
        );
        ui.painter().line_segment(
            [bar.left_top(), bar.right_top()],
            theme::stroke(1.0, color::LINE),
        );
        let mut b = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(bar.shrink2(vec2(0.0, 18.0)))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        if self.terms_viewing {
            let close = self.tr.t("gui-close");
            if Button::new(&close, Kind::Primary).show(&mut b).clicked() {
                self.terms_viewing = false;
            }
            return;
        }
        let accept = self.tr.t("gui-terms-accept");
        let quit = self.tr.t("gui-terms-quit");
        let ready = self.terms_at_end;
        b.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let accept_resp = Button::new(&accept, Kind::Primary)
                .icon(icon::CHECK)
                .enabled(ready)
                .show(ui);
            if !ready {
                // Also on narrow windows, where the caption beside it
                // does not fit: hovering the dimmed button says why.
                accept_resp
                    .clone()
                    .on_hover_text(self.tr.t("gui-terms-scroll"));
            }
            if accept_resp.clicked() {
                match self.backend.mode.env().and_then(|env| {
                    phoecord_installer::terms::accept(
                        &env,
                        phoecord_installer::terms::TERMS_VERSION,
                    )
                }) {
                    Ok(()) => {
                        self.terms_needed = false;
                        motion::forget(&ctx, Id::new("tab-enter"));
                    }
                    Err(e) => {
                        let t = self.tr.f("gui-err-io", &[("why", &format!("{e:#}"))]);
                        self.toast(&ctx, t, Tone::Danger);
                    }
                }
            }
            if Button::new(&quit, Kind::Ghost).show(ui).clicked() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            // On narrow windows the hint would run into the language list; the dimmed
            // Accept and the fading text say the same there.
            if !ready && bar.width() >= 600.0 {
                widgets::caption(ui, self.tr.t("gui-terms-scroll"));
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let width = ui.available_width().min(LIST_W);
                if self.language_list(ui, "terms-lang", width) {
                    self.terms_at_end = false;
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pending_switch_waits_for_the_status_then_lets_go() {
        // Asked to turn on at t=10, status still off: busy towards on.
        assert_eq!(pending_target(Some((true, 10.0)), false, 12.0), Some(true));
        // The status caught up: no longer pending.
        assert_eq!(pending_target(Some((true, 10.0)), true, 12.0), None);
        // The answer never came: given up on instead of stuck busy for good.
        assert_eq!(
            pending_target(Some((true, 10.0)), false, 10.0 + SWITCH_PENDING_SECS),
            None
        );
        assert_eq!(pending_target(None, false, 12.0), None);
    }
}
