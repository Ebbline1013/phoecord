//! The settings pages' shared pieces: the language they are shown in, and writing an edit to
//! `config.toml` directly (the loader reads the file itself; there is no engine or proxy to ask).

use phoecord_transport::config::Config;
use std::sync::{Mutex, PoisonError};

/// The language of the tab: the config's, else the system's, else English.
pub fn language(config: &Config) -> String {
    let os = phoecord_i18n::detect_os_language();
    phoecord_i18n::resolve_language(
        None,
        config.effective_language(os.as_deref()),
        os.as_deref(),
    )
    .lang
}

/// The config at `path` as it stands: the defaults when there is no file yet, and an error
/// when there is one that cannot be read or parsed. The two are never confused: a file that
/// is there but broken must not be treated as absent and overwritten with the defaults.
pub(crate) fn load_or_default(path: &std::path::Path) -> Result<Config, String> {
    match Config::load(path) {
        Ok(config) => Ok(config),
        // Simply not there yet, as against there and unreadable or broken.
        Err(e)
            if e.chain().any(|cause| {
                cause
                    .downcast_ref::<std::io::Error>()
                    .is_some_and(|io| io.kind() == std::io::ErrorKind::NotFound)
            }) =>
        {
            Ok(Config::default())
        }
        Err(e) => Err(format!("{e:#}")),
    }
}

/// One edit of `config.toml` at a time, whoever asks: a click on the client's thread and the
/// host's background thread (a picked video, a restore) both write through [`persist_file`],
/// and two read-modify-writes at once would each save over the other's edit.
static PERSIST: Mutex<()> = Mutex::new(());

/// `edit` made to a fresh read of the `config.toml` at `path` (the defaults when there is none),
/// written only when it succeeds. Returns the saved config, for the next page.
pub(crate) fn persist_file(
    path: &std::path::Path,
    edit: impl FnOnce(&mut Config) -> Result<(), String>,
) -> Result<Config, String> {
    let _one = PERSIST.lock().unwrap_or_else(PoisonError::into_inner);
    let mut cfg = load_or_default(path)?;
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

    #[test]
    fn a_missing_config_is_the_defaults_and_a_broken_one_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        assert_eq!(load_or_default(&path).unwrap().language, None);
        std::fs::write(&path, "language = [").unwrap();
        assert!(load_or_default(&path).is_err());
        // And an edit does not overwrite the broken file with the defaults.
        assert!(
            persist_file(&path, |cfg| {
                cfg.language = Some("ja".into());
                Ok(())
            })
            .is_err()
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "language = [");
        // There but unreadable (a folder where the file would be) is not "missing" either.
        let folder = dir.path().join("folder.toml");
        std::fs::create_dir(&folder).unwrap();
        assert!(load_or_default(&folder).is_err());
    }

    #[test]
    fn edits_from_two_threads_do_not_save_over_each_other() {
        let dir = tempfile::tempdir().unwrap();
        let path = std::sync::Arc::new(dir.path().join("config.toml"));
        let threads: Vec<_> = (0..8)
            .map(|_| {
                let path = path.clone();
                std::thread::spawn(move || {
                    persist_file(&path, |cfg| {
                        let count = cfg
                            .extra
                            .get("count")
                            .and_then(|c| c.as_integer())
                            .unwrap_or(0);
                        cfg.extra
                            .insert("count".into(), toml::Value::Integer(count + 1));
                        Ok(())
                    })
                    .unwrap();
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        assert_eq!(
            Config::load(&path).unwrap().extra["count"].as_integer(),
            Some(8)
        );
    }
}
