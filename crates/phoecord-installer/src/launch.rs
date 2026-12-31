//! Start Discord Phoenix through PhoeCord.
//!
//! Which install: `--channel phoenix` (the only channel) or a bare launch both take the first
//! Phoenix discovery found (Discord's early-access one first); `--client` names a folder.

use crate::Channel;
use crate::discover::Client;
use anyhow::Result;
use std::path::{Path, PathBuf};
use std::process::Command;

/// No Discord Phoenix was found; the CLI shows a localized message for this error.
#[derive(Debug)]
pub struct NoDiscord;

impl std::fmt::Display for NoDiscord {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("no Discord Phoenix found; pass the command: phoecord launch -- <path>")
    }
}

impl std::error::Error for NoDiscord {}

/// Why no single client could be picked.
#[derive(Debug)]
pub enum ChooseError {
    /// `--channel` named a channel that is not installed.
    NotInstalled(Channel),
}

impl std::fmt::Display for ChooseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ChooseError::NotInstalled(c) => write!(f, "Discord {} is not installed", c.name()),
        }
    }
}

impl std::error::Error for ChooseError {}

/// `phoenix`, the only channel.
pub fn parse_channel(s: &str) -> Option<Channel> {
    match s.to_ascii_lowercase().as_str() {
        "phoenix" => Some(Channel::Phoenix),
        _ => None,
    }
}

/// The client to start: the first of `clients` (what [`crate::discover::discover`] found, the
/// early-access Phoenix first), whether `want` names it or not.
pub fn choose(clients: &[Client], want: Option<Channel>) -> Result<Client> {
    match clients.first() {
        Some(c) => Ok(c.clone()),
        None => Err(match want {
            Some(ch) => ChooseError::NotInstalled(ch).into(),
            None => NoDiscord.into(),
        }),
    }
}

/// [`choose`], or with `root` the client of `want` in that folder (`phoecord launch --client`:
/// PhoeCord's own Phoenix install next to the early-access one). A folder that holds no such
/// client any more (Discord replaced an early-access build) falls back to [`choose`]. An
/// early-access build that Discord has since added a newer one beside (the old folder may stay)
/// gives way to that one, so a restart after Discord's update does not start the old build.
pub fn choose_in(clients: &[Client], want: Option<Channel>, root: Option<&Path>) -> Result<Client> {
    if let Some(root) = root {
        if let Some(newer) = updated_beside(clients, root)
            && want.is_none_or(|w| newer.channel == w)
        {
            return Ok(newer.clone());
        }
        if let Some(c) = clients.iter().find(|c| {
            want.is_none_or(|w| c.channel == w)
                && (c.root == root
                    || crate::discover::clients_at(root)
                        .iter()
                        .any(|r| r.root == c.root))
        }) {
            return Ok(c.clone());
        }
        // A Phoenix copy the user points `--client` at directly that global discovery did not list
        // (one kept outside Discord's own folders, e.g. to get past the TCC block on macOS, P.89).
        if let Some(c) = crate::discover::clients_at(root)
            .into_iter()
            .find(|c| want.is_none_or(|w| c.channel == w))
        {
            return Ok(c);
        }
    }
    choose(clients, want)
}

/// The listed early-access build beside the early-access folder `root` that is newer than it.
fn updated_beside<'a>(clients: &'a [Client], root: &Path) -> Option<&'a Client> {
    let version = |p: &Path| {
        let name = p.file_name()?.to_string_lossy().into_owned();
        phoecord_loader::version::is_early_access_dir(&name)
            .then(|| crate::discover::version_key(&name["phoenix-".len()..]))
    };
    let (picked, parent) = (version(root)?, root.parent()?);
    // The newest beside it, not the first newer one in list order.
    clients
        .iter()
        .filter(|c| {
            c.root.parent().is_some_and(|p| same_dir(p, parent))
                && version(&c.root).is_some_and(|v| v > picked)
        })
        .max_by_key(|c| version(&c.root))
}

/// Why the Phoenix build that `launch --build` or `--client` asked for cannot start. The CLI
/// shows a localized message: a request for one build never quietly starts another (the
/// installed Stable).
#[derive(Debug, PartialEq, Eq)]
pub enum BuildError {
    /// `--build VERSION`: no Phoenix here is that build or keeps it beside it. `kept` lists the
    /// versions that are here.
    Missing { version: String, kept: Vec<String> },
    /// `--client DIR`: the folder holds no Discord Phoenix, nor a build kept beside one.
    NoClient(PathBuf),
    /// `--client DIR` names a kept build and `--build` another one.
    Conflict { client: String, build: String },
}

impl std::fmt::Display for BuildError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BuildError::Missing { version, kept } => write!(
                f,
                "Discord Phoenix build {version} is not on this PC (here: {})",
                kept.join(", ")
            ),
            BuildError::NoClient(dir) => write!(f, "no Discord Phoenix in {}", dir.display()),
            BuildError::Conflict { client, build } => {
                write!(f, "--client is build {client} but --build asks for {build}")
            }
        }
    }
}

impl std::error::Error for BuildError {}

/// The Phoenix `launch` starts for an explicit `--client` or `--build`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Requested {
    /// The client to start: Discord's early-access Phoenix, or PhoeCord's own install, whose
    /// executable the launch replaces with the build kept beside it.
    pub client: Client,
    /// The build to start (`--build`, or the version of the kept build `--client` points at);
    /// `None`: what the launch would pick anyway.
    pub build: Option<String>,
}

/// The Phoenix to start for `--client DIR` (`dir`) and `--build VERSION` (`build`), or `None`
/// when neither asks for one (the release is followed as usual). `clients` is what
/// [`crate::discover::discover_with`] found, early-access Phoenix first.
///
/// - `dir` is a Phoenix client's folder (or a folder holding one): that client.
/// - `dir` is a build kept beside PhoeCord's install (`…\DiscordPhoenix\phoecord-builds\<version>`,
///   whose executable may be `DiscordCanary.exe`): that install, with that build.
/// - `build` names a version: the client that is that build, else the install that keeps it.
///   `latest` and `installed` are not versions: the launch handles them.
///
/// # Errors
/// [`BuildError`] when the folder or build is not here: never another build in its place.
pub fn phoenix_requested(
    clients: &[Client],
    dir: Option<&Path>,
    build: Option<&str>,
) -> Result<Option<Requested>, BuildError> {
    let phoenix = || clients.iter().filter(|c| c.channel == Channel::Phoenix);
    let version = build.filter(|b| !b.is_empty() && !matches!(*b, "latest" | "installed"));
    let Some(dir) = dir else {
        let Some(v) = version else {
            return Ok(None);
        };
        // The client that is the build first (the early-access one comes first), then the
        // install that keeps it beside it.
        let found = phoenix()
            .find(|c| is_build(c, v))
            .or_else(|| phoenix().find(|c| keeps(c, v)));
        return match found {
            Some(c) => Ok(Some(Requested {
                client: c.clone(),
                build: Some(v.to_string()),
            })),
            None => Err(missing(clients, v)),
        };
    };
    // A build kept beside an install: that install, with that build.
    for c in phoenix().filter(|c| !crate::discover::is_early_access(c)) {
        for (kept, exe) in crate::discord_build::beside_builds(&c.root) {
            if exe.parent().is_some_and(|p| same_dir(p, dir)) {
                if let Some(v) = version
                    && !crate::discord_build::same_build(&kept, v)
                {
                    return Err(BuildError::Conflict {
                        client: kept,
                        build: v.to_string(),
                    });
                }
                return Ok(Some(Requested {
                    client: c.clone(),
                    build: Some(kept),
                }));
            }
        }
    }
    let at = crate::discover::clients_at(dir);
    // A client in the global list at (or beside) `dir`, else one `clients_at(dir)` finds there
    // directly that global discovery did not list (a Phoenix copy kept outside Discord's folders,
    // P.89).
    let c: Client =
        match phoenix().find(|c| same_dir(&c.root, dir) || at.iter().any(|a| a.root == c.root)) {
            Some(c) => c.clone(),
            None => match at.into_iter().find(|a| a.channel == Channel::Phoenix) {
                Some(a) => a,
                None => return Err(BuildError::NoClient(dir.to_path_buf())),
            },
        };
    if let Some(v) = version
        && !is_build(&c, v)
        && (crate::discover::is_early_access(&c) || !keeps(&c, v))
    {
        return Err(missing(clients, v));
    }
    Ok(Some(Requested {
        client: c,
        build: build.map(str::to_string),
    }))
}

/// Whether `client` itself is build `version`.
fn is_build(client: &Client, version: &str) -> bool {
    client
        .version
        .as_deref()
        .is_some_and(|i| crate::discord_build::same_build(i, version))
}

/// Whether `client` (PhoeCord's install; Discord's early-access one keeps nothing) keeps build
/// `version` beside it.
fn keeps(client: &Client, version: &str) -> bool {
    !crate::discover::is_early_access(client)
        && crate::discord_build::beside_build(&client.root, version).is_some()
}

fn missing(clients: &[Client], version: &str) -> BuildError {
    let mut kept: Vec<String> = Vec::new();
    for c in clients.iter().filter(|c| c.channel == Channel::Phoenix) {
        let own = c.version.iter().cloned();
        let beside = (!crate::discover::is_early_access(c))
            .then(|| crate::discord_build::beside_builds(&c.root))
            .into_iter()
            .flatten()
            .map(|(v, _)| v);
        for v in own.chain(beside) {
            if !kept.iter().any(|k| crate::discord_build::same_build(k, &v)) {
                kept.push(v);
            }
        }
    }
    BuildError::Missing {
        version: version.to_string(),
        kept,
    }
}

/// The same folder, after links, junctions, case and separators (a typed `--client` path).
fn same_dir(a: &Path, b: &Path) -> bool {
    let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    real(a) == real(b)
}

/// The `Discord*.app` folder that holds `exe` (`…/Discord.app/Contents/MacOS/Discord`).
fn app_bundle(exe: &Path) -> Option<PathBuf> {
    exe.ancestors()
        .find(|p| p.extension().is_some_and(|e| e == "app"))
        .map(PathBuf::from)
}

/// `PATH` for a child, with empty and relative entries taken out: an empty entry means
/// the current folder and a relative one is resolved there too, so either would let a
/// program planted beside the client (or in the folder PhoeCord was started from) be
/// picked up by name. Absolute entries stay, so the user's own tools keep working.
pub fn sanitized_path() -> Option<std::ffi::OsString> {
    let path = std::env::var_os("PATH")?;
    let kept: Vec<PathBuf> = std::env::split_paths(&path)
        .filter(|p| p.is_absolute())
        .collect();
    std::env::join_paths(kept).ok()
}

/// The macOS command for `client`: through LaunchServices (`open -W`, so `open` returns
/// only when Phoenix quits), because a child of PhoeCord.app would make TCC treat its
/// reads of `~/Library/Application Support/discord` as PhoeCord.app reaching into another
/// app's data, and deny them. `None` when the executable is in no `.app` bundle. Built on
/// every OS so the shape is tested everywhere; only run on macOS.
fn macos_client_command(client: &Client) -> Option<Command> {
    let app = app_bundle(&client.exe)?;
    // Absolute, with a fixed child `PATH` and no preload variables: `open` found by
    // name would be whatever a planted `PATH` entry offers first.
    let mut c = Command::new("/usr/bin/open");
    c.args(["-W", "-n", "-a"]).arg(app);
    c.env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin");
    c.env_remove("DYLD_INSERT_LIBRARIES");
    c.env_remove("LD_PRELOAD");
    crate::process::hide_console(&mut c);
    Some(c)
}

/// The command that starts `client` plainly, with no loader injected: its executable from
/// its own folder, as its shortcut does — on macOS through LaunchServices instead
/// ([`macos_client_command`]).
pub fn client_command(client: &Client) -> Command {
    if cfg!(target_os = "macos")
        && let Some(c) = macos_client_command(client)
    {
        return c;
    }
    let mut c = Command::new(&client.exe);
    c.current_dir(&client.root);
    if let Some(path) = sanitized_path() {
        c.env("PATH", path);
    }
    crate::process::hide_console(&mut c);
    c
}

/// The command for `args` (an explicit program and its arguments) or, with none, for the client
/// picked from `clients` by `channel`.
pub fn command(args: &[String], channel: Option<Channel>, clients: &[Client]) -> Result<Command> {
    if let Some((prog, rest)) = args.split_first() {
        // The program is the user's explicit choice, found as they named it; the child
        // still gets no empty or relative `PATH` entry to resolve helpers through.
        let mut c = Command::new(prog);
        c.args(rest);
        if let Some(path) = sanitized_path() {
            c.env("PATH", path);
        }
        crate::process::hide_console(&mut c);
        return Ok(c);
    }
    Ok(client_command(&choose(clients, channel)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discover::Source;

    fn client(channel: Channel, source: Source, root: &str, exe: &str) -> Client {
        Client {
            channel,
            source,
            root: root.into(),
            exe: exe.into(),
            version: None,
        }
    }

    /// A machine with Discord's early-access Phoenix 2.0.101321, PhoeCord's own install of
    /// the same build, and build 2.0.101441 kept beside that install.
    struct Machine {
        clients: Vec<Client>,
        early: Client,
        install: Client,
        canary_dir: PathBuf,
    }

    fn machine() -> Machine {
        let base = Box::leak(Box::new(tempfile::tempdir().unwrap()))
            .path()
            .to_path_buf();
        let put = |dir: &Path, exe: &str| {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join(exe), b"exe").unwrap();
            dir.join(exe)
        };
        let early_root = base.join("discord").join("phoenix-2.0.101321");
        let early = Client {
            channel: Channel::Phoenix,
            source: Source::Native,
            exe: put(&early_root, "Discord.exe"),
            root: early_root,
            version: Some("2.0.101321".into()),
        };
        let install_root = base.join("DiscordPhoenix");
        let install = Client {
            channel: Channel::Phoenix,
            source: Source::Native,
            exe: put(&install_root, "Discord.exe"),
            root: install_root,
            version: Some("2.0.101321".into()),
        };
        let canary_dir = base.join("phoecord-builds").join("2.0.101441");
        put(&canary_dir, "DiscordCanary.exe");
        Machine {
            clients: vec![early.clone(), install.clone()],
            early,
            install,
            canary_dir,
        }
    }

    fn requested(client: &Client, build: &str) -> Option<Requested> {
        Some(Requested {
            client: client.clone(),
            build: Some(build.to_string()),
        })
    }

    fn native(channel: Channel) -> Client {
        client(channel, Source::Native, "/apps/x", "/apps/x/discord")
    }

    fn args(c: &Command) -> Vec<String> {
        c.get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn channel_names() {
        assert_eq!(parse_channel("Phoenix"), Some(Channel::Phoenix));
        assert_eq!(parse_channel("phoenix"), Some(Channel::Phoenix));
        assert_eq!(parse_channel("stable"), None);
        assert_eq!(parse_channel("canary"), None);
        assert_eq!(parse_channel("electron"), None);
    }
    #[test]
    fn the_first_phoenix_is_the_default() {
        let early = native(Channel::Phoenix);
        let own = client(
            Channel::Phoenix,
            Source::Native,
            "/apps/y",
            "/apps/y/discord",
        );
        let all = [early.clone(), own];
        assert_eq!(choose(&all, Some(Channel::Phoenix)).unwrap(), early);
        assert_eq!(choose(&all, None).unwrap(), early);
        // None installed is an error, named or not.
        let e = choose(&[], Some(Channel::Phoenix)).unwrap_err();
        assert!(matches!(
            e.downcast_ref::<ChooseError>(),
            Some(ChooseError::NotInstalled(Channel::Phoenix))
        ));
        let e = choose(&[], None).unwrap_err();
        assert!(e.downcast_ref::<NoDiscord>().is_some());
    }
    #[test]
    fn phoenix_starts_its_executable_from_its_own_folder() {
        let t = tempfile::tempdir().unwrap();
        let app = t.path().join("DiscordPhoenix").join("app");
        std::fs::create_dir_all(&app).unwrap();
        // Even a stray Update.exe next to the folder is not used: Phoenix has no Squirrel.
        std::fs::write(t.path().join("DiscordPhoenix").join("Update.exe"), b"").unwrap();
        let exe = app.join("Discord.exe");
        let c = client(
            Channel::Phoenix,
            Source::Native,
            &app.to_string_lossy(),
            &exe.to_string_lossy(),
        );
        let cmd = client_command(&c);
        assert_eq!(cmd.get_program(), exe.as_os_str());
        assert!(args(&cmd).is_empty(), "{:?}", args(&cmd));
        assert_eq!(cmd.get_current_dir(), Some(app.as_path()));
        assert!(
            cmd.get_envs().all(|(k, _)| k == "PATH"),
            "only the sanitized PATH is set"
        );
    }
    #[test]
    fn phoenix_is_the_early_access_one_unless_a_folder_is_named() {
        let early = client(
            Channel::Phoenix,
            Source::Native,
            r"C:\L\Discord\phoenix-2.0.101321",
            r"C:\L\Discord\phoenix-2.0.101321\Discord.exe",
        );
        let own = client(
            Channel::Phoenix,
            Source::Native,
            r"C:\L\DiscordPhoenix\app",
            r"C:\L\DiscordPhoenix\app\Discord.exe",
        );
        // Discovery lists the early-access one first (`discover::order`).
        let all = [early.clone(), own.clone()];
        let want = Some(Channel::Phoenix);
        assert_eq!(choose(&all, want).unwrap(), early);
        assert_eq!(choose_in(&all, want, None).unwrap(), early);
        assert_eq!(
            choose_in(&all, want, Some(Path::new(r"C:\L\DiscordPhoenix\app"))).unwrap(),
            own
        );
        // A folder that holds no client any more (an early-access build Discord replaced).
        assert_eq!(
            choose_in(&all, want, Some(Path::new(r"C:\L\Discord\phoenix-2.0.1"))).unwrap(),
            early
        );
    }

    #[test]
    fn a_restart_takes_the_build_discord_updated_to() {
        let t = tempfile::tempdir().unwrap();
        let build = |channel: &str, name: &str| {
            let root = t.path().join(channel).join(name);
            std::fs::create_dir_all(&root).unwrap();
            std::fs::write(root.join("Discord.exe"), b"").unwrap();
            root
        };
        let old = build("DiscordCanary", "phoenix-2.0.9");
        let new = build("DiscordCanary", "phoenix-2.0.10");
        let elsewhere = build("Discord", "phoenix-2.0.11");
        let listed = |root: &Path| {
            let exe = root.join("Discord.exe");
            Client {
                channel: Channel::Phoenix,
                source: Source::Native,
                root: root.to_path_buf(),
                version: None,
                exe,
            }
        };
        let want = Some(Channel::Phoenix);
        // Discovery lists the newest build of each channel folder: the old one stays on disk.
        let all = [listed(&elsewhere), listed(&new)];
        assert_eq!(choose_in(&all, want, Some(&old)).unwrap().root, new);
        // A build nobody updates (not listed beside it) stays the picked one.
        let all = [listed(&elsewhere)];
        assert_eq!(choose_in(&all, want, Some(&old)).unwrap().root, old);
        // Nor does a restart go back to an older one.
        let all = [listed(&old)];
        assert_eq!(choose_in(&all, want, Some(&new)).unwrap().root, new);
    }

    #[test]
    fn nothing_installed_is_no_discord() {
        let e = choose(&[], None).unwrap_err();
        assert!(e.downcast_ref::<NoDiscord>().is_some());
    }

    #[test]
    fn explicit_command_keeps_working() {
        let cmd = command(&["/opt/d/discord".into(), "--x".into()], None, &[]).unwrap();
        assert_eq!(cmd.get_program().to_string_lossy(), "/opt/d/discord");
        assert_eq!(args(&cmd), ["--x"]);
    }
    #[test]
    fn macos_phoenix_client_command_goes_through_open() {
        let root = "/Users/u/Library/Application Support/discord/phoenix-2.0.101321";
        let exe = format!("{root}/Discord.app/Contents/MacOS/Discord");
        let c = client(Channel::Phoenix, Source::Native, root, &exe);
        // The macOS shape, built here on any OS; `client_command` runs it on macOS only.
        let cmd = macos_client_command(&c).unwrap();
        assert_eq!(cmd.get_program().to_string_lossy(), "/usr/bin/open");
        assert_eq!(args(&cmd)[..3], ["-W", "-n", "-a"]);
        assert_eq!(args(&cmd)[3], format!("{root}/Discord.app"));
    }

    #[test]
    fn no_client_and_no_version_leave_the_launch_to_follow_the_release() {
        let m = machine();
        assert_eq!(phoenix_requested(&m.clients, None, None), Ok(None));
        for b in ["latest", "installed", ""] {
            assert_eq!(
                phoenix_requested(&m.clients, None, Some(b)),
                Ok(None),
                "{b}"
            );
        }
    }

    #[test]
    fn a_build_kept_beside_the_install_starts_through_the_install_not_the_early_access_one() {
        let m = machine();
        // The bug: the early-access Stable 2.0.101321 started, which cannot run another build.
        assert_eq!(
            phoenix_requested(&m.clients, None, Some("2.0.101441")),
            Ok(requested(&m.install, "2.0.101441"))
        );
        assert_eq!(
            phoenix_requested(&m.clients, None, Some("2.0.101441.0")),
            Ok(requested(&m.install, "2.0.101441.0"))
        );
    }

    #[test]
    fn the_installed_build_by_its_version_is_the_early_access_client() {
        let m = machine();
        assert_eq!(
            phoenix_requested(&m.clients, None, Some("2.0.101321")),
            Ok(requested(&m.early, "2.0.101321"))
        );
    }

    #[test]
    fn a_kept_build_folder_is_that_build_whatever_its_executable_is_called() {
        let m = machine();
        let want = requested(&m.install, "2.0.101441");
        assert_eq!(
            phoenix_requested(&m.clients, Some(&m.canary_dir), None),
            Ok(want.clone())
        );
        assert_eq!(
            phoenix_requested(&m.clients, Some(&m.canary_dir), Some("2.0.101441")),
            Ok(want)
        );
        assert_eq!(
            phoenix_requested(&m.clients, Some(&m.canary_dir), Some("2.0.101321")),
            Err(BuildError::Conflict {
                client: "2.0.101441".into(),
                build: "2.0.101321".into()
            })
        );
    }

    #[test]
    fn an_install_folder_is_that_install() {
        let m = machine();
        assert_eq!(
            phoenix_requested(&m.clients, Some(&m.install.root), Some("2.0.101441")),
            Ok(requested(&m.install, "2.0.101441"))
        );
        assert_eq!(
            phoenix_requested(&m.clients, Some(&m.early.root), None),
            Ok(Some(Requested {
                client: m.early.clone(),
                build: None
            }))
        );
    }

    #[test]
    fn a_build_that_is_not_here_is_an_error_not_the_installed_stable() {
        let m = machine();
        let missing = Err(BuildError::Missing {
            version: "2.0.999999".into(),
            kept: vec!["2.0.101321".into(), "2.0.101441".into()],
        });
        assert_eq!(
            phoenix_requested(&m.clients, None, Some("2.0.999999")),
            missing
        );
        // The early-access client runs only its own build.
        assert!(matches!(
            phoenix_requested(&m.clients, Some(&m.early.root), Some("2.0.101441")),
            Err(BuildError::Missing { .. })
        ));
        let gone = m.canary_dir.with_file_name("2.0.100000");
        assert_eq!(
            phoenix_requested(&m.clients, Some(&gone), None),
            Err(BuildError::NoClient(gone.clone()))
        );
    }
}
