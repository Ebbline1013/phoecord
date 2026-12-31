//! The settings pages' shared pieces: the language they are shown in, and writing an edit to
//! `config.toml` directly (the loader reads the file itself; there is no engine or proxy to ask).

use phoecord_transport::config::Config;

/// The language of the tab: the config's, else the system's, else English.
pub fn language(config: &Config) -> String {
    phoecord_i18n::resolve_language(
        None,
        config.language.as_deref(),
        phoecord_i18n::detect_os_language().as_deref(),
    )
    .lang
}

/// `edit` made to a fresh read of the `config.toml` at `path` (the defaults when there is none),
/// written only when it succeeds. Returns the saved config, for the next page.
pub(crate) fn persist_file(
    path: &std::path::Path,
    edit: impl FnOnce(&mut Config) -> Result<(), String>,
) -> Result<Config, String> {
    let mut cfg = if path.exists() {
        Config::load(path).map_err(|e| format!("{e:#}"))?
    } else {
        Config::default()
    };
    edit(&mut cfg)?;
    cfg.save(path).map_err(|e| format!("{e:#}"))?;
    Ok(cfg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edit_is_written_to_the_file_and_a_failed_one_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let saved = persist_file(&path, |cfg| {
            cfg.language = Some("ja".into());
            Ok(())
        })
        .unwrap();
        assert_eq!(saved.language.as_deref(), Some("ja"));
        assert_eq!(Config::load(&path).unwrap().language.as_deref(), Some("ja"));
        assert!(persist_file(&path, |_| Err("no".into())).is_err());
        assert_eq!(Config::load(&path).unwrap().language.as_deref(), Some("ja"));
    }
}
