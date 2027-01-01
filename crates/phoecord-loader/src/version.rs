//! Client build identification: the file version from the exe's version resource plus a SHA-256 of
//! its `.text` section. The version picks the signature table; the hash tells two builds with the
//! same version number apart (Discord ships hotfixes without bumping it).

use crate::pe::{Pe, PeError};
use sha2::{Digest, Sha256};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientVersion {
    /// `a.b.c.d` from the version resource, if the exe has one.
    pub file_version: Option<String>,
    /// Lowercase hex SHA-256 of the `.text` section as stored in the file.
    pub text_hash: String,
    /// RVA of `.text`, to turn scan offsets into addresses (`module base + rva`).
    pub text_rva: u32,
    /// In-memory size of `.text` (virtual size), the span to scan in the running process.
    pub text_len: u32,
}

#[derive(Debug)]
pub enum VersionError {
    Pe(PeError),
    NoTextSection,
}

impl fmt::Display for VersionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VersionError::Pe(e) => e.fmt(f),
            VersionError::NoTextSection => f.write_str("executable has no .text section"),
        }
    }
}

impl std::error::Error for VersionError {}

impl From<PeError> for VersionError {
    fn from(e: PeError) -> Self {
        VersionError::Pe(e)
    }
}

/// Lowercase hex SHA-256 of a byte slice.
pub fn hash_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Identifies a client build from the bytes of its exe file.
pub fn detect(exe: &[u8]) -> Result<ClientVersion, VersionError> {
    from_pe(&Pe::parse(exe)?)
}

fn from_pe(pe: &Pe<'_>) -> Result<ClientVersion, VersionError> {
    let text = pe
        .section_bytes(".text")
        .ok_or(VersionError::NoTextSection)?;
    let sect = pe.section(".text").ok_or(VersionError::NoTextSection)?;
    Ok(ClientVersion {
        file_version: pe.file_version(),
        text_hash: hash_hex(text),
        text_rva: sect.virtual_address,
        text_len: sect.virtual_size,
    })
}

/// Identifies a client build from its exe as mapped in memory (`image` starts at the module base
/// and spans `SizeOfImage`). The `.text` hash equals the one [`detect`] gives for the file.
pub fn detect_mapped(image: &[u8]) -> Result<ClientVersion, VersionError> {
    from_pe(&Pe::parse_mapped(image)?)
}

/// SHA-256 of `.text` as stored in the exe file at `exe`, with the span taken from the headers of
/// `image` (the same exe as mapped in this process). Equal to [`detect`]'s `text_hash` for that
/// file. The loader identifies the build with it, not with the mapped bytes: another DLL loaded
/// into the client before the loader's worker runs (another injected mod) may already have
/// patched code in memory, which would change the hash of an unchanged build. Streams the file,
/// so the whole exe (hundreds of MB) is never in memory at once.
pub fn file_text_hash(image: &[u8], exe: &std::path::Path) -> std::io::Result<String> {
    use std::io::{Read, Seek, SeekFrom};
    let bad =
        |e: &dyn fmt::Display| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string());
    let pe = Pe::parse_mapped(image).map_err(|e| bad(&e))?;
    let sect = pe
        .section(".text")
        .ok_or_else(|| bad(&VersionError::NoTextSection))?;
    let mut left = u64::from(sect.raw_size.min(sect.virtual_size));
    let mut f = std::fs::File::open(exe)?;
    f.seek(SeekFrom::Start(u64::from(sect.raw_offset)))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    while left > 0 {
        let want = buf.len().min(usize::try_from(left).unwrap_or(usize::MAX));
        let n = f.read(&mut buf[..want])?;
        if n == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        hasher.update(&buf[..n]);
        left -= n as u64;
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// [`detect_mapped`] and [`file_text_hash`] at once: each hashes hundreds of megabytes, and the
/// theme and every hook wait for both.
pub fn detect_both(
    image: &[u8],
    exe: &std::path::Path,
) -> Result<(ClientVersion, std::io::Result<String>), VersionError> {
    std::thread::scope(|s| {
        let file = std::thread::Builder::new()
            .name("phoecord-hash".into())
            .spawn_scoped(s, || file_text_hash(image, exe));
        let mapped = detect_mapped(image)?;
        let file = match file {
            Ok(t) => t
                .join()
                .unwrap_or_else(|_| Err(std::io::Error::other("the hashing thread panicked"))),
            // No thread to be had: one after the other, as it was.
            Err(_) => file_text_hash(image, exe),
        };
        Ok((mapped, file))
    })
}

/// `.text` as stored in the exe file at `exe`, `virtual_size` bytes long (zero past the file's
/// raw data), so an offset in it is the same RVA offset as in the running image. Used to find
/// functions by their own bytes when another DLL has patched code in memory (a mod such as
/// The reference mod jumps out of the first bytes of the functions it takes over): what is found is an
/// address, and the hook is then put on the running code, on top of the other DLL's patch.
pub fn file_text(image: &[u8], exe: &std::path::Path) -> std::io::Result<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    let bad =
        |e: &dyn fmt::Display| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string());
    let pe = Pe::parse_mapped(image).map_err(|e| bad(&e))?;
    let sect = pe
        .section(".text")
        .ok_or_else(|| bad(&VersionError::NoTextSection))?;
    // The size is the header's word: a `.text` past any real client's is a
    // corrupt header, not an allocation to attempt.
    if sect.virtual_size > (1 << 30) {
        return Err(bad(&VersionError::NoTextSection));
    }
    let mut text = vec![0u8; sect.virtual_size as usize];
    let want = sect.raw_size.min(sect.virtual_size) as usize;
    let mut f = std::fs::File::open(exe)?;
    f.seek(SeekFrom::Start(u64::from(sect.raw_offset)))?;
    f.read_exact(&mut text[..want])?;
    Ok(text)
}

/// Whether a `--type=` / `--utility-sub-type=` value is one Chromium gives a child process:
/// a short word (`renderer`, `gpu-process`, `utility`, `crashpad-handler`, …), never a path
/// or an empty string. The value ends at the argument's end (whitespace or a quote), so a
/// main process handed `--type=` with a folder or other junk after it is not a child.
fn is_child_type(value: &str) -> bool {
    let value = value
        .split([' ', '\t', '"', '\''])
        .next()
        .unwrap_or_default();
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_alphanumeric())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// Whether one argument is a child-process marker. The match is at the start of the
/// argument: a path or a value that merely contains `--type=` (a user-data folder named for it,
/// say) is not a child process, and neither is `--type=` with no plausible type after it.
/// The crash handler's and the installer's own markers count too: neither is the main
/// client. `--processStart` is not one of them: it is the updater's argument
/// (`Update.exe --processStart Discord.exe`), and on the client's own command line it
/// must not turn the main process into a child the loader stays out of, so
/// [`is_child_process`] counts it only on the updater itself.
pub fn is_child_arg(arg: &str) -> bool {
    if let Some(value) = arg
        .strip_prefix("--type=")
        .or_else(|| arg.strip_prefix("--utility-sub-type="))
    {
        return is_child_type(value);
    }
    // Whole-argument markers (a value, when one follows, is separated by `=` or whitespace).
    let head = arg
        .split(['=', ' ', '\t', '"', '\''])
        .next()
        .unwrap_or_default();
    matches!(
        head,
        "--crashpad-handler"
            | "--squirrel-install"
            | "--squirrel-updated"
            | "--squirrel-uninstall"
            | "--squirrel-obsolete"
    )
}

/// Whether one argument is the updater's `--processStart` (or its waiting form).
fn is_process_start_arg(arg: &str) -> bool {
    let head = arg
        .split(['=', ' ', '\t', '"', '\''])
        .next()
        .unwrap_or_default();
    matches!(head, "--processStart" | "--processStartAndWait")
}

/// Whether a command line's program is Squirrel's updater, the one program
/// `--processStart` belongs to.
fn is_updater(command_line: &str) -> bool {
    let line = command_line.trim_start();
    let program = match line.strip_prefix('"') {
        Some(rest) => rest.split('"').next().unwrap_or_default(),
        None => line.split([' ', '\t']).next().unwrap_or_default(),
    };
    program
        .rsplit(['\\', '/'])
        .next()
        .is_some_and(|name| name.eq_ignore_ascii_case("update.exe"))
}

/// Electron's child processes (renderer, GPU, utility, crashpad) carry `--type=` on their command
/// line; the main client process does not. Only the main process needs the loader's work. The
/// marker must start an argument of the line (a quoted argument counts without its quote), so
/// `--type=` inside a quoted path does not make the main process a child.
pub fn is_child_process(command_line: &str) -> bool {
    let updater = is_updater(command_line);
    let marker = |arg: &str| is_child_arg(arg) || (updater && is_process_start_arg(arg));
    let mut quoted = false;
    let mut at_arg_start = true;
    for (i, c) in command_line.char_indices() {
        match c {
            '"' => {
                // A quoted argument counts without its quote: `"--type=renderer"`.
                if at_arg_start && marker(&command_line[i + 1..]) {
                    return true;
                }
                quoted = !quoted;
                at_arg_start = false;
            }
            ' ' | '\t' if !quoted => at_arg_start = true,
            _ => {
                if at_arg_start && !quoted && marker(&command_line[i..]) {
                    return true;
                }
                at_arg_start = false;
            }
        }
    }
    false
}

/// Phoenix's executable names: `Discord.exe`, and the channel names later packages use
/// (`DiscordDevelopment.exe`, `DiscordPTB.exe`, `DiscordCanary.exe`).
const PHOENIX_EXE_NAMES: [&str; 4] = [
    "discord.exe",
    "discorddevelopment.exe",
    "discordptb.exe",
    "discordcanary.exe",
];

/// Whether `exe_path` is the main Phoenix executable (Windows) in a folder it is installed in:
/// PhoeCord's own install (`DiscordPhoenix\app`), a build kept beside it
/// (`DiscordPhoenix\phoecord-builds\<version>`), or Discord's early access
/// (`phoenix-<version>`, in a channel folder or copied elsewhere). The Electron client
/// (`Discord\app-<version>\Discord.exe`), the updater (`Update.exe`), the crash handler
/// and every other program that happens to load the loader DLL are not: the loader does
/// nothing in them. The path is judged as written (either separator, case-insensitive,
/// a `\\?\` prefix allowed), so an install reached through a junction still counts; a
/// `..` component never does.
pub fn is_phoenix_host(exe_path: &str) -> bool {
    let parts: Vec<&str> = exe_path
        .split(['\\', '/'])
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    if parts.contains(&"..") {
        return false;
    }
    // Absolute only: a drive (`C:\…`, `\\?\C:\…`) or a UNC share. The module
    // path and `current_exe` are always absolute; a relative path is judged by
    // whatever folder the process stands in, which is not an identity.
    let drive = |p: Option<&&str>| {
        p.is_some_and(|p| {
            p.len() == 2 && p.as_bytes()[1] == b':' && p.as_bytes()[0].is_ascii_alphabetic()
        })
    };
    let absolute = exe_path.starts_with("\\\\")
        || drive(parts.first())
        || (parts.first() == Some(&"?") && drive(parts.get(1)));
    if !absolute {
        return false;
    }
    let Some((name, dirs)) = parts.split_last() else {
        return false;
    };
    if !PHOENIX_EXE_NAMES
        .iter()
        .any(|n| name.eq_ignore_ascii_case(n))
    {
        return false;
    }
    let eq = |part: Option<&&str>, want: &str| part.is_some_and(|p| p.eq_ignore_ascii_case(want));
    let parent = dirs.last();
    // Discord's early access: `…\phoenix-<version>\Discord.exe`.
    if parent.is_some_and(|p| is_early_access_dir(p)) {
        return true;
    }
    // PhoeCord's own install: `…\DiscordPhoenix\app\Discord.exe`.
    if eq(parent, "app") && eq(dirs.get(dirs.len().wrapping_sub(2)), "DiscordPhoenix") {
        return true;
    }
    // A build kept beside it: `…\DiscordPhoenix\phoecord-builds\<version>\Discord.exe`.
    parent.is_some()
        && eq(dirs.get(dirs.len().wrapping_sub(2)), "phoecord-builds")
        && eq(dirs.get(dirs.len().wrapping_sub(3)), "DiscordPhoenix")
}

/// Which Discord desktop client the loader runs in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClientKind {
    /// The native Rust client (Desktop Phoenix): the in-process hooks of Phase 2 apply.
    Phoenix,
    /// The Electron client (Stable, PTB, Canary): no Phoenix hook applies, the client must run as
    /// it would without the loader.
    Electron,
}

impl ClientKind {
    /// Tells the clients apart by where the executable lives. Phoenix lives in one of two kinds
    /// of folder, and no Electron client uses either name:
    /// - PhoeCord's own install, `%LOCALAPPDATA%\DiscordPhoenix\app\` (2.1.1), and the builds
    ///   kept beside it (`DiscordPhoenix\phoecord-builds\<version>`);
    /// - Discord's early access inside ordinary Stable Discord,
    ///   `%LOCALAPPDATA%\Discord\phoenix-<version>\` (2026-12-11), next to the Electron builds in
    ///   `app-<version>`.
    ///
    /// The match is on a whole path component, case-insensitive, with either separator.
    /// `file_version` is not used to decide today (both clients carry one); it is taken so a
    /// later rule can use it without changing callers.
    pub fn of(exe_path: &str, file_version: Option<&str>) -> ClientKind {
        let _ = file_version;
        let phoenix = exe_path
            .split(['\\', '/'])
            .any(|part| part.eq_ignore_ascii_case("DiscordPhoenix") || is_early_access_dir(part));
        if phoenix {
            ClientKind::Phoenix
        } else {
            ClientKind::Electron
        }
    }
}

/// Whether a folder name is one Discord installs early-access Phoenix into: `phoenix-` and a
/// dotted version (`phoenix-2.0.101321`). Discord's data folder beside it, plain `phoenix`, is
/// not one.
pub fn is_early_access_dir(name: &str) -> bool {
    let Some(version) = name
        .get(..8)
        .filter(|p| p.eq_ignore_ascii_case("phoenix-"))
        .and_then(|_| name.get(8..))
    else {
        return false;
    };
    version
        .split('.')
        .all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pe::testutil::build_pe;

    #[test]
    fn known_hash() {
        assert_eq!(
            hash_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn detects_version_and_text_hash() {
        let exe = build_pe(&[0x90, 0x90, 0xC3], &[], Some((1, 0, 9, 123)));
        let v = detect(&exe).unwrap();
        assert_eq!(v.file_version.as_deref(), Some("1.0.9.123"));
        assert_eq!(v.text_hash, hash_hex(&[0x90, 0x90, 0xC3]));
        assert_eq!(v.text_rva, 0x200);
        assert_eq!(v.text_len, 3);
    }

    /// How long identifying a real build takes, one hash after the other and at once:
    /// `PHOECORD_TEST_PHOENIX_EXE=<Discord.exe> cargo test -p phoecord-loader --release --lib --
    /// --ignored --nocapture identifying_a_build_takes`
    #[test]
    #[ignore = "a measurement; needs a Phoenix exe"]
    fn identifying_a_build_takes() {
        let path = std::env::var_os("PHOECORD_TEST_PHOENIX_EXE").expect("the exe to read");
        let path = std::path::PathBuf::from(path);
        // The image as mapped: the headers, and `.text` and the version resource at their RVAs.
        let file = std::fs::read(&path).unwrap();
        let pe = Pe::parse(&file).unwrap();
        let mut image = vec![0u8; Pe::image_size(&file).unwrap()];
        image[..0x1000].copy_from_slice(&file[..0x1000]);
        for name in [".text", ".rsrc"] {
            let (s, bytes) = (pe.section(name).unwrap(), pe.section_bytes(name).unwrap());
            image[s.virtual_address as usize..][..bytes.len()].copy_from_slice(bytes);
        }
        let ms = |f: &dyn Fn()| {
            let mut all: Vec<f64> = (0..5)
                .map(|_| {
                    let t = std::time::Instant::now();
                    f();
                    t.elapsed().as_secs_f64() * 1e3
                })
                .collect();
            all.sort_by(f64::total_cmp);
            all[2]
        };
        let one_by_one = ms(&|| {
            let v = detect_mapped(&image).unwrap();
            assert_eq!(v.text_hash, file_text_hash(&image, &path).unwrap());
        });
        let at_once = ms(&|| {
            let (v, hash) = detect_both(&image, &path).unwrap();
            assert_eq!(v.text_hash, hash.unwrap());
        });
        println!("one after the other {one_by_one:.0} ms, at once {at_once:.0} ms (medians of 5)");
    }

    #[test]
    fn the_file_hash_ignores_code_patched_in_memory() {
        let code: Vec<u8> = (0..5000u32).map(|i| (i % 251) as u8).collect();
        let exe = build_pe(&code, &[], Some((0, 1, 0, 2208)));
        let t = tempfile::tempdir().unwrap();
        let path = t.path().join("Discord.exe");
        std::fs::write(&path, &exe).unwrap();
        // build_pe lays sections out with RVA == file offset, so the bytes double as the image.
        let mut image = exe.clone();
        let from_file = detect(&exe).unwrap().text_hash;
        assert_eq!(file_text_hash(&image, &path).unwrap(), from_file);
        // Another DLL patches a function in memory: the mapped hash moves, the file hash does not.
        image[0x200 + 100] ^= 0xFF;
        assert_ne!(detect_mapped(&image).unwrap().text_hash, from_file);
        assert_eq!(file_text_hash(&image, &path).unwrap(), from_file);
        let (mapped, file) = detect_both(&image, &path).unwrap();
        assert_eq!(mapped, detect_mapped(&image).unwrap());
        assert_eq!(file.unwrap(), from_file);
        // A file shorter than its headers say is an error, not a wrong hash.
        std::fs::write(&path, &exe[..0x300]).unwrap();
        assert!(file_text_hash(&image, &path).is_err());
        assert!(detect_both(&image, &path).unwrap().1.is_err());
    }

    #[test]
    fn the_file_text_is_the_code_before_any_patch_in_memory() {
        let code: Vec<u8> = (0..5000u32).map(|i| (i % 251) as u8).collect();
        let exe = build_pe(&code, &[], Some((0, 1, 0, 2208)));
        let t = tempfile::tempdir().unwrap();
        let path = t.path().join("Discord.exe");
        std::fs::write(&path, &exe).unwrap();
        let mut image = exe.clone();
        image[0x200..0x205].copy_from_slice(&[0xE9, 1, 2, 3, 4]);
        // The span is `.text`'s virtual size; the bytes are the file's, at the same RVAs.
        assert_eq!(file_text(&image, &path).unwrap(), code);
        std::fs::write(&path, &exe[..0x300]).unwrap();
        assert!(file_text(&image, &path).is_err());
    }

    #[test]
    fn same_version_different_code_differs_in_hash() {
        let a = detect(&build_pe(&[1, 2, 3], &[], Some((1, 0, 0, 1)))).unwrap();
        let b = detect(&build_pe(&[1, 2, 4], &[], Some((1, 0, 0, 1)))).unwrap();
        assert_eq!(a.file_version, b.file_version);
        assert_ne!(a.text_hash, b.text_hash);
    }

    #[test]
    fn child_process_check() {
        assert!(is_child_process(
            r#""C:\D\Discord.exe" --type=renderer --user-data-dir="C:\x" --lang=en"#
        ));
        assert!(is_child_process("Discord.exe --type=gpu-process"));
        assert!(!is_child_process(
            r#""C:\D\Discord.exe" --processStart Discord.exe"#
        ));
        assert!(!is_child_process(""));
        // `--type=` that does not start an argument is not the marker: inside a quoted path,
        // or as another argument's value.
        assert!(!is_child_process(
            r#""C:\--type=renderer\Discord.exe" --lang=en"#
        ));
        assert!(!is_child_process(
            r#"Discord.exe --user-data-dir="C:\x --type=renderer""#
        ));
        assert!(!is_child_process("Discord.exe --note=--type=renderer"));
        assert!(is_child_process(r#"Discord.exe "--type=renderer""#));
        assert!(is_child_arg("--type=renderer"));
        assert!(!is_child_arg("x--type=renderer"));
        assert!(!is_child_arg("--type"));
        // No plausible type after the marker: not a child, whatever follows.
        assert!(!is_child_process("Discord.exe --type="));
        assert!(!is_child_process(r"Discord.exe --type=C:\x\y"));
        assert!(!is_child_process("Discord.exe --type=../renderer"));
        assert!(!is_child_arg("--type=-renderer"));
        assert!(is_child_arg("--type=crashpad-handler"));
        assert!(is_child_arg(
            "--utility-sub-type=network.mojom.NetworkService"
        ));
        // The crash handler's and the updater's own starts.
        assert!(is_child_process("Discord.exe --crashpad-handler"));
        assert!(is_child_process("Discord.exe --squirrel-install 1.0"));
        assert!(is_child_process("Update.exe --processStart Discord.exe"));
        assert!(!is_child_process("Discord.exe --squirrel-installer"));
        assert!(!is_child_process("Discord.exe --note=--crashpad-handler"));
    }

    #[test]
    fn only_the_main_phoenix_executable_is_the_host() {
        for host in [
            r"C:\Users\a\AppData\Local\DiscordPhoenix\app\Discord.exe",
            r"c:\users\a\appdata\local\discordphoenix\app\DiscordDevelopment.exe",
            r"D:\Phoe\phoenix\DiscordPhoenix\app\Discord.exe",
            r"C:\Users\a\AppData\Local\DiscordPhoenix\phoecord-builds\2.0.101321\Discord.exe",
            r"C:\Users\a\AppData\Local\Discord\phoenix-2.0.101321\Discord.exe",
            r"C:\Users\a\AppData\Local\DiscordCanary\phoenix-2.0.101586\DiscordCanary.exe",
            r"\\?\C:\Users\a\AppData\Local\DiscordPhoenix\app\Discord.exe",
        ] {
            assert!(is_phoenix_host(host), "{host}");
        }
        for other in [
            // The Electron client, in every channel folder.
            r"C:\Users\a\AppData\Local\Discord\app-1.0.9200\Discord.exe",
            r"C:\Users\a\AppData\Local\DiscordCanary\app-1.0.1364\DiscordCanary.exe",
            // The updater and the crash handler, even in Phoenix's own folders.
            r"C:\Users\a\AppData\Local\DiscordPhoenix\Update.exe",
            r"C:\Users\a\AppData\Local\DiscordPhoenix\app\Discord Phoenix Crash Handler.exe",
            r"C:\Users\a\AppData\Local\DiscordPhoenix\app\setup.exe",
            // A stray copy outside an install folder, and a path that climbs out of one.
            r"C:\Users\a\Downloads\Discord.exe",
            r"C:\x\DiscordPhoenix\Discord.exe",
            r"C:\x\DiscordPhoenix\app\..\app\Discord.exe",
            r"C:\x\DiscordPhoenixBackup\app\Discord.exe",
            r"C:\x\Discord\phoenix\Discord.exe",
            "",
            "Discord.exe",
            r"DiscordPhoenix\app\Discord.exe",
        ] {
            assert!(!is_phoenix_host(other), "{other}");
        }
    }

    #[test]
    fn not_a_pe() {
        assert!(detect(b"nope").is_err());
    }

    #[test]
    fn phoenix_is_told_apart_from_electron_by_its_folder() {
        let phoenix = r"C:\Users\a\AppData\Local\DiscordPhoenix\app\Discord.exe";
        assert_eq!(
            ClientKind::of(phoenix, Some("0.1.0.2208")),
            ClientKind::Phoenix
        );
        assert_eq!(
            ClientKind::of(&phoenix.to_lowercase(), None),
            ClientKind::Phoenix
        );
        assert_eq!(
            ClientKind::of("/home/a/.local/share/DiscordPhoenix/app/Discord", None),
            ClientKind::Phoenix
        );
        // Early access inside ordinary Stable Discord (2026-12-11).
        for early in [
            r"C:\Users\a\AppData\Local\Discord\phoenix-2.0.101321\Discord.exe",
            r"c:\users\a\appdata\local\discord\PHOENIX-2.0.101400\discord.exe",
        ] {
            assert_eq!(
                ClientKind::of(early, Some("2.0.101321.0")),
                ClientKind::Phoenix,
                "{early}"
            );
        }
        for electron in [
            r"C:\Users\a\AppData\Local\Discord\app-1.0.9200\Discord.exe",
            r"C:\Users\a\AppData\Local\DiscordCanary\app-1.0.1364\DiscordCanary.exe",
            r"C:\Users\a\AppData\Local\DiscordPTB\app-1.0.1200\DiscordPTB.exe",
            // A component that only contains the name is not the Phoenix folder.
            r"C:\x\DiscordPhoenixBackup\Discord.exe",
            // Discord's Phoenix data folder, and no version after `phoenix-`.
            r"C:\Users\a\AppData\Local\Discord\phoenix\Discord.exe",
            r"C:\Users\a\AppData\Local\Discord\phoenix-old\Discord.exe",
            r"C:\Users\a\AppData\Local\Discord\phoenix-\Discord.exe",
            r"C:\Users\a\AppData\Local\Discord\phoenix-2..1\Discord.exe",
            "",
        ] {
            assert_eq!(
                ClientKind::of(electron, Some("1.0.9200.0")),
                ClientKind::Electron,
                "{electron}"
            );
        }
    }
}
