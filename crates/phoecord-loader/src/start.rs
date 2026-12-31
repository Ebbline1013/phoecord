//! Starting the loader's own pieces in a launch.
//!
//! There is no proxy and no plugin engine any more: the loader reads `config.toml` itself
//! (`phoecord_transport::config`), and what it starts is the theme, the background picture, the
//! settings section and the access gate. This module is the one place that resolves where the
//! config and the data folder are, so every surface sees the same files the settings page
//! writes.

use phoecord_transport::config::Paths;

/// Where `config.toml` and the data folder are for this launch (portable mode included).
pub fn paths() -> Paths {
    Paths::resolve()
}

/// Marks this build failed in the launcher's check cache
/// ([`crate::choice::mark_failed`]), from what `phoecord launch` told this
/// process ([`crate::choice::Launched`]): the next launch then goes
/// gate-only until the signature folder changes. `text_hash` is the running
/// build's `.text` hash. `true` when the mark was written; `false` when the
/// launcher gave no cache or no signature hash (a sideloaded DLL, a launch
/// by hand), or the cache could not be written.
///
/// Call it when a hook that was attempted failed to install or panicked —
/// the failure the mark exists for — not for a locator miss, a skipped part
/// or a client the hooks do not apply to: those are already the check's own
/// verdict, and marking them would keep a fixed build gate-only.
pub fn mark_launch_failed(text_hash: &str) -> bool {
    let Some(launched) = crate::choice::Launched::from_env() else {
        return false;
    };
    let (Some(cache), Some(signatures_hash)) = (launched.cache, launched.signatures_hash) else {
        return false;
    };
    crate::choice::mark_failed(&cache, text_hash, &signatures_hash).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_paths_are_the_config_crates_own() {
        let paths = paths();
        assert_eq!(paths.config, Paths::resolve().config);
        assert_eq!(paths.data, Paths::resolve().data);
    }
}
