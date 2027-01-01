//! The files and shortcuts of profiles (`phoecord_core::profile`): a second Discord Phoenix with
//! its own account, themes and data. A new profile starts signed out; nothing of the main
//! account's is copied, only PhoeCord's own settings and themes.

use crate::log::create_dir_logged;
use crate::log::{InstallLog, Step};
use crate::shortcut;
use crate::system::{Env, Os, System};
use anyhow::{Context, Result};
use phoecord_core::profile;
use phoecord_loader::taskbar;
use phoecord_transport::config::Config;
use std::path::{Path, PathBuf};

/// Why a profile could not be made or removed.
#[derive(Debug)]
pub enum ProfileError {
    /// Not a name a profile can have (`profile::valid_name`).
    BadName,
    /// There is one of that name already (in any spelling the filesystem
    /// would put in the same folder: `profile::canonical`).
    Exists,
    /// There is none of that name.
    Missing,
    /// Its folder is in use: its Discord runs.
    Running,
    Other(anyhow::Error),
}

impl std::fmt::Display for ProfileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProfileError::BadName => f.write_str("not a name a profile can have"),
            ProfileError::Exists => f.write_str("there is a profile of that name already"),
            ProfileError::Missing => f.write_str("there is no profile of that name"),
            ProfileError::Running => f.write_str("the profile's Discord runs"),
            ProfileError::Other(e) => write!(f, "{e:#}"),
        }
    }
}

impl std::error::Error for ProfileError {}

impl From<anyhow::Error> for ProfileError {
    fn from(e: anyhow::Error) -> Self {
        ProfileError::Other(e)
    }
}

/// The profiles under `main_data`, by name.
pub fn list(main_data: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(main_data.join(profile::DIR)) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| profile::valid_name(n) && exists(main_data, n))
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names
}

/// Whether profile `name` has been made.
pub fn exists(main_data: &Path, name: &str) -> bool {
    profile::valid_name(name) && profile::dir(main_data, name).join("config.toml").is_file()
}

/// Makes profile `name`: its folder, a copy of the main settings, and a copy of the themes.
pub fn create(main_config: &Path, main_data: &Path, name: &str) -> Result<(), ProfileError> {
    if !profile::valid_name(name) {
        return Err(ProfileError::BadName);
    }
    // One profile per identity, not per spelling: names the filesystem
    // would put in one folder (`Foo`/`foo`, `ſecret`/`Secret`, Hangul
    // jamo against their syllable) are the same profile, so the check
    // goes through `canonical`, as `tag` does, not `to_lowercase`.
    let identity = profile::canonical(name);
    if list(main_data)
        .iter()
        .any(|n| profile::canonical(n) == identity)
    {
        return Err(ProfileError::Exists);
    }
    let config = if main_config.is_file() {
        Config::load(main_config)?
    } else {
        Config::default()
    };
    let dir = profile::dir(main_data, name);
    if std::fs::symlink_metadata(&dir).is_ok() {
        // A folder with no config is a create that died half way (or the user's own, or a
        // link planted there): never merge a new profile into it and call the result whole.
        return Err(ProfileError::Exists);
    }
    // Built beside its place and renamed in: a failure half way (a theme that cannot
    // be copied, a full disk) leaves no half profile that `list` hides but a retry
    // then merges into. The staging folder is made exclusively under a random name, so a
    // folder or link planted at a guessable name is never built in or deleted here.
    let parent = main_data.join(profile::DIR);
    if shortcut::is_symlink(&parent) {
        return Err(ProfileError::Other(anyhow::anyhow!(
            "{} is a link; not making a profile through it",
            parent.display()
        )));
    }
    std::fs::create_dir_all(&parent).with_context(|| format!("creating {}", parent.display()))?;
    let mut staging = None;
    for _ in 0..64 {
        let candidate = parent.join(format!(
            ".creating-{}-{}",
            profile::tag(name),
            shortcut::random_suffix()
        ));
        match std::fs::create_dir(&candidate) {
            Ok(()) => {
                staging = Some(candidate);
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(ProfileError::Other(e.into()));
            }
        }
    }
    let Some(staging) = staging else {
        return Err(ProfileError::Other(anyhow::anyhow!(
            "no free staging folder in {}",
            parent.display()
        )));
    };
    let made = (|| -> Result<(), ProfileError> {
        copy_dir(&main_data.join("themes"), &staging.join("themes"))?;
        config.save(&staging.join("config.toml"))?;
        std::fs::rename(&staging, &dir)
            .with_context(|| format!("putting the profile at {}", dir.display()))?;
        Ok(())
    })();
    if made.is_err() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    made
}

/// A profile starts the same Discord the same way as the main one: its `[phoenix]` is the main
/// config's, its language and themes its own. `true` when `own` changed.
pub fn sync(main: &Config, own: &mut Config) -> bool {
    let before = toml::to_string(own).ok();
    own.phoenix = main.phoenix.clone();
    toml::to_string(own).ok() != before
}

/// The most a profile's copy of the themes may hold: a theme folder is settings and
/// pictures, and an unbounded copy would let a planted huge tree fill the disk (or walk
/// for ever) on every profile made.
const COPY_MAX_FILES: u64 = 10_000;
const COPY_MAX_BYTES: u64 = 256 * 1024 * 1024;
const COPY_MAX_DEPTH: u32 = 32;

fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    let mut budget = (COPY_MAX_FILES, COPY_MAX_BYTES);
    copy_dir_inner(from, to, 0, &mut budget)
}

fn copy_dir_inner(from: &Path, to: &Path, depth: u32, budget: &mut (u64, u64)) -> Result<()> {
    // The folder itself is not followed through a link either.
    match std::fs::symlink_metadata(from) {
        Ok(m) if m.is_dir() => {}
        _ => return Ok(()),
    }
    if depth > COPY_MAX_DEPTH {
        anyhow::bail!("{} is nested too deep to copy", from.display());
    }
    std::fs::create_dir(to).with_context(|| format!("creating {}", to.display()))?;
    for entry in std::fs::read_dir(from).with_context(|| format!("reading {}", from.display()))? {
        let entry = entry.with_context(|| format!("reading {}", from.display()))?;
        let target = to.join(entry.file_name());
        let kind = entry
            .file_type()
            .with_context(|| format!("reading {}", entry.path().display()))?;
        // Folders count against the budget too: a tree of empty folders
        // alone must not be walked without bound.
        if budget.0 == 0 {
            anyhow::bail!("the themes hold more than {COPY_MAX_FILES} files");
        }
        budget.0 -= 1;
        if kind.is_dir() {
            copy_dir_inner(&entry.path(), &target, depth + 1, budget)?;
        } else if kind.is_file() {
            copy_file_capped(&entry.path(), &target, &mut budget.1)?;
        }
        // A link is not followed: a theme folder linking outside itself (or in a
        // circle) must not pull the rest of the disk into the new profile, and a
        // broken link must not fail the whole create.
    }
    Ok(())
}

/// Copies one regular file, made exclusively at `to` (a link planted there is never
/// written through), counting its bytes against `budget`.
fn copy_file_capped(from: &Path, to: &Path, budget: &mut u64) -> Result<()> {
    use std::io::{Read as _, Write as _};
    let meta =
        std::fs::symlink_metadata(from).with_context(|| format!("reading {}", from.display()))?;
    if !meta.is_file() || meta.len() > *budget {
        anyhow::bail!("{} is too large to copy into a profile", from.display());
    }
    let mut src =
        std::fs::File::open(from).with_context(|| format!("reading {}", from.display()))?;
    let mut dst = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(to)
        .with_context(|| format!("creating {}", to.display()))?;
    let copied = std::io::copy(&mut (&mut src).take(*budget + 1), &mut dst)
        .with_context(|| format!("copying {}", from.display()))?;
    if copied > *budget {
        anyhow::bail!("{} grew past the copy limit while copying", from.display());
    }
    *budget -= copied;
    // The file's own mode, masked: a private theme file must not come out
    // world-readable, and an executable helper keeps its bit.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = meta.permissions().mode() & 0o777;
        let _ = dst.set_permissions(std::fs::Permissions::from_mode(mode));
    }
    dst.flush()
        .with_context(|| format!("writing {}", to.display()))
}

/// The mark written into a profile folder just before it is renamed aside
/// for removal, so finishing an interrupted removal only ever deletes a
/// folder PhoeCord itself put there.
const REMOVING_MARK: &str = ".phoecord-removing";

fn removing_marked(gone: &Path) -> bool {
    std::fs::symlink_metadata(gone.join(REMOVING_MARK))
        .is_ok_and(|m| m.is_file() && !m.file_type().is_symlink())
}

/// Removes profile `name` and everything in it, its sign-in data included. A profile whose
/// Discord runs is left whole (Windows does not move a folder with open files).
pub fn remove(main_data: &Path, name: &str) -> Result<(), ProfileError> {
    if !profile::valid_name(name) {
        return Err(ProfileError::BadName);
    }
    // A name no profile can have, so a half removed one is never listed. The name stays
    // the same across runs so a removal that died half way can be finished by the next
    // one; what is at it is checked before anything is deleted through it.
    let gone = main_data
        .join(profile::DIR)
        .join(format!(".removing-{}", profile::tag(name)));
    if !exists(main_data, name) {
        // A removal that got the rename done and then failed deleting: the profile is
        // already unlisted, but its data is still here. Finishing that removal is
        // this call's job, not "missing" for ever. Only a folder carrying the
        // removing mark is finished: the `.removing-` name is predictable, and
        // a folder somebody else put there is not PhoeCord's to delete whole.
        if removing_marked(&gone) {
            remove_tree(&gone)?;
            return Ok(());
        }
        return Err(ProfileError::Missing);
    }
    let dir = profile::dir(main_data, name);
    if shortcut::is_symlink(&dir) {
        // The profile folder itself is a link: only the link is PhoeCord's to take away,
        // never what it points at.
        std::fs::remove_file(&dir)
            .with_context(|| format!("removing the link at {}", dir.display()))?;
        return Ok(());
    }
    if std::fs::symlink_metadata(&gone).is_ok() {
        if !removing_marked(&gone) {
            return Err(ProfileError::Other(anyhow::anyhow!(
                "{} is in the way of removing the profile and is not PhoeCord's; \
                 move it aside and try again",
                gone.display()
            )));
        }
        remove_tree(&gone)?;
    }
    // The mark goes in before the rename, so a removal cut off after it can
    // be told from a folder that merely wears the predictable name.
    let _ = shortcut::write_file_replace(&dir.join(REMOVING_MARK), b"");
    std::fs::rename(&dir, &gone).map_err(|_| ProfileError::Running)?;
    remove_tree(&gone)?;
    Ok(())
}

/// Deletes `path` without following a link at it or inside it: a link is unlinked, a real
/// folder is emptied entry by entry with a bound on how much is walked.
fn remove_tree(path: &Path) -> Result<(), ProfileError> {
    fn inner(path: &Path, depth: u32, budget: &mut u64) -> Result<()> {
        if depth > 256 {
            anyhow::bail!("{} is nested too deep to remove", path.display());
        }
        let meta = std::fs::symlink_metadata(path)
            .with_context(|| format!("removing {}", path.display()))?;
        if !meta.is_dir() {
            return std::fs::remove_file(path)
                .with_context(|| format!("removing {}", path.display()));
        }
        for entry in
            std::fs::read_dir(path).with_context(|| format!("reading {}", path.display()))?
        {
            if *budget == 0 {
                anyhow::bail!("{} holds too much to remove at once", path.display());
            }
            *budget -= 1;
            inner(&entry?.path(), depth + 1, budget)?;
        }
        std::fs::remove_dir(path).with_context(|| format!("removing {}", path.display()))
    }
    // A profile's data is Discord's, which is many files but not unboundedly many.
    inner(path, 0, &mut 1_000_000).map_err(ProfileError::Other)
}

/// `Discord (PhoeCord, <name>)`: the shortcut's name, and the name of the taskbar button.
pub fn shortcut_name(name: &str) -> String {
    taskbar::display_name(Some(name))
}

/// Where the profile's shortcut goes; `None` on an OS without shortcuts, and for a name
/// no profile can have (it would otherwise walk out of the shortcuts folder).
pub fn shortcut_path(env: &Env, name: &str) -> Option<PathBuf> {
    if !profile::valid_name(name) {
        return None;
    }
    let title = shortcut_name(name);
    if !shortcut::valid_shortcut_name(&title) {
        return None;
    }
    match env.os {
        Os::Windows => Some(env.start_menu.join(format!("{title}.lnk"))),
        Os::Linux => Some(env.applications_dir.join(format!("{title}.desktop"))),
        Os::MacOs => Some(shortcut::macos_bundle(env, &title)),
    }
}

/// Makes the profile's shortcut, `phoecord launch --profile <name>`, and logs it, so uninstall
/// removes it. `None` where none is made (portable mode).
pub fn install_shortcut(
    env: &Env,
    sys: &dyn System,
    log: &InstallLog,
    name: &str,
) -> Result<Option<PathBuf>> {
    if env.skip_host_write("shortcuts (Start menu, desktop, .desktop entries)") {
        return Ok(None);
    }
    let Some(file) = shortcut_path(env, name) else {
        return Ok(None);
    };
    let title = shortcut_name(name);
    let args = vec!["launch".to_string(), "--profile".into(), name.to_string()];
    if let Some(dir) = file.parent() {
        create_dir_logged(log, dir)?;
    }
    match env.os {
        Os::Windows => {
            if shortcut::is_symlink(&file) {
                std::fs::remove_file(&file)
                    .with_context(|| format!("removing the link at {}", file.display()))?;
            }
            sys.shortcut_create(
                &file,
                &env.phoecord_exe,
                &format!("launch --profile \"{name}\""),
                &format!("Start {title} through PhoeCord"),
            )?;
            let id = taskbar::app_id(Some(name));
            if let Err(e) = sys.shortcut_brand(&file, Some(&env.phoecord_exe), &id) {
                tracing::warn!("{}: taskbar icon not set: {e:#}", file.display());
            }
        }
        Os::Linux => shortcut::write_file_replace(
            &file,
            shortcut::desktop_entry(&title, &env.phoecord_exe, &args, Some("discord")).as_bytes(),
        )?,
        Os::MacOs => shortcut::write_macos_bundle(&file, &env.phoecord_exe, &title, &args)?,
    }
    // As in `shortcut::install_target_shortcut`: overwritten by this run, so logged
    // by this run, whether or not a file was there before.
    log.record(Step::File { path: file.clone() })?;
    Ok(Some(file))
}

/// Removes the profile's shortcut, if there is one.
pub fn remove_shortcut(env: &Env, name: &str) -> Result<()> {
    if env.skip_host_write("shortcuts (Start menu, desktop, .desktop entries)") {
        return Ok(());
    }
    let Some(file) = shortcut_path(env, name) else {
        return Ok(());
    };
    // A link at the shortcut's place is unlinked, never emptied through.
    // Only the macOS bundle is a folder PhoeCord made; a folder wearing a
    // `.lnk`/`.desktop` name is not removed whole.
    let done = if env.os == Os::MacOs && !shortcut::is_symlink(&file) && file.is_dir() {
        remove_tree(&file).map_err(|e| std::io::Error::other(e.to_string()))
    } else {
        std::fs::remove_file(&file)
    };
    match done {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(e).with_context(|| format!("removing {}", file.display()))
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn main_folder() -> (tempfile::TempDir, PathBuf) {
        let t = tempfile::tempdir().unwrap();
        let config = t.path().join("config.toml");
        Config::default().save(&config).unwrap();
        (t, config)
    }

    #[test]
    fn profiles_get_the_settings_and_the_themes() {
        let (t, config) = main_folder();
        std::fs::create_dir_all(t.path().join("themes/a")).unwrap();
        std::fs::write(t.path().join("themes/a/theme.json"), "{}").unwrap();
        create(&config, t.path(), "work").unwrap();
        create(&config, t.path(), "alt").unwrap();
        assert_eq!(list(t.path()), ["alt", "work"]);
        assert!(profile::dir(t.path(), "work").join("config.toml").is_file());
        assert!(
            profile::dir(t.path(), "alt")
                .join("themes/a/theme.json")
                .is_file()
        );
    }

    #[test]
    fn a_name_is_taken_once_and_a_bad_one_never() {
        let (t, config) = main_folder();
        create(&config, t.path(), "Alt").unwrap();
        assert!(matches!(
            create(&config, t.path(), "alt"),
            Err(ProfileError::Exists)
        ));
        // Spellings `to_lowercase` tells apart but the filesystem does not
        // are one profile too (`profile::canonical`).
        create(&config, t.path(), "ſecret").unwrap();
        assert!(matches!(
            create(&config, t.path(), "Secret"),
            Err(ProfileError::Exists)
        ));
        create(&config, t.path(), "가").unwrap();
        assert!(matches!(
            create(&config, t.path(), "\u{1100}\u{1161}"),
            Err(ProfileError::Exists)
        ));
        assert!(matches!(
            create(&config, t.path(), "../x"),
            Err(ProfileError::BadName)
        ));
    }

    #[test]
    fn a_removed_profile_is_gone_with_its_data() {
        let (t, config) = main_folder();
        create(&config, t.path(), "alt").unwrap();
        let data = profile::phoenix_data(t.path(), "alt").join("local");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(data.join("accounts.json"), "{}").unwrap();
        remove(t.path(), "alt").unwrap();
        assert!(list(t.path()).is_empty());
        assert!(!profile::dir(t.path(), "alt").exists());
        assert!(matches!(
            remove(t.path(), "alt"),
            Err(ProfileError::Missing)
        ));
    }

    #[cfg(windows)]
    #[test]
    fn a_profile_with_an_open_file_is_left_whole() {
        let (t, config) = main_folder();
        create(&config, t.path(), "alt").unwrap();
        let file = profile::dir(t.path(), "alt").join("app.lock");
        std::fs::write(&file, "").unwrap();
        let held = std::fs::File::open(&file).unwrap();
        assert!(matches!(
            remove(t.path(), "alt"),
            Err(ProfileError::Running)
        ));
        assert!(exists(t.path(), "alt"));
        drop(held);
        remove(t.path(), "alt").unwrap();
    }

    #[test]
    fn sync_takes_the_phoenix_settings_and_keeps_the_language() {
        let mut main = Config::default();
        main.phoenix.no_tray = true;
        let mut own = Config::default();
        own.language = Some("ja".into());
        assert!(sync(&main, &mut own));
        assert!(own.phoenix.no_tray);
        assert_eq!(own.language.as_deref(), Some("ja"));
        assert!(!sync(&main, &mut own));
    }

    #[test]
    fn an_unmarked_removing_folder_is_not_deleted() {
        let t = tempfile::tempdir().unwrap();
        let gone = t
            .path()
            .join(profile::DIR)
            .join(format!(".removing-{}", profile::tag("work")));
        std::fs::create_dir_all(&gone).unwrap();
        std::fs::write(gone.join("keep.txt"), "keep").unwrap();
        assert!(matches!(
            remove(t.path(), "work"),
            Err(ProfileError::Missing)
        ));
        assert!(gone.join("keep.txt").exists());
    }

    #[test]
    fn a_folder_wearing_a_shortcut_name_is_not_removed_whole() {
        let t = tempfile::tempdir().unwrap();
        let e = crate::system::fake::env(Os::Linux, t.path());
        let file = shortcut_path(&e, "work").unwrap();
        std::fs::create_dir_all(&file).unwrap();
        std::fs::write(file.join("keep.txt"), "keep").unwrap();
        assert!(remove_shortcut(&e, "work").is_err());
        assert!(file.join("keep.txt").exists());
    }
}
