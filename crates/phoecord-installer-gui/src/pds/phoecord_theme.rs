//! Saving the theme project as a PhoeCord theme (task 3.1.3): a `theme.toml` of Phoenix palette
//! tokens (2.3.1) next to the project's own CSS, so the same look applies to the native client
//! too, not only as exported CSS.
//!
//! Phoenix's palette is 749 named colours (`phoecord_loader::theme::tokens`), not a stylesheet,
//! so only PDSTheme's colours have anywhere to go: [`color_tokens`]
//! maps them onto the same tokens the Vencord importer (task 2.3.2,
//! `phoecord_loader::theme::import::MAP`) already uses for the same surfaces, so a theme saved
//! here and one imported from a Vencord CSS file land on the same Phoenix colours. Everything
//! else PDSTheme can do — fonts, radius, button/avatar/message shape, scrollbars, a gradient or
//! solid background, animation, custom CSS — has no Phoenix token at all; [`not_in_phoenix`]
//! reports which of those are in use, for the tab to show.
//!
//! The background picture is Phoenix's own `[background]` (task 3.1.4): [`baked_background`]
//! bakes the blur and brightness the editor applies as a CSS filter into the picture's own
//! pixels first, since Phoenix draws a `[background]` picture as it is and cannot blur
//! (`docs/phase-3/ai/ledger.md`'s 3.1.4 progress entry calls this out as 3.1.3's job). A solid
//! or gradient background has no picture to bake and does not reach Phoenix.
//!
//! An animated picture cannot be baked: the loader plays the file itself (Windows), so it is
//! copied as it is, without blur or brightness ([`moving`]).

use super::color::rgba;
use super::cssgen::{self, Shade};
use super::model::Settings;
use image::codecs::{gif::GifDecoder, png::PngDecoder, webp::WebPDecoder};
use image::{AnimationDecoder, Frames, ImageDecoder, ImageFormat, RgbaImage};
use phoecord_loader::theme::serve::{MAX_ANIMATION_PIXELS, MAX_PICTURE};
use phoecord_loader::theme::{Hsla, Picture, Theme, parse_color, tokens};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

/// PDSTheme colour → Phoenix palette token, read off the three surfaces PDSTheme shades in
/// [`cssgen::derive`] (so the saved colour carries the same opacity the live preview shows) and
/// the plain text and accent fields. PDSTheme has no separate link colour, so `accent` stands in
/// for `text-link` too, the same way its single accent already colours every interactive state
/// in the CSS export.
pub fn color_tokens(s: &Settings) -> Vec<(&'static str, String)> {
    let ui = cssgen::derive(s);
    let shaded = |shade: &Shade| rgba(&shade.hex, shade.alpha);
    let mut out = vec![
        ("background-base-low", shaded(&ui.chat)),
        ("background-base-lower", shaded(&ui.sidebar)),
        ("background-base-lowest", shaded(&ui.rail)),
        // Confirmed on Phoenix 2.0.101321 (macOS): the message composer at the bottom of the chat
        // is painted by this token, not by `chat-input-background`.
        ("chat-background-default", shaded(&ui.chat)),
        ("background-brand", s.accent.clone()),
        ("text-link", s.accent.clone()),
        ("text-default", s.text_color.clone()),
        ("text-muted", s.muted_color.clone()),
    ];
    fill(s, &ui, &mut out);
    out
}

/// The tokens [`color_tokens`] must not take from the stylesheet: `white` is also the picture of
/// a white logo, not only text, and the frame is the business of [`over_picture`]. The last two lie
/// between a profile's own (Nitro) colours and the text on it: Discord darkens or lightens the
/// profile with them, and the stylesheet's faint accent would leave it in its full bright colours.
const LEFT_OUT: &[&str] = &[
    "white",
    FRAME,
    "profile-gradient-overlay",
    "profile-gradient-section-box",
];

/// Adds every other token the editor has a colour for. Without them Phoenix keeps its own values
/// there, which are the light ones when Discord itself is light: a white activity card and dark
/// names on a dark theme. The exported stylesheet ([`cssgen::variables`]) names most
/// of them already; the few after it are Phoenix's alone.
fn fill(s: &Settings, ui: &cssgen::Derived, out: &mut Vec<(&'static str, String)>) {
    let vars = cssgen::variables(s, ui);
    let shaded = |shade: &Shade| rgba(&shade.hex, shade.alpha);
    let own = [
        ("channel-background-default", shaded(&ui.sidebar)),
        ("panel-bg", shaded(&ui.user_panel)),
        ("card-secondary-background-default", shaded(&ui.rail)),
        ("channel-text-area-placeholder", s.muted_color.clone()),
        ("input-icon-default", s.muted_color.clone()),
        ("icon-brand", s.accent.clone()),
    ];
    let named = vars.iter().filter_map(|(name, value)| {
        // One variable may stand for another: `--status-online: var(--online)`.
        let value = match value.strip_prefix("var(").and_then(|v| v.strip_suffix(')')) {
            Some(other) => &vars.iter().find(|(name, _)| *name == other)?.1,
            None => value,
        };
        let index = tokens::token_index(name.strip_prefix("--")?)?;
        // A palette slot is one colour: gradients have no place in it.
        parse_color(value).ok()?;
        Some((tokens::token_name(index)?, value.clone()))
    });
    for (token, value) in named.chain(own) {
        if !LEFT_OUT.contains(&token) && !out.iter().any(|(set, _)| *set == token) {
            out.push((token, value));
        }
    }
}

/// What Phoenix paints under all of its panels, opaque unless a theme says otherwise.
const FRAME: &str = "app-frame-background";

/// How many panels lie on one another over a `[background]` picture, one inside another: the
/// fewest there are (the same number as the loader's `backdrop::STACKED`).
const STACKED: f64 = 3.0;

/// The opacity of each panel when all of them together have `all`.
fn each(all: f64) -> f64 {
    1.0 - (1.0 - all.clamp(0.0, 1.0)).powf(1.0 / STACKED)
}

/// The reverse of [`each`].
fn together(each: f64) -> f64 {
    1.0 - (1.0 - each.clamp(0.0, 1.0)).powf(STACKED)
}

/// [`color_tokens`] for a theme with a picture. Phoenix draws the picture under its frame and its
/// panels, so the frame goes wholly, the panels no editor colour reaches get the one of the
/// surface they belong to, and the editor's opacity is shared out among the panels in a stack.
fn over_picture(s: &Settings) -> Vec<(&'static str, String)> {
    let ui = cssgen::derive(s);
    let surfaces = [
        (
            &ui.chat,
            &[
                "background-base-low",
                "chat-background",
                "chat-background-default",
                "home-background",
            ][..],
        ),
        (
            &ui.sidebar,
            &[
                "background-base-lower",
                "background-secondary-alt",
                "channel-background-default",
            ][..],
        ),
        (&ui.rail, &["background-base-lowest"][..]),
    ];
    let mut out = vec![(FRAME, "#00000000".to_owned())];
    for (shade, tokens) in surfaces {
        let value = rgba(&shade.hex, each(shade.alpha));
        out.extend(tokens.iter().map(|&token| (token, value.clone())));
    }
    for (token, value) in color_tokens(s) {
        if !out.iter().any(|(set, _)| *set == token) {
            out.push((token, value));
        }
    }
    out
}

/// `name` for a `theme.toml`, empty text falling back as [`Theme::from_toml`] would.
fn theme_name(s: &Settings) -> &str {
    let t = s.theme_name.trim();
    if t.is_empty() { "PhoeCord theme" } else { t }
}

/// A TOML string literal: PDSTheme's own project may hold quotes or backslashes in its text
/// fields (`model::Project::to_json` keeps them verbatim), so this escapes like
/// `phoecord_loader::theme::import::Imported::to_toml` does, not like `format!("{value:?}")`
/// (Rust's escapes are not TOML's).
fn toml_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The `theme.toml` text: `name`, `[colors]` ([`color_tokens`], or [`over_picture`]), and `[background]` when
/// `background` names a picture already saved next to where this file will live (relative
/// paths in `[background]` resolve against the theme file's own folder,
/// `phoecord_loader::theme::Background::from_table`).
pub fn to_toml(s: &Settings, background: Option<&str>) -> String {
    let mut out = format!("name = {}\n\n[colors]\n", toml_str(theme_name(s)));
    let colors = match background {
        Some(_) => over_picture(s),
        None => color_tokens(s),
    };
    for (token, value) in colors {
        out.push_str(&format!("{token} = {}\n", toml_str(&value)));
    }
    if let Some(image) = background {
        out.push_str("\n[background]\nimage = ");
        out.push_str(&toml_str(image));
        out.push('\n');
    }
    out
}

/// `#rrggbb` and the alpha (`0.0..=1.0`) of a Phoenix palette colour.
fn hex_alpha(c: Hsla) -> (String, f64) {
    let p = c.to_packed_rgba();
    let hex = format!(
        "#{:02x}{:02x}{:02x}",
        p >> 24 & 0xff,
        p >> 16 & 0xff,
        p >> 8 & 0xff
    );
    (hex, f64::from(p & 0xff) / 255.0)
}

/// The reverse of [`color_tokens`]: reads the eight main Phoenix tokens out of `theme` and puts
/// them into the editor's settings, so a PhoeCord theme (Midnight, a saved one) can be the start
/// of a project. Each editor field has one token it is read from (the first of the list that the
/// theme sets): the chat surface, sidebar and rail colours, the accent (`background-brand`, else
/// `text-link`), the text and muted text. The surface opacity comes from the chat surface's alpha.
/// A field whose tokens the theme leaves out keeps its value, and so does everything the
/// palette has no token for (fonts, shapes, the background and the rest). The theme's name
/// becomes the project's. Returns the editor's keys (`.pds.json` names) that were read.
pub fn from_theme(s: &mut Settings, theme: &Theme) -> Vec<&'static str> {
    let first = |tokens: &[&str]| -> Option<Hsla> {
        tokens.iter().find_map(|t| theme.colors.get(*t).copied())
    };
    let mut read = Vec::new();
    let put = |s: &mut Settings, read: &mut Vec<&'static str>, key: &'static str, hex: String| {
        if s.set(key, &serde_json::Value::String(hex)) {
            read.push(key);
        }
    };
    if let Some(c) = first(&["background-base-low", "chat-background-default"]) {
        let (hex, alpha) = hex_alpha(c);
        let stacked = theme.background.is_some() && first(&[FRAME]).is_some_and(|f| f.a == 0.0);
        let alpha = if stacked { together(alpha) } else { alpha };
        put(s, &mut read, "bgPrimary", hex);
        if s.set(
            "surfaceOpacity",
            &serde_json::json!((alpha * 100.0).round()),
        ) {
            read.push("surfaceOpacity");
        }
    }
    let plain = [
        ("bgSecondary", &["background-base-lower"][..]),
        ("bgTertiary", &["background-base-lowest"][..]),
        ("accent", &["background-brand", "text-link"][..]),
        ("textColor", &["text-default"][..]),
        ("mutedColor", &["text-muted"][..]),
    ];
    for (key, tokens) in plain {
        if let Some(c) = first(tokens) {
            put(s, &mut read, key, hex_alpha(c).0);
        }
    }
    let name = theme.name.trim();
    if !name.is_empty() {
        s.theme_name = name.to_string();
    }
    // An animated picture is the file itself, with nothing baked into it: saving again keeps it
    // moving. A still one may hold the blur already, so the editor's own picture stays.
    if let Some(Picture::File(file)) = theme.background.as_ref().and_then(|b| b.image.as_ref())
        && matches!(moving(file), Moving::Plays(_))
        && put_text(s, "bgImage", &file.to_string_lossy())
    {
        put_text(s, "bgType", "image");
        // The theme file named this picture, not the user picking it in the editor:
        // it is shown, but not embedded or copied onward until picked (see
        // `Settings::bg_image_chosen`).
        s.bg_image_chosen = false;
        read.extend(["bgImage", "bgType"]);
    }
    read
}

fn put_text(s: &mut Settings, key: &str, value: &str) -> bool {
    s.set(key, &serde_json::Value::from(value))
}

/// Fluent keys naming what PDSTheme can do that Phoenix's palette has no token for at all, for
/// the tab to list after a save (`docs/phase-3/ai/plan.md`'s 3.1.3: "values with no token listed
/// as not in Phoenix, shown in the tab"). The first four are always true: nothing in 2.3.1's
/// palette can set a font, a shape (radius, button, avatar or message style), a scrollbar style
/// or run an animation. The rest depend on the project: `customCss` only when it holds something,
/// and the background only when it is not a picture the user picked — a solid or gradient
/// background has no token, but a picked picture is Phoenix's own `[background]` (3.1.4) and
/// drops off the list, the way that task's ruling said it would once it landed. A picture an
/// opened project named is not copied into the theme (see `Settings::bg_image_chosen`), so it
/// stays on the list.
pub fn not_in_phoenix(s: &Settings) -> Vec<&'static str> {
    let mut keys = vec![
        "gui-theme-not-in-phoenix-font",
        "gui-theme-not-in-phoenix-shape",
        "gui-theme-not-in-phoenix-scrollbar",
        "gui-theme-not-in-phoenix-animation",
    ];
    if !s.custom_css.trim().is_empty() {
        keys.push("gui-theme-not-in-phoenix-custom-css");
    }
    if s.bg_type != "image" || s.bg_image.trim().is_empty() || !s.bg_image_chosen {
        keys.push("gui-theme-not-in-phoenix-background");
    }
    keys
}

/// Whether a picture file moves, told by its bytes and not by its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moving {
    /// One picture, or a file that does not read as an animation.
    No,
    /// A GIF, animated WebP or APNG the loader plays; the extension its copy takes.
    Plays(&'static str),
    /// An animation over the loader's limits ([`MAX_PICTURE`], [`MAX_ANIMATION_PIXELS`]).
    TooLarge,
}

/// Reads as far as the second frame of the file at `path`.
pub fn moving(path: &Path) -> Moving {
    animation(path).unwrap_or(Moving::No)
}

fn animation(path: &Path) -> Option<Moving> {
    let format = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .format()?;
    let bytes = std::fs::metadata(path).ok()?.len();
    let file = || File::open(path).ok().map(BufReader::new);
    let two = |frames: Frames| frames.take(2).filter(Result::is_ok).count() == 2;
    // The size is judged from the header, before any frame is decoded, and the
    // decoder itself is capped: a small file claiming enormous dimensions must
    // not be decoded whole just to learn whether it moves (the loader's own
    // reader, `backdrop::movie`, holds the same limits).
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_ANIMATION_PIXELS * 4 * 4);
    let over = |size: (u32, u32)| {
        bytes > MAX_PICTURE || u64::from(size.0) * u64::from(size.1) > MAX_ANIMATION_PIXELS
    };
    let (ext, moves) = match format {
        ImageFormat::Gif => {
            let mut d = match GifDecoder::new(file()?) {
                Ok(d) => d,
                Err(_) => {
                    // The decoder refuses a header with no frame behind it,
                    // but the logical screen size is still in the header
                    // itself (bytes 6..10): a file claiming enormous
                    // dimensions is judged too large from that alone,
                    // without decoding anything to find out.
                    use std::io::Read;
                    let mut header = [0u8; 10];
                    let claimed = File::open(path)
                        .ok()
                        .and_then(|mut f| f.read_exact(&mut header).ok())
                        .filter(|()| matches!(&header[..6], b"GIF87a" | b"GIF89a"))
                        .map(|()| {
                            (
                                u32::from(u16::from_le_bytes([header[6], header[7]])),
                                u32::from(u16::from_le_bytes([header[8], header[9]])),
                            )
                        });
                    return match claimed {
                        Some(size) if over(size) => Some(Moving::TooLarge),
                        _ => None,
                    };
                }
            };
            if over(d.dimensions()) {
                // A GIF says whether it moves only in its frames, and decoding
                // one to find out is what the size check is here to avoid.
                return Some(Moving::TooLarge);
            }
            d.set_limits(limits).ok()?;
            ("gif", two(d.into_frames()))
        }
        ImageFormat::WebP => {
            let mut d = WebPDecoder::new(file()?).ok()?;
            let size = d.dimensions();
            if !d.has_animation() {
                return Some(Moving::No);
            }
            if over(size) {
                return Some(Moving::TooLarge);
            }
            d.set_limits(limits).ok()?;
            ("webp", two(d.into_frames()))
        }
        ImageFormat::Png => {
            let d = PngDecoder::with_limits(file()?, limits).ok()?;
            let size = d.dimensions();
            if !d.is_apng().ok()? {
                return Some(Moving::No);
            }
            if over(size) {
                return Some(Moving::TooLarge);
            }
            // An APNG is a PNG to the client.
            ("png", two(d.apng().ok()?.into_frames()))
        }
        _ => return None,
    };
    Some(if moves {
        Moving::Plays(ext)
    } else {
        Moving::No
    })
}

/// The picture "Save to PhoeCord" puts next to the theme.
#[derive(Debug, PartialEq)]
pub enum Saved {
    /// [`baked_background`]'s pixels, written as a PNG.
    Still(RgbaImage),
    /// The chosen file as it is, so that it moves.
    Animated { ext: &'static str, bytes: Vec<u8> },
}

/// What to save of the project's background picture; `None` and `Some(Err(_))` as
/// [`baked_background`]. An animation over the loader's limits is baked too: its first frame.
/// A picture the user did not pick themselves is never copied into the theme: an opened
/// project can name any local file (see `Settings::bg_image_chosen`).
pub fn background_picture(s: &Settings) -> Option<Result<Saved, String>> {
    if s.bg_type != "image" || s.bg_image.trim().is_empty() || !s.bg_image_chosen {
        return None;
    }
    if let Moving::Plays(ext) = moving(Path::new(&s.bg_image)) {
        // Read now: the file may be one that saving takes away. `moving` already held it
        // to the loader's size limit; read no more than that either way.
        use std::io::Read;
        let mut bytes = Vec::new();
        let read =
            File::open(&s.bg_image).and_then(|f| f.take(MAX_PICTURE + 1).read_to_end(&mut bytes));
        return Some(match read {
            Ok(_) if bytes.len() as u64 <= MAX_PICTURE => Ok(Saved::Animated { ext, bytes }),
            _ => Err(s.bg_image.clone()),
        });
    }
    baked_background(s).map(|r| r.map(Saved::Still))
}

/// Takes away every picture saved for the theme `id` in `dir`.
pub fn remove_pictures(dir: &Path, id: &str) {
    for ext in ["png", "gif", "webp"] {
        let _ = std::fs::remove_file(dir.join(format!("{id}.bg.{ext}")));
    }
}

/// The project's background picture with its blur and brightness baked into its own pixels
/// ([`not_in_phoenix`]'s doc; 3.1.4's ledger entry on background blur). `None` when there is no
/// picture to bake (`bgType` is not `"image"`, the field is empty, or the user did not pick
/// the picture themselves); `Some(Err(_))` when the file cannot be read or decoded, the same
/// two faults the editor's own preview reports (`tabs/themes.rs`'s `PicFault`), carrying the
/// path so the caller can say which file failed.
pub fn baked_background(s: &Settings) -> Option<Result<RgbaImage, String>> {
    if s.bg_type != "image" || s.bg_image.trim().is_empty() || !s.bg_image_chosen {
        return None;
    }
    let decoded = image::ImageReader::open(&s.bg_image)
        .ok()
        .and_then(|r| r.with_guessed_format().ok())
        .and_then(|mut r| {
            let mut limits = image::Limits::default();
            limits.max_alloc = Some(256 * 1024 * 1024);
            r.limits(limits);
            r.decode().ok()
        });
    let Some(img) = decoded else {
        return Some(Err(s.bg_image.clone()));
    };
    // The live preview's own calibration (`tabs/themes.rs`'s `Pic::picture`): a CSS
    // `blur(Npx)` is about 0.6 N of the picture's own pixels when it is shown near its native
    // size, which a background drawn behind the whole window is.
    let sigma = s.image_blur as f32 * 0.6;
    let img = img.to_rgba8();
    let blurred = if sigma > 0.0 {
        image::imageops::fast_blur(&img, sigma)
    } else {
        img
    };
    Some(Ok(brightened(blurred, s.image_brightness)))
}

/// Writes the picture of the theme saved as `<id>.toml` in `dir` and that file again with the
/// picture's name in it. On a failure (a full disk) both are taken away, so no theme without its
/// picture is left behind and saving again gets the same name.
pub fn save_picture(dir: &Path, id: &str, s: &Settings, picture: &Saved) -> Result<(), String> {
    let ext = match picture {
        Saved::Still(_) => "png",
        Saved::Animated { ext, .. } => ext,
    };
    let name = format!("{id}.bg.{ext}");
    let (file, theme) = (dir.join(&name), dir.join(format!("{id}.toml")));
    // One of another kind may be left from a theme of this name.
    remove_pictures(dir, id);
    let saved = match picture {
        Saved::Still(img) => img.save(&file).map_err(|e| e.to_string()),
        Saved::Animated { bytes, .. } => std::fs::write(&file, bytes).map_err(|e| e.to_string()),
    }
    .and_then(|()| std::fs::write(&theme, to_toml(s, Some(&name))).map_err(|e| e.to_string()));
    if saved.is_err() {
        let _ = std::fs::remove_file(&file);
        let _ = std::fs::remove_file(&theme);
    }
    saved
}

/// `filter: brightness(pct%)` baked into the pixels: every colour channel scaled by
/// `pct / 100` and clamped, alpha untouched — the same CSS filter `cssgen::build_css` writes
/// in the exported CSS (`filter: blur(…) brightness(…)` on the wallpaper layer), applied here
/// to the pixels themselves since Phoenix's `[background]` cannot filter at render time.
fn brightened(mut img: RgbaImage, pct: i64) -> RgbaImage {
    let factor = pct as f32 / 100.0;
    for pixel in img.pixels_mut() {
        for channel in &mut pixel.0[..3] {
            *channel = (f32::from(*channel) * factor).round().clamp(0.0, 255.0) as u8;
        }
    }
    img
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mapped_token_is_a_real_phoenix_token() {
        let s = Settings::default();
        for (token, _) in color_tokens(&s) {
            assert!(tokens::token_index(token).is_some(), "{token}");
        }
    }

    #[test]
    fn the_toml_loads_back_as_a_theme_with_every_colour() {
        let s = Settings {
            theme_name: "Midnight\"Tide".into(),
            ..Settings::default()
        };
        let text = to_toml(&s, None);
        let (theme, problems) = Theme::from_toml(&text, "x").unwrap();
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(theme.name, "Midnight\"Tide");
        assert_eq!(theme.colors.len(), color_tokens(&s).len());
        assert!(theme.background.is_none());
    }

    /// What a user saw with Discord itself on light: a white activity card, dark names and icons.
    #[test]
    fn nothing_the_editor_has_a_colour_for_is_left_to_discord() {
        let s = Settings {
            bg_primary: "#141a30".into(),
            bg_secondary: "#10152a".into(),
            bg_tertiary: "#0c1022".into(),
            text_color: "#f0f1f2".into(),
            muted_color: "#8899aa".into(),
            ..Settings::default()
        };
        for picture in [None, Some("a.png")] {
            let (theme, problems) =
                Theme::from_toml_at(&to_toml(&s, picture), "x", Some(Path::new("/themes")))
                    .unwrap();
            assert!(problems.is_empty(), "{problems:?}");
            for token in [
                "text-strong",
                "text-subtle",
                "channels-default",
                "icon-default",
                "icon-strong",
                "interactive-text-default",
                "interactive-icon-default",
                "control-secondary-icon-default",
            ] {
                assert!(theme.colors[token].l > 0.5, "{token} is dark");
            }
            for token in [
                "card-background-default",
                "background-surface-high",
                "background-surface-highest",
                "bg-surface-raised",
                "modal-background",
                "panel-bg",
                "input-background-default",
            ] {
                assert!(theme.colors[token].l < 0.3, "{token} is light");
            }
            assert!(!theme.colors.contains_key("white"));
        }
    }

    /// A built-in theme opened with the pencil and saved as it is: a profile with colours of its own
    /// was drawn in full brightness, without Discord's dark layer over them.
    #[test]
    fn a_saved_copy_leaves_the_layer_over_profile_colours_to_discord() {
        let layer = |theme: &Theme| -> Vec<(String, Hsla)> {
            let mut set: Vec<_> = theme
                .colors
                .iter()
                .filter(|(token, _)| token.starts_with("profile-gradient-"))
                .map(|(token, colour)| (token.to_string(), *colour))
                .collect();
            set.sort_by(|a, b| a.0.cmp(&b.0));
            set
        };
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
        let mut seen = 0;
        for file in std::fs::read_dir(&dir).unwrap() {
            let path = file.unwrap().path();
            if path.extension().is_none_or(|e| e != "toml") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let (theme, _) = Theme::from_toml_at(&text, "x", Some(&dir)).unwrap();
            let mut s = Settings::default();
            from_theme(&mut s, &theme);
            for picture in [None, Some("a.png")] {
                let (copy, _) =
                    Theme::from_toml_at(&to_toml(&s, picture), "x", Some(&dir)).unwrap();
                assert_eq!(layer(&copy), layer(&theme), "{}", path.display());
            }
            seen += 1;
        }
        assert!(seen > 10, "{seen} built-in themes");
    }

    #[test]
    fn an_empty_name_falls_back_like_a_bare_theme_file() {
        let s = Settings {
            theme_name: "   ".into(),
            ..Settings::default()
        };
        let (theme, _) = Theme::from_toml(&to_toml(&s, None), "x").unwrap();
        assert_eq!(theme.name, "PhoeCord theme");
    }

    #[test]
    fn a_background_image_is_written_and_resolved_next_to_the_file() {
        let s = Settings::default();
        let text = to_toml(&s, Some("night-bg.png"));
        let (theme, problems) =
            Theme::from_toml_at(&text, "x", Some(std::path::Path::new("/themes"))).unwrap();
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(
            theme.background.unwrap().image,
            Some(phoecord_loader::theme::Picture::File(
                std::path::PathBuf::from("/themes/night-bg.png")
            ))
        );
    }

    /// The frame lies over the picture and is opaque by itself: left out, no picture ever shows.
    #[test]
    fn nothing_opaque_is_left_over_a_picture() {
        let s = Settings {
            surface_opacity: 72,
            ..Settings::default()
        };
        let (theme, problems) =
            Theme::from_toml_at(&to_toml(&s, Some("a.png")), "x", Some(Path::new("/themes")))
                .unwrap();
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(theme.colors[FRAME].a, 0.0);
        for token in [
            "background-base-low",
            "background-base-lower",
            "background-base-lowest",
            "background-secondary-alt",
            "channel-background-default",
            "chat-background",
            "chat-background-default",
            "home-background",
        ] {
            let alpha = f64::from(theme.colors[token].a);
            assert!(alpha > 0.0 && alpha < 0.8, "{token}: {alpha}");
        }
        // Three of them on one another are what the editor shows, and it reads that back.
        let chat = f64::from(theme.colors["chat-background"].a);
        assert!((together(chat) - 0.72).abs() < 0.01, "{chat}");
        let mut back = Settings::default();
        from_theme(&mut back, &theme);
        assert_eq!(back.surface_opacity, 72);
        assert_eq!(theme.colors.len(), over_picture(&s).len(), "no token twice");
    }

    #[test]
    fn not_in_phoenix_always_lists_what_has_no_token_and_adds_custom_css_and_background() {
        let mut s = Settings {
            bg_type: "solid".into(),
            ..Settings::default()
        };
        let base = not_in_phoenix(&s);
        assert!(base.contains(&"gui-theme-not-in-phoenix-font"));
        assert!(base.contains(&"gui-theme-not-in-phoenix-background"));
        assert!(!base.contains(&"gui-theme-not-in-phoenix-custom-css"));

        s.custom_css = "body { color: red; }".into();
        assert!(not_in_phoenix(&s).contains(&"gui-theme-not-in-phoenix-custom-css"));

        s.bg_type = "image".into();
        s.bg_image = "wall.png".into();
        // Named by an opened project, not picked: it is not copied, so it stays listed.
        assert!(not_in_phoenix(&s).contains(&"gui-theme-not-in-phoenix-background"));
        s.bg_image_chosen = true;
        assert!(!not_in_phoenix(&s).contains(&"gui-theme-not-in-phoenix-background"));
    }

    #[test]
    fn a_saved_theme_reads_back_into_the_same_colours() {
        let mut s = Settings {
            accent: "#12ab9f".into(),
            bg_primary: "#203040".into(),
            bg_secondary: "#102030".into(),
            bg_tertiary: "#050a10".into(),
            text_color: "#f0f1f2".into(),
            muted_color: "#8899aa".into(),
            surface_opacity: 72,
            theme_name: "Round trip".into(),
            ..Settings::default()
        };
        let (theme, _) = Theme::from_toml(&to_toml(&s, None), "x").unwrap();
        let mut back = Settings {
            font_family: "Keep Me".into(),
            ..Settings::default()
        };
        let read = from_theme(&mut back, &theme);
        assert_eq!(read.len(), 7);
        s.font_family = "Keep Me".into();
        assert_eq!(back.accent, s.accent);
        assert_eq!(back.bg_primary, s.bg_primary);
        assert_eq!(back.bg_secondary, s.bg_secondary);
        assert_eq!(back.bg_tertiary, s.bg_tertiary);
        assert_eq!(back.text_color, s.text_color);
        assert_eq!(back.muted_color, s.muted_color);
        assert_eq!(back.surface_opacity, 72);
        assert_eq!(back.theme_name, "Round trip");
        assert_eq!(back.font_family, "Keep Me", "no token: the field stays");
    }

    #[test]
    fn a_theme_missing_tokens_keeps_those_fields() {
        let (theme, _) = Theme::from_toml(
            "name = \"Tiny\"\n[colors]\nbackground-brand = \"#ff0000\"\n",
            "x",
        )
        .unwrap();
        let mut s = Settings::default();
        let before = s.clone();
        assert_eq!(from_theme(&mut s, &theme), vec!["accent"]);
        assert_eq!(s.accent, "#ff0000");
        assert_eq!(s.bg_primary, before.bg_primary);
        assert_eq!(s.surface_opacity, before.surface_opacity);
        assert_eq!(s.theme_name, "Tiny");
    }

    #[test]
    fn every_shipped_theme_opens_in_the_editor() {
        for (id, text) in phoecord_loader::ui::themes::SHIPPED {
            let (theme, _) = Theme::from_toml(text, id).unwrap();
            let mut s = Settings::default();
            let read = from_theme(&mut s, &theme);
            if *id == "default" {
                // Sets no colour: only the name comes over.
                assert!(read.is_empty());
                continue;
            }
            assert!(read.contains(&"accent"), "{id}");
            assert!(read.contains(&"bgPrimary"), "{id}");
        }
    }

    #[test]
    fn no_background_setting_bakes_nothing() {
        let mut s = Settings {
            bg_type: "gradient".into(),
            ..Settings::default()
        };
        assert!(baked_background(&s).is_none());
        s.bg_type = "image".into();
        s.bg_image = String::new();
        assert!(baked_background(&s).is_none());
        // A picture an opened project named is not baked or copied either.
        s.bg_image = "/does/not/exist.png".into();
        assert!(baked_background(&s).is_none());
        assert!(background_picture(&s).is_none());
    }

    #[test]
    fn a_missing_background_file_is_reported_with_its_path() {
        let s = Settings {
            bg_type: "image".into(),
            bg_image: "/does/not/exist.png".into(),
            bg_image_chosen: true,
            ..Settings::default()
        };
        assert_eq!(baked_background(&s), Some(Err(s.bg_image.clone())));
    }

    #[test]
    fn a_picture_that_cannot_be_saved_is_an_error_and_leaves_no_theme() {
        let dir = tempfile::tempdir().unwrap();
        let (s, img) = (Settings::default(), RgbaImage::new(1, 1));
        let theme = dir.path().join("mine.toml");
        std::fs::write(&theme, to_toml(&s, None)).unwrap();
        let img = Saved::Still(img);
        save_picture(dir.path(), "mine", &s, &img).unwrap();
        assert!(
            std::fs::read_to_string(&theme)
                .unwrap()
                .contains("mine.bg.png")
        );

        // A folder in the picture's place: it cannot be written.
        let theme = dir.path().join("other.toml");
        std::fs::write(&theme, to_toml(&s, None)).unwrap();
        std::fs::create_dir(dir.path().join("other.bg.png")).unwrap();
        assert!(save_picture(dir.path(), "other", &s, &img).is_err());
        assert!(!theme.exists());
    }

    fn gif(path: &Path, frames: u8) {
        let mut encoder = image::codecs::gif::GifEncoder::new(File::create(path).unwrap());
        for n in 0..frames {
            let picture = RgbaImage::from_pixel(4, 4, image::Rgba([n * 90, 0, 0, 255]));
            encoder.encode_frame(image::Frame::new(picture)).unwrap();
        }
    }

    fn picture_project(path: &Path) -> Settings {
        Settings {
            bg_type: "image".into(),
            bg_image: path.to_string_lossy().into_owned(),
            bg_image_chosen: true,
            ..Settings::default()
        }
    }

    #[test]
    fn a_picture_moves_by_its_bytes_and_within_the_limits() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("wall.jpg");
        gif(&path, 2);
        assert_eq!(moving(&path), Moving::Plays("gif"), "whatever its name");
        gif(&path, 1);
        assert_eq!(moving(&path), Moving::No);
        assert_eq!(moving(&dir.path().join("none.gif")), Moving::No);

        let testdata =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../phoecord-loader/src/backdrop/testdata");
        assert_eq!(moving(&testdata.join("two.png")), Moving::Plays("png"));
        assert_eq!(moving(&testdata.join("two.webp")), Moving::Plays("webp"));

        gif(&path, 2);
        let file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        file.set_len(MAX_PICTURE + 1).unwrap();
        assert_eq!(moving(&path), Moving::TooLarge);
    }

    #[test]
    fn a_picture_claiming_enormous_dimensions_is_not_decoded_to_judge_it() {
        // A header alone, claiming 10000x10000 with no frame behind it: judged
        // too large from the dimensions, without a decode that could allocate
        // for the claimed size (or fail for the missing frame and say `No`).
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("huge.gif");
        let mut bytes = b"GIF89a".to_vec();
        bytes.extend_from_slice(&10000u16.to_le_bytes());
        bytes.extend_from_slice(&10000u16.to_le_bytes());
        bytes.extend_from_slice(&[0, 0, 0, b';']);
        std::fs::write(&path, bytes).unwrap();
        assert_eq!(moving(&path), Moving::TooLarge);
    }

    #[test]
    fn an_animated_picture_is_copied_as_it_is_and_a_still_one_baked() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("wall.gif");
        gif(&source, 2);
        let s = picture_project(&source);
        let picture = background_picture(&s).unwrap().unwrap();
        std::fs::write(dir.path().join("mine.bg.png"), b"old").unwrap();
        save_picture(dir.path(), "mine", &s, &picture).unwrap();
        assert!(!dir.path().join("mine.bg.png").exists());
        assert_eq!(
            std::fs::read(dir.path().join("mine.bg.gif")).unwrap(),
            std::fs::read(&source).unwrap()
        );
        let (theme, _) = Theme::load(&dir.path().join("mine.toml")).unwrap();
        assert_eq!(
            theme.background.as_ref().unwrap().image,
            Some(Picture::File(dir.path().join("mine.bg.gif")))
        );

        // Opened in the editor again, it is still the moving file.
        let mut back = Settings::default();
        from_theme(&mut back, &theme);
        assert_eq!(back.bg_type, "image");
        assert_eq!(Path::new(&back.bg_image), dir.path().join("mine.bg.gif"));
        // But the theme named it, so saving again does not copy it onward unpicked.
        assert!(!back.bg_image_chosen);
        assert!(background_picture(&back).is_none());

        gif(&source, 1);
        assert!(matches!(background_picture(&s), Some(Ok(Saved::Still(_)))));
    }

    #[test]
    fn brightness_scales_channels_and_leaves_alpha() {
        let mut img = RgbaImage::new(1, 1);
        img.put_pixel(0, 0, image::Rgba([100, 200, 50, 128]));
        let out = brightened(img, 50);
        assert_eq!(out.get_pixel(0, 0).0, [50, 100, 25, 128]);
    }

    #[test]
    fn a_real_picture_is_decoded_blurred_and_brightened() {
        let dir =
            std::env::temp_dir().join(format!("phoecord-bake-{}-{}", std::process::id(), line!()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bg.png");
        let mut img = RgbaImage::new(4, 4);
        for p in img.pixels_mut() {
            *p = image::Rgba([200, 200, 200, 255]);
        }
        img.save(&path).unwrap();

        let s = Settings {
            bg_type: "image".into(),
            bg_image: path.to_string_lossy().into_owned(),
            bg_image_chosen: true,
            image_blur: 0,
            image_brightness: 50,
            ..Settings::default()
        };
        let baked = baked_background(&s).unwrap().unwrap();
        assert_eq!(baked.dimensions(), (4, 4));
        assert_eq!(baked.get_pixel(0, 0).0, [100, 100, 100, 255]);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
