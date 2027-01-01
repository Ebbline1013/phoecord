//! The macOS loader's entry (P.89): a `__mod_init_func` constructor and the worker thread.
//!
//! dyld runs an inserted library's initializers before the program's own, with the process
//! single-threaded, as `.init_array` on Linux. The constructor ([`init`]) decides whether this is
//! the client ([`super::start`]) and starts the worker; it does not log. The worker reads where
//! dyld put the image, identifies the build from the file, has the structural locators run (or
//! reads their cached result), logs what they found and installs the theme, the background
//! picture and the settings section. The loader reads `config.toml` itself; there is no proxy to
//! report to and the client's network traffic is never touched.
//!
//! Every step runs under `catch_unwind`; a failure is a log line and the client goes on as if the
//! loader were not there.

use super::{locate, mach, start};
use crate::log::Logger;
use std::time::Instant;

/// The constructor, in the library's `__mod_init_func`.
#[used]
#[unsafe(link_section = "__DATA,__mod_init_func")]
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

extern "C" fn init() {
    // A panic must never unwind into dyld.
    let _ = std::panic::catch_unwind(constructor);
}

fn constructor() {
    let exe = std::env::current_exe().ok();
    // `args_os`, lossily: `args` panics on an argument that is not Unicode, and a panic here
    // would leave the loader silently absent. The decision only reads ASCII markers.
    let args: Vec<String> = std::env::args_os()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let exe = exe.as_deref().map(|p| p.to_string_lossy().into_owned());
    let start::Start::Run { gate_only, .. } =
        start::decide(exe.as_deref(), &args, |k| std::env::var(k).ok())
    else {
        return;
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

/// The main image's Mach header in memory: where `__TEXT` was loaded. The image whose header says
/// `MH_EXECUTE`: with `DYLD_INSERT_LIBRARIES` set, image 0 is not always the program.
fn main_header() -> Option<usize> {
    const MH_EXECUTE: usize = 2;
    let mem = crate::macos::memory::ProcessMemory;
    // SAFETY: dyld's own bookkeeping, read while it holds the images.
    let count = unsafe { mach::_dyld_image_count() };
    (0..count).find_map(|i| {
        // SAFETY: `i` is below the count dyld gave.
        let header = unsafe { mach::_dyld_get_image_header(i) } as usize;
        let filetype = mem.word(header.checked_add(12)?)? & 0xFFFF_FFFF;
        (header != 0 && filetype == MH_EXECUTE).then_some(header)
    })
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

/// Carries macOS Phoenix's sign-in path past the access screen (P.89). Unlike Windows, where a
/// gated account's read is hooked from `DllMain` before the client starts, macOS Phoenix shows the
/// same screen (found live by P.93, with and without PhoeCord) yet the worker assumed there was
/// none. Both reads are patched here, once the structural scan has their RVAs:
///
/// - `ClientAccessGate`'s read to [`NO_GATE`] (`mov w0, #2; ret`), so the path always sees "no
///   gate";
/// - `client_access::enforced` to [`RETURN_FALSE`] (`mov w0, #0; ret`), so a gated account past
///   the screen still gets its message alerts, which that function drops while it is true.
///
/// Both are whole-function overwrites, not detours: each reads no argument and its result is all
/// its caller sees, so a self-contained constant is a complete stand-in. The sign-in path re-reads
/// the gate on every render, so a patch landing after the first render still flips the screen.
/// `[phoenix] access_gate = false` leaves both as they are.
fn patch_access(log: &Logger, base: usize, targets: &phoecord_sigs::targets::Targets) {
    use phoecord_sigs::locate::{NO_GATE, RETURN_FALSE};
    if !access_gate_enabled() {
        return log.log("access_gate: left as it is ([phoenix] access_gate = false)");
    }
    // Before the return below: a build with no read to answer still holds alerts back.
    message_alerts(log, base, targets);
    // Stable 2.0.101652 and later have no read to stand in for; the locator gives a `cmp w, #2` of
    // the view instead. Making it always equal brings up "Build expired" on an account that has
    // Phoenix (a user's Mac, 2.0.101989 and 2.0.102170; gone with `access_gate = false`), so
    // neither is touched there.
    let compare = targets.access_gate.as_ref().is_ok_and(|&rva| {
        let mut word = [0u8; 4];
        let read = crate::macos::memory::ProcessMemory.read(base + rva, &mut word);
        let (mask, value) = phoecord_sigs::locate::CMP_NO_GATE_MASK;
        read && u32::from_le_bytes(word) & mask == value
    });
    if compare {
        return log.log("access_gate: left as it is (this build has no read that can be answered)");
    }
    patch_const(
        log,
        "access_gate",
        "no gate",
        base,
        &targets.access_gate,
        &NO_GATE,
    );
    // Stable 2.0.101652 inlines `enforced` into its callers: each copy reads the flag and
    // inverts it, so the flag's read becomes `mov w, #1` and the copy answers false.
    if targets.access_enforced.is_err()
        && let Ok(sites) = &targets.access_enforced_inlined
    {
        for &rva in sites {
            let mut word = [0u8; 4];
            let patch = crate::macos::memory::ProcessMemory
                .read(base + rva, &mut word)
                .then(|| phoecord_sigs::locate::flag_set(u32::from_le_bytes(word)))
                .flatten();
            match patch {
                Some(bytes) => patch_const(
                    log,
                    "access_enforced",
                    "not enforced (an inlined copy's flag always set)",
                    base,
                    &Ok(rva),
                    &bytes,
                ),
                None => log.log(&format!("access_enforced: rva {rva:#x} is no flag read")),
            }
        }
        return;
    }
    patch_const(
        log,
        "access_enforced",
        "not enforced",
        base,
        &targets.access_enforced,
        &RETURN_FALSE,
    );
}

/// Lets message alerts through on an account the client holds them back for (#1096), as Windows
/// and Linux do: the access module's "are alerts held?" (`Targets::alert_hold`) is overwritten with
/// [`RETURN_FALSE`], its answer 0, "not held". It is asked before the user's settings, mutes and Do
/// Not Disturb, which stay as they are. A build where not exactly one function is the hold is left
/// alone, and the log says why. `PHOECORD_SKIP=message_alerts` leaves it too.
fn message_alerts(log: &Logger, base: usize, targets: &phoecord_sigs::targets::Targets) {
    if crate::hooks::skip::skipped("message_alerts") {
        return log.log("message_alerts: left as they are (PHOECORD_SKIP)");
    }
    if let Some(why) = crate::hooks::skip::not_run_on_mac("message_alerts") {
        return log.log(&format!("message_alerts: left as they are ({why})"));
    }
    patch_const(
        log,
        "message_alerts",
        "no alert held",
        base,
        &targets.alert_hold,
        &phoecord_sigs::locate::RETURN_FALSE,
    );
}

/// `[phoenix] no_expiry` (off by default): Discord stops a Phoenix build 14 days after its stamp
/// ("Build expired"). On, the "not expiring" tail the build already has is copied over the entry of
/// its expiry state, which reads nothing relative to where it runs (`locate::build_expiry`).
fn patch_expiry(log: &Logger, base: usize, targets: &phoecord_sigs::targets::Targets) {
    use phoecord_transport::config::{Config, Paths};
    let paths = Paths::resolve();
    let on =
        paths.config.is_file() && Config::load(&paths.config).is_ok_and(|c| c.phoenix.no_expiry);
    if !on {
        return;
    }
    let found = match &targets.build_expiry {
        Ok(found) => *found,
        Err(e) => return log.log(&format!("no_expiry: off (not found: {e})")),
    };
    // The length is checked before anything is allocated for it: a locator result is not
    // trusted to be small.
    if found.len == 0 || found.len > 64 {
        return log.log("no_expiry: off (the build's \"not expiring\" tail cannot be read)");
    }
    let (Some(tail_at), Some(state_at)) =
        (base.checked_add(found.tail), base.checked_add(found.state))
    else {
        return log.log("no_expiry: off (the build's \"not expiring\" tail cannot be read)");
    };
    let mut tail = vec![0u8; found.len];
    if !crate::macos::memory::ProcessMemory.read(tail_at, &mut tail) {
        return log.log("no_expiry: off (the build's \"not expiring\" tail cannot be read)");
    }
    if let Err(e) = unsafe { crate::macos::detour::patch_code(state_at, &tail) } {
        return log.log(&format!(
            "no_expiry: off (cannot patch rva {:#x}: {e:?})",
            found.state
        ));
    }
    let mut back = vec![0u8; found.len];
    let verified = crate::macos::memory::ProcessMemory.read(state_at, &mut back) && back == tail;
    log.log(&format!(
        "no_expiry: build expiry off (rva {:#x}{})",
        found.state,
        if verified {
            ""
        } else {
            ", but the entry does not read back as the patch"
        }
    ));
}

/// Overwrites the function at `base + rva` with `bytes` (a self-contained `mov w0, #k; ret`) and
/// reads it back so the log shows the patch landed, not only that the write returned `Ok` — a
/// mismatch (the page not writable after all, the icache stale) is the one silent failure.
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
    // SAFETY: `at` is the entry of the function the structural locator found in this image; `bytes`
    // is a self-contained `mov w0, #k; ret` that reads no argument and returns the value the
    // function's callers already expect, so overwriting the entry with it is a complete
    // replacement of the function.
    if let Err(e) = unsafe { crate::macos::detour::patch_code(at, bytes) } {
        return log.log(&format!("{name}: off (cannot patch rva {rva:#x}: {e:?})"));
    }
    let mut buf = [0u8; 8];
    let back = &mut buf[..bytes.len().min(8)];
    let verified = crate::macos::memory::ProcessMemory.read(at, back) && back == bytes;
    log.log(&format!(
        "{name}: read patched to \"{answer}\" (rva {rva:#x}{})",
        if verified {
            ""
        } else {
            ", but the entry does not read back as the patch"
        }
    ));
}

fn worker(gate_only: bool) {
    let log = Logger::from_env();
    log.begin_session();
    let exe = std::env::current_exe().unwrap_or_default();
    log.log(&format!(
        "phoecord-loader {} started in {} (macOS, DYLD_INSERT_LIBRARIES; constructor {} ms ago)",
        env!("CARGO_PKG_VERSION"),
        crate::log::path_for_log(&exe),
        STARTED.get().map_or(0, |t| t.elapsed().as_millis())
    ));
    if gate_only {
        log.log("gate-only asked, ignored: macOS Phoenix has no access screen; a full start");
    }
    let Some(header) = main_header() else {
        return log.log("cannot find the client's image in dyld's list");
    };
    log.log(&format!(
        "image: {} loaded at {header:#x}",
        crate::log::path_for_log(&exe)
    ));
    let started = Instant::now();
    let data = crate::log::data_dir_from_env();
    let cache = data.as_deref().map(|d| d.join(locate::CACHE_FILE));
    let (v, targets, cached) = match locate::cached_or_located(cache.as_deref(), &exe) {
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
    patch_access(&log, header, &access);
    patch_expiry(&log, header, &access);
    let (image_len, checked) = match mapped_image(header) {
        Ok(found) => found,
        Err(e) => {
            log.log(&format!(
                "cannot read the client's load commands ({e}); no hook goes in"
            ));
            return;
        }
    };
    let Some(image_end) = header.checked_add(image_len) else {
        return log.log("the client's image ends outside the address space; no hook goes in");
    };
    crate::hooks::set_image(header..image_end);
    // The element ID recorder waits for `phoecord theme elements record on`.
    crate::hooks::element_ids::start(&log, header, image_len, v.file_version.clone());
    crate::hooks::element_rules::start(&log, header, image_len);
    let (text_rva, text_len) = (v.text_rva as usize, v.text_len as usize);
    if text_rva
        .checked_add(text_len)
        .is_none_or(|end| end > image_len)
    {
        return log.log("the client's .text is outside its image; no hook goes in");
    }
    // SAFETY: the client's code, mapped read-execute by dyld for the life of the process, and
    // `.text` checked to lie inside the image above.
    let text = unsafe { std::slice::from_raw_parts((header + text_rva) as *const u8, text_len) };
    let scan = crate::found::Scan {
        sigs: &[],
        text,
        text_rva: v.text_rva,
        image_len: u32::try_from(image_len).unwrap_or(u32::MAX),
        structural: crate::structural::current(),
        build: &build,
        image: checked.as_ref(),
        base: header,
    };
    let ui = install_ui(&log, &scan, header, image_end);
    log.log(if ui {
        "ui: on"
    } else {
        "ui: off (no on-screen hook went in)"
    });
}

/// The span of the image whose Mach header is at `header`, from `__TEXT` to the end of its last
/// segment, read from its load commands in memory, and the image a located result is
/// checked against before a hook takes it ([`crate::found::Scan::image`]): every
/// readable segment at its running address (its link address plus the slide dyld loaded
/// it with), with `LC_FUNCTION_STARTS` as the function table. No executable segment is
/// no image, and every name then misses.
fn mapped_image(
    header: usize,
) -> Result<(usize, Option<phoecord_sigs::image::Image<'static>>), String> {
    use crate::macos::memory::ProcessMemory;
    use phoecord_sigs::image::{DataHits, Format, FunctionStarts, Segment};
    use std::borrow::Cow;
    const MH_MAGIC_64: usize = 0xFEED_FACF;
    const LC_SEGMENT_64: usize = 0x19;
    const LC_FUNCTION_STARTS: usize = 0x26;
    // `VM_PROT_READ | WRITE | EXECUTE`, a segment's `initprot`.
    const PROT_READ: usize = 1;
    const PROT_WRITE: usize = 2;
    const PROT_EXECUTE: usize = 4;
    let mem = ProcessMemory;
    let word = |at: usize| {
        mem.word(at)
            .ok_or_else(|| format!("{at:#x} is not readable"))
    };
    let word32 = |at: usize| word(at).map(|w| w & 0xFFFF_FFFF);
    let magic = word32(header)?;
    if magic != MH_MAGIC_64 {
        return Err(format!("magic {magic:#x} at {header:#x}"));
    }
    // Every address here comes from the image's own header: checked, so a corrupt one is an
    // error line instead of a wrapped read somewhere else.
    let plus = |at: usize, off: usize| {
        at.checked_add(off)
            .ok_or_else(|| format!("{at:#x} + {off:#x} wraps"))
    };
    let commands = word32(plus(header, 16)?)?;
    let mut at = plus(header, 32)?;
    let (mut text, mut end) = (None, 0usize);
    // (link address, size, file offset, initprot, is `__LINKEDIT`)
    let mut found: Vec<(usize, usize, usize, usize, bool)> = Vec::new();
    let mut starts = None;
    for _ in 0..commands {
        let (cmd, size) = (word32(at)?, word32(plus(at, 4)?)?);
        if size < 8 {
            return Err(format!("a load command of {size} bytes"));
        }
        if cmd == LC_SEGMENT_64 {
            if size < 72 {
                return Err(format!("a segment command of {size} bytes"));
            }
            let (addr, len) = (word(plus(at, 24)?)?, word(plus(at, 32)?)?);
            let file = word(plus(at, 40)?)?;
            let name = word(plus(at, 8)?)?;
            let initprot = word32(plus(at, 60)?)?;
            // `__TEXT` holds the header: its file offset is 0 and it has a size.
            if text.is_none() && file == 0 && len != 0 && name != 0 && addr != 0 {
                text = Some(addr);
            }
            if addr != 0 {
                end = end.max(plus(addr, len)?);
                // `__LINKEDIT` in the first eight bytes of the segment name.
                let linkedit = name.to_le_bytes() == *b"__LINKED";
                found.push((addr, len, file, initprot, linkedit));
            }
        } else if cmd == LC_FUNCTION_STARTS && size >= 16 {
            let (dataoff, datasize) = (word32(plus(at, 8)?)?, word32(plus(at, 12)?)?);
            if datasize != 0 {
                starts = Some((dataoff, datasize));
            }
        }
        at = plus(at, size)?;
    }
    let text = text.ok_or("no __TEXT segment")?;
    let span = end
        .checked_sub(text)
        .ok_or_else(|| "segments end before __TEXT".to_owned())?;
    // The slide: where dyld put `__TEXT`, less where it links.
    let Some(slide) = header.checked_sub(text) else {
        return Ok((span, None));
    };
    let mut segments = Vec::new();
    let mut linkedit = None;
    for (addr, len, file, initprot, is_linkedit) in found {
        let Some(at) = addr.checked_add(slide) else {
            continue;
        };
        if is_linkedit {
            linkedit = Some((at, file));
        }
        if len == 0 || initprot & PROT_READ == 0 || at.checked_add(len).is_none() {
            continue;
        }
        // SAFETY: a readable segment of the client's image, mapped by dyld for the life
        // of the process at `at` for `len` bytes; only read, as the `.text` slice in the
        // worker is.
        let bytes = unsafe { std::slice::from_raw_parts(at as *const u8, len) };
        segments.push(Segment {
            addr: at,
            bytes: Cow::Borrowed(bytes),
            executable: initprot & PROT_EXECUTE != 0,
            writable: initprot & PROT_WRITE != 0,
        });
    }
    if !segments.iter().any(|segment| segment.executable) {
        return Ok((span, None));
    }
    let function_starts = starts.and_then(|(dataoff, datasize)| {
        let (at, file) = linkedit?;
        let data = at.checked_add(dataoff.checked_sub(file)?)?;
        Some(FunctionStarts::new(data, datasize, header))
    });
    let image = phoecord_sigs::image::Image {
        path: String::new(),
        format: Format::MachO,
        build_id: None,
        segments,
        eh_frame_hdr: None,
        arm_exidx: None,
        pdata: None,
        pointer_width: 8,
        function_starts,
        data_hits: DataHits::default(),
    };
    Ok((span, Some(image)))
}

/// The on-screen hooks of macOS: prepared first, then installed in one window with the other
/// threads held. The background picture's view wrap, the theme and the settings section (P.89).
/// Whether any went in.
fn install_ui(log: &Logger, scan: &crate::found::Scan<'_>, base: usize, image_end: usize) -> bool {
    let Ok(mut set) = crate::hook::global().lock() else {
        log.log("UI hooks: off (hook set poisoned)");
        return false;
    };
    let before = set.len();
    let views = crate::worker::prepare_macos_views(log, &mut set, scan, base);
    let theme = prepare_theme(log, &mut set, scan, base);
    let settings = if crate::hooks::skip::skipped("settings") {
        None
    } else {
        crate::worker::prepare_macos_settings(log, &mut set, scan, base, image_end)
    };
    if views.is_empty() && settings.is_none() && theme.is_none() {
        log.log("UI hooks: none went in; the client runs untouched");
        let _ = set.roll_back(before);
        return false;
    }
    // As on Linux: the theme comes back even with no hook of it in (the live
    // reload still runs), so count the hooks this call added, not its presence.
    let any_hook = set.len() > before;
    let started = Instant::now();
    // `install_since` takes out what this call added when installing fails, as everywhere.
    match set.install_since(before) {
        Ok(()) => {
            log.log(&format!(
                "hooks: installed in {} ms with the other threads held",
                started.elapsed().as_millis()
            ));
            if !views.is_empty() {
                log.log(&format!("view wrap: on ({})", views.join(", ")));
            }
            if let Some((line, path, config, theme)) = theme {
                if let Some(line) = line {
                    log.log(&line);
                }
                // Nothing is on the screen of it yet. The live reload starts anyway,
                // whether or not the theme hook went in.
                crate::backdrop::start(&config, theme.background.as_ref(), log);
                crate::worker::apply_background(&theme, false, log);
                crate::worker::watch_theme(path, config, theme);
            }
            if let Some(settings) = settings {
                log.log("settings page: hooked (render, title; the sidebar's list call next)");
                crate::worker::start_macos_settings(log, settings);
            }
            any_hook
        }
        Err(e) => {
            log.log(&format!(
                "UI hooks: not installed ({e}); the client runs untouched"
            ));
            mark_failed(log, "the UI hooks failed to install");
            // The hooks are rolled back, but the live reload still starts: the schedule,
            // the icon pack, the quick CSS and the element rules follow the files with
            // every hook off.
            if let Some((_, path, config, theme)) = theme {
                crate::backdrop::start(&config, theme.background.as_ref(), log);
                crate::worker::apply_background(&theme, false, log);
                crate::worker::watch_theme(path, config, theme);
            }
            false
        }
    }
}

/// The theme hook (the client's `set_global::<ManaTheme>` and the overlay render), as
/// `install_theme` does it on Windows: `theme.toml` next to `config.toml` themes the client from
/// its start, and `watch_theme` applies a pick or an edit live. The line to log when the hook
/// is prepared, the theme's path, `config.toml`'s path and the theme. `None` only when the
/// theme is skipped on purpose: a locator miss or a refused target still returns the theme,
/// so the live reload starts and the schedule, the icon pack, the quick CSS and the element
/// rules follow the files with the theme hook off.
type PreparedTheme = (
    Option<String>,
    std::path::PathBuf,
    std::path::PathBuf,
    crate::theme::Theme,
);

fn prepare_theme(
    log: &Logger,
    set: &mut crate::hook::HookSet,
    scan: &crate::found::Scan<'_>,
    base: usize,
) -> Option<PreparedTheme> {
    use crate::hooks::mana_theme::ID;
    use phoecord_transport::config::Paths;
    if crate::hooks::skip::skipped("theme") {
        return None;
    }
    let paths = Paths::resolve();
    if let Err(e) = crate::ui::themes::seed(&paths.data.join("themes")) {
        log.log(&format!("{ID}: shipped themes not written ({e})"));
    }
    let path = crate::theme::user_theme_path(&paths.config);
    crate::ui::themes::refresh_logged(&paths.data.join("themes"), &path, &mut |m| {
        log.log(&format!("{ID}: {m}"))
    });
    // The theme of the hour, when the schedule is on.
    let path = crate::ui::theme_schedule::path_at_start(
        &paths.config,
        &paths.data.join("themes"),
        &mut |m| log.log(m),
    );
    let (theme, problems) = crate::theme::Theme::at_start(&path);
    for p in problems {
        log.log(&format!(
            "{ID}: {}: {}: {}",
            crate::log::path_for_log(&path),
            p.key,
            p.reason
        ));
    }
    let line = match scan.structural.map(|s| &s.targets) {
        None => {
            log.log(&format!("{ID}: off (no structural locators on this build)"));
            None
        }
        Some(targets) => match &targets.mana_theme {
            Ok(found) => crate::worker::prepare_mana_theme(
                log,
                set,
                base,
                found,
                &targets.overlay_render,
                &theme,
            ),
            Err(e) => {
                log.log(&format!("{ID}: structural locator missed ({e})"));
                None
            }
        },
    };
    Some((line, path, paths.config.clone(), theme))
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_running_image_has_a_span() {
        let header = super::main_header().unwrap();
        let len = super::mapped_image(header).map(|(len, _)| len);
        assert!(
            len.as_ref().is_ok_and(|l| *l > 0x1000),
            "{header:#x} {len:?}"
        );
    }
}
