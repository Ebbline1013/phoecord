//! What `phoecord launch` tells the loader it injects, and the check cache both of them write.
//!
//! `phoecord launch --channel phoenix` runs the hook locators on `Discord.exe` on disk
//! ([`crate::check::ui_plan`]) and keeps the verdict in [`CheckCache`] (`phoenix-check.json` in
//! PhoeCord's data folder), keyed by the client's `.text` hash and the signature folder's hash
//! ([`crate::signatures::folder_hash`]): a Phoenix update, a signature hot-fix or a PhoeCord
//! update each miss the cache and re-run the check. A build whose hooks fail in a session is
//! marked failed ([`mark_failed`]), so the next launch goes gate-only until the signature folder
//! or the PhoeCord release changes.
//!
//! The launcher passes the cache location to the injected loader in its environment:
//!
//! | Variable | Value |
//! |:---|:---|
//! | [`ENV_CACHE`] | the cache file, for [`mark_failed`] |
//! | [`ENV_SIGNATURES_HASH`] | the signature folder's hash the decision was made with |
//!
//! Plain file and environment access, no OS code: built with and without the `dll` feature.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::{fs, io};

/// The transport variable older launchers set. Nothing reads it any more; it is only removed
/// again when the client restarts itself, so it cannot leak into a later launch.
pub const ENV_MODE: &str = "PHOECORD_TRANSPORT";
/// The check cache file the loader writes the "failed" mark to.
pub const ENV_CACHE: &str = "PHOECORD_CHECK_CACHE";
/// The signature folder's hash the launch was decided with (the "failed" mark is keyed by it).
pub const ENV_SIGNATURES_HASH: &str = "PHOECORD_SIGNATURES_HASH";
/// The `phoecord` program that started this client, so the settings page's "Restart Discord"
/// can start it again with the loader (2.3.24).
pub const ENV_LAUNCHER: &str = "PHOECORD_LAUNCHER";
/// Gate-only (2.4.30): `1` when the launcher wants the access gate's bypass and nothing else,
/// as on a Discord build PhoeCord was not checked on. Phoenix's own restart passes it on to the
/// next launch, since the restarted `phoecord launch` inherits this process's environment.
pub const ENV_GATE_ONLY: &str = "PHOECORD_GATE_ONLY";
/// The Phoenix build a launch started (2.4.30): `installed`, or a version kept beside it.
/// Phoenix's own restart passes it on, so Ctrl+R starts the same build again.
pub const ENV_BUILD: &str = "PHOECORD_BUILD";
/// The cache's file name in PhoeCord's data folder.
pub const CACHE_FILE: &str = "phoenix-check.json";

/// Whether `value`, [`ENV_GATE_ONLY`]'s, asks for gate-only.
#[must_use]
pub fn gate_only_value(value: Option<&str>) -> bool {
    value.is_some_and(|v| v.trim() == "1")
}

/// Whether this process was launched gate-only ([`ENV_GATE_ONLY`]).
#[must_use]
pub fn gate_only_from_env() -> bool {
    gate_only_value(std::env::var(ENV_GATE_ONLY).ok().as_deref())
}

/// What `phoecord launch` told this process (the loader side of the seam).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Launched {
    /// Where to write the "failed" mark; `None` when the launcher gave none.
    pub cache: Option<PathBuf>,
    pub signatures_hash: Option<String>,
}

impl Launched {
    /// From this process's environment; `None` when it was not started by `phoecord launch`
    /// (a sideloaded DLL, `phoecord dev inject`).
    pub fn from_env() -> Option<Launched> {
        Launched::from_vars(|k| std::env::var(k).ok())
    }

    pub fn from_vars(get: impl Fn(&str) -> Option<String>) -> Option<Launched> {
        let cache = get(ENV_CACHE).filter(|s| !s.is_empty()).map(PathBuf::from);
        let signatures_hash = get(ENV_SIGNATURES_HASH).filter(|s| !s.is_empty());
        if cache.is_none() && signatures_hash.is_none() {
            return None;
        }
        Some(Launched {
            cache,
            signatures_hash,
        })
    }
}

/// What the check found for one client build with one signature folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Verdict {
    pub text_hash: String,
    pub signatures_hash: String,
    /// The entry points that were not found, one line each.
    #[serde(default)]
    pub missing: Vec<String>,
    /// A hook failed during a session of this build with these signatures: the next launches go
    /// gate-only until the signature folder changes.
    #[serde(default)]
    pub failed: bool,
}

/// The `.text` hash of the exe as last read, so a launch with an unchanged file does not hash its
/// few hundred MB again. Only a shortcut to the key: the key itself is the `.text` hash.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExeStamp {
    pub path: PathBuf,
    pub len: u64,
    /// Modification time, nanoseconds since the Unix epoch.
    pub modified: u64,
    pub text_hash: String,
}

/// `phoenix-check.json`: the verdicts of the last few builds.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckCache {
    #[serde(default)]
    pub builds: Vec<Verdict>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exe: Option<ExeStamp>,
}

impl CheckCache {
    /// How many builds are kept, newest first.
    pub const MAX_BUILDS: usize = 8;
    /// The most missing-entry lines one verdict keeps.
    const MAX_MISSING: usize = 128;
    /// The largest cache file read: eight verdicts are a few KB, so one far past this is
    /// not held whole; it counts as broken and the check simply runs again.
    const MAX_BYTES: u64 = 1 << 20;

    /// The cache at `path`; empty when there is none or it does not parse (a broken cache only
    /// costs one check, never a launch).
    pub fn load(path: &Path) -> CheckCache {
        Self::parse(
            crate::search::read_up_to(path, Self::MAX_BYTES)
                .ok()
                .filter(|b| b.len() as u64 <= Self::MAX_BYTES)
                .as_deref(),
        )
    }

    fn parse(bytes: Option<&[u8]>) -> CheckCache {
        let mut cache: CheckCache = bytes
            .filter(|b| b.len() as u64 <= Self::MAX_BYTES)
            .and_then(|b| serde_json::from_slice(b).ok())
            .unwrap_or_default();
        cache.builds.truncate(Self::MAX_BUILDS);
        for verdict in &mut cache.builds {
            verdict.missing.truncate(Self::MAX_MISSING);
        }
        cache
    }

    /// Writes the cache in one rename, so a reader never sees half a file. The temporary
    /// file is a fresh name created exclusively, never the old fixed one a link could be
    /// planted at, and a link at `path` is replaced as itself, not written through.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        use io::Write;
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let body = serde_json::to_vec_pretty(self).map_err(io::Error::other)?;
        let (tmp, mut file) = crate::search::create_temporary(path, false)?;
        let written = file.write_all(&body).and_then(|()| file.sync_all());
        drop(file);
        match written {
            Ok(()) => crate::search::rename_replacing(&tmp, path),
            Err(e) => {
                let _ = fs::remove_file(&tmp);
                Err(e)
            }
        }
    }

    /// The verdict for this build with this signature folder, if one was recorded.
    pub fn lookup(&self, text_hash: &str, signatures_hash: &str) -> Option<&Verdict> {
        self.builds
            .iter()
            .find(|v| v.text_hash == text_hash && v.signatures_hash == signatures_hash)
    }

    /// Records a verdict. It replaces whatever was kept for the same build, including a "failed"
    /// mark made with an older signature folder: a hot-fix lifts the mark this way.
    pub fn record(&mut self, mut verdict: Verdict) {
        verdict.missing.truncate(Self::MAX_MISSING);
        self.builds.retain(|v| v.text_hash != verdict.text_hash);
        self.builds.insert(0, verdict);
        self.builds.truncate(Self::MAX_BUILDS);
    }

    /// Marks this build with this signature folder failed.
    pub fn mark_failed(&mut self, text_hash: &str, signatures_hash: &str) {
        let mut v = self
            .lookup(text_hash, signatures_hash)
            .cloned()
            .unwrap_or_else(|| Verdict {
                text_hash: text_hash.to_string(),
                signatures_hash: signatures_hash.to_string(),
                missing: Vec::new(),
                failed: false,
            });
        v.failed = true;
        self.record(v);
    }
}

/// Marks a build failed in the cache file at `cache`: the next `phoecord launch --channel
/// phoenix` goes gate-only until the signature folder's hash changes. `text_hash` is the running
/// build's, `signatures_hash` the one the launcher passed in [`ENV_SIGNATURES_HASH`].
pub fn mark_failed(cache: &Path, text_hash: &str, signatures_hash: &str) -> io::Result<()> {
    // Through the same locked change as every other cache: the launcher may
    // be recording a verdict in this file at the same moment, and a plain
    // load-save here would save over it (or it over this mark).
    crate::search::change_whole(cache, |old| {
        let mut c = CheckCache::parse(old);
        c.mark_failed(text_hash, signatures_hash);
        Ok(serde_json::to_vec_pretty(&c)?)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verdict(text: &str, sigs: &str) -> Verdict {
        Verdict {
            text_hash: text.into(),
            signatures_hash: sigs.into(),
            missing: Vec::new(),
            failed: false,
        }
    }

    #[test]
    fn the_loader_reads_what_the_launcher_set() {
        let vars = |k: &str| match k {
            ENV_CACHE => Some("/data/phoenix-check.json".to_string()),
            ENV_SIGNATURES_HASH => Some("ab".to_string()),
            _ => None,
        };
        assert_eq!(
            Launched::from_vars(vars),
            Some(Launched {
                cache: Some("/data/phoenix-check.json".into()),
                signatures_hash: Some("ab".into()),
            })
        );
        // Not started by `phoecord launch`: nothing.
        assert_eq!(Launched::from_vars(|_| None), None);
    }

    #[test]
    fn a_verdict_is_found_only_under_both_hashes() {
        let mut c = CheckCache::default();
        c.record(verdict("t1", "s1"));
        assert!(c.lookup("t1", "s1").is_some());
        assert!(c.lookup("t1", "s2").is_none());
        assert!(c.lookup("t2", "s1").is_none());
    }

    #[test]
    fn a_new_signature_folder_replaces_the_failed_mark() {
        let mut c = CheckCache::default();
        c.record(verdict("t1", "s1"));
        c.mark_failed("t1", "s1");
        assert!(c.lookup("t1", "s1").unwrap().failed);
        // The hot-fix's check is recorded for the same build: one entry, no mark.
        c.record(verdict("t1", "s2"));
        assert_eq!(c.builds.len(), 1);
        assert!(!c.lookup("t1", "s2").unwrap().failed);
    }

    #[test]
    fn a_mark_without_a_check_is_kept_too() {
        let mut c = CheckCache::default();
        c.mark_failed("t9", "s9");
        assert!(c.lookup("t9", "s9").unwrap().failed);
    }

    #[test]
    fn only_the_newest_builds_are_kept() {
        let mut c = CheckCache::default();
        for i in 0..CheckCache::MAX_BUILDS + 3 {
            c.record(verdict(&format!("t{i}"), "s"));
        }
        assert_eq!(c.builds.len(), CheckCache::MAX_BUILDS);
        assert_eq!(
            c.builds[0].text_hash,
            format!("t{}", CheckCache::MAX_BUILDS + 2)
        );
        assert!(c.lookup("t0", "s").is_none());
    }

    #[test]
    fn the_file_round_trips_and_a_broken_one_is_empty() {
        let dir = std::env::temp_dir().join(format!("phoecord-choice-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("sub").join(CACHE_FILE);
        assert_eq!(CheckCache::load(&path), CheckCache::default());
        mark_failed(&path, "t1", "s1").unwrap();
        let mut c = CheckCache::load(&path);
        assert!(c.lookup("t1", "s1").unwrap().failed);
        c.exe = Some(ExeStamp {
            path: "/x/Discord.exe".into(),
            len: 5,
            modified: 7,
            text_hash: "t1".into(),
        });
        c.save(&path).unwrap();
        assert_eq!(CheckCache::load(&path), c);
        fs::write(&path, b"{ not json").unwrap();
        assert_eq!(CheckCache::load(&path), CheckCache::default());
        // Far past the size a real cache reaches: not read whole, counts as broken.
        fs::write(&path, vec![b' '; (CheckCache::MAX_BYTES + 1) as usize]).unwrap();
        assert_eq!(CheckCache::load(&path), CheckCache::default());
        fs::remove_dir_all(&dir).unwrap();
    }
}
