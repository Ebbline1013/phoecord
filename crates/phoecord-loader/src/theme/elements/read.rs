//! The statements and declarations of a stylesheet, each with where it starts, so that a mistake
//! is reported at its line; the blocks of a mode (`:root`, `.theme-dark`, `.theme-light`,
//! `@media (prefers-color-scheme)`); and the variables `var()` reads.
//!
//! Third-party code (EUPL-1.2): see LICENSES/.
//!
//! The theme metadata, `@param`s and token
//! reader are left out: PhoeCord's tokens come from `theme.toml`'s `[colors]`.

use super::ThemeMode;
use std::collections::BTreeMap;
use std::ops::Range;

/// `head;` or `head { body }`, with the byte offsets they start at.
pub struct Statement<'a> {
    pub head: &'a str,
    pub at: usize,
    pub body: Option<(&'a str, usize)>,
}

/// Line numbers by byte offset.
#[derive(Default)]
pub struct Lines(Vec<usize>);

impl Lines {
    pub fn of(text: &str) -> Self {
        Self(text.match_indices('\n').map(|(at, _)| at).collect())
    }

    pub fn at(&self, offset: usize) -> usize {
        self.0.partition_point(|&newline| newline < offset) + 1
    }
}

/// Past what starts at byte `at`: a string, an unquoted `url(…)`, whose address is anything up to
/// its `)`, or that byte alone. One that does not close on its line is neither, so a mistake
/// spoils no more than it must. `unclosed` keeps how far each close was looked for in vain, since
/// no later start before there finds one either.
fn past(bytes: &[u8], at: usize, unclosed: &mut [usize; 3]) -> usize {
    let (close, unclosed) = match bytes[at] {
        b'"' => (b'"', &mut unclosed[0]),
        b'\'' => (b'\'', &mut unclosed[1]),
        b'u' | b'U' if unquoted_url(bytes, at) => (b')', &mut unclosed[2]),
        _ => return at + 1,
    };
    if at < *unclosed {
        return at + 1;
    }
    let mut end = at + 1;
    while let Some(&byte) = bytes.get(end) {
        end += match byte {
            b'\\' => 2,
            b'\n' => break,
            _ if byte == close => return end + 1,
            _ => 1,
        };
    }
    *unclosed = end;
    at + 1
}

fn unquoted_url(bytes: &[u8], at: usize) -> bool {
    let in_name = bytes[..at].last().is_some_and(|byte| {
        byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_') || !byte.is_ascii()
    });
    !in_name
        && starts(&bytes[at..], b"url(")
        && !matches!(bytes[at + 4..].trim_ascii_start(), [b'"' | b'\'', ..])
}

fn starts(text: &[u8], word: &[u8]) -> bool {
    text.get(..word.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(word))
}

/// Where each comment of `css` is, also one that is never closed. The code of a `@shader` block
/// has `//` comments too, which may hold a lone brace.
pub fn comments(css: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    let bytes = css.as_bytes();
    let mut at = 0;
    let mut shader = None;
    let mut unclosed = [0; 3];
    std::iter::from_fn(move || {
        while let Some(&byte) = bytes.get(at) {
            let start = at;
            let rest = &bytes[at..];
            let close = match (byte, shader) {
                (b'/', _) if rest.starts_with(b"/*") => Some("*/"),
                (b'/', Some(1..)) if rest.starts_with(b"//") => Some("\n"),
                _ => None,
            };
            if let Some(close) = close {
                let inside = start + 2;
                at = css[inside..]
                    .find(close)
                    .map_or(css.len(), |len| inside + len + close.len());
                return Some(start..at);
            }
            shader = match (byte, shader) {
                (b'@', None) if starts(rest, b"@shader") => Some(0_usize),
                (b'{', Some(open)) => Some(open + 1),
                (b'}', Some(open)) => open.checked_sub(1).filter(|&open| open > 0),
                _ => shader,
            };
            at = past(bytes, at, &mut unclosed);
        }
        None
    })
}

/// `css` with each comment made spaces, newlines kept, and where a comment that is never closed
/// starts.
pub fn blank_comments(css: &str) -> (String, Option<usize>) {
    let mut out = String::with_capacity(css.len());
    let mut unclosed = None;
    let mut kept = 0;
    for at in comments(css) {
        out.push_str(&css[kept..at.start]);
        kept = at.end;
        let comment = &css[at];
        if comment
            .strip_prefix("/*")
            .is_some_and(|inside| !inside.ends_with("*/"))
        {
            unclosed = Some(out.len());
        }
        out.extend(comment.chars().map(|c| if c == '\n' { '\n' } else { ' ' }));
    }
    out.push_str(&css[kept..]);
    (out, unclosed)
}

/// Each byte of `text` outside strings and parentheses, a `)` that closes none, and each brace
/// outside strings: a `(` that is never closed ends with its block.
pub fn bare(text: &str) -> impl Iterator<Item = (usize, u8)> + '_ {
    let bytes = text.as_bytes();
    let mut next = 0;
    let mut depth = 0usize;
    let mut unclosed = [0; 3];
    std::iter::from_fn(move || {
        while let Some(&byte) = bytes.get(next) {
            let at = next;
            next = past(bytes, at, &mut unclosed);
            match byte {
                b'"' | b'\'' => {}
                b'(' => depth += 1,
                b')' if depth > 0 => depth -= 1,
                b'{' | b'}' => {
                    depth = 0;
                    return Some((at, byte));
                }
                _ if depth == 0 => return Some((at, byte)),
                _ => {}
            }
        }
        None
    })
}

/// The parts of a value, split by whitespace outside quotes and parentheses, so that
/// `rgb(1, 2, 3)` is one.
pub fn words(text: &str) -> Vec<&str> {
    let mut start = 0;
    let cuts = bare(text)
        .filter(|(_, byte)| byte.is_ascii_whitespace())
        .map(|(at, _)| at);
    cuts.chain([text.len()])
        .filter_map(|end| {
            let word = &text[start..end];
            start = end + 1;
            (!word.is_empty()).then_some(word)
        })
        .collect()
}

/// `text` before and after its first `byte` outside strings and parentheses: after a `(`, its
/// `)`.
pub fn split_once(text: &str, byte: u8) -> Option<(&str, &str)> {
    let (at, _) = bare(text).find(|&(_, found)| found == byte)?;
    Some((&text[..at], &text[at + 1..]))
}

/// The items of a comma-separated list, split outside strings and parentheses.
pub fn list(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = Some(text);
    std::iter::from_fn(move || {
        let (item, after) = split_once(rest?, b',').map_or((rest?, None), |(a, b)| (a, Some(b)));
        rest = after;
        Some(item.trim())
    })
}

/// The statements of `text`, which starts at byte `base` of its file, and where a block that is
/// never closed starts.
/// The most statements one text (or one block) is read as: a sheet holds at
/// most 4096 rules and 65536 properties, so past this the rest is left out
/// rather than held as a list of millions of tiny statements first.
const MOST_STATEMENTS: usize = 70_000;

pub fn statements(text: &str, base: usize) -> (Vec<Statement<'_>>, Option<usize>) {
    let mut found = Vec::new();
    let mut start = 0;
    let mut depth = 0usize;
    let mut open = 0;
    for (at, byte) in bare(text) {
        if found.len() >= MOST_STATEMENTS {
            return (found, None);
        }
        match byte {
            b';' if depth == 0 => {
                push(&mut found, text, base, start, at, None);
                start = at + 1;
            }
            b'{' => {
                if depth == 0 {
                    open = at;
                }
                depth += 1;
            }
            b'}' if depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    let body = (&text[open + 1..at], base + open + 1);
                    push(&mut found, text, base, start, open, Some(body));
                    start = at + 1;
                }
            }
            _ => {}
        }
    }
    if depth > 0 {
        let body = (&text[open + 1..], base + open + 1);
        push(&mut found, text, base, start, open, Some(body));
        return (found, Some(base + open));
    }
    if !text[start..].trim().is_empty() {
        push(&mut found, text, base, start, text.len(), None);
    }
    (found, None)
}

fn push<'a>(
    found: &mut Vec<Statement<'a>>,
    text: &'a str,
    base: usize,
    start: usize,
    end: usize,
    body: Option<(&'a str, usize)>,
) {
    let raw = &text[start..end];
    let head = raw.trim();
    if head.is_empty() && body.is_none() {
        return;
    }
    let at = base + start + (raw.len() - raw.trim_start().len());
    found.push(Statement { head, at, body });
}

/// One declaration of a block, where it starts: its name and value, or why it is none.
pub struct Said<'a> {
    pub at: usize,
    pub said: Result<(&'a str, &'a str), String>,
}

/// The declarations of a block body starting at byte `base`. A block inside it is none, whatever
/// it holds.
pub fn declarations(body: &str, base: usize) -> impl Iterator<Item = Said<'_>> {
    let (found, _) = statements(body, base);
    found.into_iter().map(|Statement { head, at, body }| {
        let said = match head.split_once(':') {
            _ if body.is_some() => {
                Err("a block holds declarations, not rules: there is no nesting".to_owned())
            }
            Some((name, value)) if !name.trim().is_empty() && !value.trim().is_empty() => {
                Ok((name.trim(), value.trim()))
            }
            _ => Err(format!("{head:?} is not `property: value`")),
        };
        Said { at, said }
    })
}

/// The modes a block of variables (and of rules) is read in.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Both,
    Dark,
    Light,
    /// Both appearances named at once (`.theme-dark.theme-light`, a light block inside a
    /// dark one): it holds in neither, and is not read as both.
    Never,
}

impl Scope {
    pub const fn includes(self, mode: ThemeMode) -> bool {
        matches!(
            (self, mode),
            (Self::Both, _) | (Self::Dark, ThemeMode::Dark) | (Self::Light, ThemeMode::Light)
        )
    }

    /// This scope inside `outer`: the modes both allow.
    pub const fn within(self, outer: Scope) -> Scope {
        match (outer, self) {
            (Scope::Both, scope) | (scope, Scope::Both) => scope,
            (Scope::Dark, Scope::Dark) => Scope::Dark,
            (Scope::Light, Scope::Light) => Scope::Light,
            _ => Scope::Never,
        }
    }
}

/// Whether a single simple selector token is a global/root or Discord theme scope token.
fn is_global_token(token: &str) -> bool {
    matches!(
        token,
        ":root"
            | "html"
            | "body"
            | "*"
            | "#app-mount"
            | ".theme-dark"
            | ".theme-light"
            | ".theme-darker"
            | ".theme-midnight"
            | ".visual-refresh"
            | ".app-focused"
    )
}

/// The scope of one selector made only of global or theme tokens (`:root.theme-dark`,
/// `html body.theme-light`), or `None` if it names an element.
fn classify_single_selector(selector: &str) -> Option<Scope> {
    let trimmed = selector.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut has_dark = false;
    let mut has_light = false;
    let mut any_token = false;
    for part in trimmed.split_ascii_whitespace() {
        if matches!(part, ">" | "+" | "~") {
            return None;
        }
        let lower = part.to_ascii_lowercase();
        let mut start = 0usize;
        let bytes = lower.as_bytes();
        for i in 1..bytes.len() {
            if matches!(bytes[i], b'.' | b'#' | b':') {
                let tok = &lower[start..i];
                if !is_global_token(tok) {
                    return None;
                }
                has_dark |= matches!(tok, ".theme-dark" | ".theme-darker" | ".theme-midnight");
                has_light |= tok == ".theme-light";
                start = i;
            }
        }
        let last = &lower[start..];
        if !is_global_token(last) {
            return None;
        }
        has_dark |= matches!(last, ".theme-dark" | ".theme-darker" | ".theme-midnight");
        has_light |= last == ".theme-light";
        any_token = true;
    }
    if !any_token {
        return None;
    }
    match (has_dark, has_light) {
        (true, false) => Some(Scope::Dark),
        (false, true) => Some(Scope::Light),
        (true, true) => Some(Scope::Never),
        (false, false) => Some(Scope::Both),
    }
}

/// The scope of a block whose every selector is a global or theme scope.
pub fn global_scope(selector_list: &str) -> Option<Scope> {
    selector_list
        .split(',')
        .all(|selector| classify_single_selector(selector).is_some())
        .then(|| classify_selector(selector_list))
        .flatten()
}

fn classify_selector(selector_list: &str) -> Option<Scope> {
    let mut want_dark = false;
    let mut want_light = false;
    for part in selector_list.split(',') {
        match classify_single_selector(part) {
            Some(Scope::Both) => {
                want_dark = true;
                want_light = true;
            }
            Some(Scope::Dark) => want_dark = true,
            Some(Scope::Light) => want_light = true,
            Some(Scope::Never) | None => {}
        }
    }
    match (want_dark, want_light) {
        (true, true) => Some(Scope::Both),
        (true, false) => Some(Scope::Dark),
        (false, true) => Some(Scope::Light),
        // Every selector named both appearances: the block holds in neither. (A selector
        // that names an element is not this function's to judge; `global_scope` refuses
        // the list first.)
        (false, false) => Some(Scope::Never),
    }
}

/// `value` without a trailing `!important` outside quotes and parentheses.
pub fn strip_important(value: &str) -> &str {
    let value = value.trim();
    bare(value)
        .filter(|&(_, byte)| byte == b'!')
        .last()
        .filter(|&(bang, _)| value[bang + 1..].trim().eq_ignore_ascii_case("important"))
        .map_or(value, |(bang, _)| value[..bang].trim())
}

/// The mode of an `@media` that asks for one color scheme and nothing else.
pub fn classify_media(selector: &str) -> Option<Scope> {
    let query = selector.to_ascii_lowercase();
    let query = query
        .strip_prefix("@media")?
        .replace(|c: char| c.is_ascii_whitespace(), "");
    match query.as_str() {
        "(prefers-color-scheme:dark)" => Some(Scope::Dark),
        "(prefers-color-scheme:light)" => Some(Scope::Light),
        _ => None,
    }
}

/// How deep blocks of a mode are read.
pub const MAX_MEDIA_DEPTH: usize = 8;

/// The variables a stylesheet declares in its blocks of a mode: those of both modes, of dark and
/// of light.
#[derive(Default)]
pub struct Declared {
    pub root: BTreeMap<String, String>,
    pub dark: BTreeMap<String, String>,
    pub light: BTreeMap<String, String>,
}

impl Declared {
    /// Adds the variables of `css` to those read before; a later one wins.
    pub fn read(&mut self, css: &str) {
        let (clean, _) = blank_comments(css);
        self.blocks(&clean, 0, Scope::Both);
    }

    fn blocks(&mut self, clean: &str, depth: usize, forced: Scope) {
        if depth > MAX_MEDIA_DEPTH {
            return;
        }
        for Statement { head, body, .. } in statements(clean, 0).0 {
            let (selector, Some((body, _))) = (head, body) else {
                continue;
            };
            if selector.starts_with('@') {
                if depth < MAX_MEDIA_DEPTH
                    && body.contains('{')
                    && let Some(media) = classify_media(selector)
                {
                    self.blocks(body, depth + 1, media.within(forced));
                }
                continue;
            }
            // Only a block whose every selector is a global or theme scope declares
            // variables for a mode. One that also names an element (`#nav, .theme-dark`,
            // `.theme-light, .foo`) sets them on that element, and taking them for the
            // mode's would leak them to every rule.
            let Some(scope) = global_scope(selector) else {
                continue;
            };
            let effective = scope.within(forced);
            let target = match effective {
                Scope::Never => continue,
                Scope::Both => &mut self.root,
                Scope::Dark => &mut self.dark,
                Scope::Light => &mut self.light,
            };
            for (name, raw) in declarations(body, 0).filter_map(|said| said.said.ok()) {
                if !name.starts_with("--")
                    || name.len() > 128
                    || name.contains([' ', '\t', '\r', '\n', '{', '}', '(', ')'])
                {
                    continue;
                }
                let value = strip_important(raw);
                // Bounded as they are gathered, since the map is cloned
                // for each mode and each value is copied into every
                // declaration that reads it: a theme's variables are
                // hundreds, each a colour or a length.
                if value.is_empty() || value.len() > 32_768 {
                    continue;
                }
                let name = name.to_ascii_lowercase();
                if target.len() >= 4096 && !target.contains_key(&name) {
                    continue;
                }
                target.insert(name, value.to_owned());
            }
            // Blocks of a mode nested in this one (`.theme-dark { :root { … } }`) declare
            // theirs inside this one's scope, as the rules reader reads them.
            if depth < MAX_MEDIA_DEPTH && body.contains('{') {
                self.blocks(body, depth + 1, effective);
            }
        }
    }

    /// The variables of `mode`: `under` (the theme's palette tokens), then those of both modes,
    /// then the mode's own.
    pub fn vars(
        &self,
        mode: ThemeMode,
        under: &BTreeMap<String, String>,
    ) -> BTreeMap<String, String> {
        let mut raw = under.clone();
        raw.extend(self.root.iter().map(|(k, v)| (k.clone(), v.clone())));
        let scoped = match mode {
            ThemeMode::Dark => &self.dark,
            ThemeMode::Light => &self.light,
        };
        raw.extend(scoped.iter().map(|(k, v)| (k.clone(), v.clone())));
        raw
    }
}

const MAX_VAR_DEPTH: usize = 16;
const MAX_VAR_BYTES: usize = 16_384;
/// The most expanded text one sheet's declarations may produce together:
/// one variable of 16 KB read by tens of thousands of declarations is
/// otherwise hundreds of megabytes of copying for values no property takes.
const MAX_EXPANDED: usize = 4 * 1024 * 1024;

/// Finds the first ASCII-case-insensitive `var(` call in `s` that is a call:
/// not inside a quoted string (`content: "var(--x)"` is text), and not the
/// tail of a longer function name (`myvar(--x)` is another function).
fn find_var_call(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut at = 0;
    let mut unclosed = [0; 3];
    while at + 4 <= bytes.len() {
        if matches!(bytes[at], b'"' | b'\'') {
            at = past(bytes, at, &mut unclosed);
            continue;
        }
        if bytes[at..at + 4].eq_ignore_ascii_case(b"var(")
            && !bytes[..at].last().is_some_and(|b| {
                b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_') || !b.is_ascii()
            })
        {
            return Some(at);
        }
        at += 1;
    }
    None
}

/// Why a `var()` has no value.
enum Unread {
    Why(String),
    /// More than `MAX_VAR_DEPTH` variables deep from where it was read, which a read from nearer
    /// the top may not be, so it is not kept and takes no fallback.
    Deep,
}

impl Unread {
    fn why(self) -> String {
        match self {
            Self::Why(why) => why,
            Self::Deep => format!("var() is not read more than {MAX_VAR_DEPTH} deep"),
        }
    }
}

/// A mode's variables with `var()` put in, as CSS reads them: one that refers to itself or to one
/// without a value has none, so `var()` takes its fallback.
pub struct Vars<'a> {
    raw: &'a BTreeMap<String, String>,
    /// Expanded bytes handed out so far, against [`MAX_EXPANDED`].
    spent: usize,
    read: BTreeMap<String, Result<String, String>>,
    /// The least number of variables above it each was too deep under.
    deep: BTreeMap<String, usize>,
    /// The variables being read, each for the one before it.
    open: Vec<String>,
}

impl<'a> Vars<'a> {
    pub const fn new(raw: &'a BTreeMap<String, String>) -> Self {
        Self {
            raw,
            spent: 0,
            read: BTreeMap::new(),
            deep: BTreeMap::new(),
            open: Vec::new(),
        }
    }

    /// `text` with each `var(--name, fallback)` put in.
    pub fn expand(&mut self, text: &str) -> Result<String, String> {
        let out = self.text(text, 0).map_err(Unread::why)?;
        self.spent = self.spent.saturating_add(out.len());
        if self.spent > MAX_EXPANDED {
            return Err("the sheet's var() values together are too long".to_owned());
        }
        Ok(out)
    }

    fn value(&mut self, name: &str) -> Result<String, Unread> {
        if let Some(at) = self.open.iter().position(|open| open == name) {
            for name in &self.open[at..] {
                self.read
                    .insert(name.clone(), Err(format!("{name} refers to itself")));
            }
        }
        if let Some(read) = self.read.get(name) {
            return read.clone().map_err(Unread::Why);
        }
        let raw = self
            .raw
            .get(name)
            .ok_or_else(|| Unread::Why(format!("no :root or [colors] defines {name}")))?;
        let above = self.open.len();
        if above >= self.deep.get(name).copied().unwrap_or(MAX_VAR_DEPTH) {
            return Err(Unread::Deep);
        }
        self.open.push(name.to_owned());
        let value = self.text(raw, 0);
        self.open.pop();
        match value {
            Err(Unread::Deep) => {
                self.deep.insert(name.to_owned(), above);
                Err(Unread::Deep)
            }
            value => {
                let value = value.map_err(Unread::why);
                self.read
                    .entry(name.to_owned())
                    .or_insert(value)
                    .clone()
                    .map_err(Unread::Why)
            }
        }
    }

    /// `text`, inside `nest` fallbacks.
    fn text(&mut self, text: &str, nest: usize) -> Result<String, Unread> {
        if nest == MAX_VAR_DEPTH {
            return Err(Unread::Why(Unread::Deep.why()));
        }
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(at) = find_var_call(rest) {
            out.push_str(&rest[..at]);
            let (inside, after) = split_once(&rest[at + 4..], b')')
                .ok_or_else(|| Unread::Why("`var(` without its `)`".to_owned()))?;
            let (name, fallback) = split_once(inside, b',')
                .map_or((inside, None), |(name, fallback)| (name, Some(fallback)));
            let value = self.value(&name.trim().to_ascii_lowercase());
            let value = match (value, fallback) {
                (Err(Unread::Why(_)), Some(fallback)) => self.text(fallback.trim(), nest + 1)?,
                (value, _) => value?,
            };
            // Held before the copy is made, not after: one variable's
            // value can be far longer than a declaration may become.
            if out.len() + value.len() > MAX_VAR_BYTES {
                return Err(Unread::Why(format!(
                    "a value longer than {} KB",
                    MAX_VAR_BYTES / 1024
                )));
            }
            out.push_str(&value);
            if out.len() > MAX_VAR_BYTES {
                return Err(Unread::Why(format!(
                    "a value longer than {} KB",
                    MAX_VAR_BYTES / 1024
                )));
            }
            rest = after;
        }
        out.push_str(rest);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quoted_or_longer_named_var_is_not_expanded() {
        let raw = BTreeMap::from([("--x".to_string(), "red".to_string())]);
        let mut vars = Vars::new(&raw);
        assert_eq!(vars.expand("\"var(--x)\"").unwrap(), "\"var(--x)\"");
        assert_eq!(vars.expand("myvar(--x)").unwrap(), "myvar(--x)");
        assert_eq!(vars.expand("var(--x)").unwrap(), "red");
    }

    #[test]
    fn statements_stop_at_the_most() {
        let css = "#a{}".repeat(MOST_STATEMENTS + 100);
        let (found, unclosed) = statements(&css, 0);
        assert_eq!(found.len(), MOST_STATEMENTS);
        assert_eq!(unclosed, None);
    }

    #[test]
    fn expanded_values_together_have_a_budget() {
        let raw = BTreeMap::from([("--big".to_string(), "x".repeat(16_000))]);
        let mut vars = Vars::new(&raw);
        let mut refused = false;
        for _ in 0..1_000 {
            if vars.expand("var(--big)").is_err() {
                refused = true;
                break;
            }
        }
        assert!(refused, "16 KB a thousand times is past the budget");
    }
}
