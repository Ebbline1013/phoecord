//! Starting the loader's own pieces in a launch.
//!
//! There is no proxy and no plugin engine any more: the loader reads `config.toml` itself
//! (`phoecord_transport::config`), and what it starts is the theme, the background picture, the
//! settings section and the access gate. This module is the one place that resolves where the
//! config and the data folder are and reads the config as it stands, so every surface sees the
//! same files the settings page writes.

use phoecord_transport::config::{Config, Paths};

/// Where `config.toml` and the data folder are for this launch (portable mode included).
pub fn paths() -> Paths {
    Paths::resolve()
}

/// The config as it stands on disk; a missing or unreadable file is the default config, which
/// is what a first run before the settings page writes anything means.
pub fn config() -> Config {
    let paths = paths();
    if paths.config.is_file() {
        Config::load(&paths.config).unwrap_or_default()
    } else {
        Config::default()
    }
}

/// The interface language of this launch: the config's choice, else the system's, else English
/// (`crate::ui::settings::language`).
pub fn language() -> String {
    crate::ui::settings::language(&config())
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
