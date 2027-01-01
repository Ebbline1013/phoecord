//! Themes from a link: reading what a link holds, saying what of it carries over, installing it
//! and, when the user asks, fetching it again.
//!
//! A link is `https` to a PhoeCord theme (`theme.toml`) or to a CSS theme of the web client, which
//! is converted as `phoecord theme import` converts one ([`super::import`]). A GitHub page of a
//! file is turned into the link of the file itself ([`normalize`]). The download is the caller's
//! ([`super::fetch::get`], or a test's closure), so all of this runs without a network.
//!
//! What a theme was installed from is kept in [`FILE`] in the themes folder: the link, what
//! PhoeCord wrote (so a theme the user edited is told from one that is as it came) and whether it
//! may update by itself, which is off until the user turns it on. What the user saw when they
//! installed it is kept too (the background picture's host, the local files left out): an
//! update by itself that would move the picture to another host, or name a local file it did
//! not name before, is held instead of applied and the reason kept there, for a manual update
//! to apply once the user has seen it.

use super::{MAX_THEME_BYTES, Picture, Theme, import, is_picture_link, read_capped};
use crate::ui::themes::{self, SHIPPED_FILES, ThemeError};
use phoecord_core::atomic;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The largest theme a link may hold, in bytes.
pub const MAX_BYTES: u64 = 2 * 1024 * 1024;
/// The longest link taken.
pub const MAX_LINK: usize = 2048;
/// Where the links are kept, in the themes folder. Not a `.toml`, so it is never listed.
pub const FILE: &str = ".links.json";
/// A theme that updates by itself is looked at this often.
pub const EVERY: u64 = 24 * 60 * 60;
/// The largest [`FILE`] read, in bytes.
const MAX_LINKS_BYTES: u64 = 4 * 1024 * 1024;
/// How many names a line about what is lost lists.
const NAMED: usize = 8;

/// The keys of every string this module says, so a test can check the languages have them.
pub const KEYS: &[&str] = &[
    "theme-link-err-link",
    "theme-link-err-size",
    "theme-link-err-text",
    "theme-link-err-page",
    "theme-link-err-theme",
    "theme-link-err-nothing",
    "theme-link-err-download",
    "theme-link-err-private",
    "theme-link-err-save",
    "theme-link-err-unknown",
    "theme-link-by",
    "theme-link-by-unknown",
    "theme-link-size",
    "theme-link-colours",
    "theme-link-rules",
    "theme-link-picture",
    "theme-link-lost-css",
    "theme-link-lost-imports",
    "theme-link-lost-vars",
    "theme-link-lost-files",
    "theme-link-lost-entries",
    "theme-link-same",
    "theme-link-held",
    "theme-link-updated",
    "theme-link-updated-copy",
];

/// A string of the interface by its key, with its arguments.
pub type Say<'a> = &'a dyn Fn(&str, &[(&str, &str)]) -> String;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkError {
    /// Not an `https` link PhoeCord takes.
    Link,
    /// More than this many bytes.
    TooBig(u64),
    /// Not text.
    NotText,
    /// A web page, not a file.
    WebPage,
    /// A `theme.toml` that does not read: why.
    Theme(String),
    /// CSS with no colour PhoeCord knows.
    Nothing,
    /// The download failed: why.
    Download(String),
    /// The link, or where it leads, is an address of the user's own network.
    Private,
    /// The themes folder: why.
    Save(String),
    /// The theme was not installed from a link.
    Unknown,
}

impl LinkError {
    pub fn text(&self, say: Say<'_>) -> String {
        match self {
            LinkError::Link => say("theme-link-err-link", &[]),
            LinkError::TooBig(most) => {
                let kb = (most / 1024).to_string();
                say("theme-link-err-size", &[("kb", &kb)])
            }
            LinkError::NotText => say("theme-link-err-text", &[]),
            LinkError::WebPage => say("theme-link-err-page", &[]),
            LinkError::Theme(why) => say("theme-link-err-theme", &[("why", why)]),
            LinkError::Nothing => say("theme-link-err-nothing", &[]),
            LinkError::Download(why) => say("theme-link-err-download", &[("why", why)]),
            LinkError::Private => say("theme-link-err-private", &[]),
            LinkError::Save(why) => say("theme-link-err-save", &[("why", why)]),
            LinkError::Unknown => say("theme-link-err-unknown", &[]),
        }
    }
}

impl From<ThemeError> for LinkError {
    fn from(e: ThemeError) -> LinkError {
        LinkError::Save(e.to_string())
    }
}

impl From<std::io::Error> for LinkError {
    fn from(e: std::io::Error) -> LinkError {
        LinkError::Save(e.to_string())
    }
}

/// `https://host/path?query` in its parts, without the fragment.
fn parts(url: &str) -> Option<(&str, &str)> {
    let rest = url.split('#').next()?;
    let rest = rest
        .get(..8)
        .filter(|s| s.eq_ignore_ascii_case("https://"))
        .and(rest.get(8..))?;
    let end = rest.find(['/', '?']).unwrap_or(rest.len());
    let (host, path) = rest.split_at(end);
    (!host.is_empty()).then_some((host, path))
}

/// The host a link names, without its port.
pub fn host(url: &str) -> Option<&str> {
    let (authority, _) = parts(url)?;
    if authority.starts_with('[') {
        return authority.split_inclusive(']').next();
    }
    authority.split(':').next()
}

/// The link of the file a user's link means: `https` only, no spaces, no name and password in it.
/// GitHub's page of a file (`/blob/`, `/raw/`) and of a gist become the file's own link.
pub fn normalize(link: &str) -> Result<String, LinkError> {
    let link = link.trim();
    if link.len() > MAX_LINK
        || link
            .bytes()
            .any(|b| b.is_ascii_whitespace() || b.is_ascii_control() || b"\"<>\\^`{|}".contains(&b))
    {
        return Err(LinkError::Link);
    }
    let (host, path) = parts(link).ok_or(LinkError::Link)?;
    if host.contains('@') {
        return Err(LinkError::Link);
    }
    let host = host.to_ascii_lowercase();
    // One spelling of a host: no trailing dot, no port that https already
    // means, so `github.com.:443` is the GitHub page it names.
    let host = host
        .strip_suffix(":443")
        .unwrap_or(&host)
        .trim_end_matches('.')
        .to_string();
    if host.is_empty() {
        return Err(LinkError::Link);
    }
    let bare = path.split('?').next().unwrap_or_default();
    let steps: Vec<&str> = bare.split('/').skip(1).collect();
    Ok(match (host.as_str(), steps.as_slice()) {
        ("github.com" | "www.github.com", [owner, repo, "blob" | "raw", rest @ ..])
            if rest.len() >= 2 =>
        {
            format!(
                "https://raw.githubusercontent.com/{owner}/{repo}/{}",
                rest.join("/")
            )
        }
        ("gist.github.com", [owner, id]) if !id.is_empty() => {
            format!("https://gist.githubusercontent.com/{owner}/{id}/raw")
        }
        _ => format!("https://{host}{path}"),
    })
}

/// The `@name` or another field of the header comment of a Vencord or BetterDiscord theme.
pub fn header(css: &str, field: &str) -> Option<String> {
    css.lines().take(40).find_map(|line| {
        let rest = line.trim_start().trim_start_matches(['*', '/', ' ']);
        let value = rest.strip_prefix('@')?.strip_prefix(field)?;
        let value = value.strip_prefix([' ', '\t'])?.trim();
        let value = value.trim_end_matches("*/");
        let value: String = value.chars().filter(|c| !c.is_control()).take(80).collect();
        let value = value.trim();
        (!value.is_empty()).then(|| value.to_string())
    })
}

/// What a link holds, read and not installed yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preview {
    /// The link it was fetched from ([`normalize`]d), which is kept.
    pub url: String,
    pub name: String,
    pub author: Option<String>,
    /// The size of what the link holds.
    pub bytes: usize,
    /// The `theme.toml` that would be saved.
    pub text: String,
    /// It was CSS for the web client.
    pub css: bool,
    pub colours: usize,
    /// Element rules.
    pub rules: usize,
    /// The host the background picture is loaded from.
    pub picture: Option<String>,
    /// CSS variables with no counterpart or no readable colour.
    pub lost_vars: Vec<String>,
    /// Stylesheets the CSS `@import`s.
    pub lost_imports: usize,
    /// Files the theme names that the link does not bring.
    pub lost_files: Vec<String>,
    /// Entries of the `theme.toml` that are skipped.
    pub lost_entries: Vec<String>,
}

fn listed(names: &[String]) -> String {
    let mut out = names
        .iter()
        .take(NAMED)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if names.len() > NAMED {
        out.push_str(", …");
    }
    out
}

impl Preview {
    /// What is said before it is installed: who made it, how big it is, what it holds and what
    /// does not carry over.
    pub fn lines(&self, say: Say<'_>) -> Vec<String> {
        let mut out = vec![match &self.author {
            Some(author) => say("theme-link-by", &[("author", author)]),
            None => say("theme-link-by-unknown", &[]),
        }];
        let kb = self.bytes.div_ceil(1024).to_string();
        let from = host(&self.url).unwrap_or_default();
        out.push(say("theme-link-size", &[("kb", &kb), ("host", from)]));
        let count = self.colours.to_string();
        out.push(say("theme-link-colours", &[("count", &count)]));
        if self.rules > 0 {
            let count = self.rules.to_string();
            out.push(say("theme-link-rules", &[("count", &count)]));
        }
        if let Some(host) = &self.picture {
            out.push(say("theme-link-picture", &[("host", host)]));
        }
        if self.css {
            out.push(say("theme-link-lost-css", &[]));
        }
        if self.lost_imports > 0 {
            let count = self.lost_imports.to_string();
            out.push(say("theme-link-lost-imports", &[("count", &count)]));
        }
        for (key, names) in [
            ("theme-link-lost-vars", &self.lost_vars),
            ("theme-link-lost-files", &self.lost_files),
            ("theme-link-lost-entries", &self.lost_entries),
        ] {
            if !names.is_empty() {
                let count = names.len().to_string();
                out.push(say(key, &[("count", &count), ("names", &listed(names))]));
            }
        }
        out
    }
}

/// The file name a link ends in, without `.theme.css`, `.css` or `.toml`.
fn stem(url: &str) -> String {
    let path = parts(url).map_or("", |(_, path)| path);
    let path = path.split('?').next().unwrap_or_default();
    let file = path.rsplit('/').next().unwrap_or_default();
    let file = file.trim_end_matches(".toml").trim_end_matches(".css");
    let file = file.trim_end_matches(".theme").replace("%20", " ");
    match file.trim() {
        "" => "theme".into(),
        file => file.chars().take(80).collect(),
    }
}

/// Whether `text` is a `theme.toml`: TOML with a table a theme has.
fn is_theme(text: &str) -> bool {
    text.parse::<toml::Table>().is_ok_and(|table| {
        ["colors", "elements", "background", "remap"]
            .iter()
            .any(|key| table.contains_key(*key))
    })
}

/// Reads what `url` (a [`normalize`]d link) holds.
pub fn read(url: &str, bytes: &[u8]) -> Result<Preview, LinkError> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err(LinkError::TooBig(MAX_BYTES));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| LinkError::NotText)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.contains('\0') {
        return Err(LinkError::NotText);
    }
    let start: String = text.trim_start().chars().take(15).collect();
    let start = start.to_ascii_lowercase();
    if start.starts_with("<!doctype") || start.starts_with("<html") {
        return Err(LinkError::WebPage);
    }
    let path = parts(url).map_or("", |(_, path)| path);
    let toml = path
        .split('?')
        .next()
        .unwrap_or_default()
        .ends_with(".toml");
    if toml || is_theme(text) {
        read_toml(url, text)
    } else {
        read_css(url, text)
    }
}

fn read_css(url: &str, css: &str) -> Result<Preview, LinkError> {
    let read = import::import(css);
    if read.is_empty() {
        return Err(LinkError::Nothing);
    }
    let name = header(css, "name").unwrap_or_else(|| stem(url));
    let author = header(css, "author");
    let text = read.theme_text(&name, author.as_deref());
    Ok(Preview {
        url: url.to_string(),
        name,
        author,
        bytes: css.len(),
        text,
        css: true,
        colours: read.colors.len(),
        rules: read.rules.count,
        picture: None,
        lost_entries: read
            .rules
            .not_applied
            .into_iter()
            .chain(read.rules.dropped)
            .collect(),
        lost_vars: read.unsupported.into_iter().chain(read.bad).collect(),
        lost_imports: css
            .lines()
            .filter(|line| {
                line.trim_start()
                    .get(..7)
                    .is_some_and(|word| word.eq_ignore_ascii_case("@import"))
            })
            .count(),
        lost_files: Vec::new(),
    })
}

fn read_toml(url: &str, text: &str) -> Result<Preview, LinkError> {
    let _: toml::Table = text
        .parse()
        .map_err(|e: toml::de::Error| LinkError::Theme(e.message().to_string()))?;
    if !is_theme(text) {
        return Err(LinkError::Theme("[colors]".into()));
    }
    // The files a theme names beside itself are not in the link, and the text that would
    // be saved does not name them either: a link theme must not point at files of this
    // computer (an `[elements]` file, a background picture, a font) once installed.
    let bytes = text.len();
    let (text, lost_files) = without_local_files(text);
    let (theme, problems) =
        Theme::from_toml(&text, &stem(url)).map_err(|e| LinkError::Theme(e.to_string()))?;
    let picture = match theme.background.as_ref().and_then(|b| b.image.as_ref()) {
        Some(Picture::Url(link)) => host(link).map(str::to_string),
        _ => None,
    };
    let clean = |s: &str| s.chars().filter(|c| !c.is_control()).take(80).collect();
    Ok(Preview {
        url: url.to_string(),
        name: clean(&theme.name),
        author: theme.author.as_deref().map(clean),
        bytes,
        text,
        css: false,
        colours: theme.colors.len(),
        rules: theme.elements.as_ref().map_or(0, |e| e.dark.rules.len()),
        picture,
        lost_vars: Vec::new(),
        lost_imports: 0,
        lost_files,
        lost_entries: problems.into_iter().map(|p| p.key).collect(),
    })
}

/// `text` (a `theme.toml`) with every reference to a file of this computer taken out, and
/// the files named, in the order they are met: `[elements]`' `file`, a `[background]`
/// picture that is not a public `https` link ([`is_picture_link`]), and each `@font-face`
/// whose `src` is a `url()`
/// other than one of the shipped fonts (those are in the themes folder already, and a
/// `local()` family names no file). Text with none of those is returned as it stands;
/// text with some is written back from its table, so its comments go with them.
fn without_local_files(text: &str) -> (String, Vec<String>) {
    let Ok(mut table) = text.parse::<toml::Table>() else {
        // Not a theme table at all: nothing of it is saved, rather than whatever local
        // references it names unchecked.
        return ("[colors]\n".to_string(), Vec::new());
    };
    let (mut file_lost, mut picture_lost, mut font_lost) = (Vec::new(), Vec::new(), Vec::new());
    let mut changed = false;
    if let Some(toml::Value::Table(elements)) = table.get_mut("elements") {
        if let Some(file) = elements.remove("file") {
            changed = true;
            if let Some(file) = file.as_str().map(str::trim).filter(|f| !f.is_empty()) {
                file_lost.push(file.to_string());
            }
        }
        for key in ["css", "server_row", "server_row_top", "server_row_bottom"] {
            if let Some(toml::Value::String(css)) = elements.get_mut(key) {
                let (clean, lost) = without_local_font_faces(css);
                if !lost.is_empty() {
                    changed = true;
                    *css = clean;
                    font_lost.extend(lost);
                }
            }
        }
    }
    if let Some(toml::Value::Table(background)) = table.get_mut("background")
        && let Some(image) = background.get("image").and_then(|v| v.as_str())
        && !image.trim().is_empty()
        && !is_picture_link(image.trim())
    {
        picture_lost.push(image.trim().to_string());
        background.remove("image");
        changed = true;
    }
    let mut lost = file_lost;
    lost.extend(picture_lost);
    for font in font_lost {
        if !lost.contains(&font) {
            lost.push(font);
        }
    }
    if !changed {
        return (text.to_string(), lost);
    }
    match toml::to_string(&table) {
        Ok(clean) => (clean, lost),
        // A table read from text writes back; if it somehow does not, nothing of the
        // original is saved rather than the references this took out.
        Err(_) => ("[colors]\n".to_string(), lost),
    }
}

/// `css` without the `@font-face` blocks whose `src` names a file that is not shipped,
/// and those files. A block in a comment or a string is not a face and stays.
fn without_local_font_faces(css: &str) -> (String, Vec<String>) {
    let bytes = css.as_bytes();
    let (mut out, mut lost) = (String::with_capacity(css.len()), Vec::new());
    let (mut kept, mut at) = (0, 0);
    while at < bytes.len() {
        if bytes[at..].starts_with(b"/*") {
            at = skip_comment(bytes, at);
            continue;
        }
        if matches!(bytes[at], b'"' | b'\'') {
            at = skip_string(bytes, at);
            continue;
        }
        if bytes[at] == b'@'
            && css[at..]
                .get(..10)
                .is_some_and(|word| word.eq_ignore_ascii_case("@font-face"))
            && !bytes
                .get(at + 10)
                .is_some_and(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            && let Some((open, close)) = block_span(bytes, at + 10)
        {
            let urls = font_face_urls(&css[open + 1..close]);
            let shipped = |url: &String| {
                let plain = url.trim_start_matches("./").replace('\\', "/");
                SHIPPED_FILES.iter().any(|(name, _)| *name == plain)
            };
            let local: Vec<&String> = urls.iter().filter(|url| !shipped(url)).collect();
            if !local.is_empty() {
                out.push_str(&css[kept..at]);
                lost.extend(local.into_iter().cloned());
                at = (close + 1).min(bytes.len());
                kept = at;
                continue;
            }
            at = (close + 1).min(bytes.len());
            continue;
        }
        at += 1;
    }
    out.push_str(&css[kept..]);
    (out, lost)
}

/// Past the comment starting at `at`, or the end of the text.
fn skip_comment(bytes: &[u8], at: usize) -> usize {
    let mut at = at + 2;
    while at + 1 < bytes.len() {
        if bytes[at..].starts_with(b"*/") {
            return at + 2;
        }
        at += 1;
    }
    bytes.len()
}

/// Past the string starting at `at`, or the end of its line.
fn skip_string(bytes: &[u8], at: usize) -> usize {
    let quote = bytes[at];
    let mut at = at + 1;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 2,
            b'\n' => return at,
            byte if byte == quote => return at + 1,
            _ => at += 1,
        }
    }
    at.min(bytes.len())
}

/// The `{` after `at` (only whitespace and comments between) and its matching `}`, as
/// byte offsets, or `None` when what follows is no block.
fn block_span(bytes: &[u8], mut at: usize) -> Option<(usize, usize)> {
    loop {
        match bytes.get(at) {
            Some(b) if b.is_ascii_whitespace() => at += 1,
            Some(_) if bytes[at..].starts_with(b"/*") => at = skip_comment(bytes, at),
            Some(b'{') => break,
            _ => return None,
        }
    }
    let open = at;
    let mut depth = 0usize;
    while at < bytes.len() {
        if bytes[at..].starts_with(b"/*") {
            at = skip_comment(bytes, at);
            continue;
        }
        match bytes[at] {
            b'"' | b'\'' => at = skip_string(bytes, at),
            b'{' => {
                depth += 1;
                at += 1;
            }
            b'}' => {
                depth -= 1;
                at += 1;
                if depth == 0 {
                    return Some((open, at - 1));
                }
            }
            _ => at += 1,
        }
    }
    // A block that is never closed runs to the end, as the rules reader reads it.
    Some((open, bytes.len()))
}

/// Every `url(…)` value in an `@font-face` body, quoted or bare.
fn font_face_urls(body: &str) -> Vec<String> {
    let bytes = body.as_bytes();
    let (mut urls, mut at) = (Vec::new(), 0);
    while at < bytes.len() {
        if bytes[at..].starts_with(b"/*") {
            at = skip_comment(bytes, at);
            continue;
        }
        if matches!(bytes[at], b'"' | b'\'') {
            at = skip_string(bytes, at);
            continue;
        }
        let named = body[at..]
            .get(..4)
            .is_some_and(|word| word.eq_ignore_ascii_case("url("))
            && !bytes[..at]
                .last()
                .is_some_and(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'));
        if !named {
            at += 1;
            continue;
        }
        at += 4;
        while bytes.get(at).is_some_and(|b| b.is_ascii_whitespace()) {
            at += 1;
        }
        let value = match bytes.get(at) {
            Some(&quote @ (b'"' | b'\'')) => {
                let start = at + 1;
                let end = skip_string(bytes, at);
                at = end;
                let inner = if end > start && bytes[end - 1] == quote {
                    end - 1
                } else {
                    end
                };
                body[start..inner].to_string()
            }
            _ => {
                let start = at;
                while at < bytes.len() && bytes[at] != b')' {
                    at += 1;
                }
                body[start..at].trim().to_string()
            }
        };
        if !value.is_empty() {
            urls.push(value);
        }
    }
    urls
}

/// How a link's bytes are got: [`super::fetch::get`], or a test's own.
pub type Get<'a> = &'a dyn Fn(&str, u64) -> Result<Vec<u8>, LinkError>;

/// Fetches and reads what the user's `link` holds; nothing is installed.
pub fn look(link: &str, get: Get<'_>) -> Result<Preview, LinkError> {
    let url = normalize(link)?;
    let bytes = get(&url, MAX_BYTES)?;
    read(&url, &bytes)
}

/// Where one theme came from.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Link {
    pub url: String,
    /// The hash of what PhoeCord wrote: a theme file with another one was edited.
    #[serde(default)]
    pub hash: String,
    /// It may update by itself.
    #[serde(default)]
    pub auto: bool,
    /// When it was last looked at, in seconds since 1970.
    #[serde(default)]
    pub checked: u64,
    /// The host the background picture was loaded from when the user installed (or last
    /// updated by hand) the theme; an update by itself to another host is held.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
    /// The local files the theme named then, which were left out of what was saved; an
    /// update by itself naming one more is held.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub local: Vec<String>,
    /// Why the last update by itself was held, when one was: the theme stayed as it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held: Option<String>,
}

/// The host of the background picture `text` names, when it names a link.
fn picture_host(text: &str) -> Option<String> {
    let (theme, _) = Theme::from_toml(text, "theme").ok()?;
    match theme.background.as_ref().and_then(|b| b.image.as_ref()) {
        Some(Picture::Url(link)) => host(link).map(str::to_string),
        _ => None,
    }
}

/// Why an update by itself is held: the picture moved to another host than `was`, or the
/// theme names a local file it did not name in `known`. `None` when neither.
fn held_reason(
    was: Option<&str>,
    known: &[String],
    picture: Option<&str>,
    lost: &[String],
) -> Option<String> {
    if picture != was {
        return Some(format!(
            "the background picture moved from {} to {}",
            was.unwrap_or("no picture"),
            picture.unwrap_or("no picture")
        ));
    }
    let added: Vec<&String> = lost.iter().filter(|file| !known.contains(file)).collect();
    (!added.is_empty()).then(|| {
        format!(
            "the theme now names local files: {}",
            added
                .iter()
                .map(|file| file.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )
    })
}

/// One change of [`FILE`] at a time in this process; [`FileLock`] is the same between
/// processes (the loader and the setup can both hold the themes folder).
static WRITING: Mutex<()> = Mutex::new(());

/// A lock file in the themes folder (not a `.toml`, so it is never listed), held while
/// one theme updates or [`FILE`] changes. It is made with `create_new`, so exactly one
/// holder has it; one left by a process that died is taken over once it is `stale` old,
/// and the token in it tells a holder its file is still its own before it removes it.
struct FileLock {
    path: PathBuf,
    token: String,
}

impl FileLock {
    fn acquire(path: PathBuf, wait: Duration, stale: Duration) -> std::io::Result<FileLock> {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let token = format!(
            "{}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos()),
            COUNT.fetch_add(1, Ordering::Relaxed)
        );
        let deadline = Instant::now() + wait;
        loop {
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(mut file) => {
                    if let Err(e) = file.write_all(token.as_bytes()) {
                        drop(file);
                        let _ = std::fs::remove_file(&path);
                        return Err(e);
                    }
                    return Ok(FileLock { path, token });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    let old = std::fs::metadata(&path)
                        .and_then(|meta| meta.modified())
                        .ok()
                        .and_then(|modified| modified.elapsed().ok())
                        .is_some_and(|age| age > stale);
                    if old {
                        let _ = std::fs::remove_file(&path);
                        continue;
                    }
                    if Instant::now() >= deadline {
                        return Err(std::io::Error::new(
                            std::io::ErrorKind::TimedOut,
                            "another update of this theme is running",
                        ));
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(e) => return Err(e),
            }
        }
    }
}

impl Drop for FileLock {
    fn drop(&mut self) {
        if read_capped(&self.path, 256).is_ok_and(|bytes| bytes == self.token.as_bytes()) {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

fn read_links(dir: &Path) -> BTreeMap<String, Link> {
    read_capped(&dir.join(FILE), MAX_LINKS_BYTES)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn change(dir: &Path, change: impl FnOnce(&mut BTreeMap<String, Link>)) -> std::io::Result<()> {
    let _one = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    // Between processes too, so an install in one and an update in the other cannot
    // each read [`FILE`], change their own entry, and write the other's away. A folder
    // that is not there yet has nothing to lock (and nothing to change).
    let _file = match FileLock::acquire(
        dir.join(".links.lock"),
        Duration::from_secs(10),
        Duration::from_secs(60),
    ) {
        Ok(lock) => Some(lock),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let before = read_links(dir);
    let mut links = before.clone();
    change(&mut links);
    if links == before {
        return Ok(());
    }
    let text = serde_json::to_vec_pretty(&links).map_err(std::io::Error::other)?;
    atomic::write(&dir.join(FILE), &text)
}

/// The themes of `dir` that came from a link, by id.
pub fn links(dir: &Path) -> BTreeMap<String, Link> {
    let mut links = read_links(dir);
    links.retain(|id, link| {
        themes::is_bare_id(id)
            && normalize(&link.url).is_ok()
            && dir.join(format!("{id}.toml")).is_file()
    });
    links
}

/// The theme `id` is not the link's any more: it was deleted, or its name is another theme's now.
pub fn forget(dir: &Path, id: &str) {
    if dir.join(FILE).is_file() {
        let _ = change(dir, |links| {
            links.remove(id);
        });
    }
}

/// Whether the theme `id` may update by itself.
pub fn set_auto(dir: &Path, id: &str, on: bool) -> Result<(), LinkError> {
    Ok(change(dir, |links| {
        if let Some(link) = links.get_mut(id) {
            link.auto = on;
        }
    })?)
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The text of `preview` as it would be saved, and every local file it
/// names: the ones `read` already took out (`preview.lost_files`, which the
/// cleaned text no longer names) and any the cleaning here takes out of a
/// preview that still names them. Either alone would lose the other half:
/// an update by itself naming a local file for the first time is held by
/// this list, and what is recorded at install is what it is compared to.
/// The picture host of what would be saved: the preview's, or the one its
/// text names (a CSS theme's preview names none, whatever its rules became).
fn saved_picture(preview: &Preview, text: &str) -> Option<String> {
    preview.picture.clone().or_else(|| picture_host(text))
}

fn saved_text(preview: &Preview) -> (String, Vec<String>) {
    let (text, named) = without_local_files(&preview.text);
    let mut local = preview.lost_files.clone();
    for file in named {
        if !local.contains(&file) {
            local.push(file);
        }
    }
    (text, local)
}

/// Saves what [`look`] found as a new theme of `dir` and keeps its link. Returns the theme's id.
pub fn install(dir: &Path, preview: &Preview) -> Result<String, LinkError> {
    // Before the folder is made, so a first run still gets the shipped themes.
    themes::seed(dir)?;
    // Again here, not only in `read`: what is saved names no file of this computer,
    // whatever preview it came from.
    let (text, local) = saved_text(preview);
    let id = themes::save_new(dir, &preview.name, &text)?;
    let link = Link {
        url: preview.url.clone(),
        hash: themes::digest(text.as_bytes()),
        auto: false,
        checked: now(),
        picture: saved_picture(preview, &text),
        local,
        held: None,
    };
    change(dir, |links| {
        links.insert(id.clone(), link);
    })?;
    Ok(id)
}

/// What a look for updates did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Updated {
    /// The link holds what the theme is.
    Same,
    /// The theme is the link's new text.
    New {
        /// The user had edited it: the edited one was saved as this theme.
        copy: Option<String>,
    },
    /// It would have updated by itself, but the user edited it: it stays.
    Edited,
    /// It would have updated by itself, but what it brings changed in a way the user did
    /// not see when they installed it (another picture host, a local file named): it stays,
    /// and the reason is kept in [`FILE`] too.
    Held { reason: String },
}

impl Updated {
    /// What is said about the theme called `name`.
    pub fn text(&self, name: &str, say: Say<'_>) -> String {
        match self {
            Updated::Same | Updated::Edited => say("theme-link-same", &[("name", name)]),
            // Held is not "up to date": the link has something new, kept back for the
            // user to look at first, and the reason is said with it.
            Updated::Held { reason } => {
                say("theme-link-held", &[("name", name), ("reason", reason)])
            }
            Updated::New { copy: None } => say("theme-link-updated", &[("name", name)]),
            Updated::New { copy: Some(copy) } => {
                say("theme-link-updated-copy", &[("name", name), ("copy", copy)])
            }
        }
    }
}

/// Fetches the theme `id` again from its link. `active` is the file the client's theme is read
/// from: a copy of the old text there becomes the new one. With `by_itself` a theme the user
/// edited is left alone; else the edited one is saved beside it first.
///
/// One update of a theme at a time, in this process and any other: the theme's lock is
/// held from the first read to the write, so two updates cannot fetch over each other
/// and leave the file and its hash from different texts. The link and the file are also
/// read again just before writing, because the fetch takes time: a theme edited,
/// deleted or forgotten meanwhile is met as it then is, not overwritten from the stale
/// read (an edit is kept as a copy, or stops an update by itself, exactly as one made
/// before the fetch would).
pub fn update(
    dir: &Path,
    id: &str,
    active: &Path,
    by_itself: bool,
    get: Get<'_>,
) -> Result<Updated, LinkError> {
    // The id is a file name here, so it is the bare kind `links` keeps.
    if !themes::is_bare_id(id) {
        return Err(LinkError::Unknown);
    }
    let _lock = match FileLock::acquire(
        dir.join(format!(".{id}.update.lock")),
        Duration::from_secs(90),
        Duration::from_secs(600),
    ) {
        Ok(lock) => lock,
        // No themes folder is no installed theme.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(LinkError::Unknown),
        Err(e) => return Err(e.into()),
    };
    let link = links(dir).remove(id).ok_or(LinkError::Unknown)?;
    // Also when it fails: a link that is gone is not asked every minute.
    change(dir, |links| {
        if let Some(link) = links.get_mut(id) {
            link.checked = now();
        }
    })?;
    let path = dir.join(format!("{id}.toml"));
    let old = read_capped(&path, MAX_THEME_BYTES)?;
    if themes::digest(&old) != link.hash && by_itself {
        return Ok(Updated::Edited);
    }
    let preview = look(&link.url, get)?;
    // Again here, not only in `read`: what is saved names no file of this computer,
    // on the manual and the by-itself path alike.
    let (text, lost) = saved_text(&preview);
    if by_itself {
        // What the user saw is the record's; a record from before it was kept is read
        // from the theme as it stands for the picture, and any local file is new to it.
        let was = link
            .picture
            .clone()
            .or_else(|| picture_host(&String::from_utf8_lossy(&old)));
        let picture = saved_picture(&preview, &text);
        if let Some(reason) = held_reason(was.as_deref(), &link.local, picture.as_deref(), &lost) {
            let kept = reason.clone();
            change(dir, |links| {
                if let Some(link) = links.get_mut(id).filter(|l| l.url == preview.url) {
                    link.held = Some(kept);
                }
            })?;
            return Ok(Updated::Held { reason });
        }
    }
    let new = text.as_bytes();
    let hash = themes::digest(new);
    // Just before writing, as the folder is now.
    let link = links(dir)
        .remove(id)
        .filter(|current| current.url == link.url)
        .ok_or(LinkError::Unknown)?;
    let old = read_capped(&path, MAX_THEME_BYTES)?;
    let edited = themes::digest(&old) != link.hash;
    if edited && by_itself {
        return Ok(Updated::Edited);
    }
    if themes::digest(&old) == hash {
        change(dir, |links| {
            if let Some(link) = links.get_mut(id).filter(|l| l.url == preview.url) {
                link.hash = hash;
                link.picture = saved_picture(&preview, &text);
                link.local = lost.clone();
                link.held = None;
            }
        })?;
        return Ok(Updated::Same);
    }
    let mut copy = match edited {
        true => {
            let text = String::from_utf8_lossy(&old);
            Some(themes::save_new(dir, &format!("{id}-edited"), &text)?)
        }
        false => None,
    };
    // Once more, with nothing left but the writes: an edit made while the copy above was
    // saved is met the same way, not overwritten from the read before it.
    let latest = read_capped(&path, MAX_THEME_BYTES)?;
    if latest != old {
        if themes::digest(&latest) == hash {
            change(dir, |links| {
                if let Some(link) = links.get_mut(id).filter(|l| l.url == preview.url) {
                    link.hash = hash;
                    link.picture = saved_picture(&preview, &text);
                    link.local = lost.clone();
                    link.held = None;
                }
            })?;
            return Ok(Updated::Same);
        }
        if by_itself {
            return Ok(Updated::Edited);
        }
        let text = String::from_utf8_lossy(&latest);
        copy = Some(themes::save_new(dir, &format!("{id}-edited"), &text)?);
    }
    if read_capped(active, MAX_THEME_BYTES).is_ok_and(|text| text == old) {
        atomic::write(active, new)?;
    }
    atomic::write(&path, new)?;
    change(dir, |links| {
        if let Some(link) = links.get_mut(id).filter(|link| link.url == preview.url) {
            link.hash = hash;
            link.picture = saved_picture(&preview, &text);
            link.local = lost;
            link.held = None;
        }
    })?;
    Ok(Updated::New { copy })
}

/// The themes that update by themselves and were not looked at for [`EVERY`] seconds.
pub fn due(dir: &Path) -> Vec<String> {
    let now = now();
    links(dir)
        .into_iter()
        // A clock set back does not stop the updates for good.
        .filter(|(_, l)| l.auto && (l.checked > now || now - l.checked >= EVERY))
        .map(|(id, _)| id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const TOML: &str = "name = \"Sea\"\nauthor = \"Ann\"\n\n[colors]\ntext-default = \"#ffffff\"\n";
    const CSS: &str = "/**\n * @name Night Sky\n * @author Bob\n */\n@import url(x.css);\n\
        :root { --background-primary: #202225; --made-up-colour: #123456; }\n";

    fn say(key: &str, args: &[(&str, &str)]) -> String {
        format!("{key}{args:?}")
    }

    fn folder() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("themes");
        let active = t.path().join("theme.toml");
        (t, dir, active)
    }

    #[test]
    fn a_css_themes_picture_host_is_read_from_its_text() {
        // A CSS preview names no picture; the text it became may. The
        // record and the held check read the host from there, so an
        // update that moves the picture is still held.
        let preview = Preview {
            url: "https://example.com/t.css".into(),
            name: "x".into(),
            author: None,
            bytes: 0,
            text: String::new(),
            css: true,
            colours: 0,
            rules: 0,
            picture: None,
            lost_vars: Vec::new(),
            lost_imports: 0,
            lost_files: Vec::new(),
            lost_entries: Vec::new(),
        };
        let text = "[background]\nimage = \"https://cdn.example.com/a.png\"\n";
        assert_eq!(
            saved_picture(&preview, text).as_deref(),
            Some("cdn.example.com")
        );
        assert!(
            held_reason(
                Some("old.example.com"),
                &[],
                saved_picture(&preview, text).as_deref(),
                &[]
            )
            .is_some()
        );
        assert_eq!(
            normalize("https://github.com.:443/a/b/blob/main/t.css").as_deref(),
            Ok("https://raw.githubusercontent.com/a/b/main/t.css")
        );
    }

    #[test]
    fn a_page_of_a_file_becomes_the_files_link() {
        for (link, file) in [
            (
                "https://github.com/a/b/blob/main/x/y.theme.css#L3",
                "https://raw.githubusercontent.com/a/b/main/x/y.theme.css",
            ),
            (
                " https://GitHub.com/a/b/raw/v1/t.toml?raw=true ",
                "https://raw.githubusercontent.com/a/b/v1/t.toml",
            ),
            (
                "https://gist.github.com/a/0123",
                "https://gist.githubusercontent.com/a/0123/raw",
            ),
            (
                "HTTPS://Example.com/t.css?v=2",
                "https://example.com/t.css?v=2",
            ),
        ] {
            assert_eq!(normalize(link).as_deref(), Ok(file));
        }
    }

    #[test]
    fn only_plain_https_links_are_taken() {
        for link in [
            "",
            "http://example.com/t.css",
            "file:///C:/t.toml",
            "https://",
            "https:///t.css",
            "https://me:pw@example.com/t.css",
            "https://example.com/a b.css",
            "https://example.com\\t.css",
            "https://example.com/\nt.css",
            "\u{442}\u{435}\u{43c}\u{430}",
        ] {
            assert_eq!(normalize(link), Err(LinkError::Link), "{link}");
        }
        let long = format!("https://example.com/{}", "a".repeat(MAX_LINK));
        assert_eq!(normalize(&long), Err(LinkError::Link));
        assert_eq!(host("https://[::1]:8/x"), Some("[::1]"));
        assert_eq!(host("https://a.b:8/x"), Some("a.b"));
    }

    #[test]
    fn a_theme_file_is_read_with_its_author_and_what_it_lacks() {
        let text = "name = \"Sea\"\nauthor = \"Ann\"\nodd = 1\n[colors]\ntext-default = \"#fff\"\n\
            [background]\nimage = \"sea.png\"\n[elements]\nfile = \"sea.css\"\n\
            css = '''@font-face { font-family: \"X\"; src: url(\"x.ttf\"); }\n\
            @font-face { font-family: \"Figtree\"; src: url(\"fonts/Figtree-Regular.ttf\"); }\n\
            #a { gap: 1px; }'''\n";
        let p = read("https://example.com/sea.toml", text.as_bytes()).unwrap();
        assert_eq!((p.name.as_str(), p.author.as_deref()), ("Sea", Some("Ann")));
        assert_eq!((p.colours, p.rules, p.css), (1, 1, false));
        assert_eq!(p.lost_files, ["sea.css", "sea.png", "x.ttf"]);
        assert_eq!(p.lost_entries, ["odd"]);
        // What would be saved names none of the lost files; the shipped font stays.
        for gone in ["sea.css", "sea.png", "x.ttf"] {
            assert!(!p.text.contains(gone), "{gone} in {}", p.text);
        }
        assert!(p.text.contains("fonts/Figtree-Regular.ttf"), "{}", p.text);
        assert_eq!(p.bytes, text.len(), "the size of what the link holds");
        let link = "[colors]\n[background]\nimage = \"https://pics.example/a.png\"\n";
        let p = read("https://example.com/raw", link.as_bytes()).unwrap();
        assert_eq!(p.picture.as_deref(), Some("pics.example"));
        assert_eq!(p.name, "raw");
    }

    #[test]
    fn a_css_theme_is_converted_and_says_what_is_lost() {
        let p = read("https://example.com/t.theme.css", CSS.as_bytes()).unwrap();
        assert_eq!(p.name, "Night Sky");
        assert_eq!(p.author.as_deref(), Some("Bob"));
        assert!(p.css && p.colours > 0 && p.lost_imports == 1);
        assert!(
            p.lost_vars.contains(&"--made-up-colour".to_string()),
            "{:?}",
            p.lost_vars
        );
        let (theme, problems) = Theme::from_toml(&p.text, "x").unwrap();
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(theme.author.as_deref(), Some("Bob"));
        let lines = p.lines(&say);
        assert!(lines.iter().any(|l| l.starts_with("theme-link-lost-css")));
        assert!(lines.iter().any(|l| l.contains("--made-up-colour")));
    }

    #[test]
    fn what_is_no_theme_is_refused() {
        let at = "https://example.com/x";
        let big = vec![b' '; MAX_BYTES as usize + 1];
        for (bytes, why) in [
            (&big[..], LinkError::TooBig(MAX_BYTES)),
            (b"\xff\xfe\x00", LinkError::NotText),
            (b"a\0b", LinkError::NotText),
            (b"\n<!DOCTYPE html><html>", LinkError::WebPage),
            (b".a { color: red; }", LinkError::Nothing),
        ] {
            assert_eq!(read(at, bytes), Err(why));
        }
        assert!(matches!(
            read("https://example.com/x.toml", b"[colors"),
            Err(LinkError::Theme(_))
        ));
        assert!(matches!(
            read("https://example.com/x.toml", b"[plugins]\na = 1"),
            Err(LinkError::Theme(_))
        ));
    }

    #[test]
    fn an_installed_theme_keeps_its_link_and_is_fetched_again() {
        let (_t, dir, active) = folder();
        let get = |url: &str, _: u64| {
            assert_eq!(url, "https://example.com/sea.toml");
            Ok(TOML.as_bytes().to_vec())
        };
        let found = look("https://example.com/sea.toml", &get).unwrap();
        let id = install(&dir, &found).unwrap();
        assert_eq!(id, "sea");
        assert!(dir.join("default.toml").is_file(), "the shipped themes too");
        assert!(!links(&dir)["sea"].auto && due(&dir).is_empty());
        themes::select(&dir, "sea", &active).unwrap();

        assert_eq!(update(&dir, "sea", &active, false, &get), Ok(Updated::Same));
        let new = TOML.replace("#ffffff", "#eeeeee");
        let get = |_: &str, _: u64| Ok(new.clone().into_bytes());
        assert_eq!(
            update(&dir, "sea", &active, false, &get),
            Ok(Updated::New { copy: None })
        );
        assert_eq!(std::fs::read_to_string(&active).unwrap(), new);
        assert_eq!(std::fs::read_to_string(dir.join("sea.toml")).unwrap(), new);
    }

    #[test]
    fn an_edited_theme_is_kept() {
        let (_t, dir, active) = folder();
        let get = |_: &str, _: u64| Ok(TOML.as_bytes().to_vec());
        let id = install(&dir, &look("https://example.com/sea.toml", &get).unwrap()).unwrap();
        std::fs::write(dir.join("sea.toml"), "name = \"Mine\"\n[colors]\n").unwrap();
        assert_eq!(update(&dir, &id, &active, true, &get), Ok(Updated::Edited));
        let copy = Some("sea-edited".to_string());
        assert_eq!(
            update(&dir, &id, &active, false, &get),
            Ok(Updated::New { copy })
        );
        let kept = std::fs::read_to_string(dir.join("sea-edited.toml")).unwrap();
        assert!(kept.contains("Mine"));
    }

    #[test]
    fn a_theme_updates_by_itself_only_when_switched_on_and_once_a_day() {
        let (_t, dir, active) = folder();
        let get = |_: &str, _: u64| Ok(TOML.as_bytes().to_vec());
        install(&dir, &look("https://example.com/sea.toml", &get).unwrap()).unwrap();
        set_auto(&dir, "sea", true).unwrap();
        assert!(due(&dir).is_empty(), "just fetched");
        let old = |links: &mut BTreeMap<String, Link>| links.get_mut("sea").unwrap().checked = 1;
        change(&dir, old).unwrap();
        assert_eq!(due(&dir), ["sea"]);
        // A link that fails waits a day too.
        let gone = |_: &str, _: u64| Err(LinkError::Download("404".into()));
        assert!(update(&dir, "sea", &active, true, &gone).is_err());
        assert!(due(&dir).is_empty());
    }

    #[test]
    fn a_new_theme_of_a_deleted_ones_name_is_not_its_links() {
        let (_t, dir, _) = folder();
        let get = |_: &str, _: u64| Ok(TOML.as_bytes().to_vec());
        install(&dir, &look("https://example.com/sea.toml", &get).unwrap()).unwrap();
        std::fs::remove_file(dir.join("sea.toml")).unwrap();
        assert!(links(&dir).is_empty());
        themes::save_new(&dir, "Sea", "name = \"Sea\"\n[colors]\n").unwrap();
        assert!(links(&dir).is_empty());
    }

    /// However a theme arrives — installed, updated by hand, or updated by itself —
    /// what is saved names no file of this computer.
    #[test]
    fn a_saved_theme_names_no_local_file_on_any_path() {
        let local = "name = \"Sea\"\n[colors]\ntext-default = \"#ffffff\"\n\
            [background]\nimage = \"../mine.png\"\n\
            [elements]\nfile = \"mine.css\"\ncss = '''\
            @font-face { font-family: \"X\"; src: url(\"mine.ttf\"); }\n\
            @font-face { font-family: \"Y\"; src: local(\"Figtree\"); }\n\
            #a { gap: 1px; }'''\n";
        let (clean, lost) = without_local_files(local);
        assert_eq!(lost, ["mine.css", "../mine.png", "mine.ttf"]);
        for gone in ["mine.css", "mine.png", "mine.ttf"] {
            assert!(!clean.contains(gone), "{gone} in {clean}");
        }
        assert!(clean.contains("local(\\\"Figtree\\\")") || clean.contains("Figtree"));
        // A face in a comment is no face; an unquoted url and an http picture are files.
        let (clean, lost) = without_local_files(
            "[colors]\n[background]\nimage = \"http://example.com/a.png\"\n[elements]\n\
             css = '''/* @font-face { src: url(kept.ttf); } */\n\
             @font-face { font-family: \"X\"; src: url(gone.ttf); }'''\n",
        );
        assert_eq!(lost, ["http://example.com/a.png", "gone.ttf"]);
        assert!(clean.contains("kept.ttf"), "{clean}");

        let (_t, dir, active) = folder();
        // Even a preview that still names local files is cleaned on the way in.
        let preview = Preview {
            url: "https://example.com/sea.toml".into(),
            name: "Sea".into(),
            author: None,
            bytes: local.len(),
            text: local.to_string(),
            css: false,
            colours: 1,
            rules: 1,
            picture: None,
            lost_vars: Vec::new(),
            lost_imports: 0,
            lost_files: Vec::new(),
            lost_entries: Vec::new(),
        };
        let id = install(&dir, &preview).unwrap();
        let saved = std::fs::read_to_string(dir.join("sea.toml")).unwrap();
        assert!(!saved.contains("mine."), "{saved}");
        // And on the way back, by hand and by itself.
        let newer = local.replace("#ffffff", "#eeeeee");
        let get = |_: &str, _: u64| Ok(newer.clone().into_bytes());
        assert_eq!(
            update(&dir, &id, &active, false, &get),
            Ok(Updated::New { copy: None })
        );
        let saved = std::fs::read_to_string(dir.join("sea.toml")).unwrap();
        assert!(
            !saved.contains("mine.") && saved.contains("#eeeeee"),
            "{saved}"
        );
        let newest = local.replace("#ffffff", "#dddddd");
        let get = |_: &str, _: u64| Ok(newest.clone().into_bytes());
        assert_eq!(
            update(&dir, &id, &active, true, &get),
            Ok(Updated::New { copy: None })
        );
        let saved = std::fs::read_to_string(dir.join("sea.toml")).unwrap();
        assert!(
            !saved.contains("mine.") && saved.contains("#dddddd"),
            "{saved}"
        );
    }

    /// What changes while the fetch is out is met as it then is: an edit is kept (or
    /// stops an update by itself), and a forgotten theme is not written back.
    #[test]
    fn what_changes_during_the_fetch_is_not_overwritten() {
        let (_t, dir, active) = folder();
        let get = |_: &str, _: u64| Ok(TOML.as_bytes().to_vec());
        let id = install(&dir, &look("https://example.com/sea.toml", &get).unwrap()).unwrap();
        let path = dir.join("sea.toml");
        let edited = "name = \"Mine\"\n[colors]\n";
        let new = TOML.replace("#ffffff", "#eeeeee");
        // Edited during the fetch, updated by itself: it stays.
        let during = {
            let path = path.clone();
            let new = new.clone();
            move |_: &str, _: u64| {
                std::fs::write(&path, edited).unwrap();
                Ok(new.clone().into_bytes())
            }
        };
        assert_eq!(
            update(&dir, &id, &active, true, &during),
            Ok(Updated::Edited)
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), edited);
        // Edited during the fetch, updated by hand: the edit is the copy kept.
        std::fs::write(&path, TOML).unwrap();
        let during = {
            let path = path.clone();
            let new = new.clone();
            move |_: &str, _: u64| {
                std::fs::write(&path, edited).unwrap();
                Ok(new.clone().into_bytes())
            }
        };
        assert_eq!(
            update(&dir, &id, &active, false, &during),
            Ok(Updated::New {
                copy: Some("sea-edited".to_string())
            })
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), new);
        assert_eq!(
            std::fs::read_to_string(dir.join("sea-edited.toml")).unwrap(),
            edited
        );
        // Forgotten during the fetch: nothing is written.
        let during = {
            let dir = dir.clone();
            let new = TOML.replace("#ffffff", "#dddddd");
            move |_: &str, _: u64| {
                forget(&dir, "sea");
                Ok(new.clone().into_bytes())
            }
        };
        assert_eq!(
            update(&dir, &id, &active, false, &during),
            Err(LinkError::Unknown)
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), new);
    }

    /// Two updates of one theme at once run one after the other, and the file and its
    /// recorded hash are the same text at the end.
    #[test]
    fn two_updates_of_one_theme_do_not_run_together() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let (_t, dir, active) = folder();
        let get = |_: &str, _: u64| Ok(TOML.as_bytes().to_vec());
        install(&dir, &look("https://example.com/sea.toml", &get).unwrap()).unwrap();
        let (inside, most) = (
            std::sync::Arc::new(AtomicUsize::new(0)),
            std::sync::Arc::new(AtomicUsize::new(0)),
        );
        let new = TOML.replace("#ffffff", "#eeeeee");
        let threads: Vec<_> = (0..2)
            .map(|_| {
                let (dir, active, new) = (dir.clone(), active.clone(), new.clone());
                let (inside, most) = (inside.clone(), most.clone());
                std::thread::spawn(move || {
                    let get = move |_: &str, _: u64| {
                        let now = inside.fetch_add(1, Ordering::SeqCst) + 1;
                        most.fetch_max(now, Ordering::SeqCst);
                        std::thread::sleep(Duration::from_millis(50));
                        inside.fetch_sub(1, Ordering::SeqCst);
                        Ok(new.clone().into_bytes())
                    };
                    update(&dir, "sea", &active, false, &get)
                })
            })
            .collect();
        let mut results: Vec<_> = threads
            .into_iter()
            .map(|thread| thread.join().unwrap())
            .collect();
        results.sort_by_key(|result| format!("{result:?}"));
        assert_eq!(most.load(Ordering::SeqCst), 1, "one fetch at a time");
        assert_eq!(
            results,
            [Ok(Updated::New { copy: None }), Ok(Updated::Same)]
        );
        let saved = std::fs::read(dir.join("sea.toml")).unwrap();
        assert_eq!(saved, new.as_bytes());
        assert_eq!(links(&dir)["sea"].hash, themes::digest(&saved));
        assert!(
            !dir.join(".sea.update.lock").exists() && !dir.join(".links.lock").exists(),
            "the locks are gone afterwards"
        );
    }

    /// An update by itself that moves the picture to another host, or names a local file
    /// it did not name, is held and recorded; by hand it applies, and then it is the known
    /// one. A picture on this computer's own network is left out of what is saved at all.
    #[test]
    fn an_update_by_itself_that_changes_what_was_seen_is_held() {
        let (_t, dir, active) = folder();
        let first = "name = \"Sea\"\n[colors]\ntext-default = \"#ffffff\"\n\
            [background]\nimage = \"https://pics.example/a.png\"\n";
        let get = |_: &str, _: u64| Ok(first.as_bytes().to_vec());
        let id = install(&dir, &look("https://example.com/sea.toml", &get).unwrap()).unwrap();
        assert_eq!(links(&dir)["sea"].picture.as_deref(), Some("pics.example"));

        let moved = first.replace("pics.example", "other.example");
        let get = |_: &str, _: u64| Ok(moved.clone().into_bytes());
        let held = update(&dir, &id, &active, true, &get).unwrap();
        assert!(matches!(held, Updated::Held { .. }), "{held:?}");
        // Said as held, with the reason, not as up to date.
        let said = held.text("Sea", &say);
        assert!(said.starts_with("theme-link-held"), "{said}");
        assert!(said.contains("other.example"), "{said}");
        assert_eq!(
            std::fs::read_to_string(dir.join("sea.toml")).unwrap(),
            first
        );
        assert!(
            links(&dir)["sea"]
                .held
                .as_deref()
                .is_some_and(|why| why.contains("other.example")),
            "{:?}",
            links(&dir)["sea"].held
        );
        // By hand it applies, the record follows, and by itself it is then the same.
        assert_eq!(
            update(&dir, &id, &active, false, &get),
            Ok(Updated::New { copy: None })
        );
        assert_eq!(links(&dir)["sea"].picture.as_deref(), Some("other.example"));
        assert!(links(&dir)["sea"].held.is_none());
        assert_eq!(update(&dir, &id, &active, true, &get), Ok(Updated::Same));

        // A local file named for the first time is held the same way.
        let local = format!("{moved}[elements]\nfile = \"mine.css\"\n");
        let get = |_: &str, _: u64| Ok(local.clone().into_bytes());
        let held = update(&dir, &id, &active, true, &get).unwrap();
        assert!(matches!(held, Updated::Held { .. }), "{held:?}");
        assert!(
            !std::fs::read_to_string(dir.join("sea.toml"))
                .unwrap()
                .contains("mine.css")
        );
        assert_eq!(
            update(&dir, &id, &active, false, &get),
            Ok(Updated::New { copy: None })
        );
        assert_eq!(links(&dir)["sea"].local, ["mine.css"]);
        assert_eq!(update(&dir, &id, &active, true, &get), Ok(Updated::Same));

        let (clean, lost) =
            without_local_files("[colors]\n[background]\nimage = \"https://127.0.0.1/a.png\"\n");
        assert_eq!(lost, ["https://127.0.0.1/a.png"]);
        assert!(!clean.contains("127.0.0.1"), "{clean}");
    }

    #[test]
    fn a_broken_links_file_is_no_links() {
        let (_t, dir, _) = folder();
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(FILE), "{").unwrap();
        assert!(links(&dir).is_empty());
    }
}
