//! The look: one palette, one type scale, one spacing and radius scale. Nothing else in the crate
//! names a colour or a size directly.
//!
//! Radius rule: pills are fully round, controls (buttons, fields, switches) use [`R_CONTROL`],
//! tiles and rows [`R_TILE`], dialogs [`R_DIALOG`].

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, FontTweak, Stroke,
    Visuals,
};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// Garnet on near-black. Text colours keep at least 4.5:1 against [`BG`] and [`SURFACE`].
pub mod color {
    use super::Color32;

    /// Window background.
    pub const BG: Color32 = Color32::from_rgb(0x0E, 0x0A, 0x0B);
    /// The sidebar, a step darker than the window (drawn at [`SIDEBAR_ALPHA`] over the light).
    pub const SIDEBAR: Color32 = Color32::from_rgb(0x0A, 0x07, 0x08);
    /// Tiles, rows, fields.
    pub const SURFACE: Color32 = Color32::from_rgb(0x17, 0x10, 0x12);
    /// Secondary buttons, the selected tab, hovered rows.
    pub const RAISED: Color32 = Color32::from_rgb(0x21, 0x16, 0x1A);
    pub const RAISED_HOVER: Color32 = Color32::from_rgb(0x2B, 0x1D, 0x21);
    /// Hairlines between areas and around tiles.
    pub const LINE: Color32 = Color32::from_rgb(0x2F, 0x20, 0x24);
    /// Outlines that must read as an edge (selected tab, focused field).
    pub const LINE_STRONG: Color32 = Color32::from_rgb(0x4A, 0x2B, 0x31);

    pub const TEXT: Color32 = Color32::from_rgb(0xF6, 0xED, 0xEE);
    /// Secondary text (6.9:1 on BG).
    pub const MUTED: Color32 = Color32::from_rgb(0xA8, 0x94, 0x9A);
    /// Disabled text only.
    pub const FAINT: Color32 = Color32::from_rgb(0x91, 0x7C, 0x82);

    /// The one accent: primary buttons. White text on it is 7.6:1.
    pub const ACCENT: Color32 = Color32::from_rgb(0xA3, 0x18, 0x2F);
    pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0xB9, 0x1F, 0x39);
    pub const ACCENT_PRESS: Color32 = Color32::from_rgb(0x8C, 0x13, 0x27);
    /// The accent's light tone: selection, focus rings, the tab indicator, progress.
    pub const ROSE: Color32 = Color32::from_rgb(0xF0, 0x6A, 0x7C);
    /// Background of a selected tile.
    pub const SELECTED: Color32 = Color32::from_rgb(0x1E, 0x12, 0x16);

    /// States. Used only for state, never for decoration.
    pub const OK: Color32 = Color32::from_rgb(0x7F, 0xD9, 0xAE);
    pub const OK_BG: Color32 = Color32::from_rgb(0x15, 0x24, 0x1E);
    pub const WARN: Color32 = Color32::from_rgb(0xE9, 0xBC, 0x6A);
    pub const WARN_BG: Color32 = Color32::from_rgb(0x2A, 0x20, 0x12);
    pub const DANGER: Color32 = Color32::from_rgb(0xFF, 0x8A, 0x94);
    pub const DANGER_BG: Color32 = Color32::from_rgb(0x2E, 0x12, 0x16);
    pub const NEUTRAL_BG: Color32 = Color32::from_rgb(0x22, 0x1A, 0x1C);

    /// Dimmed backdrop behind a dialog (alpha applied when drawn).
    pub const SCRIM: Color32 = Color32::from_rgb(0x05, 0x03, 0x04);
}

// Spacing scale (points).
pub const S1: f32 = 4.0;
pub const S2: f32 = 8.0;
pub const S3: f32 = 12.0;
pub const S4: f32 = 16.0;
pub const S5: f32 = 24.0;
pub const S6: f32 = 32.0;
pub const S7: f32 = 48.0;

/// How much of the window's light shows through the sidebar.
pub const SIDEBAR_ALPHA: f32 = 0.86;

pub const R_CONTROL: u8 = 8;
pub const R_TILE: u8 = 12;
pub const R_DIALOG: u8 = 14;

pub fn radius(r: u8) -> CornerRadius {
    CornerRadius::same(r)
}

/// Widest the content column gets; the window can be wider.
pub const CONTENT_MAX: f32 = 880.0;
/// The sidebar with the tabs: full width, and the icon rail it folds into on narrow windows.
pub const SIDEBAR_W: f32 = 216.0;
pub const RAIL_W: f32 = 64.0;
/// Below this window width the sidebar is a rail.
pub const SIDEBAR_BREAK: f32 = 820.0;

/// Where the PhoeCord mark sits in the sidebar and on the onboarding's top bar, from the window's
/// top-left corner. The splash's mark lands exactly here.
/// The strip at the top of the window that the layout leaves free, px: on macOS the traffic
/// lights sit in it, over the window's own background (the title bar is not drawn).
pub const TOP_INSET: f32 = if cfg!(target_os = "macos") { 28.0 } else { 0.0 };

pub fn brand_rect(window: egui::Rect) -> egui::Rect {
    egui::Rect::from_min_size(window.min + egui::vec2(18.0, 20.0), egui::vec2(28.0, 28.0))
}

// Type scale.
pub const T_CAPTION: f32 = 12.5;
pub const T_BODY: f32 = 14.0;
pub const T_BUTTON_BIG: f32 = 15.0;
pub const T_TITLE: f32 = 17.0;
pub const T_H1: f32 = 28.0;

const MEDIUM: &str = "onest-medium";
const SEMIBOLD: &str = "onest-semibold";

pub fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(MEDIUM.into()))
}
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD.into()))
}
/// Phosphor icons live in the proportional family as a fallback font.
pub fn icon(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

/// A Japanese font of the operating system, if one is installed: Onest has no Japanese glyphs,
/// so without this the Japanese window would draw squares. `None` on a system with no usable
/// Japanese font; the window then shows English instead of Japanese (see `text::drawn`).
///
/// The font is only read when Japanese is actually wanted (the OS language is Japanese, or
/// Japanese was picked in the window): it is several megabytes, and most starts never draw a
/// Japanese glyph. A candidate is only used after it has been parsed the way egui parses it
/// (`ab_glyph`, the parser under egui's text) and shown to carry kana and kanji, so a broken or
/// substituted file is skipped for the next candidate instead of reaching egui, which panics on
/// a font it cannot parse.
struct SystemFont {
    bytes: Vec<u8>,
    /// The face inside a `.ttc` collection that carries Japanese (0 for a plain font file).
    index: u32,
}

static JAPANESE_FONT: OnceLock<Option<Arc<SystemFont>>> = OnceLock::new();
/// Japanese was picked in the window, so the font belongs in the font set even on a system
/// whose OS language is not Japanese.
static JAPANESE_WANTED: AtomicBool = AtomicBool::new(false);
static JAPANESE_INSTALLED: AtomicBool = AtomicBool::new(false);
/// The window's context, kept so picking Japanese after the start can still install the font
/// (`text::Tr::new` has no context of its own). Replaced by every [`apply`].
static CONTEXT: Mutex<Option<egui::Context>> = Mutex::new(None);

/// Whether a usable Japanese system font exists. The first call reads and parses the
/// candidates; later calls answer from the cache. Call it only when Japanese is wanted.
pub fn japanese_font_available() -> bool {
    japanese_font().is_some()
}

/// Whether Japanese glyphs can be drawn right now, without reading anything: the font is in
/// the window's font set, or it was already loaded for an earlier Japanese window. The
/// language list uses it to name Japanese in English until the font is there, instead of
/// drawing squares or reading the font just to label the list.
pub fn japanese_font_ready() -> bool {
    JAPANESE_INSTALLED.load(Ordering::Relaxed) || matches!(JAPANESE_FONT.get(), Some(Some(_)))
}

/// Japanese was picked: load the system font and put it in the window's font set, once.
/// Takes effect from the next frame; a no-op when there is no usable font (the window is
/// showing English then) or no window yet ([`apply`] picks the wish up when it runs).
pub fn ensure_japanese_font() {
    JAPANESE_WANTED.store(true, Ordering::Relaxed);
    if JAPANESE_INSTALLED.load(Ordering::Relaxed) || !japanese_font_available() {
        return;
    }
    let ctx = CONTEXT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    if let Some(ctx) = ctx
        && !JAPANESE_INSTALLED.swap(true, Ordering::Relaxed)
    {
        ctx.set_fonts(fonts(true));
        ctx.request_repaint();
    }
}

fn japanese_font() -> Option<Arc<SystemFont>> {
    JAPANESE_FONT
        .get_or_init(|| {
            japanese_font_candidates().iter().find_map(|path| {
                let bytes = read_font_candidate(path)?;
                let index = japanese_face_index(&bytes)?;
                Some(Arc::new(SystemFont { bytes, index }))
            })
        })
        .clone()
}

/// System Japanese fonts are megabytes; anything far outside that is not one, and reading it
/// whole would only waste memory.
const MIN_FONT_BYTES: u64 = 16 * 1024;
const MAX_FONT_BYTES: u64 = 64 * 1024 * 1024;

fn read_font_candidate(path: &Path) -> Option<Vec<u8>> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || !(MIN_FONT_BYTES..=MAX_FONT_BYTES).contains(&meta.len()) {
        return None;
    }
    // Read at most one byte past the cap: a file that grows between the
    // stat above and the read must not be read whole into memory first.
    use std::io::Read as _;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_FONT_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    let len = u64::try_from(bytes.len()).ok()?;
    (MIN_FONT_BYTES..=MAX_FONT_BYTES)
        .contains(&len)
        .then_some(bytes)
}

/// The index of the first face of `bytes` that egui can parse and that carries Japanese, or
/// `None` when no face does. A `.ttc` collection is searched face by face: its first face is
/// not the Japanese one in every collection.
fn japanese_face_index(bytes: &[u8]) -> Option<u32> {
    face_index_with(bytes, &['あ', 'ア', '日', '語'])
}

/// The index of the first face of `bytes` that egui can parse and that carries `glyphs`.
fn face_index_with(bytes: &[u8], glyphs: &[char]) -> Option<u32> {
    use ab_glyph::Font as _;

    // TrueType, TrueType collections and CFF OpenType: what egui's parser reads. Anything
    // else (a text file, a WOFF) is not a candidate, whatever its name says.
    let magic: [u8; 4] = bytes.get(..4)?.try_into().ok()?;
    if magic != [0, 1, 0, 0] && magic != *b"true" && magic != *b"ttcf" && magic != *b"OTTO" {
        return None;
    }
    (0..32).find(|&index| {
        let Ok(face) = ab_glyph::FontRef::try_from_slice_and_index(bytes, index) else {
            return false;
        };
        face.units_per_em().is_some_and(|upem| upem > 0.0)
            && glyphs.iter().all(|&c| face.glyph_id(c).0 != 0)
    })
}

#[cfg(target_os = "windows")]
fn japanese_font_candidates() -> Vec<PathBuf> {
    // Only an absolute path on a local drive is trusted from `WINDIR`: a relative value (or a
    // UNC one, which would read over the network) is environment pollution, not the Windows
    // folder, and the fixed default is safer than following it. The file itself is still
    // parsed and checked for Japanese glyphs before use, like every candidate.
    let windir = std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .filter(|path| trusted_windir(path))
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    ["YuGothM.ttc", "YuGothR.ttc", "meiryo.ttc", "msgothic.ttc"]
        .iter()
        .map(|name| windir.join("Fonts").join(name))
        .collect()
}

#[cfg(target_os = "windows")]
fn trusted_windir(path: &Path) -> bool {
    use std::path::{Component, Prefix};

    if !path.is_absolute() || path.components().any(|c| matches!(c, Component::ParentDir)) {
        return false;
    }
    match path.components().next() {
        Some(Component::Prefix(prefix)) => matches!(prefix.kind(), Prefix::Disk(_)),
        _ => false,
    }
}

#[cfg(target_os = "macos")]
fn japanese_font_candidates() -> Vec<PathBuf> {
    [
        "/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc",
        "/System/Library/Fonts/ヒラギノ角ゴシック W4.ttc",
        "/Library/Fonts/ヒラギノ角ゴシック W3.ttc",
    ]
    .iter()
    .map(PathBuf::from)
    .collect()
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn japanese_font_candidates() -> Vec<PathBuf> {
    // The usual homes of Noto Sans CJK / Noto Sans JP, IPA and IPAex Gothic, Takao Gothic and
    // VL Gothic on Debian and Ubuntu, Fedora, openSUSE and Arch. A path that is not there
    // costs one failed stat; the first file that parses as a Japanese font wins.
    [
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/truetype/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJKjp-Regular.otf",
        "/usr/share/fonts/truetype/noto/NotoSansCJKjp-Regular.otf",
        "/usr/share/fonts/opentype/noto/NotoSansJP-Regular.otf",
        "/usr/share/fonts/truetype/noto/NotoSansJP-Regular.otf",
        "/usr/share/fonts/opentype/ipaexfont-gothic/ipaexg.ttf",
        "/usr/share/fonts/truetype/ipaexfont-gothic/ipaexg.ttf",
        "/usr/share/fonts/opentype/ipafont-gothic/ipag.ttf",
        "/usr/share/fonts/truetype/fonts-japanese-gothic.ttf",
        "/usr/share/fonts/ipa-gothic/ipag.ttf",
        "/usr/share/fonts/TTF/ipag.ttf",
        "/usr/share/fonts/TTF/ipaexg.ttf",
        "/usr/share/fonts/truetype/takao-gothic/TakaoGothic.ttf",
        "/usr/share/fonts/truetype/takao-gothic/TakaoPGothic.ttf",
        "/usr/share/fonts/truetype/vlgothic/VL-Gothic-Regular.ttf",
        "/usr/share/fonts/truetype/vlgothic/VL-PGothic-Regular.ttf",
        "/usr/share/fonts/TTF/VL-Gothic-Regular.ttf",
        "/usr/share/fonts/TTF/VL-PGothic-Regular.ttf",
    ]
    .iter()
    .map(PathBuf::from)
    .collect()
}

/// SF Pro, when the system has it installed: Apple's font is not PhoeCord's to ship
/// (its licence does not allow bundling), so it is only ever read from the system's own
/// font folders, never carried in the binary. It has no Japanese glyphs, so Japanese
/// still falls back to the system's Japanese font behind it; without SF Pro the window
/// uses the bundled Fluxer Sans. Each weight is looked for on its own: a system with only the regular
/// face gets SF Pro for body text and Onest for the heavier weights.
struct SfPro {
    regular: Option<Arc<SystemFont>>,
    medium: Option<Arc<SystemFont>>,
    semibold: Option<Arc<SystemFont>>,
}

static SF_PRO: OnceLock<SfPro> = OnceLock::new();

fn sf_pro() -> &'static SfPro {
    SF_PRO.get_or_init(|| SfPro {
        regular: sf_pro_face(&[
            "SF-Pro-Regular.otf",
            "SFProDisplay-Regular.otf",
            "SFProText-Regular.otf",
            "SF-Pro-Display-Regular.otf",
            "SF-Pro-Text-Regular.otf",
            "SFPro-Regular.otf",
            "SF-Pro.otf",
            // macOS's own copy (a variable font; egui draws its default weight).
            "SFNS.ttf",
        ]),
        medium: sf_pro_face(&[
            "SF-Pro-Medium.otf",
            "SFProDisplay-Medium.otf",
            "SFProText-Medium.otf",
            "SF-Pro-Display-Medium.otf",
            "SF-Pro-Text-Medium.otf",
            "SFPro-Medium.otf",
        ]),
        semibold: sf_pro_face(&[
            "SF-Pro-Semibold.otf",
            "SF-Pro-SemiBold.otf",
            "SFProDisplay-Semibold.otf",
            "SFProDisplay-SemiBold.otf",
            "SFProText-Semibold.otf",
            "SFProText-SemiBold.otf",
            "SF-Pro-Display-Semibold.otf",
            "SF-Pro-Text-Semibold.otf",
            "SFPro-Semibold.otf",
        ]),
    })
}

fn sf_pro_face(names: &[&str]) -> Option<Arc<SystemFont>> {
    sf_pro_candidates(&sf_pro_font_dirs(), names)
        .iter()
        .find_map(|path| {
            let bytes = read_font_candidate(path)?;
            let index = face_index_with(&bytes, &['A', 'a', '0'])?;
            Some(Arc::new(SystemFont { bytes, index }))
        })
}

fn sf_pro_candidates(dirs: &[PathBuf], names: &[&str]) -> Vec<PathBuf> {
    dirs.iter()
        .flat_map(|dir| names.iter().map(|name| dir.join(name)))
        .collect()
}

#[cfg(target_os = "windows")]
fn sf_pro_font_dirs() -> Vec<PathBuf> {
    let windir = std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .filter(|path| trusted_windir(path))
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let mut dirs = vec![windir.join("Fonts")];
    // Fonts installed for this user only.
    if let Some(local) = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|path| trusted_windir(path))
    {
        dirs.push(local.join(r"Microsoft\Windows\Fonts"));
    }
    dirs
}

#[cfg(target_os = "macos")]
fn sf_pro_font_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![
        PathBuf::from("/Library/Fonts"),
        PathBuf::from("/System/Library/Fonts"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        dirs.push(PathBuf::from(home).join("Library/Fonts"));
    }
    dirs
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn sf_pro_font_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![
        PathBuf::from("/usr/share/fonts/opentype"),
        PathBuf::from("/usr/share/fonts/truetype"),
        PathBuf::from("/usr/share/fonts"),
        PathBuf::from("/usr/local/share/fonts"),
    ];
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        dirs.push(home.join(".local/share/fonts"));
        dirs.push(home.join(".fonts"));
    }
    dirs
}

/// Onest (Latin and Cyrillic, SIL OFL 1.1, `LICENSES/OFL-onest.txt`) in three weights, with the
/// Phosphor icon font as a fallback for icon glyphs, the system's Japanese font for Japanese
/// glyphs when `include_japanese` (and one is usable) and egui's own fonts for anything else.
/// The window's font, as picked in Settings (`font` in `config.toml`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FontChoice {
    /// SF Pro when the system has it, else the bundled Fluxer Sans.
    Auto,
    /// SF Pro from the system's font folders; Fluxer Sans where there is none.
    SfPro,
    /// The bundled Fluxer Sans (IBM Plex Sans renamed, SIL OFL 1.1).
    FluxerSans,
    /// The bundled Onest.
    Onest,
}

impl FontChoice {
    pub fn from_config(value: Option<&str>) -> FontChoice {
        match value {
            Some("sf-pro") => FontChoice::SfPro,
            Some("fluxer-sans") => FontChoice::FluxerSans,
            Some("onest") => FontChoice::Onest,
            _ => FontChoice::Auto,
        }
    }

    /// The `config.toml` value; `None` for automatic (nothing stored).
    pub fn config_value(self) -> Option<&'static str> {
        match self {
            FontChoice::Auto => None,
            FontChoice::SfPro => Some("sf-pro"),
            FontChoice::FluxerSans => Some("fluxer-sans"),
            FontChoice::Onest => Some("onest"),
        }
    }
}

static FONT_CHOICE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub fn font_choice() -> FontChoice {
    match FONT_CHOICE.load(Ordering::Relaxed) {
        1 => FontChoice::SfPro,
        2 => FontChoice::FluxerSans,
        3 => FontChoice::Onest,
        _ => FontChoice::Auto,
    }
}

/// Pick the window's font and redraw with it at once.
pub fn set_font_choice(ctx: &egui::Context, choice: FontChoice) {
    FONT_CHOICE.store(
        match choice {
            FontChoice::Auto => 0,
            FontChoice::SfPro => 1,
            FontChoice::FluxerSans => 2,
            FontChoice::Onest => 3,
        },
        Ordering::Relaxed,
    );
    ctx.set_fonts(fonts(JAPANESE_INSTALLED.load(Ordering::Relaxed)));
    ctx.request_repaint();
}

/// A face's ascent and row height (ascent - descent + line gap), in ems.
fn vertical_metrics(bytes: &[u8], index: u32) -> Option<(f32, f32)> {
    use ab_glyph::Font as _;
    let face = ab_glyph::FontRef::try_from_slice_and_index(bytes, index).ok()?;
    let upem = face.units_per_em()?;
    if upem <= 0.0 {
        return None;
    }
    let ascent = face.ascent_unscaled() / upem;
    let height =
        (face.ascent_unscaled() - face.descent_unscaled() + face.line_gap_unscaled()) / upem;
    Some((ascent, height))
}

/// How far (in ems, down positive) the Japanese fallback must move so its baseline
/// lands on the primary face's: egui places a fallback glyph at
/// `ascent + (primary_height - fallback_height) / 2`, the primary's own glyphs at
/// its ascent, so the difference is the shift. Clamped: a face with wild metrics
/// gets a nudge, not a shove.
fn baseline_shift(primary: (f32, f32), japanese: (f32, f32)) -> f32 {
    (primary.0 - japanese.0 + 0.5 * (japanese.1 - primary.1)).clamp(-0.25, 0.25)
}

pub(crate) fn fonts(include_japanese: bool) -> FontDefinitions {
    let mut f = FontDefinitions::default();
    let add = |f: &mut FontDefinitions, name: &str, bytes: &'static [u8]| {
        f.font_data
            .insert(name.into(), Arc::new(FontData::from_static(bytes)));
    };
    add(
        &mut f,
        "onest-regular",
        include_bytes!("../assets/fonts/Onest-Regular.ttf"),
    );
    add(
        &mut f,
        MEDIUM,
        include_bytes!("../assets/fonts/Onest-Medium.ttf"),
    );
    add(
        &mut f,
        SEMIBOLD,
        include_bytes!("../assets/fonts/Onest-SemiBold.ttf"),
    );
    // Fluxer Sans (IBM Plex Sans renamed by the Fluxer project, SIL OFL 1.1,
    // `LICENSES/OFL-fluxer-sans.txt`): bundled, unlike SF Pro. No Japanese glyphs
    // (that is Fluxer Sans JP, a different family), so Japanese falls back below.
    add(
        &mut f,
        "fluxer-regular",
        include_bytes!("../assets/fonts/FluxerSans-Regular.ttf"),
    );
    add(
        &mut f,
        "fluxer-medium",
        include_bytes!("../assets/fonts/FluxerSans-Medium.ttf"),
    );
    add(
        &mut f,
        "fluxer-semibold",
        include_bytes!("../assets/fonts/FluxerSans-SemiBold.ttf"),
    );
    // SF Pro from the system's own folders when it is installed there (never shipped:
    // see `sf_pro`).
    let sf = sf_pro();
    for (name, face) in [
        ("sf-pro-regular", &sf.regular),
        ("sf-pro-medium", &sf.medium),
        ("sf-pro-semibold", &sf.semibold),
    ] {
        if let Some(face) = face {
            let mut data = FontData::from_owned(face.bytes.clone());
            data.index = face.index;
            f.font_data.insert(name.into(), Arc::new(data));
        }
    }
    egui_phosphor::add_to_fonts(&mut f, egui_phosphor::Variant::Regular);
    // The picked family first, the other bundled ones behind it, then the system's
    // Japanese font (neither SF Pro nor Fluxer Sans carries Japanese), then egui's own.
    let (regular, medium, semibold) = match font_choice() {
        FontChoice::Onest => ("onest-regular", MEDIUM, SEMIBOLD),
        FontChoice::FluxerSans => ("fluxer-regular", "fluxer-medium", "fluxer-semibold"),
        FontChoice::Auto | FontChoice::SfPro => (
            if sf.regular.is_some() {
                "sf-pro-regular"
            } else {
                "fluxer-regular"
            },
            if sf.medium.is_some() {
                "sf-pro-medium"
            } else {
                "fluxer-medium"
            },
            if sf.semibold.is_some() {
                "sf-pro-semibold"
            } else {
                "fluxer-semibold"
            },
        ),
    };
    // The chosen regular face's vertical metrics, for aligning the Japanese
    // fallback's baseline with it below.
    let primary_metrics = match regular {
        "sf-pro-regular" => sf
            .regular
            .as_ref()
            .and_then(|face| vertical_metrics(&face.bytes, face.index)),
        "fluxer-regular" => {
            vertical_metrics(include_bytes!("../assets/fonts/FluxerSans-Regular.ttf"), 0)
        }
        _ => vertical_metrics(include_bytes!("../assets/fonts/Onest-Regular.ttf"), 0),
    };
    let fallbacks: Vec<String> = f.families[&FontFamily::Proportional].clone();
    let mut prop: Vec<String> = Vec::new();
    let push = |prop: &mut Vec<String>, name: &str| {
        if !prop.iter().any(|n| n == name) {
            prop.push(name.to_string());
        }
    };
    push(&mut prop, regular);
    push(&mut prop, "fluxer-regular");
    push(&mut prop, "onest-regular");
    if sf.regular.is_some() {
        push(&mut prop, "sf-pro-regular");
    }
    if include_japanese && let Some(font) = japanese_font() {
        let mut data = FontData::from_owned(font.bytes.clone());
        data.index = font.index;
        // egui centres a fallback font's height in the row instead of aligning
        // baselines, so Latin words sat visibly lower than the Japanese around
        // them (more with Fluxer Sans / SF Pro, whose ascent is taller than
        // Yu Gothic's). Shift the Japanese face by the difference so both
        // scripts share one baseline, whichever pair is in use.
        if let (Some(primary), Some(japanese)) =
            (primary_metrics, vertical_metrics(&font.bytes, font.index))
        {
            data.tweak = FontTweak {
                y_offset_factor: baseline_shift(primary, japanese),
                ..FontTweak::default()
            };
        }
        f.font_data.insert("japanese-system".into(), Arc::new(data));
        push(&mut prop, "japanese-system");
    }
    for name in fallbacks {
        push(&mut prop, &name);
    }
    f.families.insert(FontFamily::Proportional, prop.clone());
    if prop.iter().any(|name| name == "japanese-system")
        && let Some(mono) = f.families.get_mut(&FontFamily::Monospace)
    {
        mono.push("japanese-system".to_string());
    }
    for (name, first, bundled) in [
        (MEDIUM, medium, "fluxer-medium"),
        (SEMIBOLD, semibold, "fluxer-semibold"),
    ] {
        let mut list: Vec<String> = Vec::new();
        push(&mut list, first);
        push(&mut list, bundled);
        push(&mut list, name);
        for rest in prop.iter().skip(1) {
            push(&mut list, rest);
        }
        f.families.insert(FontFamily::Name(name.into()), list);
    }
    f
}

/// egui's own widgets (text fields, scroll bars, tooltips) in the same palette.
pub fn apply(ctx: &egui::Context) {
    *CONTEXT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(ctx.clone());
    // The Japanese system font is read at the start only when Japanese is the OS language (or
    // was already picked in this process); picking it later installs it through
    // `ensure_japanese_font`. Other starts never touch the file.
    let japanese = (JAPANESE_WANTED.load(Ordering::Relaxed)
        || phoecord_i18n::detect_os_language().as_deref() == Some("ja"))
        && japanese_font_available();
    JAPANESE_INSTALLED.store(japanese, Ordering::Relaxed);
    ctx.set_fonts(fonts(japanese));
    let mut v = Visuals::dark();
    v.panel_fill = color::BG;
    v.window_fill = color::SURFACE;
    v.extreme_bg_color = color::SURFACE;
    v.faint_bg_color = color::RAISED;
    v.override_text_color = Some(color::TEXT);
    v.hyperlink_color = color::ROSE;
    v.selection.bg_fill = color::ACCENT;
    v.selection.stroke = stroke(1.0, color::TEXT);
    v.text_cursor.stroke = stroke(2.0, color::ROSE);
    v.window_stroke = stroke(1.0, color::LINE);
    v.window_corner_radius = radius(R_DIALOG);
    v.window_shadow = egui::epaint::Shadow::NONE;
    v.popup_shadow = egui::epaint::Shadow::NONE;
    let w = &mut v.widgets;
    for (state, fill, edge) in [
        (&mut w.noninteractive, color::SURFACE, color::LINE),
        (&mut w.inactive, color::SURFACE, color::LINE),
        (&mut w.hovered, color::RAISED, color::LINE_STRONG),
        (&mut w.active, color::RAISED_HOVER, color::ROSE),
        (&mut w.open, color::RAISED, color::LINE_STRONG),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = stroke(1.0, edge);
        state.corner_radius = radius(R_CONTROL);
        state.fg_stroke = stroke(1.0, color::TEXT);
    }
    // The window is dark on every system: without this a light Windows brings egui's own light
    // colours back for its lists and menus.
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(S2, S2);
        s.spacing.button_padding = egui::vec2(S4, S2);
        s.spacing.scroll.bar_width = 6.0;
        s.spacing.scroll.floating = true;
        s.interaction.selectable_labels = false;
        s.text_styles.insert(egui::TextStyle::Body, regular(T_BODY));
        s.text_styles
            .insert(egui::TextStyle::Button, medium(T_BODY));
        s.text_styles
            .insert(egui::TextStyle::Small, regular(T_CAPTION));
        s.text_styles
            .insert(egui::TextStyle::Heading, semibold(T_TITLE));
        // Our own widgets animate themselves; egui's are quick.
        s.animation_time = 0.12;
    });
}

/// The app icon (`assets/icon/icon.svg`, rendered to PNG), as window icon data.
pub fn icon_data() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon/icon-256.png"))
        .expect("the bundled icon is a valid PNG")
}

/// The PhoeCord mark (the app icon without its transparent margin), loaded once per window.
fn mark_texture(ctx: &egui::Context) -> egui::TextureHandle {
    let id = egui::Id::new("phoecord-mark");
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return t;
    }
    let icon = icon_data();
    let image = egui::ColorImage::from_rgba_unmultiplied(
        [icon.width as usize, icon.height as usize],
        &icon.rgba,
    );
    let t = ctx.load_texture("phoecord-mark", image, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}

/// The icon's artwork spans 448 of its 512 units; the rest is transparent margin.
const MARK_UV: egui::Rect = egui::Rect {
    min: egui::pos2(32.0 / 512.0, 32.0 / 512.0),
    max: egui::pos2(480.0 / 512.0, 480.0 / 512.0),
};

/// The PhoeCord mark filling `rect`.
pub fn paint_mark(painter: &egui::Painter, rect: egui::Rect) {
    paint_mark_tinted(painter, rect, Color32::WHITE);
}

/// [`paint_mark`] with a tint (its alpha fades it in).
pub fn paint_mark_tinted(painter: &egui::Painter, rect: egui::Rect, tint: Color32) {
    let t = mark_texture(painter.ctx());
    painter.image(t.id(), rect, MARK_UV, tint);
}

/// A stroke (egui's `Stroke::new` takes `impl Into<f32>`, which leaves float literals untyped).
pub fn stroke(width: f32, c: Color32) -> Stroke {
    Stroke::new(width, c)
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(
        l(a.r(), b.r()),
        l(a.g(), b.g()),
        l(a.b(), b.b()),
        l(a.a(), b.a()),
    )
}

/// `c` at `alpha` (0..1) of its opacity.
pub fn fade(c: Color32, alpha: f32) -> Color32 {
    c.gamma_multiply(alpha.clamp(0.0, 1.0))
}

/// WCAG contrast ratio between two colours (tests check the palette with it).
#[cfg(test)]
pub fn contrast(a: Color32, b: Color32) -> f32 {
    fn lum(c: Color32) -> f32 {
        let ch = |v: u8| {
            let s = v as f32 / 255.0;
            if s <= 0.03928 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * ch(c.r()) + 0.7152 * ch(c.g()) + 0.0722 * ch(c.b())
    }
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_colours_are_readable() {
        for bg in [color::BG, color::SURFACE, color::RAISED, color::SELECTED] {
            assert!(contrast(color::TEXT, bg) >= 7.0, "{bg:?}");
            assert!(contrast(color::MUTED, bg) >= 4.5, "{bg:?}");
            // FAINT carries placeholder text, not only disabled labels.
            assert!(contrast(color::FAINT, bg) >= 4.5, "{bg:?}");
            assert!(contrast(color::ROSE, bg) >= 4.5, "{bg:?}");
            assert!(contrast(color::DANGER, bg) >= 4.5, "{bg:?}");
        }
        assert!(contrast(Color32::WHITE, color::ACCENT) >= 4.5);
        assert!(contrast(Color32::WHITE, color::ACCENT_HOVER) >= 4.5);
        for (fg, bg) in [
            (color::OK, color::OK_BG),
            (color::WARN, color::WARN_BG),
            (color::DANGER, color::DANGER_BG),
            (color::MUTED, color::NEUTRAL_BG),
        ] {
            assert!(contrast(fg, bg) >= 4.5, "{fg:?} on {bg:?}");
        }
    }

    #[test]
    fn a_font_without_japanese_is_not_a_japanese_font() {
        // Onest parses fine but has no kana or kanji: a substituted candidate like it must be
        // skipped, not handed to egui as the Japanese font.
        let onest = include_bytes!("../assets/fonts/Onest-Regular.ttf");
        assert_eq!(japanese_face_index(onest), None);
    }

    #[test]
    fn japanese_baseline_aligns_with_the_latin_face() {
        // Fluxer Sans (ascent 1.025em, height 1.3em) with Yu Gothic (0.880em,
        // 1.102em): the Japanese face moves down so Latin stops sitting lower.
        let shift = baseline_shift((1.025, 1.3), (0.880, 1.102));
        assert!((shift - 0.046).abs() < 0.001, "{shift}");
        // Onest (0.97em, 1.275em) with Noto Sans CJK JP (1.16em, 1.448em): up.
        let shift = baseline_shift((0.97, 1.275), (1.16, 1.448));
        assert!((shift + 0.1035).abs() < 0.001, "{shift}");
        // Wild metrics are clamped.
        assert_eq!(baseline_shift((2.0, 2.0), (0.5, 1.0)), 0.25);
        // The bundled faces report the metrics the numbers above assume.
        let (ascent, height) =
            vertical_metrics(include_bytes!("../assets/fonts/FluxerSans-Regular.ttf"), 0).unwrap();
        assert!((ascent - 1.025).abs() < 0.001 && (height - 1.3).abs() < 0.001);
    }

    #[test]
    fn sf_pro_candidates_cover_every_font_folder() {
        let dirs = vec![PathBuf::from("/a"), PathBuf::from("/b")];
        let got = sf_pro_candidates(&dirs, &["SF-Pro-Regular.otf", "SFNS.ttf"]);
        assert_eq!(
            got,
            vec![
                PathBuf::from("/a/SF-Pro-Regular.otf"),
                PathBuf::from("/a/SFNS.ttf"),
                PathBuf::from("/b/SF-Pro-Regular.otf"),
                PathBuf::from("/b/SFNS.ttf"),
            ]
        );
        // The face check SF Pro candidates go through: Latin yes, Japanese no.
        let onest = include_bytes!("../assets/fonts/Onest-Regular.ttf");
        assert_eq!(face_index_with(onest, &['A', 'a', '0']), Some(0));
    }

    #[test]
    fn broken_candidates_are_rejected() {
        assert_eq!(japanese_face_index(b""), None);
        assert_eq!(japanese_face_index(b"not a font at all, just text"), None);
        // Right magic, nothing behind it.
        assert_eq!(japanese_face_index(&[0, 1, 0, 0]), None);
        assert_eq!(japanese_face_index(b"ttcf"), None);
        assert_eq!(japanese_face_index(b"OTTO"), None);
        // A real font cut short.
        let onest = include_bytes!("../assets/fonts/Onest-Regular.ttf");
        assert_eq!(japanese_face_index(&onest[..64]), None);
    }

    #[test]
    fn lerp_ends() {
        assert_eq!(lerp_color(color::BG, color::TEXT, 0.0), color::BG);
        assert_eq!(lerp_color(color::BG, color::TEXT, 1.0), color::TEXT);
    }
}
