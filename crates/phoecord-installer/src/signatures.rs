//! Signature hot-fix (task 2.2.10): put new `signatures/*.toml` files where the loader reads
//! them. The loader loads the folder at every client start, so a new table works after a restart,
//! without a new DLL.
//!
//! Every source file is checked before anything is written, each file is replaced in one rename,
//! and the files and folders this creates are logged, so `uninstall` removes them. A file that was
//! already there without a log line is someone else's: it is replaced (that is what was asked for)
//! but stays after `uninstall`.

use crate::log::create_dir_logged;
use crate::log::{InstallLog, Step};
use crate::shortcut;
use anyhow::{Context, Result, bail};
use phoecord_loader::signatures::SignatureSet;
use std::path::{Path, PathBuf};

/// One file [`install`] wrote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    pub path: PathBuf,
    /// Whether a file of this name was there before.
    pub replaced: bool,
    /// The build keys the file has tables for.
    pub builds: Vec<String>,
    /// `(build, file name)`: builds that a file read later also defines, so the loader takes
    /// that file's table instead of this one's.
    pub overridden: Vec<(String, String)>,
}

/// The most one signature file, and one hot-fix, may hold. A table is text patterns; a
/// file past this is not one, and reading it whole would only be a way to exhaust memory.
const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 32 * 1024 * 1024;
const MAX_FILES: usize = 256;

/// The text of one signature file: a regular file, not a link, within the size cap.
fn read_signature(path: &Path) -> Result<String> {
    let bytes = shortcut::read_capped(path, MAX_FILE_BYTES).with_context(|| {
        format!(
            "reading {}: not a regular file, a link, or over {} bytes",
            path.display(),
            MAX_FILE_BYTES
        )
    })?;
    String::from_utf8(bytes).with_context(|| format!("{} is not UTF-8 text", path.display()))
}

/// The `*.toml` files of `source`: the file itself, or those in the folder, by name.
/// Links are not followed, in the folder or as the file itself.
fn sources(source: &Path) -> Result<Vec<PathBuf>> {
    let is_toml = |p: &Path| p.extension().is_some_and(|x| x == "toml");
    let meta = std::fs::symlink_metadata(source)
        .with_context(|| format!("reading {}", source.display()))?;
    if meta.is_dir() {
        let mut files = Vec::new();
        for entry in
            std::fs::read_dir(source).with_context(|| format!("reading {}", source.display()))?
        {
            let entry = entry?;
            let path = entry.path();
            let regular = entry.file_type().is_ok_and(|t| t.is_file());
            if regular && is_toml(&path) {
                files.push(path);
            }
            if files.len() > MAX_FILES {
                bail!(
                    "more than {MAX_FILES} signature files in {}",
                    source.display()
                );
            }
        }
        files.sort();
        if files.is_empty() {
            bail!("no *.toml file in {}", source.display());
        }
        return Ok(files);
    }
    if !meta.is_file() {
        bail!(
            "{} is not a regular file (a link is not followed)",
            source.display()
        );
    }
    if !is_toml(source) {
        bail!(
            "{} is not a *.toml file: the loader would not read it",
            source.display()
        );
    }
    Ok(vec![source.to_path_buf()])
}

/// The build keys of a signature file's text; an error when it does not load, holds nothing, or
/// has an empty build table (the loader would let it replace a real table of an earlier file).
fn builds_of(path: &Path, text: &str) -> Result<Vec<String>> {
    let set = SignatureSet::parse(text).with_context(|| path.display().to_string())?;
    let mut builds = Vec::new();
    for (key, count) in set.builds() {
        if count == 0 {
            bail!("{}: build {key:?} has no signature", path.display());
        }
        builds.push(key.to_string());
    }
    if builds.is_empty() {
        bail!("{} holds no signature", path.display());
    }
    Ok(builds)
}

/// Copy the signature files of `source` into `target` (the loader's folder). Nothing is written
/// unless every file loads, and nothing is replaced unless every file was written: all files go to
/// temporary names first, then each is renamed into place.
pub fn install(log: &InstallLog, source: &Path, target: &Path) -> Result<Vec<Installed>> {
    // A hot-fix is unsigned input the loader trusts at the next start, as good as code
    // inside Discord: say so where the install is asked for, every time. (Requiring a
    // signature would break every hot-fix already in use, so that is a separate call.)
    tracing::warn!(
        "installing unsigned signature files from {}: only do this with files from a          source you trust, they steer the loader inside Discord",
        source.display()
    );
    if shortcut::is_symlink(target) {
        bail!(
            "{} is a link; not installing signatures through it",
            target.display()
        );
    }
    let mut checked = Vec::new();
    let mut total = 0u64;
    for path in sources(source)? {
        let text = read_signature(&path)?;
        total += text.len() as u64;
        if total > MAX_TOTAL_BYTES {
            bail!("the signature files hold more than {MAX_TOTAL_BYTES} bytes");
        }
        let builds = builds_of(&path, &text)?;
        let name = path
            .file_name()
            .with_context(|| format!("{} has no file name", path.display()))?
            .to_owned();
        checked.push((name, text, builds));
    }
    // A folder wearing a signature file's name would fail its rename half
    // way through, after earlier files were already replaced: refuse the
    // whole install before anything is staged.
    for (name, ..) in &checked {
        let path = target.join(name);
        if std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_dir()) {
            bail!("{} is a folder, not a signature file", path.display());
        }
    }
    if let Some(data) = log.path().parent() {
        create_dir_logged(log, data)?;
    }
    create_dir_logged(log, target)?;
    // Stage every file under a name that is not `*.toml`, so a client starting now never reads
    // half a file, and a failed write leaves the folder as it was.
    let mut staged: Vec<(PathBuf, PathBuf, Vec<String>)> = Vec::new();
    for (name, text, builds) in checked {
        let path = target.join(&name);
        // Ours alone: a random name made with `create_new`, so two installs at once never
        // stage into the same file and a link planted at a guessable name is never
        // written through.
        let staged_one = (|| -> Result<PathBuf> {
            use std::io::Write as _;
            for _ in 0..64 {
                let mut tmp_name = name.clone();
                tmp_name.push(format!(".phoecord-new-{}", shortcut::random_suffix()));
                let tmp = target.join(tmp_name);
                let made = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&tmp);
                let mut file = match made {
                    Ok(f) => f,
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(e) => return Err(e.into()),
                };
                file.write_all(text.as_bytes())?;
                file.sync_all()?;
                return Ok(tmp);
            }
            bail!("no free staging name in {}", target.display())
        })();
        let tmp = match staged_one {
            Ok(tmp) => tmp,
            Err(e) => {
                for (t, ..) in &staged {
                    let _ = std::fs::remove_file(t);
                }
                return Err(e).with_context(|| format!("writing {}", path.display()));
            }
        };
        staged.push((tmp, path, builds));
    }
    let mut done: Vec<Installed> = Vec::new();
    let mut staged = staged.into_iter();
    while let Some((tmp, path, builds)) = staged.next() {
        // A link at the target is replaced itself by the rename, never written through.
        let replaced = std::fs::symlink_metadata(&path).is_ok();
        if let Err(e) = std::fs::rename(&tmp, &path) {
            let _ = std::fs::remove_file(&tmp);
            for (t, ..) in staged {
                let _ = std::fs::remove_file(t);
            }
            let already: Vec<String> = done.iter().map(|f| f.path.display().to_string()).collect();
            let already = if already.is_empty() {
                "nothing was replaced".to_string()
            } else {
                format!("already in place: {}", already.join(", "))
            };
            return Err(e).with_context(|| format!("writing {} ({already})", path.display()));
        }
        if !replaced && let Err(e) = log.record(Step::File { path: path.clone() }) {
            // The files still staged must not stay behind as litter either way.
            for (t, ..) in staged {
                let _ = std::fs::remove_file(t);
            }
            return Err(e).with_context(|| {
                format!("{} is in place but could not be logged", path.display())
            });
        }
        done.push(Installed {
            path,
            replaced,
            builds,
            overridden: Vec::new(),
        });
    }
    // The files are in place; not being able to list the folder for the override
    // report must not turn a done install into a failed one.
    let present = list(target).unwrap_or_default();
    for file in &mut done {
        for build in &file.builds {
            // The loader reads files in path order and the last table of a key wins.
            let winner = present
                .iter()
                .rfind(|f| f.builds.as_ref().is_ok_and(|b| b.contains(build)));
            if let Some(winner) = winner.filter(|w| w.path > file.path) {
                file.overridden.push((build.clone(), winner.name()));
            }
        }
    }
    Ok(done)
}

/// One file of the loader's folder.
#[derive(Clone, Debug)]
pub struct Present {
    pub path: PathBuf,
    /// The build keys, or why the loader skips the file.
    pub builds: Result<Vec<String>, String>,
}

impl Present {
    pub fn name(&self) -> String {
        self.path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    }
}

/// The `*.toml` files in `dir`, in the order the loader reads them. A missing folder is empty.
pub fn list(dir: &Path) -> Result<Vec<Present>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e).with_context(|| format!("reading {}", dir.display())),
    };
    // Sorted before the cap, so the files listed are the first ones in the
    // loader's order, not an arbitrary subset of the folder's entries.
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .take(MAX_FILES * 16)
        .collect();
    paths.sort();
    paths.truncate(MAX_FILES);
    Ok(paths
        .into_iter()
        .map(|path| {
            let builds = read_signature(&path)
                .map_err(|e| format!("{e:#}"))
                .and_then(|t| SignatureSet::parse(&t).map_err(|e| e.to_string()))
                .map(|set| set.builds().map(|(k, _)| k.to_string()).collect());
            Present { path, builds }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::Os;
    use crate::system::fake::{FakeSystem, env};
    use crate::uninstall::uninstall_all;

    // A real signature name: an unknown name is refused by the table loader.
    const OLD: &str = "[build.\"1.0.0.1\"]\nrust_alloc = { aob = \"55 8B EC\" }";
    const NEW: &str = "[build.\"1.0.0.1\"]\nrust_alloc = { aob = \"CC CC CC\" }";

    struct World {
        _t: tempfile::TempDir,
        log: InstallLog,
        source: PathBuf,
        target: PathBuf,
        env: crate::system::Env,
    }

    fn world() -> World {
        let t = tempfile::tempdir().unwrap();
        let env = env(Os::Windows, t.path());
        let source = t.path().join("download");
        std::fs::create_dir_all(&source).unwrap();
        let target = t.path().join("Local/PhoeCord/signatures");
        let log = InstallLog::in_dir(&env.data_dir);
        World {
            _t: t,
            log,
            source,
            target,
            env,
        }
    }

    impl World {
        fn put(&self, name: &str, text: &str) -> PathBuf {
            let path = self.source.join(name);
            std::fs::write(&path, text).unwrap();
            path
        }

        fn pattern(&self) -> String {
            std::fs::read_to_string(self.target.join("phoenix.toml")).unwrap()
        }
    }

    #[test]
    fn a_new_file_replaces_the_old_one_and_the_loader_sees_it() {
        let w = world();
        let file = w.put("phoenix.toml", OLD);
        let first = install(&w.log, &file, &w.target).unwrap();
        assert!(!first[0].replaced);
        assert_eq!(first[0].builds, ["1.0.0.1"]);
        w.put("phoenix.toml", NEW);
        let second = install(&w.log, &file, &w.target).unwrap();
        assert!(second[0].replaced && second[0].overridden.is_empty());
        assert_eq!(w.pattern(), NEW);
        let (set, errors) = SignatureSet::load_dir(&w.target).unwrap();
        assert!(errors.is_empty() && !set.is_empty());
        // No temporary file stays behind.
        assert_eq!(std::fs::read_dir(&w.target).unwrap().count(), 1);
    }

    #[test]
    fn one_bad_file_means_nothing_is_written() {
        let w = world();
        w.put("a.toml", OLD);
        for bad in [
            "garbage [",
            "[build.\"1\"]",
            "",
            "[build.\"1.0.0.2\"]
rust_alloc = { aob = \"55\" }
[build.\"1.0.0.1\"]",
        ] {
            w.put("b.toml", bad);
            assert!(install(&w.log, &w.source, &w.target).is_err(), "{bad:?}");
            assert!(!w.target.exists());
        }
        let text = w.put("notes.txt", OLD);
        assert!(install(&w.log, &text, &w.target).is_err());
        std::fs::remove_file(w.source.join("a.toml")).unwrap();
        std::fs::remove_file(w.source.join("b.toml")).unwrap();
        assert!(install(&w.log, &w.source, &w.target).is_err());
    }

    #[test]
    fn a_later_file_with_the_same_build_is_reported() {
        let w = world();
        std::fs::create_dir_all(&w.target).unwrap();
        std::fs::write(w.target.join("z-old.toml"), OLD).unwrap();
        std::fs::write(w.target.join("a-older.toml"), OLD).unwrap();
        let file = w.put("phoenix.toml", NEW);
        let done = install(&w.log, &file, &w.target).unwrap();
        assert_eq!(
            done[0].overridden,
            [("1.0.0.1".to_string(), "z-old.toml".to_string())]
        );
    }

    #[test]
    fn uninstall_removes_what_was_created_and_nothing_else() {
        let w = world();
        std::fs::create_dir_all(&w.target).unwrap();
        std::fs::write(w.target.join("mine.toml"), OLD).unwrap();
        w.put("mine.toml", NEW);
        w.put("phoenix.toml", NEW);
        install(&w.log, &w.source, &w.target).unwrap();
        uninstall_all(&w.env, &FakeSystem::default()).unwrap();
        assert!(!w.target.join("phoenix.toml").exists());
        assert!(w.target.join("mine.toml").exists());
    }

    #[test]
    fn list_names_broken_files_and_accepts_a_missing_folder() {
        let w = world();
        assert!(list(&w.target).unwrap().is_empty());
        std::fs::create_dir_all(&w.target).unwrap();
        std::fs::write(w.target.join("b.toml"), "garbage [").unwrap();
        std::fs::write(w.target.join("a.toml"), OLD).unwrap();
        std::fs::write(w.target.join("c.txt"), OLD).unwrap();
        let files = list(&w.target).unwrap();
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].builds, Ok(vec!["1.0.0.1".to_string()]));
        assert!(files[1].builds.is_err());
    }

    #[test]
    fn a_folder_at_a_signature_files_place_refuses_the_install() {
        let w = world();
        std::fs::create_dir_all(&w.source).unwrap();
        std::fs::write(w.source.join("discord.toml"), NEW).unwrap();
        std::fs::create_dir_all(w.target.join("discord.toml")).unwrap();
        std::fs::write(w.target.join("discord.toml").join("keep.txt"), "keep").unwrap();
        assert!(install(&w.log, &w.source, &w.target).is_err());
        assert!(w.target.join("discord.toml").join("keep.txt").exists());
    }
}
