//! In-process hooks of the loader: the theme, PhoeCord's settings section and the access gate.
//!
//! * [`found`]: typed locators (`Found<T>`) over the `signatures/*.toml` entries; each one that
//!   fails turns off only its own hook.
//! * [`guard`]: the panic guard every hook entry runs under.
//! * [`view_wrap`]: PhoeCord code around a Phoenix view's render, keyed by view (2.3.10).
//! * [`theme`]: writes a loaded theme into the live `ManaTheme` palette by token name, from a
//!   detour on the accessor (2.3.1).
//! * [`mana_theme`]: the theme from the client's start, a detour on
//!   `App::set_global::<ManaTheme>` (2.4.20); [`theme`] is its fallback.
//! * [`background`], [`colour_remap`], [`element_rules`], [`icon_pack`]: the rest of what a
//!   theme does to the client.
//! * [`settings_host`], [`settings_sidebar`], [`settings_page`], [`section_draw`]: PhoeCord's
//!   own section in the client's settings.
//! * [`access_gate`]: `ClientAccessGate`'s reader override.
//! * [`abi`]: the client's values read through reads that may fail.
//! * `detour` (Windows x64): the inline detour machinery.

pub mod abi;

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub use crate::linux::memory::ProcessMemory;
/// macOS: `mach_vm_read_overwrite` on its own task (P.89).
#[cfg(target_os = "macos")]
pub use crate::macos::memory::ProcessMemory;

/// The client's image, as `start..end` of its mappings, once a worker set it (the Linux worker
/// does, 3.4.4): what a check of a vtable or code pointer the client handed over compares with.
static IMAGE: std::sync::OnceLock<std::ops::Range<usize>> = std::sync::OnceLock::new();

/// The client's image range a worker set ([`set_image`]), if any.
pub fn image_range() -> Option<std::ops::Range<usize>> {
    IMAGE.get().cloned()
}

/// Sets [`in_image`]'s range; the first one set stays.
pub fn set_image(range: std::ops::Range<usize>) {
    let _ = IMAGE.set(range);
}

/// `addr` as the log writes it: `rva 0x…` (from the image's start) where the worker set the
/// image's range (Linux), else the address itself.
pub fn rva_text(addr: usize) -> String {
    match IMAGE.get() {
        Some(r) if r.contains(&addr) => format!("rva {:#x}", addr - r.start),
        _ => format!("{addr:#x}"),
    }
}

/// Whether `addr` lies in the client's image; `true` when no worker set the range (Windows keeps
/// its checks as they were).
pub fn in_image(addr: usize) -> bool {
    IMAGE.get().is_none_or(|r| r.contains(&addr))
}
/// This process's memory, read without faulting: `ReadProcessMemory` on itself on Windows
/// ([`detour::ProcessMemory`]), `process_vm_readv` on itself on Linux
/// ([`crate::linux::memory::ProcessMemory`], 3.4.4). Shared hook code reads through this one.
#[cfg(all(windows, target_arch = "x86_64"))]
pub use detour::ProcessMemory;

/// Where the loader has no native hooks (macOS, other CPUs) nothing is read: a stand-in so the
/// shared hook code builds, and every read is refused.
#[cfg(not(any(
    all(windows, target_arch = "x86_64"),
    all(target_os = "linux", target_arch = "x86_64"),
    target_os = "macos"
)))]
#[derive(Clone, Copy, Debug, Default)]
pub struct ProcessMemory;

#[cfg(not(any(
    all(windows, target_arch = "x86_64"),
    all(target_os = "linux", target_arch = "x86_64"),
    target_os = "macos"
)))]
impl abi::Memory for ProcessMemory {
    fn read(&self, _addr: usize, buf: &mut [u8]) -> bool {
        buf.is_empty()
    }
}
/// `ClientAccessGate`'s reader override (task 2.4.26); see its module doc for status.
pub mod access_gate;
/// The theme's background picture behind the client, on the view-render wrap (task 3.1.4).
pub mod background;
/// A click on a `div` of PhoeCord's own (task 2.3.24).
pub mod click;
/// Colours outside the palette: `[remap]` on the client's colour builder (task 3.1.4).
pub mod colour_remap;
#[cfg(all(windows, target_arch = "x86_64"))]
pub mod detour;
#[cfg(all(windows, target_arch = "x86_64"))]
pub mod early;
pub mod element;
/// Asking the client for one more frame, for motion (task 2.4.9).
pub mod frames;
/// A picture from an `https` URL, built by the client's own functions (task 2.4.12).
pub mod image;
pub use crate::found;
/// Env switches to find which half of the settings section a crash needs (task 2.3.24).
pub mod diag;
/// Joining the client's dismiss stack, so Escape closes a modal alone (task 2.3.24).
pub mod dismiss;
/// The element ID recorder: a read-only container layout hook while recording (Midnight's port).
#[cfg(native_hooks)]
pub mod element_ids;
#[cfg(native_hooks)]
pub mod element_rules;
pub mod guard;
pub mod icon_colour;
/// The icons of an icon pack in place of the client's (`theme::icon_packs`).
pub mod icon_pack;
/// The client's text field on PhoeCord's pages (task 2.3.24).
pub mod input;
pub mod input_handler;
pub mod mana_theme;
/// Message alerts for an account the client holds them back for (#1096).
#[cfg(all(native_hooks, target_arch = "x86_64"))]
pub mod message_alerts;
/// What stands at a function's entry beside a mod that patched it (task 2.3.24).
pub mod patched_entry;
/// One pending redraw per view, for the hooks that ask to be rendered again later.
pub mod pending_redraw;
pub mod portable;
/// Programs of the PC that a portable client starts (the browser) get the PC's own folders.
#[cfg(windows)]
pub mod portable_env;
/// Phoenix's own restart (Ctrl+R) goes through `phoecord launch`, so it keeps PhoeCord.
#[cfg(windows)]
pub mod restart;
/// PhoeCord's settings pages as the client's elements (task 2.3.24).
pub mod section_draw;
#[cfg(native_hooks)]
pub mod settings_host;
#[cfg(native_hooks)]
pub mod settings_page;
/// PhoeCord's section in the settings sidebar (task 2.3.24).
#[cfg(native_hooks)]
pub mod settings_sidebar;
/// The settings pane's title for PhoeCord's pages (task 2.3.24).
#[cfg(native_hooks)]
pub mod settings_title;
pub mod skip;
/// Layout and colours of a `div` of PhoeCord's own (task 2.3.24).
pub mod style;
pub mod switch;
/// The live theme palette (task 2.3.1): [`theme::write_theme`] writes a loaded theme into it.
pub mod theme;
pub mod view_wrap;
