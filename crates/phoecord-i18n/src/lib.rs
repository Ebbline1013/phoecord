//! Localization for PhoeCord: Fluent bundles embedded in the binary.
//!
//! Lookup order for a key: requested language, then English, then the key itself
//! (a missing key is logged once). A message that fails to format is logged and
//! the English one is shown instead. `scripts/check_i18n.py` keeps translations
//! in sync. Arguments are bidi-isolated (FSI … PDI) in the formatted text, so a
//! caller comparing or reusing a formatted message sees those invisible marks
//! around every substituted value.

use std::collections::HashSet;
use std::sync::Mutex;

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource};
use unic_langid::LanguageIdentifier;

pub use fluent_bundle::FluentArgs as Args;

const EN: &str = include_str!("../i18n/en/main.ftl");
const RU: &str = include_str!("../i18n/ru/main.ftl");
const PL: &str = include_str!("../i18n/pl/main.ftl");
const ES: &str = include_str!("../i18n/es/main.ftl");
const TR: &str = include_str!("../i18n/tr/main.ftl");
const ID: &str = include_str!("../i18n/id/main.ftl");
const AR: &str = include_str!("../i18n/ar/main.ftl");
const JA: &str = include_str!("../i18n/ja/main.ftl");

type Bundle = FluentBundle<FluentResource>;

/// Languages with a translation. English is the source and the fallback.
pub const SUPPORTED: &[&str] = &["en", "ru", "pl", "es", "tr", "id", "ar", "ja"];

/// Detects the OS language and returns a supported code (one of [`SUPPORTED`]), or `None`
/// when the OS language is unknown or has no translation.
pub fn detect_os_language() -> Option<String> {
    sys_locale::get_locale().and_then(|tag| normalize(&tag))
}

/// Maps a BCP 47 / POSIX tag (`ru-RU`, `ru_RU.UTF-8`, `RU`) to a supported code.
/// Surrounding space is ignored, the old ISO code `in` counts as Indonesian
/// (`id`), and a tag the parser rejects (`es-ES_tradnl`) still counts by its
/// first subtag. `C` and `POSIX` locales are not a language: `None`.
pub fn normalize(tag: &str) -> Option<String> {
    let tag = tag.trim().split(['.', '@']).next()?.replace('_', "-");
    let lang = match tag.parse::<LanguageIdentifier>() {
        Ok(id) => id.language.as_str().to_string(),
        Err(_) => tag.split('-').next()?.to_ascii_lowercase(),
    };
    let lang = if lang == "in" { "id" } else { &lang };
    SUPPORTED.contains(&lang).then(|| lang.to_string())
}

/// Whether `line` is a yes, in every language PhoeCord speaks: the full word and
/// its usual one-letter form (`y`, `д`, `t` for Polish `tak`, `s`, `e`, `ن`).
/// Anything else, including an empty line, is a no.
pub fn is_yes(line: &str) -> bool {
    // Full-width Latin (a Japanese IME left on) counts as its half-width form,
    // and a trailing full stop does not turn a yes into a no.
    let folded: String = line
        .trim()
        .trim_end_matches(['。', '.', '!', '！'])
        .chars()
        .map(|c| match c {
            '！'..='～' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
            _ => c,
        })
        .collect();
    matches!(
        folded.trim().to_lowercase().as_str(),
        "y" | "yes"
            | "д"
            | "да"
            | "t"
            | "tak"
            | "sí"
            | "si"
            | "s"
            | "evet"
            | "e"
            | "ya"
            | "iya"
            | "نعم"
            | "ن"
            | "はい"
            | "うん"
    )
}

/// Where the language in effect came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The `--lang` flag.
    Flag,
    /// `language` in `config.toml`.
    Config,
    /// The operating system language.
    Os,
    /// Nothing usable was set: English.
    Default,
}

impl Source {
    /// Stable id, also the suffix of the `lang-source-*` messages.
    pub fn id(self) -> &'static str {
        match self {
            Source::Flag => "flag",
            Source::Config => "config",
            Source::Os => "os",
            Source::Default => "default",
        }
    }
}

/// The result of [`resolve_language`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub lang: String,
    pub source: Source,
    /// One line per value that was set but unusable and skipped.
    pub warnings: Vec<String>,
}

/// Picks the language: `--lang` flag, then `language` in the config, then the OS language
/// (`os`, see [`detect_os_language`]), then `en`. An unsupported or malformed flag or
/// config value is skipped with a warning and the next source decides.
pub fn resolve_language(flag: Option<&str>, config: Option<&str>, os: Option<&str>) -> Resolved {
    let mut warnings = Vec::new();
    for (value, source, name) in [
        (flag, Source::Flag, "--lang"),
        (config, Source::Config, "config.toml `language`"),
    ] {
        let Some(v) = value else { continue };
        match normalize(v) {
            Some(lang) => {
                return Resolved {
                    lang,
                    source,
                    warnings,
                };
            }
            None => warnings.push(format!(
                "{name}: unsupported language {v:?} (supported: {}); ignored",
                SUPPORTED.join(", ")
            )),
        }
    }
    match os.and_then(normalize) {
        Some(lang) => Resolved {
            lang,
            source: Source::Os,
            warnings,
        },
        None => Resolved {
            lang: "en".into(),
            source: Source::Default,
            warnings,
        },
    }
}

pub struct Localizer {
    lang: String,
    primary: Option<Bundle>,
    english: Bundle,
    reported: Mutex<HashSet<String>>,
}

impl Localizer {
    /// `lang` is a language tag such as `ru` or `ru-RU`; an unknown one means English.
    pub fn new(lang: &str) -> Self {
        let code = normalize(lang).unwrap_or_else(|| "en".to_string());
        let primary = (code != "en").then(|| bundle(&code, source(&code)));
        Self {
            lang: code,
            primary,
            english: bundle("en", EN),
            reported: Mutex::new(HashSet::new()),
        }
    }

    /// The language in effect (one of [`SUPPORTED`]).
    pub fn language(&self) -> &str {
        &self.lang
    }

    pub fn t(&self, key: &str) -> String {
        self.lookup(key, None)
    }

    pub fn t_args(&self, key: &str, args: &FluentArgs) -> String {
        self.lookup(key, Some(args))
    }

    /// Whether `key` exists in the language in effect or English, arguments or not.
    pub fn has(&self, key: &str) -> bool {
        self.primary
            .iter()
            .chain(std::iter::once(&self.english))
            .any(|b| b.get_message(key).and_then(|m| m.value()).is_some())
    }

    /// The message for `key` in the language in effect or English, or `None` when neither has it
    /// (no warning is logged for a missing key: the caller has its own fallback; a message that
    /// fails to format is logged once and counts as missing, so English is tried next).
    pub fn try_t(&self, key: &str) -> Option<String> {
        self.primary
            .iter()
            .chain(std::iter::once(&self.english))
            .find_map(|b| format(b, key, None, &self.reported))
    }

    fn lookup(&self, key: &str, args: Option<&FluentArgs>) -> String {
        for b in self.primary.iter().chain(std::iter::once(&self.english)) {
            if let Some(text) = format(b, key, args, &self.reported) {
                return text;
            }
        }
        // English has the message but it would not format (already logged in
        // `format`): show it as it formats, placeholders and all, rather than
        // the raw key.
        if let Some(pattern) = self.english.get_message(key).and_then(|m| m.value()) {
            let mut errors = vec![];
            return self
                .english
                .format_pattern(pattern, args, &mut errors)
                .into_owned();
        }
        let first = self
            .reported
            .lock()
            .map(|mut set| set.insert(key.to_string()))
            .unwrap_or(false);
        if first {
            tracing::warn!(key, lang = %self.lang, "missing translation key");
        }
        key.to_string()
    }
}

fn source(code: &str) -> &'static str {
    match code {
        "ru" => RU,
        "pl" => PL,
        "es" => ES,
        "tr" => TR,
        "id" => ID,
        "ar" => AR,
        "ja" => JA,
        _ => EN,
    }
}

fn bundle(code: &str, ftl: &str) -> Bundle {
    let id: LanguageIdentifier = code.parse().expect("built-in language code is valid");
    // On a syntax error keep the messages that did parse; the test below
    // asserts the built-in files parse cleanly, so this is only a safety net.
    let res = FluentResource::try_new(ftl.to_string()).unwrap_or_else(|(res, errors)| {
        tracing::warn!(lang = code, ?errors, "translation file does not parse");
        res
    });
    let mut b = FluentBundle::new_concurrent(vec![id]);
    // Isolate every placeable (FSI … PDI): an argument from outside — a theme
    // name, a path — must not reorder the words around it in a right-to-left
    // UI (or be reordered by them), which could make a message say the
    // opposite of what it says. The marks are invisible; text without a
    // placeable is unchanged.
    b.set_use_isolating(true);
    b.add_resource_overriding(res);
    b
}

/// The message `key` of `b`, or `None` when `b` has no such message or it
/// fails to format (a missing `{ $variable }`, a bad selector): the failure
/// is logged once per key (a settings page redraws every frame, and the same
/// failure must not flood the log) and the caller falls back to English.
fn format(
    b: &Bundle,
    key: &str,
    args: Option<&FluentArgs>,
    reported: &Mutex<HashSet<String>>,
) -> Option<String> {
    let pattern = b.get_message(key)?.value()?;
    let mut errors = vec![];
    let text = b.format_pattern(pattern, args, &mut errors);
    if errors.is_empty() {
        Some(text.into_owned())
    } else {
        let first = reported
            .lock()
            .map(|mut set| set.insert(format!("{key}\0format")))
            .unwrap_or(false);
        if first {
            tracing::warn!(key, ?errors, "translation does not format; falling back");
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(name: &str) -> FluentArgs<'static> {
        let mut a = FluentArgs::new();
        a.set("name", name.to_string());
        a
    }

    /// A localizer over test-only strings, so the lookup tests do not depend
    /// on real messages staying in the `.ftl` files. `ftl` is the primary
    /// language's text; English is always [`EN_FIXTURE`].
    fn fixture(lang: &str, ftl: &str) -> Localizer {
        Localizer {
            lang: lang.to_string(),
            primary: (lang != "en").then(|| bundle(lang, ftl)),
            english: bundle("en", EN_FIXTURE),
            reported: Mutex::new(HashSet::new()),
        }
    }

    const EN_FIXTURE: &str = "\
stopped = Stopped.
greeting = Hello, { $name }!
";

    #[test]
    fn lookup_in_both_languages() {
        assert_eq!(fixture("en", "").t("stopped"), "Stopped.");
        assert_eq!(
            fixture("ru", "stopped = Остановлено.").t("stopped"),
            "Остановлено."
        );
    }

    #[test]
    fn arguments_are_substituted() {
        // Every placeable is wrapped in FSI (U+2068) … PDI (U+2069), so an
        // argument cannot reorder the message around it (see `bundle`).
        assert_eq!(
            fixture("en", "").t_args("greeting", &args("Spoof")),
            "Hello, \u{2068}Spoof\u{2069}!"
        );
        assert_eq!(
            fixture("ru", "greeting = Привет, { $name }!").t_args("greeting", &args("Spoof")),
            "Привет, \u{2068}Spoof\u{2069}!"
        );
    }

    #[test]
    fn an_argument_cannot_reorder_an_arabic_message() {
        // A theme name or path from outside, in either direction, stays one
        // isolated run inside the Arabic sentence instead of dragging the
        // words after it to the other side.
        let l = fixture("ar", "greeting = مرحبا، { $name }!");
        for name in ["Spoof", "خدعة", "a مرحبا b"] {
            assert_eq!(
                l.t_args("greeting", &args(name)),
                format!("مرحبا، \u{2068}{name}\u{2069}!")
            );
        }
        // No placeable, no marks: plain text is byte for byte what it was.
        assert_eq!(fixture("ar", "stopped = توقف.").t("stopped"), "توقف.");
    }

    #[test]
    fn missing_key_returns_the_key() {
        let l = Localizer::new("ru");
        assert_eq!(l.t("no-such-key"), "no-such-key");
        assert_eq!(l.t("no-such-key"), "no-such-key"); // second call is silent
        assert_eq!(l.reported.lock().unwrap().len(), 1);
    }

    #[test]
    fn russian_falls_back_to_english() {
        // The English fixture has the key, the `ru` bundle does not.
        let l = fixture("ru", "other = x");
        assert_eq!(l.t("stopped"), "Stopped.");
    }

    #[test]
    fn a_message_that_does_not_format_falls_back_to_english() {
        // The `ru` message wants a variable the caller did not pass: the
        // English one (which formats) is shown, not the raw key.
        let l = fixture("ru", "stopped = Остановлено: { $why }");
        assert_eq!(l.t("stopped"), "Stopped.");
        // The failure is logged once, however often the message is drawn.
        assert_eq!(l.t("stopped"), "Stopped.");
        assert_eq!(l.reported.lock().unwrap().len(), 1);
        // English itself does not format: it is shown as it formats,
        // placeholder and all, still not the raw key.
        let l = fixture("en", "");
        assert_eq!(l.t("greeting"), "Hello, \u{2068}{$name}\u{2069}!");
    }

    #[test]
    fn unknown_language_is_english() {
        for tag in ["xx", "", "tlh-KX", "not a tag"] {
            let l = Localizer::new(tag);
            assert_eq!(l.language(), "en");
            assert_eq!(
                l.t("cmd-stop"),
                "Stop the running PhoeCord processes of this install"
            );
        }
    }

    #[test]
    fn region_and_posix_tags_normalize() {
        assert_eq!(Localizer::new("ru-RU").language(), "ru");
        assert_eq!(Localizer::new("ru_RU.UTF-8").language(), "ru");
        assert_eq!(Localizer::new("tr_TR.UTF-8").language(), "tr");
        assert_eq!(Localizer::new("id-ID").language(), "id");
        assert_eq!(Localizer::new("id_ID.UTF-8").language(), "id");
        assert_eq!(Localizer::new("ar-SA").language(), "ar");
        assert_eq!(Localizer::new("ar_EG.UTF-8").language(), "ar");
        assert_eq!(Localizer::new("ja-JP").language(), "ja");
        assert_eq!(Localizer::new("ja_JP.UTF-8").language(), "ja");
        assert_eq!(normalize("de-DE"), None);
        // Old ISO code for Indonesian, stray space, a tag the parser rejects,
        // and locales that are not a language at all.
        assert_eq!(normalize("in-ID").as_deref(), Some("id"));
        assert_eq!(normalize("in_ID.UTF-8").as_deref(), Some("id"));
        assert_eq!(normalize(" ja ").as_deref(), Some("ja"));
        assert_eq!(normalize("es-ES_tradnl").as_deref(), Some("es"));
        assert_eq!(normalize("es-419").as_deref(), Some("es"));
        assert_eq!(normalize("EN-us").as_deref(), Some("en"));
        for tag in ["C", "C.UTF-8", "POSIX", "und", "zh-Hans-CN", "pt-BR", ""] {
            assert_eq!(normalize(tag), None, "{tag}");
        }
    }

    #[test]
    fn install_steps_take_their_plural_form() {
        // The count reaches this message as a number, so the selector sees a
        // plural category, not the digits as text.
        let steps = |lang: &str, count: usize| {
            let mut a = FluentArgs::new();
            a.set("count", count);
            Localizer::new(lang).t_args("cli-setup-steps", &a)
        };
        assert!(steps("en", 1).contains("1\u{2069} new install step recorded"));
        assert!(steps("en", 2).contains("2\u{2069} new install steps recorded"));
        assert!(steps("es", 1).contains("paso nuevo"));
        assert!(steps("es", 2).contains("pasos nuevos"));
        assert!(steps("pl", 1).contains("nowy krok"));
        assert!(steps("pl", 3).contains("nowe kroki"));
        assert!(steps("pl", 5).contains("nowych kroków"));
    }

    #[test]
    fn every_language_has_the_command_help() {
        for lang in SUPPORTED {
            let text = Localizer::new(lang).t("cmd-stop");
            assert!(!text.is_empty() && text != "cmd-stop", "{lang}: {text}");
        }
    }

    /// Arabic has all six plural categories. CLDR takes 3 to 99 by the last two digits, but
    /// intl_pluralrules 7.0.2 by the whole number: from 103 on it answers `other`, not tested here.
    #[test]
    fn arabic_counts_take_their_plural_form() {
        let l = fixture(
            "ar",
            "\
more =
    { $count ->
        [zero] لا إشعارات أخرى
        [one] إشعار واحد آخر
        [two] إشعاران آخران
        [few] { $count } إشعارات أخرى
        [many] { $count } إشعارًا آخر
       *[other] { $count } إشعار آخر
    }
",
        );
        let more = |count: usize| {
            let mut a = FluentArgs::new();
            a.set("count", count);
            l.t_args("more", &a)
        };
        assert_eq!(more(0), "لا إشعارات أخرى");
        assert_eq!(more(1), "إشعار واحد آخر");
        assert_eq!(more(2), "إشعاران آخران");
        for few in [3, 10] {
            assert_eq!(more(few), format!("\u{2068}{few}\u{2069} إشعارات أخرى"));
        }
        for many in [11, 99] {
            assert_eq!(more(many), format!("\u{2068}{many}\u{2069} إشعارًا آخر"));
        }
        for other in [100, 102] {
            assert_eq!(more(other), format!("\u{2068}{other}\u{2069} إشعار آخر"));
        }
    }

    #[test]
    fn yes_in_every_language() {
        for yes in [
            "y",
            "yes",
            "Y",
            " Yes ",
            "ｙｅｓ",
            "Ｙ",
            "はい。",
            "yes!",
            "д",
            "да",
            "ДА",
            "t",
            "tak",
            "T",
            "Tak",
            "sí",
            "si",
            "s",
            "evet",
            "e",
            "ya",
            "iya",
            "نعم",
            "ن",
            "はい",
            "うん",
        ] {
            assert!(is_yes(yes), "{yes:?}");
        }
        for no in [
            "",
            " ",
            "n",
            "no",
            "нет",
            "nie",
            "hayır",
            "tidak",
            "لا",
            "いいえ",
        ] {
            assert!(!is_yes(no), "{no:?}");
        }
    }

    #[test]
    fn resolution_order() {
        let r = resolve_language;
        let x = r(Some("ru"), Some("en"), Some("en"));
        assert_eq!((x.lang.as_str(), x.source), ("ru", Source::Flag));
        let x = r(None, Some("ru"), Some("en"));
        assert_eq!((x.lang.as_str(), x.source), ("ru", Source::Config));
        let x = r(None, None, Some("ru-RU"));
        assert_eq!((x.lang.as_str(), x.source), ("ru", Source::Os));
        let x = r(None, None, None);
        assert_eq!((x.lang.as_str(), x.source), ("en", Source::Default));
        assert!(x.warnings.is_empty());
    }

    #[test]
    fn bad_values_fall_through_with_a_warning() {
        let x = resolve_language(Some("de"), Some("ru"), None);
        assert_eq!((x.lang.as_str(), x.source), ("ru", Source::Config));
        assert_eq!(x.warnings.len(), 1);
        let x = resolve_language(Some("??"), Some("fr"), Some("ru"));
        assert_eq!((x.lang.as_str(), x.source), ("ru", Source::Os));
        assert_eq!(x.warnings.len(), 2);
        let x = resolve_language(Some("de"), None, Some("de"));
        assert_eq!((x.lang.as_str(), x.source), ("en", Source::Default));
        assert_eq!(x.warnings.len(), 1);
    }

    /// The message ids of an `.ftl` text: a line that starts with an id and
    /// an `=`. Continuation lines are indented, comments start with `#`.
    fn keys(ftl: &str) -> std::collections::BTreeSet<&str> {
        ftl.lines()
            .filter_map(|line| {
                let id: &str = line
                    .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
                    .next()?;
                let rest = line[id.len()..].trim_start();
                (!id.is_empty() && rest.starts_with('=')).then_some(id)
            })
            .collect()
    }

    #[test]
    fn every_translation_parses_and_has_the_english_keys() {
        let english = keys(EN);
        assert!(english.len() > 100, "only {} keys found", english.len());
        for lang in SUPPORTED {
            let ftl = source(lang);
            if let Err((_, errors)) = FluentResource::try_new(ftl.to_string()) {
                panic!("{lang}/main.ftl does not parse: {errors:?}");
            }
            assert_eq!(keys(ftl), english, "{lang} key set differs from en");
        }
    }
}
