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
