//! The structural locators (task 2.4.22) as the loader uses them: the theme, background and
//! settings hook targets and layouts found from code flow
//! ([`phoecord_sigs::targets::Targets`]), first, with the AOB table of `signatures/*.toml` as the
//! fallback ([`crate::found::Scan`]).
//!
//! Building the function index takes seconds on a 300 MB exe, so what it finds is kept per build
//! in `%LOCALAPPDATA%\PhoeCord\locators.json` ([`Cache`]), keyed by the build (version and `.text`
//! hash) and by [`phoecord_sigs::SOURCE`], the hash of the locators' own code: an entry found by
//! other locator code is never trusted. Since #1160 an entry also names the PhoeCord release that
//! wrote it (another release runs the locators again) and keeps a fingerprint of its code: the
//! bytes a little way into each hooked function ([`Probe`]), compared before the entry is used, so
//! an entry that does not describe the running code is dropped instead of trusted. The worker
//! logs `structural cache: hit`, `miss (reason)` or `stale (reason)` at every start. The rule stays "exactly one match or off": a target whose
//! locator misses here is looked up in the AOB table, and a miss in both turns off only the
//! feature that needs it.

use crate::kept::Kept;
use crate::pe::Pe;
use phoecord_sigs::{
    image::{DataHits, Format, Image, Pdata, Segment},
    index::{Index, Isa},
    targets::Targets,
};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::path::{Path, PathBuf};

const IMAGE_SCN_MEM_EXECUTE: u32 = 0x2000_0000;
const IMAGE_SCN_MEM_READ: u32 = 0x4000_0000;
const IMAGE_SCN_MEM_WRITE: u32 = 0x8000_0000;

/// The structural view of a PE: its readable sections at `base + rva` and its `.pdata` function
/// table. `base` is where the module is (a running process) or its preferred `ImageBase` (a file,
/// whose static pointers are relative to it). `text` replaces `.text`'s bytes when another DLL
/// patched the running code (the exe file's own bytes, at the same RVAs). `None` for a PE that
/// is not x86-64 or has no function table.
pub fn image<'a>(pe: &Pe<'a>, base: usize, text: Option<&'a [u8]>) -> Option<Image<'a>> {
    let image = validation_image(pe, base, text)?;
    // The locators need the function table; without one there is nothing to locate with.
    image.pdata?;
    Some(image)
}

/// [`image`] for checking a located result against ([`crate::found::Scan`]): the same
/// segments, but a PE with no function table still gives an image (an entry is then
/// taken on its segment alone), where the locators would have nothing to work with.
/// `None` only for a PE that is not x86-64 or whose sections cannot be read.
pub fn validation_image<'a>(pe: &Pe<'a>, base: usize, text: Option<&'a [u8]>) -> Option<Image<'a>> {
    if pe.machine != 0x8664 {
        return None;
    }
    let (pdata_rva, pdata_len) = pe.exception_dir;
    let pdata = base
        .checked_add(pdata_rva as usize)
        .and_then(|at| Pdata::new(pe.machine, base, at, pdata_len as usize));
    let mut segments = Vec::new();
    for s in &pe.sections {
        if s.characteristics & IMAGE_SCN_MEM_READ == 0 {
            continue;
        }
        let bytes = match text {
            Some(t) if s.name == ".text" => t,
            _ => pe.section_data(s)?,
        };
        segments.push(Segment {
            addr: base.checked_add(s.virtual_address as usize)?,
            bytes: Cow::Borrowed(bytes),
            executable: s.characteristics & IMAGE_SCN_MEM_EXECUTE != 0,
            writable: s.characteristics & IMAGE_SCN_MEM_WRITE != 0,
        });
    }
    Some(Image {
        path: String::new(),
        format: Format::Pe,
        build_id: None,
        segments,
        eh_frame_hdr: None,
        arm_exidx: None,
        pdata,
        pointer_width: 8,
        function_starts: None,
        data_hits: DataHits::default(),
    })
}

/// Runs every target's locator on `pe` (see [`image`] for `base` and `text`).
pub fn locate(pe: &Pe<'_>, base: usize, text: Option<&[u8]>) -> Option<Targets> {
    let image = image(pe, base, text)?;
    let ix = Index::new(&image, Isa::X86_64 { win64: true });
    Some(Targets::locate(&ix))
}

/// Only the RVA of what holds message alerts back, for a gate-only start: the index and one
/// locator (seconds in the background, the whole set takes many times that).
pub fn alert_hold(pe: &Pe<'_>, base: usize) -> Result<usize, String> {
    let image = image(pe, base, None).ok_or("not an x86-64 exe with a function table")?;
    let ix = Index::new(&image, Isa::X86_64 { win64: true });
    let hold = phoecord_sigs::locate::alert_hold::alert_hold(&ix)?;
    hold.checked_sub(base)
        .ok_or_else(|| format!("{hold:#x} is below the image"))
}

/// What the structural locators found on the running build, once the loader ran them.
static CURRENT: std::sync::OnceLock<Structural> = std::sync::OnceLock::new();
/// The version of the build [`CURRENT`] was found on.
static BUILD: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// The running build's structural targets, once [`set_current`] was called (the loader, early in
/// its start); `None` before, in tools, and on an exe they cannot read.
pub fn current() -> Option<&'static Structural> {
    CURRENT.get()
}

/// Makes `s`, found on the build of version `build` (empty when it has none), what [`current`]
/// answers; a second call is ignored.
pub fn set_current(s: Structural, build: &str) {
    // The views whose render gives the `AnyElement` itself, for the surfaces that read it.
    #[cfg(feature = "dll")]
    for view in crate::found::View::ALL {
        if s.targets
            .traced_views
            .iter()
            .any(|name| name == view.signature())
        {
            crate::hooks::view_wrap::set_traced(view);
        }
    }
    let _ = BUILD.set(build.to_owned());
    let _ = CURRENT.set(s);
}

/// The running build's version as [`set_current`] was told, empty when unknown.
pub fn build() -> &'static str {
    BUILD.get().map_or("", String::as_str)
}

/// The struct layouts decoded on the running build ([`phoecord_sigs::table::Layouts`]), for the
/// per-build tables of the hooks to fall back to on a build they have no entry for.
pub fn layouts() -> Option<&'static phoecord_sigs::table::Layouts> {
    current().map(|s| &s.targets.layouts)
}

/// The targets found structurally for the running build, as the loader asks for them.
#[derive(Clone, Debug)]
pub struct Structural {
    pub targets: Targets,
}

/// The image element's size the loader builds (`hooks::image::IMAGE_SIZE`, #438): the
/// structural `element_image_into_any` is taken only for an element of this size.
const IMAGE_ELEMENT_SIZE: usize = 0x320;
#[cfg(feature = "dll")]
const _: () = assert!(IMAGE_ELEMENT_SIZE == crate::hooks::image::IMAGE_SIZE);

impl Structural {
    /// The RVA a signature name stands for, when the structural locators know that name:
    /// `Some(Ok)` found, `Some(Err)` missed (the caller falls back to the AOB table), `None` a
    /// name they do not cover.
    pub fn rva(&self, name: &str) -> Option<Result<u32, String>> {
        rva_in(&self.targets, name)
    }

    /// One log line per target.
    pub fn report(&self) -> Vec<String> {
        self.targets
            .report()
            .into_iter()
            .map(|(name, r)| match r {
                Ok(v) => format!("structural {name}: {v}"),
                Err(e) => format!("structural {name}: missed ({e})"),
            })
            .collect()
    }
}

/// [`Structural::rva`] on a bare [`Targets`] (the cache's fingerprint reads it too).
fn rva_in(t: &Targets, name: &str) -> Option<Result<u32, String>> {
    use crate::found as f;
    let found: Result<usize, String> = match name {
        f::RUST_ALLOC => t.allocator.as_ref().map(|a| a.alloc).map_err(Clone::clone),
        f::RUST_DEALLOC => t
            .allocator
            .as_ref()
            .map(|a| a.dealloc)
            .map_err(Clone::clone),
        f::FRAME_SCHEDULE => t.frames.as_ref().map(|f| f.schedule).map_err(Clone::clone),
        f::APP_NOTIFY => t.frames.as_ref().map(|f| f.notify).map_err(Clone::clone),
        // A view render found from its type name; a miss falls back to the table.
        render if render.ends_with("_render") => {
            match t.view_renders.iter().find(|(n, _)| n == render) {
                Some((_, found)) => found.clone(),
                None => t.table.iter().find(|(n, _)| n == render)?.1.clone(),
            }
        }
        // #438: no per-build signature on 0.1.0.2498.
        f::ELEMENT_IMAGE_INTO_ANY => t.image_into_any.clone().and_then(|(rva, size)| match size {
            IMAGE_ELEMENT_SIZE => Ok(rva),
            _ => Err(format!("the image element is {size:#x} bytes")),
        }),
        other => t.table.iter().find(|(n, _)| n == other)?.1.clone(),
    };
    Some(found.and_then(|rva| {
        u32::try_from(rva).map_err(|_| format!("{name}: rva {rva:#x} does not fit"))
    }))
}

/// The PhoeCord release that wrote a cache entry: an entry of another release is stale (#1160),
/// so a PhoeCord update runs the locators once more even when their code hash stayed the same.
pub const PHOECORD: &str = env!("CARGO_PKG_VERSION");

/// Bytes of a probe ([`Probe`]).
pub const PROBE_LEN: usize = 16;
/// Where a probe starts, from the function's first byte: past the bytes a detour overwrites
/// (`hook::PATCH_SPAN`), so a hook PhoeCord put in from `DllMain` (from this very cache) does not
/// turn its own entry stale.
pub const PROBE_SKIP: u32 = 16;

/// The code names whose bytes the fingerprint keeps (functions only: data may change at run time).
const PROBED: &[&str] = &[
    crate::found::RUST_ALLOC,
    crate::found::RUST_DEALLOC,
    crate::found::FRAME_SCHEDULE,
    crate::found::APP_NOTIFY,
    "app_render",
    "dismiss_build",
    "dismiss_register",
    "element_click",
    "element_div",
    "element_group",
    "element_id",
    "element_image",
    "element_image_into_any",
    "element_image_source",
    "element_input_bar",
    "element_input_into_any",
    "element_input_new",
    "element_input_read",
    "element_input_value",
    "element_into_any",
    "element_layout",
    "element_push_child",
    "element_style",
    "element_style_default",
    "element_text",
    "settings_header",
    "settings_sidebar_clone_weak",
    "settings_sidebar_list",
    "settings_sidebar_push",
    "settings_sidebar_row",
    "settings_title",
];

/// A cheap check that a cached entry still describes the code it is used on (#1160): `bytes` (hex)
/// are the [`PROBE_LEN`] bytes at `rva + PROBE_SKIP` when the locators ran.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Probe {
    pub rva: u32,
    pub bytes: String,
}

/// Reads the [`PROBE_LEN`] bytes at `rva + PROBE_SKIP` of the image the cache is used on; `None`
/// when they are outside it.
pub type ReadProbe<'a> = dyn Fn(u32) -> Option<[u8; PROBE_LEN]> + 'a;

/// A reader that reads nothing, for images that are not a PE (macOS): no fingerprint is taken,
/// so the entries it writes are checked by build key, locator code and release only. An entry that
/// has probes is stale through it.
pub fn no_probes(_: u32) -> Option<[u8; PROBE_LEN]> {
    None
}

/// [`ReadProbe`] over a PE (mapped or file), `.text` read from `text` when given (the file's
/// bytes when another DLL patched the running code).
pub fn pe_probes<'a>(
    pe: &'a Pe<'a>,
    text: Option<&'a [u8]>,
) -> impl Fn(u32) -> Option<[u8; PROBE_LEN]> + 'a {
    move |rva: u32| {
        let at = rva.checked_add(PROBE_SKIP)?;
        let s = pe.sections.iter().find(|s| {
            at >= s.virtual_address && at - s.virtual_address < s.virtual_size.max(s.raw_size)
        })?;
        let bytes = match text {
            Some(t) if s.name == ".text" => t,
            _ => pe.section_data(s)?,
        };
        let off = (at - s.virtual_address) as usize;
        bytes.get(off..off.checked_add(PROBE_LEN)?)?.try_into().ok()
    }
}

/// The code RVAs of `t` the fingerprint keeps, sorted, each once.
pub fn probe_rvas(t: &Targets) -> Vec<u32> {
    let mut rvas: Vec<u32> = PROBED
        .iter()
        .filter_map(|name| rva_in(t, name)?.ok())
        .collect();
    let more = [
        t.mana_theme.as_ref().ok().map(|m| m.set_global),
        t.mana_theme.as_ref().ok().map(|m| m.global),
        t.mana_theme.as_ref().ok().map(|m| m.sync_theme),
        t.mana_theme.as_ref().ok().map(|m| m.sync_pool),
        t.mana_theme.as_ref().ok().map(|m| m.get_mut),
        t.overlay_render.as_ref().ok().map(|o| o.render),
        t.settings_page.as_ref().ok().map(|s| s.render),
        t.access_gate.as_ref().ok().copied(),
    ];
    rvas.extend(
        more.into_iter()
            .flatten()
            .filter_map(|r| u32::try_from(r).ok()),
    );
    rvas.sort_unstable();
    rvas.dedup();
    rvas
}

/// The fingerprint of `t` on the image `read` reads: one probe per readable code RVA.
pub fn fingerprint(t: &Targets, read: &ReadProbe<'_>) -> Vec<Probe> {
    probe_rvas(t)
        .into_iter()
        .filter_map(|rva| {
            Some(Probe {
                rva,
                bytes: hex(&read(rva)?),
            })
        })
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// One cached result: the build it was found on, the locator code and the PhoeCord release that
/// found it, the fingerprint of its code ([`Probe`]), and what.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
struct Entry {
    build: String,
    source: String,
    /// Empty in an entry written before #1160: such an entry is stale.
    #[serde(default)]
    phoecord: String,
    #[serde(default)]
    fingerprint: Vec<Probe>,
    /// OS/arch the entry was found on; empty in older entries (stale).
    #[serde(default)]
    platform: String,
    /// Loader cache generation; bumped when how targets are read changes
    /// without the locator source or release changing.
    #[serde(default)]
    loader: String,
    targets: Targets,
}

/// This process's platform, part of every cache entry's identity.
pub const PLATFORM: &str = if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
    "windows-x86_64"
} else if cfg!(all(target_os = "windows", target_arch = "aarch64")) {
    "windows-aarch64"
} else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    "macos-aarch64"
} else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
    "macos-x86_64"
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    "linux-x86_64"
} else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
    "linux-aarch64"
} else {
    "other"
};
/// The loader cache generation written now.
pub const LOADER_GENERATION: &str = "2";

impl Entry {
    /// Why this entry cannot be used for `source` on this release and image, or `Ok`.
    fn check(&self, source: &str, phoecord: &str, read: &ReadProbe<'_>) -> Result<(), String> {
        self.check_release(source, phoecord)?;
        self.check_code(read)
    }

    /// Why this entry was not written by locator code `source` of release `phoecord`, or `Ok`.
    fn check_release(&self, source: &str, phoecord: &str) -> Result<(), String> {
        if self.fingerprint.len() > MAX_PROBES {
            return Err(format!(
                "a fingerprint of {} probes, more than any entry this release writes",
                self.fingerprint.len()
            ));
        }
        if self.source != source {
            return Err(format!(
                "found by other locator code ({} here {source})",
                self.source
            ));
        }
        // Before the platform: an entry of an older release has no platform
        // or generation either, and that is the plainer reason it is stale.
        if self.phoecord != phoecord {
            return Err(format!(
                "written by PhoeCord {}, this is {phoecord}",
                if self.phoecord.is_empty() {
                    "of an older release"
                } else {
                    self.phoecord.as_str()
                }
            ));
        }
        if self.platform != PLATFORM || self.loader != LOADER_GENERATION {
            return Err(format!(
                "written for platform {:?} loader generation {:?}, \
                 this is {PLATFORM} {LOADER_GENERATION}",
                self.platform, self.loader
            ));
        }
        if !self.targets.worth_keeping() {
            return Err("mostly misses: not worth keeping".to_owned());
        }
        Ok(())
    }

    /// Early use (before the build hash is known) needs a fingerprint
    /// covering every probed function: an empty or partial one proves
    /// nothing about the running code.
    fn check_code_early(&self, read: &ReadProbe<'_>) -> Result<(), String> {
        let want = probe_rvas(&self.targets);
        if want.is_empty() {
            return Err("no probed functions".to_owned());
        }
        for rva in want {
            if !self.fingerprint.iter().any(|p| p.rva == rva) {
                return Err(format!("no fingerprint probe at {rva:#x}"));
            }
        }
        self.check_code(read)
    }

    /// Why the code under this entry's probes is not what it was, or `Ok`.
    fn check_code(&self, read: &ReadProbe<'_>) -> Result<(), String> {
        for p in &self.fingerprint {
            if p.bytes.len() != PROBE_LEN * 2 {
                return Err(format!(
                    "the probe at {:#x} is not {PROBE_LEN} bytes",
                    p.rva
                ));
            }
            match read(p.rva) {
                Some(b) if hex(&b) == p.bytes => {}
                Some(_) => return Err(format!("the code at {:#x} changed", p.rva)),
                None => return Err(format!("the code at {:#x} is not readable", p.rva)),
            }
        }
        Ok(())
    }
}

/// What the cache holds for a build ([`Cache::lookup`]), with the reason for a miss or a stale
/// entry, for the `structural cache:` log line.
#[derive(Debug, PartialEq, Eq)]
pub enum Lookup<'a> {
    Hit(&'a Targets),
    /// No entry for this build (a first start, or a Discord update).
    Miss(String),
    /// An entry for this build that cannot be used (other locator code, a PhoeCord update, a
    /// fingerprint that does not match).
    Stale(String),
}

impl Lookup<'_> {
    /// `hit`, `miss (reason)` or `stale (reason)`.
    pub fn describe(&self) -> String {
        match self {
            Lookup::Hit(_) => "hit".into(),
            Lookup::Miss(why) => format!("miss ({why})"),
            Lookup::Stale(why) => format!("stale ({why})"),
        }
    }
}

/// The per-build cache, `%LOCALAPPDATA%\PhoeCord\locators.json`.
#[derive(Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Cache {
    /// One that another release wrote and this one cannot read stays as it is ([`Kept`]).
    entries: Vec<Kept<Entry>>,
}

/// The most builds kept, unreadable entries among them; the oldest go first.
const KEEP: usize = 8;

/// The largest cache file read. Eight entries with their fingerprints are a few hundred
/// KB; one far past this is not held whole and counts as an empty cache (the locators
/// simply run again), however large it was made.
const MAX_BYTES: u64 = 8 << 20;
/// The most entries a read cache is used with, unreadable ones among them: what this
/// release writes is [`KEEP`], and a file naming far more is trimmed to its newest
/// before anything walks it.
const MAX_ENTRIES: usize = 64;
/// The most fingerprint probes one entry may carry: one per probed function, a few
/// dozen in all. More than this is not an entry this release wrote.
const MAX_PROBES: usize = 256;

impl Cache {
    /// Where the cache lives: `%LOCALAPPDATA%\PhoeCord\locators.json`.
    pub fn default_path(local_app_data: Option<std::ffi::OsString>) -> Option<PathBuf> {
        Some(
            PathBuf::from(local_app_data?)
                .join("PhoeCord")
                .join("locators.json"),
        )
    }

    /// The cache at `path`; a missing or unreadable file is an empty cache.
    pub fn load(path: &Path) -> Cache {
        Cache::parse(
            crate::search::read_up_to(path, MAX_BYTES)
                .ok()
                .filter(|b| b.len() as u64 <= MAX_BYTES)
                .as_deref(),
        )
    }

    fn parse(bytes: Option<&[u8]>) -> Cache {
        let mut cache: Cache = bytes
            .filter(|b| b.len() as u64 <= MAX_BYTES)
            .and_then(|b| serde_json::from_slice(b).ok())
            .unwrap_or_default();
        // The newest are at the end; anything past the cap is the oldest.
        let extra = cache.entries.len().saturating_sub(MAX_ENTRIES);
        cache.entries.drain(..extra);
        cache
    }

    /// The entries this release can read, the oldest first.
    fn read(&self) -> impl DoubleEndedIterator<Item = &Entry> {
        self.entries.iter().filter_map(Kept::read)
    }

    /// Changes the file at `path` as it is now: another process (the loader inside Discord takes no
    /// [`crate::search::SearchLock`]) may have written it since it was last read.
    pub fn change(path: &Path, change: impl Fn(&mut Cache)) -> std::io::Result<()> {
        crate::search::change_whole(path, |old| {
            let mut cache = Cache::parse(old);
            change(&mut cache);
            Ok(serde_json::to_vec_pretty(&cache)?)
        })
    }

    /// Writes through a temporary file, so a crash never leaves half a file.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        crate::search::write_whole(path, &serde_json::to_vec_pretty(self)?)
    }

    /// What `source` (a locator source hash) found on `build`, written by this release; nothing
    /// otherwise. The fingerprint is not checked here ([`Cache::lookup`] does).
    pub fn get(&self, build: &str, source: &str) -> Option<&Targets> {
        self.read()
            .find(|e| e.build == build && e.check_release(source, PHOECORD).is_ok())
            .map(|e| &e.targets)
    }

    /// Whether the entry of `build` can be used, and why not ([`Lookup`]).
    pub fn lookup(&self, build: &str, source: &str, read: &ReadProbe<'_>) -> Lookup<'_> {
        self.lookup_as(build, source, PHOECORD, read)
    }

    /// [`Cache::lookup`] as release `phoecord` (tests).
    fn lookup_as(
        &self,
        build: &str,
        source: &str,
        phoecord: &str,
        read: &ReadProbe<'_>,
    ) -> Lookup<'_> {
        // The entry of this very PhoeCord when there is one: an update that is still to be put in
        // may have added its own.
        let of_build = || self.read().filter(|e| e.build == build);
        let Some(e) = of_build()
            .find(|e| e.check_release(source, phoecord).is_ok())
            .or_else(|| of_build().next_back())
        else {
            return Lookup::Miss(match self.read().next_back() {
                Some(last) => format!(
                    "no entry for build {build}: a new Discord build, last cached {}",
                    last.build
                ),
                None => "the cache is empty".into(),
            });
        };
        match e.check(source, phoecord, read) {
            Ok(()) => Lookup::Hit(&e.targets),
            Err(why) => Lookup::Stale(why),
        }
    }

    /// What `source` found on a build of file version `version` (any `.text` hash), when exactly
    /// one cached build of it was found by this locator code and this release: what the `DllMain`
    /// hooks use before the hash is known. No fingerprint check (macOS, whose entries have none).
    pub fn get_by_version(&self, version: &str, source: &str) -> Option<&Targets> {
        self.one_of_version(version, source).map(|e| &e.targets)
    }

    /// [`Cache::get_by_version`], and the entry's fingerprint must match the code `read` reads
    /// (#1160): a hot-fix build of the same version with other code is not used.
    pub fn get_by_version_checked(
        &self,
        version: &str,
        source: &str,
        read: &ReadProbe<'_>,
    ) -> Option<&Targets> {
        let e = self.one_of_version(version, source)?;
        e.check_code_early(read).ok().map(|()| &e.targets)
    }

    fn one_of_version(&self, version: &str, source: &str) -> Option<&Entry> {
        let prefix = format!("{version}+");
        let mut hits = self
            .read()
            .filter(|e| e.build.starts_with(&prefix) && e.check_release(source, PHOECORD).is_ok());
        let first = hits.next()?;
        hits.next().is_none().then_some(first)
    }

    /// Remembers `targets` for `build` and `source`, replacing what this release found there
    /// before; no fingerprint. Another release's entry stays until it is among the oldest: a
    /// PhoeCord update searches the client while the release before it still starts it.
    pub fn put(&mut self, build: &str, source: &str, targets: Targets) {
        self.put_with(build, source, targets, Vec::new());
    }

    /// [`Cache::put`] with the fingerprint taken where the locators ran.
    pub fn put_with(
        &mut self,
        build: &str,
        source: &str,
        targets: Targets,
        fingerprint: Vec<Probe>,
    ) {
        let own = [("build", build), ("source", source), ("phoecord", PHOECORD)];
        self.entries.retain(|e| !e.says(&own));
        if !targets.worth_keeping() {
            return;
        }
        self.entries.extend(Kept::new(Entry {
            build: build.to_string(),
            source: source.to_string(),
            phoecord: PHOECORD.to_string(),
            fingerprint,
            platform: PLATFORM.to_string(),
            loader: LOADER_GENERATION.to_string(),
            targets,
        }));
        let extra = self.entries.len().saturating_sub(KEEP);
        self.entries.drain(..extra);
    }
}

/// What the `DllMain` hooks resolve with, before the `.text` hash is known: the signature table
/// of the version `v` names (the whole table, hot-fix entries laid over the compiled-in ones), and
/// what the structural locators found on this version at an earlier start, when this locator code
/// and this release found it and its fingerprint matches the running code (`read`; reading the
/// cache is cheap, running the locators is not; the worker confirms the placement later with the
/// hashed build). The structural result is asked first only for the names it covers; every other
/// name comes from the table. A build with neither is an error.
pub fn early_tables<'a>(
    set: &'a crate::signatures::SignatureSet,
    v: &crate::version::ClientVersion,
    cache: Option<&Cache>,
    read: &ReadProbe<'_>,
) -> Result<(&'a [crate::signatures::Signature], Option<Structural>), String> {
    let version = v.file_version.as_deref().unwrap_or("unknown");
    let structural = cache
        .and_then(|c| c.get_by_version_checked(version, phoecord_sigs::SOURCE, read))
        .cloned()
        .map(|targets| Structural { targets });
    match (set.select(v), structural) {
        (Some((_, sigs)), structural) => Ok((sigs, structural)),
        (None, Some(structural)) => Ok((&[], Some(structural))),
        (None, None) => Err(format!(
            "no signature table and no cached structural result for build {version}"
        )),
    }
}

/// The cache key of a build: its file version and `.text` hash.
pub fn build_key(v: &crate::version::ClientVersion) -> String {
    format!(
        "{}+{}+{PLATFORM}",
        v.file_version.as_deref().unwrap_or("unknown"),
        v.text_hash
    )
}

/// How [`cached_checked`] got its targets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// From the cache.
    Cached,
    /// Located now: `lookup` is the cache's answer ([`Lookup::describe`]) that made them run.
    Located { lookup: String },
}

/// The targets of `build`: from the cache when its entry was found by this locator code and this
/// release and its fingerprint matches the image `read` reads, else located now (`run`) and
/// remembered with a fresh fingerprint. `cache` is `None` without a place to keep it.
pub fn cached_checked(
    cache: Option<&Path>,
    build: &str,
    read: &ReadProbe<'_>,
    run: impl FnOnce() -> Option<Targets>,
) -> Option<(Targets, Source)> {
    let source = phoecord_sigs::SOURCE;
    let stored = cache.map(Cache::load).unwrap_or_default();
    let lookup = match stored.lookup(build, source, read) {
        Lookup::Hit(t) => return Some((t.clone(), Source::Cached)),
        other if cache.is_none() => format!("{} (no place to keep it)", other.describe()),
        other => other.describe(),
    };
    let targets = run()?;
    if let Some(path) = cache.filter(|_| targets.worth_keeping()) {
        let fingerprint = fingerprint(&targets, read);
        // Into the file as it is after the search, seconds later.
        let _ = Cache::change(path, |stored| {
            stored.put_with(build, source, targets.clone(), fingerprint.clone());
        });
    }
    Some((targets, Source::Located { lookup }))
}

/// [`cached_checked`] without a fingerprint (images that are not a PE): `true` when cached.
pub fn cached_or(
    cache: Option<&Path>,
    build: &str,
    run: impl FnOnce() -> Option<Targets>,
) -> Option<(Targets, bool)> {
    cached_checked(cache, build, &no_probes, run).map(|(t, s)| (t, s == Source::Cached))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn targets(alloc: usize) -> Targets {
        fn miss<T>() -> Result<T, String> {
            Err("not in this test".to_string())
        }
        Targets {
            http: miss(),
            allocator: Ok(phoecord_sigs::targets::Allocator {
                alloc,
                dealloc: 0x2000,
            }),
            gateway_frames: miss(),
            gateway_send: miss(),
            gateway_send_text: miss(),
            frames: miss(),
            bytes_static: miss(),
            client_state: miss(),
            mana_theme: miss(),
            overlay_render: miss(),
            tweaks: phoecord_sigs::targets::Tweaks::missed("not in this test"),
            calls: miss(),
            collapse_channels: miss(),
            sidebar_widths: miss(),
            sounds: miss(),
            loading_tip: miss(),
            gif_send: miss(),
            burst_toggle: miss(),
            autocomplete: miss(),
            quick_switcher: miss(),
            friends_page: miss(),
            edit_last: miss(),
            voice_join: miss(),
            voice_switch: miss(),
            global_key: miss(),
            ctrl_enter: miss(),
            text_selection: miss(),
            message_update_parse: miss(),
            composer_draft: miss(),
            resolve_font: miss(),
            pane_commands: miss(),
            user_menu: miss(),
            rail: miss(),
            server_row: miss(),
            server_row_nodes: miss(),
            folder_switch: miss(),
            rail_tooltips: miss(),
            open_server: miss(),
            server_tooltip: miss(),
            mosaic: miss(),
            folder_grid: miss(),
            frame_draw: miss(),
            taskbar_overlay: miss(),
            tray_icon: miss(),
            mention_avatars: miss(),
            member_header: miss(),
            voice_user_row: miss(),
            voice_name_view: miss(),
            hover_bar: Err("not in this test".into()),
            avatar_viewer: miss(),
            settings_menu: miss(),
            image_into_any: miss(),
            view_renders: vec![("app_render".to_owned(), Ok(0x3000))],
            traced_views: Vec::new(),
            settings_page: Ok(phoecord_sigs::locate::settings_page::SettingsPageFns {
                render: 0x4000,
                switch_row: 0x4100,
                switch_label: 0x4200,
                switch_into_any: 0x4300,
            }),
            access_gate: Err("not in this test".into()),
            access_enforced: Err("not in this test".into()),
            alert_hold: Err("not in this test".into()),
            access_enforced_inlined: Err("not in this test".into()),
            build_expiry: Err("not in this test".into()),
            element_ids: Err("not in this test".into()),
            element_rules: Err("not in this test".into()),
            add_fonts: Err("not in this test".into()),
            name_font: Err("not in this test".into()),
            window_refresh: Err("not in this test".into()),
            panel_height: Err("not in this test".into()),
            layout_bounds: Err("not in this test".into()),
            read_from_primary: Err("not in this test".into()),
            middle_press: Err("not in this test".into()),
            text_area: Err("not in this test".into()),
            bundled_icons: Err("not in this test".into()),
            emoji_art: Err("not in this test".into()),
            table: vec![("element_div".to_owned(), Ok(0x5000))],
            layouts: {
                let mut layouts = phoecord_sigs::table::Layouts::missed("not in this test");
                layouts.switch_row = Ok(phoecord_sigs::table::SwitchRow {
                    len: 0x60,
                    labelled: 0x40,
                    on_change: 0x50,
                });
                layouts.settings_page_byte = Ok(0x18);
                layouts
            },
        }
    }

    #[test]
    fn names_map_to_targets_and_misses_stay_misses() {
        let s = Structural {
            targets: targets(0x1000),
        };
        assert_eq!(s.rva(crate::found::RUST_ALLOC), Some(Ok(0x1000)));
        assert_eq!(s.rva(crate::found::RUST_DEALLOC), Some(Ok(0x2000)));
        assert!(matches!(s.rva(crate::found::FRAME_SCHEDULE), Some(Err(_))));
        assert!(matches!(s.rva(crate::found::APP_NOTIFY), Some(Err(_))));
        assert_eq!(s.rva("message_menu_push"), None);
        assert_eq!(s.rva("http_send"), None);
    }

    #[test]
    fn the_cache_trusts_only_the_same_build_and_locator_code() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("PhoeCord").join("locators.json");
        let mut ran = 0;
        let (t, hit) = cached_or(Some(&path), "0.1.0.2498+ab", || {
            ran += 1;
            Some(targets(0x1000))
        })
        .unwrap();
        assert!(!hit && t == targets(0x1000));
        let (t, hit) = cached_or(Some(&path), "0.1.0.2498+ab", || {
            ran += 1;
            Some(targets(0x2000))
        })
        .unwrap();
        assert!(hit && t == targets(0x1000), "second run reads the cache");
        assert_eq!(ran, 1);
        // Another locator source: the entry is not trusted.
        let cache = Cache::load(&path);
        assert!(cache.get("0.1.0.2498+ab", "other").is_none());
        assert!(cache.get("0.1.0.2208+cd", phoecord_sigs::SOURCE).is_none());
        // A broken file is an empty cache, and is replaced.
        std::fs::write(&path, b"{not json").unwrap();
        let (_, hit) = cached_or(Some(&path), "0.1.0.2498+ab", || Some(targets(0x3000))).unwrap();
        assert!(!hit);
    }

    /// What 1.5.10 finds must outlive a save by 1.5.11, whatever shape it has.
    #[test]
    fn an_entry_of_an_unknown_shape_survives_a_save_beside_a_readable_one() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("locators.json");
        let mut c = Cache::default();
        c.put("2.0.1+aa", phoecord_sigs::SOURCE, targets(0x1000));
        let mut file = serde_json::to_value(&c).unwrap();
        // One without anything this release knows, one with targets it cannot read, and a readable
        // one of another release with a field this one does not know.
        let mut newer = file["entries"][0].clone();
        newer["phoecord"] = "99.0.0".into();
        newer["more"] = serde_json::json!({ "n": [1, 2.5, null] });
        let foreign = [
            serde_json::json!({ "v": 9, "what": ["else", { "x": 1 }] }),
            serde_json::json!({ "build": "2.0.1+aa", "source": "s", "phoecord": "99.0.0", "targets": 7 }),
            newer,
        ];
        file["entries"]
            .as_array_mut()
            .unwrap()
            .extend(foreign.clone());
        std::fs::write(&path, serde_json::to_vec(&file).unwrap()).unwrap();
        let (t, hit) = cached_or(Some(&path), "2.0.1+aa", || panic!("cached")).unwrap();
        assert!(hit && t == targets(0x1000));
        let (_, hit) = cached_or(Some(&path), "2.0.2+bb", || Some(targets(0x2000))).unwrap();
        assert!(!hit);
        let saved = || -> Vec<serde_json::Value> {
            let text = std::fs::read(&path).unwrap();
            let file: serde_json::Value = serde_json::from_slice(&text).unwrap();
            file["entries"].as_array().unwrap().clone()
        };
        let now = saved();
        assert_eq!(now.len(), 5);
        assert_eq!(now[1..4], foreign, "as they were");
        let c = Cache::load(&path);
        for (build, alloc) in [("2.0.1+aa", 0x1000), ("2.0.2+bb", 0x2000)] {
            assert_eq!(c.get(build, phoecord_sigs::SOURCE), Some(&targets(alloc)));
        }
        // They count, and go when they are the oldest.
        for i in 0..KEEP - 3 {
            cached_or(Some(&path), &format!("3.{i}+cc"), || Some(targets(i))).unwrap();
        }
        let now = saved();
        assert_eq!(now.len(), KEEP);
        assert_eq!(now[0], foreign[1]);
    }

    /// An own entry this release cannot read is replaced, not kept beside the new one.
    #[test]
    fn a_broken_entry_of_this_release_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("locators.json");
        let broken = serde_json::json!({ "entries": [{
            "build": "2.0.1+aa", "source": phoecord_sigs::SOURCE, "phoecord": PHOECORD,
        }]});
        std::fs::write(&path, broken.to_string()).unwrap();
        cached_or(Some(&path), "2.0.1+aa", || Some(targets(0x1000))).unwrap();
        assert_eq!(Cache::load(&path).entries.len(), 1);
    }

    /// The loader inside Discord writes the file while another process still searches.
    #[test]
    fn what_another_process_saved_during_a_search_stays() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("locators.json");
        cached_or(Some(&path), "2.0.1+aa", || {
            let mut other = Cache::load(&path);
            other.put("2.0.2+bb", phoecord_sigs::SOURCE, targets(0x2000));
            other.save(&path).unwrap();
            Some(targets(0x1000))
        })
        .unwrap();
        let c = Cache::load(&path);
        for (build, alloc) in [("2.0.1+aa", 0x1000), ("2.0.2+bb", 0x2000)] {
            assert_eq!(c.get(build, phoecord_sigs::SOURCE), Some(&targets(alloc)));
        }
    }

    /// `DllMain` knows the version only: one cached build of it is used, two are not told apart.
    #[test]
    fn the_early_lookup_takes_the_one_build_of_a_version() {
        let mut c = Cache::default();
        c.put("0.1.0.2498+aa", "s", targets(0x1000));
        c.put("0.1.0.2208+bb", "s", targets(0x2000));
        c.put("0.1.0.2208+cc", "old", targets(0x3000));
        assert_eq!(c.get_by_version("0.1.0.2498", "s"), Some(&targets(0x1000)));
        assert_eq!(c.get_by_version("0.1.0.2208", "s"), Some(&targets(0x2000)));
        assert!(
            c.get_by_version("0.1.0.2208", "new").is_none(),
            "other locator code"
        );
        assert!(
            c.get_by_version("0.1.0.249", "s").is_none(),
            "a prefix is not a version"
        );
        c.put("0.1.0.2498+dd", "s", targets(0x4000));
        assert!(
            c.get_by_version("0.1.0.2498", "s").is_none(),
            "two hotfix builds"
        );
    }

    fn hashless(version: &str) -> crate::version::ClientVersion {
        crate::version::ClientVersion {
            file_version: Some(version.into()),
            text_hash: String::new(),
            text_rva: 0x1000,
            text_len: 0,
        }
    }

    /// `DllMain` on 0.1.0.2208 with the compiled-in table: its entries come from the table,
    /// cold cache or warm; on a build without a table only a cached result places anything.
    #[test]
    fn the_dllmain_hooks_find_their_entries_on_a_build_with_a_table() {
        use crate::signatures::{BUILTIN, SignatureSet};
        let set = SignatureSet::parse(BUILTIN).unwrap();
        let v = hashless("0.1.0.2208");
        let has =
            |sigs: &[crate::signatures::Signature], name: &str| sigs.iter().any(|s| s.name == name);
        let (sigs, structural) = early_tables(&set, &v, None, &no_probes).unwrap();
        assert!(structural.is_none());
        for name in [crate::found::ELEMENT_DIV, crate::found::SIDEBAR_LIST] {
            assert!(has(sigs, name), "{name}");
        }
        let mut warm = Cache::default();
        warm.put(
            "0.1.0.2208+0bf45c6e",
            phoecord_sigs::SOURCE,
            targets(0x1000),
        );
        // No fingerprint: early use is refused.
        let (_, structural) = early_tables(&set, &v, Some(&warm), &no_probes).unwrap();
        assert!(structural.is_none());
        let read = image(&[], u32::MAX);
        warm.put_with(
            "0.1.0.2208+0bf45c6e",
            phoecord_sigs::SOURCE,
            targets(0x1000),
            fingerprint(&targets(0x1000), &read),
        );
        let (sigs, structural) = early_tables(&set, &v, Some(&warm), &read).unwrap();
        assert!(structural.is_some());
        assert!(has(sigs, crate::found::ELEMENT_DIV) && sigs.len() > 20);
        // The table's own entries resolve whatever the structural result covers.
        let scan_names = sigs
            .iter()
            .filter(|s| s.name == crate::found::ELEMENT_DIV)
            .count();
        assert_eq!(scan_names, 1);
        // No table: only the cache places anything.
        let v = hashless("0.1.0.9999");
        assert!(early_tables(&set, &v, None, &no_probes).is_err());
        let mut warm = Cache::default();
        warm.put_with(
            "0.1.0.9999+150b5198",
            phoecord_sigs::SOURCE,
            targets(0x1000),
            fingerprint(&targets(0x1000), &read),
        );
        let (sigs, structural) = early_tables(&set, &v, Some(&warm), &read).unwrap();
        assert!(sigs.is_empty() && structural.is_some());
        // 0.1.0.2498 has a table, cold cache or warm.
        let v = hashless("0.1.0.2498");
        let (sigs, structural) = early_tables(&set, &v, None, &no_probes).unwrap();
        assert!(structural.is_none() && has(sigs, crate::found::ELEMENT_DIV));
    }

    /// With structural targets on, every entry of a full table is still asked of the table: a
    /// name they cover and find comes from them, every other name resolves (or misses) by its
    /// signature exactly as without them; none is reported missing from the table.
    #[test]
    fn a_full_table_with_structural_targets_keeps_every_entry() {
        use crate::found::{LocatorError, Scan};
        use crate::signatures::{BUILTIN, SignatureSet};
        let set = SignatureSet::parse(BUILTIN).unwrap();
        let (_, sigs) = set.select(&hashless("0.1.0.2208")).unwrap();
        let s = Structural {
            targets: targets(0x1000),
        };
        // Code covering every structural result of `targets` (up to `element_div` at
        // 0x5000), so each is checked against the image and taken.
        let checked = crate::found::test_image(0x6000);
        let scan = |structural| Scan {
            sigs,
            text: &[0xCC; 64],
            text_rva: 0x1000,
            image_len: 0x2000_0000,
            structural,
            build: "0.1.0.2208",
            image: Some(&checked),
            base: 0,
        };
        let (with, without) = (scan(Some(&s)), scan(None));
        for sig in sigs {
            let name: &'static str = Box::leak(sig.name.clone().into_boxed_str());
            let (a, b) = (with.rva_of(name), without.rva_of(name));
            match s.rva(name) {
                Some(Ok(rva)) => assert_eq!(a, Ok(rva), "{name}"),
                _ => assert_eq!(a, b, "{name}"),
            }
            assert!(!matches!(a, Err(LocatorError::Missing(_))), "{name}");
        }
    }

    #[test]
    fn the_cache_keeps_the_newest_builds() {
        let mut c = Cache::default();
        for i in 0..KEEP + 3 {
            c.put(&format!("b{i}"), "s", targets(i));
        }
        assert_eq!(c.entries.len(), KEEP);
        assert!(c.get("b0", "s").is_none());
        assert!(c.get(&format!("b{}", KEEP + 2), "s").is_some());
    }

    /// A cache file far past any real one's size is not read whole, and one naming far
    /// more entries than are ever kept is trimmed to the newest before use.
    #[test]
    fn an_oversized_cache_counts_as_empty_and_a_long_one_is_trimmed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("locators.json");
        std::fs::write(&path, vec![b' '; (MAX_BYTES + 1) as usize]).unwrap();
        assert!(Cache::load(&path).entries.is_empty());
        let many = serde_json::json!({
            "entries": (0..MAX_ENTRIES + 5).map(|i| serde_json::json!({ "n": i }))
                .collect::<Vec<_>>()
        });
        std::fs::write(&path, serde_json::to_vec(&many).unwrap()).unwrap();
        assert_eq!(Cache::load(&path).entries.len(), MAX_ENTRIES);
    }

    /// A fake image for the fingerprint: the bytes at `rva + PROBE_SKIP` are `rva`'s low byte,
    /// except at the RVAs in `changed`; nothing past `end`.
    fn image(changed: &'static [u32], end: u32) -> impl Fn(u32) -> Option<[u8; PROBE_LEN]> {
        move |rva| {
            (rva < end).then(|| {
                let fill = if changed.contains(&rva) {
                    0xcc
                } else {
                    rva as u8
                };
                [fill; PROBE_LEN]
            })
        }
    }

    fn with_theme(alloc: usize) -> Targets {
        let mut t = targets(alloc);
        t.access_gate = Ok(0x7000);
        t
    }

    /// #1160: the fingerprint keeps the code RVAs only.
    #[test]
    fn the_fingerprint_probes_code_only() {
        let t = with_theme(0x1000);
        assert_eq!(
            probe_rvas(&t),
            vec![0x1000, 0x2000, 0x3000, 0x4000, 0x5000, 0x7000]
        );
        let fp = fingerprint(&t, &image(&[], u32::MAX));
        assert_eq!(fp.len(), 6);
        assert_eq!(fp[0].rva, 0x1000);
        assert_eq!(fp[0].bytes, "00".repeat(PROBE_LEN));
        // An unreadable RVA is left out, not guessed.
        assert_eq!(fingerprint(&t, &image(&[], 0x5000)).len(), 4);
    }

    /// #1160: hit, miss (new build), stale (locator code, PhoeCord update, changed code).
    #[test]
    fn the_cache_lookup_says_hit_miss_or_stale() {
        let read = image(&[], u32::MAX);
        let mut c = Cache::default();
        assert_eq!(
            c.lookup("2.0.1+aa", "s", &read),
            Lookup::Miss("the cache is empty".into())
        );
        let t = with_theme(0x1000);
        c.put_with("2.0.1+aa", "s", t.clone(), fingerprint(&t, &read));
        assert_eq!(c.lookup("2.0.1+aa", "s", &read), Lookup::Hit(&t));
        // A Discord update: another `.text` hash, no entry.
        assert!(
            matches!(c.lookup("2.0.2+bb", "s", &read), Lookup::Miss(why) if why.contains("2.0.1+aa"))
        );
        // Other locator code.
        assert!(
            matches!(c.lookup("2.0.1+aa", "other", &read), Lookup::Stale(why) if why.contains("locator code"))
        );
        // A PhoeCord update.
        assert!(matches!(
            c.lookup_as("2.0.1+aa", "s", "99.0.0", &read),
            Lookup::Stale(why) if why.contains(PHOECORD) && why.contains("99.0.0")
        ));
        // The code under one cached RVA changed: stale, and so is an unreadable one.
        assert!(matches!(
            c.lookup("2.0.1+aa", "s", &image(&[0x7000], u32::MAX)),
            Lookup::Stale(why) if why.contains("0x7000")
        ));
        assert!(matches!(
            c.lookup("2.0.1+aa", "s", &image(&[], 0x5000)),
            Lookup::Stale(why) if why.contains("not readable")
        ));
        // A reader that reads nothing still checks every stored probe.
        assert!(matches!(
            c.lookup("2.0.1+aa", "s", &no_probes),
            Lookup::Stale(_)
        ));
        // The early lookup by version drops a stale entry too.
        assert_eq!(c.get_by_version_checked("2.0.1", "s", &read), Some(&t));
        assert_eq!(
            c.get_by_version_checked("2.0.1", "s", &image(&[0x1000], u32::MAX)),
            None
        );
    }

    /// An entry written before #1160 (no release, no fingerprint) is stale, and is replaced.
    #[test]
    fn an_entry_of_an_older_release_is_stale() {
        let t = with_theme(0x1000);
        let old = serde_json::json!({ "entries": [{
            "build": "2.0.1+aa",
            "source": phoecord_sigs::SOURCE,
            "targets": serde_json::to_value(&t).unwrap(),
        }]});
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("locators.json");
        std::fs::write(&path, serde_json::to_vec(&old).unwrap()).unwrap();
        let read = image(&[], u32::MAX);
        assert!(matches!(
            Cache::load(&path).lookup("2.0.1+aa", phoecord_sigs::SOURCE, &read),
            Lookup::Stale(why) if why.contains("older release")
        ));
        let mut ran = 0;
        let (_, source) = cached_checked(Some(&path), "2.0.1+aa", &read, || {
            ran += 1;
            Some(t.clone())
        })
        .unwrap();
        assert!(matches!(source, Source::Located { lookup } if lookup.starts_with("stale")));
        // Written again by this release with a fingerprint: the next start hits.
        let (_, source) = cached_checked(Some(&path), "2.0.1+aa", &read, || {
            ran += 1;
            None
        })
        .unwrap();
        assert_eq!(source, Source::Cached);
        assert_eq!(ran, 1);
        // Changed code at the next start: located again.
        let (_, source) =
            cached_checked(Some(&path), "2.0.1+aa", &image(&[0x7000], u32::MAX), || {
                ran += 1;
                Some(t.clone())
            })
            .unwrap();
        assert!(matches!(source, Source::Located { lookup } if lookup.contains("0x7000")));
        assert_eq!(ran, 2);
    }
}
