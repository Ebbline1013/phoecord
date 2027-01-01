//! Replacing a file whole: a full disk or a power cut leaves the old file, never half of the
//! new one.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Writes `bytes` to a temporary file beside `path`, then renames it over `path`. The replaced
/// file keeps the old file's permissions; a file that did not exist yet is the owner's only
/// (`0600` on Unix), and so is the temporary file while it holds the new contents. On an error
/// `path` is as it was and the temporary file is gone. A link stays a link: what it points to
/// is replaced, and a link whose target does not exist yet gets the target created.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let target = resolve_link(path)?;
    let (tmp, mut file) = create_temporary(&target)?;
    // Contents first, under the temporary file's own `0600`, and the old file's
    // permissions only just before the rename: inheriting a wide mode first
    // would leave the new bytes in a world-writable file another user could
    // change on their way in.
    let written = file
        .write_all(bytes)
        .and_then(|()| file.sync_all())
        .and_then(|()| inherit_permissions(&target, &file))
        .and_then(|()| {
            drop(file);
            std::fs::rename(&tmp, &target)
        })
        .and_then(|()| sync_parent(&target));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

/// What `path` names, following a final link by hand so a dangling one still names its target
/// (which the rename then creates) instead of failing to canonicalize.
fn resolve_link(path: &Path) -> io::Result<PathBuf> {
    let mut current = path.to_path_buf();
    // A chain of links is followed a bounded number of times, as the OS would.
    for _ in 0..40 {
        let Ok(meta) = std::fs::symlink_metadata(&current) else {
            return Ok(current);
        };
        if !meta.file_type().is_symlink() {
            return Ok(current);
        }
        let pointed = std::fs::read_link(&current)?;
        current = if pointed.is_absolute() {
            pointed
        } else {
            match current.parent() {
                Some(dir) => dir.join(pointed),
                None => pointed,
            }
        };
    }
    Err(io::Error::other("too many levels of symbolic links"))
}

/// A temporary file beside `target`, created exclusively under a name no other write is
/// using: two processes may replace the same file at once, and a name left behind by a
/// crashed write is never taken over.
fn create_temporary(target: &Path) -> io::Result<(PathBuf, File)> {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let Some(name) = target.file_name() else {
        return Err(io::Error::from(io::ErrorKind::InvalidInput));
    };
    for _ in 0..64 {
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        let noise = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0)
            ^ n.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        // A name near the filesystem's limit leaves no room for the suffix;
        // the temporary name need not carry the target's.
        let mut tmp_name = std::ffi::OsString::from(".");
        if name.len() <= 160 {
            tmp_name.push(name);
        } else {
            tmp_name.push("phoecord");
        }
        tmp_name.push(format!(".{}-{n}-{noise:016x}.tmp", std::process::id()));
        let tmp = target.with_file_name(tmp_name);
        #[allow(unused_mut)] // mutated only on Unix, for the mode
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&tmp) {
            Ok(file) => return Ok((tmp, file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::from(io::ErrorKind::AlreadyExists))
}

/// The permissions of the file being replaced, on its replacement: a config the user made
/// read-only or private stays that way. A new file is the owner's only (`0600` on Unix):
/// configs and logs are not other users' business, whatever the umask says.
fn inherit_permissions(target: &Path, file: &File) -> io::Result<()> {
    match std::fs::metadata(target) {
        Ok(meta) => file.set_permissions(meta.permissions()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                file.set_permissions(std::fs::Permissions::from_mode(0o600))
            }
            #[cfg(not(unix))]
            {
                let _ = file;
                Ok(())
            }
        }
        Err(e) => Err(e),
    }
}

/// `create_dir_all`, except a folder made here is the owner's only (`0700` on Unix, the
/// folders made on the way to it included). A folder that is already there keeps the
/// permissions it has: it may be the user's own shared folder, and tightening it under them
/// is not this function's call. A dangling link in the way is an error, not followed.
pub fn create_dir_all_private(dir: &Path) -> io::Result<()> {
    // The missing folders, deepest first; an existing folder (a link to one counts) ends
    // the walk, and anything else in the way is an error as with `create_dir_all`.
    let mut missing: Vec<&Path> = Vec::new();
    let mut at = Some(dir);
    while let Some(path) = at.filter(|p| !p.as_os_str().is_empty()) {
        match std::fs::metadata(path) {
            Ok(meta) if meta.is_dir() => break,
            Ok(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::NotADirectory,
                    format!("{} is not a folder", path.display()),
                ));
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                // A dangling link also answers NotFound; it names a place that is not
                // there, and making folders through it would write wherever it points.
                if std::fs::symlink_metadata(path).is_ok() {
                    return Err(io::Error::new(
                        io::ErrorKind::AlreadyExists,
                        format!("{} is a link whose target does not exist", path.display()),
                    ));
                }
                missing.push(path);
                at = path.parent();
            }
            Err(e) => return Err(e),
        }
    }
    for path in missing.into_iter().rev() {
        #[allow(unused_mut)] // mutated only on Unix, for the mode
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        match builder.create(path) {
            Ok(()) => {
                // The mode above is masked by the umask; say it again so a folder made
                // here is exactly the owner's, never wider and never locked to nobody.
                // Through a descriptor opened without following a link, so a folder
                // swapped for a link in between is not chmodded through.
                #[cfg(unix)]
                {
                    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
                    let dir = OpenOptions::new()
                        .read(true)
                        .custom_flags(libc_o_nofollow())
                        .open(path)?;
                    dir.set_permissions(std::fs::Permissions::from_mode(0o700))?;
                }
            }
            // Another process made it first; its permissions stand, as for a folder that
            // was already there. A link planted in the race is not that folder.
            Err(e)
                if e.kind() == io::ErrorKind::AlreadyExists
                    && std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir()) => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// `O_NOFOLLOW` without a libc dependency: its value on Linux and the BSDs/macOS.
#[cfg(unix)]
fn libc_o_nofollow() -> i32 {
    #[cfg(target_os = "linux")]
    {
        0o400000
    }
    #[cfg(not(target_os = "linux"))]
    {
        0x0100
    }
}

/// The rename itself on disk, not only in the page cache: without this a power cut can bring
/// the old name back even though the new file was synced. Windows has no directory sync of
/// this kind; there the rename is left to the file system.
fn sync_parent(target: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        let dir = target.parent().filter(|d| !d.as_os_str().is_empty());
        let dir = dir.unwrap_or_else(|| Path::new("."));
        // Best effort: the rename has already happened, so failing the write
        // here would report a replaced file as not replaced (a folder without
        // read permission renames fine but cannot be opened to sync).
        if let Ok(dir) = File::open(dir) {
            let _ = dir.sync_all();
        }
        Ok(())
    }
    #[cfg(not(unix))]
    {
        let _ = target;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let name = format!("phoecord-atomic-{name}-{}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn replaces_the_file_and_leaves_nothing_beside_it() {
        let dir = temp("replace");
        let file = dir.join("a.toml");
        write(&file, b"one").unwrap();
        write(&file, b"two").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"two");
        // A target that cannot be replaced (a folder) keeps its contents, and no temporary file.
        std::fs::create_dir(dir.join("d")).unwrap();
        std::fs::write(dir.join("d/x"), b"x").unwrap();
        assert!(write(&dir.join("d"), b"no").is_err());
        assert!(dir.join("d/x").is_file());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn the_old_files_mode_is_kept() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp("mode");
        let file = dir.join("k");
        write(&file, b"key").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        write(&file, b"new key").unwrap();
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_new_file_is_the_owners_only_and_an_old_one_keeps_its_mode() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp("private");
        let file = dir.join("config.toml");
        write(&file, b"one").unwrap();
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(
            mode & 0o777,
            0o600,
            "a new file is not other users' to read"
        );
        // A mode the user chose for the existing file is theirs to keep.
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        write(&file, b"two").unwrap();
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o644);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn folders_made_private_are_the_owners_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp("dirs");
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        create_dir_all_private(&dir.join("a/b/c")).unwrap();
        for made in [dir.join("a"), dir.join("a/b"), dir.join("a/b/c")] {
            assert_eq!(mode(&made), 0o700, "{}", made.display());
        }
        // A folder that was already there keeps its mode, and making it again is fine.
        std::fs::set_permissions(dir.join("a"), std::fs::Permissions::from_mode(0o755)).unwrap();
        create_dir_all_private(&dir.join("a/b")).unwrap();
        assert_eq!(mode(&dir.join("a")), 0o755);
        // A file in the way, and a dangling link, are errors rather than followed.
        std::fs::write(dir.join("f"), b"x").unwrap();
        assert!(create_dir_all_private(&dir.join("f/g")).is_err());
        std::os::unix::fs::symlink("nowhere", dir.join("link")).unwrap();
        assert!(create_dir_all_private(&dir.join("link/g")).is_err());
        assert!(!dir.join("nowhere").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_dangling_link_gets_its_target_created() {
        let dir = temp("link");
        let link = dir.join("config.toml");
        std::os::unix::fs::symlink("elsewhere/config.toml", &link).unwrap();
        std::fs::create_dir(dir.join("elsewhere")).unwrap();
        write(&link, b"body").unwrap();
        assert!(link.is_symlink());
        assert_eq!(std::fs::read(&link).unwrap(), b"body");
        assert_eq!(
            std::fs::read(dir.join("elsewhere/config.toml")).unwrap(),
            b"body"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_very_long_file_name_still_replaces() {
        let dir = temp("long-name");
        let file = dir.join("x".repeat(240));
        write(&file, b"one").unwrap();
        write(&file, b"two").unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"two");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
