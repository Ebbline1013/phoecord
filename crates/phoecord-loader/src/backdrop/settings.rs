//! `[background_effect]` of `config.toml`: what the Themes page sets of the animated background.
//!
//! ```toml
//! [background_effect]
//! effect = "theme"        # "theme" (default: what the theme's [background] says), "none",
//!                         # "gradient", "waves", "stars", "aurora" or "video"
//! video = "C:\\a.mp4"      # the file of "video": a local mp4/webm/mov/m4v, at most 500 MB
//! fps = 30                # 10 to 60; a video shows 30 at most
//! panels = 65             # how opaque Discord's panels are over an effect or a video, 20 to 100
//! pause_unfocused = true
//! ```

pub use crate::theme::Effect;
use phoecord_transport::config::Config;
use std::path::{Path, PathBuf};

/// The table in `config.toml`.
pub const TABLE: &str = "background_effect";

pub const FPS: std::ops::RangeInclusive<u32> = 10..=60;
pub const FPS_STEP: i32 = 5;
pub const PANELS: std::ops::RangeInclusive<u32> = 20..=100;
pub const PANELS_STEP: i32 = 5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Choice {
    /// What the theme's `[background]` says; no shipped theme says anything.
    #[default]
    Theme,
    /// Nothing moves: an animated picture of a theme shows its first frame.
    Off,
    Effect(Effect),
    /// The video file of [`Settings::video`].
    Video,
}

impl Choice {
    pub fn all() -> impl Iterator<Item = Choice> {
        [Choice::Theme, Choice::Off]
            .into_iter()
            .chain(Effect::ALL.map(Choice::Effect))
    }

    pub fn name(self) -> &'static str {
        match self {
            Choice::Theme => "theme",
            Choice::Off => "none",
            Choice::Effect(effect) => effect.name(),
            Choice::Video => "video",
        }
    }

    fn parse(text: &str) -> Choice {
        match Effect::parse(text) {
            Some(effect) => Choice::Effect(effect),
            None if text.trim().eq_ignore_ascii_case("none") => Choice::Off,
            None if text.trim().eq_ignore_ascii_case("video") => Choice::Video,
            None => Choice::Theme,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub choice: Choice,
    /// The video file picked last; kept while something else is chosen.
    pub video: Option<PathBuf>,
    pub fps: u32,
    /// Percent.
    pub panels: u32,
    pub pause_unfocused: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            choice: Choice::Theme,
            video: None,
            fps: 30,
            panels: 65,
            pause_unfocused: true,
        }
    }
}

/// What the user changed on the page.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Edit {
    Choice(Choice),
    /// This video file as the background.
    Video(PathBuf),
    /// Moves the frame rate cap by so much.
    Fps(i32),
    Panels(i32),
    PauseUnfocused(bool),
}

/// Whether `path` names a file of this computer, and nothing else: no URL of any scheme
/// (`https:`, `smb:`, `file:`), no other computer (`\\server\\share`, `//server/share`,
/// `\\?\\UNC\\...`). A video is opened by the system's player, which would happily
/// stream a URL or sign in to another computer to read a share; the file the user picked
/// is the only one it is given. A drive letter (`C:\\a.mp4`) is a local path, not a scheme.
pub(crate) fn is_local_path(path: &Path) -> bool {
    let text = path.to_string_lossy();
    let text = text.trim();
    if text.is_empty() || crate::theme::is_network_path(text) || text.contains("://") {
        return false;
    }
    let bytes = text.as_bytes();
    let drive = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/');
    if drive {
        return true;
    }
    // A scheme is a letter, then letters, digits, `+`, `-` or `.`, then a colon before
    // any folder separator.
    let mut chars = text.chars();
    if chars.next().is_some_and(|c| c.is_ascii_alphabetic()) {
        for c in chars {
            match c {
                ':' => return false,
                c if c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.') => {}
                _ => break,
            }
        }
    }
    true
}

fn moved(value: u32, by: i32, range: std::ops::RangeInclusive<u32>) -> u32 {
    value
        .saturating_add_signed(by)
        .clamp(*range.start(), *range.end())
}

impl Settings {
    /// The settings of `config`; a value that does not read is its default.
    pub fn read(config: &Config) -> Settings {
        let d = Settings::default();
        let Some(t) = config.extra.get(TABLE).and_then(|t| t.as_table()) else {
            return d;
        };
        let number = |key: &str, default: u32, range: std::ops::RangeInclusive<u32>| {
            t.get(key)
                .and_then(|v| v.as_integer())
                .map_or(default, |n| {
                    n.clamp((*range.start()).into(), (*range.end()).into()) as u32
                })
        };
        Settings {
            choice: t
                .get("effect")
                .and_then(|v| v.as_str())
                .map_or(d.choice, Choice::parse),
            video: t
                .get("video")
                .and_then(|v| v.as_str())
                .map(PathBuf::from)
                .filter(|path| is_local_path(path)),
            fps: number("fps", d.fps, FPS),
            panels: number("panels", d.panels, PANELS),
            pause_unfocused: t
                .get("pause_unfocused")
                .and_then(|v| v.as_bool())
                .unwrap_or(d.pause_unfocused),
        }
    }

    /// `edit` applied to `config`; the table's other keys stay.
    pub fn apply(config: &mut Config, edit: &Edit) {
        let mut s = Settings::read(config);
        match *edit {
            Edit::Choice(choice) => s.choice = choice,
            Edit::Video(ref file) => {
                if is_local_path(file) {
                    s.choice = Choice::Video;
                    s.video = Some(file.clone());
                }
            }
            Edit::Fps(by) => s.fps = moved(s.fps, by, FPS),
            Edit::Panels(by) => s.panels = moved(s.panels, by, PANELS),
            Edit::PauseUnfocused(on) => s.pause_unfocused = on,
        }
        let table = config
            .extra
            .entry(TABLE)
            .or_insert_with(|| toml::Value::Table(toml::Table::new()));
        if !table.is_table() {
            *table = toml::Value::Table(toml::Table::new());
        }
        let Some(t) = table.as_table_mut() else {
            return;
        };
        t.insert("effect".into(), s.choice.name().into());
        if let Some(video) = &s.video {
            t.insert("video".into(), video.to_string_lossy().into_owned().into());
        }
        t.insert("fps".into(), i64::from(s.fps).into());
        t.insert("panels".into(), i64::from(s.panels).into());
        t.insert("pause_unfocused".into(), s.pause_unfocused.into());
    }
}

/// What the Themes page shows of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    pub settings: Settings,
    pub status: super::Status,
}

impl View {
    /// `None` where the page offers nothing of it: it is Windows' only, macOS's trial
    /// (`PHOECORD_MAC_TRY=backdrop`) is set in `config.toml`.
    pub fn read(config: &std::path::Path) -> Option<View> {
        cfg!(windows).then(|| View {
            settings: Config::load(config)
                .map_or_else(|_| Settings::default(), |c| Settings::read(&c)),
            status: super::status(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(text: &str) -> Config {
        toml::from_str(text).unwrap()
    }

    #[test]
    fn every_choice_is_read_back_as_it_was_written() {
        let mut c = config("[background_effect]\nnote = \"mine\"\n");
        for choice in Choice::all() {
            Settings::apply(&mut c, &Edit::Choice(choice));
            assert_eq!(Settings::read(&c).choice, choice);
        }
        assert_eq!(c.extra[TABLE]["note"].as_str(), Some("mine"));
    }

    #[test]
    fn a_picked_video_is_the_choice_and_its_path_stays() {
        let mut c = config("");
        let file = PathBuf::from(r"C:\Videos\a b.mp4");
        Settings::apply(&mut c, &Edit::Video(file.clone()));
        let s = Settings::read(&c);
        assert_eq!((s.choice, s.video), (Choice::Video, Some(file.clone())));
        Settings::apply(&mut c, &Edit::Choice(Choice::Off));
        let s = Settings::read(&c);
        assert_eq!((s.choice, s.video), (Choice::Off, Some(file)));
    }

    /// A video is a local file only: a URL or another computer's share in `config.toml`
    /// (or handed in as an edit) is not kept, and does not become the choice.
    #[test]
    fn a_video_that_is_no_local_file_is_not_kept() {
        for bad in [
            "https://example.com/a.mp4",
            "smb://server/share/a.mp4",
            "file:///C:/a.mp4",
            r"\\server\share\a.mp4",
            "//server/share/a.mp4",
            r"\\?\UNC\server\share\a.mp4",
        ] {
            assert!(!is_local_path(Path::new(bad)), "{bad}");
            let text = format!(
                "[background_effect]\neffect = \"video\"\nvideo = '{}'\n",
                bad.replace('\\', "\\\\")
            );
            assert_eq!(Settings::read(&config(&text)).video, None, "{bad}");
            let mut c = config("");
            Settings::apply(&mut c, &Edit::Video(PathBuf::from(bad)));
            assert_eq!(Settings::read(&c).video, None, "{bad}");
            assert_ne!(Settings::read(&c).choice, Choice::Video, "{bad}");
        }
        for good in [r"C:\Videos\a.mp4", "/home/a/a.mp4", "videos/a.mp4"] {
            assert!(is_local_path(Path::new(good)), "{good}");
        }
    }

    #[test]
    fn values_stay_in_their_range() {
        let mut c = config("[background_effect]\nfps = 900\npanels = -4\neffect = \"lava\"\n");
        let s = Settings::read(&c);
        assert_eq!((s.fps, s.panels, s.choice), (60, 20, Choice::Theme));
        Settings::apply(&mut c, &Edit::Fps(FPS_STEP));
        Settings::apply(&mut c, &Edit::Panels(-PANELS_STEP));
        assert_eq!(Settings::read(&c).fps, 60);
        assert_eq!(Settings::read(&c).panels, 20);
        assert_eq!(Settings::read(&config("")), Settings::default());
        assert_eq!(Settings::default().choice, Choice::Theme);
    }
}
