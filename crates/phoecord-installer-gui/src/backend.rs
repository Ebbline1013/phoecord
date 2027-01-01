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
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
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
    /// "Update now" finished without this process being replaced: `Ok` when there was
    /// nothing left to install (the note was stale, or another start is installing it),
    /// `Err` with why it could not be installed. On success the process exits instead.
    UpdateInstalled(Result<(), String>),
    /// The background update check failed; kept for the Settings line, never a toast.
    UpdateFailed(String),
    /// A job could not even report in its own shape: its thread could not be started, or
    /// it panicked. `name` is the job name given to [`Backend::spawn_job`] /
    /// [`Backend::spawn`]; the window folds it into that job's own failure state, so no
    /// busy flag is left standing. Jobs with a known done-message of their own (install,
    /// uninstall, launch, the Discord toggles) report through that instead.
    JobFailed {
        name: String,
        why: String,
    },
}

/// Jobs the window starts by itself, that only read or check: they run behind every
/// user-started job (see [`Gate`]) and never keep the window from closing, because
/// abandoning them mid-way loses nothing (the update check's files are written
/// atomically and re-checked by hash; the Discord build check only reads and caches).
/// Every other job name is user-started or changes the machine. The names are the ones
/// passed to [`Backend::spawn_job`] / [`Backend::spawn`], so they are a contract.
fn is_background(name: &str) -> bool {
    matches!(name, "update-check" | "discord-build-check")
}

/// One job at a time, in the order they were asked for, background jobs last.
///
/// Install, uninstall, the update download and install, a Discord build download, a
/// profile removal and the rest all write overlapping folders, shortcuts and logs, so
/// none of them may overlap another. Jobs queue on their own threads instead of being
/// refused: every caller sets its busy state before spawning and clears it when the
/// done-message arrives, and a queued job still sends that message, so nothing is left
/// spinning and no caller needs a "refused" path. The price is head-of-line waiting
/// (an install clicked during a Discord download starts when the download ends); the
/// busy state and the close protection cover the queue as well as the running job.
/// A job must never wait for another job's message: it would wait for itself.
struct Gate {
    state: Mutex<GateState>,
    freed: Condvar,
}

#[derive(Default)]
struct GateState {
    running: bool,
    next: u64,
    /// `(ticket, background)` of the jobs waiting their turn.
    waiting: Vec<(u64, bool)>,
    /// User-started or machine-changing jobs running or queued: the window must not
    /// close while this is above zero.
    protected: usize,
}

/// Lock, recovering from a poisoned mutex: a job that panicked while holding it must
/// not wedge every later job (the state is plain counters, still consistent).
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Gate {
    fn new() -> Arc<Gate> {
        Arc::new(Gate {
            state: Mutex::new(GateState::default()),
            freed: Condvar::new(),
        })
    }

    /// Wait for this job's turn. User-started jobs go before background ones, first
    /// asked first within each kind.
    fn acquire(self: &Arc<Gate>, background: bool) -> GateGuard {
        let mut st = lock(&self.state);
        let ticket = st.next;
        st.next += 1;
        st.waiting.push((ticket, background));
        loop {
            let first = st
                .waiting
                .iter()
                .min_by_key(|(t, bg)| (*bg, *t))
                .map(|(t, _)| *t);
            if !st.running && first == Some(ticket) {
                st.waiting.retain(|(t, _)| *t != ticket);
                st.running = true;
                return GateGuard(self.clone());
            }
            st = self.freed.wait(st).unwrap_or_else(|e| e.into_inner());
        }
    }

    /// Count one protected job from the moment it is asked for (queued counts: closing
    /// would drop it before it ever ran). `None` for background jobs.
    fn protect(self: &Arc<Gate>, background: bool) -> Option<ProtectGuard> {
        if background {
            return None;
        }
        lock(&self.state).protected += 1;
        Some(ProtectGuard(self.clone()))
    }

    fn protected(&self) -> usize {
        lock(&self.state).protected
    }
}

struct GateGuard(Arc<Gate>);

impl Drop for GateGuard {
    fn drop(&mut self) {
        lock(&self.0.state).running = false;
        self.0.freed.notify_all();
    }
}

struct ProtectGuard(Arc<Gate>);

impl Drop for ProtectGuard {
    fn drop(&mut self) {
        let mut st = lock(&self.0.state);
        st.protected = st.protected.saturating_sub(1);
    }
}

/// What a panicking job said, for its failure message.
fn panic_text(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        s.to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "the job stopped unexpectedly".to_string()
    }
}

/// The status poller, kept so a dead one can be started again.
struct Poller {
    handle: Option<std::thread::JoinHandle<()>>,
    poke: Sender<()>,
    /// Which start `poke` belongs to: a refresh that finds its poke dead must not
    /// forget a newer poller another thread started in the meantime (that would
    /// leave two pollers running, only one of them poked).
    generation: u64,
    /// When starting it was last tried, so a machine that cannot start threads is not
    /// asked again every frame.
    last_try: Option<Instant>,
}

/// The window's handle on background work. Every job is a thread that ends by sending a
/// message and asking for a repaint; jobs run one at a time through [`Gate`], and a
/// status poller runs for the life of the window.
#[derive(Clone)]
pub struct Backend {
    pub mode: Mode,
    tx: Sender<Msg>,
    ctx: eframe::egui::Context,
    gate: Arc<Gate>,
    poller: Arc<Mutex<Poller>>,
}

impl Backend {
    pub fn start(mode: Mode, ctx: eframe::egui::Context) -> (Backend, Receiver<Msg>) {
        let (tx, rx) = std::sync::mpsc::channel();
        let (poke, _) = std::sync::mpsc::channel::<()>();
        let backend = Backend {
            mode,
            tx,
            ctx,
            gate: Gate::new(),
            poller: Arc::new(Mutex::new(Poller {
                handle: None,
                poke,
                generation: 0,
                last_try: None,
            })),
        };
        backend.ensure_status_poller();
        (backend, rx)
    }

    pub fn ctx_clone(&self) -> eframe::egui::Context {
        self.ctx.clone()
    }

    /// Start the status poller if it is not running: it was never started (its thread
    /// could not be), or it died. Called every frame by the window, so a dead poller
    /// comes back instead of the status quietly going stale for the rest of the run.
    /// A poller that panics reading the status survives that itself (see the loop).
    pub fn ensure_status_poller(&self) {
        let mut poller = lock(&self.poller);
        if poller.handle.as_ref().is_some_and(|h| !h.is_finished()) {
            return;
        }
        if poller
            .last_try
            .is_some_and(|t| t.elapsed() < Duration::from_secs(1))
        {
            return;
        }
        poller.last_try = Some(Instant::now());
        poller.handle = None;
        let (poke, poked) = std::sync::mpsc::channel::<()>();
        let (tx, mode, ctx) = (self.tx.clone(), self.mode.clone(), self.ctx.clone());
        let started = std::thread::Builder::new()
            .name("status".into())
            .spawn(move || {
                loop {
                    // A panic reading the status (a half-written config, a folder
                    // vanishing mid-read) skips this round, never the poller.
                    let read = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        read_status(&mode)
                    }));
                    if let Ok(status) = read {
                        if tx.send(Msg::Status(Box::new(status))).is_err() {
                            return;
                        }
                        ctx.request_repaint();
                    }
                    match poked.recv_timeout(Duration::from_secs(3)) {
                        Ok(()) | Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                        Err(_) => return,
                    }
                    // Several pokes in a row: one refresh.
                    while poked.try_recv().is_ok() {}
                }
            });
        // No thread to be had: the next frame tries again (throttled above), and
        // the window shows its loading state meanwhile instead of crashing.
        if let Ok(handle) = started {
            poller.handle = Some(handle);
            poller.poke = poke;
            poller.generation = poller.generation.wrapping_add(1);
        }
    }

    /// Run `job` on its own thread, in turn with every other job, and send what it
    /// returns. `None` is a job with nothing to say. If the thread cannot be started
    /// or the job panics, [`Msg::JobFailed`] is sent instead, so the caller's busy
    /// state always clears.
    pub fn spawn_job(&self, name: &str, job: impl FnOnce() -> Option<Msg> + Send + 'static) {
        let name = name.to_string();
        self.spawn_inner(
            name.clone(),
            Arc::new(move |why| Msg::JobFailed {
                name: name.clone(),
                why,
            }),
            move |_| job(),
        );
    }

    /// Read the status again now, restarting the poller first if it died.
    pub fn refresh(&self) {
        self.ensure_status_poller();
        let (poke, generation) = {
            let poller = lock(&self.poller);
            (poller.poke.clone(), poller.generation)
        };
        if poke.send(()).is_err() {
            // The poller is gone (its receiving end dropped with it): forget the
            // handle so the next `ensure_status_poller` starts a fresh one, and try
            // once more right away. Only if it is still that poller: another thread
            // may have started a new one already, and forgetting its handle would
            // start a second one beside it.
            {
                let mut poller = lock(&self.poller);
                if poller.generation == generation {
                    poller.handle = None;
                    poller.last_try = None;
                }
            }
            self.ensure_status_poller();
            let poke = lock(&self.poller).poke.clone();
            let _ = poke.send(());
        }
    }

    pub fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
        self.ctx.request_repaint();
    }

    /// How many user-started or machine-changing jobs are running or queued. The
    /// window refuses to close while this is above zero.
    pub fn protected_jobs(&self) -> usize {
        self.gate.protected()
    }

    /// [`Backend::spawn_job`] for the jobs in `tabs/` that send their own done-message
    /// from inside `f`. A panic or a thread that cannot start still reports, as
    /// [`Msg::JobFailed`] under `name`.
    pub(crate) fn spawn(&self, name: &str, f: impl FnOnce(&Backend) + Send + 'static) {
        let name = name.to_string();
        self.spawn_inner(
            name.clone(),
            Arc::new(move |why| Msg::JobFailed {
                name: name.clone(),
                why,
            }),
            move |b| {
                f(b);
                None
            },
        );
    }

    /// A job whose failure has a done-message of its own shape: `fallback` builds it
    /// from why the job could not report (thread start failed, or it panicked).
    pub(crate) fn spawn_msg(
        &self,
        name: &str,
        fallback: impl Fn(String) -> Msg + Send + Sync + 'static,
        job: impl FnOnce(&Backend) -> Msg + Send + 'static,
    ) {
        self.spawn_inner(name.to_string(), Arc::new(fallback), move |b| Some(job(b)));
    }

    fn spawn_inner(
        &self,
        name: String,
        fallback: Arc<dyn Fn(String) -> Msg + Send + Sync>,
        job: impl FnOnce(&Backend) -> Option<Msg> + Send + 'static,
    ) {
        let background = is_background(&name);
        let protect = self.gate.protect(background);
        let backend = self.clone();
        let gate = self.gate.clone();
        let fallback_in_thread = fallback.clone();
        let started = std::thread::Builder::new()
            .name(name.clone())
            .spawn(move || {
                let _turn = gate.acquire(background);
                // The job's own captures are its own business; the shared state it can
                // touch (the gate, the channels) is built to survive a panic in it.
                let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job(&backend)));
                // The work is over before the message goes out, so the close protection
                // lifts with the done-message, not a frame after it.
                drop(protect);
                match done {
                    Ok(Some(m)) => backend.send(m),
                    Ok(None) => {}
                    Err(payload) => backend.send(fallback_in_thread(panic_text(payload))),
                }
                backend.refresh();
            });
        if let Err(e) = started {
            // The closure (and its protect guard) was dropped with the failed start,
            // so the count is already right; only the message is still owed.
            self.send(fallback(format!("could not start the {name} job: {e}")));
        }
    }

    /// Install (or repair) PhoeCord, with a shortcut for `target` (one exact install).
    pub fn install(&self, target: Option<Target>) {
        self.spawn_msg(
            "install",
            |why| Msg::InstallDone(Err(why)),
            move |b| {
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
                Msg::InstallDone(r.map_err(|e| format!("{e:#}")))
            },
        );
    }

    /// Turn "open Discord with PhoeCord at sign-in" on (for `target`) or off, and say how it went.
    pub fn set_discord_autostart(&self, on: bool, target: Option<Target>) {
        self.spawn_msg(
            "discord-autostart",
            |why| Msg::DiscordAutostart(Err(why)),
            move |b| {
                let r = (|| -> Result<()> {
                    use phoecord_installer::discord_autostart as da;
                    let env = b.mode.env()?;
                    let sys = b.mode.system();
                    std::fs::create_dir_all(&env.data_dir)?;
                    let log = InstallLog::in_dir(&env.data_dir);
                    if on {
                        da::set_opted_out(&env, false)?;
                        match &target {
                            Some(t) => {
                                // The user asked for it just now: no "disabled" state is
                                // carried over.
                                da::enable_explicit(&env, sys.as_ref(), &log, t).map(|_| ())
                            }
                            // Nothing to start at sign-in: saying Ok would
                            // flip the switch back with no word why.
                            None => bail!("no Discord Phoenix install to open at sign-in"),
                        }
                    } else {
                        da::disable(&env, sys.as_ref(), &log)
                    }
                })();
                Msg::DiscordAutostart(r.map_err(|e| format!("{e:#}")))
            },
        );
    }

    /// Turn "Discord's own shortcuts open PhoeCord" on or off, and say how it went.
    pub fn set_discord_shortcuts(&self, on: bool) {
        self.spawn_msg(
            "discord-shortcuts",
            |why| Msg::DiscordShortcuts(Err(why)),
            move |b| {
                let r = (|| -> Result<()> {
                    use phoecord_installer::discord_shortcuts as ds;
                    let env = b.mode.env()?;
                    let sys = b.mode.system();
                    std::fs::create_dir_all(&env.data_dir)?;
                    let log = InstallLog::in_dir(&env.data_dir);
                    if on {
                        let clients = b.mode.clients();
                        let desktop = dirs::desktop_dir();
                        ds::enable(&env, sys.as_ref(), &log, &clients, desktop.as_deref())
                            .map(|_| ())
                    } else {
                        ds::disable(&env, sys.as_ref(), &log)
                    }
                })();
                Msg::DiscordShortcuts(r.map_err(|e| format!("{e:#}")))
            },
        );
    }

    pub fn uninstall(&self) {
        self.spawn_msg("uninstall", |why| Msg::UninstallDone(Err(why)), move |b| {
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
            Msg::UninstallDone(r.map(Box::new).map_err(|e| format!("{e:#}")))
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
        self.spawn_msg("launch", launch_failed, move |b| {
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
            Msg::Launched(r)
        });
    }

    /// `phoecord launch --profile <name>`, watched like any other start ([`Msg::Launched`]).
    pub fn launch_profile(&self, name: String) {
        self.spawn_msg("launch-profile", launch_failed, move |b| {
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
            Msg::Launched(r)
        });
    }
}

/// The [`Msg::Launched`] a launch job reports when it could not report for itself.
fn launch_failed(why: String) -> Msg {
    Msg::Launched(Err(Box::new(LaunchFailure {
        said: why,
        log: None,
    })))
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
        // A path that is not UTF-8 cannot ride in this argument; passing
        // an empty one would start a different install silently.
        let Some(client) = client.to_str() else {
            return Err(LaunchFailure {
                said: format!("{}: not a UTF-8 path", client.display()),
                log: None,
            });
        };
        args.extend(["--client", client]);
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
    // By full path where the system has one: a bare name is looked for
    // beside this program's exe (and on PATH) first.
    let exe: PathBuf = if cfg!(windows) {
        std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .filter(|root| root.is_absolute())
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
            .join("explorer.exe")
    } else if cfg!(target_os = "macos") {
        PathBuf::from("/usr/bin/open")
    } else {
        PathBuf::from("xdg-open")
    };
    std::process::Command::new(&exe)
        .arg(p.as_os_str())
        .spawn()
        .with_context(|| format!("opening {}", p.display()))?;
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// One window at a time
// ---------------------------------------------------------------------------------------------

/// Held for the life of the window (or the update splash): a second start of the same
/// kind, for the same data folder, finds it held and goes away instead of opening a
/// second window onto the same install, config and jobs. The update splash has its own
/// kind, so it can stand beside the window; a dry run's sandbox is its own data folder,
/// so it never blocks (or is blocked by) the real window. The lock is the operating
/// system's, on a file in the runtime/temp folder named after the data folder: it ends
/// with the process however that ends, leaves nothing in the data folder for the
/// uninstaller to trip over, and a leftover file blocks nobody.
// Held, not read, off Unix: only the Unix `Drop` below touches the file; on
// Windows holding it open is itself the lock (share mode), so it must stay.
pub struct InstanceGuard(#[cfg_attr(not(unix), allow(dead_code))] Option<std::fs::File>);

/// Take the `kind` (`"window"` or `"splash"`) guard for `data`. `None`: another start
/// holds it, even after waiting `wait` for a handover (an update relaunch starts the
/// new window before the old one exits, so the new one waits for the old one's guard
/// instead of going away). A lock that cannot even be tried (no temp folder, another
/// user's file) fails open: a window that might double is better than no window.
pub fn take_instance(data: &Path, kind: &str, wait: Duration) -> Option<InstanceGuard> {
    let file = instance_lock_file(data, kind);
    let deadline = Instant::now() + wait;
    loop {
        match open_instance_lock(&file) {
            Ok(Some(f)) => return Some(InstanceGuard(Some(f))),
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Ok(None) => return None,
            Err(_) => return Some(InstanceGuard(None)),
        }
    }
}

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        // Let go explicitly before closing: on Unix the lock belongs to the open file,
        // and a program another thread is starting holds a copy until it runs, which
        // would keep a relaunched window waiting for a guard nobody holds any more.
        #[cfg(unix)]
        if let Some(f) = &self.0 {
            use std::os::unix::io::AsRawFd;
            // SAFETY: `f` is open; LOCK_UN on its descriptor only drops our lock.
            unsafe { flock(f.as_raw_fd(), LOCK_UN) };
        }
    }
}

/// Where the guard for `data` lives: the per-user runtime folder where there is one
/// (Linux), else the temp folder (per-user on Windows and macOS). The name carries a
/// hash of the data folder's absolute path, so two installs, a portable copy and a dry
/// run each guard only themselves. FNV-1a, written out so the name is the same for
/// every build: an old and a new window during an update must meet on the same file.
fn instance_lock_file(data: &Path, kind: &str) -> PathBuf {
    let absolute = std::path::absolute(data).unwrap_or_else(|_| data.to_path_buf());
    let text = absolute.to_string_lossy();
    #[cfg(windows)]
    let text = text.to_lowercase();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.as_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let dir = dirs::runtime_dir().unwrap_or_else(std::env::temp_dir);
    dir.join(format!("phoecord-{kind}-{hash:016x}.lock"))
}

/// The lock file opened and held; `Ok(None)` when another process holds it. The same
/// mechanism as the update's apply lock (`phoecord_installer::apply_lock`), which is
/// for the updates folder and cannot be pointed at a file of our choosing.
#[cfg(windows)]
fn open_instance_lock(file: &Path) -> std::io::Result<Option<std::fs::File>> {
    use std::os::windows::fs::OpenOptionsExt;
    /// `ERROR_SHARING_VIOLATION`: another process has the file open.
    const SHARING_VIOLATION: i32 = 32;
    match std::fs::File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .open(file)
    {
        Ok(f) => Ok(Some(f)),
        Err(e) if e.raw_os_error() == Some(SHARING_VIOLATION) => Ok(None),
        Err(e) => Err(e),
    }
}

#[cfg(unix)]
const LOCK_EX: i32 = 2;
#[cfg(unix)]
const LOCK_UN: i32 = 8;
#[cfg(unix)]
const LOCK_NB: i32 = 4;

#[cfg(unix)]
unsafe extern "C" {
    fn flock(fd: i32, operation: i32) -> i32;
}

#[cfg(unix)]
fn open_instance_lock(file: &Path) -> std::io::Result<Option<std::fs::File>> {
    use std::os::unix::io::AsRawFd;
    let f = std::fs::File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(file)?;
    // SAFETY: `f` is open; a non-blocking exclusive flock on its descriptor.
    if unsafe { flock(f.as_raw_fd(), LOCK_EX | LOCK_NB) } == 0 {
        return Ok(Some(f));
    }
    let e = std::io::Error::last_os_error();
    // EWOULDBLOCK: 11 on Linux, 35 on macOS. Another process holds it.
    if matches!(e.raw_os_error(), Some(11) | Some(35)) {
        Ok(None)
    } else {
        Err(e)
    }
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

    /// Wait until `what` holds, for the gate tests: the queued threads get there
    /// on their own, this only keeps the test from racing them.
    fn wait_until(what: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !what() {
            assert!(Instant::now() < deadline, "timed out waiting");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn jobs_run_one_at_a_time_and_background_jobs_go_last() {
        let gate = Gate::new();
        let first = gate.acquire(false);
        let (tx, rx) = std::sync::mpsc::channel::<&str>();
        // The background job queues first, the user-started one after it: the
        // user-started one still goes first when the gate frees.
        for (background, name) in [(true, "background"), (false, "user")] {
            let (job_gate, tx) = (gate.clone(), tx.clone());
            std::thread::spawn(move || {
                let _turn = job_gate.acquire(background);
                tx.send(name).unwrap();
            });
            let queued = if background { 1 } else { 2 };
            wait_until(|| lock(&gate.state).waiting.len() == queued);
        }
        drop(first);
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), "user");
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(5)).unwrap(),
            "background"
        );
    }

    #[test]
    fn only_user_started_jobs_protect_the_window_from_closing() {
        let gate = Gate::new();
        assert_eq!(gate.protected(), 0);
        let held = gate.protect(false);
        assert_eq!(gate.protected(), 1);
        assert!(gate.protect(true).is_none());
        assert_eq!(gate.protected(), 1);
        drop(held);
        assert_eq!(gate.protected(), 0);
    }

    #[test]
    fn a_panicking_job_reports_job_failed_and_lifts_its_protection() {
        let t = tempfile::tempdir().unwrap();
        let (backend, rx) = Backend::start(dry(t.path()), eframe::egui::Context::default());
        backend.spawn_job("test-panic", || panic!("boom"));
        // The status poller reports too; the job's own failure is the one waited for.
        loop {
            match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
                Msg::JobFailed { name, why } => {
                    assert_eq!(name, "test-panic");
                    assert_eq!(why, "boom");
                    break;
                }
                _ => continue,
            }
        }
        assert_eq!(backend.protected_jobs(), 0);
    }

    #[test]
    fn a_dead_status_poller_is_started_again() {
        let t = tempfile::tempdir().unwrap();
        let (backend, _rx) = Backend::start(dry(t.path()), eframe::egui::Context::default());
        {
            let mut poller = lock(&backend.poller);
            poller.handle = Some(std::thread::spawn(|| {}));
            poller.last_try = None;
        }
        wait_until(|| {
            lock(&backend.poller)
                .handle
                .as_ref()
                .is_some_and(|h| h.is_finished())
        });
        backend.ensure_status_poller();
        let poller = lock(&backend.poller);
        assert!(
            poller.handle.as_ref().is_some_and(|h| !h.is_finished()),
            "a fresh poller runs"
        );
    }

    #[test]
    fn one_instance_guard_per_kind_and_data_folder() {
        let t = tempfile::tempdir().unwrap();
        let window = take_instance(t.path(), "window", Duration::ZERO).unwrap();
        // The same kind for the same folder: held, even by this process.
        assert!(take_instance(t.path(), "window", Duration::ZERO).is_none());
        // The splash stands beside the window.
        let splash = take_instance(t.path(), "splash", Duration::ZERO).unwrap();
        drop(splash);
        drop(window);
        // Let go, the next start takes it.
        assert!(take_instance(t.path(), "window", Duration::ZERO).is_some());
    }
}
