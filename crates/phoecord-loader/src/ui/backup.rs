//! The **Backup & Restore** page of PhoeCord's settings section (task 2.3.24): PhoeCord's
//! settings in one file, and back.
//!
//! The file is TOML, marked `format = "phoecord-backup"` with a `version`. It holds
//!
//! * `[phoecord]`: the settings of the PhoeCord page ([`super::phoecord_page`]) and the Themes
//!   page's tables (`theme_schedule`, `background_effect`, `looks`); an empty `language` means
//!   unset, a missing one is left as it is on restore;
//! * `[theme]`: `toml`, the contents of the active `theme.toml`; the table without it means the
//!   client's own colours, no table leaves the theme as it is;
//! * `[quick_css]`: `text`, the contents of `quick.css`; the table without it means no Quick
//!   CSS, no table leaves it as it is.
//!
//! **No secrets.** The rest of `config.toml` (paths of this computer, `also_inject`, the access
//! gate, the fingerprint lock) never leaves the computer, and a restore leaves it as it is:
//! a backup neither carries the lock to another computer nor turns this one's off. A backup written while
//! PhoeCord still had plugins carries a `[plugins]` table: it is read past and listed as
//! skipped, never restored.
//!
//! **Restore** is two steps: [`plan`] checks the whole file and says what it would overwrite,
//! then [`restore`] writes it. A `theme.toml` about to be replaced that is in no file of the
//! themes folder is first saved there, so a restore never loses a theme.

use super::phoecord_page::{auto_update, is_language};
use super::section::Ui;
use super::settings::persist_file;
use super::{themes, themes_page};
use crate::theme::Theme;
use phoecord_transport::config::{Config, Paths};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const FORMAT: &str = "phoecord-backup";
pub const VERSION: u32 = 1;
/// The name the save dialog offers.
pub const FILE_NAME: &str = "phoecord-backup.toml";
/// The largest backup read.
pub const MAX_BYTES: u64 = 4 * 1024 * 1024;
/// The largest theme or Quick CSS carried.
const MAX_THEME: usize = 1024 * 1024;
/// The config tables the Themes page owns, carried as they are.
const TABLES: [&str; 3] = ["theme_schedule", "background_effect", "looks"];

/// The keys of the page's strings, so a test can check both languages have them.
pub const KEYS: &[&str] = &[
    "phoenix-backup-title",
    "phoenix-backup-sub",
    "phoenix-backup-warning",
    "phoenix-backup-export",
    "phoenix-backup-import",
    "phoenix-backup-export-pick",
    "phoenix-backup-import-pick",
    "phoenix-backup-exported",
    "phoenix-backup-theme-left-out",
    "phoenix-backup-quick-css-left-out",
    "phoenix-backup-confirm-title",
    "phoenix-backup-confirm-yes",
    "phoenix-backup-nothing",
    "phoenix-backup-change-language",
    "phoenix-backup-change-settings",
    "phoenix-backup-change-theme",
    "phoenix-backup-change-theme-none",
    "phoenix-backup-change-quick-css",
    "phoenix-backup-skip-legacy",
    "phoenix-backup-restored",
    "phoenix-backup-needs-restart",
    "phoenix-backup-err-io",
    "phoenix-backup-err-not-backup",
    "phoenix-backup-err-version",
    "phoenix-backup-err-too-big",
    "phoenix-backup-err-language",
    "phoenix-backup-err-theme",
    "phoenix-backup-err-theme-write",
    "phoenix-backup-err-config",
    "gui-cancel",
];

/// What the page shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub title: String,
    pub subtitle: String,
    /// That an import overwrites the current settings.
    pub warning: String,
    pub export_label: String,
    pub import_label: String,
}

pub fn page(ui: &dyn Fn(&str) -> String) -> Page {
    Page {
        title: ui("phoenix-backup-title"),
        subtitle: ui("phoenix-backup-sub"),
        warning: ui("phoenix-backup-warning"),
        export_label: ui("phoenix-backup-export"),
        import_label: ui("phoenix-backup-import"),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BackupError {
    /// A file could not be read or written.
    Io(String),
    NotABackup(String),
    /// A backup of another version.
    Version(i64),
    TooBig,
    Language(String),
    /// The theme in the file is not a theme.
    Theme(String),
    /// The settings were restored, but not the theme or the Quick CSS.
    ThemeWrite(String),
    /// `config.toml` could not be read or written.
    Config(String),
}

impl BackupError {
    pub fn text(&self, ui: Ui<'_>) -> String {
        match self {
            BackupError::Io(why) => ui("phoenix-backup-err-io", &[("why", why)]),
            BackupError::NotABackup(why) => ui("phoenix-backup-err-not-backup", &[("why", why)]),
            BackupError::Version(v) => {
                ui("phoenix-backup-err-version", &[("version", &v.to_string())])
            }
            BackupError::TooBig => ui("phoenix-backup-err-too-big", &[]),
            BackupError::Language(l) => ui("phoenix-backup-err-language", &[("language", l)]),
            BackupError::Theme(why) => ui("phoenix-backup-err-theme", &[("why", why)]),
            BackupError::ThemeWrite(why) => ui("phoenix-backup-err-theme-write", &[("why", why)]),
            BackupError::Config(why) => ui("phoenix-backup-err-config", &[("why", why)]),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct File {
    format: String,
    version: u32,
    #[serde(default)]
    phoecord: Own,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    theme: Option<TextPart>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    quick_css: Option<TextPart>,
    /// A backup from the plugin era: read past, never restored.
    #[serde(default, skip_serializing)]
    plugins: Option<toml::Value>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Own {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    no_expiry: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    no_tray: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    auto_update: Option<bool>,
    /// The Themes page's tables, by name; an empty table clears the setting.
    #[serde(default, skip_serializing_if = "toml::Table::is_empty")]
    tables: toml::Table,
    /// Never carried: read past, so a file that names it is listed as skipped and a
    /// restore leaves this computer's lock as it is.
    #[serde(default, skip_serializing)]
    fingerprint_lock: Option<bool>,
    /// From the plugin era: read past, never restored.
    #[serde(default, skip_serializing)]
    upstream: Option<String>,
    #[serde(default, skip_serializing)]
    full_ready: Option<bool>,
}

#[derive(Serialize, Deserialize)]
struct TextPart {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    toml: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    text: Option<String>,
}

/// A file's contents, at most `most` bytes of them (one more is read to
/// tell, and kept, so a longer file still differs from anything wanted);
/// `None` when there is none. Never the whole of a huge file.
fn read_part(path: &Path, most: u64) -> std::io::Result<Option<Vec<u8>>> {
    use std::io::Read;
    match std::fs::File::open(path) {
        Ok(file) => {
            let mut bytes = Vec::new();
            file.take(most + 1).read_to_end(&mut bytes)?;
            Ok(Some(bytes))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// `text` as a theme, and its name.
fn theme_name(text: &str) -> Result<String, String> {
    if text.len() > MAX_THEME {
        return Err("too big".into());
    }
    Theme::from_toml(text, "theme")
        .map(|(t, _)| t.name)
        .map_err(|e| e.to_string())
}

/// A backup as text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exported {
    pub text: String,
    /// The active `theme.toml` is broken or huge, so the backup has no theme.
    pub theme_left_out: bool,
    /// The Quick CSS is not text or is huge, so the backup has none of it.
    pub quick_css_left_out: bool,
}

/// The backup of `config`, the theme in `theme_file` and the Quick CSS in `quick_css_file`.
pub fn export(
    config: &Config,
    theme_file: &Path,
    quick_css_file: &Path,
) -> Result<Exported, BackupError> {
    let mut theme_left_out = false;
    let theme = match read_part(theme_file, MAX_THEME as u64)
        .map_err(|e| BackupError::Io(e.to_string()))?
    {
        None => Some(TextPart {
            toml: None,
            text: None,
        }),
        Some(bytes) => match String::from_utf8(bytes)
            .ok()
            .filter(|t| theme_name(t).is_ok())
        {
            Some(text) => Some(TextPart {
                toml: Some(text),
                text: None,
            }),
            None => {
                theme_left_out = true;
                None
            }
        },
    };
    let mut quick_css_left_out = false;
    let quick_css = match read_part(quick_css_file, MAX_THEME as u64)
        .map_err(|e| BackupError::Io(e.to_string()))?
    {
        None => Some(TextPart {
            toml: None,
            text: None,
        }),
        Some(bytes) => match String::from_utf8(bytes)
            .ok()
            .filter(|t| t.len() <= MAX_THEME)
        {
            Some(text) => Some(TextPart {
                toml: None,
                text: Some(text),
            }),
            // Left out, and said so ([`Exported::quick_css_left_out`]): a restore of this
            // backup leaves the target's own Quick CSS as it is.
            None => {
                quick_css_left_out = true;
                None
            }
        },
    };
    // Written only when this install could use it: an unusable one is left out, so a restore
    // leaves the target's own.
    let os = phoecord_i18n::detect_os_language();
    let language = match config.effective_language(os.as_deref()) {
        None => Some(String::new()),
        Some(l) => phoecord_i18n::normalize(l).filter(|l| is_language(l)),
    };
    let mut tables = toml::Table::new();
    for name in TABLES {
        match config.extra.get(name) {
            // No table: an empty one, which clears the setting on restore.
            None => {
                tables.insert(name.into(), toml::Value::Table(toml::Table::new()));
            }
            Some(toml::Value::Table(table)) => {
                let mut table = table.clone();
                // The video is a path of this computer: it neither leaves
                // in a backup nor is set by one (see `Plan::apply`).
                if name == "background_effect" {
                    table.remove("video");
                }
                tables.insert(name.into(), toml::Value::Table(table));
            }
            // Something else under the table's name is not this page's to carry, and not
            // an empty table either: carrying it as empty would clear the other install's
            // real table on restore. Left out, the restore leaves theirs as it is.
            Some(_) => {}
        }
    }
    let file = File {
        format: FORMAT.into(),
        version: VERSION,
        phoecord: Own {
            language,
            no_expiry: Some(config.phoenix.no_expiry),
            no_tray: Some(config.phoenix.no_tray),
            auto_update: Some(auto_update(config)),
            tables,
            fingerprint_lock: None,
            upstream: None,
            full_ready: None,
        },
        theme,
        quick_css,
        plugins: None,
    };
    let body = toml::to_string_pretty(&file).map_err(|e| BackupError::Io(e.to_string()))?;
    Ok(Exported {
        text: format!(
            "# PhoeCord backup: PhoeCord's own settings, the theme and the Quick CSS.\n\
             # It holds no tokens or keys. Restore it on PhoeCord's Backup & Restore page.\n\n{body}"
        ),
        theme_left_out,
        quick_css_left_out,
    })
}

/// [`export`] written to `path` (replacing what is there: the save dialog has asked).
pub fn export_file(
    path: &Path,
    config: &Config,
    theme_file: &Path,
    quick_css_file: &Path,
) -> Result<Exported, BackupError> {
    let exported = export(config, theme_file, quick_css_file)?;
    write_whole(path, exported.text.as_bytes()).map_err(|e| BackupError::Io(e.to_string()))?;
    Ok(exported)
}

/// `bytes` at `path`, never half written.
fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    // The core's atomic write, not a fixed `<path>.tmp`: a link planted
    // there would be written through.
    phoecord_core::atomic::write(path, bytes)
}

/// One thing a restore overwrites.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Language,
    /// PhoeCord's own switches and the Themes page's tables.
    Settings,
    /// The theme (by name) becomes the active one.
    Theme(String),
    /// Back to the client's own colours.
    ThemeNone,
    QuickCss,
}

/// Something in the file this install does not take.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Skipped {
    /// A part of a backup from the plugin era, by its name in the file.
    Legacy(String),
}

/// A checked backup, not yet written.
#[derive(Clone, Debug)]
pub struct Plan {
    pub changes: Vec<Change>,
    pub skipped: Vec<Skipped>,
    /// Part of what is restored applies only after Discord restarts.
    pub needs_restart: bool,
    own: Own,
    /// `None`: leave the theme; `Some(None)`: the client's own colours.
    theme: Option<Option<(String, String)>>,
    /// `None`: leave the Quick CSS; `Some(None)`: no Quick CSS.
    quick_css: Option<Option<String>>,
}

impl Plan {
    /// The restore's edits to `config.toml`.
    fn apply(&self, config: &mut Config) {
        let own = &self.own;
        if let Some(l) = &own.language {
            config.set_language((!l.is_empty()).then(|| l.clone()));
        }
        if let Some(on) = own.no_expiry {
            config.phoenix.no_expiry = on;
        }
        if let Some(on) = own.no_tray {
            config.phoenix.no_tray = on;
        }
        if let Some(on) = own.auto_update {
            // Something else under `update` is left as it is, not replaced by a table:
            // a restore does not delete what it does not understand.
            let update = config
                .extra
                .entry("update")
                .or_insert_with(|| toml::Value::Table(toml::Table::new()));
            if let Some(t) = update.as_table_mut() {
                t.insert("auto".into(), toml::Value::Boolean(on));
            }
        }
        for name in TABLES {
            match own.tables.get(name).and_then(|t| t.as_table()) {
                Some(table) if !table.is_empty() => {
                    let mut table = table.clone();
                    if name == "background_effect" {
                        table.remove("video");
                        if let Some(video) = config
                            .extra
                            .get(name)
                            .and_then(|t| t.as_table())
                            .and_then(|t| t.get("video"))
                        {
                            table.insert("video".into(), video.clone());
                        }
                    }
                    config.extra.insert(name.into(), toml::Value::Table(table));
                }
                // An empty table clears the setting, but only a table: a value of another
                // kind under the name is not the setting, and stays.
                Some(_) if config.extra.get(name).is_some_and(|t| t.is_table()) => {
                    config.extra.remove(name);
                }
                Some(_) => {}
                // Absent, or not a table in the backup: the target's own stands.
                None => {}
            }
        }
    }
}

/// Checks the backup `text`: the whole file is valid, or nothing of it is taken. `config`,
/// `theme_file` and `quick_css_file` are what the changes are counted against.
pub fn plan(
    text: &str,
    config: &Config,
    theme_file: &Path,
    quick_css_file: &Path,
) -> Result<Plan, BackupError> {
    if text.len() as u64 > MAX_BYTES {
        return Err(BackupError::TooBig);
    }
    let not_backup = |e: toml::de::Error| BackupError::NotABackup(e.message().to_string());
    let table: toml::Table = text.parse().map_err(not_backup)?;
    if table.get("format").and_then(|v| v.as_str()) != Some(FORMAT) {
        return Err(BackupError::NotABackup(format!("no format = {FORMAT:?}")));
    }
    // The version before the rest: a newer one may have fields this one does not know.
    match table.get("version").and_then(|v| v.as_integer()) {
        Some(v) if v == i64::from(VERSION) => {}
        Some(v) => return Err(BackupError::Version(v)),
        None => return Err(BackupError::NotABackup("no version".into())),
    }
    let file: File = table.try_into().map_err(not_backup)?;
    let own = file.phoecord;
    if let Some(l) = &own.language
        && !l.is_empty()
        && !is_language(l)
    {
        return Err(BackupError::Language(l.clone()));
    }
    let mut skipped = Vec::new();
    if file.plugins.is_some() {
        skipped.push(Skipped::Legacy("plugins".into()));
    }
    if own.fingerprint_lock.is_some() {
        skipped.push(Skipped::Legacy("fingerprint_lock".into()));
    }
    if own.upstream.is_some() {
        skipped.push(Skipped::Legacy("upstream".into()));
    }
    if own.full_ready.is_some() {
        skipped.push(Skipped::Legacy("full_ready".into()));
    }
    let theme = match file.theme {
        None => None,
        Some(TextPart { toml: None, .. }) => Some(None),
        Some(TextPart {
            toml: Some(text), ..
        }) => {
            let name = theme_name(&text).map_err(BackupError::Theme)?;
            Some(Some((name, text)))
        }
    };
    let quick_css = match file.quick_css {
        None => None,
        Some(TextPart { text: None, .. }) => Some(None),
        Some(TextPart {
            text: Some(text), ..
        }) => {
            if text.len() > MAX_THEME {
                return Err(BackupError::TooBig);
            }
            Some(Some(text))
        }
    };

    let mut out = Plan {
        changes: Vec::new(),
        skipped,
        needs_restart: false,
        own,
        theme,
        quick_css,
    };
    let mut after = config.clone();
    out.apply(&mut after);
    let mut changes = Vec::new();
    if after.language != config.language {
        changes.push(Change::Language);
    }
    let settings_changed = after.phoenix.no_expiry != config.phoenix.no_expiry
        || after.phoenix.no_tray != config.phoenix.no_tray
        || auto_update(&after) != auto_update(config)
        || TABLES.iter().any(|name| {
            after.extra.get(*name).and_then(|t| t.as_table())
                != config.extra.get(*name).and_then(|t| t.as_table())
        });
    if settings_changed {
        changes.push(Change::Settings);
        out.needs_restart = after.phoenix.no_expiry != config.phoenix.no_expiry
            || after.phoenix.no_tray != config.phoenix.no_tray;
    }
    let current =
        read_part(theme_file, MAX_THEME as u64).map_err(|e| BackupError::Io(e.to_string()))?;
    match &out.theme {
        Some(Some((name, text))) if current.as_deref() != Some(text.as_bytes()) => {
            changes.push(Change::Theme(name.clone()));
            // The theme hook is installed only at a start that has a theme (2.3.1).
            out.needs_restart |= current.is_none();
        }
        Some(None) if current.is_some() => changes.push(Change::ThemeNone),
        _ => {}
    }
    let current_css =
        read_part(quick_css_file, MAX_THEME as u64).map_err(|e| BackupError::Io(e.to_string()))?;
    let wanted_css = out
        .quick_css
        .as_ref()
        .map(|part| part.as_ref().map(|text| text.as_bytes()));
    if let Some(wanted) = wanted_css
        && current_css.as_deref() != wanted
    {
        changes.push(Change::QuickCss);
    }
    out.changes = changes;
    Ok(out)
}

/// [`plan`] of the file at `path`.
pub fn plan_file(
    path: &Path,
    config: &Config,
    theme_file: &Path,
    quick_css_file: &Path,
) -> Result<Plan, BackupError> {
    use std::io::Read;
    let io = |e: std::io::Error| BackupError::Io(e.to_string());
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(io)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(io)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(BackupError::TooBig);
    }
    let text = String::from_utf8(bytes).map_err(|e| BackupError::NotABackup(e.to_string()))?;
    plan(&text, config, theme_file, quick_css_file)
}

/// The dialog shown before a restore.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Confirm {
    pub title: String,
    pub warning: String,
    /// What is overwritten; one "nothing changes" line when nothing is.
    pub changes: Vec<String>,
    pub skipped: Vec<String>,
    pub restart_note: Option<String>,
    pub yes: String,
    pub no: String,
}

impl Plan {
    pub fn confirm(&self, ui: Ui<'_>) -> Confirm {
        let say = |key: &str| ui(key, &[]);
        let mut changes: Vec<String> = self
            .changes
            .iter()
            .map(|c| match c {
                Change::Language => say("phoenix-backup-change-language"),
                Change::Settings => say("phoenix-backup-change-settings"),
                Change::Theme(name) => ui("phoenix-backup-change-theme", &[("name", name)]),
                Change::ThemeNone => say("phoenix-backup-change-theme-none"),
                Change::QuickCss => say("phoenix-backup-change-quick-css"),
            })
            .collect();
        if changes.is_empty() {
            changes.push(say("phoenix-backup-nothing"));
        }
        let skipped = self
            .skipped
            .iter()
            .map(|s| match s {
                Skipped::Legacy(what) => ui("phoenix-backup-skip-legacy", &[("what", what)]),
            })
            .collect();
        Confirm {
            title: say("phoenix-backup-confirm-title"),
            warning: say("phoenix-backup-warning"),
            changes,
            skipped,
            restart_note: self
                .needs_restart
                .then(|| say("phoenix-backup-needs-restart")),
            yes: say("phoenix-backup-confirm-yes"),
            no: say("gui-cancel"),
        }
    }
}

/// Writes `plan` straight to `config.toml` at `paths`, then the theme and the Quick CSS.
pub fn file_restore(paths: &Paths, plan: &Plan) -> Result<(), BackupError> {
    persist_file(&paths.config, |c| {
        plan.apply(c);
        Ok(())
    })
    .map_err(BackupError::Config)?;
    restore_theme(plan, paths).map_err(BackupError::ThemeWrite)?;
    restore_quick_css(plan, paths).map_err(BackupError::ThemeWrite)
}

fn restore_quick_css(plan: &Plan, paths: &Paths) -> Result<(), String> {
    let Some(part) = &plan.quick_css else {
        return Ok(());
    };
    let file = crate::theme::quick::path(&paths.config);
    let current = read_part(&file, MAX_THEME as u64).map_err(|e| e.to_string())?;
    let wanted = part.as_ref().map(|text| text.as_bytes());
    if current.as_deref() == wanted {
        return Ok(());
    }
    match part {
        Some(text) => write_whole(&file, text.as_bytes()).map_err(|e| e.to_string()),
        None => std::fs::remove_file(&file).map_err(|e| e.to_string()),
    }
}

fn restore_theme(plan: &Plan, paths: &Paths) -> Result<(), String> {
    let Some(theme) = &plan.theme else {
        return Ok(());
    };
    let active = themes_page::active_file(paths);
    let current = read_part(&active, crate::theme::MAX_THEME_BYTES).map_err(|e| e.to_string())?;
    let wanted = theme.as_ref().map(|(_, text)| text.as_bytes());
    if current.as_deref() == wanted {
        return Ok(());
    }
    let dir = themes_page::folder(paths);
    themes::seed(&dir).map_err(|e| e.to_string())?;
    if let Some(old) = current {
        if old.len() as u64 > crate::theme::MAX_THEME_BYTES {
            return Err(format!(
                "{} is too big to keep; move it away and import again",
                active.display()
            ));
        }
        // Never lose a theme: one edited by hand may exist nowhere else.
        let old = String::from_utf8(old).map_err(|_| {
            format!(
                "{} is not text; move it away and import again",
                active.display()
            )
        })?;
        let name = theme_name(&old).unwrap_or_else(|_| "previous theme".into());
        keep(&dir, &active, &name, &old)?;
    }
    match theme {
        Some((name, text)) => {
            // In the folder too, so the Themes page lists it and marks it.
            keep(&dir, &active, name, text)?;
            write_whole(&active, text.as_bytes()).map_err(|e| e.to_string())
        }
        None => std::fs::remove_file(&active).map_err(|e| e.to_string()),
    }
}

/// Saves `text` as a theme of `dir` unless one of its themes holds exactly that.
fn keep(dir: &Path, active: &Path, name: &str, text: &str) -> Result<(), String> {
    let there = std::fs::read_dir(dir)
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "toml") && p != active)
        .any(|p| {
            std::fs::metadata(&p).is_ok_and(|m| m.len() == text.len() as u64)
                && crate::theme::read_capped(&p, crate::theme::MAX_THEME_BYTES)
                    .is_ok_and(|b| b == text.as_bytes())
        });
    if !there {
        themes::save_new(dir, name, text).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Install {
        _dir: tempfile::TempDir,
        paths: Paths,
    }

    impl Install {
        fn new(config: &str) -> Install {
            let dir = tempfile::tempdir().unwrap();
            let paths = Paths {
                config: dir.path().join("cfg").join("config.toml"),
                data: dir.path().join("data"),
            };
            std::fs::create_dir_all(dir.path().join("cfg")).unwrap();
            if !config.is_empty() {
                std::fs::write(&paths.config, config).unwrap();
            }
            Install { _dir: dir, paths }
        }

        fn config(&self) -> Config {
            if self.paths.config.exists() {
                Config::load(&self.paths.config).unwrap()
            } else {
                Config::default()
            }
        }

        fn theme(&self) -> std::path::PathBuf {
            themes_page::active_file(&self.paths)
        }

        fn quick_css(&self) -> std::path::PathBuf {
            crate::theme::quick::path(&self.paths.config)
        }

        fn export(&self) -> Exported {
            export(&self.config(), &self.theme(), &self.quick_css()).unwrap()
        }

        fn plan(&self, text: &str) -> Result<Plan, BackupError> {
            plan(text, &self.config(), &self.theme(), &self.quick_css())
        }
    }

    const SOURCE: &str = r#"
language = "ru"

[phoenix]
no_expiry = true
also_inject = ["C:\\other.dll"]

[theme_schedule]
mode = "time"

[update]
auto = false
"#;

    #[test]
    fn a_backup_never_carries_or_sets_the_video_path() {
        let source = Install::new(
            "[background_effect]\nkind = \"video\"\nvideo = \"C:\\\\Users\\\\me\\\\a.mp4\"\n",
        );
        let text = source.export().text;
        assert!(!text.contains("a.mp4"), "{text}");
        // Nor does a made-up backup set one, and the one already here stays.
        let target =
            Install::new("[background_effect]\nkind = \"video\"\nvideo = \"D:\\\\mine.mp4\"\n");
        let plan = target
            .plan(
                "format = \"phoecord-backup\"\nversion = 1\n[phoecord.tables.background_effect]\nkind = \"video\"\n\
                 video = \"C:\\\\evil.mp4\"\n",
            )
            .unwrap();
        file_restore(&target.paths, &plan).unwrap();
        let config = target.config();
        let table = config.extra["background_effect"].as_table().unwrap();
        assert_eq!(table["video"].as_str(), Some("D:\\mine.mp4"));
    }

    #[test]
    fn a_backup_holds_the_settings_the_theme_and_the_quick_css() {
        let install = Install::new(SOURCE);
        std::fs::write(install.quick_css(), ".a { color: red; }").unwrap();
        let text = install.export().text;
        assert!(text.contains("language = \"ru\""), "{text}");
        assert!(text.contains("no_expiry = true"), "{text}");
        assert!(text.contains("auto_update = false"), "{text}");
        assert!(text.contains("theme_schedule"), "{text}");
        assert!(text.contains(".a { color: red; }"), "{text}");
        assert!(!text.contains("also_inject"), "{text}");

        let other = Install::new("");
        let plan = other.plan(&text).unwrap();
        assert!(plan.changes.contains(&Change::Language));
        assert!(plan.changes.contains(&Change::Settings));
        assert!(plan.changes.contains(&Change::QuickCss));
        file_restore(&other.paths, &plan).unwrap();
        let config = other.config();
        assert_eq!(config.language.as_deref(), Some("ru"));
        assert!(config.phoenix.no_expiry);
        assert!(!auto_update(&config));
        assert!(config.extra.contains_key("theme_schedule"));
        assert_eq!(
            std::fs::read_to_string(other.quick_css()).unwrap(),
            ".a { color: red; }"
        );
    }

    #[test]
    fn the_fingerprint_lock_is_never_carried_or_restored() {
        // Export: the lock stays on this computer.
        let install = Install::new("[phoenix]\nfingerprint_lock = true\n");
        let text = install.export().text;
        assert!(!text.contains("fingerprint_lock"), "{text}");
        // Restore: a file that names it (either way) leaves this computer's lock alone.
        for (here, named) in [(true, false), (false, true)] {
            let target = Install::new(&format!("[phoenix]\nfingerprint_lock = {here}\n"));
            let text = format!(
                "format = \"phoecord-backup\"\nversion = 1\n\n[phoecord]\n\
                 fingerprint_lock = {named}\n"
            );
            let plan = target.plan(&text).unwrap();
            assert!(
                plan.skipped
                    .contains(&Skipped::Legacy("fingerprint_lock".into())),
                "{plan:?}"
            );
            file_restore(&target.paths, &plan).unwrap();
            assert_eq!(target.config().phoenix.fingerprint_lock, here);
        }
    }

    #[test]
    fn a_plugin_era_backup_is_read_past() {
        let install = Install::new("");
        let text = r#"
format = "phoecord-backup"
version = 1

[phoecord]
language = "ja"
upstream = "socks5://127.0.0.1:1080"
full_ready = false

[plugins.no_track]
enabled = false
"#;
        let plan = install.plan(text).unwrap();
        assert_eq!(plan.skipped.len(), 3);
        file_restore(&install.paths, &plan).unwrap();
        assert_eq!(install.config().language.as_deref(), Some("ja"));
    }

    #[test]
    fn a_quick_css_that_is_not_text_is_left_out_and_said_so() {
        let install = Install::new("");
        std::fs::write(install.quick_css(), [0xff, 0xfe]).unwrap();
        let exported = install.export();
        assert!(exported.quick_css_left_out);
        assert!(!exported.text.contains("quick_css"), "{}", exported.text);
        // A restore of it leaves the target's own Quick CSS standing.
        let other = Install::new("");
        std::fs::write(other.quick_css(), ".a {}").unwrap();
        let plan = other.plan(&exported.text).unwrap();
        assert!(!plan.changes.contains(&Change::QuickCss));
        file_restore(&other.paths, &plan).unwrap();
        assert_eq!(std::fs::read_to_string(other.quick_css()).unwrap(), ".a {}");
    }

    #[test]
    fn a_table_of_the_wrong_kind_never_clears_the_other_installs() {
        // Export: something else under a table's name is left out, not carried as empty.
        let install = Install::new("theme_schedule = \"mine\"\n");
        let text = install.export().text;
        let other = Install::new("[theme_schedule]\nmode = \"time\"\n");
        let plan = other.plan(&text).unwrap();
        file_restore(&other.paths, &plan).unwrap();
        assert!(other.config().extra.contains_key("theme_schedule"));

        // Restore: an empty table clears a table, but not a value of another kind, and a
        // non-table in the backup leaves the target's table standing.
        let target = Install::new("looks = \"mine\"\nupdate = \"mine\"\n");
        let text = r#"
format = "phoecord-backup"
version = 1

[phoecord]
auto_update = false

[phoecord.tables]
looks = {}
theme_schedule = "not a table"
"#;
        let plan = target.plan(text).unwrap();
        file_restore(&target.paths, &plan).unwrap();
        let config = target.config();
        assert_eq!(config.extra["looks"].as_str(), Some("mine"));
        assert_eq!(config.extra["update"].as_str(), Some("mine"));
    }

    #[test]
    fn a_file_that_is_no_backup_is_refused() {
        let install = Install::new("");
        assert!(matches!(
            install.plan("hello = 1"),
            Err(BackupError::NotABackup(_))
        ));
        assert!(matches!(
            install.plan("format = \"phoecord-backup\"\nversion = 2\n"),
            Err(BackupError::Version(2))
        ));
    }
}
