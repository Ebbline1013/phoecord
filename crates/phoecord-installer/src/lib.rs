//! PhoeCord installer: everything that changes the user's machine, in one auditable place.
//!
//! Find Discord Phoenix, fetch and update it, start it through PhoeCord, make its shortcuts, and
//! undo all of it. A GUI front end sits on top of this library; the CLI calls the same functions.
//! What an older PhoeCord put on the machine (the local CA in the trust stores, the proxy's
//! autostart entries, loader copies in Electron clients, the flow service) is still undone by
//! [`uninstall`]; nothing here creates it any more.

/// The client the installer knows how to find. PhoeCord supports Discord Phoenix only; the type
/// stays so a shortcut, a launch and a picked install still name what they start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    /// The native Rust/GPUI client: Discord's early-access Phoenix, or PhoeCord's own install
    /// (`%LOCALAPPDATA%\DiscordPhoenix\app` on Windows; see [`discover`]).
    Phoenix,
}

impl Channel {
    pub fn name(self) -> &'static str {
        match self {
            Channel::Phoenix => "phoenix",
        }
    }
}

pub mod apply_lock;
pub mod discord_autostart;
pub mod discord_build;
pub mod discord_shortcuts;
pub mod discover;
pub mod early_access;
pub mod install;
pub mod launch;
/// Removal-only cleanup of what removed parts of PhoeCord left on the machine.
pub mod legacy;
pub mod loader;
pub mod log;
/// The re-signed copy of Phoenix that `launch` starts on macOS (P.89).
pub mod mac_copy;
pub mod mac_sign;
pub mod pe_version;
pub mod phoenix;
pub mod phoenix_release;
pub mod portable_phoenix_dir;
/// Starting programs without a console window.
pub mod process;
pub mod profiles;
pub mod redact;
pub mod report;
pub mod shortcut;
pub mod signatures;
pub mod system;
pub mod terms;
pub mod uninstall;
pub mod update;
pub mod update_splash;
pub mod warm;
