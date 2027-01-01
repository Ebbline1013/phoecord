//! The **PhoeCord** page of PhoeCord's settings section (task 2.3.24) as plain data: quick
//! actions and PhoeCord's own settings from `config.toml`.
//!
//! Only settings that are safe to change from inside the client are here: the language,
//! `[phoenix] no_expiry`, `no_tray` and `fingerprint_lock`, and `[update] auto`.
//! `[phoenix] also_inject` (DLLs loaded into the client) stays in the file. The fingerprint
//! lock's [`Edit`] is written only after the OS has verified the person at the keyboard
//! ([`crate::hooks::settings_host`]); nothing here asks or checks that itself.
//!
//! An [`Edit`] is checked and written straight to `config.toml` ([`file_commit`]), which the
//! loader reads itself. A [`QuickAction`] runs with [`run`].

use super::settings::persist_file;
use super::system::{RestartError, System};
use phoecord_transport::config::{Config, Paths};
use std::path::Path;

/// Where PhoeCord's source code is.
pub const SOURCE_URL: &str = env!("CARGO_PKG_REPOSITORY");

/// The community Discord (the README's invite), from the page's banner.
pub const COMMUNITY_URL: &str = "https://discord.gg/dV3pVd2aDY";

/// The languages PhoeCord has strings for, each named in itself.
pub const LANGUAGES: &[(&str, &str)] = &[
    ("en", "English"),
    ("ru", "Русский"),
    ("pl", "Polski"),
    ("es", "Español"),
    ("tr", "Türkçe"),
    ("id", "Bahasa Indonesia"),
    ("ar", "العربية"),
    ("ja", "日本語"),
];

/// The keys of the page's strings, so a test can check both languages have them.
pub const KEYS: &[&str] = &[
    "phoenix-pc-title",
    "phoenix-pc-sub",
    "phoenix-pc-actions",
    "phoenix-pc-open-folder",
    "phoenix-pc-restart",
    "phoenix-pc-source",
    "phoenix-pc-banner-title",
    "phoenix-pc-banner-body",
    "phoenix-pc-star",
    "phoenix-pc-community",
    "phoenix-pc-settings",
    "phoenix-pc-language",
    "phoenix-pc-language-system",
    "phoenix-pc-font",
    "phoenix-pc-font-auto",
    "phoenix-pc-updates",
    "phoenix-pc-updates-hint",
    "phoenix-pc-no-expiry",
    "phoenix-pc-no-expiry-hint",
    "phoenix-pc-discord-tray",
    "phoenix-pc-discord-tray-hint",
    "phoenix-pc-fingerprint",
    "phoenix-pc-fingerprint-hint",
    "phoenix-pc-fingerprint-err-unavailable",
    "phoenix-pc-fingerprint-err-failed",
    "phoenix-pc-needs-restart",
    "phoenix-pc-err-language",
    "phoenix-pc-err-open",
    "phoenix-pc-err-no-launcher",
    "phoenix-pc-err-restart",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum QuickAction {
    OpenSettingsFolder,
    RestartDiscord,
    SourceCode,
    /// The repository, from the banner's "Star on GitHub" (its own press: the tile is another).
    Star,
    /// The community Discord, from the banner only (not one of [`QuickAction::ALL`]'s tiles).
    Community,
}

impl QuickAction {
    pub const ALL: [QuickAction; 3] = [
        QuickAction::OpenSettingsFolder,
        QuickAction::RestartDiscord,
        QuickAction::SourceCode,
    ];

    fn key(self) -> &'static str {
        match self {
            QuickAction::OpenSettingsFolder => "phoenix-pc-open-folder",
            QuickAction::RestartDiscord => "phoenix-pc-restart",
            QuickAction::SourceCode => "phoenix-pc-source",
            QuickAction::Star => "phoenix-pc-star",
            QuickAction::Community => "phoenix-pc-community",
        }
    }
}

/// Why a quick action did not happen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActionError {
    Open(String),
    Restart(RestartError),
}

impl ActionError {
    pub fn text(&self, ui: &dyn Fn(&str) -> String) -> String {
        match self {
            ActionError::Open(why) => format!("{} ({why})", ui("phoenix-pc-err-open")),
            ActionError::Restart(RestartError::NoLauncher) => ui("phoenix-pc-err-no-launcher"),
            ActionError::Restart(RestartError::Failed(why)) => {
                format!("{} ({why})", ui("phoenix-pc-err-restart"))
            }
        }
    }
}

/// The folder that holds `config.toml` and `theme.toml`.
pub fn settings_folder(paths: &Paths) -> &Path {
    paths.config.parent().unwrap_or(&paths.data)
}

/// Does what `action` says.
pub fn run(action: QuickAction, paths: &Paths, system: &dyn System) -> Result<(), ActionError> {
    match action {
        QuickAction::OpenSettingsFolder => {
            let folder = settings_folder(paths);
            std::fs::create_dir_all(folder).map_err(|e| ActionError::Open(e.to_string()))?;
            system.open(folder.as_os_str()).map_err(ActionError::Open)
        }
        QuickAction::RestartDiscord => system.restart_client().map_err(ActionError::Restart),
        QuickAction::SourceCode | QuickAction::Star => {
            system.open(SOURCE_URL.as_ref()).map_err(ActionError::Open)
        }
        QuickAction::Community => system
            .open(COMMUNITY_URL.as_ref())
            .map_err(ActionError::Open),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Language,
    /// `font`: the installer window's font.
    Font,
    /// `[phoenix] no_expiry`.
    NoExpiry,
    /// `[phoenix] no_tray`, shown the other way round: on means Discord's icon shows.
    DiscordTray,
    /// `[update] auto`, as the installer window's switch.
    AutoUpdate,
    /// `[phoenix] fingerprint_lock`: the OS verifies the person before Discord opens.
    FingerprintLock,
}

/// Whether automatic updates are on: `[update] auto` in `config.toml`, on unless set off (the
/// installer's `update::auto_enabled`, read the same way).
pub fn auto_update(config: &Config) -> bool {
    config
        .extra
        .get("update")
        .and_then(|u| u.as_table())
        .and_then(|u| u.get("auto"))
        .and_then(|a| a.as_bool())
        .unwrap_or(true)
}

fn set_auto_update(config: &mut Config, on: bool) {
    // Something else under `update` is left as it is, not replaced by a table.
    let update = config
        .extra
        .entry("update")
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    if let Some(t) = update.as_table_mut() {
        t.insert("auto".into(), toml::Value::Boolean(on));
    }
}

/// How a setting is drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Input {
    Switch {
        on: bool,
    },
    /// `options` are `(value, label)`; the value `""` is the system's language.
    Choice {
        options: Vec<(String, String)>,
        selected: usize,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub setting: Setting,
    pub label: String,
    pub hint: Option<String>,
    pub input: Input,
    /// "Applies after Discord restarts.", for a setting that does.
    pub restart_note: Option<String>,
    /// The file holds a value PhoeCord cannot use; saving any value repairs it.
    pub warning: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub title: String,
    pub subtitle: String,
    pub actions_title: String,
    pub actions: Vec<(QuickAction, String)>,
    pub settings_title: String,
    pub fields: Vec<Field>,
}

/// The page for `config`.
pub fn page(config: &Config, ui: &dyn Fn(&str) -> String) -> Page {
    let mut options = vec![(String::new(), ui("phoenix-pc-language-system"))];
    options.extend(
        LANGUAGES
            .iter()
            .map(|(v, name)| (v.to_string(), name.to_string())),
    );
    let os = phoecord_i18n::detect_os_language();
    let (selected, bad_language) = match config.effective_language(os.as_deref()) {
        None => (0, false),
        // `ru-RU` and the like read as their language, as the rest of PhoeCord reads them.
        Some(l) => match phoecord_i18n::normalize(l)
            .and_then(|l| options.iter().position(|(v, _)| *v == l))
        {
            Some(i) => (i, false),
            None => (0, true),
        },
    };
    let fields = vec![
        Field {
            setting: Setting::Language,
            label: ui("phoenix-pc-language"),
            hint: None,
            input: Input::Choice { options, selected },
            restart_note: None,
            warning: bad_language.then(|| ui("phoenix-pc-err-language")),
        },
        Field {
            setting: Setting::Font,
            label: ui("phoenix-pc-font"),
            hint: None,
            input: Input::Choice {
                options: vec![
                    (String::new(), ui("phoenix-pc-font-auto")),
                    ("sf-pro".into(), "SF Pro".into()),
                    ("fluxer-sans".into(), "Fluxer Sans".into()),
                    ("onest".into(), "Onest".into()),
                ],
                selected: match config.font.as_deref() {
                    Some("sf-pro") => 1,
                    Some("fluxer-sans") => 2,
                    Some("onest") => 3,
                    _ => 0,
                },
            },
            restart_note: None,
            warning: None,
        },
        Field {
            setting: Setting::AutoUpdate,
            label: ui("phoenix-pc-updates"),
            hint: Some(ui("phoenix-pc-updates-hint")),
            input: Input::Switch {
                on: auto_update(config),
            },
            restart_note: None,
            warning: None,
        },
        Field {
            setting: Setting::NoExpiry,
            label: ui("phoenix-pc-no-expiry"),
            hint: Some(ui("phoenix-pc-no-expiry-hint")),
            input: Input::Switch {
                on: config.phoenix.no_expiry,
            },
            restart_note: Some(ui("phoenix-pc-needs-restart")),
            warning: None,
        },
        Field {
            setting: Setting::FingerprintLock,
            label: ui("phoenix-pc-fingerprint"),
            hint: Some(ui("phoenix-pc-fingerprint-hint")),
            input: Input::Switch {
                on: config.phoenix.fingerprint_lock,
            },
            restart_note: Some(ui("phoenix-pc-needs-restart")),
            warning: None,
        },
        Field {
            setting: Setting::DiscordTray,
            label: ui("phoenix-pc-discord-tray"),
            hint: Some(ui("phoenix-pc-discord-tray-hint")),
            input: Input::Switch {
                on: !config.phoenix.no_tray,
            },
            restart_note: Some(ui("phoenix-pc-needs-restart")),
            warning: None,
        },
    ];
    Page {
        title: ui("phoenix-pc-title"),
        subtitle: ui("phoenix-pc-sub"),
        actions_title: ui("phoenix-pc-actions"),
        actions: QuickAction::ALL.map(|a| (a, ui(a.key()))).to_vec(),
        settings_title: ui("phoenix-pc-settings"),
        fields,
    }
}

/// What the user set on the page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    /// `None`: the system's language.
    Language(Option<String>),
    /// `None`: automatic (SF Pro when installed, else Fluxer Sans).
    Font(Option<String>),
    NoExpiry(bool),
    /// Discord's own tray icon shows.
    DiscordTray(bool),
    AutoUpdate(bool),
    /// Written only after a verification passed; see the module note.
    FingerprintLock(bool),
    /// From the Themes page.
    ThemeSchedule(super::theme_schedule::Edit),
    /// From the Themes page: the animated background.
    Backdrop(crate::backdrop::settings::Edit),
    /// From the Themes page.
    Looks(crate::theme::looks::Edit),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditError {
    Language,
    /// `config.toml` could not be read or written.
    Config(String),
}

impl EditError {
    pub fn text(&self, ui: &dyn Fn(&str) -> String) -> String {
        match self {
            EditError::Language => ui("phoenix-pc-err-language"),
            EditError::Config(e) => e.clone(),
        }
    }
}

/// Whether `lang` is one of [`LANGUAGES`].
pub fn is_language(lang: &str) -> bool {
    LANGUAGES.iter().any(|(v, _)| *v == lang)
}

/// Checks `edit` without writing it, for a field that shows the error while the user types.
pub fn validate(edit: &Edit) -> Result<(), EditError> {
    match edit {
        Edit::Language(Some(l)) if !is_language(l) => Err(EditError::Language),
        Edit::Font(Some(f)) if !matches!(f.as_str(), "sf-pro" | "fluxer-sans" | "onest") => {
            Err(EditError::Language)
        }
        _ => Ok(()),
    }
}

/// `edit` applied to `config`, only when it is valid.
pub fn apply(config: &mut Config, edit: &Edit) -> Result<(), EditError> {
    validate(edit)?;
    match edit {
        Edit::Language(l) => config.set_language(l.clone()),
        Edit::Font(f) => config.font = f.clone(),
        Edit::NoExpiry(on) => config.phoenix.no_expiry = *on,
        Edit::DiscordTray(on) => config.phoenix.no_tray = !*on,
        Edit::AutoUpdate(on) => set_auto_update(config, *on),
        Edit::FingerprintLock(on) => config.phoenix.fingerprint_lock = *on,
        Edit::ThemeSchedule(edit) => super::theme_schedule::Schedule::apply(config, edit),
        Edit::Backdrop(edit) => crate::backdrop::settings::Settings::apply(config, edit),
        Edit::Looks(edit) => crate::theme::looks::apply(config, edit),
    }
    Ok(())
}

/// `edit` written to the `config.toml` at `path`. Returns the saved config, for the next page.
pub fn file_commit(path: &Path, edit: &Edit) -> Result<Config, EditError> {
    validate(edit)?;
    persist_file(path, |c| apply(c, edit).map_err(|e| format!("{e:?}"))).map_err(EditError::Config)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::system::fake::Fake;

    fn ui(key: &str) -> String {
        format!("<{key}>")
    }

    fn field(p: &Page, s: Setting) -> &Field {
        p.fields.iter().find(|f| f.setting == s).unwrap()
    }

    #[test]
    fn the_page_shows_the_config() {
        let p = page(&Config::default(), &ui);
        assert_eq!(p.actions.len(), 3);
        assert!(matches!(
            &field(&p, Setting::Language).input,
            Input::Choice {
                options,
                selected: 0
            } if options.len() == 1 + LANGUAGES.len() && options[0].0.is_empty()
        ));
        assert_eq!(
            field(&p, Setting::AutoUpdate).input,
            Input::Switch { on: true }
        );
        assert!(field(&p, Setting::NoExpiry).restart_note.is_some());
        assert_eq!(
            field(&p, Setting::FingerprintLock).input,
            Input::Switch { on: false },
            "the lock is off unless set"
        );
        assert!(p.fields.iter().all(|f| f.warning.is_none()));

        let mut c = Config::default();
        c.language = Some("ru-RU".into());
        let p = page(&c, &ui);
        assert!(matches!(
            field(&p, Setting::Language).input,
            Input::Choice { selected: 2, .. }
        ));
        c.language = Some("xx".into());
        assert!(field(&page(&c, &ui), Setting::Language).warning.is_some());
    }

    #[test]
    fn edits_are_checked_and_written_to_config_toml() {
        let t = tempfile::tempdir().unwrap();
        let path = t.path().join("config.toml");
        std::fs::write(&path, "future = 1\n").unwrap();
        file_commit(&path, &Edit::Language(Some("ru".into()))).unwrap();
        let c = file_commit(&path, &Edit::NoExpiry(true)).unwrap();
        assert_eq!(c.language.as_deref(), Some("ru"));
        assert!(Config::load(&path).unwrap().phoenix.no_expiry);

        let before = std::fs::read_to_string(&path).unwrap();
        assert!(before.contains("future = 1"));
        assert_eq!(
            file_commit(&path, &Edit::Language(Some("de".into()))).err(),
            Some(EditError::Language)
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), before);

        let c = file_commit(&path, &Edit::Language(None)).unwrap();
        assert_eq!(c.language, None);
    }

    #[test]
    fn updates_and_the_tray_are_shown_and_set() {
        let mut config = Config::default();
        apply(&mut config, &Edit::AutoUpdate(false)).unwrap();
        apply(&mut config, &Edit::DiscordTray(false)).unwrap();
        assert!(!auto_update(&config));
        assert!(config.phoenix.no_tray);
        let p = page(&config, &ui);
        assert_eq!(
            field(&p, Setting::AutoUpdate).input,
            Input::Switch { on: false }
        );
        assert_eq!(
            field(&p, Setting::DiscordTray).input,
            Input::Switch { on: false }
        );
        // `[update]` that is not a table is replaced, not an error.
        config
            .extra
            .insert("update".into(), toml::Value::Integer(1));
        apply(&mut config, &Edit::AutoUpdate(true)).unwrap();
        assert!(auto_update(&config));
    }

    #[test]
    fn the_fingerprint_lock_shows_and_sets() {
        let mut config = Config::default();
        apply(&mut config, &Edit::FingerprintLock(true)).unwrap();
        assert!(config.phoenix.fingerprint_lock);
        assert_eq!(
            field(&page(&config, &ui), Setting::FingerprintLock).input,
            Input::Switch { on: true }
        );
        apply(&mut config, &Edit::FingerprintLock(false)).unwrap();
        assert!(!config.phoenix.fingerprint_lock);
    }

    #[test]
    fn quick_actions_open_the_folder_the_source_and_restart() {
        let t = tempfile::tempdir().unwrap();
        let paths = Paths {
            config: t.path().join("cfg").join("config.toml"),
            data: t.path().join("data"),
        };
        let mut system = Fake::default();
        run(QuickAction::OpenSettingsFolder, &paths, &system).unwrap();
        run(QuickAction::SourceCode, &paths, &system).unwrap();
        run(QuickAction::RestartDiscord, &paths, &system).unwrap();
        let folder = t.path().join("cfg");
        assert!(folder.is_dir(), "made when missing");
        assert_eq!(
            *system.opened.borrow(),
            [
                folder.to_string_lossy().into_owned(),
                SOURCE_URL.to_string()
            ]
        );
        assert!(SOURCE_URL.starts_with("https://"));
        assert_eq!(*system.restarts.borrow(), 1);

        system.restart = Err(RestartError::NoLauncher);
        let e = run(QuickAction::RestartDiscord, &paths, &system).unwrap_err();
        assert_eq!(e.text(&ui), "<phoenix-pc-err-no-launcher>");
    }

    #[test]
    fn every_string_of_the_page_is_in_every_language() {
        for lang in ["en", "ru", "pl", "es", "tr", "id", "ar", "ja"] {
            let tr = phoecord_i18n::Localizer::new(lang);
            for key in KEYS {
                assert!(tr.has(key), "{lang}: {key} missing");
            }
        }
    }
}
