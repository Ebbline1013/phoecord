//! What PhoeCord's settings pages ask of Windows (task 2.3.24): open a folder or a link, and
//! restart the client. Behind [`System`], so the pages' models are tested without either.
//!
//! **Restart.** Phoenix gets PhoeCord only when `phoecord launch` injects the loader (2.1.7), so
//! a process that merely starts its own exe again would come back without PhoeCord. The launcher
//! tells the loader where it is ([`ENV_LAUNCHER`]); [`Desktop`] starts it again with
//! `--after-exit <this process>` and ends the client. The new launch waits for the old process to
//! be gone, so Phoenix's single-instance check does not hand it back to the old one. Options
//! given to the first launch on its command line (`--also-inject`) are not repeated. **Not run on
//! Phoenix** (2.5.1).

use crate::choice::{ENV_CACHE, ENV_LAUNCHER, ENV_MODE, ENV_SIGNATURES_HASH};
use std::ffi::OsStr;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// Why the client could not be restarted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RestartError {
    /// This client was not started by a `phoecord launch` that said where it is.
    NoLauncher,
    /// The launcher did not start.
    Failed(String),
}

pub trait System {
    /// Shows `target`, a folder or an `https://` link, in the program Windows has for it.
    fn open(&self, target: &OsStr) -> Result<(), String>;
    /// Starts the client again with PhoeCord and ends this one. On success it does not return
    /// on the real system.
    fn restart_client(&self) -> Result<(), RestartError>;
}

/// The real one.
pub struct Desktop;

impl System for Desktop {
    fn open(&self, target: &OsStr) -> Result<(), String> {
        // Only what the pages mean to show: an https link, or a folder/file
        // that is there. Anything else (a switch for the opener, a program
        // path) is refused rather than handed to the shell's opener.
        let text = target.to_string_lossy();
        let link = text.starts_with("https://");
        if !link && !std::path::Path::new(target).exists() {
            return Err("nothing to open there".to_string());
        }
        if text.starts_with('-') {
            return Err("nothing to open there".to_string());
        }
        Command::new(opener()?)
            .arg(target)
            .spawn()
            .map(drop)
            .map_err(|e| e.to_string())
    }

    fn restart_client(&self) -> Result<(), RestartError> {
        // Absolute only, as the entry points judge it: a relative launcher
        // would be resolved against whatever folder the client stands in.
        let launcher = std::env::var_os(ENV_LAUNCHER)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute() && p.is_file())
            .ok_or(RestartError::NoLauncher)?;
        let mut command = relaunch(&launcher, std::process::id());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            use windows_sys::Win32::System::Threading::{
                CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW,
            };
            command.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
        }
        command
            .spawn()
            .map_err(|e| RestartError::Failed(e.to_string()))?;
        std::process::exit(0)
    }
}

/// The program that shows a folder or a link.
fn opener() -> Result<PathBuf, String> {
    #[cfg(windows)]
    {
        // By full path: a bare "explorer" would be looked for beside the client's exe first.
        let windows = PathBuf::from(std::env::var_os("SystemRoot").ok_or("SystemRoot is not set")?);
        if !windows.is_absolute() {
            return Err("SystemRoot is not an absolute path".to_string());
        }
        Ok(windows.join("explorer.exe"))
    }
    #[cfg(target_os = "macos")]
    {
        super::system_program("open").ok_or_else(|| "no system opener".to_string())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        // By absolute path, as on Windows: a bare "xdg-open" would be looked for on
        // the client's `PATH` first.
        super::system_program("xdg-open")
            .ok_or_else(|| "xdg-open is not installed in a system folder".to_string())
    }
}

/// `phoecord launch --channel phoenix --after-exit <pid>`, without the variables the first launch
/// set for this client.
fn relaunch(launcher: &std::path::Path, pid: u32) -> Command {
    let mut c = Command::new(launcher);
    c.args(["launch", "--channel", "phoenix", "--after-exit"])
        .arg(pid.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    for name in [ENV_MODE, ENV_CACHE, ENV_SIGNATURES_HASH, ENV_LAUNCHER] {
        c.env_remove(name);
    }
    c
}

#[cfg(test)]
pub(crate) mod fake {
    use super::*;
    use std::cell::RefCell;

    /// Notes what it was asked; `restart` is its answer to a restart.
    pub struct Fake {
        pub opened: RefCell<Vec<String>>,
        pub restarts: RefCell<u32>,
        pub restart: Result<(), RestartError>,
    }

    impl Default for Fake {
        fn default() -> Fake {
            Fake {
                opened: RefCell::default(),
                restarts: RefCell::default(),
                restart: Ok(()),
            }
        }
    }

    impl System for Fake {
        fn open(&self, target: &OsStr) -> Result<(), String> {
            self.opened
                .borrow_mut()
                .push(target.to_string_lossy().into_owned());
            Ok(())
        }

        fn restart_client(&self) -> Result<(), RestartError> {
            *self.restarts.borrow_mut() += 1;
            self.restart.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_open_with_the_systems_own_opener() {
        let name = if cfg!(windows) {
            "explorer.exe"
        } else if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        // Where the opener is installed, it is answered by absolute path, never as a
        // bare name for `PATH` to resolve; a Linux without `xdg-open` says so.
        match opener() {
            Ok(path) => {
                assert!(path.is_absolute(), "{path:?}");
                assert_eq!(path.file_name().unwrap(), name);
            }
            Err(why) => {
                #[cfg(any(windows, target_os = "macos"))]
                panic!("the opener is always there: {why}");
                #[cfg(not(any(windows, target_os = "macos")))]
                let _ = why;
            }
        }
    }

    fn removed(c: &Command) -> Vec<String> {
        c.get_envs()
            .filter(|(_, v)| v.is_none())
            .map(|(k, _)| k.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn the_relaunch_waits_for_this_client_and_drops_the_launch_variables() {
        let c = relaunch("phoecord.exe".as_ref(), 42);
        let args: Vec<_> = c.get_args().map(|a| a.to_string_lossy()).collect();
        assert_eq!(
            args,
            ["launch", "--channel", "phoenix", "--after-exit", "42"]
        );
        let gone = removed(&c);
        assert!(gone.iter().any(|k| k == ENV_MODE));
        assert!(
            !gone.iter().any(|k| k.eq_ignore_ascii_case("https_proxy")),
            "a proxy variable is the user's own"
        );
    }
}
