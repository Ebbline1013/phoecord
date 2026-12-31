//! PhoeCord installer window: terms of use, install / repair / uninstall, themes and settings,
//! without a terminal. The work itself is done by `phoecord-installer`, the same code
//! `phoecord setup` and `phoecord uninstall` run.
//!
//! `--dry-run` keeps every change inside a sandbox folder (`PHOECORD_GUI_SANDBOX`, default
//! `<temp>/phoecord-gui-dry-run`); `--demo` adds made-up Discord Phoenix installs to it (for
//! screenshots), `--demo-empty` none.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod backdrop;
mod backend;
#[cfg(debug_assertions)]
mod devshot;
mod dialogs;
mod discord_build;
mod motion;
mod onboarding;
mod pds;
mod portable_ui;
mod sound;
mod splash;
mod tabs;
mod terms;
mod text;
mod theme;
mod update;
mod update_splash;
mod widgets;
mod window;

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    // `phoecord launch` shows this while the setup of an update runs; nothing else is done.
    if let Some(r) = update_splash::maybe_run(&args) {
        return r;
    }
    let mode = backend::Mode::from_args(&args);
    // One window per data folder: a second start goes away instead of opening
    // another window onto the same install, config and jobs. The wait is for
    // a handover: an update relaunch starts the new window before the old one
    // exits, and the new one must not go away for that. A dry run's sandbox
    // is its own data folder, so it never blocks the real window. The guard
    // is taken before the update below, so a second start cannot install an
    // update under the window that is already open either.
    let Some(_instance) = backend::take_instance(
        &mode.paths().data,
        "window",
        std::time::Duration::from_secs(3),
    ) else {
        return Ok(());
    };
    // A downloaded PhoeCord update is installed before the window opens (exits when it takes over).
    let notes = update::at_start(&mode);
    // Debug builds: `PHOECORD_GUI_SIZE` (crate::devshot) fixes the size, ignoring the saved one.
    #[cfg(debug_assertions)]
    let fixed = devshot::size();
    #[cfg(not(debug_assertions))]
    let fixed: Option<[f32; 2]> = None;
    let size = fixed.unwrap_or(window::DEFAULT);
    let viewport = eframe::egui::ViewportBuilder::default().with_title("PhoeCord");
    // macOS: no separate grey title bar. The window's own near-black runs under the traffic
    // lights, which sit in a strip of `theme::TOP_INSET` the layout leaves free.
    #[cfg(target_os = "macos")]
    let viewport = viewport
        .with_fullsize_content_view(true)
        .with_titlebar_shown(false)
        .with_title_shown(false)
        .with_movable_by_background(true);
    let options = eframe::NativeOptions {
        viewport: viewport
            .with_app_id("dev.phoecord.installer")
            .with_inner_size(size)
            .with_min_inner_size([480.0, 520.0])
            .with_icon(theme::icon_data()),
        persist_window: fixed.is_none(),
        // Portable mode keeps the window's own state in its data folder, not in `%APPDATA%`; a dry
        // run in its sandbox, so it never changes the real window's.
        persistence_path: match &mode.sandbox {
            Some(s) => Some(s.join("window.ron")),
            None => portable_ui::storage_path(if mode.portable() {
                phoecord_core::portable::current()
            } else {
                None
            }),
        },
        ..Default::default()
    };
    eframe::run_native(
        "PhoeCord",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, mode, notes)))),
    )
}

#[cfg(test)]
mod package_tests {
    /// The `.deb` and the `.rpm` share one menu entry and one icon size (found checking the
    /// 0.6.0 packages in Docker: the `.deb` had a generated entry and the 1024 px icon).
    #[test]
    fn deb_and_rpm_ship_the_same_menu_entry_and_icon() {
        let manifest = include_str!("../Cargo.toml");
        let entry = "assets/linux/phoecord-installer.desktop";
        assert!(
            manifest.contains(&format!("desktop-template = \"{entry}\"")),
            "the .deb must use the shared menu entry"
        );
        assert!(manifest.contains(&format!("source = \"{entry}\"")));
        let icons = manifest
            .lines()
            .find(|l| l.starts_with("icons = "))
            .expect("icons line");
        assert!(icons.contains("icon-256.png") && !icons.contains("icon-1024.png"));
        let desktop = include_str!("../assets/linux/phoecord-installer.desktop");
        for line in desktop.lines() {
            assert_eq!(line, line.trim_end(), "trailing space in {line:?}");
        }
        assert!(desktop.contains("\nExec=phoecord-installer\n"));
    }
}
