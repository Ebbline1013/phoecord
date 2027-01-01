//! The native loader PhoeCord starts Discord Phoenix with.
//!
//! Phoenix is flat (no `app-x.y.z`): nothing is copied into its folder. `phoecord launch`
//! injects the loader at every start (Windows), preloads it (Linux) or inserts it into a
//! re-signed copy (macOS), so this module only says where the loader file is
//! ([`default_source`]) and whether there is one to inject ([`install_loader`], what
//! `phoecord setup --loader` reports).
//!
//! An older PhoeCord copied `version.dll` into Electron clients' `app-x.y.z` folders and logged
//! every copy as [`Step::LoaderCopy`] with its SHA-256. Nothing copies any more;
//! [`is_our_copy`] stays so `uninstall` removes those copies while they still hold our bytes,
//! and nothing else.

use crate::discover::Client;
use crate::log::{Entry, Step};
use crate::system::{Env, Os};
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

/// The name the Windows loader has beside `phoecord.exe` (the system DLL it stands in for).
pub const DLL_NAME: &str = "version.dll";

/// What `setup --loader` found for one client.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The loader is not injected on this OS; nothing was done or recorded.
    Unsupported(Os),
    /// Desktop Phoenix: nothing to copy, `phoecord launch` injects `source`.
    InjectedAtLaunch { source: PathBuf },
    /// Desktop Phoenix, and there is no loader to inject at either place [`default_source`]
    /// looks.
    NothingToInject { beside: PathBuf, installed: PathBuf },
}

/// The folder of the Windows install that holds the DLL (ruling 2.4.5 Q3): a `version.dll` next
/// to `phoecord.exe` would be loaded into PhoeCord's own programs by the DLL search order.
pub const DLL_DIR: &str = "loader";

/// The link in the data folder a Linux loader is preloaded through when its own path has a space
/// or a colon, which `LD_PRELOAD` cannot hold.
pub const PRELOAD_LINK: &str = "loader-link.so";

/// The Linux loader, a shared object `phoecord launch` preloads into Phoenix (`LD_PRELOAD`).
pub const SO_NAME: &str = "libphoecord_loader.so";

/// The macOS loader (P.89), a dynamic library `phoecord launch` inserts into a re-signed copy of
/// Phoenix (`DYLD_INSERT_LIBRARIES`).
pub const DYLIB_NAME: &str = "libphoecord_loader.dylib";

/// The places macOS looks for [`DYLIB_NAME`], first match wins: next to the running `phoecord`
/// binary (a build from source, `target/<profile>`), in its `loader` folder, and in
/// `PhoeCord.app/Contents/Frameworks` beside `Contents/MacOS/phoecord`.
fn mac_sources(dir: &Path) -> [PathBuf; 3] {
    [
        dir.join(DYLIB_NAME),
        dir.join(DLL_DIR).join(DYLIB_NAME),
        dir.join("../Frameworks").join(DYLIB_NAME),
    ]
}

/// Where the packages put [`SO_NAME`] relative to `/usr/bin` (the `.deb` and `.rpm`).
pub const PACKAGED_SO_DIR: &str = "../lib/phoecord-installer";

/// The places Linux looks for [`SO_NAME`], first match wins: next to the running `phoecord`
/// binary (the release tarball, a build from source), in its `loader` folder, and where the
/// `.deb` and `.rpm` install it, `<prefix>/lib/phoecord-installer/`.
fn linux_sources(dir: &Path) -> [PathBuf; 3] {
    [
        dir.join(SO_NAME),
        dir.join(DLL_DIR).join(SO_NAME),
        dir.join(PACKAGED_SO_DIR).join(SO_NAME),
    ]
}

/// Where the loader to inject is: `version.dll` next to the running `phoecord` binary (the
/// release `.zip`, a build from source), else in its `loader` folder (the installed copy). When
/// neither exists, the first, so the error names the place the archive uses. On Linux the shared
/// object ([`SO_NAME`]), searched in [`linux_sources`]; on macOS the dynamic library
/// ([`DYLIB_NAME`]) in [`mac_sources`].
pub fn default_source(env: &Env) -> PathBuf {
    let Some(dir) = env.phoecord_exe.parent() else {
        return PathBuf::from(match env.os {
            Os::Linux => SO_NAME,
            Os::MacOs => DYLIB_NAME,
            _ => DLL_NAME,
        });
    };
    if env.os == Os::Linux {
        return linux_sources(dir)
            .into_iter()
            .find(|p| p.is_file())
            .unwrap_or_else(|| dir.join(SO_NAME));
    }
    if env.os == Os::MacOs {
        return mac_sources(dir)
            .into_iter()
            .find(|p| p.is_file())
            .unwrap_or_else(|| dir.join(DYLIB_NAME));
    }
    let beside = dir.join(DLL_NAME);
    let installed = dir.join(DLL_DIR).join(DLL_NAME);
    if !beside.is_file() && installed.is_file() {
        installed
    } else {
        beside
    }
}

/// SHA-256 (lower-case hex) of the file at `path`; `None` when there is no file.
pub fn file_sha256(path: &Path) -> Result<Option<String>> {
    use sha2::Digest as _;
    use std::io::Read as _;
    // Streamed with a cap: the file is a loader DLL, and a planted huge
    // file (or an endless device) at its place must not be read whole into
    // memory by `uninstall`. Over the cap it is simply not ours.
    const CAP: u64 = 256 << 20;
    let mut file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
    };
    if file.metadata().is_ok_and(|m| !m.is_file() || m.len() > CAP) {
        return Ok(Some(String::new()));
    }
    let mut hash = sha2::Sha256::new();
    let mut buf = vec![0u8; 64 << 10];
    let mut read = 0u64;
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                read += n as u64;
                if read > CAP {
                    return Ok(Some(String::new()));
                }
                hash.update(&buf[..n]);
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
        }
    }
    Ok(Some(crate::system::hex_of(&hash.finalize())))
}

/// Whether `entries` record that PhoeCord wrote content with hash `sha256` to `path` (an older
/// PhoeCord's loader copy in an Electron client; `uninstall` removes only those).
pub fn is_our_copy(entries: &[Entry], path: &Path, sha256: &str) -> bool {
    entries.iter().any(
        |e| matches!(&e.step, Step::LoaderCopy { path: p, sha256: h } if p == path && h == sha256),
    )
}

/// `phoecord setup --loader`: Phoenix gets the loader injected at launch, so this only checks
/// that the loader to inject is there. Nothing is copied or recorded.
pub fn install_loader(env: &Env, _client: &Client, source: &Path) -> Outcome {
    if source.is_file() {
        return Outcome::InjectedAtLaunch {
            source: source.to_path_buf(),
        };
    }
    let dir = env.phoecord_exe.parent().unwrap_or(Path::new(""));
    match env.os {
        Os::Linux => {
            let [beside, _, installed] = linux_sources(dir);
            Outcome::NothingToInject { beside, installed }
        }
        Os::MacOs => {
            let [beside, installed, _] = mac_sources(dir);
            Outcome::NothingToInject { beside, installed }
        }
        Os::Windows => Outcome::NothingToInject {
            beside: dir.join(DLL_NAME),
            installed: dir.join(DLL_DIR).join(DLL_NAME),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Channel;
    use crate::discover::Source;
    use crate::system::fake::env;

    fn phoenix(root: &Path) -> Client {
        Client {
            channel: Channel::Phoenix,
            source: Source::Native,
            exe: root.join("Discord.exe"),
            root: root.to_path_buf(),
            version: None,
        }
    }

    #[test]
    fn the_installed_copy_finds_the_dll_in_its_loader_folder() {
        let t = tempfile::tempdir().unwrap();
        let e = env(Os::Windows, t.path());
        let beside = default_source(&e);
        assert_eq!(beside.file_name().unwrap(), DLL_NAME);
        let installed = beside.parent().unwrap().join(DLL_DIR).join(DLL_NAME);
        std::fs::create_dir_all(installed.parent().unwrap()).unwrap();
        std::fs::write(&installed, b"dll").unwrap();
        assert_eq!(default_source(&e), installed);
        // The archive layout (beside the binary) wins when both are there.
        std::fs::write(&beside, b"dll").unwrap();
        assert_eq!(default_source(&e), beside);
    }

    #[test]
    fn linux_finds_the_shared_object_where_the_packages_and_the_tarball_put_it() {
        let t = tempfile::tempdir().unwrap();
        let e = env(Os::Linux, t.path());
        let beside = default_source(&e);
        assert_eq!(beside.file_name().unwrap(), SO_NAME);
        let packaged = beside.parent().unwrap().join(PACKAGED_SO_DIR).join(SO_NAME);
        std::fs::create_dir_all(packaged.parent().unwrap()).unwrap();
        std::fs::write(&packaged, b"so").unwrap();
        assert_eq!(default_source(&e), packaged);
        // Creating the packaged folder does not create `beside`'s folder on every
        // host: on Windows `create_dir_all` resolves the `..` in the packaged
        // path without ever making the `bin` folder it passes through, so the
        // tarball's folder is made explicitly before writing there.
        std::fs::create_dir_all(beside.parent().unwrap()).unwrap();
        std::fs::write(&beside, b"so").unwrap();
        assert_eq!(default_source(&e), beside);
    }

    #[test]
    fn phoenix_gets_no_copy_and_the_loader_to_inject_is_checked() {
        let t = tempfile::tempdir().unwrap();
        for os in [Os::Windows, Os::Linux, Os::MacOs] {
            let e = env(os, t.path());
            let client = phoenix(&t.path().join("DiscordPhoenix/app"));
            let source = default_source(&e);
            std::fs::create_dir_all(source.parent().unwrap()).unwrap();
            std::fs::write(&source, b"loader").unwrap();
            assert_eq!(
                install_loader(&e, &client, &source),
                Outcome::InjectedAtLaunch {
                    source: source.clone()
                },
                "{os:?}"
            );
            let gone = t.path().join("gone").join(DLL_NAME);
            assert!(
                matches!(
                    install_loader(&e, &client, &gone),
                    Outcome::NothingToInject { .. }
                ),
                "{os:?}"
            );
            // Nothing was copied into Phoenix's folder.
            assert!(!client.root.join(DLL_NAME).exists());
        }
    }
}
