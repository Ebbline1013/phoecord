//! The worker's steps shared by Windows, Linux and macOS: what `entry` (Windows),
//! `linux::entry` and `macos::entry` run once they know the image's base. Each step takes the
//! base and a located scan, so it reads nothing OS-specific itself. What is left here is the
//! theme (palette, background picture, icon pack, live reload), the settings section and the
//! view wraps they need; the settings host reads and writes `config.toml` directly.

use crate::log::Logger;

/// Hands the client's element builders to the theme's element rules (`[elements]`, hover boxes,
/// `::before` and `::after`, font files): they are made with them. Without the builders, the
/// text element or the styling, the rules that need them stay off and say so in the log.
pub fn element_builders_surface(scan: &crate::hooks::found::Scan<'_>, base: usize, log: &Logger) {
    let found = match scan.element_builders() {
        Ok(found) => found,
        Err(e) => {
            log.log(&format!("element rules: off ({e})"));
            return;
        }
    };
    // Styled rules need the style functions and their layout; without them they are plain.
    let styling = scan
        .element_styling()
        .ok()
        .filter(|_| scan.element_layout().is_ok());
    // The rules' text: without the text element there is nothing to draw.
    let text = match scan.element_text() {
        Ok(text) => text,
        Err(e) => {
            log.log(&format!("element rules: off ({e})"));
            return;
        }
    };
    // SAFETY: each address is the unique match of that function's locator in this image.
    let builders = unsafe {
        crate::hooks::element::Builders::at(
            base + found.rva as usize,
            base + found.target.push_child_rva as usize,
            base + found.target.into_any_rva as usize,
        )
        .with_text(base + text.rva as usize)
    };
    let builders = match styling {
        // SAFETY: as above, and the style's layout was located in this image.
        Some(styling) => unsafe {
            builders
                .with_styling(crate::hooks::element::Styling::at(
                    base + styling.rva as usize,
                    base + styling.target.interactivity_rva as usize,
                    base + styling.target.default_style_rva as usize,
                    base + styling.target.alloc_rva as usize,
                ))
                .with_layout()
        },
        None => builders,
    };
    // The rules' icons; without them a rule's picture is left out.
    let builders = match located_icons(base) {
        Ok(icons) => builders.with_icons(icons),
        Err(_) => builders,
    };
    // The element rules' hover boxes, `::before` and `::after` and font files are made with them.
    #[cfg(native_hooks)]
    crate::hooks::element_rules::layout::set_builders(builders);
}

/// The view wraps checked on Linux, on the root view's render: the background picture and the
/// element builders the theme's rules are made with, prepared in `set` (active once it is
/// installed). Returns the views prepared. Each view stands alone: one whose render is not
/// located, or whose prologue the detour refuses, stays off.
pub fn prepare_linux_views(
    log: &Logger,
    set: &mut crate::hook::HookSet,
    scan: &crate::hooks::found::Scan<'_>,
    base: usize,
) -> Vec<&'static str> {
    prepare_views(log, set, scan, base)
}

/// The view wraps on macOS, prepared in `set`: the background picture and the element builders
/// the theme's rules are made with. Returns the views prepared.
#[cfg(target_os = "macos")]
pub fn prepare_macos_views(
    log: &Logger,
    set: &mut crate::hook::HookSet,
    scan: &crate::hooks::found::Scan<'_>,
    base: usize,
) -> Vec<&'static str> {
    prepare_views(log, set, scan, base)
}

/// [`prepare_linux_views`] and [`prepare_macos_views`]: the same surfaces on both.
fn prepare_views(
    log: &Logger,
    set: &mut crate::hook::HookSet,
    scan: &crate::hooks::found::Scan<'_>,
    base: usize,
) -> Vec<&'static str> {
    use crate::hooks::view_wrap::{self, ViewHooks};
    let mut hooks = ViewHooks::new();
    // The picture is the innermost layer.
    background_surface(&mut hooks, scan, base, log);
    element_builders_surface(scan, base, log);
    let skip = std::env::var(crate::hooks::skip::VAR).unwrap_or_default();
    if !skip.is_empty() {
        log.log(&format!("{}: leaving out {skip}", crate::hooks::skip::VAR));
    }
    hooks.skip(|view| crate::hooks::skip::names(&skip, view.signature()));
    if hooks.is_empty() {
        log.log("view wrap: off (no surface on this build)");
        return Vec::new();
    }
    let locate = |view| {
        scan.view_render(view)
            .map(|found| base + found.rva as usize)
            .map_err(|e| e.to_string())
    };
    let hook_log: crate::hooks::guard::LogFn =
        std::sync::Arc::new(|l: &str| Logger::from_env().log(l));
    // SAFETY: each address is the unique match of that view's render locator in this image.
    let results = unsafe { view_wrap::prepare(set, hooks, locate, &hook_log) };
    let mut on = Vec::new();
    for (view, result) in results {
        match result {
            Ok(()) => on.push(view.signature()),
            Err(e) => log.log(&format!("view wrap: {} off ({e})", view.signature())),
        }
    }
    on
}

/// The structural theme hook (2.4.20): see [`crate::hooks::mana_theme`].
pub fn install_mana_theme(
    log: &Logger,
    base: usize,
    found: &phoecord_sigs::locate::mana_theme::ManaTheme,
    overlay: &phoecord_sigs::Found<phoecord_sigs::targets::OverlayRender>,
    theme: &crate::theme::Theme,
) -> bool {
    let Ok(mut set) = crate::hook::global().lock() else {
        log.log(&format!(
            "{}: off (hook set poisoned)",
            crate::hooks::mana_theme::ID
        ));
        return false;
    };
    let before = set.len();
    let Some(line) = prepare_mana_theme(log, &mut set, base, found, overlay, theme) else {
        return false;
    };
    match set.install_since(before) {
        Ok(()) => {
            log.log(&line);
            true
        }
        Err(e) => {
            log.log(&format!(
                "{}: structural hook not installed ({e})",
                crate::hooks::mana_theme::ID
            ));
            false
        }
    }
}

/// Prepares the structural theme hook in `set` (active once the set is installed); `Some` with
/// the line to log once it is, `None` (logged) when it cannot be prepared.
pub fn prepare_mana_theme(
    log: &Logger,
    set: &mut crate::hook::HookSet,
    base: usize,
    found: &phoecord_sigs::locate::mana_theme::ManaTheme,
    overlay: &phoecord_sigs::Found<phoecord_sigs::targets::OverlayRender>,
    theme: &crate::theme::Theme,
) -> Option<String> {
    use crate::hooks::mana_theme::{ID, Shape, Targets, prepare};
    let abs = |rva: usize| base + rva;
    let overlay = match overlay {
        Ok(o) => Some((abs(o.render), o.args)),
        Err(e) => {
            log.log(&format!(
                "{ID}: no overlay render ({e}); a theme shows only once the client installs its \
                 own (a theme switch), and the live reload waits for one"
            ));
            None
        }
    };
    let targets = Targets {
        set_global: abs(found.set_global),
        global: abs(found.global),
        sync_theme: abs(found.sync_theme),
        sync_pool: abs(found.sync_pool),
        drop_in_place: abs(found.drop_in_place),
        get_mut: abs(found.get_mut),
        overlay,
    };
    let hook_log: crate::hooks::guard::LogFn =
        std::sync::Arc::new(|l: &str| Logger::from_env().log(l));
    let before = set.len();
    // SAFETY: every address is what the structural locators found in this image, the shape read
    // from the same build; `prepare` checks the shape and tests `get_mut` first.
    match unsafe { prepare(set, targets, Shape::of(found), theme, hook_log) } {
        Ok(unknown) => {
            log_unknown_tokens(log, &unknown);
            Some(format!(
                "{ID}: \"{}\" on set_global {:#x} (size {:#x}, colours {:#x}), applied {}",
                theme.name,
                found.set_global,
                found.size,
                found.colors_size,
                if overlay.is_some() {
                    "at the next overlay render"
                } else {
                    "when the client installs its theme"
                }
            ))
        }
        Err(e) => {
            let _ = set.roll_back(before);
            log.log(&format!("{ID}: structural hook not prepared ({e})"));
            None
        }
    }
}

/// One line naming the theme's colours this build has no slot for (skipped, never guessed).
pub fn log_unknown_tokens(log: &Logger, unknown: &[String]) {
    if !unknown.is_empty() {
        log.log(&format!(
            "{}: {} colour(s) this build has no token for, skipped: {}",
            crate::hooks::mana_theme::ID,
            unknown.len(),
            unknown.join(", ")
        ));
    }
}

/// The live reload of `theme.toml` (2.3.1): a thread of our own polls the file and hands every
/// change to the theme hook, which applies it at the next overlay render (the structural hook,
/// 2.4.20) or the accessor's next call (its fallback). It also watches `config.toml` for the
/// schedule and the `[looks]` settings. The themes picker
/// polls the same state right after it writes the file ([`crate::theme::RELOAD`]), so the theme
/// just picked is the one its click's frame draws, not the one picked before it. `path` is the file
/// `theme` came from: `theme.toml`, or the theme the schedule had at the start
/// ([`crate::ui::theme_schedule`]), which each poll asks again.
pub fn watch_theme(
    path: std::path::PathBuf,
    config: std::path::PathBuf,
    theme: crate::theme::Theme,
) {
    use crate::hooks::mana_theme::ID;
    use crate::theme::{POLL_INTERVAL, ThemeWatcher};
    use crate::ui::theme_schedule::Schedule;
    use phoecord_transport::config::Config;
    use std::sync::{Arc, Mutex, PoisonError};
    let mut watcher = ThemeWatcher::new(&path);
    // The file as `install_theme` just loaded it: only later changes count.
    let _ = watcher.poll();
    let config_seen = file_stamp(&config);
    let read = Config::load(&config).unwrap_or_default();
    let mut state = ThemeState {
        watcher,
        theme,
        quick: crate::theme::quick::Watcher::new(crate::theme::quick::path(&config)),
        looks: crate::theme::looks::Looks::read(&read),
        config,
        config_seen,
        themes: crate::start::paths().data.join("themes"),
        schedule: Schedule::read(&read),
        look: Default::default(),
    };
    let log = Logger::from_env();
    if state.quick.poll(state.looks.quick_css) {
        // The user's own CSS over the theme that is in already.
        show_theme(&state, &log);
    } else {
        crate::ui::theme_hint::note_theme(paints(&state.theme));
        // The theme's `[elements]` rules: their hooks go in now, or once the locators ran.
        #[cfg(native_hooks)]
        crate::hooks::element_rules::apply(&state.theme, &log);
    }
    if let Some(pack) = &state.looks.icon_pack {
        show_icons(Some(pack), &log);
    }
    let state = Arc::new(Mutex::new(state));
    let picker = state.clone();
    crate::theme::RELOAD.set(Box::new(move || {
        let mut state = picker.lock().unwrap_or_else(PoisonError::into_inner);
        poll_theme(&mut state, &Logger::from_env());
        drop(state);
        // The settings page draws no overlay render, so the pick goes in now.
        #[cfg(target_os = "macos")]
        crate::hooks::mana_theme::apply_now();
    }));
    let spawned = std::thread::Builder::new()
        .name("phoecord-theme".into())
        .spawn(move || {
            let log = Logger::from_env();
            loop {
                std::thread::sleep(POLL_INTERVAL);
                let mut state = state.lock().unwrap_or_else(PoisonError::into_inner);
                poll_theme(&mut state, &log);
            }
        });
    if let Err(e) = spawned {
        Logger::from_env().log(&format!("{ID}: no live reload ({e})"));
    }
    let _ = std::thread::Builder::new()
        .name("phoecord-theme-links".into())
        .spawn(update_linked_themes);
}

/// The themes the user lets update by themselves ([`crate::theme::link`]): each once a day, the
/// first a few minutes after the start. Without such a theme nothing is ever fetched.
fn update_linked_themes() {
    use crate::theme::{fetch, link, user_theme_path};
    use std::time::Duration;
    let paths = crate::start::paths();
    let dir = paths.data.join("themes");
    std::thread::sleep(Duration::from_secs(3 * 60));
    loop {
        for id in link::due(&dir) {
            let log = Logger::from_env();
            match link::update(
                &dir,
                &id,
                &user_theme_path(&paths.config),
                true,
                &fetch::get,
            ) {
                Ok(done) => log.log(&format!("theme {id}: looked for an update: {done:?}")),
                Err(e) => log.log(&format!("theme {id}: no update ({e:?})")),
            }
        }
        std::thread::sleep(Duration::from_secs(60 * 60));
    }
}

/// When a file last changed; `None` when it cannot be read.
fn file_stamp(path: &std::path::Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// What the live reload keeps between polls: the theme file's watcher, the theme in force
/// and when `config.toml` last changed.
struct ThemeState {
    watcher: crate::theme::ThemeWatcher,
    theme: crate::theme::Theme,
    config: std::path::PathBuf,
    config_seen: Option<std::time::SystemTime>,
    /// The themes folder.
    themes: std::path::PathBuf,
    /// The theme by the time of day, as `config.toml` has it.
    schedule: crate::ui::theme_schedule::Schedule,
    /// How the animated background has the theme look.
    look: crate::backdrop::Look,
    /// The user's own CSS over the theme.
    quick: crate::theme::quick::Watcher,
    /// `[looks]` of `config.toml`.
    looks: crate::theme::looks::Looks,
}

/// Looks at the theme file and `config.toml` once and applies what changed: by the live
/// reload's thread, and by the themes picker on the client's UI thread.
fn poll_theme(state: &mut ThemeState, log: &Logger) {
    use crate::hooks::mana_theme::ID;
    use crate::theme::{Change, Theme};
    use crate::ui::theme_schedule::{Now, Schedule, shown_path};
    let seen = file_stamp(&state.config);
    let config_changed = seen != state.config_seen;
    if config_changed {
        state.config_seen = seen;
        // A file that does not read keeps the schedule there was.
        if let Ok(config) = phoecord_transport::config::Config::load(&state.config) {
            state.schedule = Schedule::read(&config);
            let looks = crate::theme::looks::Looks::read(&config);
            if looks.icon_pack != state.looks.icon_pack {
                show_icons(looks.icon_pack.as_deref(), log);
            }
            state.looks = looks;
        }
        crate::backdrop::read_settings(&state.config);
    }
    let path = shown_path(&state.config, &state.themes, &state.schedule, Now::read());
    if path != state.watcher.path() {
        log.log(&format!("theme schedule: now {}", path.display()));
        state.watcher.follow(path.clone());
    }
    let mut changed = state.quick.poll(state.looks.quick_css);
    match state.watcher.poll() {
        None => {}
        Some(Change::Loaded(Ok((loaded, problems)))) => {
            for p in problems {
                log.log(&format!(
                    "{ID}: {}: {}: {}",
                    path.display(),
                    p.key,
                    p.reason
                ));
            }
            state.theme = Theme {
                tint: state.theme.tint,
                ..loaded
            };
            changed = true;
            log.log(&format!(
                "{ID}: \"{}\" loaded ({} palette colours, {} [remap] entries)",
                state.theme.name,
                state.theme.colors.len(),
                state.theme.remap.len()
            ));
        }
        Some(Change::Loaded(Err(e))) => {
            log.log(&format!(
                "{ID}: {}: {e} (the current theme stays)",
                path.display()
            ));
        }
        Some(Change::Removed) => {
            state.theme = Theme {
                tint: state.theme.tint,
                ..Theme::default()
            };
            changed = true;
            log.log(&format!(
                "{ID}: {} removed: the client's own colours",
                path.display()
            ));
        }
    }
    let look = crate::backdrop::follow(state.theme.background.as_ref());
    if look != state.look {
        state.look = look;
        changed = true;
    }
    if changed {
        show_theme(state, log);
    }
}

/// Puts the icon pack `id` in use, or none; one that does not read leaves the client's icons.
pub fn show_icons(id: Option<&str>, log: &Logger) {
    use crate::theme::icon_packs;
    let dir = icon_packs::folder(&crate::start::paths().data);
    let pack = id.and_then(|id| match icon_packs::load(&dir, id) {
        Ok(pack) => {
            log.log(&format!(
                "icon pack: {id}, {} icons, {} refused",
                pack.icons.len(),
                pack.refused.len()
            ));
            for (name, why) in pack.refused.iter().take(20) {
                log.log(&format!("icon pack: {name} left out: {why}"));
            }
            Some(pack)
        }
        Err(why) => {
            log.log(&format!("icon pack: {id} is not used ({why:?})"));
            None
        }
    });
    crate::hooks::icon_pack::show(pack.as_ref(), log);
}

/// Puts the theme in force, with the user's own CSS over it, into the client.
fn show_theme(state: &ThemeState, log: &Logger) {
    let (theme, problems) = state.quick.over(&state.theme);
    for p in &problems {
        log.log(&format!("quick.css: line {}: {}", p.line, p.why));
    }
    if crate::theme::quick::note(problems) {
        // The Themes page lists them, should it be open.
        #[cfg(native_hooks)]
        crate::hooks::element_rules::refresh::want_frame();
    }
    crate::ui::theme_hint::note_theme(paints(&theme));
    // Over the user's CSS too: the panels' veil while something moves behind the client.
    let theme = &crate::backdrop::dress(&theme, state.look);
    #[cfg(native_hooks)]
    crate::hooks::element_rules::apply(theme, log);
    match crate::hooks::mana_theme::set_theme(theme) {
        Some(unknown) => log_unknown_tokens(log, &unknown),
        // Before the structural hook, the palette accessor's detour (Windows only).
        #[cfg(windows)]
        None => {
            crate::hooks::theme::set_theme(theme);
        }
        #[cfg(not(windows))]
        None => {}
    }
    #[cfg(windows)]
    crate::hooks::colour_remap::set_remap(&theme.remap);
    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    apply_background(theme, state.look.covers, log);
}

/// The client's field of several lines, for the Quick CSS editor; without it the page shows the
/// text and the file is edited in an editor. `call` as [`crate::hooks::input::Area::of_build`]
/// takes it.
pub fn text_area(log: &Logger, call: &dyn Fn(u32) -> usize) -> Option<crate::hooks::input::Area> {
    // SAFETY: the callers' own address of a located function, as they call the text field's.
    match unsafe { crate::hooks::input::Area::of_build(call) } {
        Ok(area) => Some(area),
        Err(e) => {
            log.log(&format!("settings page: no text area ({e})"));
            None
        }
    }
}

/// Whether `theme` sets any colour of the client's palette (the file's `[colors]`): what
/// Discord's own colour theme paints over.
fn paints(theme: &crate::theme::Theme) -> bool {
    !theme.colors.is_empty() || theme.tint.is_some()
}

/// The theme on Linux (3.4.4): the structural `ManaTheme` hook only (the palette accessor's AOB
/// and the colour remap are Windows' for now), prepared in `set`. Returns
/// what [`start_linux_theme`] needs once the set is installed.
pub fn prepare_linux_theme(
    log: &Logger,
    set: &mut crate::hook::HookSet,
    base: usize,
) -> Option<LinuxTheme> {
    use crate::hooks::mana_theme::ID;
    let paths = crate::start::paths();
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
        &mut |m| log.log(m),
    );
    let (theme, problems) = crate::theme::Theme::at_start(&path);
    for p in problems {
        log.log(&format!(
            "{ID}: {}: {}: {}",
            path.display(),
            p.key,
            p.reason
        ));
    }
    if !path.is_file() {
        log.log(&format!(
            "{ID}: no {} yet; the client keeps its own colours until a theme is picked",
            path.display()
        ));
    }
    let Some(targets) = crate::structural::current().map(|s| &s.targets) else {
        log.log(&format!("{ID}: off (no structural locators on this build)"));
        return None;
    };
    let found = match &targets.mana_theme {
        Ok(found) => found,
        Err(e) => {
            log.log(&format!("{ID}: off (structural locator missed: {e})"));
            return None;
        }
    };
    let line = prepare_mana_theme(log, set, base, found, &targets.overlay_render, &theme)?;
    Some(LinuxTheme {
        line,
        path,
        config: paths.config,
        theme,
    })
}

/// A prepared Linux theme hook, to start once its set is installed.
pub struct LinuxTheme {
    line: String,
    path: std::path::PathBuf,
    config: std::path::PathBuf,
    theme: crate::theme::Theme,
}

/// Logs the installed theme hook and starts its live reload.
pub fn start_linux_theme(log: &Logger, t: LinuxTheme) {
    log.log(&t.line);
    #[cfg(target_os = "linux")]
    apply_background(&t.theme, false, log);
    watch_theme(t.path, t.config, t.theme);
}

/// The client's image functions (2.4.12), for the surfaces that draw pictures. An error where the
/// client's own image element is not located, and on macOS until a live test
/// ([`crate::hooks::skip`], `pictures`): the surface then says so and draws a link, a glyph or
/// nothing. GPUI's `img` is no stand-in there, as it takes the app, which only the background has
/// ([`background_images`]).
///
/// The constructor and `into_any_element` return through the slot, which arm64 passes in `x8`:
/// each is called through a thunk there. The source's maker returns a pointer and is called as it
/// is.
pub fn located_images(
    scan: &crate::hooks::found::Scan<'_>,
    base: usize,
) -> Result<crate::hooks::image::Images, String> {
    #[cfg(target_os = "macos")]
    if let Some(why) = crate::hooks::skip::not_run_on_mac("pictures") {
        return Err(why);
    }
    let found = scan.element_image().map_err(|e| e.to_string())?;
    let abs = |rva: u32| base + rva as usize;
    let slot = |rva: u32| crate::hooks::element::returns_through_slot(abs(rva));
    // SAFETY: each address is the unique match of that function's locator in this image, or a
    // thunk calling it the arm64 way, and the constructor's style default was checked to be the
    // located `element_layout`.
    Ok(unsafe {
        crate::hooks::image::Images::at(
            abs(found.target.source_rva),
            slot(found.rva),
            slot(found.target.into_any_rva),
        )
    })
}

/// The theme's background picture's builders: GPUI's `img(&str)` alone where the client's own
/// image element is not used (macOS); it loads a URL through the client's HTTP client.
fn background_images(
    scan: &crate::hooks::found::Scan<'_>,
    base: usize,
) -> Result<crate::hooks::image::Images, String> {
    located_images(scan, base).or_else(|e| {
        located_img_picture(base)
            .map(crate::hooks::image::Images::from_img)
            .map_err(|why| format!("{e}; {why}"))
    })
}

/// GPUI's `img(&str)` and `Img::into_any_element` as the structural locators found them.
fn located_img_picture(base: usize) -> Result<crate::hooks::image::ImgPicture, String> {
    use crate::hooks::element::{Two, returns_through_slot};
    use crate::hooks::image::ImgPicture;
    let found = crate::structural::current()
        .ok_or("no structural locators")?
        .targets
        .tweaks
        .img
        .as_ref()
        .map_err(Clone::clone)?;
    // SAFETY: each address is the structural locator's match for that function in this image;
    // both return through a slot, called through the x86-shaped thunk.
    Ok(unsafe {
        ImgPicture {
            new: std::mem::transmute::<
                usize,
                unsafe extern "C-unwind" fn(usize, usize, usize, usize),
            >(returns_through_slot(base + found.new)),
            into_any: std::mem::transmute::<usize, Two>(returns_through_slot(
                base + found.into_any,
            )),
            size: found.size,
            style_box: found.style_box,
            location: found.location.map(|location| base + location),
        }
    })
}

/// What stands behind PhoeCord's switches: one for the process, shared by every settings
/// surface, because there is one click handler. The first call sets it. The host reads and
/// writes `config.toml` itself; there is no proxy to ask.
pub fn settings_host_of_process()
-> Result<std::sync::Arc<crate::hooks::settings_host::Host>, String> {
    use crate::hooks::settings_host::Host;
    use phoecord_transport::config::Paths;
    static HOST: std::sync::OnceLock<std::sync::Arc<Host>> = std::sync::OnceLock::new();
    if let Some(host) = HOST.get() {
        return Ok(host.clone());
    }
    let log: crate::hooks::guard::LogFn = std::sync::Arc::new(|l: &str| Logger::from_env().log(l));
    let host = HOST.get_or_init(|| Host::new(Paths::resolve(), log));
    let clicks = host.clone();
    crate::hooks::switch::set_handler(move |key, on, app| {
        clicks.click(key, on);
        crate::hooks::settings_page::redraw(app);
    });
    // The buttons of PhoeCord's pages (2.3.24): a click on a block says only its key. The
    // settings view is not rendered again by itself (0.9.3, the every-other-click report): the
    // click marks it dirty.
    let buttons = host.clone();
    crate::hooks::click::set_handler(move |key| {
        // Which click arrived, for the live checks (names of buttons, no values).
        if let Some(press) = buttons.presses().get(key) {
            Logger::from_env().log(&format!("settings page: click {press:?}"));
        }
        buttons.section_press(key, true);
        if let Some((_, app)) = crate::hooks::click::last_context() {
            crate::hooks::settings_page::redraw(app);
        }
    });
    Ok(host.clone())
}

/// PhoeCord's settings section on Linux (3.4.4), prepared into `set` with the other UI hooks:
/// the section render and the pane's title as detours, the sidebar's list call afterwards
/// ([`start_linux_settings`]). As on Windows (`entry::install_settings_page`), without the
/// sidebar no page can be opened, so any of its parts missing leaves the section off.
#[cfg(target_os = "linux")]
pub fn prepare_linux_settings(
    log: &Logger,
    set: &mut crate::hook::HookSet,
    scan: &crate::hooks::found::Scan<'_>,
    base: usize,
) -> Option<LinuxSettings> {
    use crate::hooks::found::SidebarList;
    use crate::hooks::{element, settings_page, settings_sidebar, settings_title, switch};
    let abs = |rva: u32| base + rva as usize;
    let off = |why: &str| -> Option<LinuxSettings> {
        log.log(&format!("settings page: off ({why})"));
        None
    };
    let found = match structural_settings_page() {
        Ok(found) => found,
        Err(e) => return off(&e),
    };
    let (builders, string, sidebar, clicks) = match scan.element_builders().and_then(|b| {
        Ok((
            b,
            scan.element_text()?,
            scan.settings_sidebar()?,
            scan.element_clicks()?,
        ))
    }) {
        Ok(all) => all,
        Err(e) => return off(&e.to_string()),
    };
    if sidebar.target.list != SidebarList::Register {
        return off(&format!(
            "the sidebar's list is caught as {:?}, not a register call",
            sidebar.target.list
        ));
    }
    let build = Some(scan.build);
    let (Some(switch_layout), Some(page_byte), Some(captures)) = (
        switch::layout_for_build(build),
        settings_page::page_byte_for_build(build),
        settings_sidebar::captures_for_build(build),
    ) else {
        return off("no layouts for this build");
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
    let builders = match scan
        .element_styling()
        .and_then(|styling| Ok((styling, scan.element_layout()?)))
    {
        // SAFETY: each address is the unique match of that function's locator in this image,
        // and the style's layout was located in it.
        Ok((styling, _)) => unsafe {
            builders
                .with_styling(element::Styling::at(
                    abs(styling.rva),
                    abs(styling.target.interactivity_rva),
                    abs(styling.target.default_style_rva),
                    abs(styling.target.alloc_rva),
                ))
                .with_layout()
        },
        Err(e) => {
            log.log(&format!("settings page: unstyled ({e})"));
            builders
        }
    };
    let hook_log: crate::hooks::guard::LogFn =
        std::sync::Arc::new(|l: &str| Logger::from_env().log(l));
    let host = match settings_host_of_process() {
        Ok(host) => host,
        Err(e) => return off(&e),
    };
    let inputs = crate::hooks::input::bar_len_for_build(build)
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
            .with_area(text_area(log, &abs))
        }),
        Err(e) => {
            log.log(&format!("settings page: no text fields ({e})"));
            builders
        }
    };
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
            log.log(&format!("settings page: no frame requests ({e})"));
            None
        }
    };
    let transitions =
        std::sync::Mutex::new(crate::ui::transitions::Transitions::new(frames.is_some()));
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
    // SAFETY: each address is the unique match of its signature in this image, and the vtable is
    // the one the row builder loads.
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
        Err(e) => return off(&format!("sidebar: {e:?}")),
    };
    let at = base + scan.text_rva as usize;
    let Some(load) = settings_sidebar::dyn_call_load(scan.text, at, abs(sidebar.rva)) else {
        return off(&format!(
            "no load of the sidebar list call's register before rva {:#x}",
            sidebar.rva
        ));
    };
    let before = set.len();
    // SAFETY: the render and the title functions are unique matches of their locators in this
    // image; the entries take their System V arguments.
    let prepared = unsafe {
        settings_page::prepare(
            set,
            abs(found.render_rva),
            page_byte,
            page,
            hook_log.clone(),
        )
    }
    .and_then(|()| settings_sidebar::prepare_list_call(rows, host.clone(), hook_log.clone()));
    if let Err(e) = prepared {
        let _ = set.roll_back(before);
        return off(&e.to_string());
    }
    // The pane's title is a nicety: a miss logs its own line and nothing else.
    match scan.settings_title() {
        Ok(t) => {
            let at = set.len();
            // SAFETY: as above.
            if let Err(e) = unsafe {
                settings_title::prepare(set, abs(t.rva), abs(t.target.title_rva), host, hook_log)
            } {
                let _ = set.roll_back(at);
                log.log(&format!("settings title: off ({e})"));
            }
        }
        Err(e) => log.log(&format!("settings title: off ({e})")),
    }
    Some(LinuxSettings {
        list_call: sidebar.rva,
        load,
        base,
    })
}

/// The settings section on macOS (P.89): as [`prepare_linux_settings`], with every client function
/// that returns through `x8` called through a thunk (`crate::macos::call::sret_thunk`). An extra
/// that is not found (text fields, frame requests, the dismiss stack) stays off with a log line;
/// the page works without it.
#[cfg(target_os = "macos")]
pub fn prepare_macos_settings(
    log: &Logger,
    set: &mut crate::hook::HookSet,
    scan: &crate::hooks::found::Scan<'_>,
    base: usize,
    image_end: usize,
) -> Option<MacSettings> {
    use crate::hooks::found::SidebarList;
    use crate::hooks::{element, settings_page, settings_sidebar, switch};
    let abs = |rva: u32| base + rva as usize;
    let off = |why: &str| -> Option<MacSettings> {
        log.log(&format!("settings page: off ({why})"));
        None
    };
    let found = match structural_settings_page() {
        Ok(found) => found,
        Err(e) => return off(&e),
    };
    let (builders, string, sidebar, clicks) = match scan.element_builders().and_then(|b| {
        Ok((
            b,
            scan.element_text()?,
            scan.settings_sidebar()?,
            scan.element_clicks()?,
        ))
    }) {
        Ok(all) => all,
        Err(e) => return off(&e.to_string()),
    };
    if sidebar.target.list != SidebarList::Register {
        return off(&format!(
            "the sidebar's list is caught as {:?}, not a blr",
            sidebar.target.list
        ));
    }
    let build = Some(scan.build);
    let (Some(switch_layout), Some(page_byte), Some(captures)) = (
        switch::layout_for_build(build),
        settings_page::page_byte_for_build(build),
        settings_sidebar::captures_for_build(build),
    ) else {
        return off("no layouts for this build");
    };
    // `Builders::at` and `Switches::at` call their functions through thunks on arm64; the
    // sidebar's row functions are given theirs here.
    let thunk = |rva: u32| element::returns_through_slot(abs(rva));
    let (row, clone_context, clone_weak) = (
        thunk(sidebar.target.row_rva),
        sidebar.target.clone_context_rva.map(thunk),
        thunk(sidebar.target.clone_weak_rva),
    );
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
    // The page's styling (card backgrounds, spacing, the filled layout) is applied the same way as
    // on Linux; on arm64 `StyleRefinement::default` returns through the slot, which `Styling::at`
    // calls it through a thunk for. The `style` and `interactivity` getters and
    // `__rust_alloc` return a single value, so they are called as they are.
    let builders = match scan
        .element_styling()
        .and_then(|styling| Ok((styling, scan.element_layout()?)))
    {
        // SAFETY: each address is the unique match of that function's locator in this image (or,
        // for the default style, a thunk calling it), and the style's layout was located in it.
        Ok((styling, _)) => unsafe {
            builders
                .with_styling(element::Styling::at(
                    abs(styling.rva),
                    abs(styling.target.interactivity_rva),
                    abs(styling.target.default_style_rva),
                    abs(styling.target.alloc_rva),
                ))
                .with_layout()
        },
        Err(e) => {
            log.log(&format!("settings page: unstyled ({e})"));
            builders
        }
    };
    let builders = match text_inputs(scan, base) {
        Ok(inputs) => {
            log.log("settings page: text fields on, not run on a Mac before");
            builders.with_inputs(inputs.with_area(text_area(log, &thunk)))
        }
        Err(e) => {
            log.log(&format!("settings page: no text fields ({e})"));
            builders
        }
    };
    // Frame requests: `frame_schedule(window, word)` and `App::notify(app, index, version)` return
    // nothing large, so they are called as they are; the boxed closure's `call_once` takes `(data,
    // window, app)` the same way on arm64.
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
            log.log(&format!("settings page: no frame requests ({e})"));
            None
        }
    };
    let transitions =
        std::sync::Mutex::new(crate::ui::transitions::Transitions::new(frames.is_some()));
    // The dismiss stack: the entry's builder fills its config through `x8`, so it is called
    // through a thunk while its code (where the closure's vtable is read) stays its own;
    // `register(config, window, app)` takes it as it is.
    let dismiss = match scan.dismiss_stack() {
        // SAFETY: each address is the unique match of its locator in this image, and the thunk
        // calls the builder the arm64 way.
        Ok((build, register)) => unsafe {
            crate::hooks::dismiss::Dismiss::called_through(
                &crate::hooks::ProcessMemory,
                abs(build),
                thunk(build),
                abs(register),
                settings_page::on_dismiss,
            )
        }
        .or_else(|| {
            log.log("settings page: no dismiss stack (the builder's closure vtable is not read)");
            None
        }),
        Err(e) => {
            log.log(&format!("settings page: no dismiss stack ({e})"));
            None
        }
    };
    let hook_log: crate::hooks::guard::LogFn =
        std::sync::Arc::new(|l: &str| Logger::from_env().log(l));
    let host = match settings_host_of_process() {
        Ok(host) => host,
        Err(e) => return off(&e),
    };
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
    // SAFETY: each address is the unique match of its locator in this image (or a thunk calling
    // it), and the vtable is the one the row builder loads.
    let rows = unsafe {
        let function = |at: usize| std::mem::transmute::<usize, element::Two>(at);
        settings_sidebar::Sidebar::new(
            &crate::hooks::ProcessMemory,
            settings_sidebar::Functions {
                row: std::mem::transmute::<usize, settings_sidebar::RowFn>(row),
                push: function(abs(sidebar.target.push_rva)),
                push_grows: sidebar.target.push_grows,
                clone_context: clone_context.map(function),
                clone_weak: function(clone_weak),
            },
            abs(sidebar.target.row_vtable_rva),
            captures,
        )
    };
    let rows = match rows {
        Ok(rows) => rows,
        Err(e) => return off(&format!("sidebar: {e:?}")),
    };
    let before = set.len();
    // SAFETY: the render is the unique match of its locator in this image; its entry takes the
    // arm64 call through a stub that moves `x8` first.
    let prepared = unsafe {
        settings_page::prepare(
            set,
            abs(found.render_rva),
            page_byte,
            page,
            hook_log.clone(),
        )
    }
    .and_then(|()| settings_sidebar::prepare_list_call(rows, host.clone(), hook_log.clone()));
    if let Err(e) = prepared {
        let _ = set.roll_back(before);
        return off(&e.to_string());
    }
    // The pane's title is a nicety: a miss logs its own line and nothing else.
    match scan.settings_title() {
        Ok(t) => {
            let at = set.len();
            // SAFETY: the header and the title function are unique matches of their locators in
            // this image; their entries take the arm64 calls through stubs that move `x8` first.
            if let Err(e) = unsafe {
                crate::hooks::settings_title::prepare(
                    set,
                    abs(t.rva),
                    abs(t.target.title_rva),
                    host,
                    hook_log,
                )
            } {
                let _ = set.roll_back(at);
                log.log(&format!("settings title: off ({e})"));
            }
        }
        Err(e) => log.log(&format!("settings title: off ({e})")),
    }
    Some(MacSettings {
        list_call: sidebar.rva,
        base,
        image_end,
    })
}

/// A prepared macOS settings section, to finish once its set is installed.
#[cfg(target_os = "macos")]
pub struct MacSettings {
    list_call: u32,
    base: usize,
    image_end: usize,
}

/// Points the sidebar's list call at PhoeCord's section, once the page render it opens is hooked.
#[cfg(target_os = "macos")]
pub fn start_macos_settings(log: &Logger, s: MacSettings) {
    let site = s.base + s.list_call as usize;
    // SAFETY: `site` is the sidebar render's `blr` to the list's method in this client
    // (`SidebarList::Register` checked), and the section's state is prepared.
    match unsafe { crate::hooks::settings_sidebar::redirect_blr(site, s.image_end) } {
        Ok(()) => log.log(&format!(
            "settings sidebar: list caught at the render's blr (rva {:#x})",
            s.list_call
        )),
        Err(e) => log.log(&format!(
            "settings sidebar: not installed ({e}); PhoeCord's pages cannot be opened"
        )),
    }
}

/// The settings section's render and switch row functions from the structural locators (Linux
/// and macOS, where the Windows AOBs do not apply).
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub fn structural_settings_page() -> Result<crate::locators::settings_page::SettingsPage, String> {
    let fns = match crate::structural::current().map(|s| s.targets.settings_page.clone()) {
        Some(Ok(fns)) => fns,
        Some(Err(e)) => return Err(format!("structural locator missed: {e}")),
        None => return Err("no structural locators on this build".to_owned()),
    };
    crate::locators::settings_page::SettingsPage::from_rvas(fns)
        .ok_or_else(|| "an rva does not fit".to_owned())
}

/// A prepared Linux settings section, to finish once its set is installed.
#[cfg(target_os = "linux")]
pub struct LinuxSettings {
    list_call: u32,
    /// The instruction that loads the call's register, its bytes and the register.
    load: (usize, Vec<u8>, u8),
    base: usize,
}

/// Points the sidebar's list call at PhoeCord's section, once the page render it opens is hooked.
#[cfg(target_os = "linux")]
pub fn start_linux_settings(log: &Logger, s: LinuxSettings) {
    let (load, bytes, reg) = s.load;
    // SAFETY: `load` loads the register of the sidebar render's list call of this client
    // (`SidebarList::Register` checked, `dyn_call_load` found it), and the section's state is
    // prepared.
    match unsafe { crate::hooks::settings_sidebar::redirect_dyn_call(load, &bytes, reg) } {
        Ok(()) => log.log(&format!(
            "settings sidebar: list caught at the render's call (rva {:#x}, load rva {:#x} redirected)",
            s.list_call,
            load - s.base
        )),
        Err(e) => log.log(&format!(
            "settings sidebar: not installed ({e}); PhoeCord's pages cannot be opened"
        )),
    }
}

/// The client's text field, or why it is a label on this launch. On macOS it is one until a live
/// test ([`crate::hooks::skip`], `text_fields`).
///
/// The field's constructor (`cx.new`, `(app, window)` with the entity out), the element over it,
/// its `into_any_element` and `FieldState::value` return through the slot, which arm64 passes in
/// `x8`: each is called through a thunk there. `Entity::read` returns a pointer and
/// `__rust_dealloc` nothing, so they are called as they are.
fn text_inputs(
    scan: &crate::hooks::found::Scan<'_>,
    base: usize,
) -> Result<crate::hooks::input::Inputs, String> {
    #[cfg(target_os = "macos")]
    if let Some(why) = crate::hooks::skip::not_run_on_mac("text_fields") {
        return Err(why);
    }
    let bar_len = crate::hooks::input::bar_len_for_build(Some(scan.build))
        .ok_or("the text field's size is not known on this build")?;
    let input = scan.element_input().map_err(|e| e.to_string())?;
    let abs = |rva: u32| base + rva as usize;
    let slot = |rva: u32| crate::hooks::element::returns_through_slot(abs(rva));
    // SAFETY: each address is the unique match of that function's locator in this image, or a
    // thunk calling it the arm64 way.
    Ok(unsafe {
        crate::hooks::input::Inputs::at(
            slot(input.rva),
            slot(input.target.bar_rva),
            slot(input.target.into_any_rva),
            abs(input.target.read_rva),
            slot(input.target.value_rva),
            abs(input.target.dealloc_rva),
            bar_len,
        )
    })
}

/// The theme's background picture (3.1.4): registered when the element, style and image builders
/// are all found. What it draws is set by [`apply_background`].
pub fn background_surface(
    hooks: &mut crate::hooks::view_wrap::ViewHooks,
    scan: &crate::hooks::found::Scan<'_>,
    base: usize,
    log: &Logger,
) {
    use crate::hooks::{background, element};
    let abs = |rva: u32| base + rva as usize;
    let found = (|| {
        let builders = scan.element_builders().map_err(|e| e.to_string())?;
        let styling = scan.element_styling().map_err(|e| e.to_string())?;
        scan.element_layout().map_err(|e| e.to_string())?;
        let mut images = background_images(scan, base)?;
        // The picture is built with GPUI's `img` where that is located too: its `object_fit` can
        // be set to cover (the client's image element, which built it alone on Windows Stable
        // 2.0.101989, always fits whole), #1151.
        if images.img.is_none() {
            match located_img_picture(base) {
                Ok(img) => images = images.with_img(img),
                Err(e) => log.log(&format!(
                    "background: no GPUI img, the picture is fitted whole ({e})"
                )),
            }
        }
        Ok::<_, String>((builders, styling, images))
    })();
    let (found, styling, images) = match found {
        Ok(found) => found,
        Err(e) => {
            log.log(&format!("background: off ({e})"));
            return;
        }
    };
    // SAFETY: each address is the unique match of that function's locator in this image, and the
    // style's layout was located in it.
    let builders = unsafe {
        element::Builders::at(
            abs(found.rva),
            abs(found.target.push_child_rva),
            abs(found.target.into_any_rva),
        )
        .with_styling(element::Styling::at(
            abs(styling.rva),
            abs(styling.target.interactivity_rva),
            abs(styling.target.default_style_rva),
            abs(styling.target.alloc_rva),
        ))
        .with_layout()
        .with_images(images)
    };
    let hook_log: crate::hooks::guard::LogFn =
        std::sync::Arc::new(|l: &str| Logger::from_env().log(l));
    // SAFETY: the builders are the client's own, with styling, layout and images, and the client
    // is only given to the view-render wrap, on the root view's render.
    let client =
        unsafe { background::WrapClient::new(builders, crate::hooks::ProcessMemory, hook_log) };
    background::add(hooks, client);
    BACKGROUND_ON.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Whether the background surface (3.1.4) is registered: the theme's `[background]` is then
/// served and drawn.
pub static BACKGROUND_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The client's `Svg` builders, for the icon buttons.
pub fn located_icons(base: usize) -> Result<crate::hooks::element::Icons, String> {
    use crate::hooks::element::{Icons, Two};
    let found = crate::structural::current()
        .ok_or("no structural locators")?
        .targets
        .tweaks
        .svg
        .as_ref()
        .map_err(Clone::clone)?;
    // SAFETY: each address is the structural locator's match for that function in this image.
    Ok(unsafe {
        Icons {
            new: std::mem::transmute::<usize, Two>(crate::hooks::element::returns_through_slot(
                base + found.new,
            )),
            path: std::mem::transmute::<
                usize,
                unsafe extern "C-unwind" fn(usize, usize, *const u8, usize),
            >(crate::hooks::element::returns_through_slot(
                base + found.path,
            )),
            into_any: std::mem::transmute::<usize, Two>(
                crate::hooks::element::returns_through_slot(base + found.into_any),
            ),
            style_box: found.style_box,
            size: found.size,
        }
    })
}

pub(crate) fn apply_background(theme: &crate::theme::Theme, covered: bool, log: &Logger) {
    use crate::theme::serve::PictureServer;
    static SERVER: std::sync::OnceLock<Option<PictureServer>> = std::sync::OnceLock::new();
    if !crate::worker::BACKGROUND_ON.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    crate::hooks::background::set_cover(
        theme
            .background
            .as_ref()
            .is_none_or(|b| b.fit == crate::theme::BackgroundFit::Cover),
    );
    crate::hooks::background::set_ground(theme.background.as_ref().and_then(|b| b.color));
    // An animated picture or an effect that is shown behind the client already.
    let image = theme
        .background
        .as_ref()
        .and_then(|b| b.image.as_ref())
        .filter(|_| !covered);
    let file = match image {
        Some(crate::theme::Picture::File(path)) => Some(path),
        Some(crate::theme::Picture::Url(url)) => {
            // An https link: the client's image element loads it itself, no server needed.
            if let Some(Some(server)) = SERVER.get() {
                let _ = server.set(None);
            }
            crate::hooks::background::set_url(Some(url));
            log.log(&format!("background: {url}"));
            return;
        }
        None => None,
    };
    let Some(file) = file else {
        if let Some(Some(server)) = SERVER.get() {
            let _ = server.set(None);
        }
        crate::hooks::background::set_url(None);
        return;
    };
    let server = SERVER.get_or_init(|| match PictureServer::start() {
        Ok(server) => Some(server),
        Err(e) => {
            log.log(&format!("background: off (no loopback server: {e})"));
            None
        }
    });
    let Some(server) = server else {
        return;
    };
    match server.set(Some(file)) {
        Ok(url) => {
            crate::hooks::background::set_url(url.as_deref());
            log.log(&format!("background: {}", file.display()));
        }
        Err(e) => {
            crate::hooks::background::set_url(None);
            log.log(&format!("background: not drawn ({e})"));
        }
    }
}
