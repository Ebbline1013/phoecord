//! Localized strings for the window: `gui-*` messages in `phoecord-i18n` (English source,
//! the other languages translated). The language follows `language` in `config.toml`, else the OS.

use phoecord_i18n::{Localizer, resolve_language};

/// The languages of the list in Settings and on the first screens, each in its own name.
pub const LANGUAGES: &[(&str, &str)] = &[
    ("en", "English"),
    ("ru", "Русский"),
    ("pl", "Polski"),
    ("es", "Español"),
    ("tr", "Türkçe"),
    ("id", "Bahasa Indonesia"),
    ("ja", "日本語"),
];

/// Languages the window cannot draw yet: its font has no glyphs for them and egui does not join
/// Arabic letters, so they would show as squares. The window uses English for them; the rest of
/// PhoeCord (the CLI, the pages inside Discord) keeps the language. Japanese is drawn with the
/// operating system's Japanese font, and only while a usable one is installed: on a system
/// without one the window shows English for Japanese too, instead of squares.
const NOT_DRAWN: &[&str] = &["ar"];

fn drawn(lang: String) -> String {
    // The font is only looked for when Japanese is the language in question; every other
    // start leaves the file alone (see `theme::japanese_font_available`).
    let japanese_font = lang != "ja" || crate::theme::japanese_font_available();
    drawn_with(lang, japanese_font)
}

fn drawn_with(lang: String, japanese_font: bool) -> String {
    if NOT_DRAWN.contains(&lang.as_str()) || (lang == "ja" && !japanese_font) {
        "en".to_string()
    } else {
        lang
    }
}

/// The entries of the language list: "System" (nothing saved, the OS language), then
/// [`LANGUAGES`]. "System" names the language it stands for, so that it can be told apart.
pub fn language_options(tr: &Tr) -> Vec<(Option<&'static str>, String)> {
    // Asked once: the list is drawn every frame.
    static SYSTEM: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let system = SYSTEM.get_or_init(|| {
        let os = phoecord_i18n::detect_os_language();
        drawn(resolve_language(None, None, os.as_deref()).lang)
    });
    // The same guard as the list entries below: on a Japanese OS whose
    // Japanese font is not in the window yet, the system entry must not be
    // the one place that still draws squares.
    let name = if system == "ja" && !crate::theme::japanese_font_ready() {
        "Japanese"
    } else {
        LANGUAGES
            .iter()
            .find(|&&(code, _)| code == system)
            .map_or(system.as_str(), |&(_, name)| name)
    };
    // The parentheses are the translation's, not assembled here: Japanese takes
    // full-width ones with no space (システム（日本語）).
    let mut out = vec![(None, tr.f("gui-settings-lang-system", &[("name", name)]))];
    out.extend(LANGUAGES.iter().map(|&(c, n)| {
        // Until the Japanese system font is loaded (Japanese picked, or a Japanese OS) its
        // own name would draw as squares, and reading the font just to label this list is
        // what the lazy loading avoids; English names it until then.
        let name = if c == "ja" && !crate::theme::japanese_font_ready() {
            "Japanese"
        } else {
            n
        };
        (Some(c), name.to_string())
    }));
    out
}

/// The entry of [`language_options`] that `language` in the config stands for; "System" for a
/// value that is not in the list.
pub fn language_index(setting: Option<&str>) -> usize {
    setting
        .and_then(|s| LANGUAGES.iter().position(|&(code, _)| code == s))
        .map_or(0, |i| i + 1)
}

/// The window's strings in one language.
pub struct Tr {
    l: Localizer,
}

impl Tr {
    /// `setting`: `language` from the config (`None`: the OS language).
    pub fn new(setting: Option<&str>) -> Tr {
        let os = phoecord_i18n::detect_os_language();
        let r = resolve_language(None, setting, os.as_deref());
        let lang = drawn(r.lang);
        if lang == "ja" {
            // Picked after the start (or the OS language on a window that started before
            // the font was in): put the system font into the window now.
            crate::theme::ensure_japanese_font();
        }
        Tr {
            l: Localizer::new(&lang),
        }
    }

    pub fn lang(&self) -> &str {
        self.l.language()
    }

    pub fn t(&self, key: &str) -> String {
        self.l.t(key)
    }

    /// A message with `{ $name }` variables.
    pub fn f(&self, key: &str, vars: &[(&str, &str)]) -> String {
        let mut a = phoecord_i18n::Args::new();
        for (k, v) in vars {
            a.set(*k, v.to_string());
        }
        self.l.t_args(key, &a)
    }

    #[cfg(test)]
    pub fn has(&self, key: &str) -> bool {
        self.l.has(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_include_indonesian() {
        assert!(LANGUAGES.contains(&("id", "Bahasa Indonesia")));
    }

    #[test]
    fn japanese_without_a_japanese_font_falls_back_to_english() {
        assert_eq!(drawn_with("ja".to_string(), false), "en");
        assert_eq!(drawn_with("ja".to_string(), true), "ja");
        assert_eq!(drawn_with("ar".to_string(), true), "en");
        assert_eq!(drawn_with("es".to_string(), false), "es");
    }

    #[test]
    fn the_system_entry_is_written_the_japanese_way() {
        // Straight from the localizer, not `Tr::new`: without a Japanese system font the
        // window falls back to English (see `drawn`), and this is about the Japanese
        // wording itself, which must hold on a fontless CI runner too.
        let tr = Tr {
            l: Localizer::new("ja"),
        };
        let label = tr.f("gui-settings-lang-system", &[("name", "日本語")]);
        let label: String = label
            .chars()
            .filter(|c| !matches!(c, '\u{2068}' | '\u{2069}'))
            .collect();
        assert_eq!(label, "システム（日本語）");
    }

    #[test]
    fn languages_include_japanese() {
        assert!(LANGUAGES.contains(&("ja", "日本語")));
    }

    #[test]
    fn the_list_has_system_first_and_every_language_once() {
        let opts = language_options(&Tr::new(Some("es")));
        assert_eq!(opts[0].0, None);
        assert!(opts[0].1.starts_with("Sistema ("), "{}", opts[0].1);
        let mut codes: Vec<_> = opts[1..].iter().filter_map(|o| o.0).collect();
        codes.sort();
        let mut all: Vec<_> = phoecord_i18n::SUPPORTED
            .iter()
            .copied()
            .filter(|c| !NOT_DRAWN.contains(c))
            .collect();
        all.sort();
        assert_eq!(codes, all);
        assert!(opts.iter().all(|o| !o.1.is_empty()));
    }

    #[test]
    fn the_list_shows_the_saved_choice() {
        let opts = language_options(&Tr::new(None));
        for &code in phoecord_i18n::SUPPORTED {
            let shown = if NOT_DRAWN.contains(&code) {
                None
            } else {
                Some(code)
            };
            assert_eq!(opts[language_index(Some(code))].0, shown);
        }
        assert_eq!(opts[language_index(None)].0, None);
        assert_eq!(opts[language_index(Some("xx"))].0, None);
    }

    /// Every `"gui-…"` literal in the window's sources.
    fn requested_keys() -> Vec<String> {
        let mut keys = Vec::new();
        // Every source of the crate: a key asked for from a file left off
        // this list (the cards, the splash, the backend) was never checked
        // and could ship as its own key name.
        for src in [
            include_str!("app.rs"),
            include_str!("backdrop.rs"),
            include_str!("backend.rs"),
            include_str!("dialogs.rs"),
            include_str!("discord_build.rs"),
            include_str!("main.rs"),
            include_str!("motion.rs"),
            include_str!("onboarding.rs"),
            include_str!("pds/color.rs"),
            include_str!("pds/css_template.rs"),
            include_str!("pds/cssgen.rs"),
            include_str!("pds/model.rs"),
            include_str!("pds/phoecord_theme.rs"),
            include_str!("pds/presets.rs"),
            include_str!("portable_ui.rs"),
            include_str!("sound.rs"),
            include_str!("splash.rs"),
            include_str!("tabs/discord_build.rs"),
            include_str!("tabs/install.rs"),
            include_str!("tabs/logs.rs"),
            include_str!("tabs/phoecord_themes.rs"),
            include_str!("tabs/profiles.rs"),
            include_str!("tabs/settings.rs"),
            include_str!("tabs/theme_link.rs"),
            include_str!("tabs/theme_preview.rs"),
            include_str!("tabs/themes.rs"),
            include_str!("terms.rs"),
            include_str!("theme.rs"),
            include_str!("update.rs"),
            include_str!("update_splash.rs"),
            include_str!("widgets.rs"),
            include_str!("window.rs"),
        ] {
            for part in src.split('"').skip(1).step_by(2) {
                if part.starts_with("gui-")
                    && !part.ends_with('-')
                    && part
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
                {
                    keys.push(part.to_string());
                }
            }
        }
        for k in [
            "gui-err-shortcut",
            "gui-err-discord-autostart",
            "gui-err-generic",
        ] {
            keys.push(k.to_string());
            keys.push(format!("{k}-title"));
        }
        // Keys built with `format!`: the preset names and the release names.
        for p in crate::pds::presets::PRESETS {
            keys.push(format!("gui-theme-preset-{}", p.key));
        }
        for r in [
            phoecord_installer::phoenix_release::PhoenixRelease::Stable,
            phoecord_installer::phoenix_release::PhoenixRelease::Canary,
        ] {
            keys.push(format!("gui-dbuild-channel-{}", r.name()));
        }
        keys.sort();
        keys.dedup();
        keys
    }

    /// The messages of a `.ftl` file: each key with the `$variables` its
    /// value names. Enough of Fluent for this test: `key = value`, indented
    /// lines continue the value, anything else ends it.
    fn messages(ftl: &str) -> Vec<(String, Vec<String>)> {
        fn variables(text: &str, vars: &mut Vec<String>) {
            let mut rest = text;
            while let Some(at) = rest.find('$') {
                rest = &rest[at + 1..];
                let name: String = rest
                    .chars()
                    .take_while(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '_')
                    .collect();
                if !name.is_empty() && !vars.contains(&name) {
                    vars.push(name);
                }
            }
        }
        let mut out: Vec<(String, Vec<String>)> = Vec::new();
        for line in ftl.lines() {
            if line.starts_with([' ', '\t']) {
                if let Some((_, vars)) = out.last_mut() {
                    variables(line, vars);
                }
                continue;
            }
            match line.split_once('=') {
                Some((key, value))
                    if !key.trim().is_empty()
                        && key
                            .trim()
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') =>
                {
                    let mut vars = Vec::new();
                    variables(value, &mut vars);
                    out.push((key.trim().to_string(), vars));
                }
                // A comment or blank line: continuations after it belong to
                // no message, not to the one before it.
                _ => out.push((String::new(), Vec::new())),
            }
        }
        out.retain(|(key, _)| !key.is_empty());
        out
    }

    #[test]
    fn every_key_exists_in_english_and_russian() {
        let en = Tr::new(Some("en"));
        let ru = Tr::new(Some("ru"));
        let english = messages(include_str!("../../phoecord-i18n/i18n/en/main.ftl"));
        let russian = messages(include_str!("../../phoecord-i18n/i18n/ru/main.ftl"));
        let keys = requested_keys();
        assert!(keys.len() > 100);
        for k in keys {
            assert!(en.has(&k), "missing in en: {k}");
            // Russian falls back to English, so its own file has to name
            // the key; the rendered comparison below then has to differ.
            assert!(
                russian.iter().any(|(key, _)| key == &k),
                "missing in ru: {k}"
            );
            // Product, channel and theme-preset names stay as they are in
            // every language (all eight files name the channels Stable and
            // Canary, and the presets Amber Noir and the rest), so they
            // read the same in Russian as in English by design.
            if [
                "gui-client-phoenix",
                "gui-dbuild-channel-stable",
                "gui-dbuild-channel-canary",
            ]
            .contains(&k.as_str())
                || k.starts_with("gui-theme-preset-")
            {
                continue;
            }
            // A message with variables only formats with them supplied:
            // without, both languages fall back to the English pattern and
            // read as untranslated. Each variable gets its own name as its
            // value, so a translation that only reorders them still differs.
            let vars = english
                .iter()
                .find(|(key, _)| key == &k)
                .map_or(&[][..], |(_, vars)| vars);
            let args: Vec<(&str, &str)> = vars.iter().map(|v| (v.as_str(), v.as_str())).collect();
            assert_ne!(ru.f(&k, &args), en.f(&k, &args), "not translated: {k}");
        }
    }
}
