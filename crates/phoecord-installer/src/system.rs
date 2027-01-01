//! The part of the machine the installer cannot undo by deleting files: the Windows registry,
//! launchd and systemd, and taking an older PhoeCord's CA and flow service off ([`crate::legacy`]).
//! Everything goes through [`System`] so tests use a fake and never touch the real machine;
//! [`RealSystem`] is the only implementation that does.

use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Which OS's rules to follow. A parameter (not a `cfg`) so every OS's code runs in tests everywhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Windows,
    MacOs,
    Linux,
}

impl Os {
    pub fn current() -> Os {
        if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::MacOs
        } else {
            Os::Linux
        }
    }
}

/// Where the installer works. [`Env::system`] resolves the real folders.
#[derive(Clone, Debug)]
pub struct Env {
    pub os: Os,
    /// PhoeCord's data folder (`install.log` and the rest).
    pub data_dir: PathBuf,
    /// The user's home folder (macOS LaunchAgents live under it).
    pub home: PathBuf,
    /// The user's config folder (`$XDG_CONFIG_HOME`; Linux systemd user units live under it).
    pub config_home: PathBuf,
    /// The `phoecord` binary the shortcuts and the sign-in entry run.
    pub phoecord_exe: PathBuf,
    /// Windows: the user's Start Menu `Programs` folder.
    pub start_menu: PathBuf,
    /// Linux: the user's `applications` folder (`$XDG_DATA_HOME/applications`).
    pub applications_dir: PathBuf,
    /// Portable mode (`phoecord_core::portable`): nothing is written to the PC (the registry,
    /// shortcuts, Discord's own settings, the system updater). Set by [`Env::system`] from the
    /// running executable; a field so tests inject it.
    pub portable: bool,
    /// Where the loader inside Discord keeps its log and caches: `%LOCALAPPDATA%\PhoeCord` on
    /// Windows (also the default folder of the program itself), else the data folder.
    pub loader_dir: PathBuf,
}

impl Env {
    /// Portable mode's guard: `true` when `what` must not be done on the PC. The first time per
    /// process it also logs `portable: skipped <what>`.
    pub fn skip_host_write(&self, what: &str) -> bool {
        if !self.portable {
            return false;
        }
        if let Some(line) = phoecord_core::portable::note_skipped(what) {
            tracing::info!("{line}");
        }
        true
    }

    pub fn system() -> Result<Env> {
        let home = dirs::home_dir().context("cannot find the home folder")?;
        let data_dir = phoecord_transport::config::Paths::resolve().data;
        let local = phoecord_core::portable::local_app_data().filter(|_| cfg!(windows));
        Ok(Env {
            os: Os::current(),
            loader_dir: local.map_or_else(|| data_dir.clone(), |l| Path::new(&l).join("PhoeCord")),
            data_dir,
            config_home: dirs::config_dir().unwrap_or_else(|| home.join(".config")),
            phoecord_exe: std::env::current_exe().context("cannot find the phoecord binary")?,
            start_menu: dirs::data_dir()
                .unwrap_or_else(|| home.join("AppData/Roaming"))
                .join("Microsoft/Windows/Start Menu/Programs"),
            applications_dir: dirs::data_dir()
                .unwrap_or_else(|| home.join(".local/share"))
                .join("applications"),
            portable: phoecord_core::portable::current().is_some(),
            home,
        })
    }
}

/// Everything that changes state outside plain files.
pub trait System {
    /// Take the CA an older PhoeCord trusted out of the OS trust stores ([`crate::legacy`]).
    /// Nothing there is not an error.
    fn untrust_ca(&self) -> Result<()>;
    /// Windows: set `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\<name>`.
    fn run_key_set(&self, name: &str, value: &str) -> Result<()>;
    /// Windows: delete that value; one that is not there is `Ok`.
    fn run_key_delete(&self, name: &str) -> Result<()>;
    /// Windows: every string (`REG_SZ`) value of that Run key as (name, value). Values of other
    /// kinds are left out: they cannot be put back exactly the way a string can.
    fn run_key_list(&self) -> Result<Vec<(String, String)>>;
    /// Windows: the binary values of `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\
    /// StartupApproved\Run` as (name, bytes): Task Manager's enabled (`02...`) / disabled (`03...`)
    /// state of each Run value.
    fn startup_approved_list(&self) -> Result<Vec<(String, Vec<u8>)>>;
    fn startup_approved_set(&self, name: &str, bytes: &[u8]) -> Result<()>;
    fn startup_approved_delete(&self, name: &str) -> Result<()>;
    /// macOS: `launchctl unload -w <plist>` (undoing an older PhoeCord's LaunchAgent).
    fn launchctl_unload(&self, plist: &Path) -> Result<()>;
    /// Linux: `systemctl --user disable --now <unit>` (undoing an older PhoeCord's unit).
    fn systemd_disable(&self, unit: &str) -> Result<()>;
    /// Stop the PhoeCord processes (`<exe> launch ...`, and an older PhoeCord's `<exe> run`) of
    /// the binaries in `exes`, except the calling process. Returns the process ids stopped; none
    /// running is `Ok([])`.
    fn stop_phoecord(&self, exes: &[PathBuf]) -> Result<Vec<u32>>;
    /// Windows: stop what reads Discord ahead of its next start ([`crate::warm`]): `warm-client` of
    /// the binaries in `exes`, and of an update's copy in a setup's temporary folder.
    fn stop_warming(&self, _exes: &[PathBuf]) -> Result<Vec<u32>> {
        Ok(Vec::new())
    }
    /// Windows: take the flow service an older PhoeCord installed, with its driver, off
    /// ([`crate::legacy`]; asks for administrator rights when it is there). The folder removed.
    fn remove_flow(&self) -> Result<Option<PathBuf>> {
        Ok(None)
    }
    /// Windows: create (or overwrite) the shortcut `lnk` that runs `target` with `args`.
    fn shortcut_create(
        &self,
        lnk: &Path,
        target: &Path,
        args: &str,
        description: &str,
    ) -> Result<()>;
    /// Windows: give the existing shortcut `lnk` the icon (index 0 of `icon`, when given) and the
    /// AppUserModel ID `app_id`, so a window with that ID shows the icon in the taskbar.
    fn shortcut_brand(&self, lnk: &Path, icon: Option<&Path>, app_id: &str) -> Result<()>;
    /// Windows: what the existing shortcut `lnk` runs.
    fn shortcut_read(&self, lnk: &Path) -> Result<crate::discord_shortcuts::Link> {
        bail!("{}: shortcuts are not read here", lnk.display())
    }
    /// Windows: make the existing shortcut `lnk` run `link`, saved in place, so everything else
    /// in it (its name, working folder, taskbar id) stays.
    fn shortcut_write(&self, lnk: &Path, _link: &crate::discord_shortcuts::Link) -> Result<()> {
        bail!("{}: shortcuts are not written here", lnk.display())
    }
}

/// The process ids in `listing` (lines of pid, a tab or space, command line) that run one of
/// `exes` holding a client: the command is `<exe> launch ...` (or an older PhoeCord's
/// `<exe> run`), possibly after global options. `own` is skipped.
pub fn select_phoecord_pids(listing: &str, exes: &[PathBuf], os: Os, own: u32) -> Vec<u32> {
    select_phoecord(listing, exes, os, own)
        .into_iter()
        .map(|p| p.pid)
        .collect()
}

/// One process a listing named: its id, when it started (Windows listings
/// carry it; `None` elsewhere) and its whole command line. A process is only
/// ended while a fresh listing still shows this exact identity, so a pid
/// handed to another program in between is never the one ended.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ProcId {
    pid: u32,
    started: Option<String>,
    command: String,
}

fn select_phoecord(listing: &str, exes: &[PathBuf], os: Os, own: u32) -> Vec<ProcId> {
    let exes = normal_paths(exes, os);
    let ours = |prog: &str| exes.iter().any(|e| e == prog);
    select_pids(listing, &exes, ours, &["run", "launch"], os, own)
}

/// The process ids in `listing` that run `warm-client`: of one of `exes`, or of the copy of an
/// update that a setup unpacked (`<temp>\ns….tmp\warm-phoecord.exe`, `installer.nsi`).
pub fn select_warming_pids(listing: &str, exes: &[PathBuf], temp: &Path, own: u32) -> Vec<u32> {
    select_warming(listing, exes, temp, own)
        .into_iter()
        .map(|p| p.pid)
        .collect()
}

fn select_warming(listing: &str, exes: &[PathBuf], temp: &Path, own: u32) -> Vec<ProcId> {
    let os = Os::Windows;
    let exes = normal_paths(exes, os);
    let temp = normal_path(&temp.display().to_string(), os);
    let unpacked = |prog: &str| {
        prog.strip_prefix(temp.trim_end_matches('\\'))
            .and_then(|p| p.strip_prefix("\\ns"))
            .and_then(|p| p.strip_suffix(".tmp\\warm-phoecord.exe"))
            .is_some_and(|p| !p.contains('\\'))
    };
    let ours = |prog: &str| exes.iter().any(|e| e == prog) || unpacked(prog);
    select_pids(listing, &exes, ours, &["warm-client"], os, own)
}

fn normal_path(path: &str, os: Os) -> String {
    let path = path.trim().trim_matches('"');
    if os == Os::Windows {
        path.to_lowercase().replace('/', "\\")
    } else {
        path.to_string()
    }
}

fn normal_paths(paths: &[PathBuf], os: Os) -> Vec<String> {
    let text = |p: &PathBuf| normal_path(&p.display().to_string(), os);
    paths.iter().map(text).collect()
}

/// The process ids in `listing` whose program is `ours` (a quoted one, or one of `exes`) and whose
/// first word after the global options is one of `commands`.
fn select_pids(
    listing: &str,
    exes: &[String],
    ours: impl Fn(&str) -> bool,
    commands: &[&str],
    os: Os,
    own: u32,
) -> Vec<ProcId> {
    let norm = |s: &str| normal_path(s, os);
    let mut pids = Vec::new();
    for line in listing.lines() {
        let Some((pid, cmd)) = line.trim().split_once(|c: char| c.is_whitespace()) else {
            continue;
        };
        let Ok(pid) = pid.parse::<u32>() else {
            continue;
        };
        // `pid`, a tab, when it started, a tab, the command line (Windows);
        // older listings are `pid`, whitespace, the command line.
        let (started, cmd) = match cmd.trim_start().split_once('\t') {
            Some((started, rest)) if !started.contains(char::is_whitespace) => {
                (Some(started.to_string()), rest)
            }
            _ => (None, cmd),
        };
        let cmd = cmd.trim_start();
        // The command line starts with the exe, quoted or not; paths may hold spaces.
        let (prog, rest) = if let Some(q) = cmd.strip_prefix('"') {
            match q.split_once('"') {
                Some((p, r)) => (norm(p), r.to_string()),
                None => continue,
            }
        } else {
            let n = norm(cmd);
            // The longest matching exe, ending at a word boundary: a shorter
            // prefix must not claim a longer program's command line.
            match exes
                .iter()
                .filter(|e| {
                    n.starts_with(e.as_str())
                        && n[e.len()..].chars().next().is_none_or(char::is_whitespace)
                })
                .max_by_key(|e| e.len())
            {
                Some(e) => (e.clone(), n[e.len()..].to_string()),
                None => continue,
            }
        };
        if pid == own || !ours(&prog) {
            continue;
        }
        let mut words = rest.split_whitespace();
        let mut first = words.next();
        while first.is_some_and(|w| w == "--lang" || w.starts_with("--lang=")) {
            if first == Some("--lang") {
                words.next();
            }
            first = words.next();
        }
        if first.is_some_and(|w| commands.contains(&w)) {
            pids.push(ProcId {
                pid,
                started,
                command: cmd.trim_end().to_string(),
            });
        }
    }
    pids
}

/// The listing a process-listing command printed, or an error when it failed: a
/// listing that did not run is not "nothing is running", and stopping nothing on
/// that say-so left the very processes the caller meant to stop.
fn listing(out: std::process::Output) -> Result<String> {
    if !out.status.success() {
        bail!(
            "listing processes failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The (name, value) lines of [`System::run_key_list`]'s PowerShell output: name, a tab, value.
pub fn parse_run_listing(text: &str) -> Vec<(String, String)> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .filter_map(|l| l.trim_end_matches('\r').split_once('\t'))
        .filter(|(n, _)| !n.is_empty())
        .map(|(n, v)| (n.to_string(), v.to_string()))
        .collect()
}

/// SHA-256 of `bytes`, lower-case hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    hex_of(&sha2::Sha256::digest(bytes))
}

/// Lower-case hex of `bytes`.
pub fn hex_of(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The bytes of a hex string; `None` when it is not even-length hex.
pub fn bytes_of(hex: &str) -> Option<Vec<u8>> {
    let h = hex.trim();
    if !h.len().is_multiple_of(2) || !h.is_ascii() {
        return None;
    }
    (0..h.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&h[i..i + 2], 16).ok())
        .collect()
}

/// The (name, bytes) lines of [`System::startup_approved_list`]'s PowerShell output: name, a tab, hex.
pub fn parse_approved_listing(text: &str) -> Vec<(String, Vec<u8>)> {
    text.trim_start_matches('\u{feff}')
        .lines()
        .filter_map(|l| l.trim_end_matches('\r').split_once('\t'))
        .filter(|(n, _)| !n.is_empty())
        .filter_map(|(n, h)| Some((n.to_string(), bytes_of(h)?)))
        .collect()
}

const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED_KEY: &str =
    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

/// Lists the `phoecord.exe` processes (pid, tab, command line). In UTF-8: PowerShell prints in the
/// console code page otherwise, and a user name with non-Latin letters in the path never matches.
const LIST_PHOECORD: &str = "[Console]::OutputEncoding = [Text.Encoding]::UTF8; \
    Get-CimInstance Win32_Process -Filter \"Name='phoecord.exe'\" | \
    ForEach-Object { \"$($_.ProcessId)`t$($_.CreationDate.ToString('o'))`t$($_.CommandLine)\" }";

/// [`LIST_PHOECORD`] for what reads Discord ahead of its next start.
const LIST_WARMING: &str = "[Console]::OutputEncoding = [Text.Encoding]::UTF8; \
    Get-CimInstance Win32_Process -Filter \"Name='phoecord.exe' OR Name='warm-phoecord.exe'\" | \
    ForEach-Object { \"$($_.ProcessId)`t$($_.CreationDate.ToString('o'))`t$($_.CommandLine)\" }";

/// [`run`], and what the command printed.
fn run_output(cmd: &mut Command) -> Result<String> {
    let what = format!("{cmd:?}");
    let out = cmd.output().with_context(|| format!("running {what}"))?;
    if !out.status.success() {
        bail!(
            "{what} failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn run(cmd: &mut Command) -> Result<()> {
    let what = format!("{cmd:?}");
    let out = cmd.output().with_context(|| format!("running {what}"))?;
    if !out.status.success() {
        bail!(
            "{what} failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}

/// `reg delete` fails for a value that is not there (the user or a cleaner took it out), which is
/// what the caller wants. `deleted` stays an error while the value is there, and when the key
/// cannot be read at all: then nobody knows.
fn gone_is_deleted(
    deleted: Result<()>,
    value_there: impl Fn() -> bool,
    key_readable: impl Fn() -> bool,
) -> Result<()> {
    match deleted {
        Err(_) if !value_there() && key_readable() => Ok(()),
        other => other,
    }
}

/// Last line of defence of portable mode: [`RealSystem`] refuses to write the registry, a
/// shortcut, a launchd or systemd entry. The callers guard first (`Env::skip_host_write`), so this
/// only fires for a path that was missed, and says so as an error instead of writing to the PC.
pub(crate) fn host_write(portable: bool, what: &str) -> Result<()> {
    if portable {
        bail!("portable mode does not write to the PC ({what})");
    }
    Ok(())
}

fn host_write_now(what: &str) -> Result<()> {
    host_write(phoecord_core::portable::current().is_some(), what)
}

/// The system folder Windows itself reports (`GetSystemDirectoryW`), never the
/// `SystemRoot` environment variable, which the process that started PhoeCord
/// controls and could point at a folder of planted tools.
#[cfg(windows)]
pub(crate) fn windows_system32() -> Result<PathBuf> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemDirectoryW(buffer: *mut u16, size: u32) -> u32;
    }
    let mut buffer = vec![0u16; 512];
    // SAFETY: `buffer` is writable for its whole length, and the length the
    // call returns is checked against it before anything is read back.
    let len = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) };
    if len == 0 || len as usize >= buffer.len() {
        bail!("Windows did not report its system folder");
    }
    buffer.truncate(len as usize);
    Ok(PathBuf::from(String::from_utf16_lossy(&buffer)))
}

/// Where a system tool lives, as an absolute path: a bare name would be found
/// through the inherited `PATH` (and, on Windows, the current folder first),
/// so a planted `reg.exe`/`systemctl` could run instead of the system's.
pub(crate) fn tool_path(name: &str) -> Result<PathBuf> {
    #[cfg(windows)]
    {
        let file = if name.ends_with(".exe") {
            name.to_string()
        } else {
            format!("{name}.exe")
        };
        // PowerShell is the one tool not in System32 itself.
        if name == "powershell" {
            return Ok(windows_system32()?
                .join("WindowsPowerShell")
                .join("v1.0")
                .join(file));
        }
        Ok(windows_system32()?.join(file))
    }
    #[cfg(not(windows))]
    {
        let candidates: &[&str] = match name {
            "launchctl" | "kill" | "hostname" => &["/bin", "/usr/bin"],
            "security" | "scutil" => &["/usr/bin", "/usr/sbin"],
            "sw_vers" => &["/usr/bin"],
            // `certutil` (NSS), `systemctl` and `ps` move between /usr/bin
            // and /bin by distribution; both are the system's own folders.
            _ => &["/usr/bin", "/bin", "/usr/sbin", "/sbin"],
        };
        for dir in candidates {
            let path = Path::new(dir).join(name);
            if path.exists() {
                return Ok(path);
            }
        }
        Ok(Path::new(candidates[0]).join(name))
    }
}

/// A [`Command`] for the system tool `name` (see [`tool_path`]), with the
/// child's `PATH` fixed to the system folders so anything the tool itself
/// starts by name is the system's too.
pub(crate) fn tool_command(name: &str) -> Result<Command> {
    let path = tool_path(name)?;
    let mut cmd = crate::process::command(&path);
    #[cfg(windows)]
    {
        let system32 = windows_system32()?;
        let powershell = system32.join("WindowsPowerShell").join("v1.0");
        cmd.env(
            "PATH",
            format!("{};{}", system32.display(), powershell.display()),
        );
    }
    #[cfg(not(windows))]
    cmd.env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin");
    // A preload planted in our own environment must not reach a system tool
    // (or anything it starts): the tool is the system's, its libraries too.
    for name in [
        "LD_PRELOAD",
        "LD_LIBRARY_PATH",
        "LD_AUDIT",
        "DYLD_INSERT_LIBRARIES",
        "DYLD_LIBRARY_PATH",
        "DYLD_FRAMEWORK_PATH",
        "DYLD_FALLBACK_LIBRARY_PATH",
        "DYLD_FALLBACK_FRAMEWORK_PATH",
    ] {
        cmd.env_remove(name);
    }
    Ok(cmd)
}

/// A registry value name that cannot be read as a `reg.exe` option: the name
/// follows `/v`, but a name starting with `/` is still refused rather than
/// trusting `reg`'s parser to take it as a value.
fn checked_value_name(name: &str) -> Result<&str> {
    if name.is_empty() || name.starts_with(['/', '-']) || name.contains('\0') {
        bail!("not a registry value name: {name:?}");
    }
    Ok(name)
}

/// The real machine. Never constructed by tests.
pub struct RealSystem;

impl System for RealSystem {
    fn untrust_ca(&self) -> Result<()> {
        crate::legacy::untrust_ca()
    }

    fn run_key_set(&self, name: &str, value: &str) -> Result<()> {
        host_write_now("the Run key")?;
        let name = checked_value_name(name)?;
        run(tool_command("reg")?.args([
            "add", RUN_KEY, "/v", name, "/t", "REG_SZ", "/d", value, "/f",
        ]))
    }

    fn run_key_delete(&self, name: &str) -> Result<()> {
        host_write_now("the Run key")?;
        let name = checked_value_name(name)?;
        let reg = |args: &[&str]| run(tool_command("reg")?.args(args));
        gone_is_deleted(
            reg(&["delete", RUN_KEY, "/v", name, "/f"]),
            || reg(&["query", RUN_KEY, "/v", name]).is_ok(),
            || reg(&["query", RUN_KEY]).is_ok(),
        )
    }

    fn run_key_list(&self) -> Result<Vec<(String, String)>> {
        // PowerShell with UTF-8 output: `reg query` prints in the console code page, which would
        // mangle a user name with non-Latin letters in a path we are going to write back.
        let script = "[Console]::OutputEncoding = [Text.Encoding]::UTF8; \
            $k = Get-Item 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Run' \
              -ErrorAction SilentlyContinue; \
            if ($k) { foreach ($n in $k.GetValueNames()) { \
              if ($k.GetValueKind($n) -eq 'String') { \"$n`t$($k.GetValue($n))\" } } }";
        let out = tool_command("powershell")?
            .args(["-NoProfile", "-Command", script])
            .output()
            .context("reading the Run key")?;
        if !out.status.success() {
            bail!(
                "reading the Run key failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
        Ok(parse_run_listing(&String::from_utf8_lossy(&out.stdout)))
    }

    fn startup_approved_list(&self) -> Result<Vec<(String, Vec<u8>)>> {
        let script = "[Console]::OutputEncoding = [Text.Encoding]::UTF8; \
            $k = Get-Item 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run' \
              -ErrorAction SilentlyContinue; \
            if ($k) { foreach ($n in $k.GetValueNames()) { \
              if ($k.GetValueKind($n) -eq 'Binary') { \
                \"$n`t$(($k.GetValue($n) | ForEach-Object { $_.ToString('x2') }) -join '')\" } } }";
        let out = tool_command("powershell")?
            .args(["-NoProfile", "-Command", script])
            .output()
            .context("reading StartupApproved\\Run")?;
        if !out.status.success() {
            bail!(
                "reading StartupApproved\\Run failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
        Ok(parse_approved_listing(&String::from_utf8_lossy(
            &out.stdout,
        )))
    }

    fn startup_approved_set(&self, name: &str, bytes: &[u8]) -> Result<()> {
        host_write_now("StartupApproved")?;
        let name = checked_value_name(name)?;
        run(tool_command("reg")?.args([
            "add",
            APPROVED_KEY,
            "/v",
            name,
            "/t",
            "REG_BINARY",
            "/d",
            &hex_of(bytes),
            "/f",
        ]))
    }

    fn startup_approved_delete(&self, name: &str) -> Result<()> {
        host_write_now("StartupApproved")?;
        let name = checked_value_name(name)?;
        let reg = |args: &[&str]| run(tool_command("reg")?.args(args));
        // Already gone (no state, or no key at all) is the state wanted.
        gone_is_deleted(
            reg(&["delete", APPROVED_KEY, "/v", name, "/f"]),
            || reg(&["query", APPROVED_KEY, "/v", name]).is_ok(),
            || {
                reg(&["query", APPROVED_KEY]).is_ok()
                    || reg(&[
                        "query",
                        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer",
                    ])
                    .is_ok()
            },
        )
    }

    fn launchctl_unload(&self, plist: &Path) -> Result<()> {
        host_write_now("launchd")?;
        // `launchctl unload` takes no `--`, so only an absolute path (which
        // cannot be read as an option) is ever passed to it.
        if !plist.is_absolute() {
            bail!("not an absolute plist path: {}", plist.display());
        }
        run(tool_command("launchctl")?.args(["unload", "-w"]).arg(plist))
    }

    fn systemd_disable(&self, unit: &str) -> Result<()> {
        host_write_now("systemd")?;
        run(tool_command("systemctl")?.args(["--user", "disable", "--now", "--", unit]))
    }

    fn remove_flow(&self) -> Result<Option<PathBuf>> {
        crate::legacy::remove_flow()
    }

    fn shortcut_create(
        &self,
        lnk: &Path,
        target: &Path,
        args: &str,
        description: &str,
    ) -> Result<()> {
        host_write_now("a shortcut")?;
        run(tool_command("powershell")?.args([
            "-NoProfile",
            "-Command",
            &crate::shortcut::lnk_script(lnk, target, args, description),
        ]))
    }

    fn shortcut_brand(&self, lnk: &Path, icon: Option<&Path>, app_id: &str) -> Result<()> {
        host_write_now("a shortcut")?;
        run(tool_command("powershell")?.args([
            "-NoProfile",
            "-EncodedCommand",
            &crate::shortcut::encoded_command(&crate::shortcut::brand_script(lnk, icon, app_id)),
        ]))
    }

    fn shortcut_read(&self, lnk: &Path) -> Result<crate::discord_shortcuts::Link> {
        let text = run_output(tool_command("powershell")?.args([
            "-NoProfile",
            "-EncodedCommand",
            &crate::shortcut::encoded_command(&crate::shortcut::read_script(lnk)),
        ]))?;
        crate::shortcut::parse_read(&text)
            .with_context(|| format!("{}: the shell's answer does not read", lnk.display()))
    }

    fn shortcut_write(&self, lnk: &Path, link: &crate::discord_shortcuts::Link) -> Result<()> {
        host_write_now("a shortcut")?;
        run(tool_command("powershell")?.args([
            "-NoProfile",
            "-EncodedCommand",
            &crate::shortcut::encoded_command(&crate::shortcut::write_script(lnk, link)),
        ]))
    }

    fn stop_phoecord(&self, exes: &[PathBuf]) -> Result<Vec<u32>> {
        let os = Os::current();
        let list = || -> Result<Vec<ProcId>> {
            let out = if os == Os::Windows {
                tool_command("powershell")?
                    .args(["-NoProfile", "-NonInteractive", "-Command", LIST_PHOECORD])
                    .output()
            } else {
                tool_command("ps")?.args(["-eo", "pid=,args="]).output()
            }
            .context("listing processes")?;
            Ok(select_phoecord(
                &listing(out)?,
                exes,
                os,
                std::process::id(),
            ))
        };
        let mut stopped = Vec::new();
        for proc in list()? {
            // Asked again right before ending it: the pid must still be the
            // same process (same start, same whole command line, full path
            // included), not a pid the OS handed to something else meanwhile.
            if !list()?.contains(&proc) {
                continue;
            }
            let killed = if os == Os::Windows {
                run(tool_command("taskkill")?.args(["/PID", &proc.pid.to_string(), "/F"]))
            } else {
                run(tool_command("kill")?.args(["--", &proc.pid.to_string()]))
            };
            // It ended on its own between the check and the kill: that is
            // the state wanted, not a failure that stops the uninstall.
            if let Err(e) = killed
                && list()?.contains(&proc)
            {
                return Err(e);
            }
            stopped.push(proc.pid);
        }
        Ok(stopped)
    }

    fn stop_warming(&self, exes: &[PathBuf]) -> Result<Vec<u32>> {
        if Os::current() != Os::Windows {
            return Ok(Vec::new());
        }
        let list = || -> Result<Vec<ProcId>> {
            let out = tool_command("powershell")?
                .args(["-NoProfile", "-NonInteractive", "-Command", LIST_WARMING])
                .output()
                .context("listing processes")?;
            Ok(select_warming(
                &listing(out)?,
                exes,
                &std::env::temp_dir(),
                std::process::id(),
            ))
        };
        let mut stopped = Vec::new();
        for proc in list()? {
            // As in `stop_phoecord`: still the same process, or it is left.
            // One that is through meanwhile cannot be ended, and need not be.
            if list()?.contains(&proc)
                && run(tool_command("taskkill")?.args(["/PID", &proc.pid.to_string(), "/F"]))
                    .is_ok()
            {
                stopped.push(proc.pid);
            }
        }
        Ok(stopped)
    }
}

#[cfg(test)]
pub mod fake {
    use super::*;
    use std::cell::RefCell;

    /// Records calls instead of changing anything; can be told to fail one operation.
    #[derive(Default)]
    pub struct FakeSystem {
        pub calls: RefCell<Vec<String>>,
        pub fail_on: RefCell<Option<String>>,
        /// Process ids `stop_phoecord` finds running (and stops).
        pub running: RefCell<Vec<u32>>,
        /// Process ids `stop_warming` finds running (and stops).
        pub warming: RefCell<Vec<u32>>,
        /// The Run key "in the registry": `run_key_set` and `run_key_delete` change it.
        pub run_values: RefCell<Vec<(String, String)>>,
        /// `StartupApproved\Run` "in the registry".
        pub approved: RefCell<Vec<(String, Vec<u8>)>>,
        /// The flow service's folder, when it is "installed".
        pub flow: RefCell<Option<PathBuf>>,
        /// Shortcuts "on disk": what each `.lnk` runs.
        pub links: RefCell<Vec<(PathBuf, crate::discord_shortcuts::Link)>>,
    }

    impl FakeSystem {
        /// Puts a shortcut "on disk": the file (its arguments in UTF-16, as the shell writes them)
        /// and what it runs.
        pub fn put_link(&self, lnk: &Path, link: crate::discord_shortcuts::Link) {
            if let Some(dir) = lnk.parent() {
                std::fs::create_dir_all(dir).unwrap();
            }
            let bytes: Vec<u8> = link
                .args
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect();
            std::fs::write(lnk, bytes).unwrap();
            let mut v = self.links.borrow_mut();
            v.retain(|(p, _)| p != lnk);
            v.push((lnk.to_path_buf(), link));
        }

        pub fn link(&self, lnk: &Path) -> Option<crate::discord_shortcuts::Link> {
            self.links
                .borrow()
                .iter()
                .find(|(p, _)| p == lnk)
                .map(|(_, l)| l.clone())
        }
    }

    impl FakeSystem {
        fn hit(&self, call: String) -> Result<()> {
            if self.fail_on.borrow().as_deref() == Some(call.split(' ').next().unwrap()) {
                bail!("fake failure: {call}");
            }
            self.calls.borrow_mut().push(call);
            Ok(())
        }

        pub fn calls(&self) -> Vec<String> {
            self.calls.borrow().clone()
        }
    }

    impl System for FakeSystem {
        fn remove_flow(&self) -> Result<Option<PathBuf>> {
            if self.flow.borrow().is_some() {
                self.hit("remove_flow".into())?;
            }
            Ok(self.flow.borrow_mut().take())
        }
        fn untrust_ca(&self) -> Result<()> {
            self.hit("untrust_ca".into())
        }
        fn run_key_set(&self, name: &str, value: &str) -> Result<()> {
            self.hit(format!("run_key_set {name} {value}"))?;
            let mut v = self.run_values.borrow_mut();
            v.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
            v.push((name.to_string(), value.to_string()));
            Ok(())
        }
        fn run_key_delete(&self, name: &str) -> Result<()> {
            self.hit(format!("run_key_delete {name}"))?;
            self.run_values
                .borrow_mut()
                .retain(|(n, _)| !n.eq_ignore_ascii_case(name));
            Ok(())
        }
        fn run_key_list(&self) -> Result<Vec<(String, String)>> {
            self.hit("run_key_list".into())?;
            Ok(self.run_values.borrow().clone())
        }
        fn startup_approved_list(&self) -> Result<Vec<(String, Vec<u8>)>> {
            self.hit("startup_approved_list".into())?;
            Ok(self.approved.borrow().clone())
        }
        fn startup_approved_set(&self, name: &str, bytes: &[u8]) -> Result<()> {
            self.hit(format!("startup_approved_set {name} {}", hex_of(bytes)))?;
            let mut v = self.approved.borrow_mut();
            v.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
            v.push((name.to_string(), bytes.to_vec()));
            Ok(())
        }
        fn startup_approved_delete(&self, name: &str) -> Result<()> {
            self.hit(format!("startup_approved_delete {name}"))?;
            self.approved
                .borrow_mut()
                .retain(|(n, _)| !n.eq_ignore_ascii_case(name));
            Ok(())
        }
        fn launchctl_unload(&self, plist: &Path) -> Result<()> {
            self.hit(format!("launchctl_unload {}", plist.display()))
        }
        fn systemd_disable(&self, unit: &str) -> Result<()> {
            self.hit(format!("systemd_disable {unit}"))
        }
        fn shortcut_create(
            &self,
            lnk: &Path,
            target: &Path,
            args: &str,
            _description: &str,
        ) -> Result<()> {
            self.hit(format!(
                "shortcut_create {} {} {args}",
                lnk.display(),
                target.display()
            ))?;
            // Stand-in for the .lnk the real system makes, so that uninstall has a file to remove.
            std::fs::write(lnk, b"lnk")?;
            Ok(())
        }
        fn shortcut_brand(&self, lnk: &Path, icon: Option<&Path>, app_id: &str) -> Result<()> {
            let icon = icon.map(|i| i.display().to_string()).unwrap_or_default();
            self.hit(format!("shortcut_brand {} {icon} {app_id}", lnk.display()))?;
            // Stand-in for what the shell writes into the file (UTF-16), so `is_branded` can read it.
            let mut bytes = std::fs::read(lnk).unwrap_or_default();
            for s in [icon.as_str(), app_id] {
                bytes.extend(s.encode_utf16().flat_map(u16::to_le_bytes));
            }
            std::fs::write(lnk, bytes)?;
            Ok(())
        }
        fn shortcut_read(&self, lnk: &Path) -> Result<crate::discord_shortcuts::Link> {
            self.hit(format!("shortcut_read {}", lnk.display()))?;
            self.link(lnk).context("no such shortcut")
        }
        fn shortcut_write(&self, lnk: &Path, link: &crate::discord_shortcuts::Link) -> Result<()> {
            self.hit(format!(
                "shortcut_write {} {} {}",
                lnk.display(),
                link.target.display(),
                link.args
            ))?;
            self.put_link(lnk, link.clone());
            Ok(())
        }
        fn stop_phoecord(&self, exes: &[PathBuf]) -> Result<Vec<u32>> {
            let list: Vec<_> = exes.iter().map(|e| e.display().to_string()).collect();
            self.hit(format!("stop_phoecord {}", list.join(",")))?;
            Ok(std::mem::take(&mut *self.running.borrow_mut()))
        }
        fn stop_warming(&self, _exes: &[PathBuf]) -> Result<Vec<u32>> {
            if !self.warming.borrow().is_empty() {
                self.hit("stop_warming".into())?;
            }
            Ok(std::mem::take(&mut *self.warming.borrow_mut()))
        }
    }

    /// An `Env` rooted in a temporary folder.
    pub fn env(os: Os, root: &Path) -> Env {
        Env {
            os,
            data_dir: root.join("data/phoecord"),
            home: root.join("home"),
            config_home: root.join("home/.config"),
            phoecord_exe: root.join("bin/phoecord"),
            start_menu: root.join("appdata/Start Menu/Programs"),
            applications_dir: root.join("home/.local/share/applications"),
            portable: false,
            loader_dir: match os {
                Os::Windows => root.join("local/PhoeCord"),
                _ => root.join("data/phoecord"),
            },
        }
    }

    #[test]
    fn finds_phoecord_under_a_cyrillic_user_name() {
        assert!(LIST_PHOECORD.starts_with("[Console]::OutputEncoding = [Text.Encoding]::UTF8;"));
        let exe = "C:\\Users\\Имя\\AppData\\Local\\PhoeCord\\phoecord.exe";
        let listing = format!("10\t\"{exe}\" run\r\n");
        assert_eq!(
            select_phoecord_pids(&listing, &[PathBuf::from(exe)], Os::Windows, 1),
            vec![10]
        );
    }

    #[test]
    fn a_run_value_that_is_gone_counts_as_deleted() {
        let failed = || Err(anyhow::anyhow!("reg failed"));
        assert!(gone_is_deleted(Ok(()), || true, || true).is_ok());
        assert!(gone_is_deleted(failed(), || false, || true).is_ok());
        assert!(gone_is_deleted(failed(), || true, || true).is_err());
        assert!(gone_is_deleted(failed(), || false, || false).is_err());
    }

    #[test]
    fn selects_only_our_own_searches_ahead_of_a_start() {
        let exes = [PathBuf::from("C:/Users/a b/PhoeCord/phoecord.exe")];
        let listing = [
            r#"10	"C:\Users\a b\PhoeCord\phoecord.exe" warm-client"#,
            r#"11	"C:\Users\a b\PhoeCord\phoecord.exe" run"#,
            r#"12	"C:\Users\a b\Temp\nsh1A2.tmp\warm-phoecord.exe" warm-client"#,
            r#"13	"D:\portable\phoecord.exe" warm-client"#,
            r#"14	"C:\Users\a b\Temp\warm-phoecord.exe" warm-client"#,
            r#"15	"C:\Users\a b\Temp\nsx.tmp\more.tmp\warm-phoecord.exe" warm-client"#,
            r#"16	"D:\Temp\nsh1A2.tmp\warm-phoecord.exe" warm-client"#,
            r#"17	C:\Users\a b\PhoeCord\phoecord.exe warm-client "C:\x\Discord.exe""#,
            r#"18	"C:\Users\a b\Temp\nsh1A2.tmp\warm-phoecord.exe" run"#,
            r#"99	"C:\Users\a b\PhoeCord\phoecord.exe" warm-client"#,
        ]
        .join("\n");
        for temp in ["C:\\Users\\a b\\Temp", "c:/users/a b/temp/"] {
            assert_eq!(
                select_warming_pids(&listing, &exes, Path::new(temp), 99),
                vec![10, 12, 17]
            );
        }
    }

    #[test]
    fn selects_only_phoecord_processes_of_our_binaries() {
        let exes = [
            PathBuf::from("C:/Users/a b/phoecord.exe"),
            PathBuf::from("D:/x/phoecord.exe"),
        ];
        let listing = [
            r#"10	"C:\Users\a b\phoecord.exe" run"#,
            r"11	C:\Users\a b\phoecord.exe launch --channel phoenix",
            r#"12	"c:\users\a b\PHOECORD.EXE" --lang ru run"#,
            r#"13	"C:\Users\a b\phoecord.exe" uninstall"#,
            r#"14	"E:\other\phoecord.exe" run"#,
            r#"15	"D:\x\phoecord.exe" run"#,
            r#"99	"D:\x\phoecord.exe" run"#,
        ]
        .join("\n");
        assert_eq!(
            select_phoecord_pids(&listing, &exes, Os::Windows, 99),
            vec![10, 11, 12, 15]
        );
        let ps = " 7 /home/u/bin/phoecord run\n 8 /home/u/bin/phoecord plugins\n 9 /usr/bin/phoecord run\n";
        assert_eq!(
            select_phoecord_pids(ps, &[PathBuf::from("/home/u/bin/phoecord")], Os::Linux, 1),
            vec![7]
        );
    }

    #[test]
    fn tool_command_drops_preload_variables() {
        let cmd = tool_command("ps").unwrap();
        let removed: Vec<_> = cmd
            .get_envs()
            .filter(|(_, v)| v.is_none())
            .map(|(k, _)| k.to_string_lossy().into_owned())
            .collect();
        assert!(removed.iter().any(|k| k == "LD_PRELOAD"), "{removed:?}");
        assert!(
            removed.iter().any(|k| k == "DYLD_INSERT_LIBRARIES"),
            "{removed:?}"
        );
    }
}
