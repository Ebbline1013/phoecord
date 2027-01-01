//! What stands behind PhoeCord's settings pages on the running Phoenix (task 2.3.3): where
//! their rows come from and what a click does.
//!
//! The loader reads `config.toml` itself ([`phoecord_transport::config`]) and writes edits
//! straight back to it; there is no engine and no proxy to ask. [`Host::section`] lays out the
//! page the sidebar opened ([`crate::ui::section`], rebuilt at most once in [`FRESH`]);
//! [`Host::section_press`] runs what a click on it asks for.
//!
//! **Windows' dialogs** (a theme, a backup; [`crate::ui::file_dialog`]) and the slow work after
//! them run on a thread of PhoeCord's, one at a time, never the client's UI thread.
//! `comdlg32` and `user32` are loaded only then: the loader sideloads as a system DLL and must
//! not add imports.
//!
//! The pages are rebuilt after every click and every thread. **Not run on Phoenix** (2.5.1).

use super::settings_sidebar::PhoeCordPage;
use crate::hooks::guard::LogFn;
use crate::hooks::section_draw::{Presses, SWITCH_KEYS};
use crate::hooks::settings_sidebar::Labels;
use crate::log::Logger;
use crate::theme::{fetch, icon_packs, link, looks};
use crate::ui::section::{self, Effect, FieldId, Node, Pending, SectionPage, State};
use crate::ui::settings;
use crate::ui::system::Desktop;
use crate::ui::{backup, file_dialog, phoecord_page, themes, themes_page};
use phoecord_i18n::Localizer;
use phoecord_transport::config::{Config, Paths};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// How long a built page is drawn before it is built again.
pub const FRESH: Duration = Duration::from_secs(1);

/// `key`'s string, or `fallback` where no language has it yet.
fn text_or(tr: &Localizer, key: &str, fallback: &str) -> String {
    tr.try_t(key).unwrap_or_else(|| fallback.to_string())
}

/// A localized string with named values put in, as the pages ask for them.
fn localized(tr: &Localizer) -> impl Fn(&str, &[(&str, &str)]) -> String + '_ {
    move |key, args| {
        if args.is_empty() {
            tr.t(key)
        } else {
            let mut fluent = phoecord_i18n::Args::new();
            for (name, value) in args {
                fluent.set(*name, *value);
            }
            tr.t_args(key, &fluent)
        }
    }
}

#[derive(Default)]
struct Cache {
    labels: Option<(Instant, Labels)>,
    /// The config as the draws last read it, or why it would not read
    /// ([`Host::drawn_config`]).
    config: Option<(Instant, Result<Arc<Config>, String>)>,
    /// The page of PhoeCord's section last laid out.
    section: Option<(Instant, SectionPage, Arc<Vec<Node>>)>,
}

/// The settings pages' host. One for the process.
pub struct Host {
    paths: Paths,
    log: LogFn,
    cache: Mutex<Cache>,
    /// What PhoeCord's pages remember between draws.
    state: Mutex<State>,
    presses: Mutex<Presses>,
    /// A thread with a dialog or slow work is running.
    busy: AtomicBool,
    /// Threads whose answer the page waits for: background work.
    working: AtomicUsize,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Host {
    pub fn new(paths: Paths, log: LogFn) -> Arc<Host> {
        Arc::new(Host {
            paths,
            log,
            cache: Mutex::default(),
            state: Mutex::default(),
            presses: Mutex::default(),
            busy: AtomicBool::new(false),
            working: AtomicUsize::new(0),
        })
    }

    fn themes_dir(&self) -> PathBuf {
        themes_page::folder(&self.paths)
    }

    fn theme_file(&self) -> PathBuf {
        themes_page::active_file(&self.paths)
    }

    /// The Quick CSS file, next to `config.toml`.
    fn quick_css_file(&self) -> PathBuf {
        crate::theme::quick::path(&self.paths.config)
    }

    /// The config as it stands in `config.toml` now.
    fn config(&self) -> Config {
        self.config_state().unwrap_or_default()
    }

    /// [`Host::config`], with a file that is there but unreadable or broken told apart from
    /// one that is not there yet ([`settings::load_or_default`]).
    fn config_state(&self) -> Result<Config, String> {
        settings::load_or_default(&self.paths.config)
    }

    /// The config the pages are drawn from: read at most once in [`FRESH`], a broken file
    /// kept as its error so the page can warn and disable itself. An edit of PhoeCord's own
    /// clears it ([`Host::commit_own`]), so the next draw sees the edit at once.
    fn drawn_config(&self) -> Result<Arc<Config>, String> {
        if let Some((at, config)) = &lock(&self.cache).config
            && at.elapsed() < FRESH
        {
            return config.clone();
        }
        let config = self.config_state().map(Arc::new);
        lock(&self.cache).config = Some((Instant::now(), config.clone()));
        config
    }

    /// [`Host::config`] for a backup: a file that does not read is an error, not the defaults.
    fn config_as_saved(&self) -> Result<Config, backup::BackupError> {
        // Nothing was ever saved: the defaults are what the user has. A file that is there
        // but does not read is an error, never the defaults.
        self.config_state().map_err(backup::BackupError::Config)
    }

    fn strings(&self) -> Localizer {
        Localizer::new(&settings::language(&self.config()))
    }

    pub fn sidebar_labels(&self) -> Option<Labels> {
        if let Some((at, labels)) = lock(&self.cache).labels
            && at.elapsed() < FRESH
        {
            return Some(labels);
        }
        let tr = self.strings();
        let labels = Labels::new(&|key| tr.t(key))?;
        lock(&self.cache).labels = Some((Instant::now(), labels));
        Some(labels)
    }

    /// Whether the page drawn last may be out of date: an answer is still to come, or one came
    /// since. The client does not render the view again by itself, so the draw asks for the next
    /// frame while this holds.
    pub fn stale(&self) -> bool {
        // In this order: a thread drops the page before it counts itself out.
        self.working.load(Ordering::Acquire) != 0 || lock(&self.cache).section.is_none()
    }

    /// The next [`Host::section`] builds its page again.
    fn forget(&self) {
        let mut cache = lock(&self.cache);
        cache.section = None;
        cache.config = None;
    }

    /// The keys PhoeCord's pages report their clicks with.
    pub fn presses(&self) -> MutexGuard<'_, Presses> {
        lock(&self.presses)
    }

    /// The page `which` of PhoeCord's section as it is now.
    pub fn section(self: &Arc<Host>, which: SectionPage) -> Arc<Vec<Node>> {
        if let Some((at, page, nodes)) = &lock(&self.cache).section
            && *page == which
            && at.elapsed() < FRESH
        {
            return nodes.clone();
        }
        let nodes = Arc::new(self.lay_out(which));
        lock(&self.cache).section = Some((Instant::now(), which, nodes.clone()));
        nodes
    }

    fn lay_out(&self, which: SectionPage) -> Vec<Node> {
        let (config, broken) = match self.drawn_config() {
            Ok(config) => (config, None),
            Err(why) => (Arc::new(Config::default()), Some(why)),
        };
        let lang = settings::language(&config);
        let tr = Localizer::new(&lang);
        let ui = localized(&tr);
        let mut state = lock(&self.state);
        state.enter(which);
        // A broken `config.toml` warns on the page and disables its settings
        // ([`State::press`]); the defaults laid out under the warning are not the user's.
        state.config_broken = broken.map(|why| {
            let head = text_or(
                &tr,
                "phoenix-section-config-broken",
                "config.toml could not be read, so these settings are disabled until it is fixed.",
            );
            format!("{head} ({why})")
        });
        match which {
            SectionPage::PhoeCord => section::phoecord(&state, &config, &ui),
            SectionPage::Themes => {
                let model = themes_page::page(
                    &self.paths,
                    &|key| tr.t(key),
                    crate::ui::theme_hint::conflict(),
                );
                section::themes(&state, model, &ui)
            }
            SectionPage::Backup => section::backup(&state, &ui),
        }
    }

    /// The pages the sidebar lists: PhoeCord's own three.
    pub fn sidebar_pages(self: &Arc<Host>) -> Vec<PhoeCordPage> {
        PhoeCordPage::ALL.to_vec()
    }

    /// A switch row of PhoeCord's pages shares the client's switch handler; its keys
    /// start at [`SWITCH_KEYS`]. Anything else is the client's own switch.
    pub fn click(self: &Arc<Host>, key: usize, on: bool) {
        if key >= SWITCH_KEYS {
            self.section_press(key - SWITCH_KEYS, on);
        }
    }

    pub fn section_press(self: &Arc<Host>, key: usize, on: bool) {
        let Some(press) = self.presses().clicked(key) else {
            return;
        };
        let effect = lock(&self.state).press(&press, on);
        if let Some(effect) = effect {
            self.run(effect);
        }
        lock(&self.cache).section = None;
    }

    pub fn opening(&self) -> u64 {
        lock(&self.state).opening()
    }

    pub fn modal_open(&self) -> bool {
        lock(&self.state).modal_open()
    }

    pub fn close_modal(&self) -> bool {
        let closed = lock(&self.state).escape();
        if closed {
            lock(&self.cache).section = None;
        }
        closed
    }

    pub fn section_typed(self: &Arc<Host>, id: &FieldId, text: &str) {
        let effect = lock(&self.state).typed(id, text);
        if let Some(effect) = effect {
            self.run(effect);
        }
        lock(&self.cache).section = None;
    }

    fn run(self: &Arc<Host>, effect: Effect) {
        match effect {
            Effect::Quick(action) => {
                if let Err(e) = phoecord_page::run(action, &self.paths, &Desktop) {
                    let tr = self.strings();
                    self.tell(true, vec![e.text(&|key| tr.t(key))]);
                }
            }
            Effect::Link(url) => {
                use crate::ui::system::System as _;
                if let Err(e) = Desktop.open(std::ffi::OsStr::new(&url)) {
                    let tr = self.strings();
                    self.tell(true, vec![format!("{} ({e})", tr.t("phoenix-pc-err-open"))]);
                }
            }
            Effect::Own(edit) => {
                if let Err(why) = self.commit_own(&edit) {
                    self.tell(true, vec![why]);
                }
            }
            Effect::FingerprintLock(on) => {
                // The ask runs on PhoeCord's thread (the OS prompt takes its time); the
                // switch shows the state asked for meanwhile. When the ask never starts
                // (another thread is busy), the switch goes back to the file's state.
                if !self.background(move |host| host.toggle_fingerprint(on)) {
                    lock(&self.state).fingerprint_pending = None;
                }
            }
            Effect::SelectTheme(id) => {
                if let Err(why) = self.pick_theme(&id) {
                    self.tell(true, vec![why]);
                }
            }
            Effect::ThemeAction(action) => self.theme_action(action),
            Effect::ThemeLook(link) => {
                self.background(move |host| host.look_at_theme(&link));
            }
            Effect::ThemeInstall(found) => {
                self.background(move |host| host.install_theme(&found));
            }
            Effect::ThemeUpdate(id) => {
                self.background(move |host| host.update_theme(&id));
            }
            Effect::ThemeAuto { id, on } => {
                if let Err(e) = link::set_auto(&self.themes_dir(), &id, on) {
                    let tr = self.strings();
                    self.tell(true, vec![e.text(&localized(&tr))]);
                }
            }
            Effect::IconPackInstall(link) => {
                self.background(move |host| host.install_icons(Some(&link)));
            }
            Effect::IconPackFile => {
                self.background(|host| host.install_icons(None));
            }
            Effect::BackdropPick => {
                self.background(|host| host.pick_video());
            }
            Effect::Wallpapers => {
                // The press already opened the list as "looking": when the look never
                // starts, close it again instead of leaving it looking for good.
                if !self.background(|host| host.find_wallpapers()) {
                    lock(&self.state).wallpapers = None;
                }
            }
            Effect::IconPackRemove(id) => {
                self.background(move |host| host.remove_icons(&id));
            }
            Effect::QuickCss(css) => {
                // The live reload applies it within two seconds: not at every key.
                if let Err(e) = themes_page::save_quick(&self.paths, &css) {
                    let tr = self.strings();
                    let title = tr.t("phoenix-settings-save-failed");
                    self.tell(true, vec![title, e.to_string()]);
                }
            }
            Effect::QuickCssOpen => {
                if let Err(why) = themes_page::open_quick(&self.paths, &Desktop) {
                    let tr = self.strings();
                    self.tell(true, vec![tr.t("phoenix-pc-err-open"), why]);
                }
            }
            Effect::Export => {
                self.background(|host| host.export());
            }
            Effect::PickBackup => {
                self.background(|host| host.pick_backup());
            }
            Effect::Restore(plan) => self.restore(&plan),
        }
    }

    fn tell(&self, failed: bool, lines: Vec<String>) {
        if failed {
            (self.log)(&format!("settings page: {}", lines.join(" ")));
        }
        lock(&self.state).tell(failed, lines);
    }

    fn commit_own(&self, edit: &phoecord_page::Edit) -> Result<(), String> {
        let saved = phoecord_page::file_commit(&self.paths.config, edit).map(drop);
        saved.map_err(|e| {
            let tr = self.strings();
            e.text(&|key| tr.t(key))
        })?;
        // The next draw reads the edit, not the config cached before it.
        lock(&self.cache).config = None;
        if matches!(
            edit,
            phoecord_page::Edit::ThemeSchedule(_)
                | phoecord_page::Edit::Backdrop(_)
                | phoecord_page::Edit::Looks(_)
        ) {
            // Before the frame this click draws, not at the watcher's next poll.
            crate::theme::RELOAD.now();
        }
        Ok(())
    }

    /// The config the fingerprint lock is written to: the main one, while a profile's
    /// own `config.toml` is the one this process reads (`PHOECORD_MAIN_CONFIG`). The lock
    /// is the whole install's, and a profile's file is overwritten from the main one at
    /// the next start, so writing only the profile's would lose the change.
    fn fingerprint_main_config(&self) -> Option<PathBuf> {
        std::env::var_os(phoecord_core::profile::ENV_MAIN_CONFIG)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .filter(|main| *main != self.paths.config)
    }

    /// The fingerprint lock turned `on` or off: only after the OS verifies the person
    /// at the keyboard, either way. Turning it on first asks whether verification can
    /// be had on this computer at all, so nobody locks themselves out with a reader
    /// that is not there. Without a pass nothing is written and the page says so; the
    /// switch then shows the file's state again.
    fn toggle_fingerprint(&self, on: bool) {
        self.toggle_fingerprint_with(
            on,
            phoecord_core::biometric::availability,
            phoecord_core::biometric::verify,
        );
    }

    fn toggle_fingerprint_with(
        &self,
        on: bool,
        availability: impl FnOnce() -> Result<(), String>,
        verify: impl FnOnce(&str) -> phoecord_core::biometric::Outcome,
    ) {
        use phoecord_core::biometric::Outcome;
        /// However the ask ends, even by a panic, the switch stops showing it.
        struct Settled<'a>(&'a Host);
        impl Drop for Settled<'_> {
            fn drop(&mut self) {
                lock(&self.0.state).fingerprint_pending = None;
            }
        }
        let _settled = Settled(self);
        let tr = self.strings();
        let ui = localized(&tr);
        if on && let Err(why) = availability() {
            let line = ui("phoenix-pc-fingerprint-err-unavailable", &[("why", &why)]);
            self.tell(true, vec![line]);
            return;
        }
        match verify(&tr.t("cli-fingerprint-reason")) {
            Outcome::Verified => {}
            Outcome::Unavailable(why) => {
                let line = ui("phoenix-pc-fingerprint-err-unavailable", &[("why", &why)]);
                self.tell(true, vec![line]);
                return;
            }
            Outcome::Cancelled => {
                self.tell(true, vec![tr.t("phoenix-pc-fingerprint-err-failed")]);
                return;
            }
            Outcome::Failed(why) => {
                (self.log)(&format!("settings page: fingerprint verification: {why}"));
                self.tell(true, vec![tr.t("phoenix-pc-fingerprint-err-failed")]);
                return;
            }
        }
        if let Err(why) = self.commit_fingerprint(on) {
            self.tell(true, vec![why]);
        }
    }

    /// The verified change written: to the main config in a profile
    /// ([`Host::fingerprint_main_config`]), and to this process's own as well, so the
    /// page drawn from it shows the new state before the next start syncs them.
    fn commit_fingerprint(&self, on: bool) -> Result<(), String> {
        let edit = phoecord_page::Edit::FingerprintLock(on);
        let write = |path: &std::path::Path| {
            phoecord_page::file_commit(path, &edit)
                .map(drop)
                .map_err(|e| {
                    let tr = self.strings();
                    e.text(&|key| tr.t(key))
                })
        };
        if let Some(main) = self.fingerprint_main_config() {
            write(&main)?;
        }
        write(&self.paths.config)?;
        // The next draw reads the edit, not the config cached before it.
        lock(&self.cache).config = None;
        Ok(())
    }

    fn pick_theme(&self, id: &str) -> Result<(), String> {
        use crate::ui::theme_schedule::{Now, pick};
        let config = self.config();
        let dir = self.themes_dir();
        match pick(&config, &self.paths.config, &dir, id, Now::read()) {
            // Before the frame this click draws, not at the watcher's next poll.
            Ok(None) => {
                crate::theme::RELOAD.now();
                Ok(())
            }
            Ok(Some(edit)) => self.commit_own(&phoecord_page::Edit::ThemeSchedule(edit)),
            Err(e) => Err(e.to_string()),
        }
    }

    /// Runs `work` on a thread of PhoeCord's, unless one is running; the pages are built again
    /// after it. `false` when it did not start (one is running, or no thread could be made):
    /// the page says so, and the caller undoes whatever state it changed for the work.
    fn background(self: &Arc<Host>, work: impl FnOnce(&Host) + Send + 'static) -> bool {
        /// Also when the work panics: the page must not stay busy.
        struct Done(Arc<Host>);
        impl Drop for Done {
            fn drop(&mut self) {
                let host = &self.0;
                host.busy.store(false, Ordering::Release);
                host.forget();
                host.working.fetch_sub(1, Ordering::AcqRel);
            }
        }
        if self.busy.swap(true, Ordering::AcqRel) {
            self.tell_busy();
            return false;
        }
        self.working.fetch_add(1, Ordering::AcqRel);
        let done = Done(self.clone());
        // Without a thread the closure, and `done` in it, is dropped: the page is free again.
        // A panic in the work is said on the page and in the log, not swallowed:
        // the click did something, and it failed.
        let started = std::thread::Builder::new()
            .name("phoecord-settings".into())
            .spawn(move || {
                let host = done.0.clone();
                if let Err(payload) =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(&done.0)))
                {
                    let why = crate::log::panic_reason(&*payload);
                    (host.log)(&format!("settings page: background work panicked: {why}"));
                    let tr = host.strings();
                    let line = text_or(
                        &tr,
                        "phoenix-section-failed",
                        "That did not work. The log says why.",
                    );
                    host.tell(true, vec![line]);
                }
            })
            .is_ok();
        if !started {
            self.tell_busy();
        }
        started
    }

    /// The click did nothing because the host's thread is busy: say so on the page instead
    /// of leaving the click silent.
    fn tell_busy(&self) {
        let tr = self.strings();
        let line = text_or(
            &tr,
            "phoenix-section-busy",
            "Something else is still running. Try again in a moment.",
        );
        self.tell(true, vec![line]);
    }

    fn theme_action(self: &Arc<Host>, action: themes_page::Action) {
        let tr = self.strings();
        let ui = localized(&tr);
        match action {
            themes_page::Action::OpenFolder => {
                if let Err(why) = themes_page::open_folder(&self.paths, &Desktop) {
                    self.tell(true, vec![tr.t("phoenix-pc-err-open"), why]);
                }
            }
            themes_page::Action::LoadMissing => match themes::load_missing(&self.themes_dir()) {
                Ok(added) if added.is_empty() => {
                    self.tell(false, vec![tr.t("phoenix-section-themes-complete")]);
                }
                Ok(added) => {
                    let names = added.join(", ");
                    let line = ui("phoenix-section-themes-added", &[("names", &names)]);
                    self.tell(false, vec![line]);
                }
                Err(e) => self.tell(true, vec![e.to_string()]),
            },
            themes_page::Action::ImportCss => {
                self.background(|host| host.import_theme());
            }
        }
    }

    fn pick_video(&self) {
        use crate::backdrop::{limits, settings::Edit};
        let title = self.strings().t("phoenix-themes-backdrop-video-title");
        let patterns = limits::EXTENSIONS.map(|e| format!("*.{e}")).join(";");
        let Some(path) = file_dialog::open(&title, ("Video", &patterns)) else {
            return;
        };
        if let Err(why) = self.commit_own(&phoecord_page::Edit::Backdrop(Edit::Video(path))) {
            self.tell(true, vec![why]);
        }
    }

    fn find_wallpapers(&self) {
        let found = crate::backdrop::wallpapers::find();
        if let Some(list) = &mut lock(&self.state).wallpapers {
            list.found = Some(found);
        }
    }

    fn import_theme(&self) {
        let tr = self.strings();
        let ui = localized(&tr);
        let title = tr.t("phoenix-themes-import-pick");
        let Some(path) = file_dialog::open(&title, ("CSS", "*.css")) else {
            return;
        };
        match themes_page::import_file(&self.paths, &path) {
            Ok(done) => {
                let mut lines = vec![ui("phoenix-section-theme-imported", &[("id", &done.id)])];
                let skipped = done.unsupported.len() + done.bad.len();
                if skipped > 0 {
                    let count = skipped.to_string();
                    lines.push(ui("phoenix-section-theme-skipped", &[("count", &count)]));
                }
                self.tell(false, lines);
            }
            Err(e) => self.tell(true, vec![e.text(&|key| tr.t(key))]),
        }
    }

    fn look_at_theme(&self, link: &str) {
        let get = fetch::get;
        match link::look(link, &get) {
            Ok(found) => {
                let mut state = lock(&self.state);
                // Only while the user still looks at the page that asked.
                if state.page() == Some(SectionPage::Themes) {
                    state.pending = Some(Pending::ThemeInstall(Box::new(found)));
                }
            }
            Err(e) => {
                let tr = self.strings();
                self.tell(true, vec![e.text(&localized(&tr))]);
            }
        }
    }

    fn install_theme(&self, found: &link::Preview) {
        let tr = self.strings();
        let ui = localized(&tr);
        match link::install(&self.themes_dir(), found) {
            Ok(id) => {
                (self.log)(&format!("settings page: theme {id} installed from a link"));
                lock(&self.state).theme_installed();
                let line = ui("phoenix-themes-link-installed", &[("name", &found.name)]);
                self.tell(false, vec![line]);
            }
            Err(e) => self.tell(true, vec![e.text(&ui)]),
        }
    }

    fn install_icons(&self, link: Option<&str>) {
        let tr = self.strings();
        let ui = localized(&tr);
        let read = match link {
            Some(link) => {
                let get = fetch::get;
                icon_packs::from_link(link, &get)
            }
            None => {
                let title = tr.t("phoenix-icon-packs-pick");
                let kind = ("Zip, manifest.json", "*.zip;*.json");
                let Some(path) = file_dialog::open(&title, kind) else {
                    return;
                };
                icon_packs::from_path(&path)
            }
        };
        let dir = icon_packs::folder(&self.paths.data);
        match read.and_then(|pack| Ok((icon_packs::install(&dir, &pack)?, pack))) {
            Ok((id, pack)) => {
                let (icons, refused) = (pack.icons.len(), pack.refused.len());
                (self.log)(&format!(
                    "settings page: icon pack {id}: {icons} icons, {refused} refused"
                ));
                if let Some(link) = link {
                    lock(&self.state).icons_installed(link);
                }
                let count = icons.to_string();
                let args = [("name", pack.name.as_str()), ("count", count.as_str())];
                let mut lines = vec![ui("phoenix-icon-packs-installed", &args)];
                if refused > 0 {
                    let count = refused.to_string();
                    lines.push(ui("phoenix-icon-packs-refused", &[("count", &count)]));
                }
                if self.icon_pack().as_deref() == Some(id.as_str()) {
                    crate::worker::show_icons(Some(&id), &Logger::from_env());
                }
                self.tell(false, lines);
            }
            Err(e) => self.tell(true, vec![e.text(&ui)]),
        }
    }

    fn icon_pack(&self) -> Option<String> {
        let config = Config::load(&self.paths.config).ok()?;
        looks::Looks::read(&config).icon_pack
    }

    fn remove_icons(&self, id: &str) {
        let tr = self.strings();
        let ui = localized(&tr);
        if self.icon_pack().as_deref() == Some(id) {
            let none = phoecord_page::Edit::Looks(looks::Edit::IconPack(None));
            if let Err(why) = self.commit_own(&none) {
                self.tell(true, vec![why]);
                return;
            }
        }
        match icon_packs::remove(&icon_packs::folder(&self.paths.data), id) {
            Ok(()) => self.tell(false, vec![ui("phoenix-icon-packs-removed", &[])]),
            Err(e) => self.tell(true, vec![e.text(&ui)]),
        }
    }

    fn update_theme(&self, id: &str) {
        let tr = self.strings();
        let ui = localized(&tr);
        let get = fetch::get;
        let (dir, active) = (self.themes_dir(), self.theme_file());
        match link::update(&dir, id, &active, false, &get) {
            Ok(done) => {
                (self.log)(&format!("settings page: theme {id}: {done:?}"));
                crate::theme::RELOAD.now();
                let page = themes::page(&dir, &active);
                let entry = page.entries.iter().find(|e| e.id == id);
                let name = entry.map_or(id, |e| e.name.as_str());
                self.tell(false, vec![done.text(name, &ui)]);
            }
            Err(e) => self.tell(true, vec![e.text(&ui)]),
        }
    }

    fn export(&self) {
        let tr = self.strings();
        let ui = localized(&tr);
        let title = tr.t("phoenix-backup-export-pick");
        let kind = ("PhoeCord backup", "*.toml");
        let Some(path) = file_dialog::save(&title, kind, backup::FILE_NAME, "toml") else {
            return;
        };
        let written = self.config_as_saved().and_then(|config| {
            backup::export_file(&path, &config, &self.theme_file(), &self.quick_css_file())
        });
        match written {
            Ok(done) => {
                let mut lines = vec![tr.t("phoenix-backup-exported")];
                if done.theme_left_out {
                    lines.push(tr.t("phoenix-backup-theme-left-out"));
                }
                if done.quick_css_left_out {
                    lines.push(text_or(
                        &tr,
                        "phoenix-backup-quick-css-left-out",
                        "The Quick CSS could not be read as text, so the backup has none of it.",
                    ));
                }
                self.tell(false, lines);
            }
            Err(e) => self.tell(true, vec![e.text(&ui)]),
        }
    }

    fn pick_backup(&self) {
        let tr = self.strings();
        let title = tr.t("phoenix-backup-import-pick");
        let Some(path) = file_dialog::open(&title, ("PhoeCord backup", "*.toml")) else {
            return;
        };
        let plan = self.config_as_saved().and_then(|config| {
            backup::plan_file(&path, &config, &self.theme_file(), &self.quick_css_file())
        });
        match plan {
            Ok(plan) => {
                let mut state = lock(&self.state);
                // Only while the user still looks at the page that asked.
                if state.page() == Some(SectionPage::Backup) {
                    state.pending = Some(Pending::Restore(Box::new(plan)));
                }
            }
            Err(e) => self.tell(true, vec![e.text(&localized(&tr))]),
        }
    }

    fn restore(&self, plan: &backup::Plan) {
        let restored = backup::file_restore(&self.paths, plan);
        // Also when only the theme failed: the settings are restored then.
        lock(&self.cache).config = None;
        // In the language the restore may just have set.
        let tr = self.strings();
        match restored {
            Ok(()) => {
                // A restored theme shows at once too; an unchanged file is left alone.
                crate::theme::RELOAD.now();
                let mut lines = vec![tr.t("phoenix-backup-restored")];
                if plan.needs_restart {
                    lines.push(tr.t("phoenix-backup-needs-restart"));
                }
                self.tell(false, lines);
            }
            Err(e) => self.tell(true, vec![e.text(&localized(&tr))]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(dir: &std::path::Path) -> Arc<Host> {
        Host::new(
            Paths {
                config: dir.join("config.toml"),
                data: dir.join("data"),
            },
            Arc::new(|_| {}),
        )
    }

    #[test]
    fn the_draws_do_not_read_the_config_each_time_but_see_an_edit_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let host = host(dir.path());
        assert_eq!(host.drawn_config().unwrap().language, None);
        std::fs::write(dir.path().join("config.toml"), "language = \"ja\"\n").unwrap();
        // Within FRESH the old read stands...
        assert_eq!(host.drawn_config().unwrap().language, None);
        // ...until an edit of PhoeCord's own clears it.
        host.commit_own(&phoecord_page::Edit::Language(Some("ru".into())))
            .unwrap();
        assert_eq!(host.drawn_config().unwrap().language.as_deref(), Some("ru"));
    }

    #[test]
    fn a_config_that_does_not_read_is_no_backup_of_the_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let host = host(dir.path());
        assert!(host.config_as_saved().is_ok());
        std::fs::write(dir.path().join("config.toml"), "language = [").unwrap();
        assert!(matches!(
            host.config_as_saved(),
            Err(backup::BackupError::Config(_))
        ));
    }

    #[test]
    fn a_click_while_busy_says_so_and_the_wallpapers_list_closes_again() {
        let dir = tempfile::tempdir().unwrap();
        let host = host(dir.path());
        host.busy.store(true, Ordering::Release);
        // As the press left it: open, still looking.
        lock(&host.state).wallpapers = Some(section::Wallpapers::default());
        host.run(Effect::Wallpapers);
        let state = lock(&host.state);
        assert!(state.wallpapers.is_none(), "not left looking for good");
        let notice = state.notice.as_ref().expect("the click is not silent");
        assert!(notice.failed && !notice.lines.is_empty());
    }

    #[test]
    fn a_broken_config_warns_on_the_page_and_disables_it() {
        let dir = tempfile::tempdir().unwrap();
        let host = host(dir.path());
        std::fs::write(dir.path().join("config.toml"), "language = [").unwrap();
        let nodes = host.section(SectionPage::PhoeCord);
        assert!(
            nodes.iter().any(|n| matches!(n, Node::Card { children, .. }
                if children.iter().any(|c| matches!(c, Node::Alert(_))))),
            "the warning is on the page"
        );
        assert!(lock(&host.state).config_broken.is_some());
        // Fixed again: once the drawn config is read afresh, the warning clears.
        std::fs::write(dir.path().join("config.toml"), "language = \"ja\"\n").unwrap();
        host.forget();
        host.section(SectionPage::PhoeCord);
        assert!(lock(&host.state).config_broken.is_none());
    }

    #[test]
    fn the_fingerprint_lock_changes_only_after_a_pass() {
        use phoecord_core::biometric::Outcome;
        let dir = tempfile::tempdir().unwrap();
        let host = host(dir.path());
        let saved = || {
            settings::load_or_default(&dir.path().join("config.toml"))
                .unwrap()
                .phoenix
                .fingerprint_lock
        };
        // No verification to be had: turning it on asks nobody and writes nothing.
        lock(&host.state).fingerprint_pending = Some(true);
        host.toggle_fingerprint_with(
            true,
            || Err("no reader".into()),
            |_| panic!("asked with nothing to ask"),
        );
        assert!(!saved());
        assert!(lock(&host.state).fingerprint_pending.is_none());
        assert!(lock(&host.state).notice.as_ref().is_some_and(|n| n.failed));
        // Cancelled, unavailable and failed asks write nothing either.
        for outcome in [
            Outcome::Cancelled,
            Outcome::Unavailable("gone".into()),
            Outcome::Failed("no match".into()),
        ] {
            host.toggle_fingerprint_with(true, || Ok(()), |_| outcome.clone());
            assert!(!saved(), "{outcome:?} wrote the lock");
        }
        // A pass writes it, on and off alike.
        host.toggle_fingerprint_with(true, || Ok(()), |_| Outcome::Verified);
        assert!(saved());
        host.toggle_fingerprint_with(
            false,
            || panic!("availability is asked only when turning on"),
            |_| Outcome::Cancelled,
        );
        assert!(saved(), "turning it off asks too");
        host.toggle_fingerprint_with(false, || Ok(()), |_| Outcome::Verified);
        assert!(!saved());
    }

    #[test]
    fn the_pages_lay_out() {
        let dir = tempfile::tempdir().unwrap();
        let host = host(dir.path());
        for page in [
            SectionPage::PhoeCord,
            SectionPage::Themes,
            SectionPage::Backup,
        ] {
            assert!(!host.section(page).is_empty(), "{page:?}");
        }
        assert_eq!(host.sidebar_pages().len(), 3);
    }
}
