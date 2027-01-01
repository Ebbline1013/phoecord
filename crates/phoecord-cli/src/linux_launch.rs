//! `phoecord launch --channel phoenix` on Linux (task 3.4.3) and macOS (P.89, the same steps with
//! `DYLD_INSERT_LIBRARIES` into PhoeCord's re-signed copy, `phoecord_installer::mac_copy`): Discord Phoenix started with
//! PhoeCord's loader preloaded (`LD_PRELOAD`), the same `PHOECORD_*` variables as the Windows
//! launch.
//!
//! The client itself (`Client { exe, root }`) is what discovery found (task 3.4.5); this module only
//! starts it. The pieces are plain functions, tested on every OS; `main.rs` calls them on Linux.
//!
//! - **Loader.** `libphoecord_loader.so` where `phoecord_installer::loader::default_source` finds
//!   it (beside the `phoecord` binary, in its `loader` folder, or where the `.deb` / `.rpm` put it).
//! - **Transport.** In-process only, as on Windows: there is no proxy any more.
//! - **No gate-only.** Linux Phoenix has no access screen to pass, so every start is a full one;
//!   `PHOECORD_GATE_ONLY` inherited from a Windows-style restart is removed from the client's
//!   environment.
//! - **Process.** Started from its install folder; the `Child` is kept so `launch` can wait for
//!   it ([`wait_exit`]); a process that is not our child (a restart's `--after-exit`) is waited
//!   for through `/proc`.

use anyhow::{Context, Result};
use phoecord_installer::phoenix::{Choice, Injected, Why};
use phoecord_loader::choice::{ENV_GATE_ONLY, ENV_LAUNCHER};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

/// The start of a full launch: [`phoecord_installer::phoenix::injected`]'s variables
/// (the check cache) for an in-process start.
pub fn full(
    client: &phoecord_installer::discover::Client,
    loader: &Path,
    cache: &Path,
    also: &[PathBuf],
) -> Option<Injected> {
    // Nothing relative and nothing the preload variable would split ever reaches it,
    // whoever built the list: a relative entry resolves against the client's folder.
    let holdable = |p: &Path| {
        p.is_absolute()
            && p.to_str().is_some_and(|t| {
                !t.contains(':')
                    && !t.chars().any(char::is_control)
                    && !(cfg!(target_os = "linux") && t.contains(' '))
            })
    };
    if !holdable(loader) || !also.iter().all(|p| holdable(p)) {
        return None;
    }
    let choice = Choice {
        why: Why::Forced,
        missing: Vec::new(),
        loader: Some(loader.to_path_buf()),
        signatures_hash: None,
        cache_error: None,
    };
    phoecord_installer::phoenix::injected(client, &choice, cache, also)
}

/// The preload variable for a start: PhoeCord's loader first, then the user's
/// other libraries, then what the variable already held. `ld.so` splits
/// `LD_PRELOAD` at colons and spaces; dyld splits `DYLD_INSERT_LIBRARIES` at
/// colons only, so a space in a macOS path is part of the path, not a cut.
pub fn preload(dll: &Path, also: &[PathBuf], existing: Option<&str>) -> String {
    preload_split(dll, also, existing, cfg!(target_os = "linux"))
}

fn preload_split(
    dll: &Path,
    also: &[PathBuf],
    existing: Option<&str>,
    space_splits: bool,
) -> String {
    let mut parts: Vec<String> = std::iter::once(dll)
        .chain(also.iter().map(PathBuf::as_path))
        .map(|p| p.display().to_string())
        .collect();
    // What the variable already held is kept only as absolute paths: a relative entry
    // would be searched for in the client's folder, which is not the caller's to offer.
    let held = existing.unwrap_or("");
    let entries: Vec<&str> = if space_splits {
        held.split([':', ' ']).collect()
    } else {
        held.split(':').collect()
    };
    for p in entries
        .into_iter()
        .filter(|p| p.starts_with('/') && !p.chars().any(char::is_control))
    {
        if !parts.iter().any(|q| q == p) {
            parts.push(p.to_string());
        }
    }
    parts.join(":")
}

/// `loader` by a path `LD_PRELOAD` can hold. The linker splits the variable at spaces and colons and
/// has no way to quote one, so a PhoeCord unpacked in "My programs" would start Discord without
/// its loader: such a loader is preloaded through a link in `data`, made anew each time. The path
/// itself when the link cannot be made or the data folder has such a name too.
#[cfg(target_os = "linux")]
pub fn preloadable(loader: &Path, data: &Path) -> PathBuf {
    let splits = |p: &Path| p.to_string_lossy().contains([' ', ':']);
    if !splits(loader) {
        return loader.to_path_buf();
    }
    let link = data.join(phoecord_installer::loader::PRELOAD_LINK);
    let made = if splits(data) {
        Err(std::io::Error::other("the data folder has one too"))
    } else {
        // Renamed over the old one: another start may be reading it. The link is made
        // under a random name first, so a link planted at a guessable one is never
        // renamed into place pointing somewhere else.
        let target = std::fs::canonicalize(loader).unwrap_or_else(|_| loader.to_path_buf());
        // The link's folder may not exist yet on a first start: making it is
        // the difference between the loader loading and a plain start.
        let mut done = match std::fs::create_dir_all(data) {
            Ok(()) => Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists)),
            Err(e) => Err(e),
        };
        for _ in 0..64 {
            if done
                .as_ref()
                .is_err_and(|e| e.kind() != std::io::ErrorKind::AlreadyExists)
            {
                break;
            }
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let new = link.with_extension(format!("{}-{nanos:x}.new", std::process::id()));
            match std::os::unix::fs::symlink(&target, &new) {
                Ok(()) => {
                    done = std::fs::rename(&new, &link);
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => done = Err(e),
                Err(e) => {
                    done = Err(e);
                    break;
                }
            }
        }
        done
    };
    match made {
        Ok(()) => link,
        Err(e) => {
            tracing::warn!(
                "Discord will start without PhoeCord: LD_PRELOAD cannot hold {} (a space or a \
                 colon in it): {e}",
                loader.display()
            );
            loader.to_path_buf()
        }
    }
}

/// The folder the client starts in: its install folder (`phoenix-x.y.z`), the parent of `bin` for
/// the ELF itself.
pub fn work_dir(exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    match (dir.file_name(), dir.parent()) {
        (Some(n), Some(up)) if n == "bin" => Some(up.to_path_buf()),
        _ => Some(dir.to_path_buf()),
    }
}

/// The variable the dynamic linker reads the libraries to insert from: `LD_PRELOAD` on Linux,
/// `DYLD_INSERT_LIBRARIES` on macOS (colon-separated there).
pub const PRELOAD_VAR: &str = if cfg!(target_os = "macos") {
    "DYLD_INSERT_LIBRARIES"
} else {
    "LD_PRELOAD"
};

/// The command for `s`: its exe, arguments and variables, `LD_PRELOAD`, and where the settings
/// page's "Restart Discord" finds this program again ([`ENV_LAUNCHER`]).
pub fn command(
    s: &Injected,
    existing_preload: Option<&str>,
    launcher: Option<&Path>,
) -> std::process::Command {
    let mut c = std::process::Command::new(&s.exe);
    c.args(&s.args);
    c.envs(s.env.iter().map(|(k, v)| (k, v)));
    if let Some(path) = phoecord_installer::launch::sanitized_path() {
        c.env("PATH", path);
    }
    c.env(PRELOAD_VAR, preload(&s.dll, &s.also, existing_preload));
    c.env_remove(ENV_GATE_ONLY);
    if let Some(l) = launcher {
        c.env(ENV_LAUNCHER, l);
    }
    if let Some(d) = work_dir(&s.exe) {
        c.current_dir(d);
    }
    c
}

/// Bakes `s`'s variables into the copy's bundle as `LSEnvironment` (`mac_copy::bake_run_env`), so a
/// relaunch through LaunchServices (Phoenix's Cmd+R / "Restart Discord") carries the loader and does not fall to "No Access". The same set [`command`] applies: `s.env`, the loader in
/// [`PRELOAD_VAR`], and the launcher. Best-effort — a failure is logged, never fatal.
#[cfg(target_os = "macos")]
fn bake_macos_restart_env(s: &Injected, existing: Option<&str>, launcher: Option<&Path>) {
    let Some(bundle) = phoecord_installer::mac_copy::bundle_of(&s.exe) else {
        return;
    };
    let mut vars: Vec<(String, String)> = s.env.clone();
    vars.push((PRELOAD_VAR.to_string(), preload(&s.dll, &s.also, existing)));
    if let Some(l) = launcher.and_then(Path::to_str) {
        vars.push((ENV_LAUNCHER.to_string(), l.to_string()));
    }
    if let Err(e) = phoecord_installer::mac_copy::bake_run_env(&bundle, &vars) {
        eprintln!("phoecord: could not prepare the copy for Cmd+R restart: {e:#}");
    }
}

/// What asking LaunchServices to start the copy came to. `Unknown` is kept
/// apart from `NotStarted`: `open` said it started, so starting another copy
/// directly would run two clients.
#[cfg(target_os = "macos")]
enum LaunchServices {
    Started(u32),
    NotStarted,
    Unknown,
}

/// macOS: starts the copy in `s.exe` with `open -n`. The loader variables travel in
/// the bundle's `LSEnvironment` ([`bake_macos_restart_env`]), the arguments through `--args`.
#[cfg(target_os = "macos")]
fn open_through_launch_services(s: &Injected) -> LaunchServices {
    let Some(bundle) = phoecord_installer::mac_copy::bundle_of(&s.exe) else {
        return LaunchServices::NotStarted;
    };
    let exe = s.exe.to_string_lossy().into_owned();
    let before = pids_of(&exe);
    let status = helper("/usr/bin/open")
        .arg("-n")
        .arg(&bundle)
        .arg("--args")
        .args(&s.args)
        .status();
    match status {
        Ok(status) if status.success() => {}
        _ => return LaunchServices::NotStarted,
    }
    for _ in 0..100 {
        if let Some(pid) = pids_of(&exe).into_iter().find(|p| !before.contains(p)) {
            return LaunchServices::Started(pid);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    LaunchServices::Unknown
}

/// `text` as a literal `pgrep -f` pattern: a path's `.`, `+`, `(` and friends
/// are not regex here, and unescaped they match the wrong command lines (or
/// none, which once read as "the client never showed up").
#[cfg(any(target_os = "macos", test))]
fn literal_pattern(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(
            c,
            '.' | '+' | '*' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '^' | '$' | '|' | '\\'
        ) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The ids of the processes whose command line holds `exe` (macOS).
#[cfg(target_os = "macos")]
fn pids_of(exe: &str) -> Vec<u32> {
    let out = helper("/usr/bin/pgrep")
        .args(["-f", "--", &literal_pattern(exe)])
        .output();
    out.map(|o| {
        String::from_utf8_lossy(&o.stdout)
            .lines()
            .filter_map(|l| l.trim().parse().ok())
            .collect()
    })
    .unwrap_or_default()
}

/// A system helper by absolute path, with a fixed child `PATH` and no preload
/// variables of ours or the parent's reaching it.
fn helper(program: &str) -> std::process::Command {
    let mut c = std::process::Command::new(program);
    c.env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin");
    c.env_remove("LD_PRELOAD");
    c.env_remove("DYLD_INSERT_LIBRARIES");
    c
}

/// The clients this process started, so [`wait_exit`] can reap them.
fn children() -> &'static Mutex<HashMap<u32, std::process::Child>> {
    static C: std::sync::OnceLock<Mutex<HashMap<u32, std::process::Child>>> =
        std::sync::OnceLock::new();
    C.get_or_init(Default::default)
}

/// Starts `s` with the loader preloaded; returns the process id.
pub fn spawn(s: &Injected) -> Result<u32> {
    let launcher = std::env::current_exe().ok();
    let existing = std::env::var(PRELOAD_VAR).ok();
    // macOS: bake the same variables into the copy's bundle so Phoenix's own restart (Cmd+R, which
    // reopens the bundle through LaunchServices and does not inherit this process's environment)
    // brings the loader back instead of falling to "No Access" (P.89). Best-effort: a failure here
    // only costs the restart's loader, not the launch.
    #[cfg(target_os = "macos")]
    {
        bake_macos_restart_env(s, existing.as_deref(), launcher.as_deref());
        // Through LaunchServices, so the copy is its own responsible process: a child of
        // PhoeCord.app would make macOS ask for permissions in PhoeCord's name (Input Monitoring)
        // and deny its reads of Discord's data folder ("No Access" at start).
        match open_through_launch_services(s) {
            LaunchServices::Started(pid) => return Ok(pid),
            LaunchServices::NotStarted => {}
            // `open` started it but its pid never showed: a direct start here
            // would be a second client, so this start stops instead.
            LaunchServices::Unknown => {
                anyhow::bail!(
                    "Discord Phoenix was started through LaunchServices but its process                      could not be found; not starting a second copy"
                );
            }
        }
    }
    let child = command(s, existing.as_deref(), launcher.as_deref())
        .spawn()
        .with_context(|| format!("starting {}", s.exe.display()))?;
    let pid = child.id();
    if let Ok(mut c) = children().lock() {
        c.insert(pid, child);
    }
    Ok(pid)
}

/// Blocks until the process `pid` ends; its exit code when it was started by [`spawn`] (a
/// signal's end is `128 + signal`, as a shell says it), else 0 once it is gone.
pub fn wait_exit(pid: u32) -> Result<u32> {
    let child = children().lock().ok().and_then(|mut c| c.remove(&pid));
    if let Some(mut child) = child {
        let status = child
            .wait()
            .with_context(|| format!("waiting for process {pid}"))?;
        use std::os::unix::process::ExitStatusExt;
        let code = status
            .code()
            .or_else(|| status.signal().map(|s| 128 + s))
            .unwrap_or(0);
        return Ok(u32::try_from(code).unwrap_or(0));
    }
    while running(pid) {
        std::thread::sleep(Duration::from_millis(250));
    }
    Ok(0)
}

/// Whether the process `pid` (not our child) still runs: through `/proc` on Linux, `ps` on macOS.
fn running(pid: u32) -> bool {
    if cfg!(target_os = "linux") {
        let proc = PathBuf::from(format!("/proc/{pid}"));
        return proc.exists() && !is_zombie(&proc);
    }
    helper("/bin/ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .is_ok_and(|o| {
            let stat = String::from_utf8_lossy(&o.stdout);
            o.status.success() && !stat.trim().is_empty() && !stat.trim().starts_with('Z')
        })
}

/// A process that has ended but was not reaped yet (`Z` in `/proc/<pid>/stat`).
fn is_zombie(proc: &Path) -> bool {
    std::fs::read_to_string(proc.join("stat"))
        .ok()
        .and_then(|s| {
            s.rsplit_once(')')
                .map(|(_, r)| r.trim_start().starts_with('Z'))
        })
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use phoecord_installer::Channel;
    use phoecord_installer::discover::{Client, Source};

    fn client() -> Client {
        Client {
            channel: Channel::Phoenix,
            source: Source::Native,
            root: PathBuf::from("/home/u/.config/discord/phoenix-2.0.101321"),
            exe: PathBuf::from("/home/u/.config/discord/phoenix-2.0.101321/Discord"),
            version: Some("2.0.101321".into()),
        }
    }

    #[test]
    fn a_full_start_is_in_process() {
        let so = Path::new("/opt/phoecord/loader/libphoecord_loader.so");
        let s = full(&client(), so, Path::new("/data/phoenix-check.json"), &[]).unwrap();
        let env: HashMap<_, _> = s.env.iter().cloned().collect();
        assert!(
            !env.contains_key("PHOECORD_TRANSPORT"),
            "no transport variable"
        );
        assert_eq!(
            env.get("PHOECORD_CHECK_CACHE").map(String::as_str),
            Some("/data/phoenix-check.json")
        );
        assert!(!env.contains_key("ALL_PROXY"));
        assert!(!env.contains_key("HTTPS_PROXY"));
        assert_eq!(s.dll, so);
    }

    #[test]
    fn ld_preload_puts_phoecord_first_and_keeps_the_rest() {
        let so = Path::new("/a/libphoecord_loader.so");
        assert_eq!(preload(so, &[], None), "/a/libphoecord_loader.so");
        assert_eq!(
            preload(
                so,
                &[PathBuf::from("/b/mod.so")],
                Some("/c/x.so /d/y.so:/a/libphoecord_loader.so")
            ),
            "/a/libphoecord_loader.so:/b/mod.so:/c/x.so:/d/y.so"
        );
    }

    #[test]
    fn a_space_in_a_macos_preload_path_is_not_a_cut() {
        let so = Path::new("/a/libphoecord_loader.dylib");
        // dyld: colon-separated only, the space stays in the path.
        assert_eq!(
            preload_split(
                so,
                &[],
                Some("/Applications/My App/lib.dylib:/c/y.dylib"),
                false
            ),
            "/a/libphoecord_loader.dylib:/Applications/My App/lib.dylib:/c/y.dylib"
        );
        // ld.so: a space separates, as before.
        assert_eq!(
            preload_split(so, &[], Some("/c/x.so /d/y.so"), true),
            "/a/libphoecord_loader.dylib:/c/x.so:/d/y.so"
        );
        assert_eq!(
            literal_pattern("/Applications/My App (2)/Discord.app"),
            r"/Applications/My App \(2\)/Discord\.app"
        );
    }

    #[test]
    fn preload_refuses_relative_and_splitting_paths() {
        let so = Path::new("/a/libphoecord_loader.so");
        // A relative entry already in the variable is dropped, not searched for in
        // the client's folder.
        assert_eq!(
            preload(so, &[], Some("evil.so:./x.so:/c/y.so")),
            "/a/libphoecord_loader.so:/c/y.so"
        );
        let cache = Path::new("/data/phoenix-check.json");
        assert!(full(&client(), Path::new("relative.so"), cache, &[]).is_none());
        assert!(full(&client(), so, cache, &[PathBuf::from("mod.so")]).is_none());
        assert!(full(&client(), so, cache, &[PathBuf::from("/a:b/mod.so")]).is_none());
        #[cfg(target_os = "linux")]
        assert!(full(&client(), so, cache, &[PathBuf::from("/a b/mod.so")]).is_none());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_loader_in_a_folder_with_a_space_is_preloaded_through_a_link() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("My programs");
        std::fs::create_dir(&dir).unwrap();
        let so = dir.join("libphoecord_loader.so");
        std::fs::write(&so, b"so").unwrap();
        for _ in 0..2 {
            let path = preloadable(&so, t.path());
            assert!(!path.to_str().unwrap().contains(' '));
            assert_eq!(std::fs::read(&path).unwrap(), b"so");
        }
        assert_eq!(
            preloadable(Path::new("/a/l.so"), t.path()),
            Path::new("/a/l.so")
        );
        assert_eq!(preloadable(&so, &dir), so, "no path without a space");
    }

    #[test]
    fn the_client_starts_in_its_install_folder() {
        assert_eq!(
            work_dir(Path::new("/p/phoenix-2.0.1/bin/discord-phoenix")),
            Some(PathBuf::from("/p/phoenix-2.0.1"))
        );
        assert_eq!(
            work_dir(Path::new("/p/phoenix-2.0.1/Discord")),
            Some(PathBuf::from("/p/phoenix-2.0.1"))
        );
        let s = full(&client(), Path::new("/a/l.so"), Path::new("/c"), &[]).unwrap();
        let c = command(&s, Some("/x.so"), Some(Path::new("/usr/bin/phoecord")));
        let envs: HashMap<String, Option<String>> = c
            .get_envs()
            .filter_map(|(k, v)| {
                Some((
                    k.to_str()?.into(),
                    v.and_then(|v| v.to_str()).map(Into::into),
                ))
            })
            .collect();
        assert_eq!(envs[PRELOAD_VAR].as_deref(), Some("/a/l.so:/x.so"));
        assert_eq!(envs[ENV_LAUNCHER].as_deref(), Some("/usr/bin/phoecord"));
        assert_eq!(envs[ENV_GATE_ONLY], None, "removed: no gate-only on Linux");
        assert_eq!(
            c.get_current_dir(),
            Some(Path::new("/home/u/.config/discord/phoenix-2.0.101321"))
        );
    }
}
