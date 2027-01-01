//! Portable mode's tidy-up of `%LOCALAPPDATA%\DiscordPhoenix` (PhoeCord Portable M9, Windows).
//!
//! Phoenix resolves the known folder itself (`SHGetKnownFolderPath`), so it writes caches and logs
//! to the PC's own `%LOCALAPPDATA%\DiscordPhoenix` although the environment points into the
//! portable folder. A portable run must leave the PC as it found it, so [`Guard::begin`] notes
//! whether that folder exists before the client starts; only when it did not, a marker
//! `<data>\phoenix-appdata.created` (the folder's path, then the PC's name) is written, and
//! [`Guard::end`] deletes the folder once the client is gone. [`cleanup_leftover`] does the same for
//! what a crash left behind, on the next portable launch, and only when the marker names that very
//! folder on this very PC. A folder that existed before is never touched.
//!
//! The folder is also where an installed Phoenix lives (`app`, `phoecord-builds`, `accounts.json`,
//! `store`), and one may have been installed since the marker was written. So it is deleted only
//! while it holds nothing but [`OWN`], what a portable client writes there; with anything else in
//! it, only the marker goes. Outside portable mode every function does nothing.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

/// The marker's name in the data folder.
pub const MARKER: &str = "phoenix-appdata.created";

/// The folder's name under `%LOCALAPPDATA%`.
pub const FOLDER: &str = "DiscordPhoenix";

/// All that a portable client writes into the PC's folder: its accounts, messages and settings go to
/// `LIBDISCORD_DATA_DIR`, in the portable folder.
const OWN: [&str; 2] = ["cache", "logs"];

/// `<data>\phoenix-appdata.created`.
pub fn marker_path(data: &Path) -> PathBuf {
    data.join(MARKER)
}

/// The PC's own `DiscordPhoenix` folder: the known folder, not `LOCALAPPDATA` (which portable mode
/// points into its own folder).
pub fn real_dir() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join(FOLDER))
}

/// This PC's name, for the marker: a portable folder on a stick meets other PCs, where the same
/// user name gives the same path.
fn this_pc() -> Option<String> {
    let name = std::env::var("COMPUTERNAME").ok()?;
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// Whether the marker's text says PhoeCord saw `dir` missing on the PC `pc`. A damaged marker, one
/// of another PC and one that names no PC (written before 1.4.4) do not.
fn marks(text: &str, dir: &Path, pc: Option<&str>) -> bool {
    let mut lines = text.lines().map(str::trim);
    let path = lines.next().filter(|l| !l.is_empty());
    let on = lines.next().filter(|l| !l.is_empty());
    path.is_some_and(|p| Path::new(p) == dir) && on.is_some() && on == pc
}

/// The marker's text, capped and never through a link.
fn marker_text(marker: &Path) -> Option<String> {
    String::from_utf8(crate::shortcut::read_capped(marker, 4096)?).ok()
}

/// Whether `dir` is a plain folder with nothing in it but [`OWN`] folders. `false` when it cannot be
/// read.
fn only_own(dir: &Path) -> bool {
    let plain = |p: &Path| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir());
    plain(dir)
        && std::fs::read_dir(dir).is_ok_and(|entries| {
            entries.into_iter().all(|e| {
                e.is_ok_and(|e| OWN.iter().any(|n| e.file_name() == *n) && plain(&e.path()))
            })
        })
}

/// Deletes the marker, and `dir` before it while it is [`only_own`]. `Ok(true)` when the folder was
/// removed.
fn remove_both(dir: &Path, marker: &Path) -> Result<bool> {
    let ours = only_own(dir);
    if ours {
        for name in OWN {
            match std::fs::remove_dir_all(dir.join(name)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    return Err(e).with_context(|| format!("deleting {}", dir.display()));
                }
                _ => {}
            }
        }
        // Not `remove_dir_all`: what came into the folder meanwhile stays.
        std::fs::remove_dir(dir).with_context(|| format!("deleting {}", dir.display()))?;
    } else if dir.exists() {
        tracing::info!(
            "portable: {} holds more than a portable run leaves; keeping it",
            dir.display()
        );
    }
    // Already gone is the state wanted, not a failure that keeps the
    // leftover reported at every start.
    match std::fs::remove_file(marker) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            return Err(e).with_context(|| format!("deleting {}", marker.display()));
        }
        _ => {}
    }
    Ok(ours)
}

/// Start of a portable launch: delete the folder a crashed session left. Only when the marker
/// names exactly `real` on this PC (any other marker deletes nothing but itself) and the folder
/// holds only what a portable client makes. `Ok(true)` when a folder was removed.
pub fn cleanup_leftover(portable: bool, real: &Path, data: &Path) -> Result<bool> {
    // A Phoenix still running may be the crashed session's own client, still writing its
    // caches and logs there: only when none runs is the folder a leftover. Listing the
    // processes costs a moment, so it is asked only when there is a marker to act on.
    let running = portable && marker_path(data).exists() && crate::update::discord_running();
    cleanup_leftover_on(this_pc().as_deref(), portable, real, data, running)
}

fn cleanup_leftover_on(
    pc: Option<&str>,
    portable: bool,
    real: &Path,
    data: &Path,
    phoenix_running: bool,
) -> Result<bool> {
    let marker = marker_path(data);
    if !portable || !marker.exists() || phoenix_running {
        return Ok(false);
    }
    // Another portable session holds the guard: its folder and marker are not a leftover.
    let Some(_lock) = lock(data) else {
        return Ok(false);
    };
    if marker_text(&marker).is_some_and(|t| marks(&t, real, pc)) {
        return remove_both(real, &marker);
    }
    std::fs::remove_file(&marker).ok();
    Ok(false)
}

/// A portable session that must remove the folder the client creates.
#[derive(Debug)]
pub struct Guard {
    dir: PathBuf,
    marker: PathBuf,
    /// Held for the session, so a second portable launch neither cleans this session's
    /// folder up as a leftover nor ends by deleting it under this session's client.
    _lock: std::fs::File,
}

/// The guard's lock in `data`, taken without waiting; `None` when another session holds it
/// (or it cannot be made: then nothing is guarded, which is the safe side).
fn lock(data: &Path) -> Option<std::fs::File> {
    std::fs::create_dir_all(data).ok()?;
    crate::apply_lock::open(&data.join("phoenix-appdata.lock"))
        .ok()
        .flatten()
}

impl Guard {
    /// Before the client starts. `Ok(None)` when not portable and when the folder exists already
    /// (the PC's own, never PhoeCord's to delete).
    pub fn begin(portable: bool, real: &Path, data: &Path) -> Result<Option<Guard>> {
        Guard::begin_on(this_pc().as_deref(), portable, real, data)
    }

    fn begin_on(
        pc: Option<&str>,
        portable: bool,
        real: &Path,
        data: &Path,
    ) -> Result<Option<Guard>> {
        Guard::begin_running(pc, portable, real, data, None)
    }

    /// `running`: whether a Phoenix runs, asked only when a leftover marker is there
    /// (`None` asks the machine then).
    fn begin_running(
        pc: Option<&str>,
        portable: bool,
        real: &Path,
        data: &Path,
        running: Option<bool>,
    ) -> Result<Option<Guard>> {
        if !portable {
            return Ok(None);
        }
        // What a crashed session left goes first, under the same lock this session then
        // holds: the wiring is here, at the one call every portable launch makes, so a
        // leftover is cleaned even when the caller never asks for it separately.
        let Some(held) = lock(data) else {
            return Ok(None);
        };
        let marker = marker_path(data);
        if marker.exists() {
            let running = running.unwrap_or_else(crate::update::discord_running);
            if !running && marker_text(&marker).is_some_and(|t| marks(&t, real, pc)) {
                remove_both(real, &marker)?;
            } else if !running {
                // Another PC's marker, or a damaged one: only the marker goes.
                std::fs::remove_file(&marker).ok();
            }
        }
        if real.exists() {
            return Ok(None);
        }
        // Replaced whole, never written through a link planted at the marker.
        crate::shortcut::write_file_replace(
            &marker,
            format!("{}\n{}\n", real.display(), pc.unwrap_or_default()).as_bytes(),
        )
        .with_context(|| format!("writing {}", marker.display()))?;
        Ok(Some(Guard {
            dir: real.to_path_buf(),
            marker,
            _lock: held,
        }))
    }

    /// The client has exited: delete what it created, unless a Phoenix was installed there
    /// meanwhile. `Ok(true)` when a folder was removed. On a
    /// failure the marker stays, so the next portable launch tries again.
    pub fn end(self) -> Result<bool> {
        remove_both(&self.dir, &self.marker)
    }
}

#[cfg(unix)]
impl Drop for Guard {
    fn drop(&mut self) {
        crate::apply_lock::unlock(&self._lock);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const PC: Option<&str> = Some("DESKTOP-1");

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("phoecord-pdir-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn created_by_the_client_is_removed_at_the_end() {
        let t = temp("created");
        let (real, data) = (t.join("DiscordPhoenix"), t.join("data"));
        let g = Guard::begin_on(PC, true, &real, &data).unwrap().unwrap();
        assert!(marker_path(&data).exists());
        fs::create_dir_all(real.join("cache")).unwrap();
        fs::write(real.join("cache").join("hw-caps-v1.json"), "{}").unwrap();
        assert!(g.end().unwrap());
        assert!(!real.exists());
        assert!(!marker_path(&data).exists());
        let _ = fs::remove_dir_all(&t);
    }

    #[test]
    fn a_folder_that_existed_is_never_touched() {
        let t = temp("existed");
        let (real, data) = (t.join("DiscordPhoenix"), t.join("data"));
        fs::create_dir_all(&real).unwrap();
        assert!(Guard::begin_on(PC, true, &real, &data).unwrap().is_none());
        assert!(!marker_path(&data).exists());
        assert!(real.exists());
        let _ = fs::remove_dir_all(&t);
    }

    #[test]
    fn not_portable_does_nothing() {
        let t = temp("plain");
        let (real, data) = (t.join("DiscordPhoenix"), t.join("data"));
        assert!(Guard::begin_on(PC, false, &real, &data).unwrap().is_none());
        assert!(!marker_path(&data).exists());
        fs::create_dir_all(&real).unwrap();
        fs::create_dir_all(&data).unwrap();
        fs::write(
            marker_path(&data),
            format!("{}\nDESKTOP-1\n", real.display()),
        )
        .unwrap();
        assert!(!cleanup_leftover_on(PC, false, &real, &data, false).unwrap());
        assert!(real.exists());
        let _ = fs::remove_dir_all(&t);
    }

    #[test]
    fn a_crash_leftover_goes_on_the_next_launch() {
        let t = temp("crash");
        let (real, data) = (t.join("DiscordPhoenix"), t.join("data"));
        let _ = Guard::begin_on(PC, true, &real, &data).unwrap().unwrap();
        fs::create_dir_all(real.join("logs")).unwrap();
        // The launcher died: no `end`.
        assert!(cleanup_leftover_on(PC, true, &real, &data, false).unwrap());
        assert!(!real.exists());
        assert!(!marker_path(&data).exists());
        assert!(!cleanup_leftover_on(PC, true, &real, &data, false).unwrap());
        let _ = fs::remove_dir_all(&t);
    }

    #[test]
    fn a_marker_for_another_path_deletes_nothing() {
        let t = temp("other");
        let (real, data) = (t.join("DiscordPhoenix"), t.join("data"));
        let elsewhere = t.join("Important");
        fs::create_dir_all(&elsewhere).unwrap();
        fs::create_dir_all(&real).unwrap();
        fs::create_dir_all(&data).unwrap();
        fs::write(
            marker_path(&data),
            format!("{}\nDESKTOP-1\n", elsewhere.display()),
        )
        .unwrap();
        assert!(!cleanup_leftover_on(PC, true, &real, &data, false).unwrap());
        assert!(elsewhere.exists() && real.exists());
        assert!(!marker_path(&data).exists());
        fs::write(marker_path(&data), "").unwrap();
        assert!(!cleanup_leftover_on(PC, true, &real, &data, false).unwrap());
        assert!(real.exists());
        let _ = fs::remove_dir_all(&t);
    }

    #[test]
    fn end_when_the_client_made_nothing() {
        let t = temp("nothing");
        let (real, data) = (t.join("DiscordPhoenix"), t.join("data"));
        let g = Guard::begin_on(PC, true, &real, &data).unwrap().unwrap();
        assert!(!g.end().unwrap());
        assert!(!marker_path(&data).exists());
        let _ = fs::remove_dir_all(&t);
    }

    #[test]
    fn a_phoenix_installed_since_the_crash_is_kept() {
        for real_thing in ["app", "phoecord-builds", "store"] {
            let t = temp(&format!("installed-{real_thing}"));
            let (real, data) = (t.join("DiscordPhoenix"), t.join("data"));
            let _ = Guard::begin_on(PC, true, &real, &data).unwrap().unwrap();
            fs::create_dir_all(real.join("logs")).unwrap();
            fs::create_dir_all(real.join(real_thing)).unwrap();
            assert!(!cleanup_leftover_on(PC, true, &real, &data, false).unwrap());
            assert!(real.join(real_thing).exists() && real.join("logs").exists());
            assert!(!marker_path(&data).exists());
            let _ = fs::remove_dir_all(&t);
        }
    }

    #[test]
    fn a_phoenix_installed_during_the_session_is_kept() {
        let t = temp("during");
        let (real, data) = (t.join("DiscordPhoenix"), t.join("data"));
        let g = Guard::begin_on(PC, true, &real, &data).unwrap().unwrap();
        fs::create_dir_all(real.join("cache")).unwrap();
        fs::write(real.join("accounts.json"), "{}").unwrap();
        assert!(!g.end().unwrap());
        assert!(real.join("accounts.json").exists() && real.join("cache").exists());
        assert!(!marker_path(&data).exists());
        let _ = fs::remove_dir_all(&t);
    }

    #[test]
    fn a_marker_from_another_pc_or_of_no_pc_deletes_nothing() {
        let t = temp("otherpc");
        let (real, data) = (t.join("DiscordPhoenix"), t.join("data"));
        fs::create_dir_all(real.join("cache")).unwrap();
        fs::create_dir_all(&data).unwrap();
        for (written, here) in [
            ("DESKTOP-2\n", PC),
            ("", PC), // a marker of 1.4.3 and before
            ("DESKTOP-1\n", None),
            ("", None),
        ] {
            fs::write(marker_path(&data), format!("{}\n{written}", real.display())).unwrap();
            assert!(!cleanup_leftover_on(here, true, &real, &data, false).unwrap());
            assert!(real.join("cache").exists());
            assert!(!marker_path(&data).exists());
        }
        let _ = fs::remove_dir_all(&t);
    }

    #[test]
    fn begin_cleans_a_leftover_and_a_second_session_does_not() {
        let t = temp("begin-clean");
        let (real, data) = (t.join("DiscordPhoenix"), t.join("data"));
        // A crashed session: marker and folder, no guard held.
        fs::create_dir_all(real.join("cache")).unwrap();
        fs::create_dir_all(&data).unwrap();
        fs::write(
            marker_path(&data),
            format!("{}\nDESKTOP-1\n", real.display()),
        )
        .unwrap();
        let g = Guard::begin_running(PC, true, &real, &data, Some(false))
            .unwrap()
            .unwrap();
        assert!(!real.exists(), "the leftover went at begin");
        // While this session holds the guard, another launch gets none and the
        // marker stays this session's.
        assert!(
            Guard::begin_running(PC, true, &real, &data, Some(false))
                .unwrap()
                .is_none()
        );
        assert!(marker_path(&data).exists());
        fs::create_dir_all(real.join("logs")).unwrap();
        assert!(g.end().unwrap());
        assert!(!real.exists());
        let _ = fs::remove_dir_all(&t);
    }

    #[test]
    fn a_leftover_is_kept_while_a_phoenix_runs() {
        let t = temp("running");
        let (real, data) = (t.join("DiscordPhoenix"), t.join("data"));
        fs::create_dir_all(real.join("cache")).unwrap();
        fs::create_dir_all(&data).unwrap();
        fs::write(
            marker_path(&data),
            format!("{}\nDESKTOP-1\n", real.display()),
        )
        .unwrap();
        assert!(!cleanup_leftover_on(PC, true, &real, &data, true).unwrap());
        assert!(real.join("cache").exists() && marker_path(&data).exists());
        let _ = fs::remove_dir_all(&t);
    }
}
