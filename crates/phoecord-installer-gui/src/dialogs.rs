//! The dialogs that are not one tab's own, and a text helper the sidebar shares.

use crate::app::{App, Dialog, button_row};
use crate::theme::{self, color};
use crate::widgets::{self, Button, Kind, Tone};
use eframe::egui;
use egui_phosphor::regular as icon;

impl App {
    /// Draw the open dialog; false when it should close.
    pub(crate) fn dialog_body(&mut self, ui: &mut egui::Ui, d: &mut Dialog) -> bool {
        match d {
            Dialog::Uninstall => {
                widgets::title(ui, self.tr.t("gui-uninstall-title"));
                ui.add_space(theme::S2);
                widgets::muted(ui, self.tr.t("gui-uninstall-body"));
                if let Some(key) = crate::tabs::install::app_stays_key() {
                    ui.add_space(theme::S2);
                    widgets::muted(ui, self.tr.t(key));
                }
                ui.add_space(theme::S5);
                let un = self.tr.t("gui-uninstall");
                let cancel = self.tr.t("gui-cancel");
                match button_row(
                    ui,
                    vec![
                        Button::new(&un, Kind::Primary).icon(icon::TRASH),
                        Button::new(&cancel, Kind::Ghost),
                    ],
                ) {
                    Some(0) => {
                        self.confirm_uninstall();
                        false
                    }
                    Some(1) => false,
                    _ => true,
                }
            }
            Dialog::ResetTheme => self.reset_theme_dialog(ui),
            Dialog::ThemeLink(state) => self.theme_link_dialog(ui, state),
            Dialog::DeleteTheme { id, name } => self.delete_theme_dialog(ui, id, name),
            Dialog::StartFailed(f) => {
                widgets::title(ui, self.tr.t("gui-start-failed-title"));
                ui.add_space(theme::S2);
                if f.said.is_empty() {
                    widgets::muted(ui, self.tr.t("gui-start-failed-silent"));
                } else {
                    widgets::muted(ui, self.tr.t("gui-start-failed-body"));
                    ui.add_space(theme::S2);
                    widgets::text(
                        ui,
                        f.said.clone(),
                        egui::FontId::monospace(theme::T_CAPTION),
                        color::DANGER,
                    );
                }
                if let Some(log) = &f.log {
                    ui.add_space(theme::S2);
                    widgets::caption(
                        ui,
                        self.tr.f(
                            "gui-start-failed-log",
                            &[("path", &log.display().to_string())],
                        ),
                    );
                }
                ui.add_space(theme::S5);
                let open = self.tr.t("gui-open-log");
                let close = self.tr.t("gui-close");
                let mut buttons = Vec::new();
                if f.log.is_some() {
                    buttons.push(Button::new(&open, Kind::Ghost).icon(icon::FILE_TEXT));
                }
                buttons.push(Button::new(&close, Kind::Primary));
                let hit = button_row(ui, buttons);
                match (hit, &f.log) {
                    (Some(0), Some(log)) => {
                        if let Err(e) = crate::backend::open_path(log) {
                            let t = self.tr.f("gui-open-failed", &[("why", &format!("{e:#}"))]);
                            self.toast(ui.ctx(), t, Tone::Danger);
                        }
                        true
                    }
                    (Some(_), _) => false,
                    (None, _) => true,
                }
            }
        }
    }
}

/// `s` cut to fit `width`, with an ellipsis (the sidebar's labels).
pub(crate) fn elide_text(p: &egui::Painter, s: &str, font: egui::FontId, width: f32) -> String {
    let fits = |t: &str| {
        p.layout_no_wrap(t.to_string(), font.clone(), color::TEXT)
            .size()
            .x
            <= width
    };
    if fits(s) {
        return s.to_string();
    }
    let chars: Vec<char> = s.chars().collect();
    let (mut lo, mut hi) = (0, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let t: String = chars[..mid].iter().collect::<String>() + "…";
        if fits(&t) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    chars[..lo]
        .iter()
        .collect::<String>()
        .trim_end()
        .to_string()
        + "…"
}
