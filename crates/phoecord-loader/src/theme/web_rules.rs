//! The part of a web theme's CSS that is not colour variables: rules such as
//! `[class*="sidebar_"] { background: #111; }`, turned into element rules for the parts of
//! Discord that exist here under an ID.
//!
//! Only what can be told for sure is carried over: a selector whose class names are all known
//! ([`PARTS`]), and the declarations the element rules read that change how a part looks, not
//! where it is. Everything else is listed, so the user knows what a theme lost.

use super::elements::Elements;
use super::elements::read;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// The web client's class name (lower case, without its hash) → the element's ID.
pub const PARTS: &[(&str, &str)] = &[
    ("app", "app-body"),
    ("guilds", "rail-nav"),
    ("sidebar", "sidebar-nav"),
    ("sidebarlist", "sidebar-nav"),
    ("privatechannels", "dm-list"),
    ("panels", "user-panels"),
    ("chat", "chat-pane"),
    ("chatcontent", "chat-pane"),
    ("messageswrapper", "chat-messages-document"),
    ("channeltextarea", "composer-area"),
    ("titlewrapper", "channel-header"),
    ("subtitlecontainer", "channel-header"),
    ("titlebar", "title-bar"),
    ("typewindows", "title-bar"),
    ("members", "member-list-aside"),
    ("memberswrap", "member-list-aside"),
    ("userpopout", "profile-popout"),
    ("userpopoutouter", "profile-popout"),
    ("emojipicker", "emoji-picker-dialog"),
    ("peoplecolumn", "friends-main"),
    ("nowplayingcolumn", "friends-active-now"),
    ("profilepanel", "dm-profile-aside"),
];

/// An `aria-label` (lower case) of the web client → the element's ID.
const LABELS: &[(&str, &str)] = &[
    ("servers", "rail-nav"),
    ("servers sidebar", "rail-nav"),
    ("members", "member-list-aside"),
];

/// The declarations carried over.
const PROPS: &[&str] = &[
    "background",
    "background-color",
    "color",
    "border",
    "border-color",
    "border-width",
    "border-top-width",
    "border-right-width",
    "border-bottom-width",
    "border-left-width",
    "border-radius",
    "border-top-left-radius",
    "border-top-right-radius",
    "border-bottom-left-radius",
    "border-bottom-right-radius",
    "opacity",
    "display",
    "backdrop-filter",
];

/// The most rules taken and names listed from one file.
const MOST: usize = 500;
/// The longest declaration value carried over, and the most element-rule
/// CSS written: a colour, a radius or a blur is a few dozen bytes, so a
/// value orders of magnitude longer is not one of those.
const LONGEST_VALUE: usize = 1024;
const MOST_CSS: usize = 256 * 1024;

/// What [`translate`] made of a CSS file.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct WebRules {
    /// Element rules for a theme's `[elements]` `css`; empty when there is none.
    pub css: String,
    /// How many selectors got a rule.
    pub count: usize,
    /// Selectors and at-rules with no place here, once each, in file order.
    pub not_applied: Vec<String>,
    /// Declarations of a selector that did apply which did not (`selector: property`).
    pub dropped: Vec<String>,
    /// The custom properties the rules read.
    pub used: BTreeSet<String>,
}

/// What a walk of one file carries with it: the rules being made, what has
/// already been listed (so listing is not a scan of the list each time),
/// and what `kept` answered for a declaration already read (so a block
/// repeated under many selectors, or in many rules, is parsed once).
struct Walk {
    out: WebRules,
    listed: HashSet<String>,
    dropped_seen: HashSet<String>,
    kept: HashMap<(String, String), bool>,
}

impl Walk {
    fn add(&mut self, item: String) {
        if self.out.not_applied.len() < MOST && self.listed.insert(item.clone()) {
            self.out.not_applied.push(item);
        }
    }

    fn drop(&mut self, item: String) {
        if self.out.dropped.len() < MOST && self.dropped_seen.insert(item.clone()) {
            self.out.dropped.push(item);
        }
    }

    /// Whether the most rules have been taken: the walk stops there,
    /// rather than reading the rest of the file only to list it.
    fn full(&self) -> bool {
        self.out.count >= MOST || self.out.css.len() >= MOST_CSS
    }
}

/// `text` on one line, short enough to be listed.
fn short(text: &str) -> String {
    let one = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out: String = one.chars().take(80).collect();
    if out.len() < one.len() {
        out.push('…');
    }
    out
}

/// The rules of `css` (comments, `!important` and all) that carry over. `vars` are the file's own
/// custom properties for the dark appearance (and both), `light_vars` those as the light
/// appearance sees them, `colors` the palette it became (`var()` of any is read, each rule with
/// its own appearance's variables, so a light-only variable never colours a dark rule).
pub fn translate(
    css: &str,
    vars: &BTreeMap<String, String>,
    light_vars: &BTreeMap<String, String>,
    colors: &BTreeMap<String, String>,
) -> WebRules {
    let (clean, _) = read::blank_comments(css);
    let out = WebRules::default();
    let palette: BTreeMap<String, String> = colors
        .iter()
        .map(|(k, v)| (format!("--{k}"), v.clone()))
        .collect();
    let mut walk = Walk {
        out,
        listed: HashSet::new(),
        dropped_seen: HashSet::new(),
        kept: HashMap::new(),
    };
    walk_rules(&clean, Mode::Both, 0, vars, light_vars, &palette, &mut walk);
    walk.out
}

/// The statements of `css`, inside `inherited` (a `.theme-dark` block or a colour-scheme
/// `@media` around them).
fn walk_rules(
    css: &str,
    inherited: Mode,
    depth: usize,
    vars: &BTreeMap<String, String>,
    light_vars: &BTreeMap<String, String>,
    palette: &BTreeMap<String, String>,
    walk: &mut Walk,
) {
    if depth > 32 || walk.full() {
        return;
    }
    for statement in read::statements(css, 0).0 {
        if walk.full() {
            return;
        }
        let head = statement.head.trim();
        let Some((body, _)) = statement.body else {
            // `@import` is counted by the caller.
            continue;
        };
        if head.starts_with('@') {
            // A colour-scheme `@media` is a block of that appearance; any other at-rule
            // (a width `@media`, `@supports`, …) has no place here.
            let scoped = read::classify_media(head).and_then(|scope| {
                let mode = match scope {
                    read::Scope::Both => Mode::Both,
                    read::Scope::Dark => Mode::Dark,
                    read::Scope::Light => Mode::Light,
                    read::Scope::Never => return None,
                };
                inherited.and(mode)
            });
            match scoped {
                Some(mode) => walk_rules(body, mode, depth + 1, vars, light_vars, palette, walk),
                None => walk.add(short(head)),
            }
            continue;
        }
        // A block of one appearance holding rules (`.theme-dark { .panels_… { … } }`):
        // the rules inside are that appearance's.
        if body.contains('{')
            && let Some(scope) = read::global_scope(head)
        {
            let mode = match scope {
                read::Scope::Both => Some(inherited),
                read::Scope::Dark => inherited.and(Mode::Dark),
                read::Scope::Light => inherited.and(Mode::Light),
                read::Scope::Never => None,
            };
            match mode {
                Some(mode) => walk_rules(body, mode, depth + 1, vars, light_vars, palette, walk),
                None => walk.add(short(head)),
            }
            continue;
        }
        let decls: Vec<(String, String)> = read::declarations(body, 0)
            .filter_map(|d| {
                let (name, value) = d.said.ok()?;
                Some((
                    name.trim().to_string(),
                    read::strip_important(value.trim()).trim().to_string(),
                ))
            })
            .filter(|(name, value)| !name.starts_with("--") && !value.is_empty())
            .collect();
        if decls.is_empty() {
            continue;
        }
        // The block is read once for each appearance its selectors turn
        // out to need, not once per selector: a list of a thousand
        // selectors over one block used to resolve and re-parse every
        // declaration a thousand times.
        let mut prepared: [Option<(String, Vec<String>)>; 2] = [None, None];
        for selector in read::list(head) {
            if walk.full() {
                return;
            }
            let selector = selector.trim();
            let Some(target) = target(selector, inherited) else {
                walk.add(short(selector));
                continue;
            };
            let light = target.mode == Mode::Light;
            let (block, dropped) = prepared[usize::from(light)].get_or_insert_with(|| {
                prepare(&decls, if light { light_vars } else { vars }, palette, walk)
            });
            let (block, dropped) = (block.clone(), dropped.clone());
            for name in &dropped {
                walk.drop(format!("{}: {name}", short(selector)));
            }
            if block.is_empty() {
                walk.add(short(selector));
                continue;
            }
            let hover = if target.hover { ":hover" } else { "" };
            let rule = format!("#{}{hover} {{ {block}}}\n", target.id);
            if walk.out.css.len() + rule.len() > MOST_CSS {
                return;
            }
            // A rule for one appearance only stays inside that appearance's block, in file
            // order: written bare, a `.theme-dark` rule would apply in the light one too.
            match target.mode {
                Mode::Both => walk.out.css.push_str(&rule),
                Mode::Dark => walk
                    .out
                    .css
                    .push_str(&format!(".theme-dark {{\n{rule}}}\n")),
                Mode::Light => walk
                    .out
                    .css
                    .push_str(&format!(".theme-light {{\n{rule}}}\n")),
            }
            walk.out.count += 1;
        }
    }
}

/// One block read for one appearance: the declarations carried over, as
/// element-rule CSS, and the names of those left out. A property written
/// twice is read as CSS reads it, the last one winning, so at most one
/// declaration per carried property is ever resolved or parsed, however
/// long the block is; a property that is not carried is named, not read.
fn prepare(
    decls: &[(String, String)],
    vars: &BTreeMap<String, String>,
    palette: &BTreeMap<String, String>,
    walk: &mut Walk,
) -> (String, Vec<String>) {
    let mut carried: Vec<(String, String)> = Vec::new();
    let mut dropped: Vec<String> = Vec::new();
    let mut dropped_seen: HashSet<String> = HashSet::new();
    for (name, value) in decls {
        let name = name.to_ascii_lowercase();
        if !PROPS.contains(&name.as_str()) {
            if dropped.len() < MOST && dropped_seen.insert(name.clone()) {
                dropped.push(name);
            }
            continue;
        }
        carried.retain(|(known, _)| *known != name);
        carried.push((name, value.clone()));
    }
    let mut block = String::new();
    for (name, value) in &carried {
        if value.len() > LONGEST_VALUE {
            dropped.push(name.clone());
            continue;
        }
        let value = super::import::resolve(value, vars, &mut walk.out.used);
        let known = walk.kept.get(&(name.clone(), value.clone())).copied();
        let kept = match known {
            Some(kept) => kept,
            None => {
                let kept = value.len() <= LONGEST_VALUE && kept(name, &value, palette);
                if walk.kept.len() < 4096 {
                    walk.kept.insert((name.clone(), value.clone()), kept);
                }
                kept
            }
        };
        if kept {
            block.push_str(&format!("{name}: {value}; "));
        } else {
            dropped.push(name.clone());
        }
    }
    (block, dropped)
}

/// Whether the element rules read `name: value`, and it cannot make a part unusable.
fn kept(name: &str, value: &str, palette: &BTreeMap<String, String>) -> bool {
    // A value that came out of a `var()` fallback can hold what a declaration
    // itself could not (`;`, braces): written into the theme it would end
    // this rule and start one of its own, for an element no part names.
    if !PROPS.contains(&name) || value.contains(['\'', ';', '{', '}']) {
        return false;
    }
    match name {
        "display" => value == "none",
        // A part faded out on the web comes back on a hover that is not carried over.
        "opacity" => value.parse::<f32>().is_ok_and(|o| (0.3..=1.0).contains(&o)),
        _ => {
            let sheet = Elements::parse(&[format!("#x {{ {name}: {value}; }}")], palette);
            sheet.problems.is_empty() && !sheet.dark.rules.is_empty()
        }
    }
}

/// The appearance a selector is for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Both,
    Dark,
    Light,
}

impl Mode {
    /// This appearance inside `other`: `None` when the two can never hold at once
    /// (`.theme-light` inside `.theme-dark`).
    fn and(self, other: Mode) -> Option<Mode> {
        match (self, other) {
            (Mode::Both, mode) | (mode, Mode::Both) => Some(mode),
            (mode, other) if mode == other => Some(mode),
            _ => None,
        }
    }
}

struct Target {
    id: &'static str,
    hover: bool,
    mode: Mode,
}

/// Cuts `selector` at its combinators, keeping brackets and quotes whole; `None` for a sibling
/// combinator.
fn compounds(selector: &str) -> Option<Vec<String>> {
    let mut out = Vec::new();
    let mut part = String::new();
    let mut depth = 0usize;
    let mut quote = None;
    for c in selector.chars() {
        if let Some(q) = quote {
            part.push(c);
            if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => quote = Some(c),
            '[' | '(' => depth += 1,
            ']' | ')' => depth = depth.saturating_sub(1),
            '+' | '~' if depth == 0 => return None,
            c if depth == 0 && (c.is_whitespace() || c == '>') => {
                if !part.is_empty() {
                    out.push(std::mem::take(&mut part));
                }
                continue;
            }
            _ => {}
        }
        part.push(c);
    }
    if !part.is_empty() {
        out.push(part);
    }
    Some(out)
}

/// A class name without the hash the web client's build adds (`panels_c48ade`, `panels-2PC5Qz`).
fn stem(class: &str) -> String {
    let stem = class.split(['_', '-']).next().unwrap_or_default();
    stem.to_ascii_lowercase()
}

/// One compound: the ID its class names all stand for (`None` for a part every selector may start
/// with, such as `.theme-dark`), whether it is hovered, and the appearance it names, if any.
/// One naming both appearances (`.theme-dark.theme-light`) is none: it can never hold.
fn compound(text: &str) -> Option<(Option<&'static str>, bool, Option<Mode>)> {
    let (mut id, mut hover, mut mode, mut global) = (None, false, None::<Mode>, false);
    let mut rest = text;
    let tag: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect();
    match tag.to_ascii_lowercase().as_str() {
        "html" | "body" => global = true,
        "" | "div" | "nav" | "section" | "main" | "aside" | "header" | "form" => {}
        _ => return None,
    }
    rest = &rest[tag.len()..];
    while !rest.is_empty() {
        let found: Option<&'static str> = if let Some(after) = rest.strip_prefix('.') {
            let len = after
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
                .unwrap_or(after.len());
            let class = &after[..len];
            rest = &after[len..];
            match class {
                "visual-refresh" => {
                    global = true;
                    continue;
                }
                "theme-dark" | "theme-darker" | "theme-midnight" | "theme-light" => {
                    global = true;
                    let named = if class == "theme-light" {
                        Mode::Light
                    } else {
                        Mode::Dark
                    };
                    mode = Some(match mode {
                        None => named,
                        Some(mode) => mode.and(named)?,
                    });
                    continue;
                }
                _ => Some(lookup(PARTS, &stem(class))?),
            }
        } else if let Some(after) = rest.strip_prefix('[') {
            let end = after.find(']')?;
            let inner = &after[..end];
            rest = &after[end + 1..];
            let (name, value) = inner.split_once('=')?;
            let name = name.trim_end_matches(['*', '^', '|']).trim();
            let value = value.trim().trim_matches(['"', '\'']);
            match name {
                "class" => Some(lookup(PARTS, &stem(value.trim_start_matches('.')))?),
                "aria-label" => Some(lookup(LABELS, &value.to_ascii_lowercase())?),
                _ => return None,
            }
        } else if let Some(after) = rest.strip_prefix(":hover") {
            rest = after;
            hover = true;
            continue;
        } else if let Some(after) = rest.strip_prefix(":root") {
            rest = after;
            global = true;
            continue;
        } else {
            rest = rest.strip_prefix("#app-mount")?;
            global = true;
            continue;
        };
        if id.is_some() && id != found {
            return None;
        }
        id = found;
    }
    (id.is_some() || global).then_some((id, hover, mode))
}

fn lookup(table: &[(&str, &'static str)], name: &str) -> Option<&'static str> {
    table.iter().find(|(k, _)| *k == name).map(|(_, id)| *id)
}

/// Where a selector's rule goes: its last part's ID, when every part before it is one known
/// here, in the appearance the selector and its block together name.
fn target(selector: &str, inherited: Mode) -> Option<Target> {
    let parts = compounds(selector)?;
    let mut mode = inherited;
    let mut last = None;
    for (n, part) in parts.iter().enumerate() {
        let (id, hover, named) = compound(part)?;
        if let Some(named) = named {
            mode = mode.and(named)?;
        }
        let is_last = n + 1 == parts.len();
        if hover && !is_last {
            return None;
        }
        if is_last {
            last = id.map(|id| (id, hover));
        }
    }
    let (id, hover) = last?;
    Some(Target { id, hover, mode })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(css: &str) -> WebRules {
        let vars = BTreeMap::from([("accent".to_string(), "#ff0080".to_string())]);
        translate(css, &vars, &vars, &BTreeMap::new())
    }

    #[test]
    fn known_parts_become_element_rules() {
        let r = run(
            r#"[class*="guilds_"] { background: #111 !important; width: 90px; }
               .panels_c48ade:hover, .sidebar-2K8pFh { border-radius: 16px; }
               .theme-dark [class^="chat_"] { background-color: var(--accent); }
               nav[aria-label="Servers sidebar"] { display: none; }"#,
        );
        assert_eq!(
            r.css,
            "#rail-nav { background: #111; }\n\
             #user-panels:hover { border-radius: 16px; }\n\
             #sidebar-nav { border-radius: 16px; }\n\
             .theme-dark {\n#chat-pane { background-color: #ff0080; }\n}\n\
             #rail-nav { display: none; }\n"
        );
        assert_eq!(r.count, 5);
        assert!(r.not_applied.is_empty(), "{:?}", r.not_applied);
        assert_eq!(r.dropped, [r#"[class*="guilds_"]: width"#]);
        // The rules load without a complaint.
        let sheet = Elements::parse(&[r.css], &BTreeMap::new());
        assert!(sheet.problems.is_empty(), "{:?}", sheet.problems);
        assert_eq!(sheet.dark.rules.len(), 5);
        assert_eq!(sheet.light.rules.len(), 4, "the dark rule is not light's");
    }

    #[test]
    fn a_var_fallback_cannot_end_the_rule_and_start_another() {
        // The fallback is read as one value, so it can hold what a
        // declaration could not: it must not reach the theme as CSS.
        let r = run(
            "[class*=\"chat_\"] { color: var(--missing, #fff; } #sidebar-nav { display: none; } .x { color: #000); opacity: 2; }",
        );
        assert!(!r.css.contains("#sidebar-nav"), "{}", r.css);
        assert!(!r.css.contains("opacity"), "{}", r.css);
        let sheet = Elements::parse(&[r.css], &BTreeMap::new());
        let sidebar =
            super::super::elements::selector::Selector::parse("#sidebar-nav").expect("selector");
        assert!(
            sheet.dark.rules.iter().all(|rule| rule.selector != sidebar),
            "{:?}",
            sheet.dark.rules
        );
    }

    #[test]
    fn light_rules_stay_light() {
        let r = run(".theme-light .panels_a1b2c3 { color: #000; }");
        assert_eq!(r.css, ".theme-light {\n#user-panels { color: #000; }\n}\n");
    }

    /// Dark-only rules are dark-only however they are written: a `.theme-dark` ancestor, a
    /// block of it, or a colour-scheme `@media`. One naming both appearances never holds.
    #[test]
    fn dark_rules_stay_dark_however_they_are_written() {
        let r = run(".theme-dark .panels_a { color: #111; }\n\
             .theme-darker .panels_a { color: #222; }\n\
             .theme-dark { .sidebar_a { color: #333; } }\n\
             @media (prefers-color-scheme: dark) { .chat_a { color: #444; } }\n\
             @media (prefers-color-scheme: light) { .chat_a { color: #555; } }\n\
             .theme-dark.theme-light .panels_a { color: #666; }\n\
             .theme-dark .theme-light .panels_a { color: #777; }\n\
             .panels_a { color: #888; }");
        let sheet = Elements::parse(std::slice::from_ref(&r.css), &BTreeMap::new());
        assert!(sheet.problems.is_empty(), "{:?}", sheet.problems);
        // Each coloured rule derives one more for its text, so five dark rules are ten
        // and the two light ones four.
        assert_eq!(sheet.dark.rules.len(), 10, "{}", r.css);
        assert_eq!(sheet.light.rules.len(), 4, "{}", r.css);
        assert_eq!(r.not_applied.len(), 2, "{:?}", r.not_applied);
    }

    #[test]
    fn what_cannot_be_told_is_listed() {
        let r = run(r#"[class*="name_"] { color: red; }
               .panels_c48ade .name_1234ab { color: #fff; }
               .sidebar_a.hasNotice_b { color: #fff; }
               ::-webkit-scrollbar { width: 4px; }
               .chat_1:hover .members_2 { color: #fff; }
               .panels_1 + .chat_2 { color: #fff; }
               @media (max-width: 800px) { .chat_1 { color: #fff; } }
               .chat_1 { width: 10px; }
               :root { --accent: #000; }"#);
        assert!(r.css.is_empty(), "{}", r.css);
        assert_eq!(r.not_applied.len(), 8, "{:?}", r.not_applied);
        assert_eq!(r.dropped, [".chat_1: width"]);
    }

    #[test]
    fn a_picture_or_a_faded_part_is_left_out() {
        let r = run(".chat_1 { background: url(x.png); opacity: 0; color: #fff; }");
        assert_eq!(r.css, "#chat-pane { color: #fff; }\n");
        assert_eq!(r.dropped.len(), 2);
    }

    /// A long selector list over a long block is read once, a property
    /// written twice is read as the last one, and the walk stops at the
    /// most rules instead of reading the rest of the file to list it.
    #[test]
    fn a_long_list_over_a_long_block_is_read_once_and_stops_at_the_most() {
        let selectors = (0..2000)
            .map(|n| format!(".panels_{n}"))
            .collect::<Vec<_>>()
            .join(", ");
        let block = format!("{}color: #111; color: #fff;", "width: 1px; ".repeat(5000));
        let r = run(&format!("{selectors} {{ {block} }}"));
        assert_eq!(r.count, MOST);
        assert_eq!(r.css.matches("#user-panels").count(), MOST);
        assert!(r.css.contains("color: #fff;"), "{}", &r.css[..80]);
        assert!(!r.css.contains("#111"));
        assert_eq!(
            r.dropped.len(),
            MOST,
            "listed once per selector, to the cap"
        );
        // A value far longer than a colour is left out, not parsed.
        let r = run(&format!(".chat_1 {{ background: {}; }}", "x".repeat(5000)));
        assert!(r.css.is_empty());
        assert_eq!(r.dropped, [".chat_1: background"]);
    }

    #[test]
    fn every_part_has_an_element_the_built_in_themes_recorded() {
        let paths = [
            include_str!("midnight/element-paths.txt"),
            include_str!("system24/element-paths.txt"),
            include_str!("modern_glass/element-paths.txt"),
        ]
        .concat();
        for (_, id) in PARTS {
            assert!(
                paths
                    .split([' ', '>', '\n'])
                    .any(|p| p == *id || p.strip_prefix(id).is_some_and(|r| r.starts_with(':'))),
                "{id} was never recorded"
            );
        }
    }
}
