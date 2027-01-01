//! The "PhoeCord themes" section at the top of the themes tab: PhoeCord's own built-in Phoenix
//! themes (`themes/*.toml`, `phoecord_loader::ui::themes::SHIPPED`) and the user's saved ones
//! ("Save to PhoeCord"), a card each, with Apply, Open in editor and (saved ones) Delete.
//!
//! Apply is the in-Discord Themes page's own call, `phoecord_loader::ui::themes::select`: the
//! chosen file's bytes are copied onto `theme.toml`, which the loader's theme watcher polls, so
//! it takes effect in a running Discord within the watcher's interval with nothing else to do.
//! A theme file that cannot be read still gets a card, but one that can only be deleted, so a
//! broken file is never stuck in the folder with no way out through this window.
//! This file only reads and lists; the drawing is in [`App::phoecord_themes_section`].

use crate::app::{App, Dialog, button_row};
use crate::motion;
use crate::pds::model::Settings;
use crate::pds::phoecord_theme;
use crate::sound::Sfx;
use crate::theme::{self, color};
use crate::widgets::{self, Button, Kind, Tone};
use eframe::egui::{self, Color32, Id, Rect, Sense, StrokeKind, pos2, vec2};
use egui_phosphor::regular as icon;
use phoecord_loader::theme::{Theme, link};
use phoecord_loader::ui::themes::{self as loader_themes, SHIPPED};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

/// A file's bytes, at most `most` of them; `None` when it is not there,
/// cannot be read, or is longer (never read whole to find out).
fn read_capped(path: &Path, most: u64) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(most + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= most).then_some(bytes)
}

/// How many colours a card's swatch strip shows.
pub const SWATCH_COUNT: usize = 6;

/// The tokens a swatch strip takes first, darkest surface to accent to text: what a theme looks
/// like at a glance. A theme that sets fewer of them (Midnight has no `background-base-*` gap
/// but other themes might) is filled up from its other colours.
const MAIN_TOKENS: [&str; SWATCH_COUNT] = [
    "background-base-lowest",
    "background-base-lower",
    "background-base-low",
    "background-brand",
    "text-default",
    "text-link",
];

/// How often the folder is looked at again while the tab is shown (a theme saved or applied in
/// Discord shows up without a click). Looking is only `stat` calls ([`fingerprint`]); the files
/// are read and parsed again, on a worker, only when something actually changed.
const REFRESH: Duration = Duration::from_secs(2);

/// One theme, ready to draw.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    /// The file stem (`midnight` for `midnight.toml`).
    pub id: String,
    pub name: String,
    /// One of PhoeCord's shipped themes (its id is in `SHIPPED`); the others are the user's.
    pub builtin: bool,
    /// The file is there but cannot be read as a theme: the card can only delete it. Its name
    /// is the file stem (the theme's own name is inside the unreadable file) and it has no
    /// swatches. A shipped theme broken this way is deletable too; the loader's built-in copy
    /// then stands in for it again.
    pub broken: bool,
    /// The one `theme.toml` holds now.
    pub active: bool,
    /// `[r, g, b, a]` of up to [`SWATCH_COUNT`] main colours.
    pub swatches: Vec<[u8; 4]>,
    /// Who made it, for the shipped ones.
    pub credit: Option<&'static str>,
    /// The site it came from, for a theme installed from a link.
    pub from: Option<String>,
}

/// Credit line of a shipped theme. The `.toml` has no author field (its comments carry the
/// attribution), so the setup knows them by id: PhoeCord's own, Midnight and system24 by refact0r (MIT,
/// `LICENSES/MIT-midnight-discord.txt`, `LICENSES/MIT-system24.txt`) and ClearVision by the ClearVision Team (Apache-2.0,
/// `LICENSES/Apache-2.0-clearvision.txt`). Cyberpunk is PhoeCord's own, after bielak's look (its
/// docs say so; nothing of that theme is copied); so is Modern Glass, after Alexis Modern. Dark
/// Matter and Discord+ are MIT too (`LICENSES/MIT-dark-matter.txt`,
/// `LICENSES/MIT-discord-plus.txt`), NotAnotherAnimeTheme is in the public domain; a theme that
/// ships without its picture says so here.
pub fn credit(id: &str) -> Option<&'static str> {
    match id {
        "midnight" | "system24" => Some("refact0r (MIT)"),
        "catppuccin-latte" | "catppuccin-frappe" | "catppuccin-macchiato" | "catppuccin-mocha" => {
            Some("Catppuccin (MIT)")
        }
        "clearvision" => Some("ClearVision Team (Apache-2.0)"),
        "dark-matter" => Some("Tropical and Hammock (MIT), without its picture"),
        "discord-plus" => Some("PlusInsta (MIT)"),
        "not-another-anime-theme" => Some("puckzxz (Unlicense), without its pictures"),
        "default" | "light" | "high-contrast" => Some("PhoeCord"),
        "cyberpunk" => Some("PhoeCord, after bielak's Cyberpunk 2077"),
        "modern-glass" | "modern-glass-light" => {
            Some("PhoeCord, after Alexis Modern by AlexisJonsson and hxntxihero")
        }
        _ => None,
    }
}

/// The main colours of `theme` for a swatch strip: the [`MAIN_TOKENS`] it sets, in that order,
/// then (when fewer than [`SWATCH_COUNT`]) other fully opaque colours in token-name order that
/// differ from the ones already taken.
pub fn swatches(theme: &Theme) -> Vec<[u8; 4]> {
    let rgba = |c: &phoecord_loader::theme::Hsla| {
        let p = c.to_packed_rgba();
        [
            (p >> 24) as u8,
            (p >> 16) as u8,
            (p >> 8) as u8,
            (p & 0xff) as u8,
        ]
    };
    let mut out: Vec<[u8; 4]> = MAIN_TOKENS
        .iter()
        .filter_map(|t| theme.colors.get(*t))
        .map(rgba)
        .collect();
    for c in theme.colors.values() {
        if out.len() >= SWATCH_COUNT {
            break;
        }
        let c = rgba(c);
        if c[3] == 255 && !out.contains(&c) {
            out.push(c);
        }
    }
    out
}

/// A theme file read by id: the file in `dir`, or for a shipped theme the loader has not written
/// there yet (a first run before Discord has started) the copy built into the loader.
fn read_theme(dir: &Path, id: &str) -> Option<Theme> {
    let path = dir.join(format!("{id}.toml"));
    if let Ok((theme, _)) = Theme::load(&path) {
        return Some(theme);
    }
    if path.is_file() {
        // Present but unreadable as a theme: not shown.
        return None;
    }
    let (_, text) = SHIPPED.iter().find(|(i, _)| *i == id)?;
    Theme::from_toml(text, id).ok().map(|(t, _)| t)
}

/// Whether `a` and `b` name the same file (by canonical path when both exist, else as given):
/// the loader's own rule in `ui::themes::page`, repeated because it is not public.
fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// Whether the file at `path` holds exactly the active theme's bytes (a broken theme can still
/// be the applied one). Length first, so a huge broken file is never read whole for this.
fn holds_active(path: &Path, active: Option<&[u8]>) -> bool {
    let Some(active) = active else {
        return false;
    };
    std::fs::metadata(path).is_ok_and(|m| m.len() == active.len() as u64)
        && std::fs::read(path).is_ok_and(|bytes| bytes == active)
}

/// The shipped themes first (in their own order), then the user's, each as a [`Card`]. `dir` is
/// PhoeCord's themes folder and `active_file` the `theme.toml` next to `config.toml`; which card
/// is active is the loader's own rule (`ui::themes::page`: the file whose bytes `theme.toml`
/// holds; with no `theme.toml` at all, the default theme). A file that cannot be read as a
/// theme (the loader's page leaves those off) still gets a delete-only card at the end, so it
/// can be tidied away from here instead of only by hand in the folder.
pub fn cards(dir: &Path, active_file: &Path) -> Vec<Card> {
    let page = loader_themes::page(dir, active_file);
    let nothing_applied = !active_file.exists();
    let active_bytes = read_capped(active_file, 8 * 1024 * 1024);
    let links = link::links(dir);
    let from_link = |id: &str| {
        links
            .get(id)
            .and_then(|l| link::host(&l.url))
            .map(str::to_string)
    };
    let mut out = Vec::new();
    for (id, _) in SHIPPED {
        let Some(theme) = read_theme(dir, id) else {
            // The shipped file is there but unreadable (`read_theme` falls back to the
            // built-in copy only when no file is there at all).
            out.push(Card {
                id: (*id).to_string(),
                name: (*id).to_string(),
                builtin: true,
                broken: true,
                active: holds_active(&dir.join(format!("{id}.toml")), active_bytes.as_deref()),
                swatches: Vec::new(),
                credit: credit(id),
                from: None,
            });
            continue;
        };
        let listed = page.entries.iter().find(|e| e.id == *id);
        out.push(Card {
            id: (*id).to_string(),
            name: theme.name.clone(),
            builtin: true,
            broken: false,
            active: listed.is_some_and(|e| e.active)
                || (listed.is_none() && nothing_applied && *id == "default"),
            swatches: swatches(&theme),
            credit: credit(id),
            from: None,
        });
    }
    for e in &page.entries {
        if SHIPPED.iter().any(|(id, _)| *id == e.id) {
            continue;
        }
        let Some(theme) = read_theme(dir, &e.id) else {
            // It read a moment ago (the loader's page listed it) and does not now: the file
            // changed under us. Delete-only until the next look settles it.
            out.push(Card {
                id: e.id.clone(),
                name: e.id.clone(),
                builtin: false,
                broken: true,
                active: e.active,
                swatches: Vec::new(),
                credit: None,
                from: from_link(&e.id),
            });
            continue;
        };
        out.push(Card {
            id: e.id.clone(),
            name: e.name.clone(),
            builtin: false,
            broken: false,
            active: e.active,
            swatches: swatches(&theme),
            credit: None,
            from: from_link(&e.id),
        });
    }
    // Whatever `*.toml` the loader's page left off is broken (or unreadable): delete-only
    // cards, in file-name order. A folder named `x.toml` is left off too — deleting files is
    // all this card offers, and it cannot remove a folder. A stem `delete` would refuse (a
    // colon in it) is also left off rather than shown with a delete that cannot work.
    let listed: HashSet<&str> = page.entries.iter().map(|e| e.id.as_str()).collect();
    let mut broken: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("toml"))
                .collect()
        })
        .unwrap_or_default();
    broken.sort();
    for path in broken {
        let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if listed.contains(id)
            || SHIPPED.iter().any(|(shipped, _)| *shipped == id)
            || same_file(&path, active_file)
            || id.contains([':', '\0'])
            || std::fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_dir())
        {
            continue;
        }
        out.push(Card {
            id: id.to_string(),
            name: id.to_string(),
            builtin: false,
            broken: true,
            active: holds_active(&path, active_bytes.as_deref()),
            swatches: Vec::new(),
            credit: None,
            from: from_link(id),
        });
    }
    out
}

/// Makes `id` the active theme: the same call the in-Discord page makes
/// (`loader_themes::select`). A shipped theme whose file the loader has not written yet is
/// written first, the way the loader does it itself at start (`load_missing` only creates what
/// is absent and never touches an edited file).
pub fn apply(dir: &Path, id: &str, active_file: &Path) -> Result<(), loader_themes::ThemeError> {
    if SHIPPED.iter().any(|(i, _)| *i == id) && !dir.join(format!("{id}.toml")).is_file() {
        loader_themes::load_missing(dir)?;
    }
    loader_themes::select(dir, id, active_file)
}

/// Whether the link record of `id` is still in `dir`'s links file after `link::forget` (which
/// reports nothing itself): the file is gone, or reads as a map without `id`, only then is the
/// record really away. A file that cannot be read or parsed may still hold it.
fn link_record_remains(dir: &Path, id: &str) -> bool {
    match read_capped(&dir.join(link::FILE), 4 * 1024 * 1024) {
        None => dir.join(link::FILE).exists(),
        Some(bytes) => match serde_json::from_slice::<serde_json::Value>(&bytes) {
            Ok(serde_json::Value::Object(map)) => map.contains_key(id),
            _ => true,
        },
    }
}

/// Deletes a saved theme: its file, the `<id>.bg.*` picture "Save to PhoeCord" puts next to it,
/// and its link record. A shipped theme that still reads as one is refused (the loader would
/// only write it again), but a shipped file that cannot be read may be deleted, which lets the
/// built-in copy stand in again; an id that is not a bare file stem is refused either way. The
/// active `theme.toml` is a copy and is left as it is.
///
/// The theme file itself failing to go is the `Err`. Once it is gone, the picture and the link
/// record are still tried, and what could not be removed comes back in the `Ok` list (a file
/// name each, with the error where there is one) so the caller can say the delete was only
/// partly done instead of claiming all of it.
pub fn delete(dir: &Path, id: &str) -> std::io::Result<Vec<String>> {
    let bare = !id.is_empty() && !id.contains(['/', '\\', ':', '\0']);
    let path = dir.join(format!("{id}.toml"));
    let shipped_and_readable = SHIPPED.iter().any(|(i, _)| *i == id) && Theme::load(&path).is_ok();
    if !bare || shipped_and_readable {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "not a saved theme",
        ));
    }
    // Asked before the file goes: `link::links` only lists records whose theme file is there.
    let had_link = link::links(dir).contains_key(id);
    std::fs::remove_file(&path)?;
    let mut failures = Vec::new();
    // The same pictures `phoecord_theme::remove_pictures` takes away, but saying which ones
    // stayed. One that was never there is not a failure.
    for ext in ["png", "gif", "webp"] {
        let name = format!("{id}.bg.{ext}");
        if let Err(e) = std::fs::remove_file(dir.join(&name))
            && e.kind() != std::io::ErrorKind::NotFound
        {
            failures.push(format!("{name}: {e}"));
        }
    }
    link::forget(dir, id);
    if had_link && link_record_remains(dir, id) {
        failures.push(link::FILE.to_string());
    }
    Ok(failures)
}

/// What opening `theme` in the editor would make of `current`, without touching it: the
/// settings as they would become, and the fields the theme filled in. Comparing the result
/// with `current` is how a click knows whether it would replace unsaved work.
fn trial_edit(current: &Settings, theme: &Theme) -> (Settings, Vec<&'static str>) {
    let mut trial = current.clone();
    let read = phoecord_theme::from_theme(&mut trial, theme);
    (trial, read)
}

/// What a file looked like at a glance: enough to notice it changing without reading it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FileStamp {
    len: u64,
    modified: Option<SystemTime>,
}

fn stamp(path: &Path) -> Option<FileStamp> {
    let m = std::fs::metadata(path).ok()?;
    Some(FileStamp {
        len: m.len(),
        modified: m.modified().ok(),
    })
}

/// Everything the cards are read from, by name, size and mtime only: the theme files, the
/// links file (which card came from a link) and the active file (which card is active). Two
/// equal fingerprints mean the cards would come out the same, so nothing is re-read or
/// re-parsed; a change that keeps size and mtime both is the one thing this cannot see, and
/// `State::stale` (after this window's own apply, delete, save or update) covers that side.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Fingerprint {
    themes: Vec<(String, Option<FileStamp>)>,
    links: Option<FileStamp>,
    active: Option<FileStamp>,
}

fn fingerprint(dir: &Path, active_file: &Path) -> Fingerprint {
    let mut themes: Vec<(String, Option<FileStamp>)> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("toml"))
                .filter_map(|p| {
                    let name = p.file_name()?.to_str()?.to_string();
                    Some((name, stamp(&p)))
                })
                .collect()
        })
        .unwrap_or_default();
    themes.sort_by(|a, b| a.0.cmp(&b.0));
    Fingerprint {
        themes,
        links: stamp(&dir.join(link::FILE)),
        active: stamp(active_file),
    }
}

/// Cards being read on a worker: the generation they were started with, and `None` for the
/// cards themselves when the worker could not finish (the cards already shown then stay).
type Loading = Arc<Mutex<Option<(u64, Option<Vec<Card>>)>>>;

/// What the section keeps between frames.
pub struct State {
    pub open: bool,
    cards: Vec<Card>,
    /// Folder the cards were read from (the sandbox changes it).
    from: Option<PathBuf>,
    /// The folder as the shown cards (or the ones being read) saw it.
    seen: Option<Fingerprint>,
    /// When the folder was last looked at ([`REFRESH`] apart, `stat` only).
    checked: Option<Instant>,
    /// A read running on a worker, if any.
    loading: Option<Loading>,
    /// Bumped whenever a read is started or thrown away, so a stale worker's answer (the
    /// folder changed, or this window changed a theme meanwhile) is dropped, not shown.
    generation: u64,
    /// A card's "open in editor" waiting for the user to say the editor's unsaved work may be
    /// replaced by it: the theme's id and name.
    pending_edit: Option<(String, String)>,
}

impl Default for State {
    fn default() -> State {
        State {
            open: true,
            cards: Vec::new(),
            from: None,
            seen: None,
            checked: None,
            loading: None,
            generation: 0,
            pending_edit: None,
        }
    }
}

impl State {
    /// Read the folder again on the next frame, whatever the fingerprint says (this window
    /// just applied, deleted, saved or updated a theme). The cards already shown stay until
    /// the new ones land, so the strip does not blink empty.
    pub fn stale(&mut self) {
        self.seen = None;
        self.checked = None;
        self.loading = None;
        self.generation += 1;
    }

    /// Keep the cards current: take a finished worker's cards, and every [`REFRESH`] look at
    /// the folder's fingerprint, starting a worker read only when it changed. Reading and
    /// parsing every theme file never happens on the window's thread, and not at all while
    /// nothing changed.
    fn refresh(&mut self, ctx: &egui::Context, dir: &Path, active_file: &Path) {
        if self.from.as_deref() != Some(dir) {
            // Another folder (the sandbox): its cards are not this one's.
            self.cards.clear();
            self.pending_edit = None;
            self.from = Some(dir.to_path_buf());
            self.stale();
        }
        if let Some(slot) = &self.loading {
            let done = slot.lock().ok().and_then(|mut g| g.take());
            if let Some((generation, cards)) = done {
                self.loading = None;
                if generation == self.generation
                    && let Some(cards) = cards
                {
                    self.cards = cards;
                }
            }
        }
        let due = self.checked.is_none_or(|t| t.elapsed() >= REFRESH);
        if !due {
            return;
        }
        self.checked = Some(Instant::now());
        let now = fingerprint(dir, active_file);
        if self.seen.as_ref() == Some(&now) {
            return;
        }
        self.seen = Some(now);
        self.generation += 1;
        let generation = self.generation;
        let slot: Loading = Default::default();
        self.loading = Some(slot.clone());
        let (dir, active_file, ctx) = (dir.to_path_buf(), active_file.to_path_buf(), ctx.clone());
        let spawned = std::thread::Builder::new().spawn(move || {
            // A panic in the worker must still answer, or the section would keep the old
            // cards and never look again until the folder changes.
            let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                cards(&dir, &active_file)
            }))
            .ok();
            if let Ok(mut g) = slot.lock() {
                *g = Some((generation, done));
            }
            ctx.request_repaint();
        });
        if spawned.is_err() {
            // Answer as a failed read so the section does not wait on a
            // worker that never started; the next fingerprint change
            // (or `stale`) tries again.
            if let Some(loading) = &self.loading
                && let Ok(mut g) = loading.lock()
            {
                *g = Some((generation, None));
            }
            self.seen = None;
            self.checked = None;
        }
    }
}

/// What a card asks for.
pub enum Pick {
    Apply(String),
    Edit(String),
    /// Fetch it again from its link.
    Update(String),
    Delete(String),
}

const CARD_W: f32 = 330.0;
const CARD_H: f32 = 132.0;

impl App {
    fn themes_dir(&self) -> PathBuf {
        self.backend.mode.paths().data.join("themes")
    }

    fn active_theme_file(&self) -> PathBuf {
        phoecord_loader::theme::user_theme_path(&self.backend.mode.paths().config)
    }

    /// The section: a header line (fold, title, count) and a row of cards.
    pub(crate) fn phoecord_themes_section(&mut self, ui: &mut egui::Ui) {
        let dir = self.themes_dir();
        let active_file = self.active_theme_file();
        self.themes.cards.refresh(ui.ctx(), &dir, &active_file);
        ui.ctx().request_repaint_after(REFRESH);

        let count = self.themes.cards.cards.len();
        let open = self.themes.cards.open;
        ui.horizontal(|ui| {
            let chevron = if open {
                icon::CARET_DOWN
            } else {
                icon::CARET_RIGHT
            };
            let title = self.tr.t("gui-pt-title");
            let label = format!("{title}  ({count})");
            if Button::new(&label, Kind::Ghost)
                .icon(chevron)
                .show(ui)
                .clicked()
            {
                self.themes.cards.open = !open;
                self.sounds.play(Sfx::Tick);
            }
            let from_link = self.tr.t("gui-pt-link");
            if Button::new(&from_link, Kind::Ghost)
                .icon(icon::LINK)
                .show(ui)
                .clicked()
            {
                self.open_dialog(Dialog::ThemeLink(Default::default()));
            }
            if open {
                widgets::caption(ui, self.tr.t("gui-pt-hint"));
            }
        });
        // A card's "open in editor" that would replace unsaved work waits here for a yes,
        // folded or not, instead of overwriting the editor on the click.
        if let Some((id, name)) = self.themes.cards.pending_edit.clone() {
            ui.add_space(theme::S2);
            let title = self
                .tr
                .f("gui-pt-edit-ask-title", &[("name", name.as_str())]);
            let body = self
                .tr
                .f("gui-pt-edit-ask-body", &[("name", name.as_str())]);
            widgets::banner(ui, Tone::Warn, icon::WARNING, &title, &body, None);
            ui.add_space(theme::S2);
            let open_it = self.tr.t("gui-pt-edit");
            let cancel = self.tr.t("gui-cancel");
            match button_row(
                ui,
                vec![
                    Button::new(&open_it, Kind::Primary).icon(icon::PENCIL_SIMPLE),
                    Button::new(&cancel, Kind::Ghost),
                ],
            ) {
                Some(0) => {
                    self.themes.cards.pending_edit = None;
                    let ctx = ui.ctx().clone();
                    self.open_theme_in_editor(&ctx, &dir, &id, &name);
                }
                Some(1) => self.themes.cards.pending_edit = None,
                _ => {}
            }
            ui.add_space(theme::S2);
        }
        // The strip folds with a short slide; "Reduce motion" makes it instant (`motion::tween`).
        let k = motion::tween(
            ui.ctx(),
            Id::new("pt-fold"),
            open as u8 as f32,
            motion::dur::TAB,
            motion::out_cubic,
        );
        if k <= 0.001 {
            return;
        }
        let height = (CARD_H + 18.0) * k;
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        let mut strip = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        strip.set_clip_rect(rect);
        let mut pick = None;
        egui::ScrollArea::horizontal()
            .id_salt("pt-strip")
            .auto_shrink([false, false])
            .show(&mut strip, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = theme::S3;
                    for (i, card) in self.themes.cards.cards.iter().enumerate() {
                        // Cards come in one after another, like the app's other lists.
                        let t = motion::stagger_in(ui.ctx(), Id::new("pt-in"), i);
                        let updating = self.themes.updating_themes.contains_key(&card.id);
                        if let Some(p) = card_ui(ui, &self.tr, card, t, updating) {
                            pick = Some(p);
                        }
                    }
                });
            });
        if let Some(p) = pick {
            self.phoecord_theme_pick(ui.ctx(), p, &dir, &active_file);
        }
    }

    fn phoecord_theme_pick(
        &mut self,
        ctx: &egui::Context,
        pick: Pick,
        dir: &Path,
        active_file: &Path,
    ) {
        match pick {
            Pick::Apply(id) => {
                if self.theme_busy(ctx, &id) {
                    return;
                }
                self.sounds.play(Sfx::Click);
                let name = self.card_name(&id);
                match apply(dir, &id, active_file) {
                    Ok(()) => {
                        self.sounds.play(Sfx::Success);
                        self.themes.cards.stale();
                        let t = self.tr.f("gui-pt-applied", &[("name", name.as_str())]);
                        self.toast(ctx, t, Tone::Ok);
                    }
                    Err(e) => {
                        self.sounds.play(Sfx::Error);
                        let t = self.tr.f("gui-pt-failed", &[("error", &e.to_string())]);
                        self.toast(ctx, t, Tone::Danger);
                    }
                }
            }
            Pick::Edit(id) => {
                let name = self.card_name(&id);
                let Some(theme) = read_theme(dir, &id) else {
                    self.theme_unreadable(ctx);
                    return;
                };
                // Tried on a copy first: when the editor holds unsaved work and this theme
                // would change it, the click only asks (the banner in the section) instead
                // of replacing the work outright.
                let (trial, _) = trial_edit(&self.themes.project.settings, &theme);
                if self.themes.editor_dirty() && trial != self.themes.project.settings {
                    self.themes.cards.pending_edit = Some((id, name));
                    self.sounds.play(Sfx::Tick);
                    return;
                }
                self.open_theme_in_editor(ctx, dir, &id, &name);
            }
            Pick::Update(id) => {
                let name = self.card_name(&id);
                self.sounds.play(Sfx::Click);
                self.update_theme(ctx, id, name);
            }
            Pick::Delete(id) => {
                if self.theme_busy(ctx, &id) {
                    return;
                }
                let name = self.card_name(&id);
                self.open_dialog(Dialog::DeleteTheme { id, name });
            }
        }
    }

    /// Whether a link update is rewriting this theme right now; applying or deleting it
    /// meanwhile would race that write, so the click only says so. (Opening it in the editor
    /// only reads, and stays allowed.)
    fn theme_busy(&mut self, ctx: &egui::Context, id: &str) -> bool {
        if !self.themes.updating_themes.contains_key(id) {
            return false;
        }
        let t = self.tr.t("gui-pt-busy");
        self.toast(ctx, t, Tone::Neutral);
        true
    }

    /// The theme file could not be read any more (it changed or went away since the card was
    /// drawn): say so instead of doing nothing, and look at the folder again.
    fn theme_unreadable(&mut self, ctx: &egui::Context) {
        self.sounds.play(Sfx::Error);
        let t = self.tr.t("gui-pt-broken");
        self.toast(ctx, t, Tone::Danger);
        self.themes.cards.stale();
    }

    /// Put a card's theme into the editor below. The caller has already asked about unsaved
    /// work when there was any to lose.
    fn open_theme_in_editor(&mut self, ctx: &egui::Context, dir: &Path, id: &str, name: &str) {
        let Some(theme) = read_theme(dir, id) else {
            self.theme_unreadable(ctx);
            return;
        };
        let (settings, read) = trial_edit(&self.themes.project.settings, &theme);
        self.themes.project.settings = settings;
        self.themes.clear_hex();
        self.sounds.play(Sfx::Select);
        let t = self.tr.f(
            "gui-pt-opened",
            &[("name", name), ("n", &read.len().to_string())],
        );
        self.toast(ctx, t, Tone::Ok);
    }

    fn card_name(&self, id: &str) -> String {
        self.themes
            .cards
            .cards
            .iter()
            .find(|c| c.id == id)
            .map_or_else(|| id.to_string(), |c| c.name.clone())
    }

    /// The "delete this saved theme" confirmation; false when it should close.
    pub(crate) fn delete_theme_dialog(&mut self, ui: &mut egui::Ui, id: &str, name: &str) -> bool {
        widgets::title(ui, self.tr.t("gui-pt-delete-title"));
        ui.add_space(theme::S2);
        // A broken file gets its own words: there is no theme to lose, only the file.
        let broken = self
            .themes
            .cards
            .cards
            .iter()
            .any(|c| c.id == id && c.broken);
        let body = if broken {
            "gui-pt-delete-broken-body"
        } else {
            "gui-pt-delete-body"
        };
        widgets::muted(ui, self.tr.f(body, &[("name", name)]));
        ui.add_space(theme::S5);
        let del = self.tr.t("gui-pt-delete-confirm");
        let cancel = self.tr.t("gui-cancel");
        match button_row(
            ui,
            vec![
                Button::new(&del, Kind::Danger).icon(icon::TRASH),
                Button::new(&cancel, Kind::Ghost),
            ],
        ) {
            Some(0) => {
                let dir = self.themes_dir();
                let ctx = ui.ctx().clone();
                match delete(&dir, id) {
                    Ok(failures) if failures.is_empty() => {
                        self.sounds.play(Sfx::Success);
                        let t = self.tr.f("gui-pt-deleted", &[("name", name)]);
                        self.toast(&ctx, t, Tone::Neutral);
                    }
                    // The theme is gone but its picture or link record stayed: say which,
                    // instead of a plain "deleted" that is not the whole truth.
                    Ok(failures) => {
                        self.sounds.play(Sfx::Error);
                        let t = self.tr.f(
                            "gui-pt-deleted-partly",
                            &[("name", name), ("error", &failures.join("; "))],
                        );
                        self.toast(&ctx, t, Tone::Warn);
                    }
                    Err(e) => {
                        self.sounds.play(Sfx::Error);
                        let t = self.tr.f("gui-pt-failed", &[("error", &e.to_string())]);
                        self.toast(&ctx, t, Tone::Danger);
                    }
                }
                self.themes.cards.stale();
                false
            }
            Some(1) => false,
            _ => true,
        }
    }
}

/// One card: swatch strip, name and credit, the active mark, and the buttons. `updating` is
/// a link update rewriting this theme now: its button spins instead of taking another click.
/// A broken card's only button is Delete.
fn card_ui(
    ui: &mut egui::Ui,
    tr: &crate::text::Tr,
    card: &Card,
    enter: f32,
    updating: bool,
) -> Option<Pick> {
    let (rect, _) = ui.allocate_exact_size(vec2(CARD_W, CARD_H), Sense::hover());
    let p = ui.painter();
    let fade = |c: Color32| theme::fade(c, enter);
    p.rect(
        rect,
        theme::radius(theme::R_TILE),
        fade(if card.active {
            color::SELECTED
        } else {
            color::SURFACE
        }),
        theme::stroke(
            1.0,
            fade(if card.active {
                color::ROSE
            } else {
                color::LINE
            }),
        ),
        StrokeKind::Inside,
    );
    // Swatches: equal blocks along the top edge.
    let strip = Rect::from_min_size(
        rect.min + vec2(theme::S3, theme::S3),
        vec2(rect.width() - theme::S3 * 2.0, 22.0),
    );
    if card.swatches.is_empty() {
        // The default theme sets nothing: Discord keeps its own colours. A broken file has
        // no colours to show either, and says so instead.
        p.rect_stroke(
            strip,
            theme::radius(5),
            theme::stroke(1.0, fade(color::LINE_STRONG)),
            StrokeKind::Inside,
        );
        p.text(
            strip.center(),
            egui::Align2::CENTER_CENTER,
            tr.t(if card.broken {
                "gui-pt-broken"
            } else {
                "gui-pt-none"
            }),
            theme::regular(theme::T_CAPTION),
            fade(if card.broken {
                color::DANGER
            } else {
                color::MUTED
            }),
        );
    } else {
        let w = strip.width() / card.swatches.len() as f32;
        for (i, c) in card.swatches.iter().enumerate() {
            let r =
                Rect::from_min_size(strip.min + vec2(w * i as f32, 0.0), vec2(w, strip.height()));
            let r = r.shrink2(vec2(0.5, 0.0));
            let round = theme::radius(5);
            let rr = egui::CornerRadius {
                nw: if i == 0 { round.nw } else { 0 },
                sw: if i == 0 { round.sw } else { 0 },
                ne: if i + 1 == card.swatches.len() {
                    round.ne
                } else {
                    0
                },
                se: if i + 1 == card.swatches.len() {
                    round.se
                } else {
                    0
                },
            };
            // Over the card's own fill, so a translucent colour shows as the client would.
            p.rect_filled(r, rr, fade(Color32::from_rgb(0x10, 0x10, 0x12)));
            p.rect_filled(
                r,
                rr,
                fade(Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])),
            );
        }
        p.rect_stroke(
            strip,
            theme::radius(5),
            theme::stroke(1.0, fade(color::LINE_STRONG)),
            StrokeKind::Inside,
        );
    }
    // Name, credit, active mark.
    let text_top = strip.bottom() + theme::S2;
    let name_galley = p.layout_no_wrap(
        crate::dialogs::elide_text(p, &card.name, theme::semibold(theme::T_BODY), strip.width()),
        theme::semibold(theme::T_BODY),
        fade(color::TEXT),
    );
    let name_pos = pos2(strip.left(), text_top);
    p.galley(name_pos, name_galley.clone(), fade(color::TEXT));
    let sub = match (card.builtin, card.credit, &card.from) {
        (true, Some(c), _) => tr.f("gui-pt-by", &[("who", c)]),
        (true, None, _) => tr.t("gui-pt-builtin"),
        (false, _, Some(host)) => tr.f("gui-pt-from", &[("host", host)]),
        (false, _, None) => tr.t("gui-pt-saved"),
    };
    let sub = crate::dialogs::elide_text(p, &sub, theme::regular(theme::T_CAPTION), strip.width());
    p.text(
        pos2(strip.left(), name_pos.y + name_galley.size().y + 1.0),
        egui::Align2::LEFT_TOP,
        sub,
        theme::regular(theme::T_CAPTION),
        fade(color::MUTED),
    );
    // Buttons along the bottom.
    let row = Rect::from_min_max(
        pos2(strip.left(), rect.bottom() - theme::S3 - 32.0),
        pos2(strip.right(), rect.bottom() - theme::S3),
    );
    let mut row_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(row)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    let mut pick = None;
    row_ui.spacing_mut().item_spacing.x = theme::S2;
    if card.broken {
        // Nothing about this file can be applied or opened; deleting it is the one way out.
        if widgets::icon_button(&mut row_ui, icon::TRASH, &tr.t("gui-pt-delete"), true).clicked() {
            pick = Some(Pick::Delete(card.id.clone()));
        }
        return pick;
    }
    let apply = if card.active {
        tr.t("gui-pt-active")
    } else {
        tr.t("gui-pt-apply")
    };
    if Button::new(
        &apply,
        if card.active {
            Kind::Secondary
        } else {
            Kind::Primary
        },
    )
    .icon(if card.active {
        icon::CHECK
    } else {
        icon::PAINT_BRUSH
    })
    .enabled(!card.active)
    .show(&mut row_ui)
    .clicked()
    {
        pick = Some(Pick::Apply(card.id.clone()));
    }
    if widgets::icon_button(
        &mut row_ui,
        icon::PENCIL_SIMPLE,
        &tr.t("gui-pt-edit"),
        false,
    )
    .clicked()
    {
        pick = Some(Pick::Edit(card.id.clone()));
    }
    if card.from.is_some() {
        if updating {
            busy_button(&mut row_ui, &tr.t("gui-pt-busy"));
        } else if widgets::icon_button(
            &mut row_ui,
            icon::ARROW_CLOCKWISE,
            &tr.t("phoenix-themes-linked-check"),
            false,
        )
        .clicked()
        {
            pick = Some(Pick::Update(card.id.clone()));
        }
    }
    if !card.builtin
        && widgets::icon_button(&mut row_ui, icon::TRASH, &tr.t("gui-pt-delete"), true).clicked()
    {
        pick = Some(Pick::Delete(card.id.clone()));
    }
    pick
}

/// An icon button's square with a spinner in it: the action is running and takes no click
/// (`widgets::icon_button` has no busy form, so the square is drawn the same way here).
fn busy_button(ui: &mut egui::Ui, label: &str) {
    let (rect, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, false, label));
    let p = ui.painter();
    p.rect_filled(rect, theme::radius(theme::R_CONTROL), color::RAISED);
    widgets::spinner(p, rect.center(), 8.0, color::MUTED, ui.ctx());
    resp.on_hover_text(label);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shipped(id: &str) -> Theme {
        let (_, text) = SHIPPED.iter().find(|(i, _)| *i == id).unwrap();
        Theme::from_toml(text, id).unwrap().0
    }

    #[test]
    fn midnight_swatches_are_its_main_colours() {
        let t = shipped("midnight");
        let s = swatches(&t);
        assert_eq!(s.len(), SWATCH_COUNT);
        // `background-brand = "#46aec5"`, fourth of the main tokens.
        assert_eq!(s[3], [0x46, 0xae, 0xc5, 0xff]);
        // `background-base-lowest = hsla(220, 15%, 10%, 1)`: a dark blue grey.
        assert!(s[0][2] > s[0][0] && s[0][0] < 40);
    }

    #[test]
    fn a_theme_with_few_tokens_is_filled_from_its_other_colours() {
        let (t, _) = Theme::from_toml(
            "[colors]\nbackground-brand = \"#112233\"\nchat-text-muted = \"#445566\"\nborder-normal = \"#00000000\"\n",
            "x",
        )
        .unwrap();
        let s = swatches(&t);
        assert_eq!(s[0], [0x11, 0x22, 0x33, 0xff]);
        assert!(s.contains(&[0x44, 0x55, 0x66, 0xff]));
        assert!(
            !s.iter()
                .any(|c| c[3] != 255 && *c != [0x11, 0x22, 0x33, 0xff]),
            "translucent fillers are skipped"
        );
    }

    #[test]
    fn every_shipped_theme_has_swatches_and_a_credit() {
        for (id, _) in SHIPPED {
            // `default` sets no colour at all (Discord's own show), so it has no swatches.
            assert_eq!(swatches(&shipped(id)).is_empty(), *id == "default", "{id}");
            assert!(credit(id).is_some(), "{id}");
        }
    }

    #[test]
    fn cards_list_shipped_first_then_saved_and_mark_the_active_one() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("themes");
        let active = tmp.path().join("theme.toml");
        // Nothing written yet: the shipped ones come from the loader's copies, default active.
        let c = cards(&dir, &active);
        assert_eq!(c.len(), SHIPPED.len());
        assert!(c.iter().all(|c| c.builtin));
        assert_eq!(c.iter().filter(|c| c.active).count(), 1);
        assert!(c.iter().find(|c| c.id == "default").unwrap().active);

        // A saved theme, then apply Midnight (written on demand).
        loader_themes::save_new(
            &dir,
            "Mine",
            "name = \"Mine\"\n[colors]\ntext-link = \"#fff\"\n",
        )
        .unwrap();
        apply(&dir, "midnight", &active).unwrap();
        let c = cards(&dir, &active);
        assert_eq!(c.last().unwrap().id, "mine");
        assert!(!c.last().unwrap().builtin);
        let active_ids: Vec<_> = c.iter().filter(|c| c.active).map(|c| &c.id).collect();
        assert_eq!(active_ids, ["midnight"]);
        assert_eq!(std::fs::read_to_string(&active).unwrap(), {
            let (_, text) = SHIPPED.iter().find(|(i, _)| *i == "midnight").unwrap();
            (*text).to_string()
        });
    }

    #[test]
    fn apply_a_saved_theme_copies_its_bytes() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("themes");
        let active = tmp.path().join("theme.toml");
        let text = "name = \"Mine\"\n[colors]\ntext-link = \"#fff\"\n";
        let id = loader_themes::save_new(&dir, "Mine", text).unwrap();
        apply(&dir, &id, &active).unwrap();
        assert_eq!(std::fs::read_to_string(&active).unwrap(), text);
        assert!(apply(&dir, "../etc", &active).is_err());
        assert!(apply(&dir, "nope", &active).is_err());
    }

    #[test]
    fn delete_removes_a_saved_theme_and_its_picture_only() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("themes");
        let id = loader_themes::save_new(&dir, "Mine", "name = \"Mine\"\n[colors]\n").unwrap();
        for ext in ["png", "gif", "webp"] {
            std::fs::write(dir.join(format!("{id}.bg.{ext}")), b"x").unwrap();
        }
        loader_themes::load_missing(&dir).unwrap();
        delete(&dir, &id).unwrap();
        assert!(!dir.join(format!("{id}.toml")).exists());
        for ext in ["png", "gif", "webp"] {
            assert!(!dir.join(format!("{id}.bg.{ext}")).exists(), "{ext}");
        }
        // Shipped themes and paths are refused; the files stay.
        assert!(delete(&dir, "midnight").is_err());
        assert!(delete(&dir, "../theme").is_err());
        assert!(delete(&dir, "").is_err());
        assert!(dir.join("midnight.toml").is_file());
    }

    #[test]
    fn a_broken_saved_theme_is_a_delete_only_card_and_deletes() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("themes");
        let active = tmp.path().join("theme.toml");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("broken.toml"), "[[[ not a theme").unwrap();
        std::fs::write(dir.join(".hidden.toml"), "[[[ not a theme").unwrap();
        std::fs::create_dir(dir.join("folder.toml")).unwrap();
        // The broken one is also the applied bytes: still marked, still only deletable.
        std::fs::write(&active, "[[[ not a theme").unwrap();
        let c = cards(&dir, &active);
        let broken = c.iter().find(|c| c.id == "broken").unwrap();
        assert!(broken.broken && !broken.builtin && broken.active);
        assert!(broken.swatches.is_empty());
        assert!(c.iter().any(|c| c.id == ".hidden" && c.broken));
        assert!(!c.iter().any(|c| c.id == "folder"), "a folder gets no card");
        assert_eq!(delete(&dir, "broken").unwrap(), Vec::<String>::new());
        assert!(!dir.join("broken.toml").exists());
        assert!(!cards(&dir, &active).iter().any(|c| c.id == "broken"));
    }

    #[test]
    fn a_broken_shipped_theme_shows_and_deleting_it_restores_the_builtin() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("themes");
        let active = tmp.path().join("theme.toml");
        loader_themes::load_missing(&dir).unwrap();
        std::fs::write(dir.join("midnight.toml"), "[[[ not a theme").unwrap();
        let c = cards(&dir, &active);
        let midnight = c.iter().find(|c| c.id == "midnight").unwrap();
        assert!(midnight.broken && midnight.builtin);
        assert_eq!(delete(&dir, "midnight").unwrap(), Vec::<String>::new());
        // The file is gone, so the built-in copy stands in again.
        let c = cards(&dir, &active);
        let midnight = c.iter().find(|c| c.id == "midnight").unwrap();
        assert!(!midnight.broken && !midnight.swatches.is_empty());
    }

    #[test]
    fn delete_reports_what_it_could_not_remove() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("themes");
        let id = loader_themes::save_new(&dir, "Mine", "name = \"Mine\"\n[colors]\n").unwrap();
        // A folder where the picture should be cannot be removed as a file.
        std::fs::create_dir(dir.join(format!("{id}.bg.png"))).unwrap();
        std::fs::write(dir.join(format!("{id}.bg.gif")), b"x").unwrap();
        // A link record that really goes away is not reported.
        std::fs::write(
            dir.join(link::FILE),
            format!(
                "{{\"{id}\":{{\"url\":\"https://example.com/mine.toml\",\
                 \"hash\":\"\",\"auto\":false,\"checked\":0}}}}"
            ),
        )
        .unwrap();
        let failures = delete(&dir, &id).unwrap();
        assert_eq!(failures.len(), 1, "{failures:?}");
        assert!(
            failures[0].starts_with(&format!("{id}.bg.png")),
            "{failures:?}"
        );
        assert!(!dir.join(format!("{id}.toml")).exists());
        assert!(!dir.join(format!("{id}.bg.gif")).exists());
        assert!(!link_record_remains(&dir, &id));
        // A record still in the file, and a file that cannot be read as one, both count as
        // remaining; no file at all does not.
        std::fs::write(dir.join(link::FILE), format!("{{\"{id}\":{{}}}}")).unwrap();
        assert!(link_record_remains(&dir, &id));
        std::fs::write(dir.join(link::FILE), "not json").unwrap();
        assert!(link_record_remains(&dir, &id));
        std::fs::remove_file(dir.join(link::FILE)).unwrap();
        assert!(!link_record_remains(&dir, &id));
    }

    #[test]
    fn the_fingerprint_only_moves_when_the_folder_does() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("themes");
        let active = tmp.path().join("theme.toml");
        std::fs::create_dir_all(&dir).unwrap();
        let before = fingerprint(&dir, &active);
        assert_eq!(before, fingerprint(&dir, &active));
        std::fs::write(dir.join("mine.toml"), "name = \"Mine\"\n").unwrap();
        let added = fingerprint(&dir, &active);
        assert_ne!(before, added);
        std::fs::write(dir.join("mine.toml"), "name = \"Mine, longer\"\n").unwrap();
        assert_ne!(added, fingerprint(&dir, &active), "a size change shows");
        let sized = fingerprint(&dir, &active);
        std::fs::write(&active, "name = \"Mine\"\n").unwrap();
        assert_ne!(sized, fingerprint(&dir, &active), "applying shows");
    }

    #[test]
    fn cards_are_read_on_a_worker_and_kept_while_nothing_changes() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("themes");
        let active = tmp.path().join("theme.toml");
        loader_themes::save_new(&dir, "Mine", "name = \"Mine\"\n[colors]\n").unwrap();
        let ctx = egui::Context::default();
        let mut state = State::default();
        for _ in 0..200 {
            state.refresh(&ctx, &dir, &active);
            if state.cards.iter().any(|c| c.id == "mine") {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            state.cards.iter().any(|c| c.id == "mine"),
            "the worker landed"
        );
        // Nothing changed and the look is not due: the same cards, no new read started.
        let generation = state.generation;
        state.refresh(&ctx, &dir, &active);
        assert_eq!(state.generation, generation);
        assert!(state.loading.is_none());
    }

    #[test]
    fn a_trial_edit_leaves_the_editor_alone() {
        let current = Settings::default();
        let (trial, read) = trial_edit(&current, &shipped("midnight"));
        assert!(!read.is_empty());
        assert_ne!(trial, current);
        assert_eq!(current, Settings::default(), "the editor was not touched");
        // Opening what is already there changes nothing, so no confirmation is owed.
        let (again, _) = trial_edit(&trial, &shipped("midnight"));
        assert_eq!(again, trial);
    }
}
