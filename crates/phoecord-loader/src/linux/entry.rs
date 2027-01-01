//! The Linux loader's entry (task 3.4.3): an `.init_array` constructor and the worker thread.
//!
//! The dynamic linker runs every preloaded object's constructors before the program's `main`,
//! with the process single-threaded: the same moment as `DllMain` in a launcher-injected Phoenix.
//! The constructor ([`init`]) decides whether this process is the client ([`super::start`]) and
//! starts the worker; it does not log. The worker identifies the build, has the structural
//! locators run (or reads their cached result), logs what they found and installs the theme, the
//! background picture and the settings section. The loader reads `config.toml` itself; there is
//! no proxy to report to and the client's network traffic is never touched.
//!
//! Every step runs under `catch_unwind`; a failure is a log line and the client goes on as if the
//! loader were not there.

use super::{locate, running::Running, start};
use crate::log::Logger;
use std::time::Instant;

/// The constructor, in the shared object's `.init_array`.
#[used]
#[unsafe(link_section = ".init_array")]
static INIT: extern "C" fn() = init;

/// When the constructor ran, for the worker's first line.
static STARTED: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

/// The running build's `.text` hash, once the worker has identified it: what a hook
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

/// The process's arguments, from `/proc/self/cmdline` (glibc hands a constructor `argv` too, but
/// not every libc does).
fn args() -> Vec<String> {
    std::fs::read("/proc/self/cmdline")
        .map(|b| {
            b.split(|&c| c == 0)
                .filter(|a| !a.is_empty())
                .map(|a| String::from_utf8_lossy(a).into_owned())
                .collect()
        })
        .unwrap_or_default()
}

extern "C" fn init() {
    // A panic must never unwind into the dynamic linker.
    let _ = std::panic::catch_unwind(constructor);
}

fn constructor() {
    let exe = std::fs::read_link("/proc/self/exe").ok();
    let name = exe
        .as_deref()
        .and_then(std::path::Path::file_name)
        .and_then(|n| n.to_str());
    let gate_only = match start::decide(name, &args(), |k| std::env::var(k).ok()) {
        start::Start::Run { gate_only, .. } => gate_only,
        start::Start::StayOut(_) => return,
    };
    let _ = STARTED.set(Instant::now());
    if let Err(e) = std::thread::Builder::new()
        .name("phoecord-loader".into())
        .spawn(move || {
            if let Err(payload) = std::panic::catch_unwind(|| worker(gate_only)) {
                let why = crate::log::panic_reason(&*payload);
                mark_failed(
                    &Logger::from_env(),
                    &format!("the loader worker panicked: {why}"),
                );
            }
        })
    {
        // Nothing else will ever run or log in this process: say so now, or the loader is
        // silently absent.
        Logger::from_env().log(&format!(
            "worker thread could not start ({e}); the loader stays off"
        ));
    }
}

fn worker(gate_only: bool) {
    let log = Logger::from_env();
    log.begin_session();
    let exe = std::env::current_exe().unwrap_or_default();
    log.log(&format!(
        "phoecord-loader {} started in {} (Linux, LD_PRELOAD; constructor {} ms ago)",
        env!("CARGO_PKG_VERSION"),
        crate::log::path_for_log(&exe),
        STARTED.get().map_or(0, |t| t.elapsed().as_millis())
    ));
    if gate_only {
        log.log(
            "gate-only asked, ignored: the access gate here rides on the same structural scan \
             as everything else, not a separate early hook; a full start",
        );
    }
    analyze(&log);
}

/// Identifies the build, locates the targets and installs the theme, the background picture
/// and the settings section.
fn analyze(log: &Logger) {
    let running = match Running::read() {
        Ok(r) => r,
        Err(e) => {
            log.log(&format!("cannot read the client's image: {e}"));
            return;
        }
    };
    log.log(&format!(
        "image: {} loaded at {:#x}",
        crate::log::path_for_log(&running.exe),
        running.bias
    ));
    let started = Instant::now();
    let data = crate::log::data_dir_from_env();
    let cache = data.as_deref().map(locate::cache_path);
    let (v, targets, cached) = match locate::cached_or_located(cache.as_deref(), &running.exe) {
        Ok(found) => found,
        Err(e) => {
            log.log(&format!("cannot identify the client build: {e}"));
            return;
        }
    };
    let detect_ms = started.elapsed().as_millis() as u64;
    let build = v.file_version.clone().unwrap_or_else(|| "unknown".into());
    log.log(&format!(
        "client build: version {build} code sha256 {} (structural locators {} in {detect_ms} ms, \
         source {})",
        v.text_hash,
        if cached { "read from the cache" } else { "ran" },
        phoecord_sigs::SOURCE
    ));
    let _ = TEXT_HASH.set(v.text_hash.clone());
    if let Some(line) =
        crate::supported::mismatch_line(Some(&build), &crate::supported::Manifest::builtin())
    {
        log.log(&line);
    }
    let s = crate::structural::Structural { targets };
    for line in s.report() {
        log.log(&line);
    }
    let access = s.targets.clone();
    crate::structural::set_current(s, &build);
    patch_access(log, running.bias, &access);
    message_alerts(log, running.bias, &access);
    let (text_rva, text) = match running.code() {
        Ok(c) => c,
        Err(e) => {
            log.log(&format!("cannot read the client's code: {e}"));
            return;
        }
    };
    let checked = running.validation_image();
    let scan = crate::found::Scan {
        sigs: &[],
        text,
        text_rva,
        image_len: running.image_len(),
        structural: crate::structural::current(),
        build: &build,
        image: checked.as_ref(),
        base: running.bias,
    };
    if let Some(range) = running.image_range() {
        crate::hooks::set_image(range.clone());
        // The element ID recorder waits for `phoecord theme elements record on`.
        let len = range.len();
        crate::hooks::element_ids::start(log, running.bias, len, v.file_version.clone());
        crate::hooks::element_rules::start(log, running.bias, len);
        if !crate::hooks::skip::skipped("icon_pack") {
            crate::hooks::icon_pack::start(log, running.bias);
        }
    }
    let ui = install_ui(log, &scan, running.bias);
    log.log(if ui {
        "ui: on"
    } else {
        "ui: off (no on-screen hook went in)"
    });
}

/// Whether `[phoenix] access_gate` is on (the default when there is no readable config).
fn access_gate_enabled() -> bool {
    use phoecord_transport::config::{Config, Paths};
    let paths = Paths::resolve();
    if !paths.config.is_file() {
        return true;
    }
    Config::load(&paths.config).map_or(true, |c| c.phoenix.access_gate)
}

/// Carries Linux Phoenix's sign-in path past the access screen, the same screen craciu25yt hit on
/// Arch (#906; this crate assumed until now that Linux had none, which that report showed wrong).
/// As on macOS (P.89), not Windows: there is no early hook from the constructor here, so both
/// reads are patched once the structural scan has their RVAs:
///
/// - `ClientAccessGate`'s read to [`phoecord_sigs::locate::X86_NO_GATE`] (`mov al, 2; ret`), so the
///   path always sees "no gate";
/// - `client_access::enforced` to [`phoecord_sigs::locate::X86_RETURN_FALSE`] (`xor eax, eax;
///   ret`), so what asks it takes a gated account past the screen for one with access. The
///   message alerts' hold has that read inlined and is [`message_alerts`]'s.
///
/// Both are whole-function overwrites, not detours: each reads no argument and its result is all
/// its caller sees, so a self-contained constant is a complete stand-in. The sign-in path re-reads
/// the gate on every render, so a patch landing after the first render still flips the screen.
/// `[phoenix] access_gate = false` leaves both as they are.
fn patch_access(log: &Logger, base: usize, targets: &phoecord_sigs::targets::Targets) {
    use phoecord_sigs::locate::{X86_NO_GATE, X86_RETURN_FALSE};
    if !access_gate_enabled() {
        return log.log("access_gate: left as it is ([phoenix] access_gate = false)");
    }
    patch_const(
        log,
        "access_gate",
        "no gate",
        base,
        &targets.access_gate,
        &X86_NO_GATE,
    );
    patch_const(
        log,
        "access_enforced",
        "not enforced",
        base,
        &targets.access_enforced,
        &X86_RETURN_FALSE,
    );
}

/// Lets message alerts through on an account the client holds them back for
/// (`hooks::message_alerts`, #1096), as on Windows. `[phoenix] access_gate = false` leaves the
/// client's answer; so does a build where the hold is not found.
#[cfg(target_arch = "x86_64")]
fn message_alerts(log: &Logger, base: usize, targets: &phoecord_sigs::targets::Targets) {
    use crate::hooks::message_alerts;
    if !access_gate_enabled() || crate::hooks::skip::skipped("message_alerts") {
        return log.log("message_alerts: left as they are (access_gate = false or PHOECORD_SKIP)");
    }
    let rva = match &targets.alert_hold {
        Ok(rva) => *rva,
        Err(e) => return log.log(&format!("message_alerts: off (not found: {e})")),
    };
    let Some(target) = base.checked_add(rva) else {
        return log.log(&format!("message_alerts: off (rva {rva:#x} wraps)"));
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

/// Overwrites the function at `base + rva` with `bytes` (a self-contained small x86-64 function)
/// and reads it back so the log shows the patch landed, not only that the write returned `Ok` — a
/// mismatch (the page not writable after all) is the one silent failure.
fn patch_const(
    log: &Logger,
    name: &str,
    answer: &str,
    base: usize,
    rva: &Result<usize, String>,
    bytes: &[u8],
) {
    let rva = match rva {
        Ok(rva) => *rva,
        Err(e) => return log.log(&format!("{name}: off (not found: {e})")),
    };
    let at = base + rva;
    // SAFETY: `at` is the entry of the function the structural locator found in this image;
    // `bytes` is a self-contained `mov al, 2; ret` or `xor eax, eax; ret`, which reads no
    // argument and returns the value the function's callers already expect, so overwriting the
    // entry with it is a complete replacement of the function; no other thread may be inside it
    // meanwhile (`patch_code`'s own contract, enforced by `while_suspended`).
    if let Err(e) = unsafe { super::detour::patch_code(at, at, bytes) } {
        return log.log(&format!("{name}: off (cannot patch rva {rva:#x}: {e:?})"));
    }
    let mut buf = [0u8; 16];
    let back = &mut buf[..bytes.len().min(16)];
    let verified = super::memory::ProcessMemory.read(at, back) && back == bytes;
    log.log(&format!(
        "{name}: read patched to \"{answer}\" (rva {rva:#x}{})",
        if verified {
            ""
        } else {
            ", but the entry does not read back as the patch"
        }
    ));
}

/// The on-screen hooks of Linux: the view wraps and the theme, prepared first and then installed
/// in one window with the other threads held. Whether any went in.
fn install_ui(log: &Logger, scan: &crate::found::Scan<'_>, base: usize) -> bool {
    let Ok(mut set) = crate::hook::global().lock() else {
        log.log("UI hooks: off (hook set poisoned)");
        return false;
    };
    let before = set.len();
    let views = crate::worker::prepare_linux_views(log, &mut set, scan, base);
    let theme = if crate::hooks::skip::skipped("theme") {
        None
    } else {
        crate::worker::prepare_linux_theme(log, &mut set, base)
    };
    let settings = if crate::hooks::skip::skipped("settings") {
        None
    } else {
        crate::worker::prepare_linux_settings(log, &mut set, scan, base)
    };
    if views.is_empty() && theme.is_none() && settings.is_none() {
        let _ = set.roll_back(before);
        return false;
    }
    // The theme is prepared even when no hook of it went in (its live reload
    // still runs), so `theme.is_some()` alone is not a hook on the screen:
    // what counts is a hook this call actually added.
    let any_hook = set.len() > before;
    let started = Instant::now();
    // `install_since` takes out what this call added when installing fails, as everywhere.
    let installed = set.install_since(before);
    let left = super::suspend::left_running();
    if !left.is_empty() {
        log.log(&format!(
            "hooks: {} thread(s) block the stop signal and ran on: {}",
            left.len(),
            left.join(", ")
        ));
    }
    match installed {
        Ok(()) => {
            log.log(&format!(
                "hooks: installed in {} ms with the other threads held",
                started.elapsed().as_millis()
            ));
            if !views.is_empty() {
                log.log(&format!("view wrap: on ({})", views.join(", ")));
            }
            if let Some(t) = theme {
                crate::worker::start_linux_theme(log, t);
            }
            if let Some(s) = settings {
                log.log("settings page: hooked (render, title; the sidebar's list call next)");
                crate::worker::start_linux_settings(log, s);
            }
            any_hook
        }
        Err(e) => {
            log.log(&format!(
                "UI hooks: not installed ({e}); the client runs untouched"
            ));
            mark_failed(log, "the UI hooks failed to install");
            // The hooks are rolled back, but the live reload still starts: the schedule,
            // the icon pack and the element rules follow the files with every hook off.
            // (`start_linux_theme` also logs the prepared theme's line; the line above is
            // the one that says it did not go in.)
            if let Some(t) = theme {
                crate::worker::start_linux_theme(log, t);
            }
            false
        }
    }
}
