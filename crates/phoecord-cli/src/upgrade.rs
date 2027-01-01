//! PhoeCord's own updates (task 2.4.5): `phoecord upgrade`, `phoecord stop`, and the automatic
//! update: before `phoecord launch` starts the client, and a check after it started (owner,
//! 2026-12-11). The logic is `phoecord_installer::update`; this file only prints.

use crate::tf;
use anyhow::Result;
use phoecord_i18n::Localizer;
use phoecord_installer::system::{Env, RealSystem};
use phoecord_installer::update::{self, Checked, HttpFetch, LaunchSkip, Relaunch, Updater, Who};
use phoecord_installer::update_splash;
use phoecord_transport::config::{Config, Paths};
use std::path::PathBuf;

/// Set on the launch `phoecord resume-launch` starts after an install: it never installs again
/// (a setup that failed must not hold the user's click up a second time).
pub const ENV_RESUMED: &str = "PHOECORD_RESUMED";

/// This binary's own path, when the OS will say and it is absolute. A relative
/// stand-in would be looked up in the working folder or `PATH`, and the update
/// kind would be read off whatever sits there: no path, no update.
fn own_exe() -> Option<PathBuf> {
    std::env::current_exe().ok().filter(|exe| exe.is_absolute())
}

/// The installer window, next to this binary.
pub(crate) fn window_exe() -> Option<PathBuf> {
    Some(own_exe()?.with_file_name(format!(
        "phoecord-installer{}",
        std::env::consts::EXE_SUFFIX
    )))
}

fn updater<'a>(paths: &Paths, fetch: &'a dyn update::Fetch) -> Option<Updater<'a>> {
    Some(Updater::system(&paths.data, &own_exe()?, fetch))
}

fn auto_enabled(paths: &Paths) -> bool {
    // No config yet: the default (on). A config that is there but cannot be
    // read may be the one that turned auto-update off: fail closed, not on.
    if !paths.config.exists() {
        return true;
    }
    Config::load(&paths.config).map_or(false, |c| update::auto_enabled(&c.extra))
}

/// Records an update that went in; one line about it. The window and Discord's toast tell the
/// user (and mark it shown).
fn say_applied(u: &Updater<'_>, l10n: &Localizer) {
    if let Ok(Some(a)) = u.settle() {
        println!(
            "{}",
            tf(
                l10n,
                "cli-upgrade-applied",
                &[("from", &a.from), ("to", &a.to)]
            )
        );
    }
}

/// How long a mark of [`resume_launch`] holds, in seconds: that launch reads it within moments.
const RESUMED_FOR: u64 = 120;

/// Whether this launch is the one an update has just started again, by its mark
/// ([`ENV_RESUMED`], when that was). The client inherits the mark, and so does every restart from
/// inside it, for days: an old one (or the `1` of builds up to 1.6.13) must not keep the next
/// update out.
fn just_resumed(mark: Option<&str>, now: u64) -> bool {
    mark.and_then(|m| m.parse::<u64>().ok())
        .is_some_and(|at| now.abs_diff(at) <= RESUMED_FOR)
}

/// Start of `phoecord launch` (the "Discord Phoenix (PhoeCord)" shortcut): a downloaded, verified
/// update is installed first when no Discord runs ([`update::apply_at_launch`]); the setup then
/// starts this launch again through the new build (`/LAUNCHCLIENT`, [`resume_launch`]). `env` is
/// what picked the client and must come back with it. `true`: the setup took over, exit now.
/// Any failure is logged and kept for the window, and the client starts with this build.
pub fn at_launch_start(paths: &Paths, l10n: &Localizer, env: Vec<(String, String)>) -> bool {
    // PhoeCord is updated by the main launch, not by a profile's.
    if phoecord_core::profile::current().is_some() {
        return false;
    }
    let fetch = HttpFetch;
    let Some(u) = updater(paths, &fetch) else {
        return false;
    };
    say_applied(&u, l10n);
    if just_resumed(std::env::var(ENV_RESUMED).ok().as_deref(), update::now()) {
        return false;
    }
    if u.being_applied() {
        return leave_to_running_setup(paths, l10n, &u, env);
    }
    let auto = auto_enabled(paths);
    let ready = if auto {
        u.ready().unwrap_or_else(|e| {
            tracing::warn!("update not applied: {e:#}");
            None
        })
    } else {
        None
    };
    // Listing the processes takes a moment: only when there is something to install.
    let running = ready.is_some() && update::discord_running();
    let (p, file) = match (
        update::apply_at_launch(auto, ready.is_some(), running),
        ready,
    ) {
        (Ok(()), Some(r)) => r,
        (Err(LaunchSkip::ClientRunning), Some((p, _))) => {
            println!(
                "{}",
                tf(
                    l10n,
                    "cli-upgrade-later-client-running",
                    &[("version", &p.version)]
                )
            );
            return false;
        }
        _ => return false,
    };
    let Some(window) = window_exe() else {
        return false;
    };
    let Some(actions) = update::plan(&u.kind, &file, Who::Launch, &window) else {
        return false;
    };
    let Some(lock) = u.lock(&p) else {
        // Another start was faster.
        return u.being_applied() && leave_to_running_setup(paths, l10n, &u, env);
    };
    if !keep_this_launch(paths, env) {
        return false;
    }
    println!(
        "{}",
        tf(
            l10n,
            "cli-upgrade-installing-launch",
            &[("version", &p.version)]
        )
    );
    let _ = u.begin_apply();
    // A window that says so while the setup runs: it closes when the client starts
    // ([`splash_done`]). Only a setup shows one (Windows); a failure to open it is only logged.
    if matches!(u.kind, update::Kind::Nsis)
        && let Err(e) = update_splash::start(
            &paths.data,
            &window,
            &p.version,
            l10n.language(),
            update::now(),
        )
    {
        tracing::warn!("no update splash: {e:#}");
    }
    match update::execute(&actions, lock) {
        Ok(_) => true,
        Err(e) => {
            let why = format!("{e:#}");
            let _ = u.record_error(&why);
            let _ = update::take_relaunch(&paths.data, update::now());
            update_splash::finish(
                &paths.data,
                update::now(),
                &update_splash::Outcome::Failed { why: why.clone() },
            );
            eprintln!("{}", tf(l10n, "cli-upgrade-failed", &[("why", &why)]));
            false
        }
    }
}

/// Keeps this launch for the setup to start again (`/LAUNCHCLIENT`). `false`: it cannot be kept.
fn keep_this_launch(paths: &Paths, env: Vec<(String, String)>) -> bool {
    let Some(args) = std::env::args_os()
        .skip(1)
        .map(|a| a.into_string().ok())
        .collect::<Option<Vec<_>>>()
    else {
        tracing::warn!("update not applied at launch: an argument is not Unicode");
        return false;
    };
    // Only a launch is kept, as its first argument: anything else (a global option
    // before it included) is not resumed after an update, so the update waits for a
    // plain launch instead of handing over to a setup that cannot start this again.
    if args.first().map(String::as_str) != Some("launch") {
        tracing::warn!("update not applied at launch: not a plain launch");
        return false;
    }
    let relaunch = Relaunch {
        args,
        env,
        at: update::now(),
    };
    if let Err(e) = update::save_relaunch(&paths.data, &relaunch) {
        tracing::warn!("update not applied at launch: {e:#}");
        return false;
    }
    true
}

/// A launch while the setup of an update runs (a second click, sign-in): a client started now would
/// lose PhoeCord when the setup replaces it. The setup starts this launch when it is done, also when
/// it ends this process on its way. If it does not, this process does, through the build that is
/// there then. `false`: the setup takes too long, start with this build.
fn leave_to_running_setup(
    paths: &Paths,
    l10n: &Localizer,
    u: &Updater<'_>,
    env: Vec<(String, String)>,
) -> bool {
    let version = u.state().pending.map(|p| p.version).unwrap_or_default();
    println!(
        "{}",
        tf(
            l10n,
            "cli-upgrade-installing-launch",
            &[("version", &version)]
        )
    );
    if !keep_this_launch(paths, env) {
        return false;
    }
    if u.wait_applied() {
        // Does nothing when the setup has started it already.
        return resume_launch(paths, l10n)
            .inspect_err(|e| tracing::warn!("the launch did not go on after the update: {e:#}"))
            .is_ok();
    }
    tracing::warn!("the PhoeCord update is still being installed; starting without it");
    update::take_relaunch(&paths.data, update::now()).is_none()
}

/// The client of `phoecord launch` is starting: closes the update splash, if one is up
/// ([`update_splash::finish`] does nothing otherwise).
pub fn splash_done(paths: &Paths) {
    update_splash::finish(&paths.data, update::now(), &update_splash::Outcome::Started);
}

/// Lets a downloaded update read the client before it is put in ([`phoecord_installer::warm`]).
fn read_ahead(paths: &Paths, u: &Updater<'_>) {
    if auto_enabled(paths) {
        phoecord_installer::warm::before_update(u, &crate::warmable(paths));
    }
}

/// After the client of `phoecord launch` is running: when the last look for a PhoeCord release is
/// an hour or more old ([`update::launch_check_due`]; the shortcut may be the only thing that
/// starts PhoeCord for hours), look now with a short budget ([`update::LaunchFetch`]), on a thread
/// of its own. Never before the client starts (2026-12-12: the check held Discord's window by up
/// to 5 s). A release found is downloaded and verified here and installed by the next launch
/// ([`at_launch_start`]) or `phoecord run`; a lookup that fails or times out is only logged.
pub fn spawn_launch_check(paths: &Paths) -> std::thread::JoinHandle<()> {
    let paths = Paths {
        config: paths.config.clone(),
        data: paths.data.clone(),
    };
    std::thread::spawn(move || {
        if phoecord_core::profile::current().is_some() {
            return;
        }
        let fetch = HttpFetch;
        let Some(u) = updater(&paths, &fetch) else {
            return;
        };
        if !update::launch_check_due(auto_enabled(&paths), &u.state(), update::now()) {
            return;
        }
        let began = std::time::Instant::now();
        let quick = update::LaunchFetch::new();
        let Some(q) = updater(&paths, &quick) else {
            return;
        };
        match q.check(update::now(), false) {
            Ok(Checked::Ready(p)) => {
                tracing::info!("PhoeCord {} is downloaded", p.version);
                read_ahead(&paths, &q);
            }
            Ok(Checked::Manual { version, page }) => {
                tracing::info!("PhoeCord {version} is out: {page}")
            }
            Ok(_) => {}
            Err(e) => tracing::warn!("update check at launch: {e:#}"),
        }
        tracing::info!(
            "launch timing: update check after the client started: {} ms (off the start path)",
            began.elapsed().as_millis()
        );
    })
}

/// Environment a resumed launch never inherits: loader injection, and the update
/// mirror override. The relaunch file's own environment is already allowlisted to
/// the client and build pickers ([`update::relaunch_is_valid`]); this is the setup's
/// environment, which the resumed launch would otherwise take as it stands.
const RESUME_ENV_REMOVE: &[&str] = &[
    "LD_PRELOAD",
    "LD_LIBRARY_PATH",
    "LD_AUDIT",
    "DYLD_INSERT_LIBRARIES",
    "DYLD_LIBRARY_PATH",
    "DYLD_FRAMEWORK_PATH",
    "DYLD_FALLBACK_LIBRARY_PATH",
    "DYLD_FALLBACK_FRAMEWORK_PATH",
    "PHOECORD_UPDATE_URL",
    "PHOECORD_DETACHED",
];

/// `phoecord resume-launch` (the setup's `/LAUNCHCLIENT`): start the launch that handed over to
/// the update, with its arguments and environment, through this (new) build. It never installs
/// an update itself ([`ENV_RESUMED`]).
pub fn resume_launch(paths: &Paths, l10n: &Localizer) -> Result<()> {
    let now = update::now();
    // `take_relaunch` already refuses a record that is not a plain, fresh launch
    // with allowlisted options and environment; decided again here, where what it
    // names is started, so this path never trusts the file on its own.
    let Some(r) =
        update::take_relaunch(&paths.data, now).filter(|r| update::relaunch_is_valid(r, now))
    else {
        println!("{}", l10n.t("cli-resume-launch-none"));
        return Ok(());
    };
    let exe = std::env::current_exe()?;
    let mut cmd = std::process::Command::new(exe);
    cmd.args(&r.args)
        .envs(r.env)
        .env(ENV_RESUMED, now.to_string());
    for name in RESUME_ENV_REMOVE {
        cmd.env_remove(name);
    }
    crate::hide_console(&mut cmd);
    cmd.spawn()?;
    Ok(())
}

/// `phoecord upgrade`: check now (ignoring the hourly limit) and download a newer release.
pub fn run(paths: &Paths, l10n: &Localizer) -> Result<()> {
    let fetch = HttpFetch;
    let Some(u) = updater(paths, &fetch) else {
        anyhow::bail!(tf(
            l10n,
            "cli-upgrade-check-failed",
            &[("why", "the running program's own path is unavailable")]
        ));
    };
    if let Some(a) = u.settle()? {
        println!(
            "{}",
            tf(
                l10n,
                "cli-upgrade-applied",
                &[("from", &a.from), ("to", &a.to)]
            )
        );
    }
    let current = update::current_version().to_string();
    match u.check(update::now(), true) {
        Ok(Checked::Portable) => println!("{}", l10n.t("cli-upgrade-portable")),
        Ok(Checked::UpToDate | Checked::NotDue) => {
            println!(
                "{}",
                tf(l10n, "cli-upgrade-up-to-date", &[("version", &current)])
            );
        }
        Ok(Checked::Ready(p)) => {
            println!(
                "{}",
                tf(l10n, "cli-upgrade-ready", &[("version", &p.version)])
            );
            if !auto_enabled(paths) {
                println!("{}", l10n.t("cli-upgrade-auto-off"));
            }
        }
        Ok(Checked::Manual { version, page }) => {
            println!(
                "{}",
                tf(
                    l10n,
                    "cli-upgrade-manual",
                    &[("version", &version), ("page", &page)]
                )
            );
        }
        Err(e) => {
            let key = if e.downcast_ref::<update::Refused>().is_some() {
                "cli-upgrade-refused"
            } else {
                "cli-upgrade-check-failed"
            };
            anyhow::bail!(tf(l10n, key, &[("why", &format!("{e:#}"))]))
        }
    }
    Ok(())
}

fn stop_all() -> Result<Vec<u32>> {
    let env = Env::system()?;
    phoecord_installer::uninstall::stop_phoecord(&env, &RealSystem)
}

/// `phoecord stop`: stop the running PhoeCord processes of this install (the Windows setup runs
/// it before it replaces files).
pub fn stop(l10n: &Localizer) -> Result<()> {
    let pids = stop_all()?;
    if pids.is_empty() {
        println!("{}", l10n.t("cli-stop-none"));
    }
    for pid in pids {
        println!(
            "{}",
            tf(l10n, "cli-uninstall-stopped", &[("pid", &pid.to_string())])
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unreadable_config_does_not_turn_auto_update_on() {
        let t = tempfile::tempdir().unwrap();
        let paths = Paths {
            config: t.path().join("config.toml"),
            data: t.path().to_path_buf(),
        };
        assert!(auto_enabled(&paths), "no config yet: the default");
        std::fs::write(&paths.config, "this is [not toml").unwrap();
        assert!(
            !auto_enabled(&paths),
            "a config that cannot be read may hold auto = false"
        );
    }

    #[test]
    fn only_the_launch_an_update_started_skips_the_next_update() {
        assert!(just_resumed(Some("1000"), 1000));
        assert!(just_resumed(Some("1000"), 1000 + RESUMED_FOR));
        // Inherited by a restart from inside the client, hours later.
        assert!(!just_resumed(Some("1000"), 1001 + RESUMED_FOR));
        // The mark of builds up to 1.6.13, still in a running client.
        assert!(!just_resumed(Some("1"), 1_798_470_000));
        assert!(!just_resumed(Some("x"), 1000));
        assert!(!just_resumed(None, 1000));
    }

    #[test]
    fn a_resumed_launch_inherits_no_injection_or_mirror_environment() {
        for name in ["LD_PRELOAD", "DYLD_INSERT_LIBRARIES", "PHOECORD_UPDATE_URL"] {
            assert!(RESUME_ENV_REMOVE.contains(&name), "{name}");
        }
        // What picks the client and its build is the relaunch record's to pass.
        assert!(!RESUME_ENV_REMOVE.contains(&"PHOECORD_CLIENT"));
        assert!(!RESUME_ENV_REMOVE.contains(&"PHOECORD_BUILD"));
    }
}
