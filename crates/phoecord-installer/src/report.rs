//! "Collect logs": one zip with what is needed to fix a tester's problem, every text in it passed
//! through [`Redactor`]. Nothing is sent anywhere; the user hands the file over.
//!
//! Only named files go in. Never: keys and tokens (`ca.key`, `dev-token`), old plugin data,
//! themes.

use crate::redact::Redactor;
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The newest part of a log that goes in.
const TAIL: usize = 4 * 1024 * 1024;
/// Crash reports: how many, and how old at most.
const CRASHES: usize = 3;
const CRASH_AGE: Duration = Duration::from_secs(14 * 24 * 3600);
/// Discord Phoenix's logs together: the newest this many bytes.
const PHOENIX_BUDGET: usize = 8 * 1024 * 1024;
/// ... and the end of its newest `libdiscord` log.
const LIBDISCORD_BUDGET: usize = 4 * 1024 * 1024;

/// Files of the data folder that go in, when they are there.
const FILES: &[&str] = &[
    "loader.log.old",
    "loader.log",
    "launch.log",
    "phoecord.log",
    "install.log",
    "locators.json",
];

/// Where the report's content comes from.
pub struct Sources {
    pub data: PathBuf,
    pub config: PathBuf,
    pub home: Option<PathBuf>,
    /// `~/Library/Logs/DiagnosticReports` on macOS.
    pub crashes: Option<PathBuf>,
    /// Discord Phoenix's own `logs` folder (JSON lines). Only the Windows place is known
    /// (`%LOCALAPPDATA%\Discord-PhoenixData\logs`); on Linux and macOS it is `None` until someone
    /// finds where Phoenix keeps it.
    pub phoenix_logs: Option<PathBuf>,
    /// `(name, value)` lines for `info.txt`.
    pub info: Vec<(String, String)>,
    pub user: Option<String>,
    pub host: Option<String>,
}

impl Sources {
    /// This machine's, for the data folder and config of this run.
    pub fn this_machine(data: PathBuf, config: PathBuf) -> Sources {
        let home = dirs::home_dir();
        let output = |program: &str, args: &[&str]| {
            // By absolute path with a fixed `PATH`, never a same-named
            // program a planted folder put first.
            crate::system::tool_command(program)
                .ok()?
                .args(args)
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .filter(|s| !s.is_empty())
        };
        let mut info = vec![
            (
                "phoecord".to_string(),
                crate::update::current_version().to_string(),
            ),
            (
                "os".to_string(),
                format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
            ),
        ];
        if cfg!(target_os = "macos")
            && let Some(v) = output("sw_vers", &["-productVersion"])
        {
            info.push(("macos".into(), v));
        }
        Sources {
            phoenix_logs: dirs::data_local_dir()
                .filter(|_| cfg!(windows))
                .map(|d| d.join("Discord-PhoenixData").join("logs")),
            crashes: home
                .as_ref()
                .filter(|_| cfg!(target_os = "macos"))
                .map(|h| h.join("Library/Logs/DiagnosticReports")),
            user: std::env::var("USER")
                .or_else(|_| std::env::var("USERNAME"))
                .ok(),
            // The host name on every OS, so the redactor can mask it wherever it appears:
            // macOS asks `scutil`, Windows keeps it in the environment, elsewhere the
            // `hostname` command or `/etc/hostname` says it.
            host: if cfg!(target_os = "macos") {
                output("scutil", &["--get", "LocalHostName"]).or_else(|| output("hostname", &[]))
            } else if cfg!(windows) {
                std::env::var("COMPUTERNAME").ok().filter(|s| !s.is_empty())
            } else {
                output("hostname", &[]).or_else(|| {
                    std::fs::read_to_string("/etc/hostname")
                        .ok()
                        .map(|t| t.trim().to_string())
                        .filter(|s| !s.is_empty())
                })
            },
            data,
            config,
            home,
            info,
        }
    }
}

/// The end of the file, from a line's start, at most `max` bytes. Only a
/// regular file is read: a link where a log was would have the report carry
/// whatever the link points at (a key, another program's log), so it is
/// skipped like a missing file. The read is capped at `max` bytes however
/// large the file is.
fn tail(path: &Path, max: usize) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.file_type().is_symlink() {
        return None;
    }
    let mut f = std::fs::File::open(path).ok()?;
    if !f.metadata().ok()?.is_file() {
        return None;
    }
    let len = f.metadata().ok()?.len();
    let from = len.saturating_sub(max as u64);
    f.seek(SeekFrom::Start(from)).ok()?;
    let mut bytes = Vec::new();
    f.take(max as u64).read_to_end(&mut bytes).ok()?;
    if from > 0 {
        let cut = bytes.iter().position(|&b| b == b'\n').map_or(0, |i| i + 1);
        bytes.drain(..cut);
    }
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The config keys a report may carry, and only in the shapes named here: everything else
/// in `config.toml` (paths in `also_inject`, themes, replacement rules, keys a newer or
/// older PhoeCord wrote) stays out, whatever it holds.
const CONFIG_ALLOWED: &[&str] = &[
    "language",
    "phoenix.release",
    "phoenix.build",
    "phoenix.share_data",
    "phoenix.no_expiry",
    "phoenix.no_tray",
    "phoenix.also_inject (count)",
];

/// The language and how Discord is run; nothing else of the config.
fn config_summary(path: &Path) -> String {
    let Some(table) = tail(path, 256 * 1024).and_then(|t| t.parse::<toml::Table>().ok()) else {
        return "config.toml is missing or cannot be read\n".into();
    };
    let mut out = String::new();
    for key in CONFIG_ALLOWED {
        let value = match *key {
            // A language tag, not free text: anything else is not a language.
            "language" => table
                .get("language")
                .and_then(|v| v.as_str())
                .filter(|v| {
                    (2..=16).contains(&v.len())
                        && v.chars().all(|c| c.is_ascii_alphabetic() || c == '-')
                })
                .map(|v| format!("language = \"{v}\"\n")),
            "phoenix.release" => table
                .get("phoenix")
                .and_then(|v| v.get("release"))
                .and_then(|v| v.as_str())
                .filter(|v| matches!(*v, "stable" | "canary"))
                .map(|v| format!("phoenix.release = \"{v}\"\n")),
            // A build is `latest`, `installed` or a version number, never a path.
            "phoenix.build" => table
                .get("phoenix")
                .and_then(|v| v.get("build"))
                .and_then(|v| v.as_str())
                .filter(|v| {
                    matches!(*v, "latest" | "installed")
                        || (!v.is_empty()
                            && v.len() <= 32
                            && v.chars().all(|c| c.is_ascii_digit() || c == '.'))
                })
                .map(|v| format!("phoenix.build = \"{v}\"\n")),
            "phoenix.share_data" | "phoenix.no_expiry" | "phoenix.no_tray" => {
                let name = key.strip_prefix("phoenix.").expect("a phoenix key");
                table
                    .get("phoenix")
                    .and_then(|v| v.get(name))
                    .and_then(|v| v.as_bool())
                    .map(|v| format!("phoenix.{name} = {v}\n"))
            }
            // How many extra DLLs are injected, never where they live.
            "phoenix.also_inject (count)" => table
                .get("phoenix")
                .and_then(|v| v.get("also_inject"))
                .and_then(|v| v.as_array())
                .map(|v| format!("phoenix.also_inject = {} path(s)\n", v.len())),
            _ => None,
        };
        if let Some(line) = value {
            out += &line;
        }
    }
    out
}

/// The newest crash reports of a Discord that had PhoeCord's loader in it, or of PhoeCord itself.
fn crash_reports(dir: &Path, now: SystemTime) -> Vec<(String, String)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<(SystemTime, String, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let lower = name.to_ascii_lowercase();
            // `Discord-...` / `phoecord-...`, not any name that merely starts alike.
            let ours = ["discord", "phoecord"].iter().any(|base| {
                lower
                    .strip_prefix(base)
                    .is_some_and(|rest| rest.starts_with(['-', '_', '.']))
            });
            let meta = e.path().symlink_metadata().ok()?;
            if !meta.is_file() || meta.file_type().is_symlink() {
                return None;
            }
            let at = meta.modified().ok()?;
            let fresh = now.duration_since(at).map_or(true, |age| age <= CRASH_AGE);
            (ours && lower.ends_with(".ips") && fresh).then(|| (at, name, e.path()))
        })
        .collect();
    found.sort_by_key(|a| std::cmp::Reverse(a.0));
    found
        .into_iter()
        .filter_map(|(_, name, path)| Some((name, tail(&path, TAIL)?)))
        .filter(|(_, text)| text.to_ascii_lowercase().contains("phoecord"))
        .take(CRASHES)
        .collect()
}

/// `discord-desktop.log` and its numbered rotations, exactly: not
/// `discord-desktop.log.bak`, not `discord-desktop.logger`.
fn is_desktop_log(lower: &str) -> bool {
    match lower.strip_prefix("discord-desktop.log") {
        Some("") => true,
        Some(rest) => rest
            .strip_prefix('.')
            .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())),
        None => false,
    }
}

/// `libdiscord.log` and its numbered rotations (`libdiscord.1.log`), exactly.
fn is_libdiscord_log(lower: &str) -> bool {
    if lower == "libdiscord.log" {
        return true;
    }
    lower
        .strip_prefix("libdiscord.")
        .and_then(|rest| rest.strip_suffix(".log"))
        .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

/// Phoenix's log files in `dir` as `(name, text)`: `discord-desktop.log` and its rotations (newest
/// first, `PHOENIX_BUDGET` bytes in all) and the end of the newest `libdiscord*.log`
/// (`LIBDISCORD_BUDGET`). Not the `.lock` file, not `discord_clips.log`. `None`: no such folder.
fn phoenix_logs(dir: &Path) -> Option<Vec<(String, String)>> {
    let mut desktop: Vec<(SystemTime, String, PathBuf)> = Vec::new();
    let mut lib: Vec<(SystemTime, String, PathBuf)> = Vec::new();
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let Ok(name) = e.file_name().into_string() else {
            continue;
        };
        let Ok(meta) = e.path().symlink_metadata() else {
            continue;
        };
        if !meta.is_file() || meta.file_type().is_symlink() {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        let at = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        let entry = (at, name, e.path());
        if is_desktop_log(&lower) {
            desktop.push(entry);
        } else if is_libdiscord_log(&lower) {
            lib.push(entry);
        }
    }
    desktop.sort_by_key(|a| std::cmp::Reverse(a.0));
    lib.sort_by_key(|a| std::cmp::Reverse(a.0));
    let mut left = PHOENIX_BUDGET;
    let mut out = Vec::new();
    for (_, name, path) in desktop {
        if left == 0 {
            break;
        }
        if let Some(text) = tail(&path, left.min(TAIL)) {
            left = left.saturating_sub(text.len().max(1));
            out.push((name, text));
        }
    }
    if let Some((_, name, path)) = lib.into_iter().next()
        && let Some(text) = tail(&path, LIBDISCORD_BUDGET)
    {
        out.push((name, text));
    }
    Some(out)
}

/// Keys of Phoenix's JSON lines whose value is hidden whatever it looks like.
const SECRET_KEYS: &[&str] = &[
    "token",
    "authorization",
    "cookie",
    "password",
    "passwd",
    "secret",
    "email",
    "phone",
    "ticket",
    "session",
    "api_key",
    "apikey",
    "fingerprint",
];

fn hide_secret_fields(v: &mut serde_json::Value) {
    match v {
        serde_json::Value::Object(map) => {
            for (k, val) in map.iter_mut() {
                let k = k.to_ascii_lowercase();
                if SECRET_KEYS.iter().any(|s| k.contains(s)) {
                    *val = serde_json::Value::String("<hidden>".into());
                } else {
                    hide_secret_fields(val);
                }
            }
        }
        serde_json::Value::Array(a) => a.iter_mut().for_each(hide_secret_fields),
        _ => {}
    }
}

/// Phoenix's log with the fields that can hold secrets hidden by name; the [`Redactor`] then goes
/// over all of it. A line that is not JSON is left to the redactor alone.
fn mask_phoenix_log(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        match serde_json::from_str::<serde_json::Value>(line) {
            // Any JSON value, not only an object: an array line can hold
            // objects with secret fields just the same.
            Ok(mut v) if v.is_object() || v.is_array() => {
                hide_secret_fields(&mut v);
                out += &v.to_string();
            }
            _ => out += line,
        }
        out.push('\n');
    }
    out
}

/// Writes the report's files, masked, into `dir` (made here).
pub fn stage(src: &Sources, dir: &Path, now: SystemTime) -> Result<()> {
    stage_listed(src, dir, now).map(|_| ())
}

/// [`stage`], answering with the names written, in order: the zip is made
/// from exactly this list, never from whatever a later listing of the
/// staging folder finds there.
fn stage_listed(src: &Sources, dir: &Path, now: SystemTime) -> Result<Vec<String>> {
    make_private_dir(dir)?;
    let home = src.home.as_ref().and_then(|h| h.to_str());
    let mut red = Redactor::new(home, src.user.as_deref(), src.host.as_deref());
    let mut names: Vec<String> = Vec::new();
    let mut put = |name: &str, text: &str, names: &mut Vec<String>| -> Result<()> {
        // A plain name in the staging folder, created new: a file or link
        // already there under a report name is never written through.
        if name.is_empty() || name.contains(['/', '\\']) || name == ".." {
            anyhow::bail!("not a report file name: {name}");
        }
        let path = dir.join(name);
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            opts.mode(0o600);
        }
        let mut file = opts
            .open(&path)
            .with_context(|| format!("writing {}", path.display()))?;
        use std::io::Write as _;
        file.write_all(red.redact(text).as_bytes())
            .with_context(|| format!("writing {}", path.display()))?;
        names.push(name.to_string());
        Ok(())
    };
    let phoenix = src.phoenix_logs.as_deref().and_then(phoenix_logs);
    let mut info: String = src
        .info
        .iter()
        .map(|(k, v)| format!("{k}: {v}\n"))
        .collect();
    info += &format!(
        "verbose logs: {}\n",
        phoecord_core::verbose::is_on(&src.data)
    );
    if phoenix.as_ref().is_none_or(|files| files.is_empty()) {
        info += "Discord Phoenix log: not found\n";
    }
    put("info.txt", &info, &mut names)?;
    put(
        "config-summary.txt",
        &config_summary(&src.config),
        &mut names,
    )?;
    for name in FILES {
        if let Some(text) = tail(&src.data.join(name), TAIL) {
            put(name.rsplit('/').next().unwrap_or(name), &text, &mut names)?;
        }
    }
    if let Some(files) = phoenix {
        for (name, text) in files {
            put(
                &format!("phoenix-{name}"),
                &mask_phoenix_log(&text),
                &mut names,
            )?;
        }
    }
    if let Some(crashes) = &src.crashes {
        for (name, text) in crash_reports(crashes, now) {
            put(&format!("crash-{name}"), &text, &mut names)?;
        }
    }
    Ok(names)
}

/// Make `dir` as a folder only its owner can enter (`0700` on Unix), or
/// accept it while it already is a plain folder. A link in its place is
/// refused: the report's masked logs must not land wherever it points.
fn make_private_dir(dir: &Path) -> Result<()> {
    match dir.symlink_metadata() {
        Ok(meta) if meta.is_dir() && !meta.file_type().is_symlink() => {
            // An existing folder is tightened too: accepted as it was, a
            // world-readable staging folder would expose the masked logs.
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
            }
            return Ok(());
        }
        Ok(_) => anyhow::bail!("{} is not a plain folder", dir.display()),
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            return Err(e).with_context(|| format!("checking {}", dir.display()));
        }
        Err(_) => {}
    }
    #[allow(unused_mut)] // mutated only on Unix, for the mode
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        builder.mode(0o700);
    }
    builder
        .create(dir)
        .with_context(|| format!("creating {}", dir.display()))
}

/// The named files of `dir` into a zip at `zip`, under a top folder named
/// like `dir`. The zip is created new: a file or link already there under
/// the report's predictable name is never truncated or written through, the
/// caller picks the next name instead. Each staged file is checked to still
/// be a regular file and read with a cap, so a link swapped in after staging
/// contributes nothing.
fn write_zip(dir: &Path, zip: &Path, names: &[String]) -> Result<()> {
    use std::io::{Read as _, Write as _};
    let top = dir.file_name().and_then(|n| n.to_str()).unwrap_or("logs");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let file = options
        .open(zip)
        .with_context(|| format!("creating {}", zip.display()))?;
    let mut w = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for name in names {
        let path = dir.join(name);
        let meta = path
            .symlink_metadata()
            .with_context(|| format!("checking {}", path.display()))?;
        if !meta.is_file() || meta.file_type().is_symlink() {
            anyhow::bail!("{} is not a regular file", path.display());
        }
        let mut bytes = Vec::new();
        std::fs::File::open(&path)
            .and_then(|f| {
                f.take((TAIL + 1024 * 1024 + 1) as u64)
                    .read_to_end(&mut bytes)
            })
            .with_context(|| format!("reading {}", path.display()))?;
        // Over the cap is an error, never a silently truncated file in the
        // zip that looks whole.
        if bytes.len() > TAIL + 1024 * 1024 {
            anyhow::bail!("{} grew past the report limit", path.display());
        }
        w.start_file(format!("{top}/{name}"), opts)?;
        w.write_all(&bytes)?;
    }
    w.finish()?;
    Ok(())
}

/// A suffix nobody can guess ahead of time, from the OS random source: the
/// report's staging folder sits in the shared temp folder, and a name that
/// can be predicted can be planted as a link before the report is written
/// into it.
fn random_suffix() -> String {
    let mut bytes = [0u8; 16];
    if !fill_random(&mut bytes) {
        // No OS random source answered: the OS-seeded hash keys, the pid, the
        // clock and a per-process counter still make the name unguessable
        // ahead of time, and `create_dir` below refuses a planted folder.
        use std::collections::hash_map::RandomState;
        use std::hash::{BuildHasher, Hasher};
        static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        for chunk in bytes.chunks_mut(8) {
            let mut hasher = RandomState::new().build_hasher();
            hasher.write_u32(std::process::id());
            hasher.write_u128(
                SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .map_or(0, |d| d.as_nanos()),
            );
            hasher.write_u64(COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
            chunk.copy_from_slice(&hasher.finish().to_le_bytes()[..chunk.len()]);
        }
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(unix)]
fn fill_random(bytes: &mut [u8]) -> bool {
    use std::io::Read as _;
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(bytes))
        .is_ok()
}

#[cfg(windows)]
fn fill_random(bytes: &mut [u8]) -> bool {
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn SystemFunction036(buffer: *mut u8, length: u32) -> u8;
    }
    // SAFETY: `bytes` is writable for its whole length.
    unsafe { SystemFunction036(bytes.as_mut_ptr(), bytes.len() as u32) != 0 }
}

#[cfg(not(any(unix, windows)))]
fn fill_random(_bytes: &mut [u8]) -> bool {
    false
}

/// `phoecord-logs-<time>.zip` in `out`.
pub fn collect(src: &Sources, out: &Path) -> Result<PathBuf> {
    let now = SystemTime::now();
    let t = time::OffsetDateTime::from(now);
    let name = format!(
        "phoecord-logs-{:04}-{:02}-{:02}-{:02}{:02}{:02}",
        t.year(),
        u8::from(t.month()),
        t.day(),
        t.hour(),
        t.minute(),
        t.second()
    );
    // Made here and only here, owner-only, under a random name: `create_dir`
    // fails on a folder or link that is already there, so a planted one is
    // never written into; a fresh name is tried instead.
    let mut work = None;
    for _ in 0..16 {
        let candidate =
            std::env::temp_dir().join(format!("{name}-{}-{}", std::process::id(), random_suffix()));
        #[allow(unused_mut)] // mutated only on Unix, for the mode
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt as _;
            builder.mode(0o700);
        }
        match builder.create(&candidate) {
            Ok(()) => {
                work = Some(candidate);
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(e).with_context(|| format!("creating {}", candidate.display()));
            }
        }
    }
    let work = work.context("creating the report's temporary folder")?;
    let stage_dir = work.join(&name);
    let result = stage_listed(src, &stage_dir, now).and_then(|names| {
        std::fs::create_dir_all(out).with_context(|| format!("creating {}", out.display()))?;
        // A report from the same second is not overwritten, and a planted
        // link of that name is not written through: the zip is created new
        // under the first free name.
        let mut zip = out.join(format!("{name}.zip"));
        for n in 2..1000 {
            match write_zip(&stage_dir, &zip, &names) {
                Ok(()) => return Ok(zip),
                Err(e)
                    if e.downcast_ref::<std::io::Error>()
                        .is_some_and(|e| e.kind() == std::io::ErrorKind::AlreadyExists) =>
                {
                    zip = out.join(format!("{name}-{n}.zip"));
                }
                Err(e) => {
                    // No half-written report under a name that looks done.
                    let _ = std::fs::remove_file(&zip);
                    return Err(e);
                }
            }
        }
        anyhow::bail!("no free name for the report in {}", out.display())
    });
    // Only the folder made above, and a link swapped in for it would lose only the link.
    let _ = crate::uninstall::remove_tree(&work);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn sources(root: &Path) -> Sources {
        Sources {
            data: root.join("data"),
            config: root.join("config.toml"),
            home: Some(root.to_path_buf()),
            crashes: Some(root.join("crashes")),
            phoenix_logs: Some(root.join("phoenix/logs")),
            info: vec![("phoecord".into(), "1.0.0".into())],
            user: None,
            host: None,
        }
    }

    #[test]
    fn only_the_named_files_go_in_and_they_are_masked() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        write(&root.join("data/loader.log"), "mail me@example.com\n");
        write(&root.join("data/bypass-status.json"), "{}");
        write(&root.join("data/bypass-networks.json"), "{}");
        write(&root.join("data/dev-token"), "secret");
        write(&root.join("data/ca.key"), "key");
        write(&root.join("data/loader.log.old"), "before\n");
        write(
            &root.join("data/plugins/message_logger/messages.jsonl"),
            "hi",
        );
        write(
            &root.join("data/plugins/quest_master/questmaster.log"),
            "q\n",
        );
        write(
            &root.join("config.toml"),
            "language = \"ja\"\n[plugins.text_replace]\nenabled = true\nrules = \"mine\"\n",
        );
        write(
            &root.join("crashes/Discord-1.ips"),
            "libphoecord_loader.dylib",
        );
        write(&root.join("crashes/Discord-2.ips"), "a plain Discord crash");
        write(&root.join("crashes/Safari-1.ips"), "phoecord");
        let out = root.join("out");
        stage(&sources(root), &out, SystemTime::now()).unwrap();
        let mut names: Vec<String> = std::fs::read_dir(&out)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "config-summary.txt",
                "crash-Discord-1.ips",
                "info.txt",
                "loader.log",
                "loader.log.old"
            ]
        );
        let read = |n: &str| std::fs::read_to_string(out.join(n)).unwrap();
        assert_eq!(read("loader.log"), "mail <email>\n");
        let config = read("config-summary.txt");
        assert!(config.contains("language"), "{config}");
        assert!(!config.contains("mine") && !config.contains("text_replace"));
    }

    const PHOENIX_LINE: &str = r#"{"v":1,"timestamp":"2026-12-18T10:00:00Z","level":"INFO","target":"net","message":"connect from 8.8.4.4 for me@example.com","fields":{"token":"abc","user":{"Authorization":"Bearer x","phone":"+4912345678"},"channel_id":"123456789012345678"}}"#;

    #[test]
    fn phoenix_logs_are_picked_up_newest_first_and_masked() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        let logs = root.join("phoenix/logs");
        write(&logs.join("discord-desktop.log.1"), "old line\n");
        std::thread::sleep(Duration::from_millis(30));
        write(
            &logs.join("discord-desktop.log"),
            &format!("{PHOENIX_LINE}\nnot json\n"),
        );
        write(&logs.join("other.txt"), "no");
        let out = root.join("out");
        stage(&sources(root), &out, SystemTime::now()).unwrap();
        let text = std::fs::read_to_string(out.join("phoenix-discord-desktop.log")).unwrap();
        assert!(text.contains("not json") && text.contains("\"level\":\"INFO\""));
        for secret in [
            "abc",
            "Bearer",
            "+4912345678",
            "me@example.com",
            "8.8.4.4",
            "123456789012345678",
        ] {
            assert!(!text.contains(secret), "{secret} leaked: {text}");
        }
        assert!(out.join("phoenix-discord-desktop.log.1").exists());
        assert!(!out.join("phoenix-other.txt").exists());
        let info = std::fs::read_to_string(out.join("info.txt")).unwrap();
        assert!(!info.contains("not found"));
    }

    #[test]
    fn a_missing_phoenix_folder_is_skipped_and_noted() {
        let t = tempfile::tempdir().unwrap();
        let out = t.path().join("out");
        stage(&sources(t.path()), &out, SystemTime::now()).unwrap();
        let info = std::fs::read_to_string(out.join("info.txt")).unwrap();
        assert!(info.contains("Discord Phoenix log: not found"));
        assert!(!std::fs::read_dir(&out).unwrap().any(|e| {
            e.unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with("phoenix-")
        }));
    }

    #[test]
    fn a_long_log_keeps_its_end_from_a_whole_line() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("l");
        write(&p, "first\nsecond\nthird\n");
        assert_eq!(tail(&p, 9).unwrap(), "third\n");
        assert_eq!(tail(&p, 100).unwrap(), "first\nsecond\nthird\n");
    }

    #[test]
    fn a_zip_comes_out() {
        let t = tempfile::tempdir().unwrap();
        write(&t.path().join("data/loader.log"), "x\n");
        let zip = collect(&sources(t.path()), &t.path().join("Downloads")).unwrap();
        let mut a = zip::ZipArchive::new(std::fs::File::open(&zip).unwrap()).unwrap();
        let names: Vec<String> = (0..a.len())
            .map(|i| a.by_index(i).unwrap().name().unwrap().to_string())
            .collect();
        assert!(
            names.iter().any(|n| n.ends_with("/loader.log")),
            "{names:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_log_is_not_read_into_the_report() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        let secret = root.join("secret.txt");
        write(&secret, "the secret\n");
        std::fs::create_dir_all(root.join("data")).unwrap();
        std::os::unix::fs::symlink(&secret, root.join("data/loader.log")).unwrap();
        write(&root.join("data/phoecord.log"), "ordinary\n");
        std::fs::create_dir_all(root.join("phoenix/logs")).unwrap();
        std::os::unix::fs::symlink(&secret, root.join("phoenix/logs/discord-desktop.log")).unwrap();
        std::fs::create_dir_all(root.join("crashes")).unwrap();
        std::os::unix::fs::symlink(&secret, root.join("crashes/Discord-1.ips")).unwrap();
        let out = root.join("out");
        let names = stage_listed(&sources(root), &out, SystemTime::now()).unwrap();
        assert!(!names.iter().any(|n| n == "loader.log"), "{names:?}");
        assert!(
            !names
                .iter()
                .any(|n| n.starts_with("phoenix-") || n.starts_with("crash-")),
            "{names:?}"
        );
        for name in &names {
            let text = std::fs::read_to_string(out.join(name)).unwrap();
            assert!(!text.contains("the secret"), "{name}: {text}");
        }
        // The staging folder is owner-only.
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&out).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
    }

    #[test]
    fn the_zip_holds_only_the_staged_list_and_never_truncates() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        write(&root.join("data/loader.log"), "x\n");
        let out = root.join("stage");
        let names = stage_listed(&sources(root), &out, SystemTime::now()).unwrap();
        // Planted after staging: not in the list, so not in the zip.
        write(&out.join("planted.txt"), "planted\n");
        let zip = root.join("report.zip");
        write_zip(&out, &zip, &names).unwrap();
        let mut archive = zip::ZipArchive::new(std::fs::File::open(&zip).unwrap()).unwrap();
        let inside: Vec<String> = (0..archive.len())
            .map(|i| archive.by_index(i).unwrap().name().unwrap().to_string())
            .collect();
        assert!(!inside.iter().any(|n| n.contains("planted")), "{inside:?}");
        assert_eq!(inside.len(), names.len());
        // A second write to the same name refuses instead of truncating it.
        let before = std::fs::read(&zip).unwrap();
        assert!(write_zip(&out, &zip, &names).is_err());
        assert_eq!(std::fs::read(&zip).unwrap(), before);
    }

    #[test]
    fn phoenix_rotations_and_libdiscord_go_in_but_not_lock_or_clips() {
        let t = tempfile::tempdir().unwrap();
        let root = t.path();
        let logs = root.join("phoenix/logs");
        for n in [
            "discord-desktop.lock",
            "discord-desktop.log.2",
            "discord-desktop.log.1",
            "discord-desktop.log",
            "libdiscord.1.log",
            "libdiscord.2.log",
            "discord_clips.log",
        ] {
            write(&logs.join(n), &format!("{n}\n"));
            std::thread::sleep(Duration::from_millis(20));
        }
        let got = phoenix_logs(&logs).unwrap();
        let names: Vec<&str> = got.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            [
                "discord-desktop.log",
                "discord-desktop.log.1",
                "discord-desktop.log.2",
                "libdiscord.2.log"
            ]
        );
    }

    #[test]
    fn array_log_lines_have_secret_fields_hidden() {
        let out = mask_phoenix_log(r#"[{"token":"abc123","ok":1}]"#);
        assert!(!out.contains("abc123"), "{out}");
        assert!(out.contains("<hidden>"), "{out}");
    }
}
