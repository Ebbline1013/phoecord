//! PhoeCord native loader (UI layer). Windows first; Linux as an `LD_PRELOAD` shared object
//! ([`linux`], task 3.4.3).
//!
//! Built as a `cdylib` named like a system DLL the client loads from its own folder (`version.dll`
//! or `winhttp.dll`), or on Linux as `libphoecord_loader.so`, which `phoecord launch` preloads
//! into Phoenix and whose constructor stands in for `DllMain`. Every export is forwarded to the
//! system copy ([`proxy_dll`]); on a worker thread ([`entry`]) the loader identifies the client
//! build ([`version`]), loads the signature tables ([`signatures`]), finds client functions by
//! AOB signature ([`aob`]) and installs hooks ([`hook`]).
//!
//! What the hooks do is the theme ([`theme`], Quick CSS, the animated [`backdrop`]), PhoeCord's
//! own settings section inside the client's settings ([`ui`], [`hooks::settings_host`]) and the
//! access gate's reader override ([`hooks::access_gate`]). The loader reads `config.toml`
//! itself (`phoecord_transport::config`); there is no proxy and no IPC to one. If a signature
//! misses after a Discord update, only the feature that needed it stays off.
//!
//! Everything that touches Win32 is `#[cfg(windows)]`, everything that touches Linux is
//! `#[cfg(target_os = "linux")]`; the parsing and resolution logic is platform-independent and
//! tested on every OS.
//!
//! The `dll` feature (on by default) is the DLL itself. Without it the crate is the parts the
//! CLI, the installer and the setup window use on disk: signatures, locators, the theme format
//! and the config-facing helpers. `links` adds themes and icon packs from a link; `player` is
//! the CLI's name for that plus the file dialogs.

pub mod aob;
/// What moves behind the client: effects and animated pictures.
#[cfg(feature = "dll")]
pub mod backdrop;
pub mod check;
pub mod choice;
pub mod div_layout;
pub mod element_ids;
/// The typed locators of the in-process hook targets (`hooks::found` is this module). Built without
/// the `dll` feature too: `phoecord launch` runs the same locators on `Discord.exe` on disk.
#[path = "hooks/found.rs"]
pub mod found;
pub mod iat;
#[cfg(windows)]
pub mod inject;
mod kept;
/// The Linux loader (3.4.3): its constructor, memory, image and the stop-the-world of the hooks.
/// The parsing parts build on every OS.
pub mod linux;
pub mod locators;
pub mod log;
/// The macOS loader (P.89): its constructor, the arm64 detours and the re-signed copy it runs in.
/// The parsing parts build on every OS.
pub mod macos;
/// The next build Discord installs, searched before its first start.
#[cfg(windows)]
pub mod next_build;
pub mod pe;
pub mod plan;
/// Portable mode's credential store (M8).
pub mod portable_store;
pub mod search;
pub mod signatures;
pub mod structural;
pub mod supported;
pub mod taskbar;
pub mod theme;
pub mod ui;
pub mod version;

/// The allocator of the hooks' suspended window.
#[cfg(all(windows, feature = "dll"))]
pub mod window_heap;

/// In-process hooks: locators, panic guards, the theme and the settings section.
#[cfg(feature = "dll")]
pub mod hooks;

/// The worker's steps shared by the Windows and Linux loaders (task 3.4.4).
#[cfg(all(native_hooks, feature = "dll"))]
pub mod worker;

/// Starting the loader's own pieces in a launch: the config, read directly.
#[cfg(feature = "dll")]
pub mod start;

#[cfg(all(windows, feature = "dll"))]
pub mod entry;
#[cfg(all(
    any(
        windows,
        all(target_os = "linux", target_arch = "x86_64"),
        all(target_os = "macos", target_arch = "aarch64")
    ),
    feature = "dll"
))]
pub mod hook;
#[cfg(all(windows, feature = "dll"))]
pub mod proxy_dll;
/// Where the client's UI is: this process's windows and the other Discord processes.
#[cfg(all(windows, feature = "dll"))]
pub mod ui_check;
