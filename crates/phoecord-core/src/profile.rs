//! Profiles: a second (third, ...) Discord Phoenix beside the first, each with its own account.
//!
//! ```text
//! <PhoeCord data>\profiles\<name>\config.toml   PHOECORD_CONFIG
//! <PhoeCord data>\profiles\<name>\              PHOECORD_DATA
//! <PhoeCord data>\profiles\<name>\phoenix\{local,roaming}
//!                                               LIBDISCORD_DATA_DIR / LIBDISCORD_ROAMING_DIR
//! ```
//!
//! The client keeps its single-instance lock in its data folder, so a client with folders of its
//! own runs beside the others and needs no hook. `phoecord launch --profile <name>` puts
//! [`env_vars`] into its own environment, which the client and every restart of it inherit. What
//! would otherwise be shared by all profiles is told apart by [`current`]: the loader's pipe, the
//! taskbar identity and the proxy certificate (which stays the main one).
//!
//! A name is also a folder, and the Windows and macOS filesystems do not tell `Foo` from
//! `foo`, nor (macOS) a composed letter from its decomposed form. Identity therefore goes
//! through [`canonical`]: names the filesystem would put in one folder are one profile, with
//! one [`tag`], while the folder itself keeps the spelling it was created with.

use std::path::{Path, PathBuf};

/// The profile this process (and the client it starts) belongs to.
pub const ENV: &str = "PHOECORD_PROFILE";
/// The main `config.toml`, kept while a profile's own is in `PHOECORD_CONFIG`.
pub const ENV_MAIN_CONFIG: &str = "PHOECORD_MAIN_CONFIG";
/// The main data folder, kept while a profile's own is in `PHOECORD_DATA`.
pub const ENV_MAIN_DATA: &str = "PHOECORD_MAIN_DATA";
/// The folder of the profiles, in the main data folder.
pub const DIR: &str = "profiles";
/// The longest name, in characters.
pub const MAX_NAME: usize = 32;

/// Whether `name` can name a profile: a folder, a shortcut and a command line argument. Letters
/// and digits of any language, spaces, `-` and `_`; not starting with `-` or a space, not ending
/// with a space, and no name Windows keeps for a device.
///
/// A decomposed letter (`e` + combining acute) is not a name either: it is the same folder
/// as the composed one on macOS but a different string everywhere else, so the composed
/// spelling is the only one. Most combining marks are not alphanumeric and already fail;
/// the combining-diacritical blocks are refused outright for the few that are (U+0345).
/// Marks that are part of a script's ordinary spelling (Indic vowel signs, Hebrew points)
/// sit in their own blocks and stay allowed: they have no composed twin to collide with.
pub fn valid_name(name: &str) -> bool {
    let n = name.chars().count();
    if n == 0 || n > MAX_NAME || name.starts_with(['-', ' ']) || name.ends_with(' ') {
        return false;
    }
    if !name.chars().all(|c| {
        (c.is_alphanumeric() || matches!(c, ' ' | '-' | '_')) && !is_combining_diacritic(c)
    }) {
        return false;
    }
    let low = name.to_ascii_lowercase();
    // Windows also keeps the superscript spellings (`COM¹`, `LPT²`) for devices.
    let device = matches!(low.as_str(), "con" | "prn" | "aux" | "nul")
        || ((low.starts_with("com") || low.starts_with("lpt"))
            && low.chars().count() == 4
            && low.ends_with(|c: char| {
                c.is_ascii_digit()
                    || matches!(c, '⁰' | '¹' | '²' | '³' | '⁴' | '⁵' | '⁶' | '⁷' | '⁸' | '⁹')
            }));
    !device
}

/// The profile named by the environment; `None` for the main one.
pub fn current() -> Option<String> {
    std::env::var(ENV).ok().filter(|n| valid_name(n))
}

/// `--profile` was given without a name after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MissingProfileName;

impl std::fmt::Display for MissingProfileName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("--profile needs a profile name after it")
    }
}

impl std::error::Error for MissingProfileName {}

/// The name asked for by `--profile <name>` / `--profile=<name>` among a command line's words,
/// before any `--`. A `--profile` with nothing (or only another option, which no profile name
/// can start with) after it is an error, not the main profile: silently starting the main
/// account when another was asked for is the worse surprise.
pub fn from_args(args: &[String]) -> Result<Option<String>, MissingProfileName> {
    let mut words = args.iter().take_while(|a| *a != "--");
    while let Some(a) = words.next() {
        if a == "--profile" {
            return match words.next() {
                Some(v) if !v.is_empty() && !v.starts_with('-') => Ok(Some(v.clone())),
                _ => Err(MissingProfileName),
            };
        }
        if let Some(v) = a.strip_prefix("--profile=") {
            return if v.is_empty() {
                Err(MissingProfileName)
            } else {
                Ok(Some(v.to_string()))
            };
        }
    }
    Ok(None)
}

/// The combining-diacritical blocks: marks whose only job is to decompose a letter that
/// also exists composed (see [`valid_name`]).
fn is_combining_diacritic(c: char) -> bool {
    matches!(c,
        '\u{0300}'..='\u{036f}'
        | '\u{1ab0}'..='\u{1aff}'
        | '\u{1dc0}'..='\u{1dff}'
        | '\u{20d0}'..='\u{20ff}'
        | '\u{fe20}'..='\u{fe2f}')
}

/// The identity of a profile name: the form two spellings share when the Windows or macOS
/// filesystem would put them in one folder. Case is folded the way those filesystems fold
/// it (not quite `to_lowercase`: `ſ`, `µ`, final `ς` and the Greek symbol letters fold to
/// the letter they are a form of), and Hangul jamo are composed into their syllable, the
/// one decomposed spelling [`valid_name`] cannot refuse because every jamo is a letter.
///
/// This is for telling profiles apart or together — duplicate checks, [`tag`] — never for
/// naming the folder, which keeps the spelling it was created with. It is the identity of
/// a name, not a display form: it is lower-case even where the profile is not.
pub fn canonical(name: &str) -> String {
    let mut out: Vec<char> = Vec::with_capacity(name.len());
    for c in name.chars() {
        // The simple case folds `to_lowercase` does not make. Everything else
        // the filesystems fold (Kelvin K, Ohm, Angstrom, ordinary capitals)
        // `to_lowercase` already folds the same way.
        let folded = match c {
            'ſ' => 's',
            'µ' => 'μ',
            'ς' => 'σ',
            'ϐ' => 'β',
            'ϑ' => 'θ',
            'ϕ' => 'φ',
            'ϖ' => 'π',
            'ϰ' => 'κ',
            'ϱ' => 'ρ',
            'ϵ' => 'ε',
            _ => c,
        };
        for c in folded.to_lowercase() {
            push_composed(&mut out, c);
        }
    }
    out.into_iter().collect()
}

/// Appends `c`, composing it with the previous character when the two are Hangul jamo
/// (or a syllable and a trailing jamo) that make one syllable: the canonical composition
/// of Hangul is arithmetic, no table needed.
fn push_composed(out: &mut Vec<char>, c: char) {
    const S_BASE: u32 = 0xac00;
    const L_BASE: u32 = 0x1100;
    const V_BASE: u32 = 0x1161;
    const T_BASE: u32 = 0x11a7;
    const V_COUNT: u32 = 21;
    const T_COUNT: u32 = 28;
    let n = c as u32;
    if let Some(&last) = out.last() {
        let l = last as u32;
        // Leading jamo + vowel jamo, then optionally a trailing jamo.
        let composed =
            if (L_BASE..L_BASE + 19).contains(&l) && (V_BASE..V_BASE + V_COUNT).contains(&n) {
                Some(S_BASE + ((l - L_BASE) * V_COUNT + (n - V_BASE)) * T_COUNT)
            } else if (S_BASE..S_BASE + 19 * V_COUNT * T_COUNT).contains(&l)
                && (l - S_BASE).is_multiple_of(T_COUNT)
                && (T_BASE + 1..T_BASE + T_COUNT).contains(&n)
            {
                Some(l + (n - T_BASE))
            } else {
                None
            };
        if let Some(syllable) = composed.and_then(char::from_u32) {
            *out.last_mut().expect("last was just read") = syllable;
            return;
        }
    }
    out.push(c);
}

/// Eight hex digits of the name's [`canonical`] form, so names the filesystem treats as
/// one folder (`Foo`/`foo`, jamo/syllable) also share a tag: for names that take no spaces
/// or other letters, such as a pipe or an AppUserModel ID. The tag of an ordinary name is
/// what it always was — canonicalising only moves names that could collide.
pub fn tag(name: &str) -> String {
    let mut h: u32 = 0x811c_9dc5;
    for b in canonical(name).bytes() {
        h ^= u32::from(b);
        h = h.wrapping_mul(0x0100_0193);
    }
    format!("{h:08x}")
}

/// `pipe` of the current profile; unchanged for the main one.
pub fn own_name(pipe: String) -> String {
    match current() {
        Some(name) => format!("{pipe}-u{}", tag(&name)),
        None => pipe,
    }
}

/// The folder of profile `name` under the main data folder, when `name` can name a profile
/// ([`valid_name`]); `None` for a name that would walk out of the profiles folder.
pub fn try_dir(main_data: &Path, name: &str) -> Option<PathBuf> {
    valid_name(name).then(|| main_data.join(DIR).join(name))
}

/// The folder of profile `name` under the main data folder.
///
/// # Panics
/// When `name` cannot name a profile ([`valid_name`]): every caller is expected to have
/// checked, and joining an unchecked name could point outside the profiles folder. Use
/// [`try_dir`] where the name is not yet known good.
pub fn dir(main_data: &Path, name: &str) -> PathBuf {
    try_dir(main_data, name).expect("profile name must be valid_name")
}

/// The folder of the profile's Discord data (`local` and `roaming` inside it).
///
/// # Panics
/// When `name` cannot name a profile, as [`dir`].
pub fn phoenix_data(main_data: &Path, name: &str) -> PathBuf {
    dir(main_data, name).join("phoenix")
}

/// The variables of a profile's launch, set over the inherited ones.
///
/// # Panics
/// When `name` cannot name a profile, as [`dir`].
pub fn env_vars(main_config: &Path, main_data: &Path, name: &str) -> Vec<(&'static str, PathBuf)> {
    let own = dir(main_data, name);
    let phoenix = phoenix_data(main_data, name);
    vec![
        (ENV, PathBuf::from(name)),
        (ENV_MAIN_CONFIG, main_config.to_path_buf()),
        (ENV_MAIN_DATA, main_data.to_path_buf()),
        ("PHOECORD_CONFIG", own.join("config.toml")),
        ("PHOECORD_DATA", own),
        ("LIBDISCORD_DATA_DIR", phoenix.join("local")),
        ("LIBDISCORD_ROAMING_DIR", phoenix.join("roaming")),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_folder_safe() {
        for ok in ["alt", "Work 2", "запасной", "a-b_c", "COM10", "console"] {
            assert!(valid_name(ok), "{ok}");
        }
        let long = "a".repeat(MAX_NAME + 1);
        for bad in [
            "", " a", "a ", "-x", "a/b", "a\\b", "..", "a\"b", "a.b", "con", "NUL", "com1", "LPT9",
            &long,
        ] {
            assert!(!valid_name(bad), "{bad}");
        }
    }

    #[test]
    fn the_name_is_read_from_the_command_line() {
        let v = |a: &[&str]| from_args(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(
            v(&["p", "launch", "--profile", "alt"]),
            Ok(Some("alt".into()))
        );
        assert_eq!(v(&["p", "launch", "--profile=a b"]), Ok(Some("a b".into())));
        assert_eq!(v(&["p", "launch", "--", "--profile", "x"]), Ok(None));
        assert_eq!(v(&["p", "launch"]), Ok(None));
        // A name that is missing is said, not read as the main profile.
        assert_eq!(v(&["p", "launch", "--profile"]), Err(MissingProfileName));
        assert_eq!(v(&["p", "launch", "--profile="]), Err(MissingProfileName));
        assert_eq!(
            v(&["p", "launch", "--profile", "--full"]),
            Err(MissingProfileName)
        );
    }

    #[test]
    fn a_folder_is_only_named_for_a_valid_name() {
        assert!(try_dir(Path::new("m"), "alt").is_some());
        for bad in ["..", "../x", "a/b", "", "con"] {
            assert_eq!(try_dir(Path::new("m"), bad), None, "{bad}");
        }
    }

    #[test]
    fn a_tag_does_not_differ_by_case_and_differs_by_name() {
        assert_eq!(tag("Alt"), tag("alt"));
        assert_eq!(tag("Запас"), tag("запас"));
        assert_ne!(tag("alt"), tag("work"));
        assert_eq!(tag("alt").len(), 8);
        // Ordinary names keep the tag they had before canonicalising: pipes and
        // taskbar identities of existing profiles must not move.
        assert_eq!(tag("alt"), "1b25585c");
        assert_eq!(tag("Work 2"), "bc610af6");
        assert_eq!(tag("запасной"), "5d063c95");
    }

    #[test]
    fn a_decomposed_name_is_refused_and_the_composed_one_is_not() {
        assert!(valid_name("café"));
        assert!(!valid_name("cafe\u{301}")); // e + combining acute: same macOS folder
        assert!(!valid_name("a\u{345}")); // alphanumeric, still a combining diacritic
        // Marks that belong to a script's spelling have no composed twin.
        assert!(valid_name("\u{915}\u{93e}")); // Devanagari kaa
        assert!(valid_name("가")); // a Hangul syllable, and its jamo below
        assert!(valid_name("\u{1100}\u{1161}"));
    }

    #[test]
    fn names_one_folder_would_hold_are_one_identity() {
        // Case the filesystems fold but `to_lowercase` does not.
        assert_eq!(canonical("ſecret"), canonical("Secret"));
        assert_eq!(canonical("\u{b5}"), canonical("\u{3bc}")); // micro sign / mu
        assert_eq!(canonical("\u{3c2}"), canonical("\u{3a3}")); // final sigma / Sigma
        assert_eq!(canonical("\u{3d5}"), canonical("\u{3a6}")); // phi symbol / Phi
        // Hangul jamo compose into the syllable they spell.
        assert_eq!(canonical("\u{1100}\u{1161}"), "가");
        assert_eq!(canonical("\u{1100}\u{1161}\u{11a8}"), "각");
        assert_eq!(tag("\u{1100}\u{1161}\u{11a8}"), tag("각"));
        assert_eq!(tag("CAFÉ"), tag("café"));
        // Canonicalising is idempotent, and distinct names stay distinct.
        for name in ["Alt", "ſecret", "\u{1100}\u{1161}\u{11a8}", "café"] {
            assert_eq!(canonical(&canonical(name)), canonical(name), "{name}");
        }
        assert_ne!(canonical("alt"), canonical("work"));
        assert_ne!(canonical("가"), canonical("각"));
    }

    #[test]
    fn a_profile_has_folders_of_its_own_under_the_main_data() {
        let vars = env_vars(Path::new("m/config.toml"), Path::new("m"), "alt");
        let get = |k: &str| vars.iter().find(|(n, _)| *n == k).unwrap().1.clone();
        let own = Path::new("m").join("profiles").join("alt");
        assert_eq!(get("PHOECORD_DATA"), own);
        assert_eq!(get("PHOECORD_CONFIG"), own.join("config.toml"));
        assert_eq!(
            get("LIBDISCORD_DATA_DIR"),
            own.join("phoenix").join("local")
        );
        assert_eq!(
            get("LIBDISCORD_ROAMING_DIR"),
            own.join("phoenix").join("roaming")
        );
        assert_eq!(get(ENV_MAIN_DATA), Path::new("m"));
    }

    #[test]
    fn superscript_device_names_are_refused() {
        for bad in ["com¹", "COM²", "lpt³"] {
            assert!(!valid_name(bad), "{bad}");
        }
        assert!(valid_name("com10"));
    }
}
