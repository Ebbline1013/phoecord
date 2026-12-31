//! A theme's `@font-face`s: font files handed to GPUI's text system, and Discord's own families
//! made to stand for another.
//!
//! The files a `url()` names are read when the theme is applied, from the theme's folder or
//! PhoeCord's `themes` folder and nowhere else, and kept for the process: GPUI keeps the bytes
//! without copying them. They are handed to `TextSystem::add_fonts` on Discord's UI thread, at the
//! next layout of the outermost container ([`super::layout::enter_div`]), on the `TextSystem` the
//! `resolve_font` detour last saw. That detour also rewrites a `gg sans` (or `ABC Ginto`) family
//! to the theme's main family and `gg sans mono` to its code family before the lookup, so a
//! change shows once text is laid out again.
//!
//! Discord also keeps the widths it measured of display names (the member list's, up to 4096, for
//! the process), by the name, the family, the size and the weights. The family there is the one
//! Discord asked for, so a name measured under one theme was drawn in the next one's font at the
//! old width, its last letters cut. The second detour, on what picks a name's font, names the
//! theme's family there too: names measured in different fonts are kept apart.
//!
//! Each window also keeps what `resolve_font` answered, by the font asked for, until the text
//! system is given fonts: some of a window's text stayed in the font from before a theme (all of
//! it drawn before the hooks went in at a start), and a name could be measured in one and drawn in
//! the other. So a change of families is handed over like a file, by an `add_fonts` of none.
//!
//! Until then both detours keep to the families from before, so nothing is measured in a stand-in
//! for a font the text system does not have yet, nor kept under the wrong family.
//!
//! Third-party code (EUPL-1.2): see LICENSES/.

use crate::hook::{Hook as Detour, HookError, HookSet};
use crate::log::Logger;
use crate::theme::elements::{Face, Src};
use phoecord_transport::config::Paths;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::SystemTime;

/// The largest font file read. Noto Sans CJK, a collection of every CJK language, is about 20 MB.
const LARGEST: u64 = 64 << 20;
/// The most `@font-face` rules one theme application reads files for, and the most font
/// bytes it reads in all: a theme names a main and a code family, so a handful of files
/// (weights included) is the real shape, and the bytes are kept for the process.
const MOST_FACES: usize = 32;
const MOST_BYTES: u64 = 128 << 20;
/// The most font bytes kept for the whole process, across theme changes: files handed to
/// the text system are leaked, so without a ceiling every theme switch could add more.
const MOST_KEPT_BYTES: u64 = 256 << 20;
const MOST_KEPT_FILES: usize = 128;

/// The active main and code families applied by detours, `""` keeping Discord's.
static THEME: RwLock<(&'static str, &'static str)> = RwLock::new(("", ""));
/// The families requested by the active theme's `@font-face` rules.
static THEME_TARGET: Mutex<(&'static str, &'static str)> = Mutex::new(("", ""));
type LoadedFont = (PathBuf, u64, Option<SystemTime>, Vec<String>);

/// Font files read this run, tracked with size and mtime so overwritten paths reload.
static LOADED: Mutex<Vec<LoadedFont>> = Mutex::new(Vec::new());
/// Font files read and not yet handed to the text system.
static PENDING: Mutex<Vec<&'static [u8]>> = Mutex::new(Vec::new());
/// Whether [`PENDING`] holds any or the families changed, read without the lock.
static WAITING: AtomicBool = AtomicBool::new(false);
/// The `TextSystem` Discord last looked a font up in.
static SYSTEM: AtomicUsize = AtomicUsize::new(0);
/// `resolve_font`'s relocated original, once hooked.
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
/// `add_fonts`, once located.
static ADD: AtomicUsize = AtomicUsize::new(0);
/// `resolve_font`'s address, once located.
static RESOLVE: AtomicUsize = AtomicUsize::new(0);
/// The address of what picks a display name's font, once located.
static NAME: AtomicUsize = AtomicUsize::new(0);
/// Its relocated original, once hooked.
static NAME_ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static HOOK: Mutex<Option<(HookSet, Arc<Detour>)>> = Mutex::new(None);

/// `TextSystem::resolve_font(&self, &Font) -> FontId`, the family the `Font`'s first field.
type ResolveFn = unsafe extern "C" fn(usize, usize) -> usize;
/// What picks a display name's font: `(out, style, size, cx) -> out`, `out`'s first field the
/// family.
type NameFn = unsafe extern "C" fn(usize, usize, usize, usize) -> usize;
/// `TextSystem::add_fonts(&self, Vec<Cow<'static, [u8]>>)`, the `Vec` by pointer: an
/// `anyhow::Error` or null.
type AddFn = unsafe extern "C" fn(usize, *mut [usize; 3]) -> usize;

/// Discord's two families a face can stand for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    Main,
    Mono,
}

impl Role {
    fn of(family: &str) -> Option<Self> {
        let family = family.trim().to_ascii_lowercase();
        if family.starts_with("gg sans mono") {
            Some(Self::Mono)
        } else if family.starts_with("gg sans") || family.starts_with("abc ginto") {
            Some(Self::Main)
        } else {
            None
        }
    }
}

/// Finds `resolve_font`, `add_fonts` and what picks a display name's font (RVAs of the structural
/// targets) in the image at `base`.
pub(super) fn start(base: usize, log: &Logger) {
    let Some(targets) = crate::structural::current().map(|s| &s.targets) else {
        return;
    };
    match &targets.resolve_font {
        Ok(rva) => RESOLVE.store(base.wrapping_add(*rva), Ordering::Release),
        Err(why) => log.log(&format!("element rules: @font-face families off ({why})")),
    }
    match &targets.add_fonts {
        Ok(rva) => ADD.store(base.wrapping_add(*rva), Ordering::Release),
        Err(why) => log.log(&format!("element rules: @font-face files off ({why})")),
    }
    match &targets.name_font {
        Ok(rva) => NAME.store(base.wrapping_add(*rva), Ordering::Release),
        Err(why) => log.log(&format!(
            "element rules: names keep the widths of the font they were first drawn in ({why})"
        )),
    }
}

/// Whether font files, or a change of families, wait for the text system.
pub(crate) fn waiting() -> bool {
    WAITING.load(Ordering::Acquire)
}

fn effective_target() -> (&'static str, &'static str) {
    *THEME_TARGET.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Keeps font hooks active until resets finish flushing GPUI's cache inside `hand_over`.
fn hook_wanted() -> bool {
    effective_target() != ("", "") || waiting()
}

fn can_hand_over() -> bool {
    ADD.load(Ordering::Acquire) != 0 && super::FOUND.get().is_some()
}

fn apply_target(hand_over_ready: bool, log: &Logger) {
    let effective = effective_target();
    if !hand_over_ready {
        // No `add_fonts`, or no container layout to call it in: the families change at once.
        *THEME.write().unwrap_or_else(PoisonError::into_inner) = effective;
    } else if *THEME.read().unwrap_or_else(PoisonError::into_inner) != effective {
        WAITING.store(true, Ordering::Release);
    }
    if let Err(why) = hook(hook_wanted()) {
        log.log(&format!("element rules: @font-face off ({why})"));
    }
}

/// Reads the files of `faces` and sets the families they make Discord's stand for: `local()`
/// names a family, a `url()` face named for one of Discord's families stands for the one family
/// in its file. `dir` is the theme file's folder.
pub(super) fn apply(faces: &[Face], dir: Option<&Path>, log: &Logger) {
    let themes = Paths::resolve().data.join("themes");
    let roots = [dir.map(Path::to_path_buf), Some(themes)];
    let mut theme = ("", "");
    // Files are staged and only handed over once every face is decided, so the caps
    // below bound what one application reads and keeps, not just each file: the same
    // file named by several faces is read once, at most MOST_FACES distinct files are
    // read, and at most MOST_BYTES of new font data (and MOST_KEPT_BYTES for the
    // process) is taken in. A face past a cap is left out and said so, like a file
    // that cannot be read.
    let mut staged: Vec<StagedFont> = Vec::new();
    let mut seen: std::collections::HashMap<PathBuf, Vec<String>> = Default::default();
    let mut read_bytes: u64 = 0;
    let kept_bytes: u64 = LOADED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .map(|(_, size, _, _)| *size)
        .sum();
    let kept_files = LOADED.lock().unwrap_or_else(PoisonError::into_inner).len();
    if faces.len() > 256 {
        log.log("element rules: more than 256 @font-face rules; the rest are left out");
    }
    for face in faces.iter().take(256) {
        let family = match &face.src {
            Src::Local(family) => family.clone(),
            Src::Url(url) => {
                let families = match resolve(url, &roots).and_then(|path| {
                    if let Some(families) = seen.get(&path) {
                        return Ok(families.clone());
                    }
                    if seen.len() >= MOST_FACES {
                        return Err(format!(
                            "{url} left out: more than {MOST_FACES} font files in one theme"
                        ));
                    }
                    // The size first, so a file past the remaining room is not read
                    // whole only to be dropped; the staged bytes are checked again.
                    // A file already kept unchanged reads nothing and takes no room.
                    let meta = std::fs::metadata(&path).ok();
                    let size = meta.as_ref().map_or(0, |m| m.len());
                    let known = LOADED
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .iter()
                        .any(|(known, known_size, known_mtime, _)| {
                            *known == path
                                && *known_size == size
                                && *known_mtime == meta.as_ref().and_then(|m| m.modified().ok())
                        });
                    if !known
                        && kept_files + staged.iter().filter(|f| f.bytes.is_some()).count()
                            >= MOST_KEPT_FILES
                    {
                        return Err(format!(
                            "{url} left out: {MOST_KEPT_FILES} font files already kept"
                        ));
                    }
                    let size = if known { 0 } else { size };
                    if read_bytes.saturating_add(size) > MOST_BYTES
                        || kept_bytes.saturating_add(read_bytes).saturating_add(size)
                            > MOST_KEPT_BYTES
                    {
                        return Err(format!(
                            "{url} left out: the theme's font files pass the size kept"
                        ));
                    }
                    let font = read_font_at(path.clone())?;
                    let families = font.families.clone();
                    let new = font.bytes.as_ref().map_or(0, |b| b.len() as u64);
                    if read_bytes.saturating_add(new) > MOST_BYTES {
                        return Err(format!(
                            "{url} left out: the theme's font files pass the size kept"
                        ));
                    }
                    read_bytes += new;
                    seen.insert(path, families.clone());
                    staged.push(font);
                    Ok(families)
                }) {
                    Ok(families) => families,
                    Err(why) => {
                        log.log(&format!("element rules: line {}: {why}", face.line));
                        continue;
                    }
                };
                match families.as_slice() {
                    _ if families
                        .iter()
                        .any(|f| f.eq_ignore_ascii_case(&face.family)) =>
                    {
                        continue;
                    }
                    [only] if Role::of(&face.family).is_some() => only.clone(),
                    _ => {
                        log.log(&format!(
                            "element rules: line {}: {url} holds {}, not {}",
                            face.line,
                            families.join(", "),
                            face.family
                        ));
                        continue;
                    }
                }
            }
        };
        let slot = match Role::of(&face.family) {
            Some(Role::Main) => &mut theme.0,
            Some(Role::Mono) => &mut theme.1,
            None => {
                log.log(&format!(
                    "element rules: line {}: @font-face for {}: only Discord's families (gg sans, \
                     gg sans mono) take another",
                    face.line, face.family
                ));
                continue;
            }
        };
        if slot.is_empty() {
            *slot = crate::hooks::element::intern(family.trim()).unwrap_or("");
        }
    }
    commit_fonts(staged);
    *THEME_TARGET.lock().unwrap_or_else(PoisonError::into_inner) = theme;
    apply_target(can_hand_over(), log);
}

/// Puts the `resolve_font` detour and the names' in or takes them out.
fn hook(wanted: bool) -> Result<(), String> {
    let target = RESOLVE.load(Ordering::Acquire);
    let mut made = HOOK.lock().unwrap_or_else(PoisonError::into_inner);
    let enabled = made.as_ref().is_some_and(|(_, h)| h.is_enabled());
    if enabled == wanted {
        return Ok(());
    }
    if target == 0 {
        return Err("resolve_font was not located".to_owned());
    }
    if made.is_none() {
        let mut set = HookSet::new();
        // SAFETY: `resolve_font` as the structural locator found it, `(self, &Font) -> FontId`,
        // which the detour takes and passes on unchanged but for the family.
        let hook = unsafe { set.add(target as *const (), on_resolve_font as *const ()) }
            .map_err(|e| e.to_string())?;
        ORIGINAL.store(hook.original() as usize, Ordering::Release);
        let name = NAME.load(Ordering::Acquire);
        if name != 0 {
            // SAFETY: the function as the structural locator found it, `(style, size, cx)` with a
            // return slot, as `NameFn` says.
            match unsafe { add_name_font(&mut set, name) } {
                Ok(original) => NAME_ORIGINAL.store(original, Ordering::Release),
                Err(why) => crate::log::Logger::from_env().log(&format!(
                    "element rules: names keep the widths of the font they were first drawn in \
                     ({why})"
                )),
            }
        }
        *made = Some((set, hook));
    }
    let (set, _) = made.as_ref().ok_or("no hook")?;
    if wanted {
        set.install_all()
    } else {
        set.uninstall_all()
    }
    .map_err(|e| e.to_string())
}

/// Adds [`on_name_font`]'s detour on `name` to `set` and gives the original as a [`NameFn`].
///
/// arm64 passes the return slot in `x8` and the style in `x0`, so there both go through a stub
/// that moves them ([`crate::macos::call`]).
///
/// # Safety
/// `name` is what picks a display name's font, of [`NameFn`]'s arguments and result.
unsafe fn add_name_font(set: &mut HookSet, name: usize) -> Result<usize, HookError> {
    let detour = on_name_font as *const () as usize;
    #[cfg(target_os = "macos")]
    let detour = crate::macos::call::sret_entry(detour).map_err(HookError::from)?;
    // SAFETY: the caller's function, whose arguments the detour takes and passes on unchanged.
    let hook = unsafe { set.add(name as *const (), detour as *const ()) }?;
    let original = hook.original() as usize;
    #[cfg(target_os = "macos")]
    let original = crate::macos::call::sret_thunk(original).map_err(HookError::from)?;
    Ok(original)
}

/// Where the font file `url` is, inside one of `roots`: both are canonicalised and the
/// file must lie inside the root it was found under, so `..`, a link out of the folder
/// or an absolute path naming somewhere else is refused.
fn resolve(url: &str, roots: &[Option<PathBuf>]) -> Result<PathBuf, String> {
    // Before anything looks for the file: looking is what reaches the other computer.
    if crate::theme::is_network_path(url) {
        return Err(format!("{url} is on another computer"));
    }
    roots
        .iter()
        .flatten()
        .find_map(|root| {
            let root = std::fs::canonicalize(root).ok()?;
            let path = std::fs::canonicalize(root.join(url)).ok()?;
            path.starts_with(&root).then_some(path)
        })
        .ok_or_else(|| {
            format!("no font file {url} next to the theme or in PhoeCord's themes folder")
        })
}

/// Reads the font file `url`, inside one of `roots`, reloading if size or mtime changed.
#[cfg(test)]
fn load(url: &str, roots: &[Option<PathBuf>]) -> Result<Vec<String>, String> {
    load_at(resolve(url, roots)?)
}

struct StagedFont {
    path: PathBuf,
    size: u64,
    mtime: Option<SystemTime>,
    families: Vec<String>,
    bytes: Option<Vec<u8>>,
}

/// `path`'s bytes, at most `most` of them: one byte more is read to tell, and refused.
fn read_capped(path: &Path, most: u64) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(most + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > most {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("larger than {} MiB", most >> 20),
        ));
    }
    Ok(bytes)
}

fn read_font_at(path: PathBuf) -> Result<StagedFont, String> {
    let failed = |err: &dyn std::fmt::Display| format!("{}: {err}", path.display());
    let meta = std::fs::metadata(&path).map_err(|e| failed(&e))?;
    let size = meta.len();
    let mtime = meta.modified().ok();
    let known = LOADED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|(known, known_size, known_mtime, _)| {
            *known == path && *known_size == size && *known_mtime == mtime
        })
        .map(|(_, _, _, families)| families.clone());
    if let Some(families) = known {
        return Ok(StagedFont {
            path,
            size,
            mtime,
            families,
            bytes: None,
        });
    }
    if size > LARGEST {
        return Err(failed(&format_args!("larger than {} MiB", LARGEST >> 20)));
    }
    // The cap is on the read itself, not only on the size above: a file swapped or grown
    // between the two must not be held whole either.
    let bytes = read_capped(&path, LARGEST).map_err(|e| failed(&e))?;
    let families = families_in(&bytes);
    if families.is_empty() {
        return Err(failed(&"not a font file"));
    }
    Ok(StagedFont {
        path,
        size,
        mtime,
        families,
        bytes: Some(bytes),
    })
}

fn commit_fonts(staged: Vec<StagedFont>) {
    let mut loaded = LOADED.lock().unwrap_or_else(PoisonError::into_inner);
    let mut new_bytes = Vec::new();
    for font in staged {
        let Some(bytes) = font.bytes else {
            continue;
        };
        if loaded.iter().any(|(known, size, mtime, _)| {
            *known == font.path && *size == font.size && *mtime == font.mtime
        }) {
            continue;
        }
        if let Some(entry) = loaded
            .iter_mut()
            .find(|(known, _, _, _)| *known == font.path)
        {
            entry.1 = font.size;
            entry.2 = font.mtime;
            entry.3 = font.families;
        } else {
            loaded.push((font.path, font.size, font.mtime, font.families));
        }
        new_bytes.push(Box::leak(bytes.into_boxed_slice()) as &'static [u8]);
    }
    drop(loaded);
    if !new_bytes.is_empty() {
        PENDING
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(new_bytes);
        WAITING.store(true, Ordering::Release);
    }
}

/// Family name for each SFNT face, preferring typographic family (ID 16) over ID 1 and English.
/// Reads up to 256 faces in a `ttcf` collection; malformed data yields an empty list.
/// A single-face file must start with a known SFNT scaler tag, so arbitrary bytes
/// carrying a fake `name` table are rejected before Discord ever sees them.
fn families_in(file: &[u8]) -> Vec<String> {
    const SFNT_SCALER_TAGS: [&[u8]; 4] = [b"\x00\x01\x00\x00", b"OTTO", b"true", b"typ1"];
    if !file.starts_with(b"ttcf") && !SFNT_SCALER_TAGS.iter().any(|tag| file.starts_with(tag)) {
        return Vec::new();
    }
    const FACES: usize = 256;
    let word = |at: usize| {
        Some(u16::from_be_bytes(
            file.get(at..at.checked_add(2)?)?.try_into().ok()?,
        ))
    };
    let long = |at: usize| {
        Some(u32::from_be_bytes(file.get(at..at.checked_add(4)?)?.try_into().ok()?) as usize)
    };
    let family = |face: usize| -> Option<String> {
        let num_tables = usize::from(word(face.checked_add(4)?)?);
        let table_base = face.checked_add(12)?;
        let mut name_record = None;
        for index in 0..num_tables {
            let at = table_base.checked_add(16usize.checked_mul(index)?)?;
            if file.get(at..at.checked_add(4)?) == Some(b"name") {
                name_record = Some(at);
                break;
            }
        }
        let name = long(name_record?.checked_add(8)?)?;
        let strings = name.checked_add(usize::from(word(name.checked_add(4)?)?))?;
        let count = usize::from(word(name.checked_add(2)?)?);
        let record_base = name.checked_add(6)?;
        let mut best = None::<(u8, String)>;
        for index in 0..count {
            let Some(at) = record_base.checked_add(12usize.checked_mul(index)?) else {
                break;
            };
            let [platform, encoding, language, id, len, offset] = [0, 2, 4, 6, 8, 10]
                .map(|field| at.checked_add(field).and_then(word).unwrap_or(u16::MAX));
            if id != 1 && id != 16 {
                continue;
            }
            let Some(start) = strings.checked_add(usize::from(offset)) else {
                continue;
            };
            let Some(end) = start.checked_add(usize::from(len)) else {
                continue;
            };
            let Some(bytes) = file.get(start..end) else {
                continue;
            };
            let text = match (platform, encoding) {
                (0 | 3, _) => {
                    let units = bytes
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|&unit| u16::from_be_bytes(unit));
                    String::from_utf16(&units.collect::<Vec<_>>()).ok()
                }
                (1, 0) if bytes.is_ascii() => Some(String::from_utf8_lossy(bytes).into_owned()),
                _ => None,
            };
            let english = match platform {
                0 => true,
                3 => language == 0x409,
                _ => language == 0,
            };
            let rank = u8::from(id == 16) * 2 + u8::from(english);
            if let Some(text) = text.filter(|text| !text.trim().is_empty() && text.len() <= 256)
                && best.as_ref().is_none_or(|(known, _)| rank > *known)
            {
                best = Some((rank, text));
            }
        }
        best.map(|(_, text)| text)
    };
    let faces = if file.starts_with(b"ttcf") {
        let count = long(8).map_or(0, |count| count.min(FACES));
        (0..count)
            .filter_map(|index| {
                12usize
                    .checked_add(4usize.checked_mul(index)?)
                    .and_then(long)
            })
            .collect()
    } else {
        vec![0]
    };
    let mut families = Vec::new();
    for found in faces.into_iter().filter_map(family) {
        if !families.contains(&found) {
            families.push(found);
        }
    }
    families
}

#[cfg(test)]
fn load_at(path: PathBuf) -> Result<Vec<String>, String> {
    let staged = read_font_at(path)?;
    let families = staged.families.clone();
    commit_fonts(vec![staged]);
    Ok(families)
}

/// Hands the files [`load`] read to the text system: on Discord's UI thread, which owns it, once
/// `resolve_font` saw it. As borrowed `Cow`s, in a `Vec` from Discord's allocator, which the text
/// system frees; an empty one when only the families changed, for the caches it clears.
pub(crate) fn hand_over() {
    /// `Cow::Borrowed`, in the capacity word of `Cow::Owned`'s `Vec`.
    const BORROWED: usize = 1 << 63;
    let (system, add) = (SYSTEM.load(Ordering::Acquire), ADD.load(Ordering::Acquire));
    if system == 0 {
        return;
    }
    let mut fonts = PENDING.lock().unwrap_or_else(PoisonError::into_inner);
    WAITING.store(false, Ordering::Release);
    *THEME.write().unwrap_or_else(PoisonError::into_inner) = effective_target();
    let alloc = super::layout::builders()
        .and_then(|b| b.styling)
        .map(|s| s.alloc);
    // SAFETY: Discord's own allocator, an entry of three words for each font.
    let buffer = alloc
        .filter(|_| add != 0 && !fonts.is_empty())
        .map(|alloc| unsafe { alloc(fonts.len() * 24, 8) })
        .filter(|&buffer| buffer != 0);
    if buffer.is_none() && !fonts.is_empty() {
        Logger::from_env()
            .log("element rules: a theme's font files are left out (no add_fonts or allocator)");
        fonts.clear();
    }
    if add == 0 {
        return;
    }
    let count = fonts.len();
    // An empty `Vec` owns no buffer: its pointer is its entries' alignment.
    let buffer = buffer.unwrap_or(8);
    for (index, font) in fonts.drain(..).enumerate() {
        // SAFETY: `buffer` holds `count` entries of three words.
        unsafe {
            ((buffer + index * 24) as *mut [usize; 3]).write_unaligned([
                BORROWED,
                font.as_ptr() as usize,
                font.len(),
            ]);
        }
    }
    drop(fonts);
    let mut list = [count, buffer, count];
    // SAFETY: `add_fonts` as located, on the `TextSystem` `resolve_font` was handed on this
    // thread, given a `Vec` it owns from here on; the borrowed bytes live for the process.
    let error = unsafe { std::mem::transmute::<usize, AddFn>(add)(system, &raw mut list) };
    let log = Logger::from_env();
    if error != 0 {
        // The `anyhow::Error` is left alone: its vtable is Discord's.
        log.log("element rules: Discord's text system refused a theme's font files");
    } else if count == 0 {
        log.log("element rules: the theme's font families changed; fonts are looked up again");
    } else {
        log.log(&format!(
            "element rules: handed {count} font file(s) to the text system"
        ));
    }
    // What was drawn meanwhile is in the fonts from before.
    super::refresh::want();
}

/// `resolve_font(self, font)`: notes the text system, maps the family, looks it up.
unsafe extern "C" fn on_resolve_font(system: usize, font: usize) -> usize {
    SYSTEM.store(system, Ordering::Release);
    // SAFETY: `resolve_font` received a live `&Font` whose family `SharedString` starts it.
    unsafe { stand_in(font) };
    let original = ORIGINAL.load(Ordering::Acquire);
    // SAFETY: the relocated original, set before the detour went in, with Discord's arguments.
    unsafe { std::mem::transmute::<usize, ResolveFn>(original)(system, font) }
}

/// The display names' font: Discord's choice, its family the one it is measured and drawn in.
unsafe extern "C" fn on_name_font(out: usize, style: usize, size: usize, cx: usize) -> usize {
    let original = NAME_ORIGINAL.load(Ordering::Acquire);
    // SAFETY: the relocated original, set before the detour went in, with Discord's arguments.
    let font = unsafe { std::mem::transmute::<usize, NameFn>(original)(out, style, size, cx) };
    // SAFETY: the original wrote `out`, whose family `SharedString` starts it.
    unsafe { stand_in(out) };
    font
}

/// Names the theme's family in the `SharedString` at `family` if Discord's there stands for it.
///
/// # Safety
/// `family` is null or a live `SharedString` the caller may write.
unsafe fn stand_in(family: usize) {
    let theme = *THEME.read().unwrap_or_else(PoisonError::into_inner);
    // A panic must not unwind into Discord.
    let _ = std::panic::catch_unwind(|| {
        if theme == ("", "") || family == 0 {
            return;
        }
        // SAFETY: the caller's `SharedString`.
        let Some((_, ptr, len)) = (unsafe { super::path::shared_text(family as *const u8) }) else {
            return;
        };
        if len > 256 {
            return;
        }
        // SAFETY: the family's own bytes, live with its `SharedString`.
        let bytes = unsafe { std::slice::from_raw_parts(ptr as *const u8, len) };
        let Some(role) = std::str::from_utf8(bytes).ok().and_then(Role::of) else {
            return;
        };
        let to = match role {
            Role::Main => theme.0,
            Role::Mono => theme.1,
        };
        if to.is_empty() {
            return;
        }
        // SAFETY: the caller's `SharedString` outlives the call, and a static string needs no
        // drop. An `Arc` family overwritten keeps one count it never gives back, so its bytes
        // live on, bounded by Discord's few families.
        unsafe {
            (family as *mut [usize; 3]).write_unaligned([0x18, to.as_ptr() as usize, to.len()])
        };
    });
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn set_waiting(value: bool) {
        WAITING.store(value, Ordering::Release);
    }

    #[test]
    fn discords_families_are_known_by_their_start() {
        assert_eq!(Role::of("gg sans"), Some(Role::Main));
        assert_eq!(Role::of("GG Sans Mono"), Some(Role::Mono));
        assert_eq!(Role::of("ABC Ginto Nord"), Some(Role::Main));
        assert_eq!(Role::of("Figtree"), None);
    }

    /// The name font's detour puts the theme's family in what the original wrote.
    #[test]
    fn a_names_font_is_the_themes() {
        let _guard = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        unsafe extern "C" fn discords(out: usize, _: usize, _: usize, _: usize) -> usize {
            let family = "gg sans";
            // SAFETY: the test's `out`.
            unsafe {
                (out as *mut [usize; 3]).write([0x18, family.as_ptr() as usize, family.len()]);
            }
            out
        }
        let named = || {
            let mut out = [0_usize; 3];
            let at = &raw mut out as usize;
            // SAFETY: `out` holds a `SharedString`, which `discords` writes.
            assert_eq!(unsafe { on_name_font(at, 0, 0, 0) }, at);
            // SAFETY: the static string either wrote.
            unsafe { std::str::from_utf8(std::slice::from_raw_parts(out[1] as *const u8, out[2])) }
                .unwrap()
        };
        NAME_ORIGINAL.store(discords as *const () as usize, Ordering::Release);
        assert_eq!(named(), "gg sans");
        *THEME.write().unwrap() = ("DM Mono", "");
        assert_eq!(named(), "DM Mono");
        *THEME.write().unwrap() = ("", "");
        assert_eq!(named(), "gg sans");
    }

    /// On arm64 the font comes back through `x8` and the style is the first argument: the real
    /// detour, on a function of that shape, hands every argument on and writes where the caller
    /// asked.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_names_font_is_the_themes_on_arm64_too() {
        #[repr(C)]
        #[derive(Clone, Copy)]
        struct Font {
            family: [usize; 3],
            rest: [usize; 3],
        }
        #[inline(never)]
        extern "C" fn discords(style: usize, size: usize, cx: usize) -> Font {
            let family = std::hint::black_box("gg sans");
            Font {
                family: [0x18, family.as_ptr() as usize, family.len()],
                rest: [style, size, cx],
            }
        }
        let _guard = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        let call = std::hint::black_box(discords as extern "C" fn(usize, usize, usize) -> Font);
        let asked = || {
            let font = call(5, 16, 0x77);
            let [_, ptr, len] = font.family;
            // SAFETY: the static string `discords` or the detour wrote.
            let family = unsafe {
                std::str::from_utf8(std::slice::from_raw_parts(ptr as *const u8, len)).unwrap()
            };
            (family, font.rest)
        };
        let mut set = HookSet::new();
        // SAFETY: `discords` has the arguments and the return slot of `NameFn`.
        let original = unsafe { add_name_font(&mut set, call as usize) }.unwrap();
        NAME_ORIGINAL.store(original, Ordering::Release);
        set.install_all().unwrap();
        *THEME.write().unwrap() = ("DM Mono", "");
        let themed = asked();
        *THEME.write().unwrap() = ("", "");
        let plain = asked();
        set.uninstall_all().unwrap();
        assert_eq!(themed, ("DM Mono", [5, 16, 0x77]));
        assert_eq!(plain, ("gg sans", [5, 16, 0x77]));
    }

    #[test]
    fn a_font_file_outside_the_theme_folders_is_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let theme = dir.path().join("theme");
        std::fs::create_dir_all(&theme).unwrap();
        std::fs::write(dir.path().join("outside.ttf"), b"x").unwrap();
        let roots = [Some(theme.clone())];
        assert!(load("../outside.ttf", &roots).is_err());
        std::fs::write(theme.join("inside.ttf"), b"not a font").unwrap();
        let why = load("inside.ttf", &roots).unwrap_err();
        assert!(why.ends_with("not a font file"), "{why}");
    }

    #[test]
    fn a_font_read_is_capped_on_the_read_itself() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("face.ttf");
        std::fs::write(&path, [0_u8; 9]).unwrap();
        let err = read_capped(&path, 8).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
        assert_eq!(read_capped(&path, 9).unwrap().len(), 9);

        // Over the real cap, the load refuses it with the size message, unread whole.
        std::fs::File::create(&path)
            .unwrap()
            .set_len(LARGEST + 1)
            .unwrap();
        let why = load_at(path).unwrap_err();
        assert!(why.ends_with("larger than 64 MiB"), "{why}");
    }

    /// A face's typographic family wins over its family, English over other languages, and a
    /// file cut short holds none.
    #[test]
    fn a_font_file_holds_the_families_its_name_table_says() {
        let utf16 = |text: &str| {
            text.encode_utf16()
                .flat_map(u16::to_be_bytes)
                .collect::<Vec<_>>()
        };
        let names = [
            (3_u16, 1_u16, 0x407_u16, 16_u16, utf16("Deutsch")),
            (3, 1, 0x409, 1, utf16("Plain")),
            (3, 1, 0x409, 16, utf16("Typo")),
            (1, 0, 0, 1, b"Mac".to_vec()),
        ];
        let mut file = vec![0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        file.extend(b"name");
        file.extend([0; 4]);
        file.extend(28_u32.to_be_bytes());
        file.extend([0; 4]);
        let count = u16::try_from(names.len()).expect("count");
        file.extend([0, 0]);
        file.extend(count.to_be_bytes());
        file.extend((6 + 12 * count).to_be_bytes());
        let mut strings = Vec::<u8>::new();
        for (platform, encoding, language, id, text) in &names {
            let fields = [*platform, *encoding, *language, *id];
            let at = u16::try_from(strings.len()).expect("offset");
            let len = u16::try_from(text.len()).expect("len");
            file.extend(
                fields
                    .into_iter()
                    .chain([len, at])
                    .flat_map(u16::to_be_bytes),
            );
            strings.extend(text);
        }
        file.extend(strings);
        assert_eq!(families_in(&file), ["Typo"]);
        assert_eq!(families_in(&file[..40]), Vec::<String>::new());
    }

    pub(crate) static LOCK: Mutex<()> = Mutex::new(());

    fn reset_state() {
        *THEME.write().unwrap_or_else(PoisonError::into_inner) = ("", "");
        *THEME_TARGET.lock().unwrap_or_else(PoisonError::into_inner) = ("", "");
        LOADED
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        PENDING
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        WAITING.store(false, Ordering::Release);
        ADD.store(0, Ordering::Release);
        RESOLVE.store(0, Ordering::Release);
    }

    fn sfnt_with_family(family: &str) -> Vec<u8> {
        let text: Vec<u8> = family.encode_utf16().flat_map(u16::to_be_bytes).collect();
        let mut file = vec![0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        file.extend(b"name");
        file.extend([0; 4]);
        file.extend(28_u32.to_be_bytes());
        file.extend([0; 4]);
        file.extend([0, 0, 0, 1]);
        file.extend(18_u16.to_be_bytes());
        let len = u16::try_from(text.len()).expect("len");
        for field in [3_u16, 1, 0x409, 1, len, 0] {
            file.extend(field.to_be_bytes());
        }
        file.extend(text);
        file
    }

    #[test]
    fn loaded_cache_reloads_when_file_size_or_mtime_changes_but_not_when_unchanged() {
        let _guard = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        reset_state();
        let dir = tempfile::tempdir().unwrap();
        let font_path = dir.path().join("face.ttf");
        std::fs::write(&font_path, sfnt_with_family("Alpha")).unwrap();
        let roots = [Some(dir.path().to_path_buf())];

        assert_eq!(load("face.ttf", &roots).unwrap(), vec!["Alpha"]);
        assert_eq!(PENDING.lock().unwrap().len(), 1);

        // Unchanged file must not be read or leaked again.
        assert_eq!(load("face.ttf", &roots).unwrap(), vec!["Alpha"]);
        assert_eq!(PENDING.lock().unwrap().len(), 1);

        // Different size triggers reload.
        std::fs::write(&font_path, sfnt_with_family("AlphaWide")).unwrap();
        assert_eq!(load("face.ttf", &roots).unwrap(), vec!["AlphaWide"]);
        assert_eq!(PENDING.lock().unwrap().len(), 2);

        // Same size with newer mtime triggers reload.
        let same_size = sfnt_with_family("Beta_Wide");
        assert_eq!(same_size.len(), sfnt_with_family("AlphaWide").len());
        std::fs::write(&font_path, same_size).unwrap();
        let file = std::fs::File::options()
            .write(true)
            .open(&font_path)
            .unwrap();
        file.set_modified(SystemTime::now() + std::time::Duration::from_secs(5))
            .unwrap();
        drop(file);
        assert_eq!(load("face.ttf", &roots).unwrap(), vec!["Beta_Wide"]);
        assert_eq!(PENDING.lock().unwrap().len(), 3);
        reset_state();
    }

    /// The same file named by several faces is read and kept once, however it is
    /// spelled, and faces past the count cap are left out rather than read.
    #[test]
    fn one_file_named_by_many_faces_is_read_once() {
        let _guard = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        reset_state();
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("face.ttf"), sfnt_with_family("Alpha")).unwrap();
        let face = |family: &str, url: &str| Face {
            family: family.to_owned(),
            src: Src::Url(url.to_owned()),
            line: 1,
            text: 0,
        };
        let mut faces = vec![
            face("gg sans", "face.ttf"),
            face("gg sans mono", "./face.ttf"),
        ];
        for _ in 0..MOST_FACES + 8 {
            faces.push(face("gg sans", "face.ttf"));
        }
        apply(&faces, Some(dir.path()), &Logger::new(None));
        assert_eq!(PENDING.lock().unwrap().len(), 1);
        assert_eq!(LOADED.lock().unwrap().len(), 1);
        reset_state();
    }

    #[test]
    fn reset_keeps_resolve_hook_until_hand_over_flushes_cache() {
        let _guard = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        reset_state();
        assert!(!hook_wanted());

        *THEME_TARGET.lock().unwrap() = ("Inter", "");
        assert!(hook_wanted());

        // Reset leaves WAITING set until hand_over clears it after flushing GPUI's cache.
        *THEME_TARGET.lock().unwrap() = ("", "");
        WAITING.store(true, Ordering::Release);
        assert!(hook_wanted());

        WAITING.store(false, Ordering::Release);
        assert!(!hook_wanted());
        reset_state();
    }
}
