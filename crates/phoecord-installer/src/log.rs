//! The install log: `install.log` in PhoeCord's data folder, one JSON object per line.
//!
//! Every change the installer makes to the machine is appended here *after* it succeeded, with exactly
//! what was created, so `uninstall_all` can undo precisely that and nothing else.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::io::{Read as _, Seek as _, Write as _};
use std::path::{Path, PathBuf};

pub const FILE_NAME: &str = "install.log";

/// The file that says a folder is PhoeCord's own data folder, written when
/// PhoeCord first records an install step there. `uninstall` only removes
/// whole fixed-name folders (`cache`, `updates`, ...) recursively from a
/// folder carrying it: a folder that merely has such names in it (the data
/// folder pointed at the wrong place, a folder PhoeCord never owned) is not
/// emptied on the strength of the names alone.
pub const OWNER_MARKER: &str = ".phoecord-data";
const OWNER_MARKER_TEXT: &str = "This folder is PhoeCord's data folder.\n";
/// The largest `install.log` that is read: a log of install steps is small,
/// and an unbounded read of a planted file is a way to hang or exhaust
/// `uninstall` before it can refuse anything.
const MAX_LOG_BYTES: u64 = 16 * 1024 * 1024;

/// Whether `data` carries PhoeCord's ownership marker as a regular file
/// (a link of that name says nothing about the folder it sits in).
pub fn data_is_owned(data: &Path) -> bool {
    let marker = data.join(OWNER_MARKER);
    let Ok(meta) = marker.symlink_metadata() else {
        return false;
    };
    if !meta.is_file() || meta.file_type().is_symlink() || meta.len() > 4096 {
        return false;
    }
    std::fs::read(&marker).is_ok_and(|bytes| bytes == OWNER_MARKER_TEXT.as_bytes())
}

/// Write the ownership marker into `data` when it is not there yet. An
/// existing file of that name is left as it is (it is not overwritten to
/// claim a folder), and a link of that name is refused.
fn mark_owned(data: &Path) -> Result<()> {
    let marker = data.join(OWNER_MARKER);
    match marker.symlink_metadata() {
        Ok(meta) if meta.file_type().is_symlink() => {
            anyhow::bail!("{} is a link, not PhoeCord's marker", marker.display())
        }
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&marker)
            {
                Ok(mut f) => {
                    f.write_all(OWNER_MARKER_TEXT.as_bytes())?;
                    f.sync_all()?;
                    Ok(())
                }
                // Another PhoeCord wrote it first.
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
                Err(e) => Err(e).with_context(|| format!("writing {}", marker.display())),
            }
        }
        Err(e) => Err(e).with_context(|| format!("checking {}", marker.display())),
    }
}

/// One thing the installer created.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum Step {
    /// A folder the installer created (removed again only while empty).
    Dir { path: PathBuf },
    /// A file the installer created (a shortcut, a unit file, a plist).
    File { path: PathBuf },
    /// An older PhoeCord added its local CA to the OS trust stores. Nothing logs this any more;
    /// it stays so `uninstall` takes that CA back out. `fingerprint` is the SHA-256 (hex) of the
    /// certificate that was trusted; old logs have none.
    CaTrusted {
        ca_pem: PathBuf,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fingerprint: Option<String>,
    },
    /// Windows per-user Run key value `HKCU\...\Run\<name>`.
    RunKey { name: String, value: String },
    /// macOS LaunchAgent loaded from `plist` (the file itself is a separate `File` step).
    LaunchAgent { label: String, plist: PathBuf },
    /// Linux systemd user unit enabled (the file itself is a separate `File` step).
    SystemdUnit { unit: String },
    /// An older PhoeCord's `setup --loader` opt-in: the loader DLL in the Electron client whose
    /// channel folder (holding the `app-x.y.z` builds) is `client_dir`. Nothing logs this any
    /// more; it stays so `uninstall` sweeps the copies an older build placed.
    LoaderWanted {
        channel: String,
        client_dir: PathBuf,
    },
    /// An older PhoeCord copied the loader DLL to `path` (`<app-x.y.z>\version.dll`); `sha256`
    /// (hex) is the hash of what was written. Uninstall removes the file only while it still has
    /// that hash.
    LoaderCopy { path: PathBuf, sha256: String },
    /// Windows: PhoeCord's own Run value that opens Discord through PhoeCord at sign-in
    /// (`HKCU\...\Run\<name>`, the command of the "Discord (PhoeCord)" shortcut).
    DiscordRunKey { name: String, value: String },
    /// Windows: one of Discord's own Run values, taken away so that plain Discord does not start at
    /// sign-in. Undoing the step (uninstall, or turning the option off) writes it back exactly.
    /// `approved` is the hex of Discord's own `StartupApproved\Run` value (the Task Manager
    /// enabled/disabled state, 12 bytes) as it was, so that undoing puts it back too.
    DiscordRunKeyRemoved {
        name: String,
        value: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        approved: Option<String>,
    },
    /// Windows: Discord's start-up entry was disabled in Task Manager (`StartupApproved\Run`), so
    /// PhoeCord's own `name` got the same disabled state (`approved`, hex). Undoing deletes it.
    DiscordRunKeyDisabledKept { name: String, approved: String },
    /// Windows: Discord's own `OPEN_ON_STARTUP` in the `settings.json` at `path` was `true` and was
    /// set to `false`, so Discord stops adding its Run value again. Undoing sets it back to `true`.
    DiscordOpenOnStartup { path: PathBuf },
    /// Windows: one of Discord's own shortcuts (`path`, a `.lnk`) was made to start Discord through
    /// PhoeCord (`crate::discord_shortcuts`). `target`, `args`, `icon` (`path,index` or empty) and
    /// `show` (`SW_*`) are what it had; undoing puts them back while it still starts PhoeCord.
    DiscordShortcutRouted {
        path: PathBuf,
        target: PathBuf,
        args: String,
        #[serde(default)]
        icon: String,
        #[serde(default = "normal_show")]
        show: i32,
    },
}

/// `SW_SHOWNORMAL`, what a shortcut runs with unless it says otherwise.
fn normal_show() -> i32 {
    1
}

impl Step {
    /// A short human description, for reports.
    pub fn describe(&self) -> String {
        match self {
            Step::Dir { path } => format!("folder {}", path.display()),
            Step::File { path } => format!("file {}", path.display()),
            Step::CaTrusted { ca_pem, .. } => {
                format!("CA {} from the system trust stores", ca_pem.display())
            }
            Step::RunKey { name, .. } => format!("Run key value {name}"),
            Step::LaunchAgent { label, .. } => format!("LaunchAgent {label}"),
            Step::SystemdUnit { unit } => format!("systemd user unit {unit}"),
            Step::LoaderWanted { channel, .. } => format!("loader opt-in for Discord {channel}"),
            Step::LoaderCopy { path, .. } => format!("loader DLL {}", path.display()),
            Step::DiscordRunKey { name, .. } => format!("Run key value {name} (Discord)"),
            Step::DiscordRunKeyRemoved { name, .. } => {
                format!("Discord's own Run key value {name}")
            }
            Step::DiscordRunKeyDisabledKept { name, .. } => {
                format!("Task Manager 'disabled' state of {name} (kept from Discord's entry)")
            }
            Step::DiscordOpenOnStartup { path } => {
                format!("Discord's open-at-startup setting in {}", path.display())
            }
            Step::DiscordShortcutRouted { path, .. } => {
                format!("Discord's own shortcut {}", path.display())
            }
        }
    }
}

/// A log line: when, and what.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// Seconds since the Unix epoch.
    pub ts: u64,
    #[serde(flatten)]
    pub step: Step,
}

#[derive(Clone, Debug)]
pub struct InstallLog {
    path: PathBuf,
}

impl InstallLog {
    /// The log inside the data folder `data`.
    pub fn in_dir(data: &Path) -> InstallLog {
        InstallLog {
            path: data.join(FILE_NAME),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// All entries, oldest first. A missing file is an empty log. A last line that was cut while it
    /// was written (a full disk, a power cut: no line end, no entry) is left out; any other line
    /// that is not an entry is an error.
    pub fn read(&self) -> Result<Vec<Entry>> {
        // A link in the log's place would have `uninstall` act on a log from
        // somewhere else, and an endless or huge file would hang it: the log
        // PhoeCord writes is a regular file of bounded size.
        match self.path.symlink_metadata() {
            Ok(meta) if meta.file_type().is_symlink() || !meta.is_file() => {
                anyhow::bail!("{} is not a regular file", self.path.display())
            }
            Ok(meta) if meta.len() > MAX_LOG_BYTES => {
                anyhow::bail!("{} is too large to be an install log", self.path.display())
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e).with_context(|| format!("reading {}", self.path.display())),
        }
        let mut bytes = Vec::new();
        std::fs::File::open(&self.path)
            .and_then(|f| f.take(MAX_LOG_BYTES + 1).read_to_end(&mut bytes))
            .with_context(|| format!("reading {}", self.path.display()))?;
        if bytes.len() as u64 > MAX_LOG_BYTES {
            anyhow::bail!("{} is too large to be an install log", self.path.display());
        }
        let last = bytes.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
        let whole = if serde_json::from_slice::<Entry>(&bytes[last..]).is_ok() {
            &bytes[..]
        } else {
            &bytes[..last]
        };
        let text = std::str::from_utf8(whole)
            .with_context(|| format!("{} is not text", self.path.display()))?;
        text.lines()
            .enumerate()
            .filter(|(_, l)| !l.trim().is_empty())
            .map(|(i, l)| {
                serde_json::from_str(l).with_context(|| {
                    format!("{} line {}: not a log entry", self.path.display(), i + 1)
                })
            })
            .collect()
    }

    pub fn contains(&self, step: &Step) -> Result<bool> {
        Ok(self.read()?.iter().any(|e| &e.step == step))
    }

    /// The lock that keeps two PhoeCord processes from appending to, or rewriting, the log at
    /// once (a rewrite from a stale read used to drop the other process's lines). Held by the
    /// OS, so a crash frees it. Waits a few seconds for a holder, then fails.
    fn lock(&self) -> Result<LogLock> {
        if let Some(dir) = self.path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
        let file = self.path.with_extension("log.lock");
        // The lock file's name is fixed (two processes must agree on it), so
        // a link planted under that name is refused instead of followed.
        if file
            .symlink_metadata()
            .is_ok_and(|m| m.file_type().is_symlink())
        {
            anyhow::bail!("{} is a link, not PhoeCord's lock", file.display());
        }
        for _ in 0..500 {
            if let Some(f) = crate::apply_lock::open(&file)
                .with_context(|| format!("locking {}", self.path.display()))?
            {
                return Ok(LogLock(f));
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        anyhow::bail!(
            "{} is being written by another PhoeCord",
            self.path.display()
        )
    }

    /// Changes the entries under the log's lock: `f` is given the entries as they are now and
    /// says whether they changed (then they are written back whole). For a read-modify-write
    /// that must not lose a line another process added meanwhile.
    pub fn update(&self, f: impl FnOnce(&mut Vec<Entry>) -> Result<bool>) -> Result<()> {
        let _lock = self.lock()?;
        let mut entries = self.read()?;
        if f(&mut entries)? {
            self.rewrite_locked(&entries)?;
        }
        Ok(())
    }

    /// Append `step` unless it is already logged. Returns whether a line was written.
    pub fn record(&self, step: Step) -> Result<bool> {
        let _lock = self.lock()?;
        // Recording an install step is what makes this PhoeCord's data
        // folder; say so in the folder itself (see [`OWNER_MARKER`]).
        if let Some(data) = self.path.parent().filter(|d| !d.as_os_str().is_empty()) {
            mark_owned(data)?;
        }
        if self
            .path
            .symlink_metadata()
            .is_ok_and(|m| m.file_type().is_symlink())
        {
            anyhow::bail!("{} is a link, not the install log", self.path.display());
        }
        if self.contains(&step)? {
            return Ok(false);
        }
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        // The last write was cut: what is whole is written again, or this line would join the rest.
        if self.ends_mid_line() {
            self.rewrite_locked(&self.read()?)?;
        }
        let line = serde_json::to_string(&Entry { ts, step })?;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .with_context(|| format!("opening {}", self.path.display()))?;
        f.write_all(format!("{line}\n").as_bytes())?;
        f.sync_all()?;
        Ok(true)
    }

    fn ends_mid_line(&self) -> bool {
        // Only the last byte is wanted; the whole log is never read for it.
        let Ok(mut f) = std::fs::File::open(&self.path) else {
            return false;
        };
        let Ok(len) = f.metadata().map(|m| m.len()) else {
            return false;
        };
        if len == 0 {
            return false;
        }
        let mut last = [0u8; 1];
        f.seek(std::io::SeekFrom::Start(len - 1)).is_ok()
            && f.read_exact(&mut last).is_ok()
            && last[0] != b'\n'
    }

    /// Replace the log with `entries`, whole or not at all; an empty list deletes the file.
    /// A caller that read the entries first and changed them wants [`Self::update`] instead:
    /// this writes exactly `entries`, whatever another process added since that read.
    pub fn rewrite(&self, entries: &[Entry]) -> Result<()> {
        let _lock = self.lock()?;
        self.rewrite_locked(entries)
    }

    fn rewrite_locked(&self, entries: &[Entry]) -> Result<()> {
        // As in `read` and `record`: a link in the log's place is refused,
        // never replaced through (the atomic write follows a final link).
        if !entries.is_empty()
            && self
                .path
                .symlink_metadata()
                .is_ok_and(|m| m.file_type().is_symlink() || !m.is_file())
        {
            anyhow::bail!("{} is not a regular file", self.path.display());
        }
        if entries.is_empty() {
            return match std::fs::remove_file(&self.path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
                _ => Ok(()),
            };
        }
        let mut text = String::new();
        for e in entries {
            text.push_str(&serde_json::to_string(e)?);
            text.push('\n');
        }
        phoecord_core::atomic::write(&self.path, text.as_bytes())
            .with_context(|| format!("writing {}", self.path.display()))?;
        Ok(())
    }
}

/// Held until dropped; on Unix the `flock` is let go explicitly, as in [`crate::apply_lock`].
// Held, not read, off Unix: only the Unix `Drop` below touches the file.
struct LogLock(#[cfg_attr(not(unix), allow(dead_code))] std::fs::File);

#[cfg(unix)]
impl Drop for LogLock {
    fn drop(&mut self) {
        crate::apply_lock::unlock(&self.0);
    }
}

/// Create `dir` and every missing parent, logging each folder that did not exist (outermost
/// first), so `uninstall` removes exactly the folders the installer made.
pub(crate) fn create_dir_logged(log: &InstallLog, dir: &Path) -> Result<()> {
    let mut missing: Vec<&Path> = dir
        .ancestors()
        .take_while(|p| !p.exists())
        .filter(|p| !p.as_os_str().is_empty())
        .collect();
    missing.reverse();
    // Create first, log after: the log itself lives in the data folder that may be one of these.
    let mut made = Vec::new();
    for p in missing {
        match std::fs::create_dir(p) {
            Ok(()) => made.push(p),
            // Another PhoeCord made it between the check and here: the
            // folder being there is the state wanted, and it is still
            // logged so uninstall can remove it when it empties.
            Err(e)
                if e.kind() == std::io::ErrorKind::AlreadyExists
                    && p.symlink_metadata().is_ok_and(|m| m.is_dir()) =>
            {
                made.push(p);
            }
            Err(e) => return Err(e).with_context(|| format!("creating {}", p.display())),
        }
    }
    for p in made {
        log.record(Step::Dir {
            path: p.to_path_buf(),
        })?;
    }
    // The folder the log lives in is PhoeCord's data folder, even when this
    // run created nothing in it (an older install, before the marker).
    if let Some(data) = log.path().parent().filter(|d| d.is_dir()) {
        mark_owned(data)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_dedupe() {
        let t = tempfile::tempdir().unwrap();
        let log = InstallLog::in_dir(t.path());
        assert!(log.read().unwrap().is_empty());
        let a = Step::File {
            path: "/x/ca.pem".into(),
        };
        assert!(log.record(a.clone()).unwrap());
        assert!(!log.record(a.clone()).unwrap());
        log.record(Step::SystemdUnit {
            unit: "phoecord.service".into(),
        })
        .unwrap();
        let got = log.read().unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].step, a);
        let raw = std::fs::read_to_string(log.path()).unwrap();
        assert!(raw.lines().next().unwrap().contains(r#""step":"file""#));
        log.rewrite(&got[1..]).unwrap();
        assert_eq!(log.read().unwrap().len(), 1);
        log.rewrite(&[]).unwrap();
        assert!(!log.path().exists());
    }

    #[test]
    fn corrupt_line_is_an_error_not_silence() {
        let t = tempfile::tempdir().unwrap();
        let log = InstallLog::in_dir(t.path());
        std::fs::write(log.path(), "{not json}\n").unwrap();
        assert!(log.read().is_err());
    }

    #[test]
    fn a_cut_last_line_is_left_out_and_healed_by_the_next_one() {
        let t = tempfile::tempdir().unwrap();
        let log = InstallLog::in_dir(t.path());
        let file = |name: &str| Step::File {
            path: format!("/x/{name}").into(),
        };
        log.record(file("a")).unwrap();
        log.record(file("Имя")).unwrap();
        let whole = std::fs::read(log.path()).unwrap();
        let first = whole.iter().position(|b| *b == b'\n').unwrap() + 1;
        // Cut anywhere, inside a letter too: the first entry stays readable.
        for cut in first..whole.len() - 1 {
            std::fs::write(log.path(), &whole[..cut]).unwrap();
            let got = log.read().unwrap_or_else(|e| panic!("cut at {cut}: {e:#}"));
            assert!(got.len() == 1 || cut == whole.len() - 1, "cut at {cut}");
            assert!(log.record(file("b")).unwrap());
            let steps: Vec<_> = log.read().unwrap().into_iter().map(|e| e.step).collect();
            assert_eq!(steps, [file("a"), file("b")], "cut at {cut}");
        }
        // Only the line end is missing: the entry counts.
        std::fs::write(log.path(), &whole[..whole.len() - 1]).unwrap();
        assert_eq!(log.read().unwrap().len(), 2);
        log.record(file("b")).unwrap();
        assert_eq!(log.read().unwrap().len(), 3);
        // A power cut may leave zeros.
        let mut zeros = whole[..first].to_vec();
        zeros.extend([0; 40]);
        std::fs::write(log.path(), zeros).unwrap();
        assert_eq!(log.read().unwrap().len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn rewrite_refuses_a_link_in_the_logs_place() {
        let t = tempfile::tempdir().unwrap();
        let log = InstallLog::in_dir(t.path());
        let victim = t.path().join("victim");
        std::fs::write(&victim, "keep").unwrap();
        std::os::unix::fs::symlink(&victim, log.path()).unwrap();
        let entry = Entry {
            ts: 1,
            step: Step::SystemdUnit {
                unit: "phoecord.service".into(),
            },
        };
        assert!(log.rewrite(&[entry]).is_err());
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep");
    }

    #[test]
    fn create_dir_logged_tolerates_an_existing_folder() {
        let t = tempfile::tempdir().unwrap();
        let log = InstallLog::in_dir(t.path());
        let dir = t.path().join("a").join("b");
        create_dir_logged(&log, &dir).unwrap();
        create_dir_logged(&log, &dir).unwrap();
        assert!(dir.is_dir());
    }
}
