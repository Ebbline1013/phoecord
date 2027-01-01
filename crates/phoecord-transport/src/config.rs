//! `config.toml`: the UI language, `[phoenix]` (how Discord Phoenix is started) and the
//! tables other parts own (themes, the backdrop, ...), kept in [`Config::extra`].
//!
//! A config an older PhoeCord wrote may still hold the plugin system's keys
//! (`[plugins.*]`, `[catalog]`, `plugins_off`), the proxy's (`listen`, `intercept`,
//! `upstream`), the Electron clients list (`clients`) and `[bypass]`. Loading strips them
//! ([`Config::strip_removed`]), so the next save does not write them back; everything else
//! is kept as it is, unknown `[phoenix]` keys included.
//!
//! A hand-edited file is read forgivingly: a known key of the wrong type falls back to its
//! default with a warning instead of failing the whole load, an unknown enum value is kept
//! as written, and a byte-order mark is accepted. Only a file that is not TOML at all fails
//! to load, and saving over such a file (or over values that had to be dropped) first puts
//! a copy beside it (`config.toml.bak`).
//!
//! Saving takes a lock file beside the config and re-reads it first: when another process
//! saved since this copy was loaded, the changes made here are merged onto that newer file
//! instead of overwriting it whole.
//!
//! Folders and files made here are the owner's only on Unix (`0700` / `0600`); ones that
//! already exist keep their permissions. The DLLs in `[phoenix] also_inject` are pinned by
//! SHA-256 in `[phoenix] also_inject_hashes` when they are added (or first seen), and a
//! later save does not re-pin a DLL that is still listed, so a DLL swapped under the same
//! path is caught on load ([`Phoenix::also_inject_hash_mismatches`]) instead of being
//! silently blessed. Accepting an updated DLL is removing its entry, saving, and adding
//! it back (or deleting its hash line by hand).

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::io::Write;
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

/// `[phoenix]` keys of the same removal, stripped from [`Phoenix::extra`].
const REMOVED_PHOENIX_KEYS: &[&str] = &["transport", "full_ready", "safe_mode"];

/// `[phoenix] also_inject_hashes`: a table of `also_inject` path to `sha256:<hex>`, kept
/// in [`Phoenix::extra`] rather than a field so a config written by a newer PhoeCord (or
/// with a newer hash) round-trips through this build untouched where it is not understood.
const ALSO_INJECT_HASHES: &str = "also_inject_hashes";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// UI language (`en`, `ru`); the OS language when unset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// The generation of languages on offer when `language` was picked
    /// ([`Config::set_language`]). A pick stored before Japanese, Spanish and Polish
    /// joined the list was made without them, so it does not hold a system speaking one
    /// of those to the old pick (see [`Config::effective_language`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language_generation: Option<u32>,
    /// The window's font: `sf-pro`, `fluxer-sans` or `onest`; unset is automatic
    /// (SF Pro when the system has it, else the bundled Fluxer Sans).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    /// `[phoenix]`: how `phoecord launch --channel phoenix` runs Desktop Phoenix (2.2.8).
    pub phoenix: Phoenix,
    /// Anything else in the file is kept as it is when the config is saved: the tables the
    /// themes, the backdrop and the settings page own.
    #[serde(flatten)]
    pub extra: toml::Table,
    /// Hash of the file this copy was loaded from, for the merge on save.
    #[serde(skip)]
    base_hash: Option<u64>,
    /// The config as loaded, so a save can tell what this copy changed.
    #[serde(skip)]
    base: Option<Box<Config>>,
    /// Loading dropped a value of the wrong type: the first save backs the file up.
    #[serde(skip)]
    recovered: bool,
}

/// `[phoenix]` in `config.toml`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Phoenix {
    /// Other DLLs `phoecord launch` loads into Phoenix after PhoeCord's loader, in this order (for
    /// example another mod the user runs alongside, such as another mod's `phoenix.dll`).
    /// `phoecord launch --also-inject` replaces the list for one launch. Empty by default.
    /// Absolute paths only: a relative one would name a different file from every folder
    /// PhoeCord is started in, so loading drops it with a warning and saving refuses it.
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
    #[serde(skip_serializing_if = "GateOnly::is_auto")]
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
    #[serde(skip_serializing_if = "PhoenixRelease::is_stable")]
    pub release: PhoenixRelease,
    /// Let builds kept beside the installed one share its data folders (2.4.30). Off by
    /// default: each kept build runs with `LIBDISCORD_DATA_DIR` = `<build>\data\local` and
    /// `LIBDISCORD_ROAMING_DIR` = `<build>\data\roaming` and signs in once there, because a 2.0.x
    /// build moves the installed 0.1.0.2498's account files on its first start (live,
    /// 2026-12-09). Written only when on, so a config the app saves never turns sharing on.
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
    /// Ask the OS to verify the person at the keyboard (Windows Hello, Touch ID or the
    /// account password behind them) before Phoenix is started, and before this is
    /// turned on or off in the settings page. Off by default; written only when on.
    /// It stops someone opening Discord from the shortcut while the owner is away; it
    /// does not encrypt anything, and starting Phoenix directly does not ask.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub fingerprint_lock: bool,
    /// Unknown `[phoenix]` keys, kept as written (a newer PhoeCord's setting, or an enum
    /// value this build does not know, which then reads as the default here).
    #[serde(flatten)]
    pub extra: toml::Table,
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

    fn is_stable(&self) -> bool {
        *self == PhoenixRelease::Stable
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

impl GateOnly {
    fn is_auto(&self) -> bool {
        *self == GateOnly::Auto
    }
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
            fingerprint_lock: false,
            extra: toml::Table::new(),
        }
    }
}

impl Phoenix {
    /// Record an explicit `gate_only` pick. Setting the field directly cannot say
    /// "auto, replacing the unknown value kept in `extra`" (auto is also what an
    /// unknown value reads as), so an explicit pick goes through here and drops
    /// the kept value; the same for [`Phoenix::set_release`].
    pub fn set_gate_only(&mut self, gate_only: GateOnly) {
        self.gate_only = gate_only;
        self.extra.remove("gate_only");
    }

    /// Record an explicit `release` pick (see [`Phoenix::set_gate_only`]).
    pub fn set_release(&mut self, release: PhoenixRelease) {
        self.release = release;
        self.extra.remove("release");
    }

    /// The SHA-256 recorded for each `also_inject` DLL (`[phoenix] also_inject_hashes`),
    /// by the path as written. Entries this build does not understand (another hash, a
    /// malformed value) are not returned, and are left in the file as they are.
    pub fn also_inject_hashes(&self) -> std::collections::BTreeMap<String, String> {
        let mut hashes = std::collections::BTreeMap::new();
        if let Some(toml::Value::Table(table)) = self.extra.get(ALSO_INJECT_HASHES) {
            for (path, value) in table {
                if let Some(hash) = valid_recorded_hash(value) {
                    hashes.insert(path.clone(), hash);
                }
            }
        }
        hashes
    }

    /// The `also_inject` DLLs whose recorded hash no longer matches the file at that path
    /// (changed, replaced, or gone and so unverifiable). A recorded value this build
    /// cannot read as a SHA-256 (a malformed entry, or `also_inject_hashes` not a table
    /// at all) counts too: the DLL was pinned once and cannot be verified against what
    /// is written, so it must not pass as merely unpinned. A DLL with no recorded hash
    /// is not listed: it is pinned on the next save. Loading warns about these; refusing
    /// or asking before injecting one is the launcher's call, made with this list.
    pub fn also_inject_hash_mismatches(&self) -> Vec<PathBuf> {
        let Some(recorded) = self.extra.get(ALSO_INJECT_HASHES) else {
            return Vec::new();
        };
        let Some(table) = recorded.as_table() else {
            return self.also_inject.clone();
        };
        self.also_inject
            .iter()
            .filter(|dll| {
                // Every entry naming this DLL (on Windows, under any spelling of the
                // path) must verify: one good entry beside a bad one is not a pass.
                for (path, value) in table {
                    if !same_dll_path(path, &dll.display().to_string(), cfg!(windows)) {
                        continue;
                    }
                    match valid_recorded_hash(value) {
                        Some(hash) if sha256_file(dll).is_ok_and(|now| now == hash) => {}
                        _ => return true,
                    }
                }
                false
            })
            .cloned()
            .collect()
    }
}

/// A recorded hash this build understands, lower-cased; `None` for anything else.
fn valid_recorded_hash(value: &toml::Value) -> Option<String> {
    let toml::Value::String(hash) = value else {
        return None;
    };
    let hex = hash.strip_prefix("sha256:")?;
    (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())).then(|| hash.to_lowercase())
}

/// Whether two spellings name the same `also_inject` DLL. On Windows the filesystem
/// folds case and treats `/` as `\\`, so a hash recorded under one spelling must
/// still pin the DLL listed under another; elsewhere paths compare as written.
fn same_dll_path(a: &str, b: &str, windows: bool) -> bool {
    if windows {
        a.replace('/', "\\").to_lowercase() == b.replace('/', "\\").to_lowercase()
    } else {
        a == b
    }
}

/// The SHA-256 of a file, as `sha256:<hex>`, read in pieces so a large DLL is not held
/// whole. Written out here rather than taken as a dependency: this crate's config is the
/// only place that needs it, and the algorithm is fixed (FIPS 180-4).
fn sha256_file(path: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hash.update(&buffer[..read]);
    }
    Ok(format!("sha256:{}", hash.finish_hex()))
}

struct Sha256 {
    state: [u32; 8],
    buffer: [u8; 64],
    buffered: usize,
    total: u64,
}

impl Sha256 {
    fn new() -> Sha256 {
        Sha256 {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            buffer: [0; 64],
            buffered: 0,
            total: 0,
        }
    }

    fn update(&mut self, mut bytes: &[u8]) {
        self.total = self.total.wrapping_add(bytes.len() as u64);
        if self.buffered > 0 {
            let take = (64 - self.buffered).min(bytes.len());
            self.buffer[self.buffered..self.buffered + take].copy_from_slice(&bytes[..take]);
            self.buffered += take;
            bytes = &bytes[take..];
            if self.buffered == 64 {
                let block = self.buffer;
                self.compress(&block);
                self.buffered = 0;
            }
        }
        while bytes.len() >= 64 {
            let (block, rest) = bytes.split_at(64);
            self.compress(block.try_into().expect("64 bytes"));
            bytes = rest;
        }
        if !bytes.is_empty() {
            self.buffer[..bytes.len()].copy_from_slice(bytes);
            self.buffered = bytes.len();
        }
    }

    fn finish_hex(mut self) -> String {
        let bits = self.total.wrapping_mul(8);
        self.update(&[0x80]);
        while self.buffered != 56 {
            self.update(&[0]);
        }
        // The length goes in by hand: `update` would count it in `total`.
        self.buffer[56..].copy_from_slice(&bits.to_be_bytes());
        let block = self.buffer;
        self.compress(&block);
        self.state
            .iter()
            .map(|word| format!("{word:08x}"))
            .collect()
    }

    fn compress(&mut self, block: &[u8; 64]) {
        const K: [u32; 64] = [
            0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
            0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
            0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
            0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
            0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
            0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
            0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
            0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
            0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
            0xc67178f2,
        ];
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(block[i * 4..i * 4 + 4].try_into().expect("4 bytes"));
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for i in 0..64 {
            let big_s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let temp1 = h
                .wrapping_add(big_s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let big_s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = big_s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        for (word, add) in self.state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *word = word.wrapping_add(add);
        }
    }
}

pub struct Paths {
    pub config: PathBuf,
    pub data: PathBuf,
}

/// A path made absolute against the current folder, so it keeps naming the same place
/// whatever folder a later start runs from.
fn absolute(path: PathBuf) -> PathBuf {
    std::path::absolute(&path).unwrap_or(path)
}

impl Paths {
    /// `PHOECORD_CONFIG` / `PHOECORD_DATA`, else the portable folders (`portable.txt` beside the
    /// executable, `phoecord_core::portable`), else the OS config and data directories. A variable
    /// that is set always wins, so a portable run can still be pointed elsewhere; an empty
    /// variable is an unset one. Relative paths are made absolute.
    ///
    /// # Panics
    /// When neither a variable, portable mode nor the OS gives a folder: there is no
    /// current-folder fallback, which would scatter configs wherever PhoeCord was started.
    /// [`Paths::try_resolve`] is the same without the panic.
    pub fn resolve() -> Paths {
        Paths::try_resolve().expect("PhoeCord config and data folders")
    }

    /// [`Paths::resolve`], with the failure as an error.
    pub fn try_resolve() -> Result<Paths> {
        Paths::try_resolve_with(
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
        Paths::try_resolve_with(config_var, data_var, portable)
            .expect("PhoeCord config and data folders")
    }

    /// [`Paths::try_resolve`] with its inputs given.
    pub fn try_resolve_with(
        config_var: Option<std::ffi::OsString>,
        data_var: Option<std::ffi::OsString>,
        portable: Option<&phoecord_core::portable::Portable>,
    ) -> Result<Paths> {
        Paths::resolve_from(
            config_var,
            data_var,
            portable,
            dirs::config_dir(),
            dirs::data_dir(),
        )
    }

    fn resolve_from(
        config_var: Option<std::ffi::OsString>,
        data_var: Option<std::ffi::OsString>,
        portable: Option<&phoecord_core::portable::Portable>,
        os_config: Option<PathBuf>,
        os_data: Option<PathBuf>,
    ) -> Result<Paths> {
        let set = |var: Option<std::ffi::OsString>| var.filter(|v| !v.is_empty());
        let config = match set(config_var) {
            Some(var) => PathBuf::from(var),
            None => match portable {
                Some(p) => p.config_file(),
                None => os_config
                    .context("no config folder: the OS gave none and PHOECORD_CONFIG is not set")?
                    .join("phoecord")
                    .join("config.toml"),
            },
        };
        let data = match set(data_var) {
            Some(var) => PathBuf::from(var),
            None => match portable {
                Some(p) => p.phoecord_data(),
                None => os_data
                    .context("no data folder: the OS gave none and PHOECORD_DATA is not set")?
                    .join("phoecord"),
            },
        };
        Ok(Paths {
            config: absolute(config),
            data: absolute(data),
        })
    }
}

fn hash_of(bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

/// One forgiving read of the file's text: the config, and what had to be said about it.
/// Only text that is not TOML at all is an error.
fn parse(text: &str) -> Result<(Config, Vec<String>)> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut table: toml::Table = toml::from_str(text)?;
    let mut warnings = Vec::new();
    let mut recovered = false;
    let mut config = Config::default();
    match table.remove("language") {
        Some(toml::Value::String(language)) => {
            // A hand-edited `" ja "` or `""` names no language; the first is the pick
            // it plainly means, the second is no pick at all (and is dropped, so the
            // save that rewrites it backs the file up first).
            let language = language.trim();
            if language.is_empty() {
                warnings.push("language is empty; the OS language is used".into());
                recovered = true;
            } else {
                config.language = Some(language.to_string());
            }
        }
        Some(_) => {
            warnings.push("language is not a string; the OS language is used".into());
            recovered = true;
        }
        None => {}
    }
    match table.remove("language_generation") {
        Some(toml::Value::Integer(g)) => match u32::try_from(g) {
            Ok(g) => config.language_generation = Some(g),
            Err(_) => {
                warnings.push("language_generation is out of range; ignored".into());
                recovered = true;
            }
        },
        Some(_) => {
            warnings.push("language_generation is not a number; ignored".into());
            recovered = true;
        }
        None => {}
    }
    match table.remove("font") {
        Some(toml::Value::String(font)) => {
            let font = font.trim();
            if font.is_empty() {
                warnings.push("font is empty; the automatic font is used".into());
                recovered = true;
            } else {
                config.font = Some(font.to_string());
            }
        }
        Some(_) => {
            warnings.push("font is not a string; the automatic font is used".into());
            recovered = true;
        }
        None => {}
    }
    match table.remove("phoenix") {
        Some(toml::Value::Table(phoenix)) => {
            config.phoenix = parse_phoenix(phoenix, &mut warnings, &mut recovered);
        }
        Some(_) => {
            warnings.push("[phoenix] is not a table; its defaults are used".into());
            recovered = true;
        }
        None => {}
    }
    config.extra = table;
    config.recovered = recovered;
    config.strip_removed();
    Ok((config, warnings))
}

fn parse_phoenix(
    mut table: toml::Table,
    warnings: &mut Vec<String>,
    recovered: &mut bool,
) -> Phoenix {
    let mut phoenix = Phoenix::default();
    fn wrong(key: &str, want: &str, warnings: &mut Vec<String>, recovered: &mut bool) {
        warnings.push(format!(
            "[phoenix] {key} is not {want}; the default is used"
        ));
        *recovered = true;
    }
    match table.remove("also_inject") {
        Some(toml::Value::Array(items)) => {
            for item in items {
                match item {
                    toml::Value::String(path) if Path::new(&path).is_absolute() => {
                        // The same DLL twice would be injected twice.
                        if phoenix.also_inject.iter().any(|held| {
                            same_dll_path(&held.display().to_string(), &path, cfg!(windows))
                        }) {
                            warnings.push(format!(
                                "[phoenix] also_inject {path:?} is listed twice;                                  the second is dropped"
                            ));
                            *recovered = true;
                        } else {
                            phoenix.also_inject.push(PathBuf::from(path));
                        }
                    }
                    toml::Value::String(path) => {
                        warnings.push(format!(
                            "[phoenix] also_inject {path:?} is not an absolute path; dropped"
                        ));
                        *recovered = true;
                    }
                    _ => wrong("also_inject", "a list of paths", warnings, recovered),
                }
            }
        }
        Some(_) => wrong("also_inject", "a list of paths", warnings, recovered),
        None => {}
    }
    // `access_gate` reads exactly as it always has: a boolean, else the default.
    match table.remove("access_gate") {
        Some(toml::Value::Boolean(value)) => phoenix.access_gate = value,
        Some(_) => wrong("access_gate", "true or false", warnings, recovered),
        None => {}
    }
    for (key, slot) in [
        ("share_data", &mut phoenix.share_data),
        ("no_expiry", &mut phoenix.no_expiry),
        ("no_tray", &mut phoenix.no_tray),
    ] {
        match table.remove(key) {
            Some(toml::Value::Boolean(value)) => *slot = value,
            // A quoted `"true"` is a hand-editing slip, not a different setting.
            Some(toml::Value::String(value)) => match value.trim().to_ascii_lowercase().as_str() {
                "true" => *slot = true,
                "false" => *slot = false,
                _ => wrong(key, "true or false", warnings, recovered),
            },
            Some(_) => wrong(key, "true or false", warnings, recovered),
            None => {}
        }
    }
    match table.remove("fingerprint_lock") {
        Some(toml::Value::Boolean(value)) => phoenix.fingerprint_lock = value,
        Some(toml::Value::String(value)) => {
            match value.trim().to_ascii_lowercase().as_str() {
                "true" => phoenix.fingerprint_lock = true,
                "false" => phoenix.fingerprint_lock = false,
                // Present but unreadable: the lock fails closed, never open. A value
                // somebody wrote here meant the lock to be considered, and reading it
                // as off would silently drop the one setting that guards the start.
                _ => {
                    warnings.push(
                        "[phoenix] fingerprint_lock is not true or false;                          the lock is treated as on"
                            .into(),
                    );
                    *recovered = true;
                    phoenix.fingerprint_lock = true;
                }
            }
        }
        Some(_) => {
            warnings.push(
                "[phoenix] fingerprint_lock is not true or false;                  the lock is treated as on"
                    .into(),
            );
            *recovered = true;
            phoenix.fingerprint_lock = true;
        }
        None => {}
    }
    match table.remove("build") {
        Some(toml::Value::String(build)) if !build.trim().is_empty() => {
            phoenix.build = Some(build.trim().to_string());
        }
        Some(toml::Value::String(_)) => {
            warnings.push("[phoenix] build is empty; the installed build is used".into());
            *recovered = true;
        }
        Some(_) => wrong("build", "a string", warnings, recovered),
        None => {}
    }
    // An unknown enum value is kept as written in `extra`, and reads as the default here:
    // a newer PhoeCord's value survives a round trip through this build.
    match table.remove("gate_only") {
        Some(toml::Value::String(value)) => match value.trim().to_ascii_lowercase().as_str() {
            "auto" => phoenix.gate_only = GateOnly::Auto,
            "on" => phoenix.gate_only = GateOnly::On,
            "off" => phoenix.gate_only = GateOnly::Off,
            _ => {
                warnings.push(format!(
                    "[phoenix] gate_only {value:?} is not known; auto is used and it is kept"
                ));
                table.insert("gate_only".into(), value.into());
            }
        },
        Some(_) => wrong("gate_only", "a string", warnings, recovered),
        None => {}
    }
    match table.remove("release") {
        Some(toml::Value::String(value)) => match value.trim().to_ascii_lowercase().as_str() {
            "stable" => phoenix.release = PhoenixRelease::Stable,
            "canary" => phoenix.release = PhoenixRelease::Canary,
            _ => {
                warnings.push(format!(
                    "[phoenix] release {value:?} is not known; stable is used and it is kept"
                ));
                table.insert("release".into(), value.into());
            }
        },
        Some(_) => wrong("release", "a string", warnings, recovered),
        None => {}
    }
    // A hash record this build cannot read is said at load, not only when the
    // launcher asks: it means a pinned DLL cannot be verified (see
    // `also_inject_hash_mismatches`), and the save that would rewrite it backs the
    // file up first. The record itself is kept exactly as written.
    match table.get(ALSO_INJECT_HASHES) {
        Some(toml::Value::Table(hashes)) => {
            for (path, value) in hashes {
                if valid_recorded_hash(value).is_none() {
                    warnings.push(format!(
                        "[phoenix] also_inject_hashes {path:?} is not a sha256 hash;                          that DLL cannot be verified"
                    ));
                    *recovered = true;
                }
            }
        }
        Some(_) => {
            warnings.push(
                "[phoenix] also_inject_hashes is not a table;                  no also_inject DLL can be verified"
                    .into(),
            );
            *recovered = true;
        }
        None => {}
    }
    phoenix.extra = table;
    phoenix
}

/// The current generation of languages on offer; bump it whenever languages are added,
/// so a pick stored before they existed stops holding those systems (see
/// [`Config::effective_language`]).
pub const LANGUAGE_GENERATION: u32 = 2;
/// The languages generation 2 added.
const GENERATION_2_LANGUAGES: &[&str] = &["ja", "es", "pl"];

impl Config {
    /// Record an explicit language pick (`None`: the system's language), with the
    /// generation it was picked from.
    pub fn set_language(&mut self, language: Option<String>) {
        self.language = language
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty());
        self.language_generation = Some(LANGUAGE_GENERATION);
    }

    /// Record an explicit font pick (`None`: automatic). An empty name is automatic.
    pub fn set_font(&mut self, font: Option<String>) {
        self.font = font.map(|f| f.trim().to_string()).filter(|f| !f.is_empty());
    }

    /// The stored pick as it stands for a system speaking `os` (a supported code, as
    /// `phoecord_i18n::detect_os_language` returns): a pick from before Japanese,
    /// Spanish and Polish were on offer does not hold such a system, so it reads as
    /// unset (the system's language) until the user picks again. Nothing is rewritten.
    pub fn effective_language(&self, os: Option<&str>) -> Option<&str> {
        let stored = self.language.as_deref()?;
        if self
            .language_generation
            .is_some_and(|g| g >= LANGUAGE_GENERATION)
        {
            return Some(stored);
        }
        let Some(os) = os else { return Some(stored) };
        let os = os
            .split(['-', '_', '.', '@'])
            .next()
            .unwrap_or(os)
            .to_ascii_lowercase();
        let os = os.as_str();
        let primary = stored
            .split(['-', '_', '.', '@'])
            .next()
            .unwrap_or(stored)
            .to_ascii_lowercase();
        if GENERATION_2_LANGUAGES.contains(&os) && primary != os {
            None
        } else {
            Some(stored)
        }
    }

    /// Load the config, writing the defaults first if there is none. The defaults are
    /// created exclusively: two first starts at once both end up with the one file, and a
    /// link whose target does not exist yet gets the target created.
    pub fn load_or_init(path: &Path) -> Result<Config> {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            phoecord_core::atomic::create_dir_all_private(dir)
                .with_context(|| format!("creating {}", dir.display()))?;
        }
        let text = render(&Config::default())?;
        match create_exclusive(path, text.as_bytes()) {
            Ok(true) => {
                let mut config = Config::default();
                config.remember(text.as_bytes());
                Ok(config)
            }
            Ok(false) => Config::load(path),
            Err(e) => Err(e).with_context(|| format!("creating {}", path.display())),
        }
    }

    pub fn load(path: &Path) -> Result<Config> {
        let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
        let text = String::from_utf8(bytes.clone())
            .with_context(|| format!("{} is not UTF-8 text", path.display()))?;
        let (mut config, warnings) =
            parse(&text).with_context(|| format!("parsing {}", path.display()))?;
        for warning in warnings {
            eprintln!("phoecord: {}: {warning}", path.display());
        }
        // Warned about, not dropped: dropping here would let the next unrelated save
        // write the DLL out of the config for good. The launcher decides with
        // `also_inject_hash_mismatches` whether to inject it anyway.
        for dll in config.phoenix.also_inject_hash_mismatches() {
            eprintln!(
                "phoecord: {}: [phoenix] also_inject {} does not match its recorded \
                 hash; it may have been updated or replaced",
                path.display(),
                dll.display()
            );
        }
        config.remember(&bytes);
        Ok(config)
    }

    /// What this copy was loaded from, for the merge on save.
    fn remember(&mut self, bytes: &[u8]) {
        self.base_hash = Some(hash_of(bytes));
        let mut snapshot = self.clone();
        snapshot.base_hash = None;
        snapshot.base = None;
        snapshot.recovered = false;
        self.base = Some(Box::new(snapshot));
    }

    /// Drops the keys of the removed plugin system, proxy, Electron support and bypass
    /// ([`REMOVED_KEYS`], and [`REMOVED_PHOENIX_KEYS`] inside `[phoenix]`) that an old file
    /// still holds, so saving never writes them back. Everything else is kept.
    pub fn strip_removed(&mut self) {
        for key in REMOVED_KEYS {
            self.extra.remove(*key);
        }
        for key in REMOVED_PHOENIX_KEYS {
            self.phoenix.extra.remove(*key);
        }
    }

    /// The copy that is written: removed keys stripped, and no key twice (a known key a
    /// caller put into `extra`, or an unknown enum value whose field was since set).
    fn for_save(&self) -> Config {
        let mut out = self.clone();
        out.strip_removed();
        out.extra.remove("language");
        out.extra.remove("language_generation");
        out.extra.remove("font");
        out.extra.remove("phoenix");
        for key in [
            "also_inject",
            "access_gate",
            "build",
            "share_data",
            "no_expiry",
            "no_tray",
            "fingerprint_lock",
        ] {
            out.phoenix.extra.remove(key);
        }
        // A field changed since the load replaces a kept unknown value even when
        // the new value is the default it read as; an untouched one keeps it.
        let gate_changed = self
            .base
            .as_ref()
            .is_some_and(|base| base.phoenix.gate_only != self.phoenix.gate_only);
        if out.phoenix.gate_only != GateOnly::Auto || gate_changed {
            out.phoenix.extra.remove("gate_only");
        }
        let release_changed = self
            .base
            .as_ref()
            .is_some_and(|base| base.phoenix.release != self.phoenix.release);
        if out.phoenix.release != PhoenixRelease::Stable || release_changed {
            out.phoenix.extra.remove("release");
        }
        // The same DLL twice would be injected twice, however it got listed twice.
        let mut seen: Vec<String> = Vec::new();
        out.phoenix.also_inject.retain(|dll| {
            let key = dll.display().to_string();
            if seen
                .iter()
                .any(|held| same_dll_path(held, &key, cfg!(windows)))
            {
                false
            } else {
                seen.push(key);
                true
            }
        });
        out.base_hash = None;
        out.base = None;
        out.recovered = false;
        out
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        for dll in &self.phoenix.also_inject {
            if !dll.is_absolute() {
                bail!(
                    "[phoenix] also_inject {} is not an absolute path",
                    dll.display()
                );
            }
        }
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            phoecord_core::atomic::create_dir_all_private(dir)
                .with_context(|| format!("creating {}", dir.display()))?;
        }
        let _lock = FileLock::acquire(path)?;
        // Under the lock no cooperating writer moves the file; the re-read and hash check
        // are for one that does not take it, whose save is merged with instead of lost.
        for _ in 0..3 {
            let current = match std::fs::read(path) {
                Ok(bytes) => Some(bytes),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => {
                    return Err(e).with_context(|| format!("reading {}", path.display()));
                }
            };
            let mut merged = self.for_save();
            if let Some(bytes) = &current {
                let changed = self.base_hash.is_some_and(|base| base != hash_of(bytes));
                // Bytes that are not UTF-8 were never read whole, even when the
                // lossy text happens to parse: overwriting them keeps a copy.
                if std::str::from_utf8(bytes).is_err() {
                    backup(path, bytes)?;
                }
                let text = String::from_utf8_lossy(bytes);
                match parse(&text) {
                    Ok((fresh, _)) if changed => {
                        if fresh.recovered {
                            backup(path, bytes)?;
                        }
                        if let Some(base) = &self.base {
                            merged = merge(fresh, base, &merged);
                        }
                    }
                    Ok(_) => {
                        if self.recovered && !changed {
                            backup(path, bytes)?;
                        }
                    }
                    Err(_) => backup(path, bytes)?,
                }
            }
            // Before the unchanged check: a config with no hashes yet gains them on its
            // first save even when nothing else changed.
            pin_also_inject_hashes(&mut merged, self.base.as_deref());
            if let Some(bytes) = &current
                && render(&merged)?.as_bytes() == bytes.as_slice()
            {
                return Ok(());
            }
            let text = render(&merged)?;
            phoecord_core::atomic::write(path, text.as_bytes())
                .with_context(|| format!("writing {}", path.display()))?;
            match std::fs::read(path) {
                Ok(back) if back == text.as_bytes() => return Ok(()),
                // Somebody wrote over it without the lock; go round and merge with theirs.
                Ok(_) => continue,
                Err(e) => {
                    return Err(e).with_context(|| format!("reading {}", path.display()));
                }
            }
        }
        bail!("{} kept changing while it was being saved", path.display())
    }
}

/// Records `[phoenix] also_inject_hashes` in the copy being saved. A DLL with a hash
/// already recorded keeps it exactly, even if the file has changed since: re-pinning
/// would bless whatever is at the path now, which is the swap the pin exists to catch.
/// Only a DLL with no entry at all (newly added, or an older config's first save) is
/// pinned as it is now. A DLL that cannot be read gains none, with a warning. Entries
/// for DLLs no longer listed go; entries in a form this build does not understand stay
/// for a DLL still listed, and keep refusing it (see the mismatches list).
fn pin_also_inject_hashes(merged: &mut Config, _base: Option<&Config>) {
    // A record that is not a table is kept exactly as written: replacing it with
    // fresh pins would bless whatever is at the listed paths now, which is the
    // swap the pin exists to catch. The mismatches list already refuses them.
    let mut table = match merged.phoenix.extra.get(ALSO_INJECT_HASHES) {
        Some(toml::Value::Table(table)) => table.clone(),
        Some(_) => return,
        None => toml::Table::new(),
    };
    let listed: Vec<String> = merged
        .phoenix
        .also_inject
        .iter()
        .map(|dll| dll.display().to_string())
        .collect();
    table.retain(|path, _| {
        listed
            .iter()
            .any(|listed| same_dll_path(listed, path, cfg!(windows)))
    });
    for dll in &merged.phoenix.also_inject {
        let key = dll.display().to_string();
        // Any entry already naming this DLL stands, valid or not, whoever put it
        // there: this copy, another process whose save was merged in, or a hand
        // edit. Re-pinning over it would bless a swapped DLL. Accepting a new
        // DLL is removing its entry (or the DLL, saving, and adding it back).
        if table
            .keys()
            .any(|held| same_dll_path(held, &key, cfg!(windows)))
        {
            continue;
        }
        match sha256_file(dll) {
            Ok(hash) => {
                table.insert(key, toml::Value::String(hash));
            }
            Err(e) => {
                eprintln!(
                    "phoecord: [phoenix] also_inject {} could not be hashed ({e}); \
                     no hash is recorded for it",
                    dll.display()
                );
            }
        }
    }
    if table.is_empty() {
        merged.phoenix.extra.remove(ALSO_INJECT_HASHES);
    } else {
        merged
            .phoenix
            .extra
            .insert(ALSO_INJECT_HASHES.into(), toml::Value::Table(table));
    }
}
/// `fresh` (what the file holds now) with the changes `mine` made since `base` applied:
/// a key this copy did not touch keeps the newer file's value.
fn merge(mut fresh: Config, base: &Config, mine: &Config) -> Config {
    if mine.language != base.language {
        fresh.language = mine.language.clone();
    }
    if mine.language_generation != base.language_generation {
        fresh.language_generation = mine.language_generation;
    }
    if mine.font != base.font {
        fresh.font = mine.font.clone();
    }
    let (f, b, m) = (&mut fresh.phoenix, &base.phoenix, &mine.phoenix);
    if m.also_inject != b.also_inject {
        f.also_inject = m.also_inject.clone();
    }
    if m.access_gate != b.access_gate {
        f.access_gate = m.access_gate;
    }
    if m.gate_only != b.gate_only {
        f.gate_only = m.gate_only;
        f.extra.remove("gate_only");
    }
    if m.build != b.build {
        f.build = m.build.clone();
    }
    if m.release != b.release {
        f.release = m.release;
        f.extra.remove("release");
    }
    if m.share_data != b.share_data {
        f.share_data = m.share_data;
    }
    if m.no_expiry != b.no_expiry {
        f.no_expiry = m.no_expiry;
    }
    if m.no_tray != b.no_tray {
        f.no_tray = m.no_tray;
    }
    if m.fingerprint_lock != b.fingerprint_lock {
        f.fingerprint_lock = m.fingerprint_lock;
    }
    merge_table(
        &mut fresh.phoenix.extra,
        &base.phoenix.extra,
        &mine.phoenix.extra,
    );
    merge_table(&mut fresh.extra, &base.extra, &mine.extra);
    fresh.for_save()
}

fn merge_table(fresh: &mut toml::Table, base: &toml::Table, mine: &toml::Table) {
    for (key, value) in mine {
        match (base.get(key), value) {
            (Some(toml::Value::Table(base_table)), toml::Value::Table(mine_table)) => {
                // Both sides edited inside the same table (a theme's name here,
                // its colour there): merge key by key instead of one side's
                // whole table replacing the other's.
                if let Some(toml::Value::Table(fresh_table)) = fresh.get_mut(key) {
                    merge_table(fresh_table, base_table, mine_table);
                } else if base.get(key) != Some(value) {
                    fresh.insert(key.clone(), value.clone());
                }
            }
            _ if base.get(key) != Some(value) => {
                fresh.insert(key.clone(), value.clone());
            }
            _ => {}
        }
    }
    for key in base.keys() {
        if !mine.contains_key(key) {
            fresh.remove(key);
        }
    }
}
fn render(config: &Config) -> Result<String> {
    // Through a `Value`, so a kept table beside kept scalars is ordered as TOML needs
    // instead of failing to serialize.
    let value = toml::Value::try_from(config.for_save())?;
    let body = toml::to_string_pretty(&value)?;
    Ok(format!("# PhoeCord config.\n\n{body}"))
}

/// Creates `path` with `bytes` only if it does not exist; `false` when it already did
/// (another first start won). A dangling link gets its target created the same way.
fn create_exclusive(path: &Path, bytes: &[u8]) -> std::io::Result<bool> {
    match create_new(path, bytes) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            // A link whose target is missing also answers AlreadyExists; create the target.
            let dangling = std::fs::symlink_metadata(path)
                .is_ok_and(|m| m.file_type().is_symlink())
                && std::fs::metadata(path).is_err();
            if !dangling {
                return Ok(false);
            }
            let pointed = std::fs::read_link(path)?;
            let target = if pointed.is_absolute() {
                pointed
            } else {
                path.parent()
                    .map(|dir| dir.join(&pointed))
                    .unwrap_or(pointed)
            };
            if let Some(dir) = target.parent().filter(|d| !d.as_os_str().is_empty()) {
                phoecord_core::atomic::create_dir_all_private(dir)?;
            }
            match create_new(&target, bytes) {
                Ok(()) => Ok(true),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
                Err(e) => Err(e),
            }
        }
        Err(e) => Err(e),
    }
}

/// A new file beside (or as) the config: the first config, its `.bak` copy, its lock.
/// The owner's only on Unix (`0600`), from creation, so the contents are never readable
/// by other users on their way in.
fn create_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    // Written whole beside the target and linked into place, so the name never
    // exists with half its contents: a second first start racing `load_or_init`
    // would otherwise read a truncated config, and a lock's token could be read
    // half-written. A filesystem without hard links (a portable stick's FAT)
    // falls back to creating the file directly, cleaned up on failure.
    static COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = path.with_file_name(format!(".phoecord-new-{}-{n}.tmp", std::process::id()));
    let staged = create_new_direct(&tmp, bytes);
    match staged {
        Ok(()) => match std::fs::hard_link(&tmp, path) {
            Ok(()) => {
                let _ = std::fs::remove_file(&tmp);
                Ok(())
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let _ = std::fs::remove_file(&tmp);
                Err(e)
            }
            Err(_) => {
                let _ = std::fs::remove_file(&tmp);
                create_new_direct(path, bytes)
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            // A stale staging name of a crashed process with a reused pid: the
            // direct create still answers AlreadyExists for the real target.
            create_new_direct(path, bytes)
        }
        Err(e) => Err(e),
    }
}

fn create_new_direct(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    #[allow(unused_mut)] // mutated only on Unix, for the mode
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    let written = (|| -> std::io::Result<()> {
        #[cfg(unix)]
        {
            // The mode above is masked by the umask; say it again before writing.
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        }
        file.write_all(bytes)?;
        file.sync_all()
    })();
    if written.is_err() {
        drop(file);
        // No half-written file left under a name that means "complete".
        let _ = std::fs::remove_file(path);
    }
    written
}
/// A copy of a file that is about to be overwritten although it could not be read whole:
/// `config.toml.bak`, or the next free `.bak.N`. A copy that already holds these bytes is
/// left as the backup.
fn backup(path: &Path, bytes: &[u8]) -> Result<()> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "config.toml".into());
    for n in 0..10 {
        let suffix = if n == 0 {
            ".bak".to_string()
        } else {
            format!(".bak.{n}")
        };
        let candidate = path.with_file_name(format!("{name}{suffix}"));
        match create_new(&candidate, bytes) {
            Ok(()) => {
                eprintln!(
                    "phoecord: {} could not be read whole; a copy is in {}",
                    path.display(),
                    candidate.display()
                );
                return Ok(());
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                // Only a plain file holding these bytes is the backup; a link or
                // a pipe under the backup name is passed over, never read.
                let plain =
                    std::fs::symlink_metadata(&candidate).is_ok_and(|m| m.file_type().is_file());
                if plain && std::fs::read(&candidate).is_ok_and(|held| held == bytes) {
                    return Ok(());
                }
            }
            Err(e) => {
                return Err(e).with_context(|| format!("backing up {}", path.display()));
            }
        }
    }
    bail!("no free backup name beside {}", path.display())
}

/// The save lock: `<config>.lock`, created exclusively, holding who took it. A lock
/// older than half a minute with no heartbeat is a crashed writer's and is taken
/// over; a live holder refreshes the lock's time while it works, so a save that
/// hashes a large DLL is never mistaken for a crashed one and stolen from.
struct FileLock {
    path: PathBuf,
    token: String,
    /// Tells the heartbeat to stop, and wakes it at once: dropping the lock
    /// must not wait out the heartbeat's sleep.
    stop: std::sync::Arc<(std::sync::Mutex<bool>, std::sync::Condvar)>,
    heartbeat: Option<std::thread::JoinHandle<()>>,
}

impl FileLock {
    fn acquire(config: &Path) -> Result<FileLock> {
        let name = config
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "config.toml".into());
        let path = config.with_file_name(format!("{name}.lock"));
        static COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let token = format!(
            "{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0),
            COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            match create_new(&path, token.as_bytes()) {
                Ok(()) => {
                    let stop = std::sync::Arc::new((
                        std::sync::Mutex::new(false),
                        std::sync::Condvar::new(),
                    ));
                    let heartbeat = {
                        let stop = std::sync::Arc::clone(&stop);
                        let path = path.clone();
                        let token = token.clone();
                        std::thread::Builder::new()
                            .name("phoecord-config-lock".into())
                            .spawn(move || {
                                loop {
                                    // Woken at once when the lock is dropped,
                                    // instead of sleeping the five seconds out.
                                    let (stopped, wake) = &*stop;
                                    let guard = stopped
                                        .lock()
                                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                                    // Checked before waiting too: the lock may
                                    // already be dropped before this thread
                                    // first runs, and its wake-up already sent.
                                    if *guard {
                                        break;
                                    }
                                    let (guard, waited) = wake
                                        .wait_timeout(guard, std::time::Duration::from_secs(5))
                                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                                    if *guard {
                                        break;
                                    }
                                    drop(guard);
                                    if !waited.timed_out() {
                                        continue;
                                    }
                                    // Only our own lock is refreshed.
                                    let ours = std::fs::symlink_metadata(&path)
                                        .is_ok_and(|m| m.file_type().is_file())
                                        && std::fs::read_to_string(&path)
                                            .is_ok_and(|held| held == token);
                                    if ours
                                        && let Ok(file) =
                                            std::fs::OpenOptions::new().write(true).open(&path)
                                    {
                                        let _ = file.set_modified(std::time::SystemTime::now());
                                    }
                                }
                            })
                            .ok()
                    };
                    return Ok(FileLock {
                        path,
                        token,
                        stop,
                        heartbeat,
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    let stale = std::fs::metadata(&path)
                        .and_then(|m| m.modified())
                        .is_ok_and(|at| {
                            at.elapsed()
                                .is_ok_and(|age| age > std::time::Duration::from_secs(30))
                        });
                    if stale && take_over_stale(&path, &token) {
                        continue;
                    }
                    if std::time::Instant::now() >= deadline {
                        bail!(
                            "{} is locked by another PhoeCord process ({})",
                            config.display(),
                            path.display()
                        );
                    }
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                Err(e) => {
                    return Err(e).with_context(|| format!("locking {}", config.display()));
                }
            }
        }
    }
}

/// Moves a stale lock aside under a name only this taker uses, so two takers cannot
/// both delete-and-create and end up holding the lock together: one rename wins,
/// the other finds nothing to rename. The moved file is checked to still be the
/// stale one observed; a fresh lock moved by mistake is linked back if the place
/// is still free. `true` when the way is clear to try creating the lock again.
fn take_over_stale(path: &Path, token: &str) -> bool {
    let observed = std::fs::read_to_string(path).ok();
    let aside = path.with_file_name(format!(
        "{}.stale-{token}",
        path.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "config.toml.lock".into())
    ));
    if std::fs::rename(path, &aside).is_err() {
        return false;
    }
    let still_stale = std::fs::metadata(&aside)
        .and_then(|m| m.modified())
        .is_ok_and(|at| {
            at.elapsed()
                .is_ok_and(|age| age > std::time::Duration::from_secs(30))
        })
        && std::fs::read_to_string(&aside).ok() == observed;
    if still_stale {
        let _ = std::fs::remove_file(&aside);
        true
    } else {
        // A live holder's lock was moved: put it back if nobody took the place.
        let _ = std::fs::hard_link(&aside, path);
        let _ = std::fs::remove_file(&aside);
        false
    }
}

impl Drop for FileLock {
    fn drop(&mut self) {
        let (stopped, wake) = &*self.stop;
        *stopped
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = true;
        wake.notify_all();
        if let Some(heartbeat) = self.heartbeat.take() {
            let _ = heartbeat.join();
        }
        // Only our own lock is removed; a taken-over one belongs to its new holder.
        // A link or pipe under the name is never read (a pipe would block).
        let plain = std::fs::symlink_metadata(&self.path).is_ok_and(|m| m.file_type().is_file());
        if plain && std::fs::read_to_string(&self.path).is_ok_and(|held| held == self.token) {
            let _ = std::fs::remove_file(&self.path);
        }
    }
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
        assert_eq!(paths.config, absolute(p.config_file()));
        assert_eq!(paths.data, absolute(p.phoecord_data()));
        assert_eq!(paths.config.parent(), Some(paths.data.as_path()));
        assert!(paths.config.is_absolute() && paths.data.is_absolute());
    }

    #[test]
    fn an_explicit_variable_wins_over_portable() {
        let p = phoecord_core::portable::Portable::at("R");
        let paths = Paths::resolve_with(Some("X/c.toml".into()), None, Some(&p));
        assert_eq!(paths.config, absolute(PathBuf::from("X/c.toml")));
        assert_eq!(paths.data, absolute(p.phoecord_data()));
        let paths = Paths::resolve_with(None, Some("X/d".into()), Some(&p));
        assert_eq!(paths.config, absolute(p.config_file()));
        assert_eq!(paths.data, absolute(PathBuf::from("X/d")));
    }

    #[test]
    fn without_portable_the_os_folders_are_used() {
        let paths = Paths::resolve_with(None, None, None);
        assert!(paths.config.ends_with("phoecord/config.toml"));
        assert!(paths.data.ends_with("phoecord"));
        let paths = Paths::resolve_with(Some("a".into()), Some("b".into()), None);
        assert_eq!(paths.config, absolute(PathBuf::from("a")));
        assert_eq!(paths.data, absolute(PathBuf::from("b")));
    }

    #[test]
    fn an_empty_variable_is_unset_and_no_folder_is_an_error() {
        // Empty variables fall through to the OS folders, not to the current folder.
        // The OS folders are absolute on the host running the test (`/os/...` is
        // drive-relative on Windows and would gain the current drive).
        #[cfg(windows)]
        let (os_config, os_data) = (r"C:\os\config", r"C:\os\data");
        #[cfg(not(windows))]
        let (os_config, os_data) = ("/os/config", "/os/data");
        let paths = Paths::resolve_from(
            Some("".into()),
            Some("".into()),
            None,
            Some(PathBuf::from(os_config)),
            Some(PathBuf::from(os_data)),
        )
        .unwrap();
        assert_eq!(
            paths.config,
            Path::new(os_config).join("phoecord").join("config.toml")
        );
        assert_eq!(paths.data, Path::new(os_data).join("phoecord"));
        // No variable, no portable, no OS folder: an error, never the current folder.
        assert!(Paths::resolve_from(None, None, None, None, None).is_err());
        assert!(Paths::resolve_from(Some("/x/c.toml".into()), None, None, None, None).is_err());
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
        let (c, _) = parse("[phoenix]\nno_tray = true\n").unwrap();
        assert!(c.phoenix.no_tray);
        let (c, _) = parse("[phoenix]\nalso_inject = ['C:\\OtherMod\\phoenix.dll']\n").unwrap();
        if cfg!(windows) {
            assert_eq!(
                c.phoenix.also_inject,
                [PathBuf::from("C:\\OtherMod\\phoenix.dll")]
            );
        }
        let (on, _) = parse("[phoenix]\nshare_data = true\n").unwrap();
        assert!(toml::to_string(&on).unwrap().contains("share_data = true"));
        assert!(!c.phoenix.fingerprint_lock, "no lock unless set");
        assert!(!toml::to_string(&c).unwrap().contains("fingerprint_lock"));
        let (on, _) = parse("[phoenix]\nfingerprint_lock = true\n").unwrap();
        assert!(on.phoenix.fingerprint_lock);
        assert!(
            toml::to_string(&on)
                .unwrap()
                .contains("fingerprint_lock = true")
        );
    }

    #[test]
    fn a_wrong_type_falls_back_and_an_unknown_value_is_kept() {
        let dir = temp("cfg-forgiving");
        let path = dir.join("config.toml");
        std::fs::write(
            &path,
            "\u{feff}language = 7\n\
             [phoenix]\n\
             no_tray = \"yes\"\n\
             gate_only = \"sometimes\"\n\
             release = \"ptb\"\n\
             future_key = 3\n\
             also_inject = ['relative.dll', 9]\n",
        )
        .unwrap();
        let c = Config::load(&path).unwrap();
        assert_eq!(c.language, None);
        assert!(!c.phoenix.no_tray);
        assert_eq!(c.phoenix.gate_only, GateOnly::Auto);
        assert_eq!(c.phoenix.release, PhoenixRelease::Stable);
        assert!(c.phoenix.also_inject.is_empty());
        assert_eq!(c.phoenix.extra["future_key"].as_integer(), Some(3));
        c.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        // Unknown values and keys survive the round trip; dropped ones do not come back,
        // and the file they were dropped from is backed up.
        assert!(text.contains("gate_only = \"sometimes\""), "{text}");
        assert!(text.contains("release = \"ptb\""), "{text}");
        assert!(text.contains("future_key = 3"), "{text}");
        assert!(!text.contains("relative.dll"), "{text}");
        assert!(dir.join("config.toml.bak").is_file());
        // Setting the field replaces the kept unknown value.
        let mut c = Config::load(&path).unwrap();
        c.phoenix.gate_only = GateOnly::Off;
        c.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("gate_only = \"off\""), "{text}");
        assert!(!text.contains("sometimes"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sha256_matches_the_standard_vectors() {
        let hex = |bytes: &[u8]| {
            let mut hash = Sha256::new();
            // In odd-sized pieces, so the buffering is exercised too.
            for piece in bytes.chunks(7) {
                hash.update(piece);
            }
            hash.finish_hex()
        };
        assert_eq!(
            hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        assert_eq!(
            hex(&vec![b'a'; 1_000_000]),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }

    #[test]
    fn also_inject_dlls_are_pinned_and_a_swap_is_caught() {
        let dir = temp("cfg-pin");
        let path = dir.join("config.toml");
        let dll = dir.join("other.dll");
        std::fs::write(&dll, b"the mod").unwrap();
        // An older config, with the DLL listed and no hash yet: the first save pins it.
        std::fs::write(
            &path,
            format!(
                "[phoenix]\nalso_inject = [{:?}]\n",
                dll.display().to_string()
            ),
        )
        .unwrap();
        let c = Config::load(&path).unwrap();
        assert!(c.phoenix.also_inject_hash_mismatches().is_empty());
        c.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("also_inject_hashes"), "{text}");
        assert!(text.contains("sha256:"), "{text}");
        let c = Config::load(&path).unwrap();
        assert_eq!(c.phoenix.also_inject_hashes().len(), 1);
        assert!(c.phoenix.also_inject_hash_mismatches().is_empty());
        // The DLL is swapped under the same path: load catches it, and an unrelated
        // save does not re-pin (bless) the new file.
        std::fs::write(&dll, b"something else entirely").unwrap();
        let mut c = Config::load(&path).unwrap();
        assert_eq!(c.phoenix.also_inject_hash_mismatches(), vec![dll.clone()]);
        c.language = Some("ja".into());
        c.save(&path).unwrap();
        let c = Config::load(&path).unwrap();
        assert_eq!(c.phoenix.also_inject_hash_mismatches(), vec![dll.clone()]);
        // Accepting the new DLL: remove it, save, add it back, save.
        let mut c = Config::load(&path).unwrap();
        c.phoenix.also_inject.clear();
        c.save(&path).unwrap();
        assert!(
            !std::fs::read_to_string(&path)
                .unwrap()
                .contains("also_inject_hashes")
        );
        let mut c = Config::load(&path).unwrap();
        c.phoenix.also_inject = vec![dll.clone()];
        c.save(&path).unwrap();
        let c = Config::load(&path).unwrap();
        assert!(c.phoenix.also_inject_hash_mismatches().is_empty());
        // A listed DLL that is gone is a mismatch, not a silent pass.
        std::fs::remove_file(&dll).unwrap();
        let c = Config::load(&path).unwrap();
        assert_eq!(c.phoenix.also_inject_hash_mismatches(), [dll]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_new_config_and_its_folder_are_the_owners_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp("cfg-private");
        let path = dir.join("made/config.toml");
        Config::load_or_init(&path).unwrap();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dir.join("made")), 0o700);
        assert_eq!(mode(&path), 0o600);
        // Saving over it keeps the mode; a backup copy is private too.
        std::fs::write(&path, "language = [").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        Config::default().save(&path).unwrap();
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(&dir.join("made/config.toml.bak")), 0o600);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn saving_a_relative_also_inject_is_refused() {
        let dir = temp("cfg-also-inject");
        let mut c = Config::default();
        c.phoenix.also_inject = vec![PathBuf::from("relative.dll")];
        assert!(c.save(&dir.join("config.toml")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn broken_file_is_an_error_and_missing_file_gets_defaults() {
        let dir = temp("cfg-broken");
        let path = dir.join("config.toml");
        let c = Config::load_or_init(&path).unwrap();
        assert!(path.exists() && c.language.is_none());
        // A second init loads the file that is there instead of overwriting it.
        std::fs::write(&path, "language = \"ja\"\n").unwrap();
        let c = Config::load_or_init(&path).unwrap();
        assert_eq!(c.language.as_deref(), Some("ja"));
        std::fs::write(&path, "language = [").unwrap();
        assert!(Config::load(&path).is_err());
        // Saving over the broken file keeps a copy of it first.
        Config::default().save(&path).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("config.toml.bak")).unwrap(),
            "language = ["
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn load_or_init_creates_a_dangling_links_target() {
        let dir = temp("cfg-link");
        let path = dir.join("config.toml");
        std::os::unix::fs::symlink("elsewhere/config.toml", &path).unwrap();
        let c = Config::load_or_init(&path).unwrap();
        assert!(c.language.is_none());
        assert!(path.is_symlink());
        assert!(dir.join("elsewhere/config.toml").is_file());
        assert!(Config::load(&path).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_language_picked_before_japanese_existed_does_not_hold_a_japanese_system() {
        let (mut c, _) = parse("language = \"en\"\n").unwrap();
        assert_eq!(c.effective_language(Some("ja")), None);
        assert_eq!(c.effective_language(Some("es")), None);
        assert_eq!(c.effective_language(Some("ru")), Some("en"));
        assert_eq!(c.effective_language(None), Some("en"));
        // Picking again, English included, records the generation and holds.
        c.set_language(Some("en".into()));
        assert_eq!(c.effective_language(Some("ja")), Some("en"));
        let text = render(&c).unwrap();
        assert!(text.contains("language_generation = 2"), "{text}");
        let (back, _) = parse(&text).unwrap();
        assert_eq!(back.effective_language(Some("ja")), Some("en"));
    }

    #[test]
    fn a_save_merges_with_one_made_since_the_load() {
        let dir = temp("cfg-merge");
        let path = dir.join("config.toml");
        std::fs::write(&path, "language = \"en\"\n[theme]\nname = \"a\"\n").unwrap();
        let mut one = Config::load(&path).unwrap();
        let mut two = Config::load(&path).unwrap();
        one.language = Some("ja".into());
        one.save(&path).unwrap();
        two.phoenix.no_tray = true;
        two.extra
            .insert("theme".into(), toml::toml! { name = "b" }.into());
        two.save(&path).unwrap();
        let back = Config::load(&path).unwrap();
        assert_eq!(
            back.language.as_deref(),
            Some("ja"),
            "the first save is kept"
        );
        assert!(back.phoenix.no_tray);
        assert_eq!(back.extra["theme"]["name"].as_str(), Some("b"));
        assert!(!dir.join("config.toml.lock").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dropping_the_lock_does_not_wait_out_the_heartbeat() {
        let dir = temp("cfg-lock-drop");
        let path = dir.join("config.toml");
        let started = std::time::Instant::now();
        drop(FileLock::acquire(&path).unwrap());
        assert!(
            started.elapsed() < std::time::Duration::from_secs(2),
            "the heartbeat wakes at once, not after its five-second sleep"
        );
        assert!(!dir.join("config.toml.lock").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_quoted_or_broken_fingerprint_lock_never_reads_as_off() {
        let (c, _) = parse("[phoenix]\nfingerprint_lock = \"true\"\n").unwrap();
        assert!(c.phoenix.fingerprint_lock);
        let (c, _) = parse("[phoenix]\nfingerprint_lock = \"false\"\n").unwrap();
        assert!(!c.phoenix.fingerprint_lock);
        for bad in ["\"yes\"", "1", "[]"] {
            let (c, warnings) = parse(&format!("[phoenix]\nfingerprint_lock = {bad}\n")).unwrap();
            assert!(c.phoenix.fingerprint_lock, "{bad} must fail closed");
            assert!(!warnings.is_empty());
        }
        // Other switches take the quoted spelling too.
        let (c, _) = parse("[phoenix]\nno_tray = \"true\"\n").unwrap();
        assert!(c.phoenix.no_tray);
    }

    #[test]
    fn hand_edited_scalars_are_trimmed_and_empties_dropped() {
        let (c, _) = parse(
            "language = \" ja \"\nfont = \" onest \"\nlanguage_generation = -1\n\
             [phoenix]\nbuild = \" 2.0 \"\ngate_only = \" ON \"\nrelease = \"Canary\"\n",
        )
        .unwrap();
        assert_eq!(c.language.as_deref(), Some("ja"));
        assert_eq!(c.font.as_deref(), Some("onest"));
        assert_eq!(c.language_generation, None);
        assert_eq!(c.phoenix.build.as_deref(), Some("2.0"));
        assert_eq!(c.phoenix.gate_only, GateOnly::On);
        assert_eq!(c.phoenix.release, PhoenixRelease::Canary);
        let (c, warnings) =
            parse("language = \"\"\nfont = \" \"\n[phoenix]\nbuild = \"\"\n").unwrap();
        assert_eq!(c.language, None);
        assert_eq!(c.font, None);
        assert_eq!(c.phoenix.build, None);
        assert_eq!(warnings.len(), 3);
        let mut c = Config::default();
        c.set_language(Some("  ".into()));
        assert_eq!(c.language, None);
        c.set_font(Some(" sf-pro ".into()));
        assert_eq!(c.font.as_deref(), Some("sf-pro"));
        // The OS code is read the same way as the stored pick.
        let (c, _) = parse("language = \"en\"\n").unwrap();
        assert_eq!(c.effective_language(Some("JA-JP")), None);
    }

    #[test]
    fn an_explicit_default_pick_replaces_a_kept_unknown_value() {
        let dir = temp("cfg-enum-pick");
        let path = dir.join("config.toml");
        std::fs::write(
            &path,
            "[phoenix]\ngate_only = \"sometimes\"\nrelease = \"ptb\"\n",
        )
        .unwrap();
        let mut c = Config::load(&path).unwrap();
        c.phoenix.set_gate_only(GateOnly::Auto);
        c.phoenix.set_release(PhoenixRelease::Stable);
        c.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("sometimes"), "{text}");
        assert!(!text.contains("ptb"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_malformed_hash_record_refuses_and_is_never_repinned() {
        let dir = temp("cfg-bad-hash");
        let path = dir.join("config.toml");
        let dll = dir.join("other.dll");
        std::fs::write(&dll, b"the mod").unwrap();
        for record in [
            format!(
                "also_inject_hashes = {{ {:?} = \"sha256:nope\" }}",
                dll.display().to_string()
            ),
            "also_inject_hashes = \"gone\"".to_string(),
        ] {
            std::fs::write(
                &path,
                format!(
                    "[phoenix]\nalso_inject = [{:?}]\n{record}\n",
                    dll.display().to_string()
                ),
            )
            .unwrap();
            let mut c = Config::load(&path).unwrap();
            assert_eq!(
                c.phoenix.also_inject_hash_mismatches(),
                vec![dll.clone()],
                "{record}"
            );
            c.language = Some("ja".into());
            c.save(&path).unwrap();
            let back = Config::load(&path).unwrap();
            assert_eq!(
                back.phoenix.also_inject_hash_mismatches(),
                vec![dll.clone()],
                "a save must not bless the DLL over a bad record: {record}"
            );
            assert!(dir.join("config.toml.bak").is_file());
            let _ = std::fs::remove_file(dir.join("config.toml.bak"));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_hash_recorded_by_another_save_is_not_repinned_by_a_merge() {
        let dir = temp("cfg-merge-pin");
        let path = dir.join("config.toml");
        let dll = dir.join("other.dll");
        std::fs::write(&dll, b"the mod").unwrap();
        std::fs::write(&path, "language = \"en\"\n").unwrap();
        let mut mine = Config::load(&path).unwrap();
        // Another process adds and pins the DLL; then the DLL is swapped.
        let mut other = Config::load(&path).unwrap();
        other.phoenix.also_inject = vec![dll.clone()];
        other.save(&path).unwrap();
        std::fs::write(&dll, b"swapped").unwrap();
        mine.phoenix.no_tray = true;
        mine.save(&path).unwrap();
        let back = Config::load(&path).unwrap();
        assert!(back.phoenix.no_tray);
        assert_eq!(back.phoenix.also_inject_hash_mismatches(), vec![dll]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn concurrent_edits_inside_one_table_both_survive_the_merge() {
        let dir = temp("cfg-merge-table");
        let path = dir.join("config.toml");
        std::fs::write(&path, "[theme]\nname = \"a\"\ncolour = \"red\"\n").unwrap();
        let mut one = Config::load(&path).unwrap();
        let mut two = Config::load(&path).unwrap();
        one.extra.insert(
            "theme".into(),
            toml::toml! { name = "b"
            colour = "red" }
            .into(),
        );
        one.save(&path).unwrap();
        two.extra.insert(
            "theme".into(),
            toml::toml! { name = "a"
            colour = "blue" }
            .into(),
        );
        two.save(&path).unwrap();
        let back = Config::load(&path).unwrap();
        assert_eq!(back.extra["theme"]["name"].as_str(), Some("b"));
        assert_eq!(back.extra["theme"]["colour"].as_str(), Some("blue"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_non_utf8_config_is_backed_up_before_it_is_overwritten() {
        let dir = temp("cfg-non-utf8");
        let path = dir.join("config.toml");
        // Lossy text parses (the bad byte sits in a comment), but the file was
        // never read whole.
        let mut bytes = b"# caf\xff\nlanguage = \"ja\"\n".to_vec();
        std::fs::write(&path, &bytes).unwrap();
        assert!(Config::load(&path).is_err());
        Config::default().save(&path).unwrap();
        assert_eq!(std::fs::read(dir.join("config.toml.bak")).unwrap(), bytes);
        bytes.clear();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_same_dll_listed_twice_is_kept_once() {
        let dir = temp("cfg-dup-dll");
        let dll = dir.join("other.dll");
        let text = format!(
            "[phoenix]\nalso_inject = [{0:?}, {0:?}]\n",
            dll.display().to_string()
        );
        let (c, warnings) = parse(&text).unwrap();
        assert_eq!(c.phoenix.also_inject, vec![dll]);
        assert!(!warnings.is_empty());
        assert!(same_dll_path("C:/Mods/A.dll", "c:\\mods\\a.dll", true));
        assert!(!same_dll_path("/Mods/A.dll", "/mods/a.dll", false));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
