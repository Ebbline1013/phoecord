//! Everything the window does to the machine, run off the UI thread. All of it goes through
//! `phoecord-installer` (the same functions `phoecord setup` / `uninstall` call); this module only
//! adds threads, progress messages and a sandbox for dry runs.

use anyhow::{Context as _, Result, bail};
use phoecord_installer::Channel;
use phoecord_installer::discover::{Client, Source};
use phoecord_installer::install::{Phase, PhaseState};
use phoecord_installer::log::{InstallLog, Step};
use phoecord_installer::shortcut::Target;
use phoecord_installer::system::{Env, Os, RealSystem, System};
use phoecord_installer::uninstall::UninstallReport;
use phoecord_transport::config::{Config, Paths};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

/// How the window was started.
#[derive(Clone, Debug, Default)]
pub struct Mode {
    /// `--dry-run`: every folder lives under `sandbox`, and the registry, launchd and systemd
    /// are simulated. Nothing outside `sandbox` changes.
    pub sandbox: Option<PathBuf>,
    /// `--demo`: show made-up Discord Phoenix installs (with `--dry-run`, for screenshots).
    pub demo: bool,
    /// `--demo-empty`: like `--demo`, but no Discord is found (the empty state, for screenshots).
    pub demo_empty: bool,
}

impl Mode {
    pub fn from_args(args: &[String]) -> Mode {
        let has = |f: &str| args.iter().any(|a| a == f);
        let sandbox = has("--dry-run").then(|| {
            std::env::var_os("PHOECORD_GUI_SANDBOX")
                .map(PathBuf::from)
                .unwrap_or_else(|| std::env::temp_dir().join("phoecord-gui-dry-run"))
        });
        Mode {
            demo: (has("--demo") || has("--demo-empty")) && sandbox.is_some(),
            demo_empty: has("--demo-empty") && sandbox.is_some(),
            sandbox,
        }
    }

    pub fn is_dry(&self) -> bool {
        self.sandbox.is_some()
    }

    /// Portable mode (`portable.txt` beside the exe, `phoecord_core::portable`). Never in a dry
    /// run: its sandbox is its own set of folders.
    pub fn portable(&self) -> bool {
        !self.is_dry() && phoecord_core::portable::current().is_some()
    }

    /// Config and data paths: the real ones, or inside the sandbox.
    pub fn paths(&self) -> Paths {
        match &self.sandbox {
            Some(s) => Paths {
                config: s.join("config/phoecord/config.toml"),
                data: s.join("data/phoecord"),
            },
            None => Paths::resolve(),
        }
    }

    /// The main config and data folder, also in a window a profile's Discord opened.
    pub fn main_paths(&self) -> Paths {
        let from = |name| std::env::var_os(name).map(PathBuf::from);
        match (
            from(phoecord_core::profile::ENV_MAIN_CONFIG),
            from(phoecord_core::profile::ENV_MAIN_DATA),
        ) {
            (Some(config), Some(data)) if !self.is_dry() => Paths { config, data },
            _ => self.paths(),
        }
    }

    /// Where the installer works. `phoecord_exe` is the `phoecord` binary next to this window's
    /// binary (the shortcut runs it), not the window itself.
    pub fn env(&self) -> Result<Env> {
        let mut env = match &self.sandbox {
            Some(s) => Env {
                os: Os::current(),
                data_dir: self.paths().data,
                home: s.join("home"),
                config_home: s.join("config"),
                phoecord_exe: PathBuf::new(),
                start_menu: s.join("start-menu"),
                applications_dir: s.join("applications"),
                portable: false,
                loader_dir: s.join("local/PhoeCord"),
            },
            None => Env::system()?,
        };
        env.phoecord_exe = phoecord_exe();
        Ok(env)
    }

    /// The desktop folder for shortcuts: `real`, or one inside the sandbox.
    pub fn desktop(&self, real: PathBuf) -> PathBuf {
        self.sandbox.as_ref().map_or(real, |s| s.join("desktop"))
    }

    pub fn system(&self) -> Box<dyn System> {
        match &self.sandbox {
            Some(s) => Box::new(DrySystem { root: s.clone() }),
            None => Box::new(RealSystem),
        }
    }

    pub fn clients(&self) -> Vec<Client> {
        if self.demo_empty {
            return Vec::new();
        }
        if self.demo {
            return demo_clients();
        }
        let extra = Config::load(&self.paths().config)
            .map(|c| phoecord_installer::discover::picked_clients(&c))
            .unwrap_or_default();
        phoecord_installer::discover::discover_with(&extra)
    }
}

/// The `phoecord` binary: `PHOECORD_BIN`, else next to this executable.
pub fn phoecord_exe() -> PathBuf {
    if let Some(p) = std::env::var_os("PHOECORD_BIN") {
        return PathBuf::from(p);
    }
    let name = format!("phoecord{}", std::env::consts::EXE_SUFFIX);
    std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|d| d.join(&name)))
        .unwrap_or_else(|| PathBuf::from(name))
}

fn demo_clients() -> Vec<Client> {
    let c = |channel, version: &str, root: &str| Client {
        channel,
        source: Source::Native,
        root: PathBuf::from(root),
        exe: PathBuf::from(root).join("Discord"),
        version: Some(version.into()),
    };
    vec![
        c(
            Channel::Phoenix,
            "2.0.101321",
            "/demo/Discord/phoenix-2.0.101321",
        ),
        c(Channel::Phoenix, "0.1.0.2208", "/demo/DiscordPhoenix/app"),
    ]
}

/// Simulated services for `--dry-run`: everything succeeds without doing anything, and no file
/// is written outside the sandbox.
struct DrySystem {
    /// The sandbox: no file is written outside it.
    root: PathBuf,
}

impl System for DrySystem {
    fn untrust_ca(&self) -> Result<()> {
        Ok(())
    }
    fn run_key_set(&self, _: &str, _: &str) -> Result<()> {
        Ok(())
    }
    fn run_key_delete(&self, _: &str) -> Result<()> {
        Ok(())
    }
    fn run_key_list(&self) -> Result<Vec<(String, String)>> {
        Ok(Vec::new())
    }
    fn startup_approved_list(&self) -> Result<Vec<(String, Vec<u8>)>> {
        Ok(Vec::new())
    }
    fn startup_approved_set(&self, _: &str, _: &[u8]) -> Result<()> {
        Ok(())
    }
    fn startup_approved_delete(&self, _: &str) -> Result<()> {
        Ok(())
    }
    fn launchctl_unload(&self, _: &Path) -> Result<()> {
        Ok(())
    }
    fn systemd_disable(&self, _: &str) -> Result<()> {
        Ok(())
    }
    fn stop_phoecord(&self, _: &[PathBuf]) -> Result<Vec<u32>> {
        Ok(Vec::new())
    }
    fn shortcut_create(&self, lnk: &Path, _: &Path, _: &str, _: &str) -> Result<()> {
        anyhow::ensure!(
            lnk.starts_with(&self.root),
            "a dry run would write {}",
            lnk.display()
        );
        if let Some(dir) = lnk.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(lnk, b"dry-run shortcut")?;
        Ok(())
    }
    fn shortcut_brand(&self, _: &Path, _: Option<&Path>, _: &str) -> Result<()> {
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------
// Status
// ---------------------------------------------------------------------------------------------

/// One Discord install and what PhoeCord has done for it.
#[derive(Clone, Debug)]
pub struct ClientStatus {
    pub client: Client,
    /// The PhoeCord shortcut for this channel exists (always true on macOS, which has none).
    pub shortcut: bool,
    /// A Phoenix build PhoeCord has no hooks for (no signature table and the structural locators
    /// do not find the core targets): it starts gate-only, with no themes.
    pub gate_only: bool,
}

/// [`ClientStatus::gate_only`] of `client`, worked out once per build (reading the exe takes
/// seconds the first time), not for a missing file or in a dry run.
fn gate_only_build(client: &Client, dry: bool) -> bool {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    type Seen = Mutex<HashMap<(PathBuf, Option<String>), bool>>;
    static SEEN: OnceLock<Seen> = OnceLock::new();
    if dry || client.channel != Channel::Phoenix || !client.exe.is_file() {
        return false;
    }
    let key = (client.exe.clone(), client.version.clone());
    let seen = SEEN.get_or_init(Mutex::default);
    if let Some(v) = seen.lock().ok().and_then(|m| m.get(&key).copied()) {
        return v;
    }
    let dir = crate::discord_build::signatures_dir();
    let v =
        phoecord_installer::phoenix::gate_only::unchecked_build(&client.exe, Some(&dir)).is_some();
    if let Ok(mut m) = seen.lock() {
        m.insert(key, v);
    }
    v
}

/// The card the user picked: one exact install, not a channel (two Phoenix installs share one).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pick {
    pub channel: Channel,
    pub root: PathBuf,
}

impl Pick {
    pub fn of(c: &Client) -> Pick {
        Pick {
            channel: c.channel,
            root: c.root.clone(),
        }
    }
}

/// What the window shows; refreshed every few seconds and after every job.
#[derive(Clone, Debug)]
pub struct Status {
    pub clients: Vec<ClientStatus>,
    /// An install was done (the log says so).
    pub installed: bool,
    pub phoecord_exe: PathBuf,
    pub phoecord_exe_found: bool,
    /// PhoeCord's Run value that opens Discord at sign-in is in place (Windows).
    pub discord_autostart: bool,
    /// Discord's own shortcuts start it through PhoeCord (Windows, `discord_shortcuts`).
    pub discord_shortcuts: bool,
    /// Portable mode: nothing is installed on the PC, so every listed client is ready to open
    /// and there is nothing to repair or remove.
    pub portable: bool,
    /// macOS hides Discord's data folder from this program, so a Phoenix in it is not listed.
    pub phoenix_blocked: bool,
}

impl Status {
    pub fn client(&self, ch: Channel) -> Option<&ClientStatus> {
        self.clients.iter().find(|c| c.client.channel == ch)
    }

    /// The card a pick stands for (its own folder, not the first of its channel).
    pub fn client_of(&self, p: &Pick) -> Option<&ClientStatus> {
        self.clients
            .iter()
            .find(|c| c.client.channel == p.channel && c.client.root == p.root)
    }

    /// PhoeCord is set up for exactly this card: its own shortcut exists.
    pub fn is_client_on(&self, c: &ClientStatus) -> bool {
        self.portable || (self.installed && c.shortcut)
    }

    /// [`Status::is_client_on`] of a pick.
    pub fn is_pick_on(&self, p: &Pick) -> bool {
        self.client_of(p).is_some_and(|c| self.is_client_on(c))
    }

    /// What the install makes a shortcut for when `p` is picked: its channel, and its folder when
    /// it is not the first install of that channel.
    pub fn target_of(&self, p: &Pick) -> Option<Target> {
        let listed: Vec<Client> = self.clients.iter().map(|c| c.client.clone()).collect();
        self.client_of(p).map(|c| Target::of(&listed, &c.client))
    }

    /// Installed, but no listed client's shortcut is there any more (deleted by hand).
    pub fn needs_repair(&self) -> bool {
        !self.portable
            && self.installed
            && !self.clients.is_empty()
            && self.clients.iter().all(|c| !c.shortcut)
    }
}

pub fn read_status(mode: &Mode) -> Status {
    let paths = mode.paths();
    let env = mode.env().ok();
    let log = InstallLog::in_dir(&paths.data).read().unwrap_or_default();
    let portable = mode.portable();
    let installed = portable || !log.is_empty();
    let listed = mode.clients();
    let mut clients: Vec<ClientStatus> = listed
        .iter()
        .map(|client| {
            let shortcut = match &env {
                // This very install's shortcut, never another install of the same channel's.
                Some(env) => phoecord_installer::shortcut::is_set_up(env, &listed, client)
                    .unwrap_or(installed),
                None => false,
            };
            ClientStatus {
                client: client.clone(),
                shortcut,
                gate_only: gate_only_build(client, mode.is_dry()),
            }
        })
        .collect();
    clients.sort_by_key(|c| channel_rank(c.client.channel));
    let phoenix_blocked = cfg!(target_os = "macos")
        && !mode.is_dry()
        && !clients.iter().any(|c| c.client.channel == Channel::Phoenix)
        && phoecord_installer::discover::mac_phoenix_blocked();
    let phoecord_exe = phoecord_exe();
    Status {
        clients,
        installed,
        phoecord_exe_found: mode.is_dry() || phoecord_exe.is_file(),
        phoecord_exe,
        // Off too when the user switched PhoeCord's entry off in Task Manager (StartupApproved).
        discord_autostart: !portable
            && log
                .iter()
                .any(|e| matches!(e.step, Step::DiscordRunKey { .. }))
            && !env.as_ref().is_some_and(|env| {
                phoecord_installer::discord_autostart::disabled_in_task_manager(
                    env,
                    mode.system().as_ref(),
                )
            }),
        discord_shortcuts: env
            .as_ref()
            .is_some_and(phoecord_installer::discord_shortcuts::is_on),
        portable,
        phoenix_blocked,
    }
}

pub fn channel_rank(c: Channel) -> u8 {
    match c {
        Channel::Phoenix => 0,
    }
}

// ---------------------------------------------------------------------------------------------
// Jobs
// ---------------------------------------------------------------------------------------------

/// What a job reports back to the window.
#[derive(Debug)]
pub enum Msg {
    Status(Box<Status>),
    /// `None` phase: preparing the config (before the first [`Phase`]).
    Install(Phase, PhaseState),
    InstallDone(Result<(), String>),
    UninstallDone(Result<Box<UninstallReport>, String>),
    /// [`Backend::set_discord_autostart`] finished.
    DiscordAutostart(Result<(), String>),
    /// [`Backend::set_discord_shortcuts`] finished.
    DiscordShortcuts(Result<(), String>),
    Launched(Result<(), Box<LaunchFailure>>),
    /// A theme's link was fetched (`tabs/theme_link.rs`).
    Theme(crate::tabs::theme_link::Done),
    /// PhoeCord's own update (`crate::update`).
    Update(crate::update::Note),
    /// The "Check for updates" button finished.
    UpdateChecked(crate::update::CheckState),
    /// The supported Discord build (`crate::discord_build`).
    DiscordBuild(crate::discord_build::Event),
    /// "Collect logs" finished: the zip, or why there is none.
    LogsCollected(Result<std::path::PathBuf, String>),
    /// A job on a profile (`tabs/profiles.rs`).
    Profile(crate::tabs::profiles::Done),
}

/// The window's handle on background work. Every job is a thread that ends by sending a message
/// and asking for a repaint; a status poller runs for the life of the window.
#[derive(Clone)]
pub struct Backend {
    pub mode: Mode,
    tx: Sender<Msg>,
    poke: Sender<()>,
    ctx: eframe::egui::Context,
}

impl Backend {
    pub fn start(mode: Mode, ctx: eframe::egui::Context) -> (Backend, Receiver<Msg>) {
        let (tx, rx) = std::sync::mpsc::channel();
        let (poke, poked) = std::sync::mpsc::channel::<()>();
        {
            let (tx, mode, ctx) = (tx.clone(), mode.clone(), ctx.clone());
            std::thread::Builder::new()
                .name("status".into())
                .spawn(move || {
                    loop {
                        if tx.send(Msg::Status(Box::new(read_status(&mode)))).is_err() {
                            return;
                        }
                        ctx.request_repaint();
                        match poked.recv_timeout(Duration::from_secs(3)) {
                            Ok(()) | Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                            Err(_) => return,
                        }
                        // Several pokes in a row: one refresh.
                        while poked.try_recv().is_ok() {}
                    }
                })
                .expect("cannot start a thread");
        }
        (
            Backend {
                mode,
                tx,
                poke,
                ctx,
            },
            rx,
        )
    }

    pub fn ctx_clone(&self) -> eframe::egui::Context {
        self.ctx.clone()
    }

    /// Run `job` on its own thread and send what it returns.
    pub fn spawn_job(&self, name: &str, job: impl FnOnce() -> Option<Msg> + Send + 'static) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        let _ = std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                if let Some(m) = job() {
                    let _ = tx.send(m);
                    ctx.request_repaint();
                }
            });
    }

    /// Read the status again now.
    pub fn refresh(&self) {
        let _ = self.poke.send(());
    }

    pub fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
        self.ctx.request_repaint();
    }

    pub(crate) fn spawn(&self, name: &str, f: impl FnOnce(&Backend) + Send + 'static) {
        let me = self.clone();
        std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                f(&me);
                me.refresh();
            })
            .expect("cannot start a thread");
    }

    /// Install (or repair) PhoeCord, with a shortcut for `target` (one exact install).
    pub fn install(&self, target: Option<Target>) {
        self.spawn("install", move |b| {
            let r = (|| -> Result<()> {
                let paths = b.mode.paths();
                Config::load_or_init(&paths.config)?;
                let env = b.mode.env()?;
                if !b.mode.is_dry() && !env.phoecord_exe.is_file() {
                    bail!("missing-binary");
                }
                let sys = b.mode.system();
                phoecord_installer::install::install_target_with_progress(
                    &env,
                    sys.as_ref(),
                    target.as_ref(),
                    &mut |p, s| b.send(Msg::Install(p, s)),
                )?;
                Ok(())
            })();
            b.send(Msg::InstallDone(r.map_err(|e| format!("{e:#}"))));
        });
    }

    /// Turn "open Discord with PhoeCord at sign-in" on (for `target`) or off, and say how it went.
    pub fn set_discord_autostart(&self, on: bool, target: Option<Target>) {
        self.spawn("discord-autostart", move |b| {
            let r = (|| -> Result<()> {
                use phoecord_installer::discord_autostart as da;
                let env = b.mode.env()?;
                let sys = b.mode.system();
                std::fs::create_dir_all(&env.data_dir)?;
                let log = InstallLog::in_dir(&env.data_dir);
                if on {
                    da::set_opted_out(&env, false)?;
                    if let Some(t) = &target {
                        // The user asked for it just now: no "disabled" state is carried over.
                        da::enable_explicit(&env, sys.as_ref(), &log, t)?;
                    }
                    Ok(())
                } else {
                    da::disable(&env, sys.as_ref(), &log)
                }
            })();
            b.send(Msg::DiscordAutostart(r.map_err(|e| format!("{e:#}"))));
        });
    }

    /// Turn "Discord's own shortcuts open PhoeCord" on or off, and say how it went.
    pub fn set_discord_shortcuts(&self, on: bool) {
        self.spawn("discord-shortcuts", move |b| {
            let r = (|| -> Result<()> {
                use phoecord_installer::discord_shortcuts as ds;
                let env = b.mode.env()?;
                let sys = b.mode.system();
                std::fs::create_dir_all(&env.data_dir)?;
                let log = InstallLog::in_dir(&env.data_dir);
                if on {
                    let clients = b.mode.clients();
                    let desktop = dirs::desktop_dir();
                    ds::enable(&env, sys.as_ref(), &log, &clients, desktop.as_deref()).map(|_| ())
                } else {
                    ds::disable(&env, sys.as_ref(), &log)
                }
            })();
            b.send(Msg::DiscordShortcuts(r.map_err(|e| format!("{e:#}"))));
        });
    }

    pub fn uninstall(&self) {
        self.spawn("uninstall", move |b| {
            let r = (|| -> Result<UninstallReport> {
                let env = b.mode.env()?;
                if env.skip_host_write("uninstall (nothing was installed on this PC)") {
                    anyhow::bail!(
                        "portable mode: nothing was installed on this PC; delete the PhoeCord Portable folder to remove it"
                    );
                }
                let sys = b.mode.system();
                phoecord_installer::uninstall::uninstall_all(&env, sys.as_ref())
            })();
            b.send(Msg::UninstallDone(
                r.map(Box::new).map_err(|e| format!("{e:#}")),
            ));
        });
    }

    /// Start `channel` through PhoeCord (`phoecord launch --channel <c>`, detached) and watch the
    /// first seconds: [`Msg::Launched`] carries what `phoecord` said if it stopped.
    pub fn launch(&self, channel: Channel, client: Option<PathBuf>) {
        self.launch_client(channel, client, None);
    }

    /// [`Backend::launch`] of one Phoenix build (2.4.30): `installed` or a version kept beside it
    /// (`phoecord launch --build`); `None` leaves `[phoenix] build` to choose.
    pub fn launch_build(&self, channel: Channel, build: Option<String>) {
        self.launch_client(channel, None, build);
    }

    /// [`Backend::launch`] of the install in folder `client` (`--client`), `None` for the first.
    pub fn launch_client(&self, channel: Channel, client: Option<PathBuf>, build: Option<String>) {
        self.spawn("launch", move |b| {
            let r = if b.mode.is_dry() {
                Ok(())
            } else {
                start_client(
                    &b.mode.paths(),
                    &phoecord_exe(),
                    channel,
                    client.as_deref(),
                    build.as_deref(),
                    None,
                )
                .map_err(Box::new)
            };
            b.send(Msg::Launched(r));
        });
    }

    /// `phoecord launch --profile <name>`, watched like any other start ([`Msg::Launched`]).
    pub fn launch_profile(&self, name: String) {
        self.spawn("launch-profile", move |b| {
            let r = if b.mode.is_dry() {
                Ok(())
            } else {
                let dir = phoecord_core::profile::dir(&b.mode.main_paths().data, &name);
                let paths = Paths {
                    config: dir.join("config.toml"),
                    data: dir,
                };
                start_client(
                    &paths,
                    &phoecord_exe(),
                    Channel::Phoenix,
                    None,
                    None,
                    Some(&name),
                )
                .map_err(Box::new)
            };
            b.send(Msg::Launched(r));
        });
    }

}

/// Why "Open Discord" failed.
#[derive(Debug)]
pub struct LaunchFailure {
    /// The last lines `phoecord launch` wrote (already localized by it), or why it could not start.
    /// Empty: it stopped without a word.
    pub said: String,
    /// Its whole output, when it got that far.
    pub log: Option<PathBuf>,
}

/// How long the window watches `phoecord launch` at most before calling the start a success.
const LAUNCH_WATCH: Duration = Duration::from_secs(8);
/// Lines of `launch.log` shown in the window.
const LAUNCH_TAIL_LINES: usize = 4;

/// Run `exe launch --channel <c>` with no console window, its output in `<data>/launch.log`, and
/// watch its first seconds: a clean exit is a success (Phoenix was started in-process, or the
/// hidden copy `launch` re-execs into took over), a failed exit reports what it said, and one
/// still running after [`LAUNCH_WATCH`] is a success too.
fn start_client(
    paths: &Paths,
    exe: &Path,
    channel: Channel,
    client: Option<&Path>,
    build: Option<&str>,
    profile: Option<&str>,
) -> Result<(), LaunchFailure> {
    let early = |e: anyhow::Error| LaunchFailure {
        said: format!("{e:#}"),
        log: None,
    };
    Config::load_or_init(&paths.config).map_err(early)?;
    let log = paths.data.join("launch.log");
    let out = std::fs::create_dir_all(&paths.data)
        .and_then(|()| std::fs::File::create(&log))
        .with_context(|| format!("creating {}", log.display()))
        .map_err(early)?;
    let err = out
        .try_clone()
        .with_context(|| format!("opening {}", log.display()))
        .map_err(early)?;
    let mut args = vec!["launch"];
    match profile {
        Some(name) => args.extend(["--profile", name]),
        None => args.extend(["--channel", channel.name()]),
    }
    if let Some(client) = client {
        args.extend(["--client", client.to_str().unwrap_or_default()]);
    }
    if let Some(build) = build {
        args.extend(["--build", build]);
    }
    let mut child = phoecord_installer::process::command(exe)
        .args(args)
        .env("NO_COLOR", "1")
        .stdin(std::process::Stdio::null())
        .stdout(out)
        .stderr(err)
        .spawn()
        .with_context(|| format!("starting {}", exe.display()))
        .map_err(early)?;
    let started = Instant::now();
    loop {
        std::thread::sleep(Duration::from_millis(200));
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) => {
                let said = std::fs::read_to_string(&log)
                    .map(|t| log_tail(&t, LAUNCH_TAIL_LINES))
                    .unwrap_or_default();
                let said = if said.is_empty() {
                    status.to_string()
                } else {
                    said
                };
                return Err(LaunchFailure {
                    said,
                    log: Some(log),
                });
            }
            Ok(None) => {}
            Err(e) => {
                return Err(LaunchFailure {
                    said: e.to_string(),
                    log: Some(log),
                });
            }
        }
        if started.elapsed() >= LAUNCH_WATCH {
            return Ok(());
        }
    }
}

/// The last `n` non-empty lines of `text`, without terminal colour codes.
fn log_tail(text: &str, n: usize) -> String {
    let lines: Vec<String> = text
        .lines()
        .map(strip_ansi)
        .map(|l| l.trim_end().to_string())
        .filter(|l| !l.trim().is_empty())
        .collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

/// `s` without ANSI escape sequences (`ESC [ … letter`).
fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.next() == Some('[') {
                for c in chars.by_ref() {
                    if c.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Open a folder or file in the system's file manager / default app.
pub fn open_path(p: &Path) -> Result<()> {
    let (exe, args): (&str, Vec<&std::ffi::OsStr>) = if cfg!(windows) {
        ("explorer", vec![p.as_os_str()])
    } else if cfg!(target_os = "macos") {
        ("open", vec![p.as_os_str()])
    } else {
        ("xdg-open", vec![p.as_os_str()])
    };
    std::process::Command::new(exe)
        .args(args)
        .spawn()
        .with_context(|| format!("opening {}", p.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_tail_keeps_the_last_lines_without_colours() {
        let log = "\u{1b}[2m2026-11-25\u{1b}[0m \u{1b}[32m INFO\u{1b}[0m listening on 127.0.0.1:18463\n\n\
                   starting \"Update.exe\"\n   \nerror: Discord canary is not installed\n";
        assert_eq!(
            log_tail(log, 2),
            "starting \"Update.exe\"\nerror: Discord canary is not installed"
        );
        assert_eq!(
            log_tail(log, 10),
            "2026-11-25  INFO listening on 127.0.0.1:18463\nstarting \"Update.exe\"\nerror: Discord canary is not installed"
        );
        assert_eq!(log_tail("", 3), "");
        assert_eq!(log_tail("\n  \n", 3), "");
    }

    #[test]
    fn strip_ansi_leaves_plain_text_alone() {
        assert_eq!(strip_ansi("Ошибка: порт занят"), "Ошибка: порт занят");
        assert_eq!(strip_ansi("\u{1b}[1;31mred\u{1b}[0m!"), "red!");
    }

    /// A fake `phoecord` (a shell script) that runs `body`.
    #[cfg(unix)]
    fn fake_launch(dir: &Path, body: &str) -> (Paths, PathBuf) {
        let paths = Paths {
            config: dir.join("config.toml"),
            data: dir.join("data"),
        };
        let exe = dir.join("phoecord");
        write_script(&exe, &format!("#!/bin/sh\n{body}\n"));
        (paths, exe)
    }

    /// Writes an executable script from a child `sh`, never through a descriptor of this
    /// process: another test's `fork` would inherit an open one until its `exec`, and running the
    /// script then fails with "Text file busy" (ETXTBSY), as it did on Linux CI.
    #[cfg(unix)]
    fn write_script(path: &Path, text: &str) {
        use std::io::Write;
        let mut sh = std::process::Command::new("/bin/sh")
            .args(["-c", "cat > \"$0\" && chmod 755 \"$0\""])
            .arg(path)
            .stdin(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        sh.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
        assert!(sh.wait().unwrap().success());
    }

    #[cfg(unix)]
    #[test]
    fn a_launch_that_fails_reports_what_it_said() {
        let t = tempfile::tempdir().unwrap();
        let (paths, exe) = fake_launch(
            t.path(),
            "echo \"starting\"; echo \"phoecord: error: Discord Phoenix is not installed ($*)\" >&2; exit 1",
        );
        let f = start_client(&paths, &exe, Channel::Phoenix, None, None, None).unwrap_err();
        assert_eq!(
            f.said,
            "starting\nphoecord: error: Discord Phoenix is not installed (launch --channel phoenix)"
        );
        assert_eq!(f.log, Some(paths.data.join("launch.log")));
    }

    #[cfg(unix)]
    #[test]
    fn phoenix_started_in_process_quits_cleanly_and_that_is_fine() {
        let t = tempfile::tempdir().unwrap();
        let (paths, exe) = fake_launch(t.path(), "exit 0");
        start_client(&paths, &exe, Channel::Phoenix, None, None, None).unwrap();
        let (paths, exe) = fake_launch(t.path(), "exit 1");
        assert!(start_client(&paths, &exe, Channel::Phoenix, None, None, None).is_err());
    }

    #[test]
    fn a_launch_that_cannot_start_says_why() {
        let t = tempfile::tempdir().unwrap();
        let paths = Paths {
            config: t.path().join("config.toml"),
            data: t.path().join("data"),
        };
        let f = start_client(
            &paths,
            &t.path().join("missing"),
            Channel::Phoenix,
            None,
            None,
            None,
        )
        .unwrap_err();
        assert!(f.said.starts_with("starting "), "{}", f.said);
        assert_eq!(f.log, None);
    }

    fn dry(dir: &Path) -> Mode {
        Mode {
            sandbox: Some(dir.to_path_buf()),
            demo: true,
            demo_empty: false,
        }
    }

    #[test]
    fn dry_run_keeps_every_path_in_the_sandbox() {
        let t = tempfile::tempdir().unwrap();
        let m = dry(t.path());
        let env = m.env().unwrap();
        for p in [
            &env.data_dir,
            &env.home,
            &env.config_home,
            &env.start_menu,
            &env.applications_dir,
        ] {
            assert!(p.starts_with(t.path()), "{}", p.display());
        }
        assert!(m.paths().config.starts_with(t.path()));
        assert!(m.desktop("C:/Users/x/Desktop".into()).starts_with(t.path()));
        // Tests of the window broke the desktop shortcut of the PC they ran on.
        let real = tempfile::tempdir().unwrap();
        let lnk = real.path().join("x.lnk");
        assert!(m.system().shortcut_create(&lnk, &lnk, "", "").is_err());
        assert!(!lnk.exists());
    }

    #[test]
    fn dry_install_then_uninstall_round_trip() {
        let t = tempfile::tempdir().unwrap();
        let m = dry(t.path());
        let env = m.env().unwrap();
        let sys = m.system();
        assert!(!read_status(&m).installed);
        phoecord_installer::install::install_with(&env, sys.as_ref(), Some(Channel::Phoenix))
            .unwrap();
        let s = read_status(&m);
        assert!(s.installed);
        assert!(!s.needs_repair());
        let r = phoecord_installer::uninstall::uninstall_all(&env, sys.as_ref()).unwrap();
        assert!(r.is_clean());
        assert!(!read_status(&m).installed);
    }
    #[test]
    fn a_portable_status_opens_everything_and_repairs_nothing() {
        let t = tempfile::tempdir().unwrap();
        let mut s = read_status(&dry(t.path()));
        assert!(!s.portable && !s.installed);
        // A dry run is never portable, whatever the exe sits beside.
        assert!(!dry(t.path()).portable());
        s.portable = true;
        s.installed = true;
        assert!(!s.needs_repair());
        let c = ClientStatus {
            client: Client {
                channel: Channel::Phoenix,
                source: Source::Native,
                root: PathBuf::from("R"),
                exe: PathBuf::from("R/Discord.exe"),
                version: None,
            },
            shortcut: false,
            gate_only: false,
        };
        assert!(s.is_client_on(&c));
        s.portable = false;
        assert!(!s.is_client_on(&c) && s.needs_repair());
    }

    #[test]
    fn demo_needs_dry_run() {
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(!Mode::from_args(&args(&["x", "--demo"])).demo);
        assert!(Mode::from_args(&args(&["x", "--dry-run", "--demo"])).demo);
    }
}
