//! Find Discord Phoenix on Windows, macOS and Linux. PhoeCord supports Phoenix only; Discord's
//! Electron clients are not looked for.
//!
//! All path logic lives in [`discover_in`], which takes the folders to look in as [`Roots`], so
//! tests run it over a fake directory tree on any OS. [`discover`] fills `Roots` from the real
//! machine. Nothing here writes anything.
//!
//! The default Phoenix is what ordinary Discord installs when the user turns on early access
//! (User Settings → Phoenix → Switch to Phoenix, 2026-12-11): on Windows
//! `%LOCALAPPDATA%\Discord\phoenix-<version>\Discord.exe`, with its data in
//! `%LOCALAPPDATA%\Discord\phoenix`. The newest such folder with a client in it is the one found
//! ([`early_access_in`]). Every other Phoenix, PhoeCord's own install in
//! `%LOCALAPPDATA%\DiscordPhoenix\app` included, is "installed somewhere else": a folder the
//! user picked, kept in the config's extra keys ([`picked_clients`], [`discover_with`],
//! [`clients_at`]); `crate::early_access` moves an existing PhoeCord install there once. A
//! Phoenix version comes from the executable's own version resource ([`crate::pe_version`]).
//!
//! On Linux Discord's early-access Phoenix lives in the config folders:
//! `~/.config/discord/phoenix-<version>/` (also `discordptb`, `discordcanary`,
//! `discorddevelopment`, and under Flatpak `~/.var/app/com.discordapp.Discord/config/discord`),
//! with a `Discord` shell script and `bin/discord-phoenix`, the ELF the loader is preloaded
//! into: that is the client's `exe`. PhoeCord's own install ([`linux_phoenix_app_dir`]) is a
//! picked folder, as on Windows. On macOS it is
//! `~/Library/Application Support/discord/phoenix-<version>/Discord.app` (Canary:
//! `discordcanary/phoenix-<version>/Discord Canary.app`; P.89, P.92): the client's `root` is the
//! `phoenix-<version>` folder, its `exe` the bundle's executable. Its data is not beside it as
//! on Windows (there is no `discord/phoenix`): Phoenix keeps it in
//! `~/Library/Application Support/libdiscord`, and Discord's handoff in
//! `discord/install-state` (checked on Stable 2.0.101321, 2026-12-13).

use crate::shortcut;
use crate::{Channel, pe_version};
use std::path::{Path, PathBuf};

/// How a client is packaged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Discord's own folders, or a folder the user picked.
    Native,
    /// Under Flatpak Discord's config folder (Linux).
    Flatpak,
}

impl Source {
    fn rank(self) -> u8 {
        match self {
            Source::Native => 0,
            Source::Flatpak => 1,
        }
    }
}

/// One installed Phoenix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Client {
    pub channel: Channel,
    pub source: Source,
    /// The folder the client lives in (a `phoenix-<version>` build, PhoeCord's `app`, ...).
    pub root: PathBuf,
    /// The executable inside `root`.
    pub exe: PathBuf,
    pub version: Option<String>,
}

/// The folders discovery looks in. Every field may be empty.
#[derive(Clone, Debug, Default)]
pub struct Roots {
    /// Windows: `%LOCALAPPDATA%`, holding `Discord` (early access) and `DiscordPhoenix`.
    pub local_app_data: Option<PathBuf>,
    /// Linux: config folders holding `discord`, `discordptb`, `discordcanary` and
    /// `discorddevelopment` with Discord's `phoenix-<version>` builds (`~/.config`).
    pub config_dirs: Vec<PathBuf>,
    /// Linux: the same for Flatpak (`~/.var/app/com.discordapp.Discord/config`).
    pub flatpak_config_dirs: Vec<PathBuf>,
    /// macOS: folders holding Discord's channel folders (`discord`, …) with its
    /// `phoenix-<version>/Discord.app` builds (`~/Library/Application Support`, P.89).
    pub mac_support_dirs: Vec<PathBuf>,
    /// Portable mode: `<root>\phoenix\DiscordPhoenix\app`, PhoeCord Portable's own Phoenix.
    /// Found whatever the config's picked folders say (a copied folder or a deleted `data` has
    /// none).
    pub portable_phoenix_app: Option<PathBuf>,
}

impl Roots {
    /// The real machine's folders.
    pub fn system() -> Roots {
        let home = dirs::home_dir();
        // Portable mode never looks in the PC's own folders, on any OS: the
        // stick's Phoenix only, so a host install is neither found nor
        // touched by a portable run.
        let portable = phoecord_core::portable::current().is_some();
        Roots {
            // Portable mode looks for Phoenix in `<root>\phoenix` only, never in the PC's folders.
            local_app_data: match phoecord_core::portable::current() {
                Some(p) => Some(p.phoenix_local()),
                None => dirs::data_local_dir(),
            },
            config_dirs: if cfg!(target_os = "linux") && !portable {
                dirs::config_dir().into_iter().collect()
            } else {
                Vec::new()
            },
            flatpak_config_dirs: match &home {
                Some(h) if cfg!(target_os = "linux") && !portable => vec![h.join(FLATPAK_CONFIG)],
                _ => Vec::new(),
            },
            mac_support_dirs: match &home {
                Some(h) if cfg!(target_os = "macos") && !portable => {
                    vec![h.join("Library/Application Support")]
                }
                _ => Vec::new(),
            },
            portable_phoenix_app: phoecord_core::portable::current()
                .map(|p| phoenix_app_dir(&p.phoenix_local())),
        }
    }
}

/// Every Phoenix on this machine.
pub fn discover() -> Vec<Client> {
    discover_in(&Roots::system())
}

/// Every Phoenix found under `roots`, in a stable order.
pub fn discover_in(roots: &Roots) -> Vec<Client> {
    let mut found = Vec::new();
    phoenix(roots, &mut found);
    found.extend(roots.portable_phoenix_app.as_deref().and_then(phoenix_at));
    linux_phoenix(roots, &mut found);
    macos_phoenix(roots, &mut found);
    found.sort_by_key(order);
    found.dedup_by(|a, b| a.channel == b.channel && a.root == b.root);
    found
}

/// The order clients are listed in: native before Flatpak, then the early-access Phoenix before
/// any other Phoenix (it is the default one, the first `launch --channel phoenix` picks), then
/// by folder.
fn order(c: &Client) -> (u8, bool, usize, PathBuf) {
    // Among early-access builds the Stable one is the default, then PTB, then Canary:
    // by folder alone Canary would come before PTB, and a build in a folder that merely
    // sorts first would become the default.
    let channel = c
        .root
        .parent()
        .and_then(Path::file_name)
        .and_then(|n| {
            let name = n.to_string_lossy();
            // Both spellings of a channel folder rank the same: `DiscordPTB`
            // on Windows, `discordptb` on Linux and macOS, Development last.
            [
                "discord",
                "discordptb",
                "discordcanary",
                "discorddevelopment",
            ]
            .iter()
            .position(|d| d.eq_ignore_ascii_case(&name))
        })
        .unwrap_or(WINDOWS_CHANNEL_DIRS.len());
    (
        c.source.rank(),
        !is_early_access(c),
        channel,
        c.root.clone(),
    )
}

/// Whether `client` is the Phoenix ordinary Discord installs with early access
/// (`…\Discord\phoenix-<version>`).
#[must_use]
pub fn is_early_access(client: &Client) -> bool {
    client.channel == Channel::Phoenix
        && client
            .root
            .file_name()
            .is_some_and(|n| phoecord_loader::version::is_early_access_dir(&n.to_string_lossy()))
}

/// The config key (in [`phoecord_transport::config::Config::extra`]) holding the Phoenix folders
/// the user picked: a list of paths, for a Phoenix installed somewhere discovery does not look
/// (PhoeCord's own install included). The old top-level `clients` list named Electron clients
/// too and is stripped on load; this one is Phoenix folders only.
pub const PICKED_KEY: &str = "phoenix_clients";

/// The picked Phoenix folders in `config` ([`PICKED_KEY`]).
#[must_use]
pub fn picked_clients(config: &phoecord_transport::config::Config) -> Vec<PathBuf> {
    config
        .extra
        .get(PICKED_KEY)
        .and_then(toml::Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(toml::Value::as_str)
                .map(PathBuf::from)
                .collect()
        })
        .unwrap_or_default()
}

/// Adds `dir` to the picked Phoenix folders in `config`. `true` when it changed (the caller
/// saves the config).
pub fn add_picked_client(config: &mut phoecord_transport::config::Config, dir: &Path) -> bool {
    let mut picked = picked_clients(config);
    if picked.iter().any(|p| p == dir) {
        return false;
    }
    picked.push(dir.to_path_buf());
    config.extra.insert(
        PICKED_KEY.to_string(),
        toml::Value::Array(
            picked
                .iter()
                .map(|p| toml::Value::String(p.display().to_string()))
                .collect(),
        ),
    );
    true
}

/// Every Phoenix: the default folders plus `extra`, folders the user picked for one installed
/// somewhere else ([`picked_clients`]).
pub fn discover_with(extra: &[PathBuf]) -> Vec<Client> {
    merge(discover(), extra)
}

/// `found` plus the clients in `extra`, one per real folder: a junction or symlink to a folder
/// that is already listed does not add a second tile.
pub(crate) fn merge(found: Vec<Client>, extra: &[PathBuf]) -> Vec<Client> {
    let mut out: Vec<Client> = Vec::new();
    let picked = extra.iter().flat_map(|dir| clients_at(dir));
    for c in found.into_iter().chain(picked) {
        if !is_listed(&out, &c) {
            out.push(c);
        }
    }
    out.sort_by_key(order);
    out
}

/// Whether `listed` already holds `client`: the same channel in the same real folder, after
/// links and junctions are followed.
pub fn is_listed(listed: &[Client], client: &Client) -> bool {
    let real = real_path(&client.root);
    listed
        .iter()
        .any(|c| c.channel == client.channel && real_path(&c.root) == real)
}

/// The folder with every link and junction followed, or the path as written when it cannot be
/// resolved (it was removed, or access is denied).
fn real_path(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

/// The Phoenix in a folder the user picked, empty when it holds none. Accepted on every OS, so a
/// folder copied from another machine is still recognised: `DiscordPhoenix`, its `app` folder,
/// a `phoenix-<version>` build, Discord's channel data folder (`Discord`, `discord`, ...), a
/// folder holding any of those, or a macOS Phoenix bundle (or a folder holding one; the
/// client's root is the folder that holds the bundle).
pub fn clients_at(dir: &Path) -> Vec<Client> {
    let name = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    // PhoeCord's Phoenix folder: `DiscordPhoenix/app`, or `DiscordPhoenix` itself.
    let parent_name = dir.parent().and_then(Path::file_name);
    let parent_is_phoenix = parent_name.is_some_and(|p| {
        p.eq_ignore_ascii_case(PHOENIX_DIR) || p.eq_ignore_ascii_case(LINUX_PHOENIX_DIR)
    });
    if name.eq_ignore_ascii_case(PHOENIX_APP) && parent_is_phoenix {
        return phoenix_at(dir).into_iter().collect();
    }
    if name.eq_ignore_ascii_case(PHOENIX_DIR) || name.eq_ignore_ascii_case(LINUX_PHOENIX_DIR) {
        return phoenix_at(&dir.join(PHOENIX_APP)).into_iter().collect();
    }
    // A channel's data folder (`Discord`, `~/Library/Application Support/discord`): its newest
    // Phoenix. Case does not matter: the folder may be `discordphoenix`-style
    // lower case on a case-insensitive file system.
    if WINDOWS_CHANNEL_DIRS
        .iter()
        .chain(LINUX_CONFIG_DIRS.iter())
        .any(|d| d.eq_ignore_ascii_case(&name))
    {
        return early_access_in(dir).into_iter().collect();
    }
    // One early-access build: `Discord/phoenix-x.y.z`.
    if phoecord_loader::version::is_early_access_dir(&name) {
        return phoenix_at(dir).into_iter().collect();
    }
    // macOS: a Phoenix app bundle itself, or a folder holding one (a copy of a
    // `phoenix-x.y.z`); the client's root is the folder that holds the bundle.
    if let Some(exe) = crate::discord_build::mac_phoenix_exe(dir) {
        return dir
            .parent()
            .map(|parent| mac_phoenix_client(parent, exe))
            .into_iter()
            .collect();
    }
    if let Some(exe) = crate::discord_build::mac_bundle_client(dir) {
        return vec![mac_phoenix_client(dir, exe)];
    }
    // The folder holds Discord's folders or PhoeCord's `DiscordPhoenix` (a whole
    // `%LOCALAPPDATA%` picked, or a copy of it), or a Linux config folder.
    let mut found = discover_in(&Roots {
        local_app_data: Some(dir.to_path_buf()),
        config_dirs: vec![dir.to_path_buf()],
        ..Roots::default()
    });
    found.extend(phoenix_at(&phoenix_app_dir(dir)));
    found.extend(phoenix_at(&linux_phoenix_app_dir(dir)));
    // A Linux config folder of one channel (`~/.config/discord`) with Phoenix builds in it.
    found.extend(early_access_in(dir));
    // One folder may be reached twice (`Discord` and `discord` are one folder on Windows).
    let mut unique: Vec<Client> = Vec::new();
    for c in found {
        if !is_listed(&unique, &c) {
            unique.push(c);
        }
    }
    unique
}

/// `1.2.10` > `1.2.9`; anything that is not a number sorts lowest.
pub(crate) fn version_key(v: &str) -> Vec<u64> {
    v.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

/// PhoeCord's Phoenix folder in `%LOCALAPPDATA%` and the folder of the build inside it (no
/// version in its name: PhoeCord updates it in place).
pub(crate) const PHOENIX_DIR: &str = "DiscordPhoenix";
const PHOENIX_APP: &str = "app";

/// The Phoenix build in `app` (`…\DiscordPhoenix\app`), if its executable is there:
/// `Discord.exe`, or the name `discord-packaging.json` gives it (later packages ship
/// `DiscordDevelopment.exe`; `discord_build::client` picks). The version is read from the
/// executable on every call (on macOS from its bundle's `Info.plist`), so a build that was
/// updated in place shows its new number.
fn phoenix_at(app: &Path) -> Option<Client> {
    let exe = crate::discord_build::client(app)?;
    Some(Client {
        channel: Channel::Phoenix,
        source: Source::Native,
        root: app.to_path_buf(),
        version: pe_version::file_version(&exe)
            .or_else(|| crate::discord_build::mac_bundle_version(&exe))
            .or_else(|| linux_version(app)),
        exe,
    })
}

/// The macOS Phoenix whose bundle in `root` has the executable `exe`.
fn mac_phoenix_client(root: &Path, exe: PathBuf) -> Client {
    Client {
        channel: Channel::Phoenix,
        source: Source::Native,
        root: root.to_path_buf(),
        version: crate::discord_build::mac_bundle_version(&exe).or_else(|| linux_version(root)),
        exe,
    }
}

/// Where Flatpak Discord keeps its config, under the home folder.
const FLATPAK_CONFIG: &str = ".var/app/com.discordapp.Discord/config";
/// The folders under a Linux config folder that Discord's channels use.
pub(crate) const LINUX_CONFIG_DIRS: [&str; 4] = [
    "discord",
    "discordptb",
    "discordcanary",
    "discorddevelopment",
];

/// The Discord channel folders that may hold an early-access Phoenix on Windows
/// (`%LOCALAPPDATA%\Discord`, `DiscordPTB`, `DiscordCanary`), in the order they are
/// preferred. The one set every part uses: discovery looks in them, Discord's own
/// shortcuts are routed for them, and their sign-in entries are the ones taken away.
/// `DiscordDevelopment` is not one of them: it has no early-access Phoenix PhoeCord
/// starts, so its shortcut and its sign-in entry are left alone.
pub const WINDOWS_CHANNEL_DIRS: [&str; 3] = ["Discord", "DiscordPTB", "DiscordCanary"];

/// The config folders of those channels (`%APPDATA%\discord`, ...), same order.
pub const WINDOWS_CHANNEL_CONFIG_DIRS: [&str; 3] = ["discord", "discordptb", "discordcanary"];

/// Discord's early-access Phoenix on Linux: the newest `phoenix-<version>` with a
/// `bin/discord-phoenix` in each channel's config folder.
fn linux_phoenix(roots: &Roots, out: &mut Vec<Client>) {
    for (bases, source) in [
        (&roots.config_dirs, Source::Native),
        (&roots.flatpak_config_dirs, Source::Flatpak),
    ] {
        for base in bases {
            for dir in LINUX_CONFIG_DIRS {
                out.extend(early_access_in(&base.join(dir)).map(|c| Client { source, ..c }));
            }
        }
    }
}

/// Discord's early-access Phoenix on macOS (P.89): the newest `phoenix-<version>` with a Phoenix
/// app bundle in each channel's folder under `~/Library/Application Support`. macOS may refuse
/// to list those folders to a program the user has not allowed to read other apps' data; then
/// nothing is found there, and a picked folder can name a copy instead.
fn macos_phoenix(roots: &Roots, out: &mut Vec<Client>) {
    for base in &roots.mac_support_dirs {
        for dir in LINUX_CONFIG_DIRS {
            out.extend(early_access_in(&base.join(dir)));
        }
    }
}

/// macOS: whether the system refuses to list a channel folder of Discord's data (`~/Library/
/// Application Support/discord`, where its early-access Phoenix lives) to this program. macOS
/// guards other apps' data, so without the user's permission Phoenix is simply not found; the
/// installer window then says how to allow it (Full Disk Access) instead of showing no Phoenix.
#[must_use]
pub fn mac_phoenix_blocked() -> bool {
    mac_phoenix_blocked_in(&Roots::system())
}

fn mac_phoenix_blocked_in(roots: &Roots) -> bool {
    roots.mac_support_dirs.iter().any(|base| {
        LINUX_CONFIG_DIRS.iter().any(|dir| {
            matches!(
                std::fs::read_dir(base.join(dir)),
                Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied
            )
        })
    })
}

/// Where PhoeCord installs Phoenix itself on Linux, for a user whose Discord has no early access
/// (`~/.local/share/phoecord-phoenix/app`, with `bin/discord-phoenix` in it). Like the Windows
/// one it is a picked folder, not looked in by [`discover`].
#[must_use]
pub fn linux_phoenix_app_dir(data_local: &Path) -> PathBuf {
    data_local.join(LINUX_PHOENIX_DIR).join(PHOENIX_APP)
}

/// The folder [`linux_phoenix_app_dir`] puts the build in.
pub(crate) const LINUX_PHOENIX_DIR: &str = "phoecord-phoenix";

/// Where PhoeCord installs its own Phoenix on this OS: [`phoenix_app_dir`] on Windows,
/// [`linux_phoenix_app_dir`] elsewhere, both under `local_data` (`%LOCALAPPDATA%`,
/// `~/.local/share`).
#[must_use]
pub fn own_phoenix_dir(local_data: &Path) -> PathBuf {
    if cfg!(windows) {
        phoenix_app_dir(local_data)
    } else {
        linux_phoenix_app_dir(local_data)
    }
}

/// The icon of the Phoenix build `client`, when its package ships one: the first of a few known
/// places under its folder. `None`: a `.desktop` entry names the `discord` icon of the theme.
#[must_use]
pub fn linux_icon(client: &Client) -> Option<PathBuf> {
    const ICONS: [&str; 6] = [
        "share/icons/hicolor/512x512/apps/discord.png",
        "share/icons/hicolor/256x256/apps/discord.png",
        "share/pixmaps/discord.png",
        "share/discord.png",
        "resources/app.png",
        "discord.png",
    ];
    ICONS
        .iter()
        .map(|i| client.root.join(i))
        .find(|p| p.is_file() && !shortcut::is_symlink(p))
}

/// The version of a Linux Phoenix build, which has no PE resource: the version in its folder's
/// name (`phoenix-2.0.101321`), else `discord-packaging.json`'s `version`.
fn linux_version(app: &Path) -> Option<String> {
    let name = app.file_name()?.to_string_lossy().into_owned();
    if phoecord_loader::version::is_early_access_dir(&name) {
        return Some(name["phoenix-".len()..].to_string());
    }
    let json: serde_json::Value = serde_json::from_slice(&shortcut::read_capped(
        &app.join("discord-packaging.json"),
        1024 * 1024,
    )?)
    .ok()?;
    let v = json.get("version")?;
    let text = match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Array(a) => a
            .iter()
            .map(|n| n.as_u64().map(|n| n.to_string()))
            .collect::<Option<Vec<_>>>()?
            .join("."),
        _ => return None,
    };
    phoecord_loader::supported::parts(&text).map(|_| text)
}

fn phoenix(roots: &Roots, out: &mut Vec<Client>) {
    if let Some(local) = &roots.local_app_data {
        for dir in WINDOWS_CHANNEL_DIRS {
            out.extend(early_access_in(&local.join(dir)));
        }
    }
}

/// Ordinary Discord's folder under `%LOCALAPPDATA%`.
const STABLE_DIR: &str = "Discord";
/// Discord's Phoenix data folder beside the `phoenix-<version>` builds.
const EARLY_ACCESS_DATA: &str = "phoenix";

/// The newest `phoenix-<version>` folder in `discord_dir` (`%LOCALAPPDATA%\Discord`) with a
/// client in it: the Phoenix Discord's early access installed. Discord's updater adds a new
/// folder for each update, so the newest one is asked for on every call.
#[must_use]
pub fn early_access_in(discord_dir: &Path) -> Option<Client> {
    std::fs::read_dir(discord_dir)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if !phoecord_loader::version::is_early_access_dir(&name)
                || e.file_type().is_ok_and(|t| t.is_symlink())
            {
                return None;
            }
            let mut client = phoenix_at(&e.path())?;
            if client.version.is_none() {
                client.version = Some(name["phoenix-".len()..].to_string());
            }
            // The folder's own version decides which build is newest: the
            // executable's file version can lag or lead the folder Discord
            // put it in, and picking by it could start an older build.
            let folder_version = name["phoenix-".len()..].to_string();
            Some((version_key(&folder_version), client))
        })
        .max_by_key(|(key, _)| key.clone())
        .map(|(_, client)| client)
}

/// Where Discord's early access installs Phoenix: `%LOCALAPPDATA%\Discord`.
#[must_use]
pub fn early_access_dir(local_app_data: &Path) -> PathBuf {
    local_app_data.join(STABLE_DIR)
}

/// The data folder of the early-access Phoenix in `discord_dir` (`…\Discord\phoenix`).
#[must_use]
pub fn early_access_data(discord_dir: &Path) -> PathBuf {
    discord_dir.join(EARLY_ACCESS_DATA)
}

/// What `launcher_settings.toml` in `discord_dir` says Discord's own launcher starts:
/// `distribution = "phoenix"` or `"app"`. `None` when there is no such file or line.
/// Parsed as TOML, so a commented-out or quoted-elsewhere line does not count.
#[must_use]
pub fn distribution(discord_dir: &Path) -> Option<String> {
    let text = String::from_utf8(shortcut::read_capped(
        &discord_dir.join("launcher_settings.toml"),
        64 * 1024,
    )?)
    .ok()?;
    let table: toml::Table = toml::from_str(&text).ok()?;
    table
        .get("distribution")
        .and_then(toml::Value::as_str)
        .map(str::to_string)
}

/// The early-access Phoenix a Discord install stands for when it was switched to Phoenix
/// in its settings (`distribution = "phoenix"`): the newest build in that channel's
/// folder. `client` may be that Phoenix itself (what discovery found) or the channel
/// folder. `None` when Discord was not switched, or no Phoenix is there: a plain launch
/// then starts what it would have anyway, never Electron behind the user's back.
#[must_use]
pub fn switched_to_phoenix(client: &Client) -> Option<Client> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if is_early_access(client) {
        dirs.extend(client.root.parent().map(Path::to_path_buf));
    }
    dirs.push(client.root.clone());
    for dir in dirs {
        if distribution(&dir).as_deref() == Some("phoenix") {
            return early_access_in(&dir);
        }
    }
    None
}

/// Where PhoeCord installs Phoenix itself for a user who has no early access
/// (`%LOCALAPPDATA%\DiscordPhoenix\app`). Not looked in by [`discover`]: it is one of the
/// picked folders (`crate::early_access::adopt_phoecord_install`).
#[must_use]
pub fn phoenix_app_dir(local_app_data: &Path) -> PathBuf {
    local_app_data.join(PHOENIX_DIR).join(PHOENIX_APP)
}

/// Whether `client` is a Phoenix PhoeCord installed (`…\DiscordPhoenix\app`, on Linux
/// `…/phoecord-phoenix/app`).
#[must_use]
pub fn is_phoecord_install(client: &Client) -> bool {
    client.channel == Channel::Phoenix
        && client.root.file_name() == Some(PHOENIX_APP.as_ref())
        && client
            .root
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|n| n == PHOENIX_DIR || n == LINUX_PHOENIX_DIR)
}

/// A cheap fingerprint of a client's executable as first seen: its canonical path, size,
/// modification time and version. Discovery itself writes nothing; the caller keeps the
/// first fingerprint it saw for a path and warns when a later one differs, so an exe
/// swapped in place (not a Discord update into a new `phoenix-<version>` folder, which
/// is a new path and a first sighting) is noticed instead of silently trusted. It is a
/// change detector, not a proof: size and time can be forged by whoever can write the
/// file, and hashing hundreds of megabytes on every launch is not paid here.
#[must_use]
pub fn exe_fingerprint(client: &Client) -> Option<String> {
    let real = std::fs::canonicalize(&client.exe).ok()?;
    let meta = std::fs::metadata(&real).ok()?;
    if !meta.is_file() {
        return None;
    }
    let modified = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_nanos();
    Some(format!(
        "{}|{}|{}|{}",
        real.display(),
        meta.len(),
        modified,
        client.version.as_deref().unwrap_or("")
    ))
}

/// What a fingerprint means against the one first recorded for the same exe path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExeTrust {
    /// Never recorded: record this one.
    First(String),
    /// The recorded one, unchanged.
    Same,
    /// Recorded before and different now: warn, then record the new one.
    Changed { was: String, now: String },
}

/// [`ExeTrust`] of `client` against `recorded` (the fingerprint kept for its exe path).
#[must_use]
pub fn exe_trust(recorded: Option<&str>, client: &Client) -> Option<ExeTrust> {
    let now = exe_fingerprint(client)?;
    Some(match recorded {
        None => ExeTrust::First(now),
        Some(was) if was == now => ExeTrust::Same,
        Some(was) => ExeTrust::Changed {
            was: was.to_string(),
            now,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write(p: &Path, text: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    fn touch(p: &Path) {
        write(p, "");
    }

    fn roots(local: &Path) -> Roots {
        Roots {
            local_app_data: Some(local.to_path_buf()),
            ..Roots::default()
        }
    }

    fn early(discord: &Path, version: &str, exe_version: Option<(u16, u16, u16, u16)>) -> PathBuf {
        let exe = discord
            .join(format!("phoenix-{version}"))
            .join("Discord.exe");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::write(&exe, crate::pe_version::fake_pe(exe_version)).unwrap();
        exe
    }

    fn phoenix_exe(local: &Path, version: Option<(u16, u16, u16, u16)>) -> PathBuf {
        let exe = phoenix_app_dir(local).join("Discord.exe");
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::write(&exe, crate::pe_version::fake_pe(version)).unwrap();
        exe
    }

    fn picked(local: &Path) -> Vec<Client> {
        merge(discover_in(&roots(local)), &[phoenix_app_dir(local)])
    }

    #[test]
    fn an_exe_is_recorded_once_and_a_swap_in_place_is_a_change() {
        let t = tempfile::tempdir().unwrap();
        let exe = phoenix_exe(t.path(), Some((0, 1, 0, 2208)));
        let client = Client {
            channel: Channel::Phoenix,
            source: Source::Native,
            root: exe.parent().unwrap().to_path_buf(),
            exe: exe.clone(),
            version: Some("2.0.1".into()),
        };
        let ExeTrust::First(recorded) = exe_trust(None, &client).unwrap() else {
            panic!("first sighting");
        };
        assert_eq!(exe_trust(Some(&recorded), &client), Some(ExeTrust::Same));
        fs::write(&exe, b"a different, longer executable").unwrap();
        assert!(matches!(
            exe_trust(Some(&recorded), &client),
            Some(ExeTrust::Changed { .. })
        ));
    }

    #[test]
    fn portable_finds_its_own_phoenix_with_an_empty_config() {
        let t = tempfile::tempdir().unwrap();
        let local = t.path().join("phoenix");
        let exe = phoenix_exe(&local, Some((0, 1, 0, 2208)));
        let roots = Roots {
            local_app_data: Some(local.clone()),
            portable_phoenix_app: Some(phoenix_app_dir(&local)),
            ..Roots::default()
        };
        // Nothing is picked: only discovery itself can find it.
        let got = merge(discover_in(&roots), &[]);
        let p = got.iter().find(|c| c.channel == Channel::Phoenix).unwrap();
        assert_eq!(p.exe, exe);
        assert_eq!(p.root, phoenix_app_dir(&local));
        // Outside portable mode it is still not looked for.
        assert!(
            discover_in(&Roots {
                portable_phoenix_app: None,
                ..roots
            })
            .is_empty()
        );
    }

    #[test]
    fn macos_finds_the_newest_early_access_phoenix_bundle() {
        let t = tempfile::tempdir().unwrap();
        let support = t.path();
        let plist = |id: &str| {
            format!(
                "<dict><key>CFBundleExecutable</key><string>Discord</string>\n\
                 <key>CFBundleIdentifier</key><string>{id}</string></dict>"
            )
        };
        for ver in ["2.0.100825", "2.0.101321"] {
            let app = support.join(format!("discord/phoenix-{ver}/Discord.app/Contents"));
            touch(&app.join("MacOS/Discord"));
            write(&app.join("Info.plist"), &plist("com.hnc.Discord"));
        }
        // Electron Discord's own bundle carries the same id, and is not Phoenix.
        let electron = support.join("discordptb/phoenix-9.9.9/Discord.app/Contents");
        touch(&electron.join("MacOS/Discord"));
        touch(&electron.join("Frameworks/Electron Framework.framework/x"));
        write(&electron.join("Info.plist"), &plist("com.hnc.DiscordPTB"));
        let got = discover_in(&Roots {
            mac_support_dirs: vec![support.to_path_buf()],
            ..Roots::default()
        });
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(got[0].channel, Channel::Phoenix);
        assert_eq!(got[0].version.as_deref(), Some("2.0.101321"));
        assert!(got[0].root.ends_with("discord/phoenix-2.0.101321"));
        assert!(
            got[0]
                .exe
                .ends_with("phoenix-2.0.101321/Discord.app/Contents/MacOS/Discord")
        );
        assert!(is_early_access(&got[0]));
    }

    #[test]
    fn a_channel_data_folder_is_a_client_folder_on_macos() {
        let t = tempfile::tempdir().unwrap();
        let app = t
            .path()
            .join("discord/phoenix-2.0.101321/Discord.app/Contents");
        touch(&app.join("MacOS/Discord"));
        write(
            &app.join("Info.plist"),
            "<dict><key>CFBundleExecutable</key><string>Discord</string>\n\
             <key>CFBundleIdentifier</key><string>com.hnc.Discord</string></dict>",
        );
        let got = clients_at(&t.path().join("discord"));
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(got[0].channel, Channel::Phoenix);
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_macos_refuses_to_list_is_reported_as_blocked() {
        use std::os::unix::fs::PermissionsExt;
        let t = tempfile::tempdir().unwrap();
        let roots = Roots {
            mac_support_dirs: vec![t.path().to_path_buf()],
            ..Roots::default()
        };
        assert!(!mac_phoenix_blocked_in(&roots), "no folder is not blocked");
        let dir = t.path().join("discord");
        std::fs::create_dir(&dir).unwrap();
        assert!(!mac_phoenix_blocked_in(&roots));
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o000)).unwrap();
        // A superuser lists it anyway; then there is nothing to assert.
        let listed = std::fs::read_dir(&dir).is_ok();
        assert_eq!(mac_phoenix_blocked_in(&roots), !listed);
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// A macOS Phoenix bundle `<dir>/<name>.app` as Discord's package ships it: the executable
    /// is named like the bundle, the id is `com.hnc.<Discord|DiscordCanary>`.
    fn mac_phoenix(dir: &Path, name: &str, version: &str) -> PathBuf {
        let contents = dir.join(format!("{name}.app/Contents"));
        let id = format!("com.hnc.{}", name.replace(' ', ""));
        touch(&contents.join("MacOS").join(name));
        touch(&contents.join("Frameworks/Chromium Embedded Framework.framework/x"));
        write(
            &contents.join("Info.plist"),
            &format!(
                "<dict><key>CFBundleExecutable</key>\n<string>{name}</string>\n\
                 <key>CFBundleIdentifier</key>\n<string>{id}</string>\n\
                 <key>CFBundleShortVersionString</key>\n<string>{version}</string>\n\
                 <key>CFBundleVersion</key>\n<string>{version}</string></dict>"
            ),
        );
        contents.join("MacOS").join(name)
    }

    #[test]
    fn macos_finds_early_access_canary_in_its_own_folder() {
        let t = tempfile::tempdir().unwrap();
        let support = t.path();
        // As Discord Canary installs it: `discordcanary/phoenix-<v>/Discord Canary.app`.
        let exe = mac_phoenix(
            &support.join("discordcanary/phoenix-2.0.101586"),
            "Discord Canary",
            "2.0.101586",
        );
        let got = discover_in(&Roots {
            mac_support_dirs: vec![support.to_path_buf()],
            ..Roots::default()
        });
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(got[0].channel, Channel::Phoenix);
        assert_eq!(got[0].exe, exe);
        assert_eq!(got[0].version.as_deref(), Some("2.0.101586"));
        assert!(is_early_access(&got[0]));
    }

    #[test]
    fn macos_a_picked_phoenix_copy_is_phoenix() {
        let t = tempfile::tempdir().unwrap();
        // A copy of Phoenix made in Finder, in a folder without the version in its name.
        let copy = t.path().join("phoenix-re");
        let exe = mac_phoenix(&copy, "Discord", "2.0.101321");
        for dir in [copy.clone(), copy.join("Discord.app")] {
            let got = clients_at(&dir);
            assert_eq!(got.len(), 1, "{dir:?}: {got:?}");
            assert_eq!(got[0].channel, Channel::Phoenix);
            assert_eq!(got[0].root, copy);
            assert_eq!(got[0].exe, exe);
            assert_eq!(got[0].version.as_deref(), Some("2.0.101321"));
        }
        // Discord's own channel folder, picked: its newest build.
        let discord = t.path().join("discord");
        mac_phoenix(&discord.join("phoenix-2.0.101321"), "Discord", "2.0.101321");
        let got = clients_at(&discord);
        assert_eq!(got.len(), 1, "{got:?}");
        assert!(got[0].root.ends_with("discord/phoenix-2.0.101321"));
    }

    #[test]
    fn macos_clients_at_takes_a_standalone_phoenix_bundle_or_its_folder() {
        let t = tempfile::tempdir().unwrap();
        // A Phoenix copy the user keeps outside Discord's own folders (P.89): a folder that holds
        // `Discord.app`, not a `phoenix-<version>` or `DiscordPhoenix` folder.
        let folder = t.path().join("phoenix-re");
        let contents = folder.join("Discord.app/Contents");
        touch(&contents.join("MacOS/Discord"));
        write(
            &contents.join("Info.plist"),
            "<dict><key>CFBundleExecutable</key><string>Discord</string>\n\
             <key>CFBundleIdentifier</key><string>com.hnc.Discord</string></dict>",
        );

        // The folder that holds the bundle.
        let by_folder = clients_at(&folder);
        assert_eq!(by_folder.len(), 1, "{by_folder:?}");
        assert_eq!(by_folder[0].channel, Channel::Phoenix);
        assert!(
            by_folder[0]
                .exe
                .ends_with("Discord.app/Contents/MacOS/Discord")
        );
        assert!(
            !is_early_access(&by_folder[0]),
            "a kept copy, not early access"
        );

        // The `.app` bundle itself.
        let by_bundle = clients_at(&folder.join("Discord.app"));
        assert_eq!(by_bundle.len(), 1, "{by_bundle:?}");
        assert_eq!(by_bundle[0].channel, Channel::Phoenix);
        assert_eq!(by_bundle[0].exe, by_folder[0].exe);
    }

    #[test]
    fn a_picked_folder_finds_its_client() {
        let t = tempfile::tempdir().unwrap();
        // An early-access folder in a custom place: the newest build wins.
        let win = t.path().join("Games/Discord");
        touch(&win.join("phoenix-2.0.1355/Discord.exe"));
        touch(&win.join("phoenix-2.0.1360/Discord.exe"));
        // An Electron build beside them is not a client any more.
        touch(&win.join("app-1.0.1360/Discord.exe"));
        let c = clients_at(&win);
        assert_eq!(c.len(), 1, "{c:?}");
        assert_eq!(c[0].channel, Channel::Phoenix);
        assert_eq!(c[0].version.as_deref(), Some("2.0.1360"));
        // Its parent folder, and one exact build.
        assert_eq!(clients_at(&t.path().join("Games")).len(), 1);
        let one = clients_at(&win.join("phoenix-2.0.1355"));
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].version.as_deref(), Some("2.0.1355"));
        // Anything else holds no client.
        let empty = t.path().join("Documents");
        fs::create_dir_all(&empty).unwrap();
        assert!(clients_at(&empty).is_empty());
        assert!(clients_at(&t.path().join("missing")).is_empty());
    }
    #[test]
    fn a_switched_discord_stands_for_its_phoenix_and_an_unswitched_one_does_not() {
        let t = tempfile::tempdir().unwrap();
        let discord = t.path().join("DiscordCanary");
        touch(&discord.join("phoenix-2.0.1360/DiscordCanary.exe"));
        let client = clients_at(&discord).remove(0);
        assert_eq!(switched_to_phoenix(&client), None, "no launcher settings");
        write(
            &discord.join("launcher_settings.toml"),
            "# distribution = \"phoenix\"\ndistribution = \"app\"\n",
        );
        assert_eq!(switched_to_phoenix(&client), None, "switched back");
        write(
            &discord.join("launcher_settings.toml"),
            "distribution = \"phoenix\"\n",
        );
        let got = switched_to_phoenix(&client).unwrap();
        assert_eq!(got.root, discord.join("phoenix-2.0.1360"));
    }

    #[test]
    fn a_linked_folder_is_listed_once() {
        let t = tempfile::tempdir().unwrap();
        // Join part by part: `mklink` below rejects a path with `/` in it.
        let real = t.path().join("D").join("Discord");
        touch(&real.join("phoenix-2.0.1360/Discord.exe"));
        let local = t.path().join("Local");
        fs::create_dir_all(&local).unwrap();
        let link = local.join("Discord");
        #[cfg(unix)]
        std::os::unix::fs::symlink(&real, &link).unwrap();
        #[cfg(windows)]
        std::os::windows::fs::symlink_dir(&real, &link)
            .or_else(|_| {
                // A symlink needs Developer Mode; a junction does not.
                std::process::Command::new("cmd")
                    .args(["/C", "mklink", "/J"])
                    .arg(&link)
                    .arg(&real)
                    .status()
                    .and_then(|s| {
                        if s.success() {
                            Ok(())
                        } else {
                            Err(std::io::Error::other(format!("mklink /J failed: {s}")))
                        }
                    })
            })
            .unwrap();
        let found = discover_in(&Roots {
            local_app_data: Some(local.clone()),
            ..Roots::default()
        });
        assert_eq!(found.len(), 1);
        // The real folder is also picked, written two ways: still one tile.
        let got = merge(found, &[real.clone(), link.clone()]);
        assert_eq!(got.len(), 1, "{got:?}");
        assert!(is_listed(&got, &clients_at(&real)[0]));
        // A different folder is a second client.
        let other = t.path().join("E/Discord");
        touch(&other.join("phoenix-2.0.1361/Discord.exe"));
        assert!(!is_listed(&got, &clients_at(&other)[0]));
        assert_eq!(merge(got, &[other]).len(), 2);
    }
    #[test]
    fn the_default_phoenix_is_the_newest_early_access_build_of_ordinary_discord() {
        let t = tempfile::tempdir().unwrap();
        let discord = t.path().join("Discord");
        touch(&discord.join("app-1.0.9273/Discord.exe"));
        early(&discord, "2.0.1321", Some((2, 0, 1321, 0)));
        let newest = early(&discord, "2.0.1400", Some((2, 0, 1400, 0)));
        // Discord's data folder, a half-made build and a stray folder are not builds.
        touch(&discord.join("phoenix/device_prefs.json"));
        fs::create_dir_all(discord.join("phoenix-2.0.101500")).unwrap();
        touch(&discord.join("phoenix-old/Discord.exe"));
        // PhoeCord's own install is no longer looked for by default.
        phoenix_exe(t.path(), Some((0, 1, 0, 2208)));
        let got = discover_in(&roots(t.path()));
        assert_eq!(got.len(), 1, "{got:?}");
        let p = got.iter().find(|c| c.channel == Channel::Phoenix).unwrap();
        assert_eq!(p.exe, newest);
        assert_eq!(p.root, newest.parent().unwrap());
        assert_eq!(p.version.as_deref(), Some("2.0.1400.0"));
        assert!(is_early_access(p) && !is_phoecord_install(p));
        assert_eq!(early_access_data(&discord), discord.join("phoenix"));
        // Without a version resource the folder's name says it.
        let t = tempfile::tempdir().unwrap();
        early(&t.path().join("Discord"), "2.0.7", None);
        let got = discover_in(&roots(t.path()));
        assert_eq!(got[0].version.as_deref(), Some("2.0.7"));
    }

    #[test]
    fn the_early_access_phoenix_comes_before_phoecords_install() {
        let t = tempfile::tempdir().unwrap();
        early(&t.path().join("Discord"), "2.0.101321", None);
        phoenix_exe(t.path(), Some((2, 0, 1081, 0)));
        let got = merge(discover_in(&roots(t.path())), &[phoenix_app_dir(t.path())]);
        assert_eq!(got.len(), 2);
        assert!(is_early_access(&got[0]), "{got:?}");
        assert!(is_phoecord_install(&got[1]));
        // A picked early-access folder, or ordinary Discord's folder, finds it too.
        let one = clients_at(&t.path().join("Discord/phoenix-2.0.101321"));
        assert_eq!(one.len(), 1);
        assert!(is_early_access(&one[0]));
        assert!(
            clients_at(&t.path().join("Discord"))
                .iter()
                .any(is_early_access)
        );
    }

    #[test]
    fn phoecords_install_is_found_with_the_version_of_its_executable() {
        let t = tempfile::tempdir().unwrap();
        let exe = phoenix_exe(t.path(), Some((0, 1, 0, 2208)));
        let got = picked(t.path());
        assert_eq!(got.len(), 1);
        let p = &got[0];
        assert_eq!(p.version.as_deref(), Some("0.1.0.2208"));
        assert_eq!(p.source, Source::Native);
        assert_eq!(p.exe, exe);
        assert_eq!(p.root, exe.parent().unwrap());
        assert!(is_phoecord_install(p) && !is_early_access(p));
    }

    #[test]
    fn phoenix_updated_in_place_shows_its_new_version() {
        let t = tempfile::tempdir().unwrap();
        phoenix_exe(t.path(), Some((0, 1, 0, 2208)));
        assert_eq!(picked(t.path())[0].version.as_deref(), Some("0.1.0.2208"));
        // The same folder, the executable overwritten by the next build.
        phoenix_exe(t.path(), Some((0, 1, 0, 2300)));
        let got = picked(t.path());
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].version.as_deref(), Some("0.1.0.2300"));
    }

    #[test]
    fn phoenix_without_a_readable_version_is_still_found() {
        let t = tempfile::tempdir().unwrap();
        // A PE with no version resource, then something that is not a PE at all.
        phoenix_exe(t.path(), None);
        assert_eq!(picked(t.path())[0].version, None);
        touch(&t.path().join("DiscordPhoenix/app/Discord.exe"));
        let got = picked(t.path());
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].channel, Channel::Phoenix);
        assert_eq!(got[0].version, None);
    }

    #[test]
    fn phoenix_renamed_by_its_package_is_found() {
        let t = tempfile::tempdir().unwrap();
        let app = t.path().join("DiscordPhoenix/app");
        fs::create_dir_all(&app).unwrap();
        let exe = app.join("DiscordDevelopment.exe");
        fs::write(&exe, crate::pe_version::fake_pe(Some((0, 1, 0, 2600)))).unwrap();
        fs::write(
            app.join("discord-packaging.json"),
            r#"{"runtime_executable": "DiscordDevelopment.exe"}"#,
        )
        .unwrap();
        let got = picked(t.path());
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].channel, Channel::Phoenix);
        assert_eq!(got[0].exe, exe);
        assert_eq!(got[0].version.as_deref(), Some("0.1.0.2600"));
        // Without the packaging file the renamed executable is still known by name.
        fs::remove_file(app.join("discord-packaging.json")).unwrap();
        assert_eq!(picked(t.path())[0].exe, exe);
    }

    #[test]
    fn a_phoenix_folder_without_its_executable_is_not_a_client() {
        let t = tempfile::tempdir().unwrap();
        // Data and logs of an uninstalled or half-installed Phoenix, and the wrong layout.
        touch(&t.path().join("DiscordPhoenix/logs/libdiscord.log"));
        touch(&t.path().join("DiscordPhoenix/app/DiscordPhoenixSetup.exe"));
        touch(&t.path().join("DiscordPhoenix/Discord.exe"));
        fs::create_dir_all(t.path().join("DiscordPhoenix/app/Discord.exe")).unwrap();
        assert!(discover_in(&roots(t.path())).is_empty());
        // PhoeCord's own install is not looked for outside `%LOCALAPPDATA%`.
        let p = t.path().to_path_buf();
        phoenix_exe(&p.join("elsewhere"), Some((0, 1, 0, 1)));
        let got = discover_in(&Roots {
            config_dirs: vec![p.join("elsewhere")],
            flatpak_config_dirs: vec![p.join("elsewhere")],
            mac_support_dirs: vec![p.join("elsewhere")],
            ..Roots::default()
        });
        assert!(got.is_empty());
    }

    #[test]
    fn a_picked_phoenix_folder_finds_its_client() {
        let t = tempfile::tempdir().unwrap();
        let exe = phoenix_exe(&t.path().join("Games"), Some((0, 1, 0, 2208)));
        let app = exe.parent().unwrap();
        let phoenix = app.parent().unwrap();
        for dir in [app, phoenix, phoenix.parent().unwrap()] {
            let c = clients_at(dir);
            assert_eq!(c.len(), 1, "{}", dir.display());
            assert_eq!(c[0].channel, Channel::Phoenix);
            assert_eq!(c[0].exe, exe);
            assert_eq!(c[0].version.as_deref(), Some("0.1.0.2208"));
        }
        // An `app` folder that is not Phoenix's holds nothing.
        touch(&t.path().join("Other/app/Discord.exe"));
        assert!(clients_at(&t.path().join("Other/app")).is_empty());
    }

    #[test]
    fn empty_machine_finds_nothing() {
        assert!(discover_in(&Roots::default()).is_empty());
        let t = tempfile::tempdir().unwrap();
        let p = t.path().to_path_buf();
        let got = discover_in(&Roots {
            local_app_data: Some(p.clone()),
            config_dirs: vec![p.clone()],
            flatpak_config_dirs: vec![p.clone()],
            mac_support_dirs: vec![p],
            portable_phoenix_app: None,
        });
        assert!(got.is_empty());
    }
}

#[cfg(test)]
mod linux_phoenix_tests {
    use super::*;

    fn build(config: &Path, channel_dir: &str, version: &str) -> PathBuf {
        let root = config.join(channel_dir).join(format!("phoenix-{version}"));
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::write(root.join("bin/discord-phoenix"), b"\x7fELF").unwrap();
        std::fs::write(
            root.join("discord-packaging.json"),
            br#"{"platform":"linux"}"#,
        )
        .unwrap();
        root
    }

    fn found(config: &Path) -> Vec<Client> {
        discover_in(&Roots {
            config_dirs: vec![config.to_path_buf()],
            ..Roots::default()
        })
    }

    #[test]
    fn the_newest_phoenix_under_the_config_folder_is_found_with_its_binary() {
        let t = tempfile::tempdir().unwrap();
        build(t.path(), "discord", "2.0.101200");
        let newest = build(t.path(), "discord", "2.0.101321");
        let got = found(t.path());
        assert_eq!(got.len(), 1, "{got:?}");
        let c = &got[0];
        assert_eq!(c.channel, Channel::Phoenix);
        assert_eq!(c.source, Source::Native);
        assert_eq!(c.root, newest);
        assert_eq!(c.exe, newest.join("bin/discord-phoenix"));
        assert_eq!(c.version.as_deref(), Some("2.0.101321"));
        assert!(is_early_access(c) && !is_phoecord_install(c));
        // Discord's data folder beside the builds is not one.
        assert_eq!(
            early_access_data(&t.path().join("discord")),
            t.path().join("discord/phoenix")
        );
    }

    #[test]
    fn every_channels_config_folder_is_looked_in() {
        let t = tempfile::tempdir().unwrap();
        for dir in [
            "discord",
            "discordptb",
            "discordcanary",
            "discorddevelopment",
        ] {
            build(t.path(), dir, "2.0.101321");
        }
        build(t.path(), "discordother", "2.0.101321");
        let got = found(t.path());
        assert_eq!(got.len(), 4, "{got:?}");
        // The Stable one first: `launch --channel phoenix` takes the first.
        assert!(got[0].root.starts_with(t.path().join("discord")));
        assert!(got[0].root.ends_with("phoenix-2.0.101321"));
    }

    #[test]
    fn a_folder_without_the_binary_or_a_script_only_is_not_a_client() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("discord/phoenix-2.0.101321");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("Discord"), b"#!/bin/sh\n").unwrap();
        assert!(found(t.path()).is_empty());
        std::fs::create_dir_all(t.path().join("discord/phoenix")).unwrap();
        assert!(found(t.path()).is_empty());
    }

    #[test]
    fn flatpaks_config_is_a_second_root() {
        let t = tempfile::tempdir().unwrap();
        let root = build(t.path(), "discord", "2.0.101321");
        let got = discover_in(&Roots {
            flatpak_config_dirs: vec![t.path().to_path_buf()],
            ..Roots::default()
        });
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].source, Source::Flatpak);
        assert_eq!(got[0].root, root);
    }

    #[test]
    fn phoecords_own_linux_install_is_a_picked_folder() {
        let t = tempfile::tempdir().unwrap();
        let app = linux_phoenix_app_dir(t.path());
        std::fs::create_dir_all(app.join("bin")).unwrap();
        std::fs::write(app.join("bin/discord-phoenix"), b"\x7fELF").unwrap();
        std::fs::write(
            app.join("discord-packaging.json"),
            br#"{"version":[2,0,101321]}"#,
        )
        .unwrap();
        for picked in [app.clone(), app.parent().unwrap().to_path_buf()] {
            let got = clients_at(&picked);
            assert_eq!(got.len(), 1, "{picked:?}: {got:?}");
            assert!(is_phoecord_install(&got[0]) && !is_early_access(&got[0]));
            assert_eq!(got[0].exe, app.join("bin/discord-phoenix"));
            assert_eq!(got[0].version.as_deref(), Some("2.0.101321"));
        }
        // The config folder and one channel's folder can be picked too.
        let config = t.path().join("cfg");
        build(&config, "discord", "2.0.101321");
        assert_eq!(clients_at(&config).len(), 1);
        assert_eq!(clients_at(&config.join("discord")).len(), 1);
        assert_eq!(
            clients_at(&config.join("discord/phoenix-2.0.101321")).len(),
            1
        );
    }

    #[test]
    fn phoecords_own_phoenix_goes_after_discords_and_the_icon_is_the_packages() {
        let t = tempfile::tempdir().unwrap();
        build(t.path(), "discord", "2.0.101321");
        let app = linux_phoenix_app_dir(&t.path().join("share"));
        std::fs::create_dir_all(app.join("bin")).unwrap();
        std::fs::write(app.join("bin/discord-phoenix"), b"\x7fELF").unwrap();
        let both = merge(found(t.path()), std::slice::from_ref(&app));
        assert_eq!(both.len(), 2);
        assert!(is_early_access(&both[0]) && is_phoecord_install(&both[1]));
        assert_eq!(linux_icon(&both[1]), None);
        std::fs::create_dir_all(app.join("share/pixmaps")).unwrap();
        std::fs::write(app.join("share/pixmaps/discord.png"), b"png").unwrap();
        assert_eq!(
            linux_icon(&both[1]),
            Some(app.join("share/pixmaps/discord.png"))
        );
        assert_eq!(
            own_phoenix_dir(Path::new("/x")),
            if cfg!(windows) {
                PathBuf::from("/x/DiscordPhoenix/app")
            } else {
                PathBuf::from("/x/phoecord-phoenix/app")
            }
        );
    }

    #[test]
    fn the_newest_early_access_folder_wins_over_exe_versions() {
        let t = tempfile::tempdir().unwrap();
        let discord = t.path().join("Discord");
        let make = |version: &str, exe_version: (u16, u16, u16, u16)| {
            let exe = discord
                .join(format!("phoenix-{version}"))
                .join("Discord.exe");
            std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
            std::fs::write(&exe, crate::pe_version::fake_pe(Some(exe_version))).unwrap();
            exe
        };
        // The older folder's exe claims the higher file version.
        make("2.0.100", (2, 0, 999, 0));
        let newest = make("2.0.200", (2, 0, 100, 0));
        let got = early_access_in(&discord).unwrap();
        assert_eq!(got.exe, newest);
    }

    #[test]
    fn a_lowercase_channel_folder_is_recognised() {
        let t = tempfile::tempdir().unwrap();
        let discord = t.path().join("discordphoenix");
        let exe = discord.join("app").join("Discord.exe");
        std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
        std::fs::write(&exe, crate::pe_version::fake_pe(Some((2, 0, 100, 0)))).unwrap();
        let got = clients_at(&discord);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].exe, exe);
    }
}
