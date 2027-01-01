//! The user's Wallpaper Engine video wallpapers, for the Themes page: read where Steam keeps
//! them, nothing copied and nothing sent anywhere.
//!
//! Steam's folder is in the registry (`SteamPath`), its libraries in
//! `steamapps/libraryfolders.vdf`, and each subscribed wallpaper in
//! `steamapps/workshop/content/431960/<id>/` with a `project.json` that names its `type`, `title`,
//! `file` and `preview`. Only the type `video` is offered: scene and web wallpapers are drawn by
//! Wallpaper Engine itself.

use std::io::Read;
use std::path::{Component, Path, PathBuf};

/// Wallpaper Engine's app on Steam.
const APP: &str = "431960";
/// The largest `project.json` or `libraryfolders.vdf` read.
const MAX_TEXT: u64 = 1024 * 1024;
/// The most libraries one `libraryfolders.vdf` may name, and items one scan looks at and
/// keeps: a workshop folder of any size is not walked to its end for the page's list.
const MAX_LIBRARIES: usize = 64;
const MAX_ITEMS: usize = 8192;
const MAX_KEPT: usize = 2048;
/// The longest title kept, in characters.
const MAX_TITLE: usize = 200;

/// A video wallpaper.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wallpaper {
    /// The workshop item's folder name.
    pub id: String,
    pub title: String,
    pub video: PathBuf,
    pub preview: Option<PathBuf>,
    /// Where the client loads the preview from ([`serve_previews`]).
    pub preview_url: Option<String>,
}

/// What a look for wallpapers found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// By title.
    pub items: Vec<Wallpaper>,
    /// Steam was found on this PC.
    pub steam: bool,
}

/// The quoted strings of a line of Valve's key-value format, unescaped.
fn quoted(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = line.chars();
    // A key and a value are all a line is read for.
    while out.len() < 4 && chars.any(|c| c == '"') {
        let mut text = String::new();
        while let Some(c) = chars.next() {
            match c {
                '"' => break,
                '\\' => text.extend(chars.next()),
                c => text.push(c),
            }
            // A path longer than any this reads is not kept whole.
            if text.len() > 4096 {
                break;
            }
        }
        out.push(text);
    }
    out
}

/// The library folders `libraryfolders.vdf` names: the `"path"` of each entry, and in the old
/// form of the file a numbered key with a folder.
pub fn library_folders(vdf: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for line in vdf.lines() {
        let parts = quoted(line);
        let [key, value] = parts.as_slice() else {
            continue;
        };
        let numbered = !key.is_empty()
            && key.bytes().all(|b| b.is_ascii_digit())
            && value.contains(['/', '\\']);
        // A library on another computer is not looked in: reading it would sign in to
        // that computer, and the file naming it is Steam's, not the user's pick.
        if crate::theme::is_network_path(value)
            || value.contains("://")
            || !super::settings::is_local_path(Path::new(value))
        {
            continue;
        }
        let path = PathBuf::from(value);
        if (key.eq_ignore_ascii_case("path") || numbered)
            && !value.is_empty()
            && out.len() < MAX_LIBRARIES
            && !out.contains(&path)
        {
            out.push(path);
        }
    }
    out
}

/// A file `project.json` names, when it stays inside the wallpaper's folder.
fn inside(folder: &Path, name: &str) -> Option<PathBuf> {
    // A `\` is a folder on Windows only: refused everywhere, so a name means the same on any OS.
    if name.contains('\\') || name.contains(':') {
        return None;
    }
    let name = Path::new(name);
    let plain = name.components().all(|c| matches!(c, Component::Normal(_)));
    (plain && name.components().next().is_some()).then(|| folder.join(name))
}

/// The wallpaper `project.json` (its text in `json`) of the folder `folder` describes, when it is
/// a video PhoeCord opens. The files are not looked for here.
pub fn video_of(folder: &Path, json: &str) -> Option<Wallpaper> {
    let json: serde_json::Value = serde_json::from_str(json.trim_start_matches('\u{feff}')).ok()?;
    let text = |key: &str| json.get(key).and_then(|v| v.as_str());
    if !text("type")?.eq_ignore_ascii_case("video") {
        return None;
    }
    let video = inside(folder, text("file")?)?;
    if !super::limits::is_video(&video) {
        return None;
    }
    let id = folder.file_name()?.to_string_lossy().into_owned();
    if id.len() > 64 {
        return None;
    }
    let title = text("title")
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(|t| {
            t.chars()
                .filter(|c| !c.is_control())
                .take(MAX_TITLE)
                .collect::<String>()
        })
        .filter(|t| !t.trim().is_empty());
    Some(Wallpaper {
        title: title.unwrap_or_else(|| id.clone()),
        video,
        preview: text("preview").and_then(|name| inside(folder, name)),
        preview_url: None,
        id,
    })
}

fn read(path: &Path) -> Option<String> {
    // The cap is on the read itself (`take(MAX_TEXT + 1)`), not on a size checked before
    // it: a file that grows or is swapped between the two is still refused.
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(MAX_TEXT + 1).read_to_end(&mut bytes))
        .ok()?;
    (bytes.len() as u64 <= MAX_TEXT).then(|| String::from_utf8_lossy(&bytes).into_owned())
}

/// The video wallpapers of every library of the Steam in `steam`.
pub fn scan(steam: &Path) -> Vec<Wallpaper> {
    if !super::settings::is_local_path(steam) {
        return Vec::new();
    }
    let mut libraries = vec![steam.to_path_buf()];
    if let Some(vdf) = read(&steam.join("steamapps").join("libraryfolders.vdf")) {
        libraries.extend(library_folders(&vdf));
    }
    let mut out: Vec<Wallpaper> = Vec::new();
    let mut seen = 0usize;
    'libraries: for library in libraries {
        let items = library.join("steamapps/workshop/content").join(APP);
        let Ok(items) = std::fs::read_dir(items) else {
            continue;
        };
        for item in items.flatten() {
            seen += 1;
            if seen > MAX_ITEMS || out.len() >= MAX_KEPT {
                break 'libraries;
            }
            let folder = item.path();
            let found = read(&folder.join("project.json")).and_then(|j| video_of(&folder, &j));
            let Some(mut found) = found.filter(|w| w.video.is_file()) else {
                continue;
            };
            // By real path inside the item's folder: a link in it that
            // leads out is not the wallpaper's own file.
            let contained = |path: &Path| {
                let (Ok(folder), Ok(real)) = (folder.canonicalize(), path.canonicalize()) else {
                    return false;
                };
                real.starts_with(&folder) && real.is_file()
            };
            if !contained(&found.video) {
                continue;
            }
            found.preview = found.preview.filter(|p| contained(p));
            // The first library is often listed again in the file.
            if !out.iter().any(|w| w.id == found.id) {
                out.push(found);
            }
        }
    }
    out.sort_by_cached_key(|w| (w.title.to_lowercase(), w.id.clone()));
    out
}

/// Where Steam is, from the registry.
#[cfg(windows)]
fn steam_folder() -> Option<PathBuf> {
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW,
    };
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    [
        (HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath"),
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WOW6432Node\Valve\Steam",
            "InstallPath",
        ),
    ]
    .into_iter()
    .find_map(|(root, key, name)| {
        let mut text = [0u16; 1024];
        let mut bytes = size_of_val(&text) as u32;
        // SAFETY: both strings end in a zero; `text` holds the `bytes` it is said to.
        let status = unsafe {
            RegGetValueW(
                root,
                wide(key).as_ptr(),
                wide(name).as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                text.as_mut_ptr().cast(),
                &mut bytes,
            )
        };
        if status != 0 {
            return None;
        }
        let len = text.iter().position(|&c| c == 0).unwrap_or(text.len());
        let path = PathBuf::from(String::from_utf16_lossy(&text[..len]));
        // Not another computer's: `is_dir` there would sign in to it.
        (super::settings::is_local_path(&path) && path.is_dir()).then_some(path)
    })
}

#[cfg(not(windows))]
fn steam_folder() -> Option<PathBuf> {
    None
}

/// The video wallpapers on this PC, with their previews served to the client.
pub fn find() -> Found {
    let Some(steam) = steam_folder() else {
        return Found::default();
    };
    let mut items = scan(&steam);
    serve_previews(&mut items);
    Found { items, steam: true }
}

mod previews {
    //! The preview pictures, over the loader's loopback server ([`crate::theme::serve`]): the
    //! client's image element reads no files.

    use std::collections::HashMap;
    use std::io::{Cursor, Read};
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError};
    use std::time::SystemTime;

    /// The size a preview is shrunk to.
    pub const SIDE: u32 = 240;
    /// The largest preview file read.
    const MAX_FILE: u64 = 16 * 1024 * 1024;
    /// The most previews kept made, and served by name.
    const MAX_CACHED: usize = 512;
    const MAX_SERVED: usize = 4096;

    static FILES: LazyLock<Mutex<HashMap<String, PathBuf>>> = LazyLock::new(Mutex::default);
    static SERVED: OnceLock<Option<String>> = OnceLock::new();
    /// Previews already made, by the file they were made from, its size and when it last
    /// changed: the page asks again every time it is drawn, and decoding and shrinking
    /// the same picture each time is the work this saves.
    type PreviewCache = HashMap<PathBuf, (u64, Option<SystemTime>, Arc<Vec<u8>>)>;
    static CACHE: LazyLock<Mutex<PreviewCache>> = LazyLock::new(Mutex::default);

    /// The PNG of the picture at `path`, no larger than [`SIDE`].
    pub fn small(path: &Path) -> Option<Vec<u8>> {
        let meta = std::fs::metadata(path).ok()?;
        if !meta.is_file() || meta.len() > MAX_FILE {
            return None;
        }
        let stamp = (meta.len(), meta.modified().ok());
        if let Some((len, modified, png)) = CACHE
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(path)
            && (*len, *modified) == stamp
        {
            return Some((**png).clone());
        }
        // The cap is on the read itself, not on the size above: a preview swapped or
        // grown between the two is still refused, and never held whole first.
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .and_then(|file| file.take(MAX_FILE + 1).read_to_end(&mut bytes))
            .ok()?;
        if bytes.len() as u64 > MAX_FILE {
            return None;
        }
        let mut reader = image::ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .ok()?;
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(128 * 1024 * 1024);
        limits.max_image_width = Some(16384);
        limits.max_image_height = Some(16384);
        reader.limits(limits);
        let picture = reader.decode().ok()?.thumbnail(SIDE, SIDE).to_rgba8();
        let mut png = Cursor::new(Vec::new());
        picture.write_to(&mut png, image::ImageFormat::Png).ok()?;
        let png = Arc::new(png.into_inner());
        let mut cache = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
        if cache.len() >= MAX_CACHED && !cache.contains_key(path) {
            cache.clear();
        }
        cache.insert(path.to_path_buf(), (stamp.0, stamp.1, png.clone()));
        Some((*png).clone())
    }

    /// Where the client loads the preview at `path` of the item `id`.
    pub fn url(id: &str, path: &Path) -> Option<String> {
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return None;
        }
        let base = SERVED
            .get_or_init(|| {
                crate::theme::serve::serve_icons(|name| {
                    let files = FILES.lock().unwrap_or_else(PoisonError::into_inner);
                    let file = files.get(name)?.clone();
                    drop(files);
                    small(&file)
                })
                .ok()
            })
            .as_ref()?;
        let name = format!("we{id}.png");
        let mut files = FILES.lock().unwrap_or_else(PoisonError::into_inner);
        if files.len() >= MAX_SERVED && !files.contains_key(&name) {
            return None;
        }
        files.insert(name.clone(), path.to_path_buf());
        Some(format!("{base}{name}"))
    }
}

fn serve_previews(items: &mut [Wallpaper]) {
    for item in items {
        item.preview_url = item
            .preview
            .as_deref()
            .and_then(|path| previews::url(&item.id, path));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_library_folders_of_both_forms_of_the_file_are_read() {
        let new = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\t\t\"apps\"\n\t\t{\n\t\t\t\"431960\"\t\t\"123\"\n\t\t}\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\SteamLibrary\"\n\t}\n}\n";
        assert_eq!(
            library_folders(new),
            [
                PathBuf::from(r"C:\Program Files (x86)\Steam"),
                PathBuf::from(r"D:\SteamLibrary"),
            ]
        );
        let old = "\"LibraryFolders\"\n{\n\t\"TimeNextStatsReport\"\t\"1600000000\"\n\t\"1\"\t\"E:\\\\Games\"\n}\n";
        assert_eq!(library_folders(old), [PathBuf::from(r"E:\Games")]);
        assert!(library_folders("not a file { \"").is_empty());
        // A library on another computer is never looked in.
        let unc = "\"path\" \"\\\\\\\\server\\\\share\\\\Steam\"\n\"1\" \"//server/share/Games\"\n\
            \"path\" \"D:\\\\SteamLibrary\"\n";
        assert_eq!(library_folders(unc), [PathBuf::from(r"D:\SteamLibrary")]);
    }

    #[test]
    fn only_video_wallpapers_with_a_file_of_their_own_are_taken() {
        let folder = Path::new("content").join("123");
        let of = |json: &str| video_of(&folder, json);
        let found = of("\u{feff}{\"type\":\"Video\",\"title\":\" Rain \",\"file\":\"rain.mp4\",\"preview\":\"preview.gif\"}").unwrap();
        assert_eq!((found.id.as_str(), found.title.as_str()), ("123", "Rain"));
        assert_eq!(found.video, folder.join("rain.mp4"));
        assert_eq!(found.preview, Some(folder.join("preview.gif")));
        let bare = of(r#"{"type":"video","file":"a.webm"}"#).unwrap();
        assert_eq!((bare.title.as_str(), bare.preview), ("123", None));
        let long = format!(
            "{{\"type\":\"video\",\"title\":\"{}\",\"file\":\"a.mp4\"}}",
            "x".repeat(500)
        );
        assert_eq!(of(&long).unwrap().title.chars().count(), MAX_TITLE);
        for no in [
            r#"{"type":"scene","file":"scene.json"}"#,
            r#"{"type":"web","file":"index.html"}"#,
            r#"{"type":"video","file":"a.exe"}"#,
            r#"{"type":"video","file":"..\\a.mp4"}"#,
            r#"{"type":"video","file":"../a.mp4"}"#,
            r#"{"type":"video","file":"C:\\a.mp4"}"#,
            r#"{"type":"video","file":""}"#,
            r#"{"file":"a.mp4"}"#,
            "not json",
        ] {
            assert_eq!(of(no), None, "{no}");
        }
    }

    #[test]
    fn every_library_is_looked_through_once() {
        let t = tempfile::tempdir().unwrap();
        let (steam, other) = (t.path().join("steam"), t.path().join("other"));
        let put = |library: &Path, id: &str, title: &str, video: bool| {
            let folder = library.join("steamapps/workshop/content/431960").join(id);
            std::fs::create_dir_all(&folder).unwrap();
            let json = format!(r#"{{"type":"video","title":"{title}","file":"v.mp4"}}"#);
            std::fs::write(folder.join("project.json"), json).unwrap();
            if video {
                std::fs::write(folder.join("v.mp4"), b"x").unwrap();
            }
        };
        put(&steam, "1", "b", true);
        put(&steam, "2", "gone", false);
        put(&other, "3", "A", true);
        let escaped = |p: &Path| p.to_string_lossy().replace('\\', "\\\\");
        let vdf = format!(
            "\"path\" \"{}\"\n\"path\" \"{}\"\n",
            escaped(&steam),
            escaped(&other)
        );
        std::fs::write(steam.join("steamapps/libraryfolders.vdf"), vdf).unwrap();
        let found: Vec<String> = scan(&steam).into_iter().map(|w| w.title).collect();
        assert_eq!(found, ["A", "b"]);
    }

    /// What this PC's own Steam has. Run by hand: `--ignored --nocapture`.
    #[cfg(windows)]
    #[test]
    #[ignore = "reads this PC's Steam"]
    fn the_wallpapers_of_this_pc() {
        let found = find();
        let previews = found
            .items
            .iter()
            .filter(|w| w.preview_url.is_some())
            .count();
        println!(
            "steam {}, {} video wallpapers, {previews} with a preview",
            found.steam,
            found.items.len()
        );
    }

    #[test]
    fn a_preview_is_served_small() {
        let file = tempfile::NamedTempFile::with_suffix(".jpg").unwrap();
        image::RgbImage::new(1000, 500)
            .save_with_format(file.path(), image::ImageFormat::Jpeg)
            .unwrap();
        let small = previews::small(file.path()).unwrap();
        let small = image::load_from_memory(&small).unwrap();
        assert_eq!((small.width(), small.height()), (previews::SIDE, 120));
        let url = previews::url("77", file.path()).unwrap();
        assert!(crate::theme::serve::is_served_url(&url), "{url}");
        assert_eq!(previews::url("../x", file.path()), None);
    }
}
