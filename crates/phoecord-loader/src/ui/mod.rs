//! PhoeCord's own settings section inside Phoenix, as plain data (task 2.3.24).
//!
//! `phoecord_page`, `themes_page` and `backup` are the three pages of the section;
//! `section` lays them out as a tree of nodes and says what a click does, and
//! `hooks::section_draw` draws them. `settings` is the shared config read/write the pages
//! commit through. `themes` is the themes list under the Themes page (list, preview, switch
//! and import, over `themes/*.toml` and `crate::theme`); it also builds without the `dll`
//! feature, for the CLI and the setup window. `system` (open a folder or link, restart the
//! client) and `file_dialog` are what the pages ask of the OS.

#[cfg(feature = "dll")]
pub mod backup;
pub mod clock;
#[cfg(all(any(feature = "dll", feature = "player"), windows))]
pub mod file_dialog;
/// The settings section's dialogs on Linux (3.4.4): `zenity` or `kdialog`.
#[cfg(all(any(feature = "dll", feature = "player"), target_os = "linux"))]
#[path = "file_dialog_unix.rs"]
pub mod file_dialog;
/// The same on macOS (P.89): the system's own dialogs, through `osascript`.
#[cfg(all(any(feature = "dll", feature = "player"), target_os = "macos"))]
#[path = "file_dialog_mac.rs"]
pub mod file_dialog;
pub mod motion;
#[cfg(feature = "dll")]
pub mod phoecord_page;
#[cfg(feature = "dll")]
pub mod section;
#[cfg(feature = "dll")]
pub mod settings;
#[cfg(feature = "dll")]
pub mod system;
pub mod theme_hint;
#[cfg(feature = "dll")]
pub mod theme_schedule;
pub mod themes;
#[cfg(feature = "dll")]
pub mod themes_page;
#[cfg(feature = "dll")]
pub mod transitions;

/// A system program by name (`xdg-open`, `zenity`, `kdialog`, `osascript`, `open`), as
/// the absolute path it is run by: a bare name would be looked for on `PATH`, which the
/// client's environment controls, so a folder the user was handed could put its own
/// program of that name first. Only the system folders are tried, and only a file that
/// is there and executable is answered.
#[cfg(all(not(windows), any(feature = "dll", feature = "player")))]
pub(crate) fn system_program(name: &str) -> Option<std::path::PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    [
        "/usr/bin",
        "/bin",
        "/usr/local/bin",
        "/run/current-system/sw/bin",
    ]
    .into_iter()
    .map(|dir| std::path::Path::new(dir).join(name))
    .find(|path| {
        std::fs::metadata(path)
            .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
    })
}
