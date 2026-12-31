//! `DllMain` and the worker thread.
//!
//! `DllMain` runs under the loader lock, so it does the bare minimum: disable thread
//! notifications and, in the main client process only, start the worker with a raw
//! `CreateThread`. Electron child processes (`--type=` on the command line) load the DLL too, for
//! export forwarding, and then do nothing else. Everything else (log file, client version,
//! signatures, hooks) happens on the worker once the lock is released. What the worker installs
//! is the theme, the background picture, the settings section, the element rules and the access
//! gate; the loader reads `config.toml` itself and never touches the client's network traffic.

use crate::{log::Logger, signatures, version};
use std::{ffi::c_void, panic, time::Instant};
use windows_sys::{
    Win32::{
        Foundation::{CloseHandle, HMODULE, TRUE},
        System::{
            Environment::GetCommandLineW,
            LibraryLoader::{
                DisableThreadLibraryCalls, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
                GET_MODULE_HANDLE_EX_FLAG_PIN, GetModuleFileNameW, GetModuleHandleExW,
                GetModuleHandleW,
            },
            SystemServices::{DLL_PROCESS_ATTACH, DLL_PROCESS_DETACH},
            Threading::CreateThread,
        },
    },
    core::BOOL,
};

/// `DllMain`. Exported by name so the loader finds it; not part of the forwarded API.
///
/// # Safety
/// Called by the Windows loader only.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllMain(module: HMODULE, reason: u32, reserved: *mut c_void) -> BOOL {
    match reason {
        DLL_PROCESS_ATTACH => {
            // SAFETY: `module` is this DLL's handle; `worker` has the thread-start signature and
            // needs no argument. The thread handle is closed straight away (we never join).
            unsafe {
                DisableThreadLibraryCalls(module);
                // Only the main Phoenix process gets anything: an Electron client, a
                // child/helper, the updater and the crash handler load this DLL for its
                // forwarded exports and nothing else — no early hook, no worker, not
                // even the pin. The check is the exe's name and install folder
                // (`version::is_phoenix_host`) plus the child markers, read from the
                // module path and command line Windows already holds, so nothing here
                // touches the disk under the loader lock.
                if is_child() || !is_phoenix_host() {
                    return TRUE;
                }
                pin_module();
                // Gate-only (2.4.30): the access gate's hook and nothing else, for a build
                // PhoeCord was not checked on (`choice::ENV_GATE_ONLY`).
                let gate_only = crate::choice::gate_only_from_env();
                // `access_gate` (2.4.26): searches live (no signature table entry involved,
                // `hooks::access_gate`'s module doc); installed early so it is in before the
                // client's own sign-in path runs.
                #[cfg(target_arch = "x86_64")]
                crate::hooks::access_gate::early_install();
                // PhoeCord Portable (M8): Phoenix's token goes to the portable folder, not to the
                // PC's Credential Manager; only with `PHOECORD_PORTABLE_ROOT` set, first of all
                // so no read of the real store can come before it.
                #[cfg(target_arch = "x86_64")]
                crate::hooks::portable::early_install();
                // Animated backgrounds: the client's composition tree is noted as it is made.
                #[cfg(target_arch = "x86_64")]
                if !gate_only {
                    crate::backdrop::early_install();
                }
                let h = CreateThread(
                    std::ptr::null(),
                    0,
                    Some(worker),
                    std::ptr::null(),
                    0,
                    std::ptr::null_mut(),
                );
                if h.is_null() {
                    // Nothing else will ever run or log in this process: say so now, or the
                    // loader is silently absent. The early hooks above already do as much
                    // under the loader lock.
                    Logger::from_env().log(&format!(
                        "worker thread could not start ({}); the loader stays off",
                        std::io::Error::last_os_error()
                    ));
                } else {
                    CloseHandle(h);
                }
            }
        }
        // FreeLibrary (reserved == null), not process exit. `pin_module` keeps this image
        // mapped for the life of the process, so this is only reached when pinning failed;
        // then hooks point into the image and must be removed before it is unmapped. On
        // process exit nothing needs undoing.
        DLL_PROCESS_DETACH if reserved.is_null() => {
            #[cfg(target_arch = "x86_64")]
            crate::backdrop::uninstall();
            if let Ok(set) = crate::hook::global().try_lock() {
                let _ = set.uninstall_all();
            }
        }
        _ => {}
    }
    TRUE
}

/// Pins this DLL in the process: it is never unmapped, whatever `FreeLibrary` says.
///
/// Hooks, detours and the worker thread all point into this image, and removing every hook
/// from `DLL_PROCESS_DETACH` cannot be made safe: it runs under the loader lock, the hook set
/// may be locked by a thread that is itself waiting, and a thread may be inside a detour at
/// that moment. A pinned module makes the question moot; the image is a few MB of a process
/// that loaded it on purpose, and it goes away with the process.
fn pin_module() {
    let mut module: HMODULE = std::ptr::null_mut();
    // SAFETY: with FROM_ADDRESS the "name" is an address inside this DLL (`DllMain` itself);
    // PIN keeps the module mapped until the process ends. The handle it writes needs no
    // closing: a pinned module's reference is never released.
    unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_PIN | GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
            DllMain as *const u16,
            &mut module,
        );
    }
}

/// Whether this process is an Electron child (command line has `--type=`).
fn is_child() -> bool {
    // SAFETY: `GetCommandLineW` returns a pointer to the process's own NUL-terminated command
    // line, valid for the life of the process; it takes no locks, so it is fine under the loader
    // lock. The length is found by scanning to the terminator.
    let cmd = unsafe {
        let p = GetCommandLineW();
        if p.is_null() {
            return false;
        }
        let mut n = 0;
        while *p.add(n) != 0 {
            n += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p, n))
    };
    version::is_child_process(&cmd)
}

/// Whether this process is the main Phoenix executable (`version::is_phoenix_host` on the
/// host exe's own path). Read with `GetModuleFileNameW`, which takes no lock the loader
/// lock conflicts with and touches no disk, so it is safe in `DllMain`.
fn is_phoenix_host() -> bool {
    let mut buf = vec![0u16; 32768];
    // SAFETY: a null module handle is the host exe; `buf` is writable for its whole
    // length, which is what the call is told. The return is the length written, or the
    // buffer's length when the path did not fit (then it is not judged at all).
    let n = unsafe { GetModuleFileNameW(std::ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32) };
    if n == 0 || n as usize >= buf.len() {
        return false;
    }
    version::is_phoenix_host(&String::from_utf16_lossy(&buf[..n as usize]))
}

/// A path as the log may show it: its length and extension, never the path itself (it
/// holds the user's name and folders, and the log is what gets sent for support).
fn path_for_log(path: &std::path::Path) -> String {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().into_owned())
        .filter(|e| e.len() <= 8 && e.bytes().all(|b| b.is_ascii_alphanumeric()))
        .map_or_else(String::new, |e| format!(", .{e}"));
    format!("<path: {} chars{ext}>", path.as_os_str().len())
}

/// The launcher `phoecord launch` named in the environment, as a canonical absolute path
/// to a regular file; `None` when it named nothing usable. A relative path would be
/// resolved against whatever folder the client happens to stand in when a restart or a
/// pin starts it, and a folder or a device is never the launcher.
#[cfg(target_arch = "x86_64")]
fn launcher_from_env() -> Option<std::path::PathBuf> {
    let named = std::path::PathBuf::from(std::env::var_os(crate::choice::ENV_LAUNCHER)?);
    if !named.is_absolute() {
        return None;
    }
    let real = std::fs::canonicalize(&named).ok()?;
    // The verbatim prefix `canonicalize` adds is not one a shell pin command takes.
    let text = real.to_string_lossy();
    let plain = text
        .strip_prefix(r"\\?\UNC\")
        .map(|rest| format!(r"\\{rest}"))
        .or_else(|| text.strip_prefix(r"\\?\").map(str::to_owned));
    let real = plain.map_or(real, std::path::PathBuf::from);
    real.is_file().then_some(real)
}

/// Detects the build from the exe mapped in this process. `.text`'s hash is then taken from the
/// exe file on disk ([`version::file_text_hash`]) when it can be read, because another DLL loaded
/// before this worker runs (another injected mod) may have patched code in memory already.
///
/// Returns the build and the mapped image when its code differs from the file's, which is when
/// [`analyze`] finds functions in the file's bytes instead (see [`version::file_text`]).
fn detect(
    log: &Logger,
    exe: &std::path::Path,
) -> Result<(version::ClientVersion, Option<&'static [u8]>), String> {
    let image = mapped_image()?;
    let (mut v, hash) = version::detect_both(image, exe).map_err(|e| e.to_string())?;
    let mut patched = None;
    match hash {
        Ok(h) if h == v.text_hash => {}
        Ok(h) => {
            patched = Some(image);
            log.log(&format!(
                "in-memory .text differs from the exe file (sha256 {}): another DLL changed code \
                 before the loader; the build is identified by the file",
                v.text_hash
            ));
            v.text_hash = h;
        }
        Err(e) => log.log(&format!(
            "cannot hash .text of the exe file: {e}; using the in-memory hash"
        )),
    }
    Ok((v, patched))
}

/// The exe already mapped in this process.
fn mapped_image() -> Result<&'static [u8], String> {
    // SAFETY: a null module name returns the host exe's base, mapped for the life of the process.
    // The first page holds the PE headers (the loader maps whole pages); `SizeOfImage` bytes from
    // the base are the mapped image, and we read only the headers, `.text` and the version
    // resource, all of which are mapped.
    unsafe {
        let base = GetModuleHandleW(std::ptr::null()) as *const u8;
        if base.is_null() {
            return Err("cannot get host module handle".into());
        }
        let size = crate::pe::Pe::image_size(std::slice::from_raw_parts(base, 0x1000))
            .map_err(|e| e.to_string())?;
        if size == 0 || (base as usize).checked_add(size).is_none() {
            return Err("the host image has no usable size".into());
        }
        Ok(std::slice::from_raw_parts(base, size))
    }
}

/// The running build's `.text` hash, once [`analyze`] has identified it: what a hook
/// install failure or a panic is marked against ([`mark_failed`]).
static TEXT_HASH: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Marks this build failed in the launcher's check cache after `what` — a hook that was
/// attempted and failed to install, or a panic — and logs whether the mark was written.
/// Never for a locator miss, a skipped part or a client the hooks do not apply to
/// ([`crate::start::mark_launch_failed`]).
fn mark_failed(log: &Logger, what: &str) {
    let Some(hash) = TEXT_HASH.get() else {
        log.log(&format!(
            "{what}: the build is not identified yet, so it is not marked failed"
        ));
        return;
    };
    if crate::start::mark_launch_failed(hash) {
        log.log(&format!(
            "{what}: this build is marked failed; the next launch goes gate-only"
        ));
    } else {
        log.log(&format!(
            "{what}: not marked failed (no launcher check cache to mark)"
        ));
    }
}

unsafe extern "system" fn worker(_: *mut c_void) -> u32 {
    // A panic must never unwind into the client's process.
    if panic::catch_unwind(run).is_err() {
        mark_failed(&Logger::from_env(), "the loader worker panicked");
    }
    0
}

fn run() {
    // `DllMain` already turned every other host away; checked again here so no path
    // into the worker (a gate-only start included) can hook an Electron client, a
    // helper or another program that loaded the DLL.
    if !is_phoenix_host() {
        return;
    }
    let log = Logger::from_env();
    log.begin_session();
    // Portable mode (`phoecord_core::portable`): `phoecord launch` gave this client its folders.
    if let Some(root) = crate::portable_store::root_from_env() {
        log.log(&format!("portable: root {}", path_for_log(&root)));
    }
    #[cfg(target_arch = "x86_64")]
    crate::hooks::portable::report(&log);
    #[cfg(target_arch = "x86_64")]
    configure_restart(&log);
    #[cfg(target_arch = "x86_64")]
    configure_taskbar(&log);
    #[cfg(target_arch = "x86_64")]
    configure_access_gate(&log);
    // Logged here, not from inside `analyze`: `access_gate`'s search needs no signature table
    // entry, so its result must not depend on whether `analyze` can identify the build from one
    // (an unknown build is exactly the case worth seeing this hook's result on — and the one it
    // was live-verified on, module doc).
    #[cfg(target_arch = "x86_64")]
    report_access_gate(&log);
    crate::ui_check::start();
    if crate::choice::gate_only_from_env() {
        // Gate-only (2.4.30): the access gate, the message alerts it leaves held (#1096) and
        // Phoenix's own restart through `phoecord launch` (so the next start is gate-only too);
        // no other hook.
        log.log(&format!(
            "phoecord-loader {} gate-only: only the access gate and the message alerts are hooked",
            env!("CARGO_PKG_VERSION")
        ));
        #[cfg(target_arch = "x86_64")]
        gate_only_message_alerts(&log);
        return;
    }
    analyze(&log);
}

/// One log line when the running Phoenix is not the build `signatures/discord.json` supports
/// (2.4.22); the compiled-in manifest only, so the loader never reaches the network for it.
fn warn_unsupported(log: &Logger, installed: Option<&str>) {
    let manifest = crate::supported::Manifest::builtin();
    if let Some(line) = crate::supported::mismatch_line(installed, &manifest) {
        log.log(&line);
    }
}

/// Identifies the build, resolves signatures and installs what is left of the UI layer: the
/// theme, the background picture, the settings section and the element rules. Nothing here
/// touches the client's network traffic; the loader reads `config.toml` itself.
fn analyze(log: &Logger) {
    let exe = std::env::current_exe().unwrap_or_default();
    // Not a warning and then on with it: an Electron client or another program gets
    // no signature scan, no structural locators and no late access-gate hook. (The
    // early hooks were already kept out of it in `DllMain`; this is the worker's own
    // check, on the path as the OS reports it now.)
    if !version::is_phoenix_host(&exe.to_string_lossy()) {
        log.log(&format!(
            "phoecord-loader {}: not the main Phoenix executable ({}); the loader stays off",
            env!("CARGO_PKG_VERSION"),
            path_for_log(&exe)
        ));
        return;
    }
    log.log(&format!(
        "phoecord-loader {} started in the main Phoenix executable ({})",
        env!("CARGO_PKG_VERSION"),
        path_for_log(&exe)
    ));
    let started = Instant::now();
    let (v, patched_image) = match detect(log, &exe) {
        Ok(found) => found,
        Err(e) => {
            log.log(&format!("cannot identify client build: {e}"));
            return;
        }
    };
    let detect_ms = started.elapsed().as_millis() as u64;
    log.log(&format!(
        "client build: version {} .text sha256 {} (detected in {detect_ms} ms)",
        v.file_version.as_deref().unwrap_or("unknown"),
        v.text_hash,
    ));
    let _ = TEXT_HASH.set(v.text_hash.clone());
    if version::ClientKind::of(&exe.to_string_lossy(), v.file_version.as_deref())
        == version::ClientKind::Phoenix
    {
        warn_unsupported(log, v.file_version.as_deref());
    }

    // The compiled-in public tables, with a hot-fix folder on top when there is one (2.2.10).
    let dir = signatures::default_dir(phoecord_core::portable::local_app_data());
    let (set, errors) = signatures::SignatureSet::load_with_builtin(dir.as_deref());
    for (file, e) in errors {
        // The file's name only: the folder it sits in is the user's own path.
        let name = std::path::Path::new(&file)
            .file_name()
            .map_or_else(|| file.clone(), |n| n.to_string_lossy().into_owned());
        log.log(&format!("signature file {name} skipped: {e}"));
    }
    if let Some(dir) = dir.as_deref() {
        for line in signatures::SignatureSet::shrinking_hot_fixes(dir) {
            log.log(&line);
        }
    }
    // A build without a table still gets what the structural locators find (2.4.22): the theme
    // and the settings section; the hooks that need a table stay off.
    let (key, sigs): (&str, &[signatures::Signature]) = match set.select(&v) {
        Some(found) => found,
        None => {
            log.log(
                "unknown client build: no signature table; structural locators only, the hooks that need a table stay off",
            );
            ("none (structural locators only)", &[])
        }
    };

    // SAFETY: a null module name returns the handle of the host exe, which is mapped for the
    // life of the process; `.text` is readable memory of `text_len` bytes at `base + text_rva`
    // (the section's virtual size from the exe's own headers), checked against the image's
    // size before the slice is made.
    let text = unsafe {
        let base = GetModuleHandleW(std::ptr::null()) as *const u8;
        if base.is_null() {
            log.log("cannot get host module handle");
            return;
        }
        let (rva, len) = (v.text_rva as usize, v.text_len as usize);
        if rva == 0
            || len == 0
            || (base as usize).checked_add(rva).is_none()
            || rva
                .checked_add(len)
                .is_none_or(|end| end > image_len() as usize)
        {
            log.log(&format!(
                "cannot read .text: rva {rva:#x} + {len:#x} is outside the image"
            ));
            return;
        }
        std::slice::from_raw_parts(base.add(rva), len)
    };
    // Code another DLL patched in memory cannot be matched by its own bytes: they are looked
    // for in the file's `.text`, whose offsets are the same RVAs, and hooked in the running
    // code, on top of that patch.
    let pristine = patched_image.and_then(|image| match version::file_text(image, &exe) {
        Ok(t) => {
            log.log("functions are located in the exe file's .text; hooks go on the running code");
            Some(t)
        }
        Err(e) => {
            log.log(&format!(
                "cannot read .text of the exe file: {e}; locating in the patched memory, functions another DLL changed will not be found"
            ));
            None
        }
    });
    locate_structural(log, &v, pristine.as_deref());
    // The early access_gate hook's second chance (#1135): straight after the structural scan,
    // before anything else this worker installs, so a client stuck on the access screen leaves
    // it as early as the worker can make it.
    #[cfg(target_arch = "x86_64")]
    late_access_gate(log, &v);
    #[cfg(target_arch = "x86_64")]
    if version::ClientKind::of(&exe.to_string_lossy(), v.file_version.as_deref())
        == version::ClientKind::Phoenix
        && !crate::hooks::skip::skipped("patches")
    {
        install_message_alerts(
            log,
            match structural() {
                Some(s) => s.targets.alert_hold.clone(),
                None => Err("the structural locators did not run".into()),
            },
        );
    }
    // Before the theme, which gives the animated background its first job: without the frame
    // clear the layer's picture sits under opaque white (`backdrop::clear`).
    let frame_clear = version::ClientKind::of(&exe.to_string_lossy(), v.file_version.as_deref())
        == version::ClientKind::Phoenix
        && !crate::hooks::skip::skipped("patches")
        && install_frame_clear(log);
    // The theme's palette goes in as soon as the structural result names `ManaTheme` (#1160): it
    // needs nothing the signature table, the view wraps or the settings page find, and installed
    // after them (seconds later on 2.0.x) the client's own colours showed first. Its colour
    // remap and background picture follow at the old place ([`install_theme_late`]).
    let early_theme = (version::ClientKind::of(&exe.to_string_lossy(), v.file_version.as_deref())
        == version::ClientKind::Phoenix
        && !crate::hooks::skip::skipped("patches"))
    .then(|| install_theme_early(log))
    .flatten();
    let text = pristine.as_deref().unwrap_or(text);
    log.log(&format!("using signature table {key}"));
    let mut missed = 0;
    for (name, r) in signatures::resolve_all(sigs, text, v.text_rva) {
        match r {
            Ok(rva) => log.log(&format!("signature {name}: rva {rva:#x}")),
            Err(e) => {
                missed += 1;
                log.log(&format!("signature {name}: {e}; its feature stays off"));
            }
        }
    }
    let kind = version::ClientKind::of(&exe.to_string_lossy(), v.file_version.as_deref());
    let mut patched = frame_clear;
    if kind == version::ClientKind::Phoenix {
        use crate::hooks::skip::skipped;
        let patches = !skipped("patches");
        patched |= install_view_wraps(log, sigs, text, &v);
        if patches {
            patched |= install_settings_page(log, sigs, text, &v);
            patched |= install_theme_late(log, early_theme);
        }
        // The element ID recorder waits for `phoecord theme elements record on`; nothing is
        // hooked until then.
        // SAFETY: a null module name returns the host exe's base, mapped for the life of the
        // process.
        let base = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
        if base == 0 || image_len() == 0 {
            log.log("element ids, element rules and the icon pack: off (no host image)");
        } else {
            // The recorder and the rules are `native_hooks` modules: on a Windows build that is
            // not x86-64 they do not exist, and neither does anything for them to record.
            #[cfg(target_arch = "x86_64")]
            crate::hooks::element_ids::start(
                log,
                base,
                image_len() as usize,
                v.file_version.clone(),
            );
            #[cfg(target_arch = "x86_64")]
            crate::hooks::element_rules::start(log, base, image_len() as usize);
            crate::hooks::icon_pack::start(log, base);
        }
    } else {
        log.log("Electron client: the native UI hooks do not apply");
    }
    if patched {
        log.log("ui: on");
    } else if missed > 0 {
        log.log(&format!("ui: off ({missed} signature(s) did not match)"));
    } else {
        log.log("ui: off (signatures resolved, no UI hook installed)");
    }
}

/// `[phoenix] access_gate` for the early hook, read first thing: `false` leaves the client's
/// "no gate" or passes through (`hooks::access_gate`'s module doc). A missing or unreadable
/// config leaves the default, on.
#[cfg(target_arch = "x86_64")]
fn configure_access_gate(log: &Logger) {
    use phoecord_transport::config::{Config, Paths};
    let paths = Paths::resolve();
    if !paths.config.is_file() {
        return;
    }
    match Config::load(&paths.config) {
        Ok(cfg) => crate::hooks::access_gate::configure(cfg.phoenix.access_gate),
        Err(e) => log.log(&format!(
            "access_gate: the config ({}) not readable ({e:#}); on by default",
            path_for_log(&paths.config)
        )),
    }
}

/// Phoenix's own restart (Ctrl+R) through `phoecord launch` (`hooks::restart`), so the new process
/// gets the loader again. Only in a client a `phoecord launch` started and said where it is. In
/// portable mode the same detour gives the PC's programs their own folders back
/// (`hooks::portable_env`).
#[cfg(target_arch = "x86_64")]
fn configure_restart(log: &Logger) {
    let launcher = launcher_from_env();
    // No proxy transport any more: nothing of a proxy's is dropped from the relaunch.
    let proxy = false;
    let outside = crate::hooks::portable_env::from_env(proxy);
    if launcher.is_none() {
        log.log("restart: off (not started by phoecord launch)");
        if outside.is_none() {
            return;
        }
    }
    let pc = outside.as_ref().map(|o| o.describe());
    let installed = match crate::hook::global().lock() {
        Ok(mut set) => {
            let before = set.len();
            crate::hooks::restart::prepare(
                &mut set,
                launcher.clone(),
                proxy,
                outside,
                crate::log::default_log_path(),
            )
            .and_then(|()| set.install_since(before).map_err(|e| e.to_string()))
        }
        Err(_) => Err("hook set poisoned".into()),
    };
    match installed {
        Ok(()) => {
            if let Some(launcher) = launcher {
                log.log(&format!(
                    "restart: Phoenix's own restart goes through the launcher ({})",
                    path_for_log(&launcher)
                ));
            }
            if let Some(pc) = pc {
                log.log(&format!(
                    "portable: the browser and other programs of the PC start with its own folders ({pc})"
                ));
            }
        }
        Err(e) => {
            log.log(&format!("restart: off ({e})"));
            if pc.is_some() {
                log.log(&format!(
                    "portable: programs of the PC start with the portable folders ({e}): a link may open a second browser with a fresh profile"
                ));
            }
        }
    }
}

/// Pins made from the running Phoenix window start through `phoecord launch` (`taskbar`, #416).
/// Only in a client a `phoecord launch` started and said where it is.
#[cfg(target_arch = "x86_64")]
fn configure_taskbar(log: &Logger) {
    let Some(launcher) = launcher_from_env() else {
        return log.log("taskbar: off (not started by phoecord launch)");
    };
    #[cfg(windows)]
    crate::next_build::watch(launcher.clone(), |line| Logger::from_env().log(line));
    // The window may not exist yet: the thread waits for it and logs the result itself.
    crate::taskbar::start(launcher);
}

/// Logs what the early `access_gate` hook (2.4.26) did. There is no hashed-table re-check
/// afterwards: the hook's search is live (no `signatures/*.toml` entry to
/// compare against), so `early_install`'s own result, logged here, is the whole story.
#[cfg(target_arch = "x86_64")]
fn report_access_gate(log: &Logger) {
    let Some(status) = crate::hooks::access_gate::status() else {
        return;
    };
    log.log(&format!("access_gate: {status}"));
}

/// When the early `access_gate` hook stayed off (its live search missed, #1135), hooks the
/// reader at the rva the structural locator found instead (`hooks::access_gate::late_install`)
/// and logs which path did it. Nothing is logged when the early hook is already in: its own
/// line ([`report_access_gate`]) already said so.
#[cfg(target_arch = "x86_64")]
fn late_access_gate(log: &Logger, v: &version::ClientVersion) {
    let structural =
        match structural() {
            Some(s) => s.targets.access_gate.clone().and_then(|rva| {
                u32::try_from(rva).map_err(|_| format!("rva {rva:#x} does not fit"))
            }),
            None => Err("the structural locators did not run".into()),
        };
    // SAFETY: a null module name returns the host exe's base, mapped for the life of the process.
    let base = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
    if base == 0 {
        return log.log("access_gate: late hook off (cannot get the host module)");
    }
    let version = v.file_version.as_deref().unwrap_or("");
    if let Some(line) = crate::hooks::access_gate::late_install(base, version, structural) {
        log.log(&line);
    }
}

/// Lets message alerts through on an account the client holds them back for
/// (`hooks::message_alerts`, #1096). `hold` is where the client's function is; a build where it is
/// not found keeps the client's answer.
#[cfg(target_arch = "x86_64")]
fn install_message_alerts(log: &Logger, hold: Result<usize, String>) {
    use crate::hooks::{access_gate, message_alerts};
    if !access_gate::enabled() {
        return log.log("message_alerts: left as they are ([phoenix] access_gate = false)");
    }
    let rva = match hold {
        Ok(rva) => rva,
        Err(e) => return log.log(&format!("message_alerts: off (not found: {e})")),
    };
    // SAFETY: a null module name returns the host exe's base, mapped for the life of the process.
    let base = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
    if base == 0 {
        return log.log("message_alerts: off (cannot get the host module)");
    }
    let Some(target) = base.checked_add(rva).filter(|_| rva < image_len() as usize) else {
        return log.log(&format!(
            "message_alerts: off (rva {rva:#x} is outside the image)"
        ));
    };
    let installed = match crate::hook::global().lock() {
        // SAFETY: `target` is the unique match of the structural locator in this image: the
        // access module's function in the client's table of "are alerts held?" functions.
        Ok(mut set) => set.install_new(|set| unsafe { message_alerts::prepare(set, target) }),
        Err(_) => return log.log("message_alerts: off (hook set poisoned)"),
    };
    log.log(&match installed {
        Ok(()) => format!("message_alerts: hook in at rva {rva:#x}, held alerts are let through"),
        Err(e) => format!("message_alerts: off (rva {rva:#x}: {e})"),
    });
}

/// Lets what lies under the frame show while the animated background does
/// ([`crate::backdrop::clear`]), from the structural locator's frame drawing. Returns whether
/// it is in place. Without it the layer refuses to play at all, so a miss here is the whole
/// animated background off, and the log says why.
fn install_frame_clear(log: &Logger) -> bool {
    #[cfg(all(windows, target_arch = "x86_64"))]
    {
        if crate::backdrop::clear::ready() {
            return true;
        }
        let Some(found) = structural().map(|s| &s.targets.frame_draw) else {
            log.log("animated background: off (no structural locators on this build)");
            return false;
        };
        let draw = match found {
            Ok(rva) => *rva,
            Err(e) => {
                log.log(&format!("animated background: not on this build ({e})"));
                return false;
            }
        };
        // SAFETY: a null module name returns the host exe's base, mapped for the life of the
        // process.
        let base = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
        let Some(target) = base
            .checked_add(draw)
            .filter(|_| base != 0 && draw < image_len() as usize)
        else {
            log.log(&format!(
                "animated background: off (frame drawing rva {draw:#x} is outside the image)"
            ));
            return false;
        };
        let installed = match crate::hook::global().lock() {
            // SAFETY: the frame's drawing is the unique match of the structural locator in
            // this image, inside it by the check above.
            Ok(mut set) => set
                .install_new(|set| unsafe { crate::backdrop::clear::prepare(set, target) })
                .map_err(|e| e.to_string()),
            Err(_) => Err("hook set poisoned".into()),
        };
        if let Err(e) = &installed {
            log.log(&format!("animated background: not installed ({e})"));
            mark_failed(log, "the frame clear hook failed to install");
        }
        installed.is_ok()
    }
    #[cfg(not(all(windows, target_arch = "x86_64")))]
    {
        let _ = log;
        false
    }
}

/// [`install_message_alerts`] on a gate-only start: only this one locator runs, once per Discord
/// build and PhoeCord release (`%LOCALAPPDATA%\PhoeCord\alert-hold.json`), here on the loader's
/// own thread while the client starts.
#[cfg(target_arch = "x86_64")]
fn gate_only_message_alerts(log: &Logger) {
    if crate::hooks::skip::skipped("patches") || !crate::hooks::access_gate::enabled() {
        return log.log("message_alerts: left as they are (access_gate = false or PHOECORD_SKIP)");
    }
    let started = Instant::now();
    // SAFETY: a null module name returns the host exe's base, mapped for the life of the process;
    // `SizeOfImage` bytes from it are the mapped image, read through its own section table.
    let image = unsafe {
        let base = GetModuleHandleW(std::ptr::null()) as *const u8;
        if base.is_null() {
            return log.log("message_alerts: off (cannot get the host module)");
        }
        match crate::pe::Pe::image_size(std::slice::from_raw_parts(base, 0x1000)) {
            Ok(size) if size > 0 && (base as usize).checked_add(size).is_some() => {
                std::slice::from_raw_parts(base, size)
            }
            Ok(_) => return log.log("message_alerts: off (the host image has no usable size)"),
            Err(e) => return log.log(&format!("message_alerts: off ({e})")),
        }
    };
    let pe = match crate::pe::Pe::parse_mapped(image) {
        Ok(pe) => pe,
        Err(e) => return log.log(&format!("message_alerts: off ({e})")),
    };
    // The exe's own size and link time tell two builds of one version apart without hashing it.
    let build = format!(
        "{}+{:x}+{:x} {}",
        pe.file_version().unwrap_or_default(),
        image.len(),
        pe.timestamp,
        env!("CARGO_PKG_VERSION")
    );
    let cache = phoecord_core::portable::local_app_data().map(|dir| {
        std::path::PathBuf::from(dir)
            .join("PhoeCord")
            .join("alert-hold.json")
    });
    let found = crate::hooks::message_alerts::gate_only_rva(
        cache.as_deref(),
        &build,
        &|rva| crate::hooks::access_gate::code_in_memory(image.as_ptr() as usize, rva),
        || crate::structural::alert_hold(&pe, image.as_ptr() as usize),
    );
    if let Ok((_, cached)) = &found {
        log.log(&format!(
            "message_alerts: {} in {} ms",
            if *cached {
                "read from the cache"
            } else {
                "located"
            },
            started.elapsed().as_millis()
        ));
    }
    install_message_alerts(log, found.map(|(rva, _)| rva));
}

/// Builds whose remaining struct layouts the hooks were written against. 0.1.0.2498 moved the
/// switch row, the sidebar context and the settings page byte; those are adapted per build
/// (`switch::layout_for_build`, `settings_sidebar::captures_for_build`,
/// `settings_page::page_byte_for_build`).
const ADAPTED_LAYOUTS: &[&str] = &["0.1.0.2208"];

/// The gate of the hooks whose functions read other moved fields. Of the element builders the
/// settings surfaces use, none moved on 2498: `div`, `push_child`, `into_any_element`, `text`,
/// the style and group functions, the style layout, the click listener list (`+0x2e8`, group
/// `+0x3d0`) and the element id (`+0x390`) read the same displacements on both builds. What
/// moved is the text field (`element_input_new` `+0x5d8` to `+0x5e8`, `_value` `+0x78` to
/// `+0x98`, `_bar` several), so the settings page's text fields are on only where this gate
/// holds. `Err(why)` when `v`'s struct layouts are not the ones the hooks read.
fn layouts_adapted(v: &version::ClientVersion) -> Result<(), String> {
    match v.file_version.as_deref() {
        Some(f) if ADAPTED_LAYOUTS.contains(&f) => Ok(()),
        other => Err(format!(
            "layouts of build {} not adapted yet (2.5.1)",
            other.unwrap_or("unknown")
        )),
    }
}

/// The settings surface (page, sidebar, title, switch rows): it reads three layouts, each
/// known per build.
/// `Err(why)` when `v`'s build lacks one of them.
fn settings_adapted(v: &version::ClientVersion) -> Result<(), String> {
    let build = v.file_version.as_deref();
    let missing: Vec<&str> = [
        (
            crate::hooks::switch::layout_for_build(build).is_some(),
            "switch row",
        ),
        (
            crate::hooks::settings_page::page_byte_for_build(build).is_some(),
            "page byte",
        ),
        (
            crate::hooks::settings_sidebar::captures_for_build(build).is_some(),
            "sidebar captures",
        ),
    ]
    .into_iter()
    .filter_map(|(known, what)| (!known).then_some(what))
    .collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "settings layouts of build {} not known: {} (2.5.1)",
            build.unwrap_or("unknown"),
            missing.join(", ")
        ))
    }
}

/// The settings render and the switch row functions (2.3.3).
#[cfg(target_arch = "x86_64")]
fn find_settings_page(
    text: &[u8],
    v: &version::ClientVersion,
) -> Result<crate::locators::settings_page::SettingsPage, String> {
    settings_adapted(v)?;
    use crate::locators::{Image, Region};
    let image = Image {
        text: Region {
            rva: v.text_rva,
            bytes: text,
        },
        rdata: Region { rva: 0, bytes: &[] },
        functions: Vec::new(),
        image_base: 0,
    };
    crate::locators::settings_page::find(&image)
        .map(|f| f.value)
        .or_else(|aob| {
            // Discord 2.0.x: the masked AOBs miss; the structural locator finds the same functions
            // (equal to them on 0.1.0.2498).
            let fns = structural()
                .ok_or_else(|| aob.to_string())?
                .targets
                .settings_page
                .clone()
                .map_err(|why| format!("{aob}; structurally: {why}"))?;
            crate::locators::settings_page::SettingsPage::from_rvas(fns)
                .ok_or_else(|| format!("{aob}; structurally: an rva does not fit"))
        })
}

/// Whether the function at `address` (`rva` in the image) can be hooked: its entry in the running
/// process is what `text` has there, or a plain jump another DLL put there
/// ([`crate::hooks::patched_entry`]).
#[cfg(target_arch = "x86_64")]
fn check_entry(
    text: &[u8],
    text_rva: u32,
    address: usize,
    rva: u32,
    what: &str,
) -> Result<(), String> {
    use crate::hooks::abi::Memory;
    use crate::hooks::patched_entry::{ENTRY_LEN, Entry, classify, hex};
    let Some(at) = rva
        .checked_sub(text_rva)
        .map(|off| off as usize)
        .filter(|off| *off < text.len())
    else {
        return Err(format!(
            "{what}: rva {rva:#x} is outside .text (rva {text_rva:#x}, {:#x} bytes)",
            text.len()
        ));
    };
    let file = &text[at..][..text[at..].len().min(ENTRY_LEN)];
    let mut memory = [0u8; ENTRY_LEN];
    if !crate::hooks::ProcessMemory.read(address, &mut memory) {
        return Err(format!("{what}: its entry is not readable"));
    }
    match classify(&memory, file) {
        Entry::Intact => Ok(()),
        Entry::Jump => {
            Logger::from_env().log(&format!(
                "{what}: another DLL jumps out of its entry ({}); hooked on top of it",
                hex(&memory)
            ));
            Ok(())
        }
        Entry::Unknown => Err(format!(
            "{what}: its entry was changed by another DLL ({}, the file has {})",
            hex(&memory),
            hex(file)
        )),
    }
}

/// PhoeCord's section in the native settings (2.3.3, 2.3.24): the entries in the sidebar
/// (`crate::hooks::settings_sidebar`) and the pages they open (`crate::hooks::settings_page`),
/// both or neither. Not yet run on Phoenix (2.5.1).
fn install_settings_page(
    log: &Logger,
    sigs: &[signatures::Signature],
    text: &[u8],
    v: &version::ClientVersion,
) -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        use crate::hooks::{element, settings_page, settings_sidebar, settings_title, switch};
        let found = match find_settings_page(text, v) {
            Ok(f) => f,
            Err(e) => {
                log.log(&format!("settings page: off ({e})"));
                return false;
            }
        };
        let (base, checked) = host_validation_image(text);
        let scan = crate::hooks::found::Scan {
            sigs,
            text,
            text_rva: v.text_rva,
            image_len: image_len(),
            structural: structural(),
            build: v.file_version.as_deref().unwrap_or(""),
            image: checked.as_ref(),
            base,
        };
        // The page is text and switches: without the text element there is nothing to draw.
        // Without the sidebar's functions no page of PhoeCord's can be opened, and without the
        // click its buttons would do nothing: any of them missing turns the section off.
        let (builders, string, sidebar, clicks) = match scan.element_builders().and_then(|b| {
            Ok((
                b,
                scan.element_text()?,
                scan.settings_sidebar()?,
                scan.element_clicks()?,
            ))
        }) {
            Ok(all) => all,
            Err(e) => {
                log.log(&format!("settings page: off ({e})"));
                return false;
            }
        };
        if base == 0 || base.checked_add(u32::MAX as usize).is_none() {
            log.log("settings page: off (no host image)");
            return false;
        }
        let abs = |rva: u32| base + rva as usize;
        // Both hooks go on the running code; another DLL's patch at their entry is chained onto
        // when it is a plain jump, and anything else leaves the section off.
        // A list call (2.0.x) is checked as a `call [rip + slot]` by the scan and redirected,
        // not hooked at an entry.
        let list_call = sidebar.target.list == crate::hooks::found::SidebarList::Call;
        let entries = [
            Some(("user settings section render", found.render_rva)),
            (!list_call).then_some(("settings sidebar list", sidebar.rva)),
        ];
        for (what, rva) in entries.into_iter().flatten() {
            if let Err(e) = check_entry(text, v.text_rva, abs(rva), rva, what) {
                log.log(&format!("settings page: off ({e})"));
                return false;
            }
        }
        let build = v.file_version.as_deref();
        let (Some(switch_layout), Some(page_byte), Some(captures)) = (
            switch::layout_for_build(build),
            settings_page::page_byte_for_build(build),
            settings_sidebar::captures_for_build(build),
        ) else {
            log.log("settings page: off (no layouts for this build)");
            return false;
        };
        // SAFETY: each address is the unique match of that function's locator in this image.
        let (builders, switches) = unsafe {
            (
                element::Builders::at(
                    abs(builders.rva),
                    abs(builders.target.push_child_rva),
                    abs(builders.target.into_any_rva),
                )
                .with_text(abs(string.rva))
                .with_clicks(crate::hooks::click::Clicks::at(
                    abs(clicks.target.interactivity_rva),
                    abs(clicks.target.alloc_rva),
                )),
                switch::Switches::at(
                    abs(found.switch_row_rva),
                    abs(found.switch_label_rva),
                    abs(found.switch_into_any_rva),
                    switch_layout,
                ),
            )
        };
        // Layout and colours, apart: without them the page is a plain column that still works.
        let builders = match scan
            .element_styling()
            .and_then(|styling| Ok((styling, scan.element_layout()?)))
        {
            Ok((styling, _)) => {
                // SAFETY: each address is the unique match of that function's locator in this
                // image, and the style's layout was located in it.
                unsafe {
                    builders
                        .with_styling(element::Styling::at(
                            abs(styling.rva),
                            abs(styling.target.interactivity_rva),
                            abs(styling.target.default_style_rva),
                            abs(styling.target.alloc_rva),
                        ))
                        .with_layout()
                }
            }
            Err(e) => {
                log.log(&format!("settings page: unstyled ({e})"));
                builders
            }
        };
        let hook_log: crate::hooks::guard::LogFn =
            std::sync::Arc::new(|l: &str| Logger::from_env().log(l));
        let host = match crate::worker::settings_host_of_process() {
            Ok(host) => host,
            Err(e) => {
                log.log(&format!("settings page: off ({e})"));
                return false;
            }
        };
        // The client's text field, for the search and the text settings; without it they are
        // shown as text and the pages say they are read-only.
        // The text field's functions are the same on both checked builds apart from the size of the
        // search bar they build (`input::bar_len_for_build`); any other build stays read-only.
        let inputs = crate::hooks::input::bar_len_for_build(v.file_version.as_deref())
            .ok_or_else(|| "the search bar's size is not known on this build".to_owned())
            .and_then(|len| {
                scan.element_input()
                    .map(|input| (input, len))
                    .map_err(|e| e.to_string())
            });
        let builders = match inputs {
            // SAFETY: each address is the unique match of that function's locator in this image.
            Ok((input, bar_len)) => builders.with_inputs(unsafe {
                crate::hooks::input::Inputs::at(
                    abs(input.rva),
                    abs(input.target.bar_rva),
                    abs(input.target.into_any_rva),
                    abs(input.target.read_rva),
                    abs(input.target.value_rva),
                    abs(input.target.dealloc_rva),
                    bar_len,
                )
                .with_area(crate::worker::text_area(log, &abs))
            }),
            Err(e) => {
                log.log(&format!("settings page: no text fields ({e})"));
                builders
            }
        };
        // The client's icons for the pages' buttons; without them, a glyph.
        let builders = match crate::worker::located_icons(base) {
            Ok(icons) => builders.with_icons(icons),
            Err(e) => {
                log.log(&format!("settings page: no icons, glyphs only ({e})"));
                builders
            }
        };
        // Asking for frames lets a page's modal see Escape and notice the settings closed; the
        // notify function it sets up redraws the page after a click (0.9.3).
        let frames = match scan.frame_requests() {
            // SAFETY: each address is the unique match of that function's locator in this image.
            Ok(found) => Some(unsafe {
                crate::hooks::frames::Frames::at(
                    abs(found.rva),
                    abs(found.target.notify_rva),
                    found.target.callbacks,
                )
            }),
            Err(e) => {
                log.log(&format!(
                    "settings page: no frame requests ({e}): a click redraws only through the client"
                ));
                None
            }
        };
        let transitions =
            std::sync::Mutex::new(crate::ui::transitions::Transitions::new(frames.is_some()));
        // The modal joins the client's dismiss stack, so Escape closes it alone.
        let dismiss = match scan.dismiss_stack() {
            // SAFETY: each address is the unique match of its signature in this image.
            Ok((build, register)) => unsafe {
                crate::hooks::dismiss::Dismiss::at(
                    &crate::hooks::ProcessMemory,
                    abs(build),
                    abs(register),
                    settings_page::on_dismiss,
                )
            },
            Err(e) => {
                log.log(&format!("settings page: no dismiss stack ({e})"));
                None
            }
        };
        log.log(&format!(
            "settings page: dismiss stack {}",
            if dismiss.is_some() { "on" } else { "off" }
        ));
        let page = settings_page::Page {
            fields: std::sync::Mutex::default(),
            builders,
            switches,
            host: host.clone(),
            frames,
            escape: crate::hooks::dismiss::escape_down,
            dismiss,
            viewport: crate::hooks::dismiss::client_height,
            transitions,
        };
        // SAFETY: each address is the unique match of its signature in this image, and the
        // vtable is the one the row builder loads.
        let rows = unsafe {
            let function = |rva: u32| std::mem::transmute::<usize, element::Two>(abs(rva));
            settings_sidebar::Sidebar::new(
                &crate::hooks::ProcessMemory,
                settings_sidebar::Functions {
                    row: std::mem::transmute::<usize, settings_sidebar::RowFn>(abs(sidebar
                        .target
                        .row_rva)),
                    push: function(sidebar.target.push_rva),
                    push_grows: sidebar.target.push_grows,
                    clone_context: sidebar.target.clone_context_rva.map(function),
                    clone_weak: function(sidebar.target.clone_weak_rva),
                },
                abs(sidebar.target.row_vtable_rva),
                captures,
            )
        };
        let rows = match rows {
            Ok(rows) => rows,
            Err(e) => {
                log.log(&format!("settings page: off (sidebar: {e:?})"));
                return false;
            }
        };
        // The pane's title is a nicety: without it the header says "Developer" and the section
        // still works, so a miss logs its own line and nothing else.
        let title = scan.settings_title();
        let installed = match crate::hook::global().lock() {
            // SAFETY: the render, the list's function and every other function are unique matches
            // of their locators in this image.
            Ok(mut set) => unsafe {
                let before = set.len();
                use crate::hooks::diag::{self, Mode};
                for (name, mode) in [("sidebar", diag::sidebar()), ("render", diag::render())] {
                    if mode != Mode::On {
                        log.log(&format!("settings page: diagnostic, {name} hook {mode:?}"));
                    }
                }
                let render = if diag::render() == Mode::Off {
                    Ok(())
                } else {
                    settings_page::prepare(
                        &mut set,
                        abs(found.render_rva),
                        page_byte,
                        page,
                        hook_log.clone(),
                    )
                };
                let titled = match title {
                    Ok(t)
                        if check_entry(text, v.text_rva, abs(t.rva), t.rva, "settings header")
                            .and(check_entry(
                                text,
                                v.text_rva,
                                abs(t.target.title_rva),
                                t.target.title_rva,
                                "page title",
                            ))
                            .map_err(|e| log.log(&format!("settings title: off ({e})")))
                            .is_ok() =>
                    {
                        settings_title::prepare(
                            &mut set,
                            abs(t.rva),
                            abs(t.target.title_rva),
                            host.clone(),
                            hook_log.clone(),
                        )
                    }
                    Ok(_) => Ok(()),
                    Err(e) => {
                        log.log(&format!("settings title: off ({e})"));
                        Ok(())
                    }
                };
                let placed = render
                    .and(titled)
                    .and_then(|()| {
                        if diag::sidebar() == Mode::Off {
                            return Ok(());
                        }
                        if list_call {
                            settings_sidebar::prepare_list_call(rows, host, hook_log)
                        } else {
                            settings_sidebar::prepare(
                                &mut set,
                                abs(sidebar.rva),
                                rows,
                                host,
                                hook_log,
                            )
                        }
                    })
                    .and_then(|()| set.install_since(before))
                    // The list call is patched last, once the page it opens is hooked.
                    .and_then(|()| {
                        if list_call && diag::sidebar() != Mode::Off {
                            log.log(&format!(
                                "settings sidebar: list caught at the render's call (rva {:#x}), \
                                 the build inlines the list's function",
                                sidebar.rva
                            ));
                            settings_sidebar::redirect_list_call(abs(sidebar.rva))
                        } else {
                            Ok(())
                        }
                    });
                if placed.is_err() {
                    // Also what a prepare that failed half way added.
                    let _ = set.roll_back(before);
                }
                placed
            },
            Err(_) => {
                log.log("settings page: off (hook set poisoned)");
                return false;
            }
        };
        match installed {
            Ok(()) => {
                log.log("settings page: hooked (sidebar section, not yet live-tested)");
                log.log(&format!(
                    "settings page: carrier page {} ({} or `settings_carrier` under [phoenix] overrides it)",
                    crate::hooks::settings_sidebar::carrier(),
                    crate::hooks::settings_sidebar::CARRIER_VAR
                ));
                true
            }
            Err(e) => {
                log.log(&format!("settings page: not installed ({e})"));
                mark_failed(log, "the settings page hooks failed to install");
                false
            }
        }
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        let _ = (log, sigs, text, v);
        false
    }
}

/// What [`install_theme_early`] leaves for [`install_theme_late`].
#[cfg_attr(not(all(windows, target_arch = "x86_64")), allow(dead_code))]
struct EarlyTheme {
    #[cfg(all(windows, target_arch = "x86_64"))]
    path: std::path::PathBuf,
    #[cfg(all(windows, target_arch = "x86_64"))]
    config: std::path::PathBuf,
    #[cfg(all(windows, target_arch = "x86_64"))]
    theme: crate::theme::Theme,
    /// The palette hook is in.
    palette: bool,
}

/// The theme hook (2.3.1, from the client's start since 2.4.20), first half: [`install_palette`]
/// themes the client with `theme.toml` next to `config.toml` (the file the themes picker writes,
/// 2.3.22). Run straight after the structural locators (#1160), before the signature table, the
/// view wraps and the settings page: the palette hook needs only the structural `ManaTheme` (or,
/// on 0.1.0.2208, the palette accessor's own locator), so a theme picked before the start is in
/// before the client's first frame instead of after the view wraps (about 4 s later on 2.0.x
/// without a table). The detour goes on even when there is no `theme.toml` at start
/// ([`crate::theme::Theme::at_start`]): with nothing to paint a call costs one lock and one
/// check, and the very first pick then applies live too. A locator miss or a refused target
/// turns off only this hook. `None` when the theme is off altogether (logged).
fn install_theme_early(log: &Logger) -> Option<EarlyTheme> {
    #[cfg(all(windows, target_arch = "x86_64"))]
    {
        use crate::hooks::theme::ID;
        use phoecord_transport::config::Paths;
        let started = Instant::now();
        let paths = Paths::resolve();
        // The release has no `themes/` folder: the loader writes its own copies on a first run
        // (ruling, 2026-12-01).
        if let Err(e) = crate::ui::themes::seed(&paths.data.join("themes")) {
            log.log(&format!("{ID}: shipped themes not written ({e})"));
        }
        let path = crate::theme::user_theme_path(&paths.config);
        // Shipped themes the user never edited get PhoeCord's newer text.
        crate::ui::themes::refresh_logged(&paths.data.join("themes"), &path, &mut |m| {
            log.log(&format!("{ID}: {m}"))
        });
        // The theme of the hour, when the schedule is on.
        let path = crate::ui::theme_schedule::path_at_start(
            &paths.config,
            &paths.data.join("themes"),
            // The line names the scheduled theme's full path; only its length is logged.
            &mut |m| {
                log.log(&format!(
                    "theme schedule: a scheduled theme at start (line {} chars)",
                    m.chars().count()
                ))
            },
        );
        let (theme, problems) = crate::theme::Theme::at_start(&path);
        for p in problems {
            log.log(&format!(
                "{ID}: the theme file ({}): {}: {}",
                path_for_log(&path),
                p.key,
                p.reason
            ));
        }
        if !path.is_file() {
            log.log(&format!(
                "{ID}: no theme file ({}) yet; the client keeps its own colours until a theme is picked",
                path_for_log(&path)
            ));
        } else if theme.colors.is_empty() {
            log.log(&format!(
                "{ID}: the theme file ({}) sets no palette token yet; the client keeps its own colours",
                path_for_log(&path)
            ));
        }
        let palette = match theme_image() {
            Ok((base, image)) => install_palette(log, &image, base, &theme),
            Err(e) => {
                log.log(&format!("{ID}: off ({e})"));
                return None;
            }
        };
        log.log(&format!(
            "{ID}: palette {} early, in {} ms (before the view wraps)",
            if palette { "on" } else { "off" },
            started.elapsed().as_millis()
        ));
        Some(EarlyTheme {
            path,
            config: paths.config,
            theme,
            palette,
        })
    }
    #[cfg(not(all(windows, target_arch = "x86_64")))]
    {
        let _ = log;
        None
    }
}

/// The client's base and its [`crate::locators::Image`], for the theme's locators.
#[cfg(all(windows, target_arch = "x86_64"))]
fn theme_image() -> Result<(usize, crate::locators::Image<'static>), String> {
    // SAFETY: a null module name returns the host exe's base, mapped for `image_len()` bytes
    // for the life of the process.
    let base = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
    let len = image_len() as usize;
    if base == 0 || len == 0 || base.checked_add(len).is_none() {
        return Err("cannot read the client image".into());
    }
    // SAFETY: as above; the image is only read, and stays mapped for the life of the process.
    let bytes: &'static [u8] = unsafe { std::slice::from_raw_parts(base as *const u8, len) };
    let pe = crate::pe::Pe::parse_mapped(bytes).map_err(|e| e.to_string())?;
    let image =
        crate::locators::Image::from_pe(&pe).ok_or_else(|| "no .text section".to_string())?;
    Ok((base, image))
}

/// The theme hook's second half, at its place after the view wraps: the `[remap]` hook
/// ([`install_colour_remap`]), the background picture (whose surface the view wraps add) and a
/// thread that reads `theme.toml` again every `theme::POLL_INTERVAL`, so an edit or a pick
/// applies without a restart (an emptied or removed file gives the client its own colours back).
/// `early` is what [`install_theme_early`] did; `None` keeps the theme off.
fn install_theme_late(log: &Logger, early: Option<EarlyTheme>) -> bool {
    let Some(early) = early else {
        return false;
    };
    #[cfg(all(windows, target_arch = "x86_64"))]
    {
        use crate::hooks::theme::ID;
        let EarlyTheme {
            path,
            config,
            theme,
            palette,
        } = early;
        let remap = match theme_image() {
            Ok((base, image)) => install_colour_remap(log, &image, base, &theme),
            Err(e) => {
                log.log(&format!("{ID}: remap off ({e})"));
                false
            }
        };
        // Nothing is on the screen of it yet. The live reload starts anyway, whether or not
        // a theme hook went in: `BACKGROUND_ON` is only set once the background hook first
        // runs, and the schedule, the icon pack, the quick CSS and the element rules follow
        // the files with every theme hook off. Starting it twice is a no-op.
        let look = crate::backdrop::start(&config, theme.background.as_ref(), log);
        crate::worker::apply_background(&theme, look.covers, log);
        crate::worker::watch_theme(path, config, theme);
        palette || remap
    }
    #[cfg(not(all(windows, target_arch = "x86_64")))]
    {
        let _ = log;
        early.palette
    }
}

/// The palette hook of [`install_theme_early`]: the theme from the client's start (2.4.20), a detour on
/// `App::set_global::<ManaTheme>` and a flush in the overlay render, found by the structural
/// locators; when they miss or their targets refuse, the palette accessor's detour of 2.3.1,
/// found by its AOB (0.1.0.2208 only).
#[cfg(all(windows, target_arch = "x86_64"))]
fn install_palette(
    log: &Logger,
    image: &crate::locators::Image<'_>,
    base: usize,
    theme: &crate::theme::Theme,
) -> bool {
    use crate::hooks::theme::ID;
    match structural().map(|s| &s.targets) {
        Some(t) => match &t.mana_theme {
            Ok(found) => {
                if crate::worker::install_mana_theme(log, base, found, &t.overlay_render, theme) {
                    return true;
                }
            }
            Err(e) => log.log(&format!("{ID}: structural locator missed ({e})")),
        },
        None => log.log(&format!("{ID}: no structural locators on this build")),
    }
    log.log(&format!("{ID}: falling back to the palette accessor"));
    install_palette_accessor(log, image, base, theme)
}

/// The palette accessor's detour (2.3.1), the fallback of [`install_palette`].
#[cfg(all(windows, target_arch = "x86_64"))]
fn install_palette_accessor(
    log: &Logger,
    image: &crate::locators::Image<'_>,
    base: usize,
    theme: &crate::theme::Theme,
) -> bool {
    use crate::hooks::theme::{ID, prepare};
    let rva = match crate::locators::theme::find(image) {
        Ok(f) => f.value.accessor_rva,
        Err(e) => {
            log.log(&format!("{ID}: off ({e})"));
            return false;
        }
    };
    let Some(target) = base
        .checked_add(rva as usize)
        .filter(|_| base != 0 && rva < image_len())
    else {
        log.log(&format!("{ID}: off (rva {rva:#x} is outside the image)"));
        return false;
    };
    let hook_log: crate::hooks::guard::LogFn =
        std::sync::Arc::new(|l: &str| Logger::from_env().log(l));
    let installed = match crate::hook::global().lock() {
        // SAFETY: the target is the unique match of the accessor's locator in this image.
        Ok(mut set) => set.install_new(|set| unsafe { prepare(set, target, theme, hook_log) }),
        Err(_) => {
            log.log(&format!("{ID}: off (hook set poisoned)"));
            return false;
        }
    };
    match installed {
        Ok(()) => {
            log.log(&format!(
                "{ID}: a theme (name {} chars) on the palette accessor",
                theme.name.chars().count()
            ));
            true
        }
        Err(e) => {
            log.log(&format!("{ID}: not installed ({e})"));
            mark_failed(log, "the palette accessor hook failed to install");
            false
        }
    }
}

/// The `[remap]` hook of [`install_theme_late`] (3.1.4): a detour on every copy of the client's colour
/// builder. Goes on with an empty table too (one atomic load per colour), so a `[remap]` added
/// later applies live. A locator miss or a refused target turns off only this hook.
#[cfg(all(windows, target_arch = "x86_64"))]
fn install_colour_remap(
    log: &Logger,
    image: &crate::locators::Image<'_>,
    base: usize,
    theme: &crate::theme::Theme,
) -> bool {
    use crate::hooks::colour_remap::{ID, prepare, set_remap};
    let found = match crate::locators::colour::find(image) {
        Ok(f) => f.value,
        Err(e) => {
            log.log(&format!("{ID}: off ({e})"));
            return false;
        }
    };
    set_remap(&theme.remap);
    for (rva, layout) in found.rvas.iter().zip(&found.layouts) {
        if layout.is_none() {
            log.log(&format!(
                "{ID}: copy at {rva:#x} left alone (its colour layout is not known)"
            ));
        }
    }
    let targets: Vec<(usize, crate::locators::colour::Layout)> = found
        .rvas
        .iter()
        .zip(&found.layouts)
        .filter_map(|(&rva, layout)| {
            let layout = (*layout)?;
            let target = base
                .checked_add(rva as usize)
                .filter(|_| base != 0 && rva < image_len())?;
            Some((target, layout))
        })
        .collect();
    if targets.is_empty() {
        log.log(&format!("{ID}: off (no usable colour builder copy)"));
        return false;
    }
    let installed = match crate::hook::global().lock() {
        // SAFETY: every target is a match of the builder's locator in this image (each starts a
        // function and calls a helper in .text), with the layout told from that helper.
        Ok(mut set) => set.install_new(|set| unsafe { prepare(set, &targets) }),
        Err(_) => {
            log.log(&format!("{ID}: off (hook set poisoned)"));
            return false;
        }
    };
    match installed {
        Ok(()) => {
            log.log(&format!(
                "{ID}: on {} cop{} of the colour builder, {} entr{}",
                targets.len(),
                if targets.len() == 1 { "y" } else { "ies" },
                theme.remap.len(),
                if theme.remap.len() == 1 { "y" } else { "ies" }
            ));
            true
        }
        Err(e) => {
            log.log(&format!("{ID}: not installed ({e})"));
            mark_failed(log, "the colour remap hooks failed to install");
            false
        }
    }
}

/// The view-render wrap: the background picture's surface and the element builders the theme's
/// rules are made with, on the root view's render. Returns whether at least one is on.
fn install_view_wraps(
    log: &Logger,
    sigs: &[signatures::Signature],
    text: &[u8],
    v: &version::ClientVersion,
) -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        let all = layouts_adapted(v);
        let settings = settings_adapted(v);
        if let (Err(e), Err(_)) = (&all, &settings) {
            log.log(&format!("view wrap: off ({e})"));
            return false;
        }
        let (base, checked) = host_validation_image(text);
        let scan = crate::hooks::found::Scan {
            sigs,
            text,
            text_rva: v.text_rva,
            image_len: image_len(),
            structural: structural(),
            build: v.file_version.as_deref().unwrap_or(""),
            image: checked.as_ref(),
            base,
        };
        if base == 0 || base.checked_add(u32::MAX as usize).is_none() {
            log.log("view wrap: off (no host image)");
            return false;
        }
        let mut hooks = crate::hooks::view_wrap::ViewHooks::new();
        // The picture is the innermost layer.
        crate::worker::background_surface(&mut hooks, &scan, base, log);
        crate::worker::element_builders_surface(&scan, base, log);
        if hooks.is_empty() {
            return false;
        }
        let Ok(mut set) = crate::hook::global().lock() else {
            log.log("view wrap: off (hook set poisoned)");
            return false;
        };
        let before = set.len();
        let locate = |view| {
            scan.view_render(view)
                .map_err(|e| e.to_string())
                .and_then(|found| {
                    base.checked_add(found.rva as usize)
                        .filter(|_| found.rva < image_len())
                        .ok_or_else(|| format!("rva {:#x} is outside the image", found.rva))
                })
        };
        let hook_log: crate::hooks::guard::LogFn =
            std::sync::Arc::new(|l: &str| Logger::from_env().log(l));
        let skip = std::env::var(crate::hooks::skip::VAR).unwrap_or_default();
        if !skip.is_empty() {
            log.log(&format!(
                "{}: leaving out {} named part(s) ({} chars)",
                crate::hooks::skip::VAR,
                skip.split(',').filter(|n| !n.trim().is_empty()).count(),
                skip.len()
            ));
        }
        hooks.skip(|view| crate::hooks::skip::names(&skip, view.signature()));
        // SAFETY: each address is the unique match of that view's render locator in this image.
        let results =
            unsafe { crate::hooks::view_wrap::prepare(&mut set, hooks, locate, &hook_log) };
        let mut on = Vec::new();
        for (view, result) in results {
            match result {
                Ok(()) => on.push(view.signature()),
                Err(e) => log.log(&format!("view wrap: {} off ({e})", view.signature())),
            }
        }
        if on.is_empty() {
            let _ = set.roll_back(before);
            return false;
        }
        match set.install_since(before) {
            Ok(()) => {
                log.log(&format!("view wrap: on ({})", on.join(", ")));
                true
            }
            Err(e) => {
                log.log(&format!("view wrap: not installed ({e})"));
                mark_failed(log, "the view wrap hooks failed to install");
                false
            }
        }
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        let _ = (log, sigs, text, v);
        false
    }
}

/// What the structural locators found on the running build (2.4.22), once [`locate_structural`]
/// ran; every [`crate::hooks::found::Scan`] of this process asks it first.
fn structural() -> Option<&'static crate::structural::Structural> {
    crate::structural::current()
}

/// Runs the structural locators on the mapped exe (its `.text` replaced by `pristine`, the
/// file's, when another DLL patched the running code), or reads what they found on this build
/// from `%LOCALAPPDATA%\PhoeCord\locators.json`, and logs each target.
fn locate_structural(log: &Logger, v: &version::ClientVersion, pristine: Option<&[u8]>) {
    if crate::structural::current().is_some() {
        return;
    }
    let started = Instant::now();
    // SAFETY: a null module name returns the host exe's base, mapped for the life of the
    // process; `SizeOfImage` bytes from it are the mapped image. Only the readable sections are
    // read, through the headers' own section table.
    let image = unsafe {
        let base = GetModuleHandleW(std::ptr::null()) as *const u8;
        if base.is_null() {
            return log.log("structural locators: cannot get the host module");
        }
        let Ok(size) = crate::pe::Pe::image_size(std::slice::from_raw_parts(base, 0x1000)) else {
            return log.log("structural locators: cannot read the image size");
        };
        if size == 0 || (base as usize).checked_add(size).is_none() {
            return log.log("structural locators: the host image has no usable size");
        }
        std::slice::from_raw_parts(base, size)
    };
    let Ok(pe) = crate::pe::Pe::parse_mapped(image) else {
        return log.log("structural locators: cannot parse the mapped exe");
    };
    let cache = crate::structural::Cache::default_path(phoecord_core::portable::local_app_data());
    // The fingerprint is read where the locators read (#1160): the file's `.text` when another
    // DLL patched the running code, else the mapped image.
    let probes = crate::structural::pe_probes(&pe, pristine);
    let found = crate::structural::cached_checked(
        cache.as_deref(),
        &crate::structural::build_key(v),
        &probes,
        || crate::structural::locate(&pe, image.as_ptr() as usize, pristine),
    );
    let Some((targets, source)) = found else {
        return log
            .log("structural locators: not an x86-64 exe with a function table; signatures only");
    };
    let cached = source == crate::structural::Source::Cached;
    log.log(&match &source {
        crate::structural::Source::Cached => "structural cache: hit".to_string(),
        crate::structural::Source::Located { lookup } => format!("structural cache: {lookup}"),
    });
    log.log(&format!(
        "structural locators: {} in {} ms (source {}, PhoeCord {})",
        if cached { "read from the cache" } else { "ran" },
        started.elapsed().as_millis(),
        phoecord_sigs::SOURCE,
        crate::structural::PHOECORD
    ));
    let s = crate::structural::Structural { targets };
    for line in s.report() {
        log.log(&line);
    }
    crate::structural::set_current(s, v.file_version.as_deref().unwrap_or(""));
}

/// The host exe's base and the image a located result is checked against before a hook
/// takes it ([`crate::hooks::found::Scan::image`]): the mapped sections at the running
/// base, with `.text` as `text` (the file's bytes where another DLL patched the running
/// code, as the locators read them). No image is a miss for every name, never a pass.
fn host_validation_image<'a>(text: &'a [u8]) -> (usize, Option<phoecord_sigs::image::Image<'a>>) {
    // SAFETY: a null module name returns the host exe's base, mapped for the life of the
    // process; `SizeOfImage` bytes from it are the mapped image.
    let (base, image) = unsafe {
        let base = GetModuleHandleW(std::ptr::null()) as *const u8;
        if base.is_null() {
            return (0, None);
        }
        let size = image_len() as usize;
        if size == 0 || (base as usize).checked_add(size).is_none() {
            return (base as usize, None);
        }
        (base as usize, std::slice::from_raw_parts(base, size))
    };
    let checked = crate::pe::Pe::parse_mapped(image)
        .ok()
        .and_then(|pe| crate::structural::validation_image(&pe, base, Some(text)));
    (base, checked)
}

/// `SizeOfImage` of the host exe, 0 when unreadable (every locator then fails as out of image).
pub(crate) fn image_len() -> u32 {
    // SAFETY: a null module name returns the host exe's base, mapped for the life of the process;
    // its first page holds the PE headers.
    unsafe {
        let base = GetModuleHandleW(std::ptr::null()) as *const u8;
        if base.is_null() {
            return 0;
        }
        crate::pe::Pe::image_size(std::slice::from_raw_parts(base, 0x1000))
            .map_or(0, |n| u32::try_from(n).unwrap_or(0))
    }
}

#[cfg(test)]
mod layout_gate_tests {
    use super::*;

    fn with(f: Option<&str>) -> version::ClientVersion {
        version::ClientVersion {
            file_version: f.map(str::to_string),
            text_hash: String::new(),
            text_rva: 0,
            text_len: 0,
        }
    }
    fn at(f: &str) -> version::ClientVersion {
        with(Some(f))
    }

    #[test]
    fn hooks_that_read_moved_layouts_stay_off_on_2498() {
        assert!(layouts_adapted(&at("0.1.0.2208")).is_ok());
        let e = layouts_adapted(&at("0.1.0.2498")).unwrap_err();
        assert!(e.contains("0.1.0.2498"), "{e}");
        assert!(layouts_adapted(&with(None)).is_err());
    }

    #[test]
    fn the_settings_area_is_on_for_both_checked_builds_and_off_for_others() {
        assert!(settings_adapted(&at("0.1.0.2208")).is_ok());
        assert!(settings_adapted(&at("0.1.0.2498")).is_ok());
        assert!(settings_adapted(&at("0.1.0.7")).is_err());
        assert!(settings_adapted(&with(None)).is_err());
    }
}
