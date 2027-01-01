//! The install steps in order: the data folder, the menu shortcut, and (Windows) opening
//! Discord through PhoeCord at sign-in. Each step is idempotent and logged to `install.log`;
//! see [`crate::uninstall::uninstall_all`] for the way back.

use crate::Channel;
use crate::log::{Entry, InstallLog, create_dir_logged};
use crate::shortcut::{Outcome, Target, install_target_shortcut};
use crate::system::{Env, Os, System};
use anyhow::Result;

#[derive(Debug)]
pub struct InstallReport {
    /// Everything now recorded in the log (earlier runs included).
    pub log: Vec<Entry>,
    /// Number of log lines this run added; 0 means everything was already in place.
    pub added: usize,
    /// What happened to the menu shortcut.
    pub shortcut: Outcome,
    /// What happened to "open Discord with PhoeCord at sign-in"; `None`: no install was chosen.
    pub discord_autostart: Option<crate::discord_autostart::Outcome>,
}

/// Make the data folder. Stops at the first failing step; what was done before it stays logged,
/// so `uninstall_all` still undoes it.
pub fn install(env: &Env, sys: &dyn System) -> Result<InstallReport> {
    install_with(env, sys, None)
}

/// [`install`], and with a `channel` also a menu shortcut that starts that client through
/// PhoeCord.
pub fn install_with(
    env: &Env,
    sys: &dyn System,
    channel: Option<Channel>,
) -> Result<InstallReport> {
    install_with_progress(env, sys, channel, &mut |_, _| {})
}

/// One step of [`install_with_progress`], in the order they run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// The menu shortcut for the chosen channel.
    Shortcut,
    /// Windows: open Discord through PhoeCord at sign-in instead of Discord's own Run value.
    DiscordAutostart,
}

impl Phase {
    pub const ALL: [Phase; 2] = [Phase::Shortcut, Phase::DiscordAutostart];
}

/// Where a [`Phase`] is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PhaseState {
    Started,
    Done,
    /// Nothing to do (no channel chosen, or no shortcut on this OS).
    Skipped,
    /// The step failed with this error; the install stops here.
    Failed(String),
}

/// [`install_with`], telling `on` when each [`Phase`] starts and ends (for a progress view).
pub fn install_with_progress(
    env: &Env,
    sys: &dyn System,
    channel: Option<Channel>,
    on: &mut dyn FnMut(Phase, PhaseState),
) -> Result<InstallReport> {
    let target = channel.map(|channel| Target {
        channel,
        root: None,
    });
    install_target_with_progress(env, sys, target.as_ref(), on)
}

/// [`install_with_progress`] for one exact install: a [`Target`] with a folder gets the shortcut
/// that starts that folder, not the one of the channel's first install.
pub fn install_target_with_progress(
    env: &Env,
    sys: &dyn System,
    target: Option<&Target>,
    on: &mut dyn FnMut(Phase, PhaseState),
) -> Result<InstallReport> {
    fn step<T>(
        on: &mut dyn FnMut(Phase, PhaseState),
        phase: Phase,
        f: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        on(phase, PhaseState::Started);
        match f() {
            Ok(v) => {
                on(phase, PhaseState::Done);
                Ok(v)
            }
            Err(e) => {
                on(phase, PhaseState::Failed(format!("{e:#}")));
                Err(e)
            }
        }
    }
    let log = InstallLog::in_dir(&env.data_dir);
    let before = log.read()?.len();
    // The data folder first: the log lives in it, and the shortcut step logs into it.
    create_dir_logged(&log, &env.data_dir)?;
    cleanup_legacy_proxy(env, sys, &log.read()?);
    let shortcut = match target {
        Some(_) if env.portable => {
            env.skip_host_write("shortcuts (Start menu, desktop, .desktop entries)");
            on(Phase::Shortcut, PhaseState::Skipped);
            Outcome::Unsupported(env.os)
        }
        Some(t) => {
            let o = step(on, Phase::Shortcut, || {
                install_target_shortcut(env, sys, &log, t)
            })?;
            if matches!(o, Outcome::Unsupported(_)) {
                on(Phase::Shortcut, PhaseState::Skipped);
            }
            o
        }
        None => {
            on(Phase::Shortcut, PhaseState::Skipped);
            Outcome::NotRequested
        }
    };
    // The chosen install, opened at sign-in instead of Discord's own Run value. On by default;
    // the user's "off" (the Settings switch, `--no-discord-autostart`) is kept and respected.
    let discord_autostart = match target {
        Some(t)
            if env.os == Os::Windows
                && !env.portable
                && !crate::discord_autostart::opted_out(env) =>
        {
            Some(step(on, Phase::DiscordAutostart, || {
                crate::discord_autostart::enable(env, sys, &log, t)
            })?)
        }
        _ => {
            on(Phase::DiscordAutostart, PhaseState::Skipped);
            None
        }
    };
    let entries = log.read()?;
    Ok(InstallReport {
        // Another run may have rewritten the log meanwhile; that is not a negative count.
        added: entries.len().saturating_sub(before),
        shortcut,
        discord_autostart,
        log: entries,
    })
}

/// What the removed proxy left behind, taken off at setup instead of only at uninstall:
/// its sign-in Run value (which starts an old `phoecord run`, whose first act is the
/// "local CA is not in your trust store" dialog), the CA in the OS trust stores, the
/// `ca.pem`/`ca.key` pair in the data folder, and the flow service with its driver,
/// which can keep steering connections at the old proxy (and its now-untrusted CA) long
/// after the proxy itself is gone. Only when the install log or the data folder shows
/// an older PhoeCord was here, so a fresh setup touches nothing. Best effort: a piece
/// that cannot be removed is logged, never a failed install.
fn cleanup_legacy_proxy(env: &Env, sys: &dyn System, entries: &[Entry]) {
    use crate::log::Step;
    if env.portable {
        return;
    }
    let ca_files: Vec<_> = ["ca.pem", "ca.key"]
        .iter()
        .map(|name| env.data_dir.join(name))
        .filter(|p| p.symlink_metadata().is_ok_and(|m| m.is_file()))
        .collect();
    let logged = entries
        .iter()
        .any(|e| matches!(e.step, Step::CaTrusted { .. } | Step::RunKey { .. }));
    if !logged && ca_files.is_empty() {
        return;
    }
    if env.os == Os::Windows {
        match sys.run_key_list() {
            Ok(values) => {
                for (name, value) in values {
                    // The old proxy's own value, by the name it used and a command that
                    // is PhoeCord's; anything else in the Run key is not ours to delete.
                    if name.eq_ignore_ascii_case("PhoeCord")
                        && value.to_ascii_lowercase().contains("phoecord")
                    {
                        if let Err(e) = sys.run_key_delete(&name) {
                            tracing::warn!("legacy proxy: Run value {name}: {e:#}");
                        }
                        let _ = sys.startup_approved_delete(&name);
                    }
                }
            }
            Err(e) => tracing::warn!("legacy proxy: reading the Run key: {e:#}"),
        }
    }
    if let Err(e) = sys.untrust_ca() {
        tracing::warn!("legacy proxy: taking the old CA out of the trust stores: {e:#}");
    }
    // Nothing installed is not an error and asks nothing; a flow service that is there
    // asks for administrator rights once, here, instead of intercepting forever.
    if env.os == Os::Windows
        && let Err(e) = sys.remove_flow()
    {
        tracing::warn!("legacy proxy: removing the old flow service: {e:#}");
    }
    for path in ca_files {
        if let Err(e) = std::fs::remove_file(&path) {
            tracing::warn!("legacy proxy: removing {}: {e}", path.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log::Step;
    use crate::system::{
        Os,
        fake::{FakeSystem, env},
    };

    fn run(os: Os) -> (tempfile::TempDir, Env, FakeSystem, InstallReport) {
        let t = tempfile::tempdir().unwrap();
        let e = env(os, t.path());
        let sys = FakeSystem::default();
        let r = install(&e, &sys).unwrap();
        (t, e, sys, r)
    }

    #[test]
    fn install_makes_the_data_folder_and_logs_it() {
        for os in [Os::Windows, Os::MacOs, Os::Linux] {
            let (_t, e, sys, r) = run(os);
            assert!(e.data_dir.is_dir(), "{os:?}");
            assert!(sys.calls().is_empty(), "{os:?}: {:?}", sys.calls());
            let steps: Vec<_> = r.log.iter().map(|e| &e.step).collect();
            assert!(
                steps.contains(&&Step::Dir {
                    path: e.data_dir.clone()
                }),
                "{os:?}: {steps:?}"
            );
            // No CA, no autostart entry: nothing of the removed proxy is made.
            assert!(
                !steps.iter().any(|s| matches!(
                    s,
                    Step::CaTrusted { .. }
                        | Step::RunKey { .. }
                        | Step::LaunchAgent { .. }
                        | Step::SystemdUnit { .. }
                )),
                "{os:?}: {steps:?}"
            );
            assert!(!e.data_dir.join("ca.pem").exists(), "{os:?}");
        }
    }

    #[test]
    fn second_run_changes_nothing() {
        for os in [Os::Windows, Os::MacOs, Os::Linux] {
            let (_t, e, sys, first) = run(os);
            let again = install(&e, &sys).unwrap();
            assert_eq!(again.added, 0, "{os:?}");
            assert_eq!(again.log, first.log, "{os:?}");
            assert!(sys.calls().is_empty(), "{os:?}: {:?}", sys.calls());
        }
    }

    #[test]
    fn progress_reports_every_phase_in_order() {
        let t = tempfile::tempdir().unwrap();
        let e = env(Os::Linux, t.path());
        let mut seen = Vec::new();
        install_with_progress(&e, &FakeSystem::default(), None, &mut |p, s| {
            seen.push((p, s))
        })
        .unwrap();
        assert_eq!(
            seen,
            vec![
                (Phase::Shortcut, PhaseState::Skipped),
                (Phase::DiscordAutostart, PhaseState::Skipped),
            ]
        );
    }

    #[test]
    fn progress_reports_the_failing_phase() {
        let t = tempfile::tempdir().unwrap();
        let e = env(Os::Windows, t.path());
        let sys = FakeSystem::default();
        *sys.fail_on.borrow_mut() = Some("shortcut_create".into());
        let mut last = None;
        let r = install_with_progress(&e, &sys, Some(Channel::Phoenix), &mut |p, s| {
            last = Some((p, s))
        });
        assert!(r.is_err());
        assert!(matches!(
            last,
            Some((Phase::Shortcut, PhaseState::Failed(_)))
        ));
    }

    /// Portable mode (`Env::portable`, injected here): nothing reaches the PC.
    mod portable {
        use super::*;
        use crate::discord_autostart as da;
        use crate::early_access;
        use crate::shortcut::Target;

        fn portable_env(os: Os) -> (tempfile::TempDir, Env, FakeSystem, InstallLog) {
            let t = tempfile::tempdir().unwrap();
            let mut e = env(os, t.path());
            e.portable = true;
            let log = InstallLog::in_dir(&e.data_dir);
            (t, e, FakeSystem::default(), log)
        }

        #[test]
        fn setup_registers_no_autostart_and_no_shortcut() {
            for os in [Os::Windows, Os::MacOs, Os::Linux] {
                let (_t, e, sys, _log) = portable_env(os);
                let target = Target {
                    channel: crate::Channel::Phoenix,
                    root: None,
                };
                let mut phases = Vec::new();
                let r = install_target_with_progress(&e, &sys, Some(&target), &mut |p, s| {
                    phases.push((p, s))
                })
                .unwrap();
                assert!(sys.calls().is_empty(), "{os:?}: {:?}", sys.calls());
                assert!(sys.run_values.borrow().is_empty());
                assert!(r.discord_autostart.is_none());
                assert!(!matches!(r.shortcut, Outcome::Created { .. }));
                assert!(!e.start_menu.exists() && !e.applications_dir.exists());
                assert!(phases.contains(&(Phase::Shortcut, PhaseState::Skipped)));
                assert!(phases.contains(&(Phase::DiscordAutostart, PhaseState::Skipped)));
            }
        }

        #[test]
        fn discord_autostart_is_not_touched() {
            let (_t, e, sys, log) = portable_env(Os::Windows);
            let target = Target {
                channel: crate::Channel::Phoenix,
                root: None,
            };
            sys.run_values
                .borrow_mut()
                .push(("Discord".into(), "C:/Discord/Update.exe".into()));
            assert_eq!(
                da::enable(&e, &sys, &log, &target).unwrap(),
                da::Outcome::Portable
            );
            assert!(da::enforce(&e, &sys).unwrap().is_empty());
            da::disable(&e, &sys, &log).unwrap();
            assert!(sys.calls().is_empty(), "{:?}", sys.calls());
            assert_eq!(sys.run_values.borrow().len(), 1);
            assert!(!e.data_dir.join(da::OPT_OUT_FILE).exists());
        }

        #[test]
        fn no_shortcut_of_any_kind() {
            let (t, e, sys, log) = portable_env(Os::Windows);
            let desktop = t.path().join("Desktop");
            std::fs::create_dir_all(&desktop).unwrap();
            let target = Target {
                channel: crate::Channel::Phoenix,
                root: None,
            };
            assert!(matches!(
                crate::shortcut::install_target_shortcut(&e, &sys, &log, &target).unwrap(),
                Outcome::Unsupported(_)
            ));
            assert!(
                early_access::ensure_shortcuts(&e, &sys, Some(&desktop), Some(t.path()))
                    .unwrap()
                    .is_empty()
            );
            assert!(
                crate::phoenix_release::create_shortcuts(&e, &sys, Some(&desktop))
                    .unwrap()
                    .is_empty()
            );
            assert!(early_access::repair_shortcut_icons(&e, &sys, Some(&desktop), &[]).is_empty());
            let (_t2, linux, sys2, _) = portable_env(Os::Linux);
            assert!(
                early_access::linux_shortcuts(&linux, &[])
                    .unwrap()
                    .is_empty()
            );
            assert!(sys.calls().is_empty() && sys2.calls().is_empty());
            assert_eq!(std::fs::read_dir(&desktop).unwrap().count(), 0);
            assert!(!e.start_menu.exists() && !linux.applications_dir.exists());
        }

        #[test]
        fn the_real_system_refuses_what_a_guard_missed() {
            assert!(crate::system::host_write(true, "the Run key").is_err());
            assert!(crate::system::host_write(false, "the Run key").is_ok());
        }
    }

    #[test]
    fn setup_takes_the_old_proxys_leftovers_off() {
        let t = tempfile::tempdir().unwrap();
        let e = env(Os::Windows, t.path());
        std::fs::create_dir_all(&e.data_dir).unwrap();
        std::fs::write(e.data_dir.join("ca.pem"), b"x").unwrap();
        std::fs::write(e.data_dir.join("ca.key"), b"x").unwrap();
        let log = InstallLog::in_dir(&e.data_dir);
        log.record(Step::CaTrusted {
            ca_pem: e.data_dir.join("ca.pem"),
            fingerprint: None,
        })
        .unwrap();
        log.record(Step::RunKey {
            name: "PhoeCord".into(),
            value: "\"C:\\PhoeCord\\phoecord.exe\" run".into(),
        })
        .unwrap();
        let sys = FakeSystem::default();
        *sys.flow.borrow_mut() = Some(t.path().join("PhoeCord Flow"));
        sys.run_values.borrow_mut().extend([
            (
                "PhoeCord".to_string(),
                "\"C:\\PhoeCord\\phoecord.exe\" run".to_string(),
            ),
            ("Steam".to_string(), "\"C:\\Steam\\steam.exe\"".to_string()),
        ]);
        install(&e, &sys).unwrap();
        assert!(!e.data_dir.join("ca.pem").exists());
        assert!(!e.data_dir.join("ca.key").exists());
        let names: Vec<_> = sys
            .run_values
            .borrow()
            .iter()
            .map(|(n, _)| n.clone())
            .collect();
        assert_eq!(names, ["Steam"]);
        assert!(sys.calls().contains(&"untrust_ca".to_string()));
        // The flow service and its driver go too, not only at uninstall: left behind,
        // they can keep steering connections at the old proxy and its untrusted CA.
        assert!(sys.calls().contains(&"remove_flow".to_string()));
        assert!(sys.flow.borrow().is_none());
    }
}
