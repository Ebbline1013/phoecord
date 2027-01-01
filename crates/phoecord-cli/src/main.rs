//! `phoecord`: command line front end. Thin: every command calls library code.
//!
//! Every user-facing string comes from the `.ftl` bundles of `phoecord-i18n` through one `Localizer`.

mod check;
mod detach;
mod dev;
mod early_access;
mod help;
#[cfg(unix)]
mod linux_launch;
mod log;
mod phoenix_release;
mod profiles;
mod signatures;
mod sigs;
mod theme;
mod timing;
mod upgrade;
mod verbose_log;

use anyhow::{Context, Result};
use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};
use phoecord_core::biometric::Outcome as VerifyOutcome;
use phoecord_i18n::{Args, Localizer, Resolved, is_yes, resolve_language};
use phoecord_installer::log::Step;
use phoecord_installer::portable_phoenix_dir;
use phoecord_installer::shortcut::Outcome;
use phoecord_installer::uninstall::Kept;
use phoecord_transport::config::{Config, Paths, PhoenixRelease};
use std::path::Path;

/// Help texts are set at run time by `help::localize`: clap wants `&'static str` here.
#[derive(Parser)]
#[command(
    name = "phoecord",
    version,
    disable_help_flag = true,
    disable_version_flag = true,
    disable_help_subcommand = true
)]
struct Cli {
    #[arg(long, global = true, value_name = "CODE")]
    lang: Option<String>,
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

/// The Discord channel `--channel` accepts: Phoenix, the only client PhoeCord starts.
#[derive(Clone, Copy, clap::ValueEnum)]
enum ChannelArg {
    Phoenix,
}

impl From<ChannelArg> for phoecord_installer::Channel {
    fn from(c: ChannelArg) -> Self {
        match c {
            ChannelArg::Phoenix => Self::Phoenix,
        }
    }
}

/// `--release`: the Phoenix release to follow (2.4.31).
#[derive(Clone, Copy, clap::ValueEnum)]
enum ReleaseArg {
    Stable,
    Canary,
}

impl From<ReleaseArg> for PhoenixRelease {
    fn from(r: ReleaseArg) -> Self {
        match r {
            ReleaseArg::Stable => Self::Stable,
            ReleaseArg::Canary => Self::Canary,
        }
    }
}

/// `on` or `off`.
#[derive(Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
enum OnOff {
    On,
    Off,
}

#[derive(Subcommand)]
enum AutostartCmd {
    /// Open Discord through PhoeCord at startup instead of Discord's own start-up entry (Windows).
    Discord {
        #[arg(value_enum)]
        state: OnOff,
    },
}

#[derive(Subcommand)]
enum ShortcutsCmd {
    /// Make Discord's own Start menu, desktop and taskbar shortcuts start it through PhoeCord
    /// (Windows).
    Discord {
        #[arg(value_enum)]
        state: OnOff,
    },
}

#[derive(Subcommand)]
enum PhoenixCmd {
    /// Installs Discord Phoenix on a PC that does not have it, with shortcuts through PhoeCord.
    Install {
        #[arg(long, value_enum, hide_possible_values = true)]
        release: Option<ReleaseArg>,
        #[arg(long)]
        accept_terms: bool,
        /// Print `progress: <stage> <percent>` lines (not localized) instead of the human
        /// download line, and exit with 10 (network), 11 (bad package), 12 (disk) on failure.
        #[arg(long)]
        progress: bool,
    },
}

/// What `launch` was asked to start: Discord Phoenix, and how.
struct Launch {
    channel: Option<phoecord_installer::Channel>,
    /// `--also-inject`; empty: `[phoenix] also_inject` from the config.
    also_inject: Vec<std::path::PathBuf>,
    /// `--gate-only` (`Some(true)`) or `--full` (`Some(false)`); `None`: `[phoenix] gate_only`.
    gate_only: Option<bool>,
    /// `--build`: `latest`, `installed` or a version kept beside it; `None`: `[phoenix] build`.
    build: Option<String>,
    /// `--release`; `None`: `[phoenix] release`.
    release: Option<PhoenixRelease>,
    /// `--client`: the client in this folder (PhoeCord's own Phoenix install next to the
    /// early-access one, or a build kept beside it); `None`: the first Phoenix found. A folder
    /// that holds no such client is an error, never another client.
    client: Option<std::path::PathBuf>,
    /// The folder a restarted client was picked by ([`ENV_CLIENT`]): unlike `--client`, one that
    /// is gone (Discord replaced an early-access build) falls back to the first Phoenix found.
    restart_client: Option<std::path::PathBuf>,
    /// `--dry-run`: every step up to starting the client, then stop (times the start).
    dry_run: bool,
    /// `--minimized`: Discord Phoenix starts without its window (`--start-minimized`), as at a
    /// sign-in with Discord's "Start minimized" on.
    minimized: bool,
}

/// The folder a launch's client was picked by (`--client`), passed to the client so Phoenix's own
/// restart (`phoecord launch --channel phoenix --after-exit`) picks the same one again.
const ENV_CLIENT: &str = "PHOECORD_CLIENT";

/// `phoecord profiles add|remove`: a second Discord Phoenix with its own account.
#[derive(Subcommand)]
enum ProfilesCmd {
    /// Make a profile and its shortcut; it starts signed out.
    Add {
        #[arg(value_name = "NAME")]
        name: String,
    },
    /// Delete a profile, its sign-in and settings included.
    Remove {
        #[arg(value_name = "NAME")]
        name: String,
        /// Delete without asking.
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand)]
enum Cmd {
    Launch {
        #[arg(long, value_enum, hide_possible_values = true)]
        channel: Option<ChannelArg>,
        /// Another DLL to load into Discord Phoenix after PhoeCord's loader (repeat for more), for
        /// a mod you run alongside, such as another mod's phoenix.dll. Replaces `[phoenix] also_inject`.
        #[arg(long, value_name = "DLL")]
        also_inject: Vec<std::path::PathBuf>,
        /// Start Discord Phoenix with the access gate's bypass only: no other hook.
        #[arg(long, conflicts_with = "full")]
        gate_only: bool,
        /// Start Discord Phoenix with every hook even on a build PhoeCord has no table for.
        #[arg(long)]
        full: bool,
        /// Which Discord Phoenix build to start: `latest`, `installed`, or a version kept beside it.
        #[arg(long, value_name = "VERSION")]
        build: Option<String>,
        /// Which Discord Phoenix release to follow: stable or canary.
        #[arg(long, value_enum, hide_possible_values = true)]
        release: Option<ReleaseArg>,
        /// Start the Discord of a profile (`phoecord profiles add <name>`): its own account
        /// and data, beside the main one.
        #[arg(long, value_name = "NAME", conflicts_with = "client")]
        profile: Option<String>,
        /// First wait for this process to end: how the loader restarts the client it is in.
        #[arg(long, value_name = "PID", hide = true)]
        after_exit: Option<std::num::NonZeroU32>,
        /// The client in this folder, when there are several Phoenix installs (PhoeCord's own
        /// next to the one ordinary Discord installs).
        #[arg(long, value_name = "DIR", hide = true)]
        client: Option<std::path::PathBuf>,
        /// Do everything up to starting the client, log how long each step took, and stop.
        #[arg(long, hide = true)]
        dry_run: bool,
        /// Start Discord Phoenix without its window (what the startup entry passes when Discord's
        /// own "Start minimized" is on).
        #[arg(long, hide = true)]
        minimized: bool,
    },
    Setup {
        #[arg(long)]
        accept_terms: bool,
        /// Do not open Discord through PhoeCord at startup (Windows).
        #[arg(long)]
        no_discord_autostart: bool,
    },
    /// Start-up entries PhoeCord manages.
    Autostart {
        #[command(subcommand)]
        cmd: AutostartCmd,
    },
    /// Shortcuts of Discord's own that PhoeCord manages.
    Shortcuts {
        #[command(subcommand)]
        cmd: ShortcutsCmd,
    },
    /// Discord Phoenix on this PC.
    Phoenix {
        #[command(subcommand)]
        cmd: PhoenixCmd,
    },
    /// Downloads the newest build of a Phoenix release for the next start; `launch` runs it.
    #[command(hide = true)]
    PhoenixUpdate {
        #[arg(long, value_enum)]
        release: Option<ReleaseArg>,
    },
    /// Starts the launch that handed over to a PhoeCord update again (the setup runs it).
    #[command(hide = true)]
    ResumeLaunch,
    /// Reads Discord Phoenix ahead of its next start, in the background: the given exes, else the
    /// ones the next start may open.
    #[command(hide = true)]
    WarmClient {
        exe: Vec<std::path::PathBuf>,
    },
    /// Profiles: a second Discord Phoenix with its own account.
    Profiles {
        #[command(subcommand)]
        cmd: Option<ProfilesCmd>,
    },
    Uninstall,
    Stop,
    Upgrade,
    Log {
        #[arg(short, default_value_t = std::num::NonZeroUsize::new(20).unwrap())]
        n: std::num::NonZeroUsize,
    },
    Check {
        exe: std::path::PathBuf,
        #[arg(long, value_name = "DIR", default_value = "signatures")]
        signatures: std::path::PathBuf,
        #[arg(long)]
        no_addresses: bool,
    },
    Sigs {
        exe: std::path::PathBuf,
        #[arg(long)]
        no_addresses: bool,
    },
    Paths,
    Signatures {
        #[command(subcommand)]
        cmd: signatures::SignaturesCmd,
    },
    Theme {
        #[command(subcommand)]
        cmd: theme::ThemeCmd,
    },
    Dev {
        #[command(subcommand)]
        cmd: dev::DevCmd,
    },
}

/// A message with `{ $name }` variables, from `(name, value)` pairs.
fn tf(l: &Localizer, key: &str, vars: &[(&str, &str)]) -> String {
    let mut a = Args::new();
    for (k, v) in vars {
        a.set(*k, v.to_string());
    }
    l.t_args(key, &a)
}

/// Every client discovery finds, PhoeCord's own Phoenix install included: it lives outside
/// the default folders and the config's old `clients` list named it, so discovery is told
/// its folder here instead.
pub(crate) fn discover_clients() -> Vec<phoecord_installer::discover::Client> {
    let own = own_phoenix_dir().into_iter().collect::<Vec<_>>();
    phoecord_installer::discover::discover_with(&own)
}

/// PhoeCord's own Phoenix install folder, where `phoecord phoenix install` puts it.
fn own_phoenix_dir() -> Option<std::path::PathBuf> {
    let local = if cfg!(windows) {
        phoecord_core::portable::phoenix_local_app_data().map(std::path::PathBuf::from)
    } else if cfg!(target_os = "linux") {
        dirs::data_local_dir()
    } else {
        None
    }?;
    Some(phoecord_installer::discover::own_phoenix_dir(&local))
}

/// No console window for a child on Windows; nothing elsewhere.
pub(crate) fn hide_console(cmd: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

/// A command for `exe` that opens no console window of its own.
pub(crate) fn hidden_command(exe: std::path::PathBuf) -> std::process::Command {
    let mut cmd = std::process::Command::new(exe);
    hide_console(&mut cmd);
    cmd
}

/// The console's messages (`PHOECORD_LOG`, else info), and the log file with verbose logs on.
fn init_logs(data: &std::path::Path) {
    use tracing_subscriber::Layer;
    use tracing_subscriber::layer::SubscriberExt;
    use tracing_subscriber::util::SubscriberInitExt;
    let console = tracing_subscriber::fmt::layer()
        .with_target(false)
        .with_filter(
            tracing_subscriber::EnvFilter::try_from_env("PHOECORD_LOG")
                .unwrap_or_else(|_| "phoecord=info".into()),
        );
    let switch = verbose_log::Switch::new(data);
    let dir = data.to_path_buf();
    let file = tracing_subscriber::fmt::layer()
        .with_ansi(false)
        .with_writer(move || verbose_log::writer(&dir))
        .with_filter(tracing_subscriber::filter::dynamic_filter_fn(
            move |meta, _| verbose_log::wanted(meta) && switch.on(),
        ));
    // Portable mode: `<data>\portable.log` always gets PhoeCord's info messages, whatever the
    // switches say, written from the first line on (a launch that hangs still leaves it).
    let portable_dir = data.to_path_buf();
    let portable_file = phoecord_core::portable::current().map(|_| {
        tracing_subscriber::fmt::layer()
            .with_ansi(false)
            .with_target(false)
            .with_writer(move || verbose_log::portable_writer(&portable_dir))
            .with_filter(tracing_subscriber::filter::dynamic_filter_fn(|meta, _| {
                meta.target().starts_with("phoecord") && *meta.level() <= tracing::Level::INFO
            }))
    });
    tracing_subscriber::registry()
        .with(console)
        .with(file)
        .with(portable_file)
        .init();
    if phoecord_core::portable::current().is_some() {
        tracing::info!(
            "portable log: phoecord {} pid {} exe {} args {:?}",
            env!("CARGO_PKG_VERSION"),
            std::process::id(),
            std::env::current_exe()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
            std::env::args_os()
                .skip(1)
                .map(|a| a.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        );
        std::panic::set_hook(Box::new(|info| {
            tracing::error!("portable: panic: {info}");
        }));
    }
    if phoecord_core::verbose::is_on(data) {
        tracing::info!(
            "verbose logs on: phoecord {} ({} {}), pid {}",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            std::process::id()
        );
    }
}

fn main() {
    timing::begin();
    let raw: Vec<String> = std::env::args_os()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    // Before anything reads a path or starts a thread: `--profile` moves them all.
    profiles::enter(&raw);
    let paths = Paths::resolve();
    init_logs(&paths.data);
    // The language is needed before clap runs, so that `--help` is already translated.
    let resolved = language(&paths, help::lang_from_args(&raw).as_deref());
    let l10n = Localizer::new(&resolved.lang);
    for w in &resolved.warnings {
        eprintln!("{}: {w}", l10n.t("cli-warning-prefix"));
    }
    let matches = help::localize(Cli::command(), &l10n).get_matches();
    let cli = Cli::from_arg_matches(&matches).unwrap_or_else(|e| e.exit());
    // Whether nobody sees what a failed start prints; asked before the command runs.
    let unseen = matches!(cli.cmd, Some(Cmd::Launch { .. })) && detach::is_hidden_copy();
    let log = paths.data.join("phoecord.log");
    if let Err(e) = dispatch(cli, paths, &resolved, &l10n) {
        if phoecord_core::portable::current().is_some() {
            tracing::error!("portable: stopped with an error: {e:#}");
            portable_error_box(&describe_error(&e, &l10n), &l10n);
        } else if unseen {
            let log = tf(
                &l10n,
                "cli-start-failed-log",
                &[("path", &log.display().to_string())],
            );
            message_box(
                "PhoeCord",
                &format!("{}\n\n{log}", describe_error(&e, &l10n)),
                true,
            );
        }
        eprintln!(
            "{}: {}",
            l10n.t("cli-error-prefix"),
            describe_error(&e, &l10n)
        );
        std::process::exit(1);
    }
}

/// Portable mode: a launch that fails says so in a window (there is no console to read), and
/// where the log is. Never shown for the commands that ran in a terminal.
#[cfg(windows)]
fn portable_notice(text: &str) {
    notice_box(text, false);
}

#[cfg(not(windows))]
fn portable_notice(_: &str) {}

#[cfg(windows)]
fn portable_error_box(text: &str, l10n: &Localizer) {
    notice_box(
        &format!("{text}\n\n{}", l10n.t("cli-portable-log-hint")),
        true,
    );
}

#[cfg(windows)]
fn notice_box(text: &str, error: bool) {
    // A terminal reads the error itself; a window is only for a process nobody watches.
    if error && std::env::var_os(detach::ENV).is_none() {
        return;
    }
    message_box("PhoeCord Portable", text, error);
}

/// A plain message box; returns when it is closed.
#[cfg(windows)]
fn message_box(title: &str, body: &str, error: bool) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MB_ICONERROR, MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, MessageBoxW,
    };
    let wide = |s: &str| {
        s.encode_utf16()
            .chain(std::iter::once(0))
            .collect::<Vec<u16>>()
    };
    let (b, t) = (wide(body), wide(title));
    // SAFETY: both buffers are NUL-terminated and live for the call; no owner window.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            b.as_ptr(),
            t.as_ptr(),
            MB_OK
                | if error {
                    MB_ICONERROR
                } else {
                    MB_ICONINFORMATION
                }
                | MB_SETFOREGROUND,
        );
    }
}

#[cfg(not(windows))]
fn portable_error_box(_: &str, _: &Localizer) {}

#[cfg(not(windows))]
fn message_box(_: &str, _: &str, _: bool) {}

/// The error chain as one line; a few known errors get their localized text.
fn describe_error(e: &anyhow::Error, l10n: &Localizer) -> String {
    if let Some(c) = e.downcast_ref::<phoecord_installer::launch::ChooseError>() {
        use phoecord_installer::launch::ChooseError;
        return match c {
            ChooseError::NotInstalled(phoecord_installer::Channel::Phoenix) => {
                l10n.t("cli-err-phoenix-not-installed")
            }
        };
    }
    if let Some(b) = e.downcast_ref::<phoecord_installer::launch::BuildError>() {
        use phoecord_installer::launch::BuildError;
        return match b {
            BuildError::Missing { version, kept } => tf(
                l10n,
                "cli-err-phoenix-build-missing",
                &[("version", version), ("builds", &kept.join(", "))],
            ),
            BuildError::NoClient(dir) => tf(
                l10n,
                "cli-err-phoenix-client-missing",
                &[("dir", &dir.display().to_string())],
            ),
            BuildError::Conflict { client, build } => tf(
                l10n,
                "cli-err-phoenix-build-conflict",
                &[("client", client), ("build", build)],
            ),
        };
    }
    if e.downcast_ref::<phoecord_installer::launch::NoDiscord>()
        .is_some()
    {
        let key = if cfg!(windows) {
            "cli-err-no-discord-windows"
        } else if cfg!(target_os = "macos") {
            "cli-err-no-discord-macos"
        } else {
            "cli-err-no-discord-linux"
        };
        return l10n.t(key);
    }
    format!("{e:#}")
}

fn dispatch(cli: Cli, paths: Paths, resolved: &Resolved, l10n: &Localizer) -> Result<()> {
    // No subcommand: say what this is and start nothing. Autostart, shortcuts and the installer
    // window all pass `launch` explicitly, so this is only someone opening the program.
    let Some(cmd) = cli.cmd else {
        println!("{}", l10n.t("cli-intro").trim_end());
        // PhoeCord Portable: the program in `app\` was double-clicked. Its window would close at
        // once with nothing started; say what to open instead.
        if phoecord_core::portable::current().is_some() && detach::opened_by_double_click() {
            tracing::info!("portable: started with no command (a double click); nothing to do");
            portable_notice(&l10n.t("cli-portable-engine-notice"));
        }
        return Ok(());
    };
    // A shortcut, autostart or double click gives `launch` a console window of their own:
    // it starts again without one (`detach`).
    if matches!(cmd, Cmd::Launch { .. } | Cmd::ResumeLaunch) && detach::relaunch_hidden(&paths.data)
    {
        return Ok(());
    }
    if matches!(cmd, Cmd::Launch { .. }) {
        timing::report_handover();
        timing::step("start (language, command line)");
    }
    match cmd {
        Cmd::Launch {
            channel,
            also_inject,
            gate_only,
            full,
            build,
            release,
            profile,
            after_exit,
            client,
            dry_run,
            minimized,
        } => {
            if let Some(name) = &profile {
                profiles::check_entered(name, l10n)?;
            }
            if let Some(pid) = after_exit {
                wait_for_old_client(pid.get());
            }
            let launch = Launch {
                // A profile is a Discord Phoenix.
                channel: channel.map(Into::into).or_else(|| {
                    phoecord_core::profile::current().map(|_| phoecord_installer::Channel::Phoenix)
                }),
                also_inject,
                gate_only: match (gate_only, full) {
                    (true, _) => Some(true),
                    (_, true) => Some(false),
                    _ => None,
                },
                build,
                release: release.map(Into::into),
                // A restart of a client picked by its folder comes back to that folder.
                restart_client: client
                    .is_none()
                    .then(|| std::env::var_os(ENV_CLIENT).map(Into::into))
                    .flatten(),
                client,
                dry_run,
                minimized,
            };
            let splash_paths = Paths {
                config: paths.config.clone(),
                data: paths.data.clone(),
            };
            let r = launch_client(paths, launch, l10n);
            // However the launch ended (a client that did not start too), the update splash goes.
            upgrade::splash_done(&splash_paths);
            r
        }
        Cmd::Setup {
            accept_terms,
            no_discord_autostart,
        } => setup(
            &paths,
            l10n,
            &resolved.lang,
            accept_terms,
            no_discord_autostart,
        ),
        Cmd::Autostart {
            cmd: AutostartCmd::Discord { state },
        } => autostart_discord(&paths, l10n, state == OnOff::On),
        Cmd::Shortcuts {
            cmd: ShortcutsCmd::Discord { state },
        } => shortcuts_discord(&paths, l10n, state == OnOff::On),
        Cmd::Phoenix {
            cmd:
                PhoenixCmd::Install {
                    release,
                    accept_terms,
                    progress,
                },
        } => {
            ask_terms(l10n, &resolved.lang, accept_terms)?;
            let done =
                phoenix_release::install_command(&paths, release.map(Into::into), l10n, progress);
            if let Err(e) = &done {
                // The exit code is part of the contract of `phoenix install` (RUNBOOK).
                eprintln!(
                    "{}: {}",
                    l10n.t("cli-error-prefix"),
                    describe_error(e, l10n)
                );
                std::process::exit(phoenix_release::install_exit_code(e));
            }
            done
        }
        Cmd::PhoenixUpdate { release } => {
            phoenix_release::update_command(&paths, release.map(Into::into), l10n)
        }
        Cmd::ResumeLaunch => upgrade::resume_launch(&paths, l10n),
        Cmd::WarmClient { exe } => {
            std::process::exit(warm_client(&paths, exe).exit_code());
        }
        Cmd::Profiles { cmd: None } => profiles::list(l10n),
        Cmd::Profiles {
            cmd: Some(ProfilesCmd::Add { name }),
        } => profiles::add(&name, l10n),
        Cmd::Profiles {
            cmd: Some(ProfilesCmd::Remove { name, yes }),
        } => profiles::remove(&name, yes, l10n),
        Cmd::Uninstall => uninstall(l10n),
        Cmd::Stop => upgrade::stop(l10n),
        Cmd::Upgrade => upgrade::run(&paths, l10n),
        Cmd::Log { n } => log::run(&paths, n.get(), l10n),
        Cmd::Dev { cmd } => dev::run(cmd, l10n),
        Cmd::Signatures { cmd } => signatures::run(cmd, l10n),
        Cmd::Theme { cmd } => theme::run(cmd, &paths, l10n),
        Cmd::Check {
            exe,
            signatures,
            no_addresses,
        } => check::run(&exe, &signatures, !no_addresses, l10n),
        Cmd::Sigs { exe, no_addresses } => sigs::run(&exe, !no_addresses, l10n),
        Cmd::Paths => {
            println!(
                "{}",
                paths_line(
                    l10n,
                    "cli-paths-config",
                    &paths.config.display().to_string()
                )
            );
            // Phoenix is a Windows client: elsewhere its line would only show a Windows path.
            if cfg!(windows) {
                println!("{}", phoenix_line(l10n, &discover_clients()));
            }
            let source = l10n.t(&format!("lang-source-{}", resolved.source.id()));
            println!(
                "{}",
                paths_line(
                    l10n,
                    "cli-paths-language",
                    &format!("{} ({source})", l10n.language())
                )
            );
            Ok(())
        }
    }
}

/// The `phoecord paths` line for Desktop Phoenix: its install folder and build, or that it was
/// not found.
fn phoenix_line(l10n: &Localizer, clients: &[phoecord_installer::discover::Client]) -> String {
    let value = match clients
        .iter()
        .find(|c| c.channel == phoecord_installer::Channel::Phoenix)
    {
        Some(c) => match &c.version {
            Some(v) => format!("{} ({v})", c.root.display()),
            None => c.root.display().to_string(),
        },
        // Portable mode looks in its own folder only: say which.
        None => match phoecord_core::portable::current() {
            Some(p) => tf(
                l10n,
                "cli-paths-phoenix-missing-in",
                &[(
                    "path",
                    &phoecord_installer::discover::own_phoenix_dir(&p.phoenix_local())
                        .display()
                        .to_string(),
                )],
            ),
            None => l10n.t("cli-paths-phoenix-missing"),
        },
    };
    paths_line(l10n, "cli-paths-phoenix", &value)
}

/// The labels of `phoecord paths`.
const PATHS_LABELS: [&str; 3] = [
    "cli-paths-config",
    "cli-paths-phoenix",
    "cli-paths-language",
];

/// One line of `phoecord paths`: the label `key`, then `value`, in one column for every label.
fn paths_line(l10n: &Localizer, key: &str, value: &str) -> String {
    let longest = PATHS_LABELS.iter().map(|k| l10n.t(k).chars().count()).max();
    let label = l10n.t(key);
    // Ten columns at least, as before.
    let pad = (longest.unwrap_or(0) + 1).max(10) - label.chars().count();
    format!("{label}{}{value}", " ".repeat(pad))
}

/// `--lang`, then `language` in config.toml (read without creating the file), then the OS.
fn language(paths: &Paths, flag: Option<&str>) -> Resolved {
    let cfg = if paths.config.exists() {
        Config::load(&paths.config).ok().and_then(|c| {
            c.effective_language(phoecord_i18n::detect_os_language().as_deref())
                .map(str::to_string)
        })
    } else {
        None
    };
    resolve_language(
        flag,
        cfg.as_deref(),
        phoecord_i18n::detect_os_language().as_deref(),
    )
}

/// With "open Discord with PhoeCord at sign-in" on, take Discord's own Run value away again when
/// Discord wrote it back (it does when its own "Open Discord" setting is on). Never fails the caller.
fn reconcile_discord_autostart() {
    let Ok(env) = phoecord_installer::system::Env::system() else {
        return;
    };
    match phoecord_installer::discord_autostart::enforce(
        &env,
        &phoecord_installer::system::RealSystem,
    ) {
        Ok(removed) if !removed.is_empty() => tracing::info!(
            "Discord's own start-up entries taken away again: {}",
            removed.join(", ")
        ),
        Ok(_) => {}
        Err(e) => tracing::warn!("Discord start-up entries: {e:#}"),
    }
}

/// Whether the fingerprint lock asks on this launch: the setting is on and the client
/// would really start.
fn fingerprint_gate_needed(lock: bool, dry_run: bool) -> bool {
    lock && !dry_run
}

/// The fingerprint lock (`[phoenix] fingerprint_lock`): the OS verifies the person at
/// the keyboard, and anything but a pass is an error that starts nothing. `verify` is
/// given so the gate's shape can be tested without a reader.
fn fingerprint_gate(
    cfg: &Config,
    dry_run: bool,
    l10n: &Localizer,
    verify: impl Fn(&str) -> VerifyOutcome,
) -> Result<()> {
    if !fingerprint_gate_needed(cfg.phoenix.fingerprint_lock, dry_run) {
        return Ok(());
    }
    match verify(&l10n.t("cli-fingerprint-reason")) {
        VerifyOutcome::Verified => Ok(()),
        VerifyOutcome::Cancelled => anyhow::bail!(l10n.t("cli-fingerprint-cancelled")),
        VerifyOutcome::Unavailable(why) => {
            anyhow::bail!(tf(l10n, "cli-fingerprint-unavailable", &[("why", &why)]))
        }
        VerifyOutcome::Failed(why) => {
            anyhow::bail!(tf(l10n, "cli-fingerprint-failed", &[("why", &why)]))
        }
    }
}

/// `phoecord launch`: start Discord Phoenix with PhoeCord's loader in it, in-process.
/// There is no proxy and no other client: the loader does the themes and the settings
/// page inside Phoenix, and this process only starts it (and, in portable mode, stays
/// until it ends to take back the folder it made on the PC).
fn launch_client(paths: Paths, l: Launch, l10n: &Localizer) -> Result<()> {
    // Once per start, first in the log: whether this run keeps everything in its folder.
    if let Some(portable) = phoecord_core::portable::current() {
        println!("{}", portable.log_line());
    }
    // Looked at again once the client runs (`upgrade::spawn_launch_check`), never before it.
    let check_paths = Paths {
        config: paths.config.clone(),
        data: paths.data.clone(),
    };
    {
        let env: Vec<(String, String)> = std::env::var(ENV_CLIENT)
            .ok()
            .map(|v| (ENV_CLIENT.to_string(), v))
            .into_iter()
            .collect();
        if !l.dry_run && upgrade::at_launch_start(&paths, l10n, env) {
            return Ok(());
        }
        timing::step("PhoeCord update: apply a ready download");
    }
    // A profile leaves what the main PhoeCord keeps in order (start-up entries, shortcuts,
    // updates) to it.
    let profile = phoecord_core::profile::current();
    let cfg = if profile.is_some() {
        profiles::config(&paths)?
    } else {
        reconcile_discord_autostart();
        timing::step("Discord autostart entries");
        let cfg = Config::load_or_init(&paths.config)?;
        early_access::startup(&cfg);
        timing::step("config and early-access shortcuts");
        reconcile_discord_shortcuts();
        timing::step("Discord's own shortcuts");
        cfg
    };
    let portable = phoecord_core::portable::current().is_some();
    // Pick the client before anything starts: a wrong or missing choice must change nothing.
    let start = client_start(&l, &cfg, &paths, l10n)?;
    timing::step("client chosen");
    if l.dry_run {
        tracing::info!("dry run: the client would start now");
        return Ok(());
    }
    // The fingerprint lock, after the update hand-off above (so an update asks once, in
    // the new build) and before anything of Phoenix exists: a refusal starts nothing.
    fingerprint_gate(&cfg, l.dry_run, l10n, phoecord_core::biometric::verify)?;
    timing::step("fingerprint lock");
    let dir_guard = begin_phoenix_dir(portable, &paths);
    match start {
        ClientStart::Injected(s) => {
            let r = start_injected(&s, l10n);
            timing::step("client started");
            upgrade::splash_done(&check_paths);
            let _ = upgrade::spawn_launch_check(&check_paths).join();
            // Portable: this process stays until the client is gone, to take back the
            // folder the client made on the PC (M9).
            if portable && let Ok(pid) = r {
                let exited = wait_exit(pid);
                if let Some(g) = dir_guard
                    && exited.is_ok()
                {
                    end_phoenix_dir(g);
                }
                return Ok(());
            }
            r.map(drop)
        }
        ClientStart::Command(mut cmd) => {
            tracing::info!(
                "{}",
                tf(
                    l10n,
                    "cli-starting",
                    &[("program", &format!("{:?}", cmd.get_program()))]
                )
            );
            let mut child = cmd
                .spawn()
                .with_context(|| l10n.t("cli-err-start-discord"))?;
            timing::step("client started (without the loader)");
            upgrade::splash_done(&check_paths);
            let _ = upgrade::spawn_launch_check(&check_paths).join();
            if portable {
                let exited = child.wait();
                if let Some(g) = dir_guard
                    && exited.is_ok()
                {
                    end_phoenix_dir(g);
                }
            }
            Ok(())
        }
    }
}

/// `--after-exit`: returns once the client that asked for the restart is gone. One that is
/// already gone cannot be waited for, which is the same thing.
fn wait_for_old_client(pid: u32) {
    if let Err(e) = wait_exit(pid) {
        tracing::debug!("not waiting for process {pid}: {e:#}");
    }
    timing::step("restart: old client gone");
}

/// Portable (M9): notes whether the PC's `%LOCALAPPDATA%\DiscordPhoenix` exists before the client
/// starts; `Some` only when it does not and the client may create it.
fn begin_phoenix_dir(portable: bool, paths: &Paths) -> Option<portable_phoenix_dir::Guard> {
    let real = portable_phoenix_dir::real_dir()?;
    match portable_phoenix_dir::Guard::begin(portable, &real, &paths.data) {
        Ok(g) => g,
        Err(e) => {
            tracing::warn!("portable: cannot watch {}: {e:#}", real.display());
            None
        }
    }
}

/// The client is gone: delete the folder it made (M9).
fn end_phoenix_dir(guard: portable_phoenix_dir::Guard) {
    match guard.end() {
        Ok(true) => {
            tracing::info!("portable: removed %LOCALAPPDATA%\\DiscordPhoenix the client created")
        }
        Ok(false) => {}
        Err(e) => tracing::warn!("portable: could not remove DiscordPhoenix: {e:#}"),
    }
}

/// Blocks until the Phoenix process `pid` ends: through its handle on Windows, as our child or
/// through `/proc` on Linux.
fn wait_exit(pid: u32) -> Result<u32> {
    #[cfg(unix)]
    return linux_launch::wait_exit(pid);
    #[cfg(not(unix))]
    phoecord_installer::phoenix::wait_exit(pid)
}

/// How `launch` starts Discord Phoenix. On macOS every start is a `Command` until the loader
/// goes in (P.89).
#[cfg_attr(target_os = "macos", allow(dead_code))]
enum ClientStart {
    /// Phoenix with the loader injected (or preloaded), in-process.
    Injected(phoecord_installer::phoenix::Injected),
    /// Phoenix plainly, without the loader (none was found to inject).
    Command(std::process::Command),
}

/// The client `launch` starts: Discord Phoenix, in-process. In portable mode
/// (`phoecord_core::portable`) the start also gets the portable folders in its environment.
fn client_start(l: &Launch, cfg: &Config, paths: &Paths, l10n: &Localizer) -> Result<ClientStart> {
    let mut start = client_start_for(l, cfg, paths, l10n)?;
    if let Some(portable) = phoecord_core::portable::current() {
        add_env(&mut start, portable_env(portable, paths));
    }
    Ok(start)
}

/// The variables a portable start gets (`Portable::child_env`, and the PC's own values of what it
/// replaces, `Portable::pc_env`), and the folders they name, made.
fn portable_env(
    portable: &phoecord_core::portable::Portable,
    paths: &Paths,
) -> Vec<(String, String)> {
    if let Err(e) = portable.create_dirs() {
        tracing::warn!("portable: cannot create the data folders: {e}");
    }
    // The folders need not be UTF-8 (`Portable::child_env`); what the client's
    // environment carries is the lossy spelling, as before.
    let mut vars: Vec<(String, String)> = portable
        .child_env(&paths.config, &paths.data)
        .into_iter()
        .map(|(name, value)| (name, value.to_string_lossy().into_owned()))
        .collect();
    vars.extend(
        portable
            .pc_env(|name| std::env::var_os(name))
            .into_iter()
            .map(|(name, value)| (name, value.to_string_lossy().into_owned())),
    );
    for (name, value) in &vars {
        println!("portable: client gets {name}={value}");
    }
    vars
}

/// The client's own switches a Phoenix start gets from this launch and the config.
fn phoenix_args(l: &Launch, cfg: &Config) -> Vec<String> {
    let mut args = Vec::new();
    if l.minimized {
        args.push(phoecord_installer::discord_autostart::START_MINIMIZED.to_string());
    }
    // `[phoenix] no_tray`: Discord's own tray icon stays away (the client's `--no-tray`).
    if cfg.phoenix.no_tray {
        args.push(NO_TRAY.to_string());
    }
    args
}

/// The client's switch that starts it without its tray icon.
const NO_TRAY: &str = "--no-tray";

/// Adds `args` to the client's own arguments (a Phoenix start: a plain command ends with them, as
/// `open --args` on macOS wants).
fn add_args(start: &mut ClientStart, args: &[String]) {
    match start {
        ClientStart::Injected(s) => s.args.extend_from_slice(args),
        ClientStart::Command(cmd) => {
            cmd.args(args);
        }
    }
}

/// Sets `vars` over the environment `start` runs with.
fn add_env(start: &mut ClientStart, vars: Vec<(String, String)>) {
    match start {
        ClientStart::Injected(s) => s.env.extend(vars),
        ClientStart::Command(cmd) => {
            cmd.envs(vars);
        }
    }
}

fn client_start_for(
    l: &Launch,
    cfg: &Config,
    paths: &Paths,
    l10n: &Localizer,
) -> Result<ClientStart> {
    use phoecord_installer::Channel;
    use phoecord_installer::discover::is_early_access;
    use phoecord_installer::launch::choose_in;
    let clients = discover_clients();
    // Ordinary Discord switched to Phoenix in its settings: its own shortcut starts Phoenix, and
    // so does PhoeCord, never Electron behind the user's back. An explicit folder or build is
    // started exactly, or not at all (2.4.32: `--build` of a Canary kept beside PhoeCord's
    // install started the early-access Stable instead), so the switched client is only the
    // fallback of a plain `launch`.
    let switched = (l.client.is_none() && l.build.is_none() && l.restart_client.is_none())
        .then(|| phoecord_installer::launch::choose(&clients, l.channel).ok())
        .flatten()
        .and_then(|c| early_access::stable_runs_phoenix(&c, l10n));
    let requested = phoecord_installer::launch::phoenix_requested(
        &clients,
        l.client.as_deref(),
        l.build.as_deref(),
    )?;
    let build = requested
        .as_ref()
        .map_or(l.build.clone(), |r| r.build.clone());
    let want = Some(Channel::Phoenix);
    let mut client = match (switched, requested) {
        (Some(c), _) => c,
        (None, Some(r)) => r.client,
        (None, None) => choose_in(&clients, want, l.restart_client.as_deref())?,
    };
    if is_early_access(&client) {
        let start = early_access_start(l, cfg, &client, paths, l10n)?;
        return Ok(keep_picked(start, l, cfg, &client.root));
    }
    if apply_staged_build(&paths.data, &client.root, l10n) {
        // The executable may have a new name or version: find it again.
        let clients = discover_clients();
        client = choose_in(&clients, want, Some(&client.root))?;
    }
    // The main config is what a profile follows; only the main launch moves it.
    let migrated = phoecord_core::profile::current()
        .is_none()
        .then(|| phoenix_release::migrate(cfg, &client, paths, l10n))
        .flatten();
    let cfg = migrated.as_ref().unwrap_or(cfg);
    let installed = client.clone();
    let picked = phoenix_release::pick_build(l, build.as_deref(), cfg, &mut client, paths, l10n);
    restore_moved_data(&client, l10n);
    let asked = l.gate_only.or(picked.gate_only.then_some(true));
    let start = phoenix_start(l, asked, cfg, &client, paths, l10n)?;
    let start = with_build_env(start, &picked.build, cfg, &installed, &client);
    Ok(keep_picked(start, l, cfg, &installed.root))
}

/// Phoenix started plainly, without the loader: its executable, from its own folder as its
/// Start-menu shortcut does, with no proxy in front of it.
fn plain_command(client: &phoecord_installer::discover::Client) -> std::process::Command {
    let mut cmd = std::process::Command::new(&client.exe);
    cmd.current_dir(&client.root);
    if let Some(path) = phoecord_installer::launch::sanitized_path() {
        cmd.env("PATH", path);
    }
    hide_console(&mut cmd);
    cmd
}

/// Records the client's executable as first seen and warns when the same path later
/// holds a different one (`discover::exe_trust`): an in-place swap is noticed in the
/// log instead of silently trusted. Best-effort; never stops a launch.
fn note_exe_trust(data: &Path, client: &phoecord_installer::discover::Client) {
    use phoecord_installer::discover::{ExeTrust, exe_trust};
    let file = data.join("phoenix-exe-trust.txt");
    let key = client.exe.display().to_string();
    let mut lines: Vec<(String, String)> = std::fs::read_to_string(&file)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .take(64)
        .collect();
    let recorded = lines
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, v)| v.clone());
    let now = match exe_trust(recorded.as_deref(), client) {
        Some(ExeTrust::First(now)) => now,
        Some(ExeTrust::Same) | None => return,
        Some(ExeTrust::Changed { was, now }) => {
            tracing::warn!(
                "Discord Phoenix executable changed in place at {} (was {was}, now {now}); \
                 if this was not a Discord update, check where it came from",
                client.exe.display()
            );
            now
        }
    };
    lines.retain(|(k, _)| *k != key);
    lines.push((key, now));
    let text: String = lines.iter().map(|(k, v)| format!("{k}\t{v}\n")).collect();
    if std::fs::symlink_metadata(&file).is_ok_and(|m| m.file_type().is_symlink()) {
        let _ = std::fs::remove_file(&file);
    }
    let _ = std::fs::create_dir_all(data);
    let _ = std::fs::write(&file, text);
}

/// Tells a client picked by its folder which folder that was ([`ENV_CLIENT`]), so its restart
/// starts it again.
fn keep_picked(mut start: ClientStart, l: &Launch, cfg: &Config, root: &Path) -> ClientStart {
    add_args(&mut start, &phoenix_args(l, cfg));
    if l.client.is_some() || l.restart_client.is_some() {
        let var = (ENV_CLIENT.to_string(), root.display().to_string());
        add_env(&mut start, vec![var]);
    }
    start
}

/// The early-access Phoenix that ordinary Discord installs (`Discord\phoenix-x.y.z`), started in
/// place: Discord, not PhoeCord, decides which build is there, so nothing is applied, downloaded
/// or kept beside it, and its data stays Discord's own (`Discord\phoenix`). The loader is always
/// injected at start (a `version.dll` beside the exe is never loaded by Phoenix); the build gets
/// the access gate only when it does not pass `phoecord check` (`[phoenix] gate_only = auto`).
fn early_access_start(
    l: &Launch,
    cfg: &Config,
    client: &phoecord_installer::discover::Client,
    paths: &Paths,
    l10n: &Localizer,
) -> Result<ClientStart> {
    // Phoenix's own boot guard would hand a start over to Electron after a few killed runs
    // (`early_access::reset_boot_attempts`): a start through PhoeCord resets it first.
    if let Some(discord_dir) = client.root.parent() {
        let data = profiles::phoenix_data().map_or_else(
            || phoecord_installer::discover::early_access_data(discord_dir),
            |own| own.join("local"),
        );
        if let Some(was) = phoecord_installer::early_access::reset_boot_attempts(&data) {
            tracing::info!(
                "Discord Phoenix: its boot count was {was} (runs that did not end cleanly); reset so it does not fall back to the ordinary Discord"
            );
        }
    }
    phoenix_release::say_not_followed(l, client, l10n);
    phoenix_start(l, l.gate_only, cfg, client, paths, l10n)
}

/// Tells the started client which build it is, so Phoenix's restart starts it again, and gives a
/// build kept beside the installed one its own data folder unless `[phoenix] share_data` is on.
fn with_build_env(
    mut start: ClientStart,
    build: &Option<String>,
    cfg: &Config,
    installed: &phoecord_installer::discover::Client,
    client: &phoecord_installer::discover::Client,
) -> ClientStart {
    let kept = build
        .as_ref()
        .and_then(|_| phoenix_release::data_dir(cfg, installed, client));
    // Portable mode: a build that shares the installed one's data (every build, in the usual
    // case) keeps it in `<root>\data\phoenix`, never in the PC's `%APPDATA%` / `%LOCALAPPDATA%`.
    let portable_data = phoecord_core::portable::current().map(|p| p.phoenix_data());
    // A profile's data is its own whatever the build.
    let data = profiles::phoenix_data().or(kept).or(portable_data);
    let vars = build_env(build.as_deref(), data.as_deref());
    // Said in the launch log, so a run shows what the client was given and why.
    if data.is_some() {
        for (var, value) in vars.iter().filter(|(v, _)| v.starts_with("LIBDISCORD_")) {
            println!("Discord Phoenix: {var}={value}");
        }
    } else if let Some(build) = build {
        println!("Discord Phoenix: build {build} uses the installed build's data");
    }
    add_env(&mut start, vars);
    start
}

/// The variables a Phoenix start gets for its build (2.4.30): which build it is, and for a build
/// kept beside the installed one with its own `data` folder, where that is.
fn build_env(build: Option<&str>, data: Option<&Path>) -> Vec<(String, String)> {
    let mut vars = vec![(
        phoecord_loader::choice::ENV_BUILD.to_string(),
        build.unwrap_or("installed").to_string(),
    )];
    if let Some(data) = data {
        for (var, dir) in [
            ("LIBDISCORD_DATA_DIR", "local"),
            ("LIBDISCORD_ROAMING_DIR", "roaming"),
        ] {
            vars.push((var.to_string(), data.join(dir).display().to_string()));
        }
    }
    vars
}

/// `phoecord warm-client` ([`phoecord_installer::warm`]).
fn warm_client(paths: &Paths, exes: Vec<std::path::PathBuf>) -> phoecord_installer::warm::Outcome {
    use phoecord_installer::{update, warm};
    if !exes.is_empty() {
        return warm::warm(&exes);
    }
    let outcome = warm::warm(&warmable(paths));
    warm::finish(&paths.data.join(update::DIR), outcome);
    outcome
}

/// The client exes the next start may open; none on a system where nothing is read ahead.
fn warmable(_paths: &Paths) -> Vec<std::path::PathBuf> {
    if !cfg!(windows) {
        return Vec::new();
    }
    phoecord_installer::warm::clients(&discover_clients(), &phoecord_loader::check::recent_exes())
}

/// The start of the Phoenix in `client`: gate-only, or a full in-process start with the
/// loader injected.
#[cfg(not(unix))]
fn phoenix_start(
    l: &Launch,
    asked: Option<bool>,
    cfg: &Config,
    client: &phoecord_installer::discover::Client,
    paths: &Paths,
    l10n: &Localizer,
) -> Result<ClientStart> {
    use phoecord_installer::phoenix;
    note_exe_trust(&paths.data, client);
    // The first start after a Discord update reads the exe for seconds (the gate-only check,
    // the structural read): if getting the client ready takes long, the splash says so.
    // Disarmed once the start is chosen.
    let slow_start = SlowStartSplash::arm(paths, l10n);
    let env = phoecord_installer::system::Env::system()?;
    let loader = phoecord_installer::loader::default_source(&env);
    let signatures = cfg!(windows)
        .then(phoecord_core::portable::local_app_data)
        .and_then(phoecord_loader::signatures::default_dir);
    if let Some(start) =
        gate_only_start(l, asked, cfg, client, &loader, signatures.as_deref(), l10n)?
    {
        return Ok(start);
    }
    // A build without a signature table (Discord 2.0.x): locate now, so the loader's early hooks
    // find the cached result on this start.
    if let Some(ready) = phoenix::gate_only::warm_structural(&client.exe, signatures.as_deref()) {
        println!(
            "{}",
            l10n.t(if ready {
                "cli-phoenix-structural-ready"
            } else {
                "cli-phoenix-structural-partial"
            })
        );
    }
    let cache = paths.data.join(phoenix::CACHE_FILE);
    let inputs = phoenix::Inputs {
        os: env.os,
        exe: &client.exe,
        loader: &loader,
        signatures: signatures.as_deref(),
        cache: &cache,
    };
    let choice = phoenix::choose(&inputs, &mut phoenix::DiskProbe::default());
    drop(slow_start);
    println!("{}", choice_line(l10n, &choice));
    if let Some(e) = &choice.cache_error {
        eprintln!("{}", tf(l10n, "cli-phoenix-cache-failed", &[("why", e)]));
    }
    let also = also_inject(l, cfg, l10n)?;
    Ok(match phoenix::injected(client, &choice, &cache, &also) {
        Some(s) => ClientStart::Injected(s),
        None => ClientStart::Command(plain_command(client)),
    })
}

/// The other DLLs of this start (`--also-inject`, else `[phoenix] also_inject`), checked:
/// a wrong path must stop the launch, not start Phoenix without the mod the user counts on.
/// Every path, on every start (gate-only included), is an absolute path naming a regular
/// file, canonicalized: a relative name would resolve inside the client against its own
/// folder and search order, and on Linux and macOS a `:` or a space in the path would
/// split it in `LD_PRELOAD` / `DYLD_INSERT_LIBRARIES` and load something else instead.
/// A DLL of this start whose recorded hash (`[phoenix] also_inject_hashes`) no longer
/// matches the file stops the launch too, before anything is injected: it was changed
/// or replaced under the path the user pinned, and starting Phoenix with it anyway
/// would load code nobody agreed to. A pinned DLL this start does not load (a
/// `--also-inject` list naming others) is not this start's to refuse.
fn also_inject(l: &Launch, cfg: &Config, l10n: &Localizer) -> Result<Vec<std::path::PathBuf>> {
    let also = if l.also_inject.is_empty() {
        &cfg.phoenix.also_inject
    } else {
        &l.also_inject
    };
    let checked =
        checked_also_inject(also, cfg!(unix), cfg!(target_os = "linux")).map_err(|bad| {
            anyhow::anyhow!(tf(
                l10n,
                "cli-err-also-inject-missing",
                &[("path", &bad.display().to_string())]
            ))
        })?;
    if let Some(bad) = hash_mismatch(&checked, &cfg.phoenix.also_inject_hash_mismatches()) {
        anyhow::bail!(tf(
            l10n,
            "cli-also-inject-hash-mismatch",
            &[("path", &bad.display().to_string())]
        ));
    }
    Ok(checked)
}

/// The first of `mismatches` (paths as the config spells them) that names a file of
/// `checked` (this start's DLLs, canonicalized), compared canonicalized so a link or
/// another spelling of the same file does not slip past its pin.
fn hash_mismatch(
    checked: &[std::path::PathBuf],
    mismatches: &[std::path::PathBuf],
) -> Option<std::path::PathBuf> {
    mismatches.iter().find_map(|bad| {
        let real = strip_verbatim_prefix(std::fs::canonicalize(bad).ok()?);
        checked.contains(&real).then(|| bad.clone())
    })
}

/// [`also_inject`]'s check, plain: the canonical paths, or the first path refused.
/// `preload` is the Linux/macOS rule (`:` splits the preload variable on both;
/// a space splits it only on Linux, so `space_splits` is set there alone).
fn checked_also_inject(
    also: &[std::path::PathBuf],
    preload: bool,
    space_splits: bool,
) -> Result<Vec<std::path::PathBuf>, std::path::PathBuf> {
    let mut out = Vec::with_capacity(also.len());
    for path in also {
        if !path.is_absolute() {
            return Err(path.clone());
        }
        let real = std::fs::canonicalize(path).map_err(|_| path.clone())?;
        if !std::fs::metadata(&real).is_ok_and(|m| m.is_file()) {
            return Err(path.clone());
        }
        let real = strip_verbatim_prefix(real);
        if preload {
            let text = real.to_str().ok_or_else(|| path.clone())?;
            if text.contains(':')
                || (space_splits && text.contains(' '))
                || text.chars().any(char::is_control)
            {
                return Err(path.clone());
            }
        }
        out.push(real);
    }
    Ok(out)
}

/// `\\?\C:\...` as `C:\...`, as `phoecord_installer::phoenix` spells it.
fn strip_verbatim_prefix(path: std::path::PathBuf) -> std::path::PathBuf {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return std::path::PathBuf::from(format!(r"\\{rest}"));
    }
    match text.strip_prefix(r"\\?\") {
        Some(rest) => std::path::PathBuf::from(rest),
        None => path,
    }
}

/// The start of the Phoenix in `client` on Linux (3.4.3) and macOS (P.89): the loader
/// preloaded, in-process; a plain start without the loader when there is none.
#[cfg(unix)]
fn phoenix_start(
    l: &Launch,
    asked: Option<bool>,
    cfg: &Config,
    client: &phoecord_installer::discover::Client,
    paths: &Paths,
    l10n: &Localizer,
) -> Result<ClientStart> {
    use phoecord_transport::config::GateOnly;
    note_exe_trust(&paths.data, client);
    let env = phoecord_installer::system::Env::system()?;
    let loader = phoecord_installer::loader::default_source(&env);
    let also = also_inject(l, cfg, l10n)?;
    // Linux Phoenix has no access screen to pass: gate-only does not apply, every start is full.
    let gate_only = asked == Some(true)
        || phoecord_loader::choice::gate_only_from_env()
        || cfg.phoenix.gate_only == GateOnly::On;
    if gate_only {
        println!("{}", l10n.t(unix_key("no-gate")));
    }
    if !loader.is_file() {
        println!(
            "{}",
            tf(
                l10n,
                unix_key("no-loader"),
                &[("path", &loader.display().to_string())]
            )
        );
        return Ok(ClientStart::Command(plain_command(client)));
    }
    #[cfg(target_os = "linux")]
    warm_linux_locators(client, paths, l10n);
    // macOS (P.89): Discord's own Phoenix keeps the hardened runtime, which ignores
    // `DYLD_INSERT_LIBRARIES`; the loader goes into PhoeCord's re-signed copy of it.
    #[cfg(target_os = "macos")]
    let copied;
    #[cfg(target_os = "macos")]
    let client = {
        match phoecord_installer::mac_copy::ensure(&paths.data, &client.exe) {
            Ok(exe) => {
                println!(
                    "{}",
                    tf(
                        l10n,
                        "cli-phoenix-mac-copy",
                        &[("path", &exe.display().to_string())]
                    )
                );
                copied = phoecord_installer::discover::Client {
                    exe,
                    ..client.clone()
                };
                &copied
            }
            Err(e) => {
                eprintln!(
                    "{}",
                    tf(
                        l10n,
                        "cli-phoenix-mac-copy-failed",
                        &[("why", &format!("{e:#}"))]
                    )
                );
                return Ok(ClientStart::Command(plain_command(client)));
            }
        }
    };
    // The copy's locators run here, before it starts, when this build has no cached result: the
    // loader would otherwise take seconds after Discord's window is up, and Discord's "No Access"
    // screen shows until then.
    #[cfg(target_os = "macos")]
    warm_mac_locators(client, paths, l10n);
    println!("{}", l10n.t(unix_key("in-process")));
    let cache = paths.data.join(phoecord_installer::phoenix::CACHE_FILE);
    #[cfg(target_os = "linux")]
    let loader = linux_launch::preloadable(&loader, &paths.data);
    // A loader path the preload variable cannot hold (a `:` on macOS, a `:` or space the
    // Linux link could not avoid) starts Phoenix plainly and says so, rather than
    // handing the linker a split path that loads something else.
    let splits = loader.to_string_lossy().contains(':')
        || (cfg!(target_os = "linux") && loader.to_string_lossy().contains(' '));
    if splits {
        println!(
            "{}",
            tf(
                l10n,
                unix_key("no-loader"),
                &[("path", &loader.display().to_string())]
            )
        );
        return Ok(ClientStart::Command(plain_command(client)));
    }
    let start =
        linux_launch::full(client, &loader, &cache, &also).context("no loader to preload")?;
    Ok(ClientStart::Injected(start))
}

/// The message id of a Linux or macOS Phoenix start: `cli-phoenix-linux-<what>` or
/// `cli-phoenix-mac-<what>`.
#[cfg(unix)]
fn unix_key(what: &str) -> &'static str {
    let mac = cfg!(target_os = "macos");
    match (what, mac) {
        ("no-gate", false) => "cli-phoenix-linux-no-gate",
        ("no-gate", true) => "cli-phoenix-mac-no-gate",
        ("no-loader", false) => "cli-phoenix-linux-no-loader",
        ("no-loader", true) => "cli-phoenix-mac-no-loader",
        (_, false) => "cli-phoenix-linux-in-process",
        (_, true) => "cli-phoenix-mac-in-process",
    }
}

/// Runs the structural locators on the client's ELF before it starts, when this build has no
/// cached result yet, so the loader's constructor finds its targets (as `warm_structural` does on
/// Windows). Seconds the first time; a failure is a line and the start goes on.
#[cfg(target_os = "linux")]
fn warm_linux_locators(
    client: &phoecord_installer::discover::Client,
    paths: &Paths,
    l10n: &Localizer,
) {
    #[cfg(target_arch = "x86_64")]
    {
        use phoecord_loader::linux::locate;
        let Some(elf) = locate::elf_exe(&client.exe, &client.root) else {
            return;
        };
        let cache = locate::cache_path(&paths.data);
        match locate::cached_or_located(Some(&cache), &elf) {
            Ok((_, targets, _)) => println!(
                "{}",
                l10n.t(if targets.core_found() {
                    "cli-phoenix-structural-ready"
                } else {
                    "cli-phoenix-structural-partial"
                })
            ),
            Err(why) => eprintln!(
                "{}",
                tf(l10n, "cli-phoenix-linux-locate-failed", &[("why", &why)])
            ),
        }
    }
    #[cfg(not(target_arch = "x86_64"))]
    let _ = (client, paths, l10n);
}

/// Runs the structural locators on the macOS Phoenix copy before it starts, when this build has no
/// cached result yet, so the loader's worker finds its targets at once (as `warm_linux_locators`
/// does on Linux). About ten seconds the first time after an update; a failure is a line and the
/// start goes on.
#[cfg(target_os = "macos")]
fn warm_mac_locators(
    client: &phoecord_installer::discover::Client,
    paths: &Paths,
    l10n: &Localizer,
) {
    use phoecord_loader::macos::locate;
    let cache = paths.data.join(locate::CACHE_FILE);
    // A wait of seconds starts: a small window says so, and closes when the client has started.
    let slow = || first_start_splash(paths, l10n);
    match locate::cached_or_located_with(Some(&cache), &client.exe, slow) {
        Ok((_, targets, _)) => println!(
            "{}",
            l10n.t(if targets.core_found() {
                "cli-phoenix-structural-ready"
            } else {
                "cli-phoenix-structural-partial"
            })
        ),
        Err(why) => eprintln!(
            "{}",
            tf(l10n, "cli-phoenix-mac-locate-failed", &[("why", &why)])
        ),
    }
}

/// The first start after a Discord update: the locators read the client for seconds before it
/// starts, so PhoeCord's splash says it is preparing; it closes when the client has started
/// ([`upgrade::splash_done`]). One window only: an open PhoeCord window shows the splash itself,
/// else a small one opens. A failure is only logged and the start goes on.
#[cfg(target_os = "macos")]
fn first_start_splash(paths: &Paths, l10n: &Localizer) {
    first_start_splash_at(&paths.data, l10n.language());
}

/// [`first_start_splash`] with what it needs owned, for the timer thread of [`SlowStartSplash`].
#[cfg(any(windows, target_os = "macos"))]
fn first_start_splash_at(data: &std::path::Path, lang: &str) {
    use phoecord_installer::update_splash as splash;
    let now = phoecord_installer::update::now();
    let shown = if splash::window_open(data, now) {
        splash::mark_started(data, splash::PREPARING, now)
    } else if let Some(window) = upgrade::window_exe() {
        splash::start(data, &window, splash::PREPARING, lang, now)
    } else {
        Ok(())
    };
    match shown {
        Ok(()) => tracing::info!("first-start splash shown: the client takes a while to prepare"),
        Err(e) => tracing::warn!("no first-start splash: {e:#}"),
    }
}

/// The splash for a slow start, whatever makes it slow (Windows): armed before the client and
/// the transport are chosen, it shows the splash if that takes longer than [`Self::AFTER`] (the
/// structural read, the transport plan or the `.text` hash of a build seen for the first time),
/// and nothing when the caches answer at once. Dropping it disarms the timer; a splash that was
/// shown closes when the client starts ([`upgrade::splash_done`]).
#[cfg(windows)]
struct SlowStartSplash(std::sync::Arc<std::sync::atomic::AtomicBool>);

#[cfg(windows)]
impl SlowStartSplash {
    const AFTER: std::time::Duration = std::time::Duration::from_millis(1500);

    fn arm(paths: &Paths, l10n: &Localizer) -> Self {
        use std::sync::atomic::Ordering;
        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (flag, data, lang) = (done.clone(), paths.data.clone(), l10n.language().to_owned());
        let spawned = std::thread::Builder::new()
            .name("phoecord-slow-start".into())
            .spawn(move || {
                std::thread::sleep(Self::AFTER);
                if !flag.load(Ordering::Acquire) {
                    first_start_splash_at(&data, &lang);
                }
            });
        if let Err(e) = spawned {
            tracing::warn!("no first-start splash timer: {e}");
        }
        Self(done)
    }
}

#[cfg(windows)]
impl Drop for SlowStartSplash {
    fn drop(&mut self) {
        self.0.store(true, std::sync::atomic::Ordering::Release);
    }
}

/// Before a Phoenix 0.x build starts, puts back the account files a Discord 2.0.x build moved
/// from `%LOCALAPPDATA%\DiscordPhoenix` to `%APPDATA%\DiscordPhoenix` (2.4.30): without them
/// 0.1.0.2498 starts signed out. A failure is printed and the launch goes on.
fn restore_moved_data(client: &phoecord_installer::discover::Client, l10n: &Localizer) {
    use phoecord_installer::discord_build::{keeps_local_data, restore_moved_data};
    // Portable mode runs only the current Stable and Canary builds, which keep their data where
    // `LIBDISCORD_*` says, so there is nothing of the PC's to put back.
    if !cfg!(windows)
        || phoecord_core::portable::current().is_some()
        || phoecord_core::profile::current().is_some()
        || !client.version.as_deref().is_some_and(keeps_local_data)
    {
        return;
    }
    let (Some(local), Some(roaming)) = (
        std::env::var_os("LOCALAPPDATA"),
        std::env::var_os("APPDATA"),
    ) else {
        return;
    };
    let local = Path::new(&local).join("DiscordPhoenix");
    let roaming = Path::new(&roaming).join("DiscordPhoenix");
    match restore_moved_data(&local, &roaming) {
        Ok(files) if files.is_empty() => {}
        Ok(files) => println!(
            "{}",
            tf(
                l10n,
                "cli-phoenix-data-restored",
                &[("files", &files.join(", "))]
            )
        ),
        Err(e) => eprintln!(
            "{}",
            tf(
                l10n,
                "cli-phoenix-data-restore-failed",
                &[("why", &e.to_string())]
            )
        ),
    }
}

/// Gate-only (2.4.30): the start of a Phoenix that gets the access gate's bypass and nothing
/// else, when `--gate-only`, a gate-only start before this one (Phoenix's own restart passes
/// [`phoecord_loader::choice::ENV_GATE_ONLY`] on), `[phoenix] gate_only = "on"`, or `"auto"` on a
/// build no signature table names. `None`: a full start. `--full` and `"off"` never go gate-only.
#[cfg(not(unix))]
fn gate_only_start(
    l: &Launch,
    asked: Option<bool>,
    cfg: &Config,
    client: &phoecord_installer::discover::Client,
    loader: &Path,
    signatures: Option<&Path>,
    l10n: &Localizer,
) -> Result<Option<ClientStart>> {
    use phoecord_installer::phoenix::{GateOnlyWhy, gate_only};
    use phoecord_transport::config::GateOnly;
    let why = match (asked, cfg.phoenix.gate_only) {
        (Some(false), _) | (None, GateOnly::Off) => None,
        (Some(true), _) => Some(GateOnlyWhy::Asked),
        _ if phoecord_loader::choice::gate_only_from_env() => Some(GateOnlyWhy::Asked),
        (None, GateOnly::On) => Some(GateOnlyWhy::Asked),
        (None, GateOnly::Auto) => gate_only::unchecked_build(&client.exe, signatures),
    };
    let Some(why) = why else { return Ok(None) };
    let line = match &why {
        GateOnlyWhy::Asked => l10n.t("cli-phoenix-gate-only"),
        GateOnlyWhy::Unchecked(version) => tf(
            l10n,
            "cli-phoenix-gate-only-unchecked",
            &[("version", version)],
        ),
    };
    println!("{line}");
    if !loader.is_file() {
        anyhow::bail!(tf(
            l10n,
            "cli-err-in-process-no-loader",
            &[("path", &loader.display().to_string())]
        ));
    }
    // Gate-only loads the user's other DLLs too, so they are checked exactly as on a
    // full start; there is no unchecked route in.
    let also = also_inject(l, cfg, l10n)?;
    Ok(Some(ClientStart::Injected(gate_only::injected(
        client,
        loader.to_path_buf(),
        &also,
    ))))
}

/// Installs the supported Discord build the PhoeCord app downloaded (2.4.22) before Phoenix
/// starts; `true` when it went in. A failure is printed and the installed build starts as it is.
fn apply_staged_build(data: &Path, app: &Path, l10n: &Localizer) -> bool {
    use phoecord_installer::discord_build::{Applied, apply};
    match apply(data, app) {
        Ok(Applied::Installed(v)) => {
            println!(
                "{}",
                tf(l10n, "cli-discord-build-installed", &[("version", &v)])
            );
            true
        }
        Ok(Applied::Running(v)) => {
            eprintln!(
                "{}",
                tf(l10n, "cli-discord-build-running", &[("version", &v)])
            );
            false
        }
        Ok(Applied::Nothing | Applied::Kept(_)) => false,
        Err(e) => {
            eprintln!(
                "{}",
                tf(
                    l10n,
                    "cli-discord-build-failed",
                    &[("why", &format!("{e:#}"))]
                )
            );
            false
        }
    }
}

/// The line `launch` prints about how Phoenix starts.
#[cfg_attr(unix, allow(dead_code))]
fn choice_line(l10n: &Localizer, c: &phoecord_installer::phoenix::Choice) -> String {
    use phoecord_installer::phoenix::Why;
    let why = match &c.why {
        Why::Forced => l10n.t("cli-phoenix-why-forced"),
        Why::NotWindows => l10n.t("cli-phoenix-why-not-windows"),
        Why::NoLoader(p) => tf(
            l10n,
            "cli-phoenix-why-no-loader",
            &[("path", &p.display().to_string())],
        ),
        Why::NoSignatures => l10n.t("cli-phoenix-why-no-signatures"),
        Why::CheckFailed(e) => tf(l10n, "cli-phoenix-why-check-failed", &[("why", e)]),
        Why::MarkedFailed => l10n.t("cli-phoenix-why-marked-failed"),
        Why::Cached => l10n.t("cli-phoenix-why-cached"),
        Why::Checked => l10n.t("cli-phoenix-why-checked"),
    };
    let mut line = tf(l10n, "cli-phoenix-in-process", &[("why", &why)]);
    if !c.missing.is_empty() {
        line.push_str(&tf(
            l10n,
            "cli-phoenix-missing",
            &[("list", &c.missing.join("; "))],
        ));
    }
    line
}

/// Starts Phoenix with the loader injected; returns its process id.
fn start_injected(s: &phoecord_installer::phoenix::Injected, l10n: &Localizer) -> Result<u32> {
    // Linux (3.4.3): the loader is preloaded, not injected.
    #[cfg(unix)]
    let spawned = linux_launch::spawn(s);
    #[cfg(not(unix))]
    let spawned = phoecord_installer::phoenix::spawn(s);
    let pid = spawned.with_context(|| l10n.t("cli-err-start-discord"))?;
    println!(
        "{}",
        tf(
            l10n,
            "cli-phoenix-started",
            &[
                ("pid", &pid.to_string()),
                ("dll", &s.dll.display().to_string())
            ]
        )
    );
    Ok(pid)
}

fn config_line(l10n: &Localizer, paths: &Paths) -> String {
    tf(
        l10n,
        "cli-config-line",
        &[("path", &paths.config.display().to_string())],
    )
}

/// Whether an answer to the terms prompt is a yes: the shared judgement
/// (`yes`, `はい`, `うん`, and the other supported languages, whatever the UI
/// language).
fn terms_accepted(answer: &str) -> bool {
    is_yes(answer)
}

/// Show the terms and ask, unless this version was accepted already. Only a
/// person at a terminal can answer; a pipe is a no, and `--accept-terms` is
/// the way a script says it.
fn ask_terms(l10n: &Localizer, lang: &str, flag: bool) -> Result<()> {
    use phoecord_installer::terms;
    let env = phoecord_installer::system::Env::system()?;
    if !terms::needs_acceptance(&env) {
        return Ok(());
    }
    if !flag {
        use std::io::IsTerminal;
        if !std::io::stdin().is_terminal() {
            anyhow::bail!(l10n.t("terms-declined"));
        }
        println!("{}\n", terms::text(lang));
        print!("{} ", l10n.t("terms-prompt"));
        std::io::Write::flush(&mut std::io::stdout())?;
        let mut answer = String::new();
        std::io::stdin().read_line(&mut answer)?;
        if !terms_accepted(&answer) {
            anyhow::bail!(l10n.t("terms-declined"));
        }
    }
    terms::accept(&env, terms::TERMS_VERSION)
}

fn setup(
    paths: &Paths,
    l10n: &Localizer,
    lang: &str,
    accept_terms: bool,
    no_discord_autostart: bool,
) -> Result<()> {
    // Discord Phoenix gets the shortcut; with none installed setup goes on without one and
    // says so, instead of refusing to set PhoeCord up.
    let clients = discover_clients();
    let chosen = match phoecord_installer::launch::choose(
        &clients,
        Some(phoecord_installer::Channel::Phoenix),
    ) {
        Ok(c) => Some(c),
        Err(e) => {
            let why = describe_error(&e, l10n);
            println!("{}", tf(l10n, "cli-shortcut-skipped", &[("why", &why)]));
            None
        }
    };
    let channel = chosen.as_ref().map(|c| c.channel);
    ask_terms(l10n, lang, accept_terms)?;
    let cfg = Config::load_or_init(&paths.config)?;
    println!("{}", config_line(l10n, paths));
    // Autostart and the shortcut, each step recorded in `install.log` so `uninstall` can undo it.
    let env = phoecord_installer::system::Env::system()?;
    if no_discord_autostart {
        // The user's choice sticks: a later setup or repair leaves it off.
        phoecord_installer::discord_autostart::disable(
            &env,
            &phoecord_installer::system::RealSystem,
            &phoecord_installer::log::InstallLog::in_dir(&env.data_dir),
        )?;
    }
    let target = chosen
        .as_ref()
        .map(|c| phoecord_installer::shortcut::Target::of(&clients, c));
    let report = phoecord_installer::install::install_target_with_progress(
        &env,
        &phoecord_installer::system::RealSystem,
        target.as_ref(),
        &mut |_, _| {},
    )?;
    if let Some(line) = discord_autostart_line(l10n, report.discord_autostart.as_ref()) {
        println!("{line}");
    }
    match &report.shortcut {
        Outcome::Created { name, path } => println!(
            "{}",
            tf(
                l10n,
                "cli-shortcut-created",
                &[("name", name), ("path", &path.display().to_string())]
            )
        ),
        Outcome::Unsupported(_) => println!(
            "{}",
            tf(
                l10n,
                "cli-shortcut-unsupported",
                &[("channel", channel.map_or("", |c| c.name()))]
            )
        ),
        Outcome::NotRequested => {}
    }
    // Early-access Phoenix: the shortcut is made (or made again) now.
    early_access::startup(&cfg);
    if clients
        .iter()
        .any(phoecord_installer::discover::is_early_access)
    {
        println!("{}", l10n.t("cli-early-access-setup"));
    }
    let entries = phoecord_installer::log::InstallLog::in_dir(&env.data_dir).read()?;
    let added = report.added + entries.len().saturating_sub(report.log.len());
    let mut a = Args::new();
    a.set("count", added);
    println!("{}", l10n.t_args("cli-setup-steps", &a));
    println!("\n{}", l10n.t("cli-setup-done"));
    Ok(())
}

/// What "open Discord with PhoeCord at sign-in" did, in words (`None`: nothing to say).
fn discord_autostart_line(
    l10n: &Localizer,
    o: Option<&phoecord_installer::discord_autostart::Outcome>,
) -> Option<String> {
    use phoecord_installer::discord_autostart::Outcome;
    Some(match o? {
        Outcome::Unsupported(_) => l10n.t("cli-discord-autostart-unsupported"),
        Outcome::OptedOut => l10n.t("cli-discord-autostart-opted-out"),
        Outcome::Portable => l10n.t("cli-autostart-portable"),
        Outcome::Enabled { removed } if removed.is_empty() => {
            l10n.t("cli-discord-autostart-enabled")
        }
        Outcome::Enabled { removed } => tf(
            l10n,
            "cli-discord-autostart-enabled-removed",
            &[("removed", &removed.join(", "))],
        ),
    })
}

/// `phoecord autostart discord on|off`.
fn autostart_discord(_paths: &Paths, l10n: &Localizer, on: bool) -> Result<()> {
    use phoecord_installer::discord_autostart as da;
    let env = phoecord_installer::system::Env::system()?;
    let sys = phoecord_installer::system::RealSystem;
    if env.skip_host_write("`phoecord autostart` (Run key, Discord's settings)") {
        println!("{}", l10n.t("cli-autostart-portable"));
        return Ok(());
    }
    if env.os != phoecord_installer::system::Os::Windows {
        println!("{}", l10n.t("cli-discord-autostart-unsupported"));
        return Ok(());
    }
    std::fs::create_dir_all(&env.data_dir)?;
    let log = phoecord_installer::log::InstallLog::in_dir(&env.data_dir);
    if !on {
        da::disable(&env, &sys, &log)?;
        println!("{}", l10n.t("cli-discord-autostart-off"));
        return Ok(());
    }
    let clients = discover_clients();
    let chosen =
        phoecord_installer::launch::choose(&clients, Some(phoecord_installer::Channel::Phoenix))
            .map_err(|e| anyhow::anyhow!(describe_error(&e, l10n)))?;
    let target = phoecord_installer::shortcut::Target::of(&clients, &chosen);
    da::set_opted_out(&env, false)?;
    let outcome = da::enable_explicit(&env, &sys, &log, &target)?;
    if let Some(line) = discord_autostart_line(l10n, Some(&outcome)) {
        println!("{line}");
    }
    Ok(())
}

/// `phoecord shortcuts discord on|off`.
fn shortcuts_discord(_paths: &Paths, l10n: &Localizer, on: bool) -> Result<()> {
    use phoecord_installer::discord_shortcuts as ds;
    let env = phoecord_installer::system::Env::system()?;
    let sys = phoecord_installer::system::RealSystem;
    if env.skip_host_write("`phoecord shortcuts` (Discord's own shortcuts)") {
        println!("{}", l10n.t("cli-discord-shortcuts-portable"));
        return Ok(());
    }
    if env.os != phoecord_installer::system::Os::Windows {
        println!("{}", l10n.t("cli-discord-shortcuts-unsupported"));
        return Ok(());
    }
    std::fs::create_dir_all(&env.data_dir)?;
    let log = phoecord_installer::log::InstallLog::in_dir(&env.data_dir);
    if !on {
        ds::disable(&env, &sys, &log)?;
        println!("{}", l10n.t("cli-discord-shortcuts-off"));
        return Ok(());
    }
    let clients = discover_clients();
    let routed = ds::enable(&env, &sys, &log, &clients, dirs::desktop_dir().as_deref())?;
    println!(
        "{}",
        tf(
            l10n,
            "cli-discord-shortcuts-on",
            &[("count", &routed.len().to_string())]
        )
    );
    Ok(())
}

/// With "Discord's own shortcuts open PhoeCord" on, route the shortcuts Discord wrote again (its
/// updates do). Never fails the caller.
fn reconcile_discord_shortcuts() {
    use phoecord_installer::discord_shortcuts as ds;
    let Ok(env) = phoecord_installer::system::Env::system() else {
        return;
    };
    if !ds::is_on(&env) {
        return;
    }
    let clients = discover_clients();
    let desktop = dirs::desktop_dir();
    match ds::enforce(
        &env,
        &phoecord_installer::system::RealSystem,
        &clients,
        desktop.as_deref(),
    ) {
        Ok(changed) if !changed.is_empty() => {
            tracing::info!("Discord's own shortcuts start PhoeCord again: {changed:?}");
        }
        Ok(_) => {}
        Err(e) => tracing::warn!("Discord's own shortcuts: {e:#}"),
    }
}

/// What an install step was, in words.
fn describe_step(l10n: &Localizer, step: &Step) -> String {
    match step {
        Step::Dir { path } => tf(
            l10n,
            "cli-step-dir",
            &[("path", &path.display().to_string())],
        ),
        Step::File { path } => tf(
            l10n,
            "cli-step-file",
            &[("path", &path.display().to_string())],
        ),
        Step::CaTrusted { ca_pem, .. } => tf(
            l10n,
            "cli-step-ca-trusted",
            &[("path", &ca_pem.display().to_string())],
        ),
        Step::RunKey { name, .. } => tf(l10n, "cli-step-run-key", &[("name", name)]),
        Step::LaunchAgent { label, .. } => tf(l10n, "cli-step-launch-agent", &[("label", label)]),
        Step::SystemdUnit { unit } => tf(l10n, "cli-step-systemd-unit", &[("unit", unit)]),
        Step::LoaderWanted { channel, .. } => {
            tf(l10n, "cli-step-loader-wanted", &[("channel", channel)])
        }
        Step::LoaderCopy { path, .. } => tf(
            l10n,
            "cli-step-loader-copy",
            &[("path", &path.display().to_string())],
        ),
        Step::DiscordRunKey { name, .. } => tf(l10n, "cli-step-discord-run-key", &[("name", name)]),
        Step::DiscordRunKeyRemoved { name, .. } => {
            tf(l10n, "cli-step-discord-run-key-removed", &[("name", name)])
        }
        Step::DiscordRunKeyDisabledKept { .. } => step.describe(),
        Step::DiscordOpenOnStartup { path } => tf(
            l10n,
            "cli-step-discord-open-on-startup",
            &[("path", &path.display().to_string())],
        ),
        Step::DiscordShortcutRouted { path, .. } => tf(
            l10n,
            "cli-step-discord-shortcut",
            &[("path", &path.display().to_string())],
        ),
    }
}

fn describe_kept(l10n: &Localizer, why: Kept) -> String {
    l10n.t(match why {
        Kept::AlreadyGone => "cli-kept-already-gone",
        Kept::NotEmpty => "cli-kept-not-empty",
        Kept::HoldsLog => "cli-kept-holds-log",
        Kept::NotOurs => "cli-kept-not-ours",
    })
}

fn uninstall(l10n: &Localizer) -> Result<()> {
    let env = phoecord_installer::system::Env::system()?;
    if env.skip_host_write("`phoecord uninstall` (nothing was installed on this PC)") {
        println!("{}", l10n.t("cli-uninstall-portable"));
        return Ok(());
    }
    let r = phoecord_installer::uninstall::uninstall_all(
        &env,
        &phoecord_installer::system::RealSystem,
    )?;
    for pid in &r.stopped {
        println!(
            "{}",
            tf(l10n, "cli-uninstall-stopped", &[("pid", &pid.to_string())])
        );
    }
    if let Some(why) = &r.stop_failed {
        eprintln!("{}", tf(l10n, "cli-uninstall-stop-failed", &[("why", why)]));
    }
    for step in &r.removed {
        let what = describe_step(l10n, step);
        println!("{}", tf(l10n, "cli-uninstall-removed", &[("what", &what)]));
    }
    for (step, why) in &r.kept {
        let what = describe_step(l10n, step);
        let why = describe_kept(l10n, *why);
        println!(
            "{}",
            tf(l10n, "cli-kept-line", &[("what", &what), ("why", &why)])
        );
    }
    for (step, why) in &r.failed {
        let what = describe_step(l10n, step);
        eprintln!(
            "{}",
            tf(
                l10n,
                "cli-uninstall-failed",
                &[("what", &what), ("why", why)]
            )
        );
    }
    if !r.is_clean() {
        anyhow::bail!(l10n.t("cli-uninstall-incomplete"));
    }
    println!("\n{}", l10n.t("cli-uninstall-done"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn also_inject_refuses_relative_missing_and_preload_splitting_paths() {
        let t = tempfile::tempdir().unwrap();
        let good = t.path().join("mod.so");
        std::fs::write(&good, b"so").unwrap();
        let canonical = std::fs::canonicalize(&good).unwrap();
        // As the caller passes it: the preload spelling rules are Unix-only (a
        // Windows path's drive colon would always refuse).
        assert_eq!(
            checked_also_inject(
                std::slice::from_ref(&good),
                cfg!(unix),
                cfg!(target_os = "linux")
            ),
            Ok(vec![strip_verbatim_prefix(canonical)])
        );
        // Relative: would resolve inside the client, not here.
        let relative = std::path::PathBuf::from("mod.so");
        assert_eq!(
            checked_also_inject(std::slice::from_ref(&relative), false, false),
            Err(relative)
        );
        // Missing and a folder are refused too.
        let missing = t.path().join("nope.so");
        assert_eq!(
            checked_also_inject(std::slice::from_ref(&missing), false, false),
            Err(missing)
        );
        let dir = t.path().to_path_buf();
        assert_eq!(
            checked_also_inject(std::slice::from_ref(&dir), false, false),
            Err(dir)
        );
        // `:` and space split LD_PRELOAD / DYLD_INSERT_LIBRARIES: refused there,
        // allowed where the path is handed over as one word (Windows injection).
        #[cfg(unix)]
        for name in ["a:b.so", "a b.so"] {
            let split = t.path().join(name);
            std::fs::write(&split, b"so").unwrap();
            assert_eq!(
                checked_also_inject(std::slice::from_ref(&split), true, true),
                Err(split.clone()),
                "{name}"
            );
            assert!(checked_also_inject(std::slice::from_ref(&split), false, false).is_ok());
            // macOS's DYLD_INSERT_LIBRARIES is colon-separated only: a space is a
            // path character there, a colon still splits.
            assert_eq!(
                checked_also_inject(std::slice::from_ref(&split), true, false).is_ok(),
                name.contains(' '),
                "{name}"
            );
        }
    }

    #[test]
    fn a_pinned_also_inject_dll_that_changed_stops_the_launch() {
        let t = tempfile::tempdir().unwrap();
        let dll = t.path().join("mod.dll");
        std::fs::write(&dll, b"changed").unwrap();
        let other = t.path().join("other.dll");
        std::fs::write(&other, b"other").unwrap();
        // A hash that is not the file's: the DLL was swapped under its pinned path.
        let config = t.path().join("config.toml");
        std::fs::write(
            &config,
            format!(
                "[phoenix]\nalso_inject = ['{0}']\n\n[phoenix.also_inject_hashes]\n\
                 '{0}' = 'sha256:{1}'\n",
                dll.display(),
                "0".repeat(64)
            ),
        )
        .unwrap();
        let cfg = Config::load(&config).unwrap();
        let l10n = Localizer::new("en");
        let launch = |also_inject| Launch {
            channel: None,
            also_inject,
            gate_only: None,
            build: None,
            release: None,
            client: None,
            restart_client: None,
            dry_run: false,
            minimized: false,
        };
        // From the config, and named again by hand: refused either way, by name.
        for asked in [Vec::new(), vec![dll.clone()]] {
            let e = also_inject(&launch(asked), &cfg, &l10n).unwrap_err();
            assert!(
                format!("{e:#}").contains("does not match the hash"),
                "{e:#}"
            );
            assert!(
                !format!("{e:#}").contains(concat!("cli-also-", "inject")),
                "{e:#}"
            );
        }
        // A start that loads another DLL instead is not refused for this one.
        assert_eq!(
            also_inject(&launch(vec![other.clone()]), &cfg, &l10n).unwrap(),
            [strip_verbatim_prefix(
                std::fs::canonicalize(&other).unwrap()
            )]
        );
    }

    #[test]
    fn a_kept_build_gets_its_own_data_folders_and_the_installed_one_none() {
        let data = Path::new("C:/L/DiscordPhoenix/phoecord-builds/data/stable");
        let kept = build_env(Some("2.0.101321"), Some(data));
        assert_eq!(kept[0], ("PHOECORD_BUILD".into(), "2.0.101321".into()));
        let get = |vars: &[(String, String)], k: &str| {
            vars.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone())
        };
        assert_eq!(
            get(&kept, "LIBDISCORD_DATA_DIR"),
            Some(data.join("local").display().to_string())
        );
        assert_eq!(
            get(&kept, "LIBDISCORD_ROAMING_DIR"),
            Some(data.join("roaming").display().to_string())
        );
        assert_eq!(build_env(Some("2.0.101321"), None).len(), 1);
        assert_eq!(
            build_env(None, None),
            vec![("PHOECORD_BUILD".into(), "installed".into())]
        );
    }

    #[test]
    fn the_installed_build_of_a_portable_run_gets_the_portable_phoenix_folders() {
        let p = phoecord_core::portable::Portable::at("R");
        let vars = build_env(None, Some(&p.phoenix_data()));
        let get = |k: &str| vars.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
        assert_eq!(get("PHOECORD_BUILD").as_deref(), Some("installed"));
        assert_eq!(
            get("LIBDISCORD_DATA_DIR"),
            Some(p.phoenix_data().join("local").display().to_string())
        );
        assert_eq!(
            get("LIBDISCORD_ROAMING_DIR"),
            Some(p.phoenix_data().join("roaming").display().to_string())
        );
    }

    #[test]
    fn a_portable_start_gets_its_folders_made_and_its_variables_set() {
        let root =
            std::env::temp_dir().join(format!("phoecord-cli-portable-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let p = phoecord_core::portable::Portable::at(&root);
        let paths = Paths {
            config: p.config_file(),
            data: p.phoecord_data(),
        };
        let vars = portable_env(&p, &paths);
        assert!(p.temp().is_dir() && p.local().is_dir() && p.roaming().is_dir());
        let mut cmd = std::process::Command::new("x");
        let mut start = ClientStart::Command(std::process::Command::new("x"));
        add_env(&mut start, vars.clone());
        cmd.envs(vars);
        let ClientStart::Command(started) = start else {
            unreachable!()
        };
        let envs = |c: &std::process::Command| {
            c.get_envs()
                .map(|(k, v)| (k.to_os_string(), v.map(|v| v.to_os_string())))
                .collect::<Vec<_>>()
        };
        assert_eq!(envs(&started), envs(&cmd));
        assert!(
            envs(&started).contains(&("LOCALAPPDATA".into(), Some(p.local().into_os_string())))
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Every `"cli-…"`, `"cmd-…"`, `"terms-…"` and `"dev-…"` literal in the
    /// CLI sources, all of them: a key only theme or upgrade asks for is as
    /// missing as one main asks for.
    fn requested_keys() -> Vec<String> {
        let mut keys = Vec::new();
        for src in [
            include_str!("main.rs"),
            include_str!("check.rs"),
            include_str!("detach.rs"),
            include_str!("dev/inspect_pe.rs"),
            include_str!("dev/mod.rs"),
            include_str!("early_access.rs"),
            include_str!("help.rs"),
            include_str!("linux_launch.rs"),
            include_str!("log.rs"),
            include_str!("phoenix_release.rs"),
            include_str!("profiles.rs"),
            include_str!("signatures.rs"),
            include_str!("sigs.rs"),
            include_str!("theme.rs"),
            include_str!("timing.rs"),
            include_str!("upgrade.rs"),
            include_str!("verbose_log.rs"),
        ] {
            for part in src.split('"').skip(1).step_by(2) {
                // `cli-also-` is half of a `concat!` in a test below and
                // `cli-paths` is asserted absent from a rendered line: neither
                // is a key anything asks for.
                let ok = ["cli-", "cmd-", "terms-", "dev-"]
                    .iter()
                    .any(|prefix| part.starts_with(prefix))
                    && !part.ends_with('-')
                    && part != "cli-paths"
                    && part
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
                if ok {
                    keys.push(part.to_string());
                }
            }
        }
        keys.sort();
        keys.dedup();
        keys
    }

    #[test]
    fn every_requested_key_exists_in_english_and_russian() {
        let keys = requested_keys();
        assert!(keys.len() > 200, "scan found only {}", keys.len());
        let (en, ru) = (Localizer::new("en"), Localizer::new("ru"));
        for k in keys {
            assert!(en.has(&k), "key {k} is missing in en");
            assert!(ru.has(&k), "key {k} is missing in ru");
        }
        for source in ["flag", "config", "os", "default"] {
            assert!(en.has(&format!("lang-source-{source}")));
        }
    }

    /// Every language: a space after the longest label, and the values in one column.
    #[test]
    fn paths_values_stand_in_one_column() {
        for lang in phoecord_i18n::SUPPORTED {
            let l = Localizer::new(lang);
            let mut columns = std::collections::BTreeSet::new();
            for key in PATHS_LABELS {
                let line = paths_line(&l, key, "@value");
                let (label, _) = line.split_once("@value").unwrap();
                assert!(label.ends_with(' '), "{lang}: {line}");
                columns.insert(label.chars().count());
            }
            assert_eq!(columns.len(), 1, "{lang}: {columns:?}");
        }
        assert!(paths_line(&Localizer::new("en"), "cli-paths-config", "x").ends_with(" x"));
    }

    #[test]
    fn paths_shows_the_phoenix_folder_or_says_it_is_missing() {
        use phoecord_installer::Channel;
        use phoecord_installer::discover::{Client, Source};
        let phoenix = |version: Option<&str>| Client {
            channel: Channel::Phoenix,
            source: Source::Native,
            root: "/home/u/DiscordPhoenix/app".into(),
            exe: "/home/u/DiscordPhoenix/app/Discord.exe".into(),
            version: version.map(str::to_string),
        };
        let en = Localizer::new("en");
        let line = phoenix_line(&en, &[phoenix(Some("0.1.0.2208"))]);
        assert!(line.starts_with("Phoenix"), "{line}");
        assert!(line.contains("DiscordPhoenix"), "{line}");
        assert!(line.ends_with("(0.1.0.2208)"), "{line}");
        // No version: the folder alone. Not installed: a message, in both languages.
        assert!(!phoenix_line(&en, &[phoenix(None)]).contains('('));
        for lang in ["en", "ru"] {
            let l = Localizer::new(lang);
            let line = phoenix_line(&l, &[]);
            assert!(line.contains("%LOCALAPPDATA%"), "{line}");
            assert!(!line.contains("cli-paths"), "{line}");
        }
        assert!(phoenix_line(&Localizer::new("ru"), &[]).contains("не найден"));
    }

    #[test]
    fn a_missing_phoenix_has_its_own_message_not_the_generic_one() {
        use phoecord_installer::launch::ChooseError;
        let en = Localizer::new("en");
        let e = anyhow::Error::new(ChooseError::NotInstalled(
            phoecord_installer::Channel::Phoenix,
        ));
        let said = describe_error(&e, &en);
        assert!(said.contains("DiscordPhoenix"), "{said}");
    }

    #[test]
    fn a_phoenix_start_gets_minimized_and_no_tray_when_asked() {
        let mut launch = Launch {
            channel: Some(phoecord_installer::Channel::Phoenix),
            also_inject: Vec::new(),
            gate_only: None,
            build: None,
            release: None,
            client: None,
            restart_client: None,
            dry_run: false,
            minimized: false,
        };
        let mut cfg = Config::default();
        assert!(phoenix_args(&launch, &cfg).is_empty(), "nothing by default");
        launch.minimized = true;
        assert_eq!(phoenix_args(&launch, &cfg), ["--start-minimized"]);
        cfg.phoenix.no_tray = true;
        assert_eq!(
            phoenix_args(&launch, &cfg),
            ["--start-minimized", "--no-tray"]
        );
        let cli =
            Cli::try_parse_from(["phoecord", "launch", "--channel", "phoenix", "--minimized"]);
        assert!(matches!(
            cli.map(|c| c.cmd),
            Ok(Some(Cmd::Launch {
                minimized: true,
                ..
            }))
        ));
    }

    /// Discord names Canary's early-access folders `phoenix-<version>` too, and a copy of one is
    /// picked with `--client`: the restart has to be told about it (only the environment is looked
    /// at here, nothing starts).
    #[cfg(windows)]
    #[test]
    fn a_restart_comes_back_to_the_early_access_folder_picked_by_hand() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path().join("Copy").join("phoenix-2.0.1");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("DiscordCanary.exe"), b"").unwrap();
        let paths = Paths {
            config: t.path().join("config.toml"),
            data: t.path().to_path_buf(),
        };
        let l10n = Localizer::new("en");
        let mut launch = Launch {
            channel: Some(phoecord_installer::Channel::Phoenix),
            also_inject: Vec::new(),
            gate_only: Some(false),
            build: None,
            release: None,
            client: Some(root.clone()),
            restart_client: None,
            dry_run: true,
            minimized: false,
        };
        // The first launch, and the one "Restart Discord" makes from its environment.
        for which in ["--client", "restart"] {
            let start = client_start_for(&launch, &Config::default(), &paths, &l10n)
                .unwrap_or_else(|e| panic!("{which}: {e:#}"));
            let kept = match &start {
                ClientStart::Injected(s) => s
                    .env
                    .iter()
                    .find(|(k, _)| k == ENV_CLIENT)
                    .map(|(_, v)| v.into()),
                ClientStart::Command(cmd) => cmd
                    .get_envs()
                    .find(|(k, _)| *k == ENV_CLIENT)
                    .and_then(|(_, v)| v.map(std::path::PathBuf::from)),
            };
            assert_eq!(kept.as_deref(), Some(root.as_path()), "{which}");
            launch.client = None;
            launch.restart_client = kept;
        }
    }

    #[test]
    fn a_missing_phoenix_build_says_which_builds_are_here() {
        use phoecord_installer::launch::BuildError;
        let l10n = Localizer::new("en");
        let e = anyhow::Error::new(BuildError::Missing {
            version: "2.0.1".into(),
            kept: vec!["2.0.101321".into(), "2.0.101441".into()],
        });
        let said = describe_error(&e, &l10n).replace(['\u{2068}', '\u{2069}'], "");
        assert!(
            said.contains("2.0.1 ") && said.contains("2.0.101321, 2.0.101441"),
            "{said}"
        );
        let e = anyhow::Error::new(BuildError::NoClient("C:/nowhere".into()));
        assert!(describe_error(&e, &l10n).contains("C:/nowhere"));
    }

    #[test]
    fn the_choice_line_says_why_and_what_is_missing() {
        use phoecord_installer::phoenix::{Choice, Why};
        let choice = Choice {
            why: Why::Checked,
            missing: vec!["theme: off (not found)".into()],
            loader: None,
            signatures_hash: None,
            cache_error: None,
        };
        let en = choice_line(&Localizer::new("en"), &choice).replace(['\u{2068}', '\u{2069}'], "");
        assert!(en.contains("checked this build now"), "{en}");
        assert!(en.ends_with("not found: theme: off (not found)"), "{en}");
        let ru = choice_line(
            &Localizer::new("ru"),
            &Choice {
                why: Why::Cached,
                missing: Vec::new(),
                ..choice
            },
        );
        assert!(
            ru.contains("внутри процесса") && !ru.contains("не найдено"),
            "{ru}"
        );
    }
    #[test]
    fn terms_take_yes_in_every_language_and_nothing_else() {
        for yes in ["yes", "Y", "はい", "うん。", "ｙｅｓ", "да", "tak"] {
            assert!(terms_accepted(yes), "{yes:?}");
        }
        for no in ["", "no", "いいえ", "yes please", "はいはい"] {
            assert!(!terms_accepted(no), "{no:?}");
        }
    }

    #[test]
    fn zero_is_not_a_pid_or_a_line_count() {
        assert!(
            Cli::try_parse_from(["phoecord", "launch", "--after-exit", "0"]).is_err(),
            "pid 0 waits for nobody and must not read as the old client being gone"
        );
        assert!(Cli::try_parse_from(["phoecord", "log", "-n", "0"]).is_err());
        assert!(Cli::try_parse_from(["phoecord", "log", "-n", "1"]).is_ok());
    }

    #[test]
    fn the_fingerprint_gate_asks_only_when_on_and_starting() {
        assert!(fingerprint_gate_needed(true, false));
        assert!(
            !fingerprint_gate_needed(true, true),
            "a dry run asks nobody"
        );
        assert!(!fingerprint_gate_needed(false, false));
    }

    #[test]
    fn the_fingerprint_gate_starts_nothing_without_a_pass() {
        let l10n = Localizer::new("en");
        let mut cfg = Config::default();
        // Off: the verifier is not even asked.
        fingerprint_gate(&cfg, false, &l10n, |_| panic!("asked while off")).unwrap();
        cfg.phoenix.fingerprint_lock = true;
        // A dry run does not ask either.
        fingerprint_gate(&cfg, true, &l10n, |_| panic!("asked on a dry run")).unwrap();
        fingerprint_gate(&cfg, false, &l10n, |_| VerifyOutcome::Verified).unwrap();
        for outcome in [
            VerifyOutcome::Cancelled,
            VerifyOutcome::Unavailable("no reader".into()),
            VerifyOutcome::Failed("no match".into()),
        ] {
            assert!(
                fingerprint_gate(&cfg, false, &l10n, |_| outcome.clone()).is_err(),
                "{outcome:?} must not start Discord"
            );
        }
    }
}
