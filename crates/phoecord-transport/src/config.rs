//! `config.toml`: the UI language, `[phoenix]` (how Discord Phoenix is started) and the
//! tables other parts own (themes, the backdrop, ...), kept in [`Config::extra`].
//!
//! A config an older PhoeCord wrote may still hold the plugin system's keys
//! (`[plugins.*]`, `[catalog]`, `plugins_off`), the proxy's (`listen`, `intercept`,
//! `upstream`), the Electron clients list (`clients`) and `[bypass]`. Loading strips them
//! ([`Config::strip_removed`]), so the next save does not write them back; everything else
//! is kept as it is.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Top-level keys of the removed plugin system, proxy, Electron support and bypass.
/// They land in [`Config::extra`] when an old file is read and are stripped there.
const REMOVED_KEYS: &[&str] = &[
    "listen",
    "intercept",
    "upstream",
    "clients",
    "plugins_off",
    "plugins",
    "catalog",
    "bypass",
];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// UI language (`en`, `ru`); the OS language when unset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// `[phoenix]`: how `phoecord launch --channel phoenix` runs Desktop Phoenix (2.2.8).
    pub phoenix: Phoenix,
    /// Anything else in the file is kept as it is when the config is saved: the tables the
    /// themes, the backdrop and the settings page own.
    #[serde(flatten)]
    pub extra: toml::Table,
}

/// `[phoenix]` in `config.toml`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Phoenix {
    /// Other DLLs `phoecord launch` loads into Phoenix after PhoeCord's loader, in this order (for
    /// example another mod the user runs alongside, such as another mod's `phoenix.dll`).
    /// `phoecord launch --also-inject` replaces the list for one launch. Empty by default.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub also_inject: Vec<PathBuf>,
    /// Make `ClientAccessGate`'s reader always answer "no gate" (task 2.4.26;
    /// `hooks::access_gate`, live-verified against real Phoenix 0.1.0.2498, 2026-12-05). On by
    /// default. The owner lifted Phase 2's "no access-gate
    /// bypass" rule for this task specifically (ledger, 2026-12-05).
    pub access_gate: bool,
    /// Gate-only (2.4.30): start Phoenix with the access gate's bypass (its message alerts
    /// included, #1096) and no other hook. `auto` (the default) does so on a Discord build
    /// PhoeCord has no signature table for, where its other hooks would stay off or miss; `on`
    /// always, `off` never. `phoecord launch --gate-only` and `--full` override it for one launch.
    pub gate_only: GateOnly,
    /// Which Phoenix build `phoecord launch --channel phoenix` starts (2.4.30): `None` (the
    /// default) or `latest` follows `release` (2.4.31; `latest` downloads a newer build before
    /// starting), `installed` is the installed one, a version one of the builds kept beside it
    /// (`…\DiscordPhoenix\phoecord-builds\<version>`). `--build` overrides it for one launch. A
    /// version no longer there starts the installed build.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub build: Option<String>,
    /// The Phoenix release `phoecord launch --channel phoenix` follows when `build` is unset
    /// (2.4.31). `phoecord launch --release` overrides it for one launch.
    pub release: PhoenixRelease,
    /// Let builds kept beside the installed one share its data folders (2.4.30). Off by
    /// default: each kept build runs with `LIBDISCORD_DATA_DIR` = `<build>\data\local` and
    /// `LIBDISCORD_ROAMING_DIR` = `<build>\data\roaming` and signs in once there, because a 2.0.x
    /// build moves the installed 0.1.0.2498's account files on its first start (live,
    /// 2026-12-09). Written only when on, so a config the app saves never turns sharing on, and
    /// the `separate_data = false` that builds before this one wrote is ignored.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub share_data: bool,
    /// Turn off Discord's build expiry: a Phoenix build stops working 14 days after its build
    /// stamp ("Build expired", with a nag 7 days before). On, the loader writes "not expiring"
    /// over the build-expiry state, so a build that Discord has stopped serving still runs. Off by
    /// default; written only when on.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub no_expiry: bool,
    /// Hide Discord's own tray icon: `phoecord launch` starts Phoenix with `--no-tray`, which the
    /// client takes on Windows, Linux and macOS. Counts from the next start. Off by default (the
    /// icon shows); written only when on. Without the icon a closed window goes to the taskbar
    /// (Windows) or to the background (Linux), and opening Discord again brings it back.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub no_tray: bool,
}

/// `[phoenix] release`: the Phoenix releases PhoeCord supports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PhoenixRelease {
    #[default]
    Stable,
    Canary,
}

impl PhoenixRelease {
    pub fn name(self) -> &'static str {
        match self {
            PhoenixRelease::Stable => "stable",
            PhoenixRelease::Canary => "canary",
        }
    }
}

/// `[phoenix] gate_only`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GateOnly {
    #[default]
    Auto,
    On,
    Off,
}

impl Default for Phoenix {
    fn default() -> Self {
        Phoenix {
            also_inject: Vec::new(),
            access_gate: true,
            gate_only: GateOnly::Auto,
            build: None,
            release: PhoenixRelease::Stable,
            share_data: false,
            no_expiry: false,
            no_tray: false,
        }
    }
}

pub struct Paths {
    pub config: PathBuf,
    pub data: PathBuf,
}

impl Paths {
    /// `PHOECORD_CONFIG` / `PHOECORD_DATA`, else the portable folders (`portable.txt` beside the
    /// executable, `phoecord_core::portable`), else the OS config and data directories. A variable
    /// that is set always wins, so a portable run can still be pointed elsewhere.
    pub fn resolve() -> Paths {
        Paths::resolve_with(
            std::env::var_os("PHOECORD_CONFIG"),
            std::env::var_os("PHOECORD_DATA"),
            phoecord_core::portable::current(),
        )
    }

    /// [`Paths::resolve`] with its inputs given: the two variables and the portable root.
    pub fn resolve_with(
        config_var: Option<std::ffi::OsString>,
        data_var: Option<std::ffi::OsString>,
        portable: Option<&phoecord_core::portable::Portable>,
    ) -> Paths {
        let config = config_var.map(PathBuf::from).unwrap_or_else(|| {
            portable.map(|p| p.config_file()).unwrap_or_else(|| {
                dirs::config_dir()
                    .unwrap_or_else(|| PathBuf::from("."))
                    .join("phoecord")
                    .join("config.toml")
            })
        });
        let data = data_var.map(PathBuf::from).unwrap_or_else(|| {
            portable.map(|p| p.phoecord_data()).unwrap_or_else(|| {
                dirs::data_dir()
                    .unwrap_or_else(|| PathBuf::from("."))
                    .join("phoecord")
            })
        });
        Paths { config, data }
    }
}

impl Config {
    /// Load the config, writing the defaults first if there is none.
    pub fn load_or_init(path: &Path) -> Result<Config> {
        if !path.exists() {
            let c = Config::default();
            c.save(path)?;
            return Ok(c);
        }
        Config::load(path)
    }

    pub fn load(path: &Path) -> Result<Config> {
        let text =
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        let mut config: Config =
            toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
        config.strip_removed();
        Ok(config)
    }

    /// Drops the keys of the removed plugin system, proxy, Electron support and bypass
    /// ([`REMOVED_KEYS`]) that an old file still holds, so saving never writes them back.
    /// The `[phoenix]` keys of the same removal (`transport`, `full_ready`, `safe_mode`)
    /// need no stripping: [`Phoenix`] has no such fields, so they are not read and not
    /// written. Everything else, the themes' tables included, is kept.
    pub fn strip_removed(&mut self) {
        for key in REMOVED_KEYS {
            self.extra.remove(*key);
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // Even a config built in memory, never loaded, writes no removed key back.
        let mut stripped = self.clone();
        stripped.strip_removed();
        let body = toml::to_string_pretty(&stripped)?;
        let text = format!("# PhoeCord config.\n\n{body}");
        phoecord_core::atomic::write(path, text.as_bytes())?;
        Ok(())
    }
}

/// `camelCase` as `snake_case` (`ignoreSelf` is `ignore_self`); a name without capitals is itself.
pub fn snake_of(key: &str) -> String {
    let mut out = String::with_capacity(key.len() + 2);
    for c in key.chars() {
        if c.is_ascii_uppercase() {
            if !out.is_empty() && !out.ends_with('_') {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// Whether two setting keys are one setting in two spellings.
pub fn same_setting(a: &str, b: &str) -> bool {
    snake_of(a) == snake_of(b)
}

/// Takes out of a settings table every other spelling of `key`, which a write of `key` replaces.
pub fn remove_aliases(table: &mut toml::Table, key: &str) {
    let others: Vec<String> = table
        .keys()
        .filter(|k| k.as_str() != key && same_setting(k, key))
        .cloned()
        .collect();
    for other in others {
        table.remove(&other);
    }
}

/// Writes setting `key` into a settings table and drops its other spelling there.
pub fn insert_setting(table: &mut toml::Table, key: &str, value: toml::Value) {
    remove_aliases(table, key);
    table.insert(key.to_string(), value);
}

/// A setting value as TOML; `None` for shapes a setting never has (`null`, a float that
/// is not finite, an integer past `i64`, or a map with a non-string key).
pub fn toml_of(v: &phoecord_core::Val) -> Option<toml::Value> {
    use phoecord_core::Val;
    Some(match v {
        Val::Bool(b) => toml::Value::Boolean(*b),
        Val::Int(i) => toml::Value::Integer(*i),
        Val::Big(i) => toml::Value::Integer(i64::try_from(*i).ok()?),
        Val::Float(f) if f.is_finite() => toml::Value::Float(*f),
        Val::Str(s) => toml::Value::String(s.clone()),
        Val::List(items) => toml::Value::Array(items.iter().map(toml_of).collect::<Option<_>>()?),
        Val::Map(entries) => {
            let mut table = toml::Table::new();
            for (k, val) in entries {
                let key = k.as_str()?.to_string();
                table.insert(key, toml_of(val)?);
            }
            toml::Value::Table(table)
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("phoecord-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn portable_paths_come_from_the_root() {
        let p = phoecord_core::portable::Portable::at("R");
        let paths = Paths::resolve_with(None, None, Some(&p));
        assert_eq!(paths.config, p.config_file());
        assert_eq!(paths.data, p.phoecord_data());
        assert_eq!(paths.config.parent(), Some(paths.data.as_path()));
    }

    #[test]
    fn an_explicit_variable_wins_over_portable() {
        let p = phoecord_core::portable::Portable::at("R");
        let paths = Paths::resolve_with(Some("X/c.toml".into()), None, Some(&p));
        assert_eq!(paths.config, Path::new("X/c.toml"));
        assert_eq!(paths.data, p.phoecord_data());
        let paths = Paths::resolve_with(None, Some("X/d".into()), Some(&p));
        assert_eq!(paths.config, p.config_file());
        assert_eq!(paths.data, Path::new("X/d"));
    }

    #[test]
    fn without_portable_the_os_folders_are_used() {
        let paths = Paths::resolve_with(None, None, None);
        assert!(paths.config.ends_with("phoecord/config.toml"));
        assert!(paths.data.ends_with("phoecord"));
        let paths = Paths::resolve_with(Some("a".into()), Some("b".into()), None);
        assert_eq!(paths.config, Path::new("a"));
        assert_eq!(paths.data, Path::new("b"));
    }

    /// A config from before the plugin system, the proxy, Electron support and the bypass
    /// were removed: loading strips their keys, saving does not write them back, and the
    /// language, `[phoenix]` and the themes' tables survive.
    #[test]
    fn an_old_config_loses_the_removed_keys_and_keeps_the_rest() {
        let dir = temp("cfg-migrate");
        let path = dir.join("config.toml");
        std::fs::write(
            &path,
            "listen = \"127.0.0.1:18463\"\n\
             intercept = [\"discord.com\"]\n\
             upstream = \"socks5://127.0.0.1:1080\"\n\
             language = \"ja\"\n\
             clients = ['C:\\Discord']\n\
             plugins_off = [\"no_track\"]\n\
             phoenix_clients = ['C:\\Phoenix']\n\
             future = 7\n\
             [phoenix]\n\
             transport = \"proxy\"\n\
             full_ready = false\n\
             safe_mode = false\n\
             no_tray = true\n\
             [bypass]\n\
             mode = \"light\"\n\
             [catalog]\n\
             auto_update = false\n\
             [plugins.no_track]\n\
             enabled = true\n\
             [theme]\n\
             name = \"mine\"\n",
        )
        .unwrap();
        let c = Config::load(&path).unwrap();
        assert_eq!(c.language.as_deref(), Some("ja"));
        assert!(c.phoenix.no_tray);
        assert_eq!(c.extra["future"].as_integer(), Some(7));
        // The picked Phoenix folders are not the removed Electron `clients` list:
        // `phoenix_clients` is kept, as the installer saves it in `extra`.
        assert_eq!(
            c.extra["phoenix_clients"].as_array().map(|a| a.len()),
            Some(1)
        );
        assert_eq!(c.extra["theme"]["name"].as_str(), Some("mine"));
        for key in REMOVED_KEYS {
            assert!(!c.extra.contains_key(*key), "{key} is still there");
        }
        c.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        for gone in [
            "listen",
            "intercept",
            "upstream",
            "\nclients =",
            "plugins_off",
            "[plugins",
            "[catalog]",
            "[bypass]",
            "transport",
            "full_ready",
            "safe_mode",
        ] {
            assert!(!text.contains(gone), "{gone} written back:\n{text}");
        }
        assert!(text.contains("language = \"ja\""), "{text}");
        assert!(text.contains("no_tray = true"), "{text}");
        assert!(text.contains("[theme]"), "{text}");
        assert!(text.contains("future = 7"), "{text}");
        assert!(text.contains("phoenix_clients"), "{text}");
        let back = Config::load(&path).unwrap();
        assert_eq!(back.language.as_deref(), Some("ja"));
        assert!(back.phoenix.no_tray);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_phoenix_defaults_round_trip() {
        let c = Config::default();
        assert_eq!(c.phoenix.gate_only, GateOnly::Auto);
        assert_eq!(c.phoenix.build, None);
        assert!(c.phoenix.access_gate, "on unless set");
        assert!(!c.phoenix.share_data, "off unless set");
        assert!(!c.phoenix.no_tray, "the icon shows by default");
        let text = toml::to_string_pretty(&c).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back.phoenix, c.phoenix);
        let c: Config = toml::from_str("[phoenix]\nno_tray = true\n").unwrap();
        assert!(c.phoenix.no_tray);
        let c: Config =
            toml::from_str("[phoenix]\nalso_inject = ['C:\\OtherMod\\phoenix.dll']\n").unwrap();
        assert_eq!(
            c.phoenix.also_inject,
            [PathBuf::from("C:\\OtherMod\\phoenix.dll")]
        );
        // What builds before 2.4.30's fix wrote is ignored, and an off switch is never written.
        let old: Config = toml::from_str("[phoenix]\nseparate_data = false\n").unwrap();
        assert!(!old.phoenix.share_data);
        assert!(!toml::to_string(&old).unwrap().contains("share_data"));
        let on: Config = toml::from_str("[phoenix]\nshare_data = true\n").unwrap();
        assert!(toml::to_string(&on).unwrap().contains("share_data = true"));
    }

    #[test]
    fn broken_file_is_an_error_and_missing_file_gets_defaults() {
        let dir = temp("cfg-broken");
        let path = dir.join("config.toml");
        let c = Config::load_or_init(&path).unwrap();
        assert!(path.exists() && c.language.is_none());
        std::fs::write(&path, "language = [").unwrap();
        assert!(Config::load(&path).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn writing_a_setting_drops_its_other_spelling() {
        let mut table: toml::Table = toml::from_str("ignore_self = false\nother = 1\n").unwrap();
        insert_setting(&mut table, "ignoreSelf", true.into());
        assert_eq!(table["ignoreSelf"].as_bool(), Some(true));
        assert!(!table.contains_key("ignore_self"));
        assert_eq!(table["other"].as_integer(), Some(1));
    }

    #[test]
    fn toml_of_converts_rule_maps() {
        use phoecord_core::Val;
        let rule = Val::Map(vec![
            (Val::Str("name".into()), Val::Str("typo".into())),
            (Val::Str("find".into()), Val::Str("teh".into())),
        ]);
        let value = toml_of(&Val::List(vec![rule])).expect("list of rule maps converts");
        assert!(matches!(value, toml::Value::Array(_)));
        assert_eq!(toml_of(&Val::Null), None);
    }
}
