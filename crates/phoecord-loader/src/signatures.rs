//! `signatures/*.toml`: named AOB signatures per client build, and their resolution against the
//! bytes of the client's `.text` section. Format: `signatures/README.md`.
//!
//! ```toml
//! [build."0.0.123"]
//! theme_palette = { aob = "48 8D 0D ?? ?? ?? ?? E8", rip = 3 }
//! ```
//!
//! A signature resolves only if it matches exactly once; with `rip = N` the match is a
//! `rel32` operand at byte `N` of the match (instruction end = `N + 4`) and the result is the address
//! it points to, otherwise the result is the start of the match. Results are RVAs.

use crate::aob::Pattern;
use crate::version::ClientVersion;
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fmt, fs, io,
    path::{Path, PathBuf},
};

/// The public signature tables compiled in (`signatures/phoenix.toml`, task 2.2.10): every user
/// has them without a download. A table of the same build key in [`default_dir`] replaces one of
/// these (a hot-fix).
/// Hooks that older tables list but the structural locators (`phoecord-sigs`) now find from code
/// flow on every build, so a table may leave them out.
pub const STRUCTURAL: &[&str] = &["rust_alloc", "rust_dealloc", "frame_schedule", "app_notify"];

/// Every signature name the loader asks for. A table entry under any other
/// name is refused: it would never be looked up, and counting it would
/// make a hot-fix look complete while the used names are missing.
pub const USED: &[&str] = &[
    "app_notify",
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
    "frame_schedule",
    "rust_alloc",
    "rust_dealloc",
    "settings_header",
    "settings_sidebar_clone_context",
    "settings_sidebar_clone_weak",
    "settings_sidebar_list",
    "settings_sidebar_push",
    "settings_sidebar_row",
    "settings_sidebar_row_vtable",
    "settings_title",
];

pub const BUILTIN: &str = include_str!("../../../signatures/phoenix.toml");

/// The largest signature file read. The compiled-in tables are some 20 KB; a hot-fix far
/// past this is not held whole and is reported like one that does not parse.
const MAX_FILE_BYTES: u64 = 1 << 20;
/// The most `*.toml` files read from the folder, in name order.
const MAX_FILES: usize = 256;
/// The most builds one file may name, and the longest build key.
const MAX_BUILDS: usize = 256;
const MAX_BUILD_KEY: usize = 128;
/// The longest AOB pattern, in bytes of pattern and in characters of text: a real one is
/// a few dozen bytes. A longer one is refused before it is scanned for.
const MAX_PATTERN_BYTES: usize = 1024;
const MAX_PATTERN_TEXT: usize = 4096;
/// The furthest a `rip` operand may sit into its pattern.
const MAX_RIP: usize = 8192;

/// `path`'s text, at most [`MAX_FILE_BYTES`] of it; over that, an error rather than the
/// whole file held in memory.
fn read_capped_text(path: &Path) -> io::Result<String> {
    let bytes = crate::search::read_up_to(path, MAX_FILE_BYTES)?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("larger than {} MiB", MAX_FILE_BYTES >> 20),
        ));
    }
    String::from_utf8(bytes).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Where the loader reads signatures: `%LOCALAPPDATA%\PhoeCord\signatures`, given the value of
/// `LOCALAPPDATA`. The installer writes hot-fixes to the same place (2.2.10).
pub fn default_dir(local_app_data: Option<OsString>) -> Option<PathBuf> {
    Some(
        PathBuf::from(local_app_data?)
            .join("PhoeCord")
            .join("signatures"),
    )
}

/// The `*.toml` files of `dir` in the order the loader reads them (by path, so a later file
/// replaces a build of the same key).
fn toml_files(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut paths: Vec<_> = fs::read_dir(dir)?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .filter(|p| !stale_data(p))
        .collect();
    paths.sort();
    paths.truncate(MAX_FILES);
    Ok(paths)
}

/// The file a signed data bundle's tables are written to: this prefix, then the PhoeCord
/// version it was written for. It sorts first, so the user's own files win.
pub const DATA_PREFIX: &str = "00-data-";

/// Tables written for another PhoeCord version: the ones compiled into this one are newer.
fn stale_data(path: &Path) -> bool {
    path.file_stem()
        .and_then(|n| n.to_str())
        .and_then(|n| n.strip_prefix(DATA_PREFIX))
        .is_some_and(|v| v != env!("CARGO_PKG_VERSION"))
}

/// Lowercase hex SHA-256 over every `*.toml` file of `dir`, in the loader's read order: each
/// file's name and contents, length-prefixed so no two folders hash alike by moving bytes from one
/// file to the next. Any change the loader could see (a file added, removed, renamed or edited,
/// even a comment) changes it; a folder that does not exist hashes like an empty one. Part of the
/// key of the Phoenix check cache (2.2.8): a signature hot-fix (2.2.10) re-runs the check.
///
/// The PhoeCord release and its locators' code are part of it: most hooks are found by the
/// structural locators, not by a table, so what one release did not find (or failed with, the
/// "failed" mark) says nothing about the next one.
pub fn folder_hash(dir: &Path) -> io::Result<String> {
    folder_hash_as(dir, crate::structural::PHOECORD, phoecord_sigs::SOURCE)
}

/// [`folder_hash`] as release `phoecord` with the locator code `source` (tests).
fn folder_hash_as(dir: &Path, phoecord: &str, source: &str) -> io::Result<String> {
    use sha2::{Digest, Sha256};
    let files = match toml_files(dir) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    let mut h = Sha256::new();
    for part in [phoecord, source] {
        h.update((part.len() as u64).to_le_bytes());
        h.update(part.as_bytes());
    }
    // The compiled-in tables count too: a PhoeCord update with new signatures re-runs the check.
    h.update((BUILTIN.len() as u64).to_le_bytes());
    h.update(BUILTIN.as_bytes());
    for p in files {
        let name = p
            .file_name()
            .map_or_else(Vec::new, |n| n.to_string_lossy().as_bytes().to_vec());
        // Read only up to the size the loader would read: past that the file
        // counts by its length and its first bytes, so hashing a huge file neither
        // holds it whole nor reads it all, and any change the loader could see (the
        // file becoming readable, or its readable part changing) still changes this.
        let mut body = Vec::new();
        {
            use io::Read;
            std::fs::File::open(&p)?
                .take(MAX_FILE_BYTES + 1)
                .read_to_end(&mut body)?;
        }
        h.update((name.len() as u64).to_le_bytes());
        h.update(&name);
        h.update((body.len() as u64).to_le_bytes());
        h.update(&body);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

#[derive(Debug)]
pub enum SignatureError {
    Toml(String),
    Aob {
        build: String,
        name: String,
        error: String,
    },
    Io(io::Error),
}

impl fmt::Display for SignatureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SignatureError::Toml(e) => write!(f, "invalid signature file: {e}"),
            SignatureError::Aob { build, name, error } => {
                write!(f, "build {build}, signature {name}: {error}")
            }
            SignatureError::Io(e) => write!(f, "cannot read signature file: {e}"),
        }
    }
}

impl std::error::Error for SignatureError {}

#[derive(Debug, PartialEq, Eq)]
pub enum ResolveError {
    NotFound,
    Ambiguous(usize),
    /// The `rip` operand lies outside the scanned bytes or the target is outside the module.
    BadRip,
}

impl fmt::Display for ResolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ResolveError::NotFound => f.write_str("no match"),
            ResolveError::Ambiguous(n) => write!(f, "ambiguous: {n}+ matches"),
            ResolveError::BadRip => f.write_str("rip operand out of range"),
        }
    }
}

#[derive(Deserialize)]
struct RawFile {
    #[serde(default)]
    build: BTreeMap<String, BTreeMap<String, RawEntry>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawEntry {
    aob: String,
    rip: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct Signature {
    pub name: String,
    pub pattern: Pattern,
    pub rip: Option<usize>,
}

impl Signature {
    /// Resolves against `.text` bytes; `text_rva` is where `.text` starts in the module.
    pub fn resolve(&self, text: &[u8], text_rva: u32) -> Result<u32, ResolveError> {
        let mut it = self.pattern.find_all(text);
        let at = it.next().ok_or(ResolveError::NotFound)?;
        if it.next().is_some() {
            // Two matches are already ambiguous; counting the rest would scan the
            // whole of `.text` again for a number nothing acts on.
            return Err(ResolveError::Ambiguous(2));
        }
        let at_i64 = i64::try_from(at).map_err(|_| ResolveError::BadRip)?;
        let rva = i64::from(text_rva)
            .checked_add(at_i64)
            .ok_or(ResolveError::BadRip)?;
        let target = match self.rip {
            None => rva,
            Some(n) => {
                let op = at.checked_add(n).ok_or(ResolveError::BadRip)?;
                let end = op.checked_add(4).ok_or(ResolveError::BadRip)?;
                let disp = text
                    .get(op..end)
                    .map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                    .ok_or(ResolveError::BadRip)?;
                let n_i64 = i64::try_from(n).map_err(|_| ResolveError::BadRip)?;
                rva.checked_add(n_i64)
                    .and_then(|v| v.checked_add(4))
                    .and_then(|v| v.checked_add(i64::from(disp)))
                    .ok_or(ResolveError::BadRip)?
            }
        };
        u32::try_from(target).map_err(|_| ResolveError::BadRip)
    }
}

/// All signatures from one or more files, keyed by build key.
#[derive(Debug, Default)]
pub struct SignatureSet {
    builds: BTreeMap<String, Vec<Signature>>,
}

impl SignatureSet {
    pub fn parse(toml_text: &str) -> Result<SignatureSet, SignatureError> {
        let raw: RawFile =
            toml::from_str(toml_text).map_err(|e| SignatureError::Toml(e.to_string()))?;
        if raw.build.len() > MAX_BUILDS {
            return Err(SignatureError::Toml(format!(
                "more than {MAX_BUILDS} builds in one file"
            )));
        }
        let mut set = SignatureSet::default();
        for (build, entries) in raw.build {
            if build.len() > MAX_BUILD_KEY || entries.len() > USED.len() {
                return Err(SignatureError::Toml(format!(
                    "build {build:?} names {} signatures",
                    entries.len()
                )));
            }
            let mut sigs = Vec::with_capacity(entries.len());
            for (name, e) in entries {
                if !USED.contains(&name.as_str()) {
                    return Err(SignatureError::Aob {
                        build: build.clone(),
                        name: name.clone(),
                        error: "not a signature name this loader uses".to_owned(),
                    });
                }
                if e.aob.len() > MAX_PATTERN_TEXT || e.rip.is_some_and(|rip| rip > MAX_RIP) {
                    return Err(SignatureError::Aob {
                        build: build.clone(),
                        name: name.clone(),
                        error: "pattern or rip offset longer than any real signature".to_owned(),
                    });
                }
                let pattern = Pattern::parse(&e.aob).map_err(|err| SignatureError::Aob {
                    build: build.clone(),
                    name: name.clone(),
                    error: err.to_string(),
                })?;
                if pattern.len() > MAX_PATTERN_BYTES {
                    return Err(SignatureError::Aob {
                        build: build.clone(),
                        name: name.clone(),
                        error: "pattern longer than any real signature".to_owned(),
                    });
                }
                sigs.push(Signature {
                    name,
                    pattern,
                    rip: e.rip,
                });
            }
            set.builds.insert(build, sigs);
        }
        Ok(set)
    }

    /// Loads every `*.toml` in `dir` (sorted by name; a later file replaces a build of the same
    /// key). Files that fail to parse are skipped and reported in the second element.
    pub fn load_dir(dir: &Path) -> io::Result<(SignatureSet, Vec<(String, SignatureError)>)> {
        let mut all = SignatureSet::default();
        let mut errors = Vec::new();
        for p in toml_files(dir)? {
            let label = p
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into());
            match read_capped_text(&p)
                .map_err(SignatureError::Io)
                .and_then(|t| SignatureSet::parse(&t))
            {
                Ok(s) => all.builds.extend(s.builds),
                Err(e) => errors.push((label, e)),
            }
        }
        Ok((all, errors))
    }

    /// The compiled-in tables ([`BUILTIN`]), then every `*.toml` of `dir` on top (a table of the
    /// same build key replaces the compiled-in one). A missing folder is no error: the compiled-in
    /// tables alone. Files that fail to parse are skipped and reported.
    pub fn load_with_builtin(dir: Option<&Path>) -> (SignatureSet, Vec<(String, SignatureError)>) {
        let mut errors = Vec::new();
        let mut all = match SignatureSet::parse(BUILTIN) {
            Ok(s) => s,
            Err(e) => {
                errors.push(("(built in)".to_string(), e));
                SignatureSet::default()
            }
        };
        if let Some(dir) = dir {
            match SignatureSet::load_dir(dir) {
                Ok((folder, mut errs)) => {
                    all.builds.extend(folder.builds);
                    errors.append(&mut errs);
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => errors.push((dir.display().to_string(), SignatureError::Io(e))),
            }
        }
        (all, errors)
    }

    /// One warning per hot-fix table in `dir` that replaces a compiled-in table with fewer
    /// entries than it has (2.4.22): the built-in entries it leaves out are not looked for at all,
    /// so their features stay off. A file that does not parse is left to the load's own errors.
    pub fn shrinking_hot_fixes(dir: &Path) -> Vec<String> {
        let Ok(builtin) = SignatureSet::parse(BUILTIN) else {
            return Vec::new();
        };
        let Ok(files) = toml_files(dir) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for path in files {
            let Ok(set) = read_capped_text(&path)
                .map_err(SignatureError::Io)
                .and_then(|t| SignatureSet::parse(&t))
            else {
                continue;
            };
            let file = path
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            for (build, sigs) in &set.builds {
                if let Some(built_in) = builtin.builds.get(build) {
                    let have: std::collections::BTreeSet<&str> =
                        sigs.iter().map(|s| s.name.as_str()).collect();
                    let left_out: Vec<&str> = built_in
                        .iter()
                        .map(|s| s.name.as_str())
                        .filter(|name| !have.contains(name))
                        .collect();
                    if !left_out.is_empty() {
                        out.push(format!(
                            "hot-fix table {file} for {build} leaves out {}; \
                             those features stay off",
                            left_out.join(", ")
                        ));
                    }
                }
            }
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        self.builds.is_empty()
    }

    /// Every build key with the number of signatures in its table.
    pub fn builds(&self) -> impl Iterator<Item = (&str, usize)> {
        self.builds.iter().map(|(k, s)| (k.as_str(), s.len()))
    }

    /// The hooks the fullest table names that the table of `version` lacks. `None`: no table
    /// for that version. Used to tell "checked on this build" from "listed, but partly checked".
    ///
    /// The hooks in [`STRUCTURAL`] are found from code flow and need no table entry.
    pub fn missing_for(&self, version: &str) -> Option<Vec<String>> {
        let own = self.builds.iter().find(|(k, _)| {
            k.as_str() == version || k.split_once('+').is_some_and(|(v, _)| v == version)
        })?;
        let have: std::collections::BTreeSet<&str> =
            own.1.iter().map(|s| s.name.as_str()).collect();
        Some(
            USED.iter()
                .filter(|name| !have.contains(**name) && !STRUCTURAL.contains(name))
                .map(|name| (*name).to_owned())
                .collect(),
        )
    }

    /// Picks the table for a client: first `"<version>+<hash prefix>"` (prefix of at least 8 hex
    /// digits of the `.text` hash), then plain `"<version>"`. Returns the matching key too.
    pub fn select(&self, v: &ClientVersion) -> Option<(&str, &[Signature])> {
        let version = v.file_version.as_deref()?;
        // The longest matching hash prefix wins: a table keyed by more of the
        // hash names this build more exactly than a shorter prefix of it.
        let by_hash = self
            .builds
            .iter()
            .filter(|(k, _)| {
                k.split_once('+').is_some_and(|(ver, h)| {
                    ver == version
                        && h.len() >= 8
                        && v.text_hash.starts_with(&h.to_ascii_lowercase())
                })
            })
            .max_by_key(|(k, _)| k.len());
        by_hash
            .or_else(|| self.builds.get_key_value(version))
            .map(|(k, s)| (k.as_str(), s.as_slice()))
    }
}

/// Resolves every signature; each result is independent, so one miss disables only its feature.
pub fn resolve_all<'a>(
    sigs: &'a [Signature],
    text: &[u8],
    text_rva: u32,
) -> Vec<(&'a str, Result<u32, ResolveError>)> {
    sigs.iter()
        .map(|s| (s.name.as_str(), s.resolve(text, text_rva)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ver(v: &str, hash: &str) -> ClientVersion {
        ClientVersion {
            file_version: Some(v.into()),
            text_hash: hash.into(),
            text_rva: 0x1000,
            text_len: 0,
        }
    }

    const TOML: &str = r#"
        [build."1.0.0.1"]
        element_div = { aob = "55 8B EC" }
        element_text = { aob = "48 8D 0D ?? ?? ?? ?? E8", rip = 3 }

        [build."1.0.0.2"]
        element_div = { aob = "55 8B EC" }

        [build."1.0.0.2+deadbeef"]
        element_div = { aob = "CC CC CC" }
    "#;

    #[test]
    fn parses_and_selects() {
        let set = SignatureSet::parse(TOML).unwrap();
        let (k, s) = set.select(&ver("1.0.0.1", "00")).unwrap();
        assert_eq!((k, s.len()), ("1.0.0.1", 2));
        // The hash-qualified key wins over the plain version key.
        let (k, _) = set.select(&ver("1.0.0.2", "deadbeef0000")).unwrap();
        assert_eq!(k, "1.0.0.2+deadbeef");
        let (k, _) = set.select(&ver("1.0.0.2", "0123abcd")).unwrap();
        assert_eq!(k, "1.0.0.2");
        assert!(set.select(&ver("9.9.9.9", "00")).is_none());
        assert!(
            set.select(&ClientVersion {
                file_version: None,
                text_hash: "00".into(),
                text_rva: 0,
                text_len: 0
            })
            .is_none()
        );
    }

    #[test]
    fn rejects_bad_input() {
        assert!(SignatureSet::parse("[build.\"1\"]\nelement_div = { aob = \"ZZ\" }").is_err());
        assert!(SignatureSet::parse("[build.\"1\"]\nelement_div = { aob = \"?? ??\" }").is_err());
        assert!(
            SignatureSet::parse("[build.\"1\"]\nelement_div = { aob = \"55\", typo = 1 }").is_err()
        );
        assert!(SignatureSet::parse("not toml [").is_err());
        // Past the caps a real table never reaches: refused, not scanned for.
        let long = format!(
            "[build.\"1\"]\nelement_div = {{ aob = \"{}\" }}",
            "55 ".repeat(MAX_PATTERN_BYTES + 1)
        );
        assert!(SignatureSet::parse(&long).is_err());
        let rip = "[build.\"1\"]\nelement_div = { aob = \"55\", rip = 99999 }";
        assert!(SignatureSet::parse(rip).is_err());
    }

    #[test]
    fn plain_and_rip_resolution() {
        let set = SignatureSet::parse(TOML).unwrap();
        let (_, sigs) = set.select(&ver("1.0.0.1", "00")).unwrap();
        // text: pad, `lea rcx,[rip+0x10]; call`, pad ... target = 0x10 past the lea's end.
        let mut text = vec![0u8; 0x40];
        text[4..7].copy_from_slice(&[0x48, 0x8D, 0x0D]);
        text[7..11].copy_from_slice(&0x10i32.to_le_bytes());
        text[11] = 0xE8;
        text[0x20..0x23].copy_from_slice(&[0x55, 0x8B, 0xEC]);
        let r = resolve_all(sigs, &text, 0x1000);
        let get = |n: &str| r.iter().find(|(k, _)| *k == n).unwrap().1.as_ref().copied();
        assert_eq!(get("element_div"), Ok(0x1020));
        // match at 4, operand at 7, instruction end at 11, target = 11 + 0x10.
        assert_eq!(get("element_text"), Ok(0x1000 + 11 + 0x10));
    }

    #[test]
    fn negative_rip_displacement() {
        let sig = Signature {
            name: "x".into(),
            pattern: Pattern::parse("E8 ?? ?? ?? ??").unwrap(),
            rip: Some(1),
        };
        let mut text = vec![0u8; 0x20];
        text[0x10] = 0xE8;
        text[0x11..0x15].copy_from_slice(&(-0x10i32).to_le_bytes());
        // end = 0x15, target = 0x05.
        assert_eq!(sig.resolve(&text, 0x2000), Ok(0x2005));
    }

    #[test]
    fn misses_are_distinguished() {
        let p = |s| Signature {
            name: "x".into(),
            pattern: Pattern::parse(s).unwrap(),
            rip: None,
        };
        let text = [1u8, 2, 3, 1, 2, 3];
        assert_eq!(p("09 09").resolve(&text, 0), Err(ResolveError::NotFound));
        assert_eq!(
            p("01 02").resolve(&text, 0),
            Err(ResolveError::Ambiguous(2))
        );
        let near_end = Signature {
            rip: Some(4),
            ..p("03")
        };
        assert_eq!(near_end.resolve(&[0, 3], 0), Err(ResolveError::BadRip));
        let before_zero = Signature {
            rip: Some(1),
            ..p("E8 ?? ?? ?? ??")
        };
        let t = [0xE8, 0, 0, 0, 0x80]; // disp = i32::MIN
        assert_eq!(before_zero.resolve(&t, 0), Err(ResolveError::BadRip));
    }

    /// The same logical function, located by one signature in two adjacent builds where its
    /// absolute position and the surrounding addresses differ.
    #[test]
    fn same_signature_finds_function_in_two_builds() {
        let set = SignatureSet::parse(
            "[build.\"1\"]\nelement_div = { aob = \"48 8D 0D ?? ?? ?? ?? E8 ?? ?? ?? ?? 48 8B D8\", rip = 3 }\n\
             [build.\"2\"]\nelement_div = { aob = \"48 8D 0D ?? ?? ?? ?? E8 ?? ?? ?? ?? 48 8B D8\", rip = 3 }",
        )
        .unwrap();
        let func = [0x55u8, 0x48, 0x89, 0xE5, 0x5D, 0xC3];
        let build = |pad: usize, call_disp: i32| {
            let mut t = vec![0xCCu8; pad];
            // lea rcx,[rip+0x30]; call rel32; mov rbx,rax. The lea ends 0x30 bytes before the
            // function.
            t.extend([0x48, 0x8D, 0x0D]);
            t.extend(0x30i32.to_le_bytes());
            let target = t.len() + 0x30;
            t.push(0xE8);
            t.extend(call_disp.to_le_bytes());
            t.extend([0x48, 0x8B, 0xD8]);
            t.resize(target, 0xCC);
            t.extend(func);
            (t, target as u32)
        };
        for (key, pad, disp) in [("1", 0x20usize, 0x1234), ("2", 0x91, -0x777)] {
            let (text, expected) = build(pad, disp);
            let (_, sigs) = set
                .select(&ver(key, "00"))
                .map(|(k, s)| (k.to_owned(), s))
                .unwrap();
            let rva = sigs[0].resolve(&text, 0x1000).unwrap();
            assert_eq!(rva, 0x1000 + expected);
            assert_eq!(&text[expected as usize..][..func.len()], &func);
        }
    }

    #[test]
    fn load_dir_skips_bad_files() {
        let dir = std::env::temp_dir().join(format!("phoecord-sig-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.toml"), TOML).unwrap();
        std::fs::write(dir.join("b.toml"), "garbage [").unwrap();
        std::fs::write(dir.join("c.txt"), "ignored").unwrap();
        let (set, errors) = SignatureSet::load_dir(&dir).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(!set.is_empty());
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].0, "b.toml");
    }

    #[test]
    fn folder_hash_follows_every_toml_file_and_nothing_else() {
        let dir = std::env::temp_dir().join(format!("phoecord-sig-hash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // A missing folder hashes like an empty one.
        let missing = folder_hash(&dir).unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        let empty = folder_hash(&dir).unwrap();
        assert_eq!(missing, empty);
        std::fs::write(dir.join("a.toml"), TOML).unwrap();
        let one = folder_hash(&dir).unwrap();
        assert_ne!(one, empty);
        // Files the loader does not read change nothing.
        std::fs::write(dir.join("notes.txt"), "x").unwrap();
        assert_eq!(folder_hash(&dir).unwrap(), one);
        // A comment is a change; so is a rename and a second file.
        std::fs::write(dir.join("a.toml"), format!("# hot-fix\n{TOML}")).unwrap();
        let edited = folder_hash(&dir).unwrap();
        assert_ne!(edited, one);
        std::fs::rename(dir.join("a.toml"), dir.join("b.toml")).unwrap();
        assert_ne!(folder_hash(&dir).unwrap(), edited);
        std::fs::write(dir.join("c.toml"), "# c").unwrap();
        let two = folder_hash(&dir).unwrap();
        assert_ne!(two, edited);
        // Moving bytes from one file into the next is not the same folder.
        std::fs::write(dir.join("b.toml"), "ab").unwrap();
        std::fs::write(dir.join("c.toml"), "c").unwrap();
        let before = folder_hash(&dir).unwrap();
        std::fs::write(dir.join("b.toml"), "a").unwrap();
        std::fs::write(dir.join("c.toml"), "bc").unwrap();
        assert_ne!(folder_hash(&dir).unwrap(), before);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// What an older release did not find, or failed with, is checked again by the next one even
    /// when no signature table changed.
    #[test]
    fn folder_hash_changes_with_the_release_and_its_locators() {
        let dir = tempfile::tempdir().unwrap();
        let old = folder_hash_as(dir.path(), "1.4.3", "aa").unwrap();
        assert_eq!(folder_hash_as(dir.path(), "1.4.3", "aa").unwrap(), old);
        assert_ne!(folder_hash_as(dir.path(), "1.4.4", "aa").unwrap(), old);
        assert_ne!(folder_hash_as(dir.path(), "1.4.3", "bb").unwrap(), old);
        let here = folder_hash_as(
            dir.path(),
            crate::structural::PHOECORD,
            phoecord_sigs::SOURCE,
        );
        assert_eq!(folder_hash(dir.path()).unwrap(), here.unwrap());
    }

    /// A hot-fix table that replaces a compiled-in one with fewer entries is reported, by file,
    /// build and both counts; one with at least as many, or for another build, is not.
    #[test]
    fn a_hot_fix_with_fewer_entries_than_the_built_in_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("hotfix.toml"),
            "[build.\"0.1.0.2208\"]\nelement_div = { aob = \"55 8B EC\" }\n\
             [build.\"9.9.9.9\"]\nelement_div = { aob = \"55\" }\n",
        )
        .unwrap();
        let warnings = SignatureSet::shrinking_hot_fixes(dir.path());
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("leaves out"), "{}", warnings[0]);
        assert!(warnings[0].contains("element_text"), "{}", warnings[0]);
        assert!(SignatureSet::shrinking_hot_fixes(&dir.path().join("absent")).is_empty());
    }
}
