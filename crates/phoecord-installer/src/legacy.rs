//! Removal-only cleanup of what removed parts of PhoeCord left on the machine.
//!
//! An older PhoeCord trusted a local CA in the OS trust stores (for its proxy) and could install
//! the flow service with its driver (the bypass). Both are gone from PhoeCord; `uninstall` still
//! takes them off, so an upgrade does not leave a trusted CA or a driver behind forever. Nothing
//! here creates or trusts anything.

use anyhow::{Context, Result, bail};
use std::path::PathBuf;

/// The name of the CA an older PhoeCord trusted (`certutil -user -store Root "<name>"` lists it).
pub const CA_NAME: &str = "PhoeCord local CA (this computer only)";

/// Take PhoeCord's CA out of the OS trust stores. Nothing there is not an error; a CA that is
/// there but cannot be taken out (or cannot even be looked for) is. The certificate is deleted
/// by its fingerprint, never by name alone: the name only finds the candidates, each one is
/// then identified and deleted by fingerprint, and afterwards the store is asked again so a
/// failed deletion cannot pass as success.
pub fn untrust_ca() -> Result<()> {
    #[cfg(windows)]
    {
        untrust_ca_windows()
    }
    #[cfg(target_os = "macos")]
    {
        untrust_ca_macos()
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        untrust_ca_nss()
    }
}

/// `argv` run to completion; a program that cannot even be started is an error (the store was
/// never asked), a non-zero exit is the caller's to read.
fn run_output(argv: &[&str]) -> Result<std::process::Output> {
    let (program, args) = argv.split_first().expect("a program");
    // The system's own tool by absolute path, with a fixed `PATH` for the
    // child: never a same-named program planted where a bare name would find
    // it (`crate::system::tool_command`).
    crate::system::tool_command(program)?
        .args(args)
        .output()
        .with_context(|| format!("running {program}"))
}

fn stderr_of(out: &std::process::Output) -> String {
    let text = String::from_utf8_lossy(&out.stderr);
    let text = text.trim();
    if text.is_empty() {
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    } else {
        text.to_string()
    }
}

/// The SHA-1 thumbprints in `certutil -store` output (`Cert Hash(sha1): aa bb ...`), each as
/// the hex string `certutil -delstore` takes to name one certificate.
#[cfg(any(windows, test))]
fn windows_thumbprints(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let lower = line.to_ascii_lowercase();
        let Some(at) = lower.find("(sha1)") else {
            continue;
        };
        let after = &lower[at + "(sha1)".len()..];
        let after = after.split_once(':').map_or(after, |(_, rest)| rest);
        let hex: String = after.chars().filter(|c| c.is_ascii_hexdigit()).collect();
        if hex.len() == 40 && !out.contains(&hex) {
            out.push(hex);
        }
    }
    out
}

#[cfg(windows)]
fn untrust_ca_windows() -> Result<()> {
    let listed =
        |out: &std::process::Output| windows_thumbprints(&String::from_utf8_lossy(&out.stdout));
    let ask = || run_output(&["certutil", "-user", "-store", "Root", CA_NAME]);
    let first = ask()?;
    if !first.status.success() {
        // Not there, or the store cannot be read at all: only the first is fine.
        let store = run_output(&["certutil", "-user", "-store", "Root"])?;
        if store.status.success() {
            return Ok(());
        }
        bail!("looking for the old CA failed: {}", stderr_of(&store));
    }
    let thumbprints = listed(&first);
    if thumbprints.is_empty() {
        bail!("the old CA is in the trust store but its fingerprint could not be read");
    }
    let mut failed = Vec::new();
    for thumbprint in &thumbprints {
        let out = run_output(&["certutil", "-user", "-delstore", "Root", thumbprint])?;
        if !out.status.success() {
            failed.push(stderr_of(&out));
        }
    }
    let again = ask()?;
    if !again.status.success() {
        // Gone, or the store stopped answering: only the first is success.
        let store = run_output(&["certutil", "-user", "-store", "Root"])?;
        if !store.status.success() {
            bail!(
                "checking the old CA was removed failed: {}",
                stderr_of(&store)
            );
        }
        return Ok(());
    }
    if !listed(&again).is_empty() {
        bail!(
            "the old CA could not be removed from the trust store{}",
            if failed.is_empty() {
                String::new()
            } else {
                format!(": {}", failed.join("; "))
            }
        );
    }
    Ok(())
}

/// The hashes in `security find-certificate -Z` output (`SHA-256 hash: <hex>`), the value
/// `security delete-certificate -Z` takes to name one certificate.
#[cfg(any(target_os = "macos", test))]
fn macos_hashes(text: &str) -> Vec<String> {
    let mut sha256: Vec<String> = Vec::new();
    let mut sha1: Vec<String> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        for (label, want, into) in [
            ("SHA-256 hash:", 64, &mut sha256),
            ("SHA-1 hash:", 40, &mut sha1),
        ] {
            if let Some(value) = line.strip_prefix(label) {
                let hex: String = value.chars().filter(|c| c.is_ascii_hexdigit()).collect();
                if hex.len() == want && !into.contains(&hex) {
                    into.push(hex);
                }
            }
        }
    }
    if sha256.is_empty() { sha1 } else { sha256 }
}

#[cfg(target_os = "macos")]
fn untrust_ca_macos() -> Result<()> {
    let ask = || run_output(&["security", "find-certificate", "-a", "-c", CA_NAME, "-Z"]);
    let first = ask()?;
    if !first.status.success() {
        if stderr_of(&first).contains("could not be found") {
            return Ok(());
        }
        bail!("looking for the old CA failed: {}", stderr_of(&first));
    }
    let hashes = macos_hashes(&String::from_utf8_lossy(&first.stdout));
    if hashes.is_empty() {
        bail!("the old CA is in the keychain but its fingerprint could not be read");
    }
    let mut failed = Vec::new();
    for hash in &hashes {
        let out = run_output(&["security", "delete-certificate", "-Z", hash])?;
        if !out.status.success() {
            failed.push(stderr_of(&out));
        }
    }
    let again = ask()?;
    if !again.status.success() {
        if stderr_of(&again).contains("could not be found") {
            return Ok(());
        }
        bail!(
            "checking the old CA was removed failed: {}",
            stderr_of(&again)
        );
    }
    if !macos_hashes(&String::from_utf8_lossy(&again.stdout)).is_empty() {
        bail!(
            "the old CA could not be removed from the keychain{}",
            if failed.is_empty() {
                String::new()
            } else {
                format!(": {}", failed.join("; "))
            }
        );
    }
    Ok(())
}

/// The SHA-256 fingerprint in `certutil -L -n <name>` (NSS) output, hex without separators.
#[cfg(any(test, not(any(windows, target_os = "macos"))))]
fn nss_fingerprint(text: &str) -> Option<String> {
    let at = text.find("SHA-256")? + "SHA-256".len();
    let after = text[at..].split_once(':').map_or(&text[at..], |(_, r)| r);
    let hex: String = after
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .take(64)
        .collect();
    (hex.len() == 64).then_some(hex)
}

/// Whether `certutil -L` (NSS) output lists the nickname `name`: a line that starts with it,
/// followed by the trust columns.
#[cfg(any(test, not(any(windows, target_os = "macos"))))]
fn nss_lists(text: &str, name: &str) -> bool {
    text.lines().any(|line| {
        line.strip_prefix(name)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
    })
}

#[cfg(not(any(windows, target_os = "macos")))]
fn untrust_ca_nss() -> Result<()> {
    let mut failed = Vec::new();
    for db in nss_databases() {
        let db_arg = format!("sql:{}", db.display());
        let list = |extra: &[&str]| {
            let mut argv = vec!["certutil", "-L", "-d", db_arg.as_str()];
            argv.extend_from_slice(extra);
            run_output(&argv)
        };
        // A database that is there but cannot be read (or no `certutil` to read it with) may
        // still hold the CA: that is a failure, not an absence.
        let listed = match list(&[]) {
            Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).into_owned(),
            Ok(out) => {
                failed.push(format!("{}: {}", db.display(), stderr_of(&out)));
                continue;
            }
            Err(e) => {
                failed.push(format!("{}: {e:#}", db.display()));
                continue;
            }
        };
        if !nss_lists(&listed, CA_NAME) {
            continue;
        }
        // NSS deletes by nickname, which is the entry's unique key in the database; the
        // fingerprint is read first and checked gone afterwards, so what was removed is the
        // certificate that was identified, and a deletion that did not take is an error.
        let fingerprint = list(&["-n", CA_NAME])
            .ok()
            .filter(|out| out.status.success())
            .and_then(|out| nss_fingerprint(&String::from_utf8_lossy(&out.stdout)));
        let deleted = run_output(&["certutil", "-D", "-d", &db_arg, "-n", CA_NAME]);
        // Still listed, or the database stopped answering so removal cannot be checked:
        // either way it is not a success.
        let still = match list(&[]) {
            Ok(out) if out.status.success() => {
                nss_lists(&String::from_utf8_lossy(&out.stdout), CA_NAME)
            }
            _ => true,
        };
        if still {
            let why = match deleted {
                Ok(out) if !out.status.success() => stderr_of(&out),
                Ok(_) => "still listed after deletion".to_string(),
                Err(e) => format!("{e:#}"),
            };
            failed.push(format!(
                "{}: the old CA{} could not be removed: {why}",
                db.display(),
                fingerprint.map(|f| format!(" ({f})")).unwrap_or_default()
            ));
        }
    }
    if failed.is_empty() {
        Ok(())
    } else {
        bail!("{}", failed.join("; "))
    }
}

/// The NSS databases an older PhoeCord trusted its CA in: the user's own and the Flatpak and
/// Snap Discords'.
#[cfg(not(any(windows, target_os = "macos")))]
fn nss_databases() -> Vec<PathBuf> {
    let Some(home) = dirs::home_dir() else {
        return Vec::new();
    };
    [
        ".pki/nssdb",
        ".var/app/com.discordapp.Discord/.pki/nssdb",
        ".var/app/com.discordapp.DiscordCanary/.pki/nssdb",
        "snap/discord/current/.pki/nssdb",
    ]
    .iter()
    .map(|d| home.join(d))
    .filter(|d| d.is_dir())
    .collect()
}

/// The flow service's folder and service name, as an older PhoeCord installed them.
#[cfg(windows)]
const FLOW_DIR: &str = "PhoeCord Flow";
#[cfg(windows)]
const FLOW_SERVICE: &str = "PhoeCordFlow";
#[cfg(windows)]
const FLOW_EXE: &str = "phoecord-flow.exe";

/// Stop and remove the flow service, its driver and their folder. Nothing installed is not an
/// error and asks nothing; half of it installed is removed as well. The folder that was removed.
pub fn remove_flow() -> Result<Option<PathBuf>> {
    #[cfg(windows)]
    {
        remove_flow_windows()
    }
    #[cfg(not(windows))]
    {
        Ok(None)
    }
}

/// `FOLDERID_ProgramFiles`, as Windows reports it (`SHGetKnownFolderPath`):
/// never the `ProgramFiles` environment variable, which whoever started
/// PhoeCord controls and could point at a folder holding a planted
/// `PhoeCord Flow\bin\phoecord-flow.exe` for the administrator step to run.
#[cfg(windows)]
fn program_files() -> Result<PathBuf> {
    #[repr(C)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHGetKnownFolderPath(
            id: *const Guid,
            flags: u32,
            token: isize,
            path: *mut *mut u16,
        ) -> i32;
    }
    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoTaskMemFree(memory: *mut core::ffi::c_void);
    }
    // {905e63b6-c1bf-494e-b29c-65b732d3d21a}
    let id = Guid {
        data1: 0x905e_63b6,
        data2: 0xc1bf,
        data3: 0x494e,
        data4: [0xb2, 0x9c, 0x65, 0xb7, 0x32, 0xd3, 0xd2, 0x1a],
    };
    let mut raw: *mut u16 = std::ptr::null_mut();
    // SAFETY: `id` is a valid GUID and `raw` a writable out-pointer; on
    // success Windows hands back a NUL-terminated string freed below.
    let hr = unsafe { SHGetKnownFolderPath(&id, 0, 0, &mut raw) };
    if hr < 0 || raw.is_null() {
        bail!("Windows did not report the Program Files folder ({hr:#x})");
    }
    let mut len = 0;
    // SAFETY: `raw` is the NUL-terminated string from the call above.
    while unsafe { *raw.add(len) } != 0 {
        len += 1;
    }
    // SAFETY: `len` is that string's length, counted just above.
    let text = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(raw, len) });
    // SAFETY: `raw` came from `SHGetKnownFolderPath`, whose contract is that
    // the caller frees it with `CoTaskMemFree`.
    unsafe { CoTaskMemFree(raw.cast()) };
    Ok(PathBuf::from(text))
}

/// Whether `path` itself is a reparse point (a symlink or a junction), by the
/// attribute Windows reports for the path itself, not what it points at.
#[cfg(windows)]
fn is_reparse_point(path: &std::path::Path) -> bool {
    use std::os::windows::ffi::OsStrExt as _;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFileAttributesW(path: *const u16) -> u32;
    }
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: `wide` is NUL-terminated and lives across the call.
    let attributes = unsafe { GetFileAttributesW(wide.as_ptr()) };
    attributes != u32::MAX && attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

/// The flow folder, checked before anything is run with administrator
/// rights: it is the folder of that name directly inside the real Program
/// Files, it is not a link to somewhere else, and where it really is
/// (`canonicalize`) is still that folder. `None`: it is not there.
#[cfg(windows)]
fn flow_root() -> Result<Option<PathBuf>> {
    let program_files = program_files()?;
    let root = program_files.join(FLOW_DIR);
    if root.symlink_metadata().is_err() {
        return Ok(None);
    }
    if is_reparse_point(&root) {
        bail!(
            "{} is a link, not the flow service's folder; nothing was run as administrator",
            root.display()
        );
    }
    let real =
        std::fs::canonicalize(&root).with_context(|| format!("checking {}", root.display()))?;
    let real_parent = std::fs::canonicalize(&program_files)
        .with_context(|| format!("checking {}", program_files.display()))?;
    // `canonicalize` answers with a `\\?\` path; compare past that prefix.
    let plain = |p: &std::path::Path| {
        p.display()
            .to_string()
            .trim_start_matches(r"\\?\")
            .to_ascii_lowercase()
    };
    if plain(real.parent().unwrap_or(&real)) != plain(&real_parent)
        || !real
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case(FLOW_DIR))
    {
        bail!(
            "{} is not where the flow service was installed; nothing was run as administrator",
            root.display()
        );
    }
    Ok(Some(root))
}

/// The program the flow service is registered to run (`sc.exe qc`, its
/// `BINARY_PATH_NAME`), without any arguments after it. `None`: no such
/// service, or Windows would not say.
#[cfg(windows)]
fn service_image_path() -> Result<Option<PathBuf>> {
    let out = crate::system::tool_command("sc")?
        .args(["qc", FLOW_SERVICE])
        .output()
        .context("running sc.exe")?;
    if !out.status.success() {
        return Ok(None);
    }
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        if let Some((_, value)) = line.split_once(':')
            && line.trim_start().starts_with("BINARY_PATH_NAME")
        {
            let value = value.trim();
            let program = match value.strip_prefix('"') {
                Some(rest) => rest.split('"').next().unwrap_or_default(),
                // Unquoted, the program ends at its `.exe`.
                None => match value.to_ascii_lowercase().find(".exe") {
                    Some(at) => &value[..at + 4],
                    None => value.split_whitespace().next().unwrap_or_default(),
                },
            };
            return Ok((!program.is_empty()).then(|| PathBuf::from(program)));
        }
    }
    Ok(None)
}

/// Whether the file at `path` carries a valid Authenticode signature
/// (`WinVerifyTrust`). This says the file is signed and untampered, not who
/// signed it: an older PhoeCord's signing certificate is not known here, so
/// the signature is checked together with the service's registered image
/// path naming this very file, and an unsigned or altered program is never
/// the one run with administrator rights.
#[cfg(windows)]
fn signature_is_valid(path: &std::path::Path) -> bool {
    use std::os::windows::ffi::OsStrExt as _;
    #[repr(C)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }
    #[repr(C)]
    struct WinTrustFileInfo {
        size: u32,
        path: *const u16,
        file: isize,
        subject: *mut Guid,
    }
    #[repr(C)]
    struct WinTrustData {
        size: u32,
        policy_callback: *mut core::ffi::c_void,
        sip_client: *mut core::ffi::c_void,
        ui_choice: u32,
        revocation_checks: u32,
        union_choice: u32,
        file: *mut WinTrustFileInfo,
        state_action: u32,
        state_data: isize,
        url_reference: *mut u16,
        provider_flags: u32,
        ui_context: u32,
        signature_settings: *mut core::ffi::c_void,
    }
    #[link(name = "wintrust")]
    unsafe extern "system" {
        fn WinVerifyTrust(window: isize, action: *mut Guid, data: *mut WinTrustData) -> i32;
    }
    // WINTRUST_ACTION_GENERIC_VERIFY_V2
    // {00aac56b-cd44-11d0-8cc2-00c04fc2c295}
    let mut action = Guid {
        data1: 0x00aa_c56b,
        data2: 0xcd44,
        data3: 0x11d0,
        data4: [0x8c, 0xc2, 0x00, 0xc0, 0x4f, 0xc2, 0xc2, 0x95],
    };
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut file = WinTrustFileInfo {
        size: size_of::<WinTrustFileInfo>() as u32,
        path: wide.as_ptr(),
        file: 0,
        subject: std::ptr::null_mut(),
    };
    let mut data = WinTrustData {
        size: size_of::<WinTrustData>() as u32,
        policy_callback: std::ptr::null_mut(),
        sip_client: std::ptr::null_mut(),
        ui_choice: 2,         // WTD_UI_NONE
        revocation_checks: 0, // WTD_REVOKE_NONE: no network for this check
        union_choice: 1,      // WTD_CHOICE_FILE
        file: &mut file,
        state_action: 1, // WTD_STATEACTION_VERIFY
        state_data: 0,
        url_reference: std::ptr::null_mut(),
        provider_flags: 0x1000, // WTD_CACHE_ONLY_URL_RETRIEVAL
        ui_context: 0,
        signature_settings: std::ptr::null_mut(),
    };
    // SAFETY: every pointer in `data` names a value above that lives across
    // both calls, in the layout `WinVerifyTrust` documents.
    let status = unsafe { WinVerifyTrust(0, &mut action, &mut data) };
    data.state_action = 2; // WTD_STATEACTION_CLOSE
    // SAFETY: as above; this only releases the state the first call made.
    unsafe { WinVerifyTrust(0, &mut action, &mut data) };
    status == 0
}

#[cfg(windows)]
fn remove_flow_windows() -> Result<Option<PathBuf>> {
    let root = flow_root()?;
    let expected = program_files()?.join(FLOW_DIR);
    let image = service_image_path()?;
    if root.is_none() && image.is_none() && !service_exists()? {
        return Ok(None);
    }
    // A service of that name running a program outside the flow folder is
    // not the one an older PhoeCord installed: it is not stopped, deleted or
    // run with administrator rights on this say-so.
    if let Some(image) = &image {
        let ours = image
            .parent()
            .and_then(std::path::Path::parent)
            .is_some_and(|dir| {
                dir.display()
                    .to_string()
                    .eq_ignore_ascii_case(&expected.display().to_string())
            });
        if !ours {
            bail!(
                "the {FLOW_SERVICE} service runs {}, which is not in the flow service's \
                 folder; it was left alone",
                image.display()
            );
        }
    }
    // The folder may already be gone while the service is still registered
    // to the program that was in it: then the service alone is removed.
    let root = root.unwrap_or(expected);
    let exe = root.join("bin").join(FLOW_EXE);
    // Its own program does the removal only while it is really that program:
    // in place (not a link), the very file the service is registered to run,
    // and signed. Anything else and Windows' own tools do it instead, so a
    // planted or altered program is never what gets administrator rights.
    let own_program = exe.is_file()
        && !is_reparse_point(&root.join("bin"))
        && !is_reparse_point(&exe)
        && image.as_ref().is_some_and(|image| {
            image
                .display()
                .to_string()
                .eq_ignore_ascii_case(&exe.display().to_string())
        })
        && signature_is_valid(&exe);
    let done = if own_program {
        elevated(&exe, &["uninstall".to_string()])
    } else {
        let system = crate::system::windows_system32()?;
        let powershell = crate::system::tool_path("powershell")?;
        elevated(
            &powershell,
            &[
                "-NoProfile".to_string(),
                "-NonInteractive".to_string(),
                "-Command".to_string(),
                by_hand(&system, &root),
            ],
        )
    };
    if root.symlink_metadata().is_ok() || service_exists()? {
        done?;
        bail!("the flow service could not be removed");
    }
    Ok(Some(root))
}

/// Whether the flow service is registered (`sc query` succeeds only then). Not being able
/// to ask at all is an error: answering "no" would report the service removed while it is still
/// there.
#[cfg(windows)]
fn service_exists() -> Result<bool> {
    let out = crate::system::tool_command("sc")?
        .args(["query", FLOW_SERVICE])
        .output()
        .context("running sc.exe")?;
    Ok(out.status.success())
}

/// `s` as a single-quoted PowerShell string: nothing inside is interpreted,
/// and a quote of its own is doubled (the typographic ones PowerShell also
/// takes for a quote included).
#[cfg(windows)]
fn powershell_quoted(s: &str) -> String {
    let mut out = String::from("'");
    for c in s.chars() {
        if matches!(c, '\'' | '\u{2018}'..='\u{201b}') {
            out.push(c);
        }
        out.push(c);
    }
    out.push('\'');
    out
}

/// The PowerShell that stops and deletes the service and deletes its folder,
/// run with administrator rights when the flow service's own program cannot
/// be trusted to do it. Every path in it is a quoted literal, the tools are
/// named by absolute path, and the folder is refused if it has become a link
/// since it was checked.
#[cfg(windows)]
fn by_hand(system: &std::path::Path, root: &std::path::Path) -> String {
    let net = powershell_quoted(&system.join("net.exe").display().to_string());
    let sc = powershell_quoted(&system.join("sc.exe").display().to_string());
    let root = powershell_quoted(&root.display().to_string());
    format!(
        "if ((Test-Path -LiteralPath {root}) -and \
         ((Get-Item -LiteralPath {root} -Force).Attributes -band \
         [IO.FileAttributes]::ReparsePoint)) {{ exit 3 }}; \
         & {net} stop {FLOW_SERVICE} /y; & {sc} delete {FLOW_SERVICE}; \
         if (Test-Path -LiteralPath {root}) {{ \
         Remove-Item -LiteralPath {root} -Recurse -Force }}"
    )
}

/// Run `exe` with `args` (each one argument, quoted as one) with
/// administrator rights and wait for it (one question).
#[cfg(windows)]
fn elevated(exe: &std::path::Path, args: &[String]) -> Result<()> {
    let arguments = args
        .iter()
        .map(|a| powershell_quoted(a))
        .collect::<Vec<_>>()
        .join(", ");
    let script = format!(
        "$p = Start-Process -FilePath {} -ArgumentList @({arguments}) -Verb RunAs -Wait \
         -PassThru; exit $p.ExitCode",
        powershell_quoted(&exe.display().to_string()),
    );
    let out = crate::system::tool_command("powershell")?
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .output()
        .context("asking for administrator rights")?;
    if out.status.success() {
        Ok(())
    } else {
        bail!(
            "the administrator step failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(windows)]
    use std::path::Path;

    #[cfg(windows)]
    #[test]
    fn the_fallback_names_the_service_and_the_folder_only() {
        let a = by_hand(
            Path::new(r"C:\Windows\System32"),
            Path::new(r"C:\Program Files\PhoeCord Flow"),
        );
        assert_eq!(
            a,
            "if ((Test-Path -LiteralPath 'C:\\Program Files\\PhoeCord Flow') -and \
             ((Get-Item -LiteralPath 'C:\\Program Files\\PhoeCord Flow' -Force).Attributes \
             -band [IO.FileAttributes]::ReparsePoint)) { exit 3 }; \
             & 'C:\\Windows\\System32\\net.exe' stop PhoeCordFlow /y; \
             & 'C:\\Windows\\System32\\sc.exe' delete PhoeCordFlow; \
             if (Test-Path -LiteralPath 'C:\\Program Files\\PhoeCord Flow') { \
             Remove-Item -LiteralPath 'C:\\Program Files\\PhoeCord Flow' -Recurse -Force }"
        );
        // A quote in a path stays inside its quoted literal.
        assert_eq!(powershell_quoted(r"C:\O'Brien\x"), r"'C:\O''Brien\x'");
    }
    #[test]
    fn fingerprints_are_read_from_each_stores_listing() {
        let thumb = "1a".repeat(20);
        let spaced = (0..20).map(|_| "1a").collect::<Vec<_>>().join(" ");
        assert_eq!(
            windows_thumbprints(&format!("Cert Hash(sha1): {spaced}\n")),
            [thumb]
        );
        // A SHA-256 line is not a thumbprint `certutil -delstore` names a certificate by.
        assert!(
            windows_thumbprints(&format!("Cert Hash(sha256): {}\n", "ab".repeat(32))).is_empty()
        );
        let hash = "cd".repeat(32);
        assert_eq!(
            macos_hashes(&format!(
                "SHA-1 hash: {}\nSHA-256 hash: {hash}\n",
                "ef".repeat(20)
            )),
            [hash]
        );
        let fp = "ab".repeat(32);
        let colon = (0..32).map(|_| "ab").collect::<Vec<_>>().join(":");
        assert_eq!(
            nss_fingerprint(&format!("Fingerprint (SHA-256):\n    {colon}\n")),
            Some(fp)
        );
        assert!(nss_lists(
            &format!("{CA_NAME}   CT,,C\nOther CA   CT,,C\n"),
            CA_NAME
        ));
        assert!(!nss_lists(&format!("{CA_NAME}2   CT,,C\n"), CA_NAME));
    }
}
