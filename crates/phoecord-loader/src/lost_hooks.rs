//! The card after a Discord update: which of the user's plugins are off, or work only in part,
//! because hooks were not found on this build.
//!
//! Every hook that stays out already says so in `loader.log`. [`heard`] sees each of those lines
//! and keeps what stands before the colon: a plugin's id, or a surface of [`SURFACES`] that
//! several plugins draw on. A line about a choice (a skip, a setting, a part another OS does not
//! have) is left out.
//!
//! [`start`]'s thread shows one card per start, only when the running build is one this PhoeCord
//! does not know ([`new_build`]: on a known build a missing hook is not Discord's update) and at
//! least one plugin that is on lost something. The card is a plugin card of [`crate::ui::modal`];
//! where no card can be drawn, the system's notification says it.
//!
//! For a live look: `PHOECORD_LOST_TEST=1` shows the card on any build and counts the parts
//! `PHOECORD_SKIP` leaves out.

use crate::log::Logger;
use crate::supported::Manifest;
use crate::ui::modal::{Outgoing, SharedSink};
use crate::ui::system::{Desktop, System as _};
use phoecord_core::modal::ButtonTone;
use phoecord_core::{Modal, ModalButton, ModalItem};
use phoecord_i18n::{Args, Localizer};
use phoecord_transport::config::{Config, Paths};
use phoecord_transport::modal::ModalSink as _;
use std::collections::BTreeSet;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// The environment variable of a live look.
pub const TEST: &str = "PHOECORD_LOST_TEST";

/// Who the card belongs to: not a plugin, so what the user does with it comes to [`own`].
const OWNER: &str = "phoecord.lost_hooks";
const CARD: &str = "lost-hooks";
/// The most plugins the card names; the rest are counted.
const NAMED: usize = 12;
/// How often the lines heard are looked at.
const POLL: Duration = Duration::from_secs(1);
/// How long no new line has to come before the card is made.
const QUIET: Duration = Duration::from_secs(8);
/// How long the card has to be possible. Then the system's notification says it.
const NO_WINDOW: Duration = Duration::from_secs(60);
/// After this long nothing more is waited for: hooks go in at the start.
const GIVE_UP: Duration = Duration::from_secs(10 * 60);

/// The builds the site lists as supported: the file a release changes when it adds one.
const BUILDS: &str = include_str!("../../../site/src/lib/builds.ts");

/// Plugins with an entry in a right-click menu.
const MENU: &[&str] = &[
    "copy_emoji_markdown",
    "copy_file_contents",
    "copy_user_urls",
    "direct_file_download",
    "expression_manager",
    "message_logger",
    "permissions_viewer",
    "pin_dms",
    "quick_mention",
    "quick_reply",
    "reverse_image_search",
    "review_db",
    "silent_delete",
    "translate",
    "view_icons",
    "view_raw",
    "voice_download",
    "voice_messages",
];
const CHAT_BAR: &[&str] = &[
    "fake_deafen",
    "quick_reply",
    "silent_message_toggle",
    "silent_typing",
    "spoiler_mode",
    "translate",
    "voice_messages",
];
const MESSAGE_ROWS: &[&str] = &[
    "anti_rickroll",
    "edit_users",
    "fake_nitro",
    "irc_colors",
    "message_latency",
    "message_logger",
    "reply_timestamp",
    "shiki_codeblocks",
    "show_timeout_duration",
    "staff_tags",
    "timezone_db",
    "translate",
    "user_messages_pronouns",
    "who_reacted",
];
const NAMES: &[&str] = &[
    "better_activities",
    "force_owner_crown",
    "show_hidden_things",
    "show_me_your_name",
];
const TYPING: &[&str] = &["no_typing_animation", "typing_tweaks"];

/// What a line's start stands for when it is not a plugin's id.
const SURFACES: &[(&str, &[&str])] = &[
    ("account panel profile", &["account_panel_server_profile"]),
    ("attachment size", &["fix_images_quality"]),
    ("avatar clicks", &["view_icons"]),
    ("call timer", &["call_timer"]),
    ("character counter", &["character_counter"]),
    ("chat bar", CHAT_BAR),
    ("context menu", MENU),
    ("dm name", &["user_voice_show"]),
    ("edit box", &["add_attachments"]),
    ("gif provider selector", &["gif_provider_switcher"]),
    ("image zoom", &["image_zoom"]),
    ("lists", &["pin_dms"]),
    ("media buttons", &["picture_in_picture"]),
    ("member count", &["member_count"]),
    (
        "member nodes",
        &["platform_indicators", "staff_tags", "user_voice_show"],
    ),
    ("member rows", &["platform_indicators"]),
    (
        "message header",
        &[
            "edit_users",
            "irc_colors",
            "staff_tags",
            "user_messages_pronouns",
        ],
    ),
    ("message row clicks", &["message_click_actions"]),
    ("message rows", MESSAGE_ROWS),
    ("names", NAMES),
    (
        "open server",
        &[
            "account_panel_server_profile",
            "force_owner_crown",
            "show_hidden_things",
            "staff_tags",
        ],
    ),
    (
        "panel buttons",
        &["game_activity_toggle", "voice_time_machine"],
    ),
    ("phones in every status", &["platform_indicators"]),
    (
        "picture_hook",
        &[
            "always_animate",
            "decor",
            "edit_users",
            "sticker_server_icons",
            "usrbg",
        ],
    ),
    ("profile backgrounds", &["usrbg"]),
    ("profile surface", crate::ui::profile::PLUGINS),
    ("radial status", &["radial_status"]),
    ("role dots", &["better_role_dot"]),
    ("role pills button", &["permissions_viewer"]),
    ("role_color_header", &["role_color_everywhere"]),
    ("role_color_voice", &["role_color_everywhere"]),
    ("role_color_voice_list", &["role_color_everywhere"]),
    (
        "server list",
        &["read_all_notifications_button", "server_list_indicators"],
    ),
    ("server row", &["horizontal_server_list"]),
    ("sounds", &["custom_sounds"]),
    ("spotify player", &["spotify_controls"]),
    ("stream codecs", &["stream_codec_selector"]),
    ("streamer mode", &["streamer_mode_on_stream"]),
    (
        "title bar buttons",
        &["channel_tabs", "collapsible_ui", "quest_master", "rmcord"],
    ),
    ("typing line", TYPING),
    ("typing rows", &["typing_indicator"]),
    ("voice icon", &["user_voice_show"]),
    ("volume booster", &["volume_booster"]),
];

/// The surfaces a view's wrap draws (`view wrap: <signature> off`), by the signature's start. A
/// further copy of a render (`_2`) that a build does not have is not a loss.
const VIEWS: &[(&str, &[&str])] = &[
    (
        "account_panel",
        &["call timer", "panel buttons", "spotify player"],
    ),
    ("avatar", &["avatar clicks", "radial status"]),
    ("banner", &["avatar clicks"]),
    ("channel_row", &["typing rows"]),
    ("composer", &["chat bar"]),
    ("dm_row", &["lists", "dm name"]),
    ("edit_field", &["edit box"]),
    ("gif_picker", &["gif provider selector"]),
    ("media_viewer", &["image zoom"]),
    ("member_row", &["member rows"]),
    ("message_row", &["message rows", "message row clicks"]),
    ("profile_roles", &["role pills button", "role dots"]),
    ("profile", &["profile surface"]),
    ("server_tooltip", &["member count"]),
    ("typing", &["typing line"]),
    ("video_player", &["media buttons"]),
    ("window_chrome", &["title bar buttons"]),
];

/// A line with one of these is about a choice or a platform, not about Discord's build.
const NOT_DISCORD: &[&str] = &[
    "PHOECORD_",
    "skipped",
    "not run on a Mac",
    "not readable",
    "not started by",
    "Windows only",
    "Windows x64 only",
    "Linux only",
    "until they are seen",
    "keeps every emoji",
    "neither TypingTweaks",
    // Pictures that stay glyphs: the plugin works.
    "icons off",
    // Entries that stay, only not grouped.
    "submenus off",
    "glyphs only,",
];

/// A part of a surface that fewer plugins draw on than the whole of it.
const PARTS: &[(&str, &str)] = &[
    ("message rows: body", "message_logger"),
    ("names: activity pictures", "better_activities"),
];

static HEARD: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// The plugins `key` stands for; a built-in plugin's id stands for itself.
fn plugins_of<'a>(key: &'a str, builtin: &BTreeSet<String>) -> Vec<&'a str> {
    if let Some((_, plugins)) = SURFACES.iter().find(|(k, _)| *k == key) {
        plugins.to_vec()
    } else if builtin.contains(key) || key == crate::hooks::behaviour::ID {
        vec![key]
    } else {
        Vec::new()
    }
}

fn surface(name: &str) -> bool {
    SURFACES.iter().any(|(k, _)| *k == name)
}

/// The keys of one log line: what it says is off. `skips` counts the parts left out by
/// `PHOECORD_SKIP` too.
fn keys(line: &str, skips: bool) -> Vec<String> {
    let Some((head, rest)) = line.split_once(": ") else {
        return Vec::new();
    };
    // Only what stands before a bracket says what happened: `patched (taskbar badge off)` is a
    // success.
    let status = rest.split(" (").next().unwrap_or(rest);
    let off = status == "off"
        || status.starts_with("off ")
        || status.starts_with("off,")
        || status.ends_with(" off")
        || status.contains(" off, ");
    let skip = skips && (rest.contains("PHOECORD_SKIP") || rest.contains("skipped"));
    if !off || (!skip && NOT_DISCORD.iter().any(|w| line.contains(w))) {
        return Vec::new();
    }
    if let Some((_, plugin)) = PARTS.iter().find(|(start, _)| line.starts_with(start)) {
        return vec![plugin.to_string()];
    }
    if head == "view wrap" {
        let view = rest.split_whitespace().next().unwrap_or_default();
        if view == "profile" {
            return vec!["profile surface".into()];
        }
        if rest.starts_with("member rows") {
            return vec!["member rows".into()];
        }
        return view
            .strip_suffix("_render")
            .and_then(|v| {
                let v = v.strip_suffix("_buttons").unwrap_or(v);
                VIEWS.iter().find(|(start, _)| *start == v)
            })
            .map(|(_, surfaces)| surfaces.iter().map(|s| s.to_string()).collect())
            .unwrap_or_default();
    }
    head.split(", ")
        .map(|one| {
            // `<plugin> <part>: off` names the plugin first.
            let first = one.split(' ').next().unwrap_or(one);
            if surface(one) { one } else { first }.to_string()
        })
        .collect()
}

/// Every line of the loader's log passes here.
pub fn heard(line: &str) {
    let found = keys(line, testing());
    if !found.is_empty() {
        HEARD
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(found);
    }
}

fn testing() -> bool {
    std::env::var_os(TEST).is_some_and(|v| v == "1")
}

/// Whether `build` is one this PhoeCord does not list as supported.
pub fn new_build(build: &str) -> bool {
    !BUILDS.contains(&format!("\"{build}\""))
        && !Manifest::builtin().desktop.values().any(|v| v == build)
}

/// The plugins that are on among those `keys` stand for, each once.
fn affected(keys: &BTreeSet<String>, enabled: impl Fn(&str) -> bool) -> Vec<String> {
    let builtin: BTreeSet<String> = phoecord_plugins::builtin()
        .iter()
        .map(|p| p.manifest().id.clone())
        .collect();
    let ids: BTreeSet<&str> = keys.iter().flat_map(|k| plugins_of(k, &builtin)).collect();
    ids.into_iter()
        .filter(|id| enabled(id))
        .map(str::to_string)
        .collect()
}

/// The card's words.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Words {
    title: String,
    body: String,
    plugins: String,
    later: String,
    more: String,
    close: String,
}

fn words(tr: &Localizer, names: &[String]) -> Words {
    let mut plugins = names[..names.len().min(NAMED)].join(", ");
    if names.len() > NAMED {
        let mut args = Args::new();
        args.set("count", (names.len() - NAMED) as u32);
        plugins = format!("{plugins} {}", tr.t_args("phoenix-lost-rest", &args));
    }
    Words {
        title: tr.t("phoenix-lost-title"),
        body: tr.t("phoenix-lost-body"),
        plugins,
        later: tr.t("phoenix-lost-later"),
        more: tr.t("phoenix-lost-more"),
        close: tr.t("overlay-dismiss"),
    }
}

fn card(words: &Words) -> Modal {
    let mut modal = Modal::new(CARD, &words.title)
        .text(words.body.clone())
        .text(words.plugins.clone());
    modal.body.push(ModalItem::Muted(words.later.clone()));
    modal
        .button(ModalButton::new("close", &words.close).tone(ButtonTone::Plain))
        .button(ModalButton::new("more", &words.more).tone(ButtonTone::Primary))
        .as_card(false)
}

/// The site's answer about this card, in the user's language where the site has it.
fn page(lang: &str) -> String {
    let dir = match lang.split(['-', '_']).next() {
        Some(l @ ("ru" | "tr")) => format!("{l}/"),
        _ => String::new(),
    };
    format!("https://phoecord.dev/{dir}faq#broke-after-update")
}

fn language() -> String {
    let config = Config::load(&Paths::resolve().config).unwrap_or_default();
    crate::ui::settings::language(&config)
}

/// Takes what the user did with the card out of `said`; the rest is for plugins.
pub fn own(said: Vec<Outgoing>) -> Vec<Outgoing> {
    let (mine, rest): (Vec<_>, Vec<_>) = said.into_iter().partition(|o| o.plugin() == OWNER);
    for one in mine {
        if let Outgoing::Action { action, .. } = one
            && action == "more"
        {
            // Off the client's UI thread.
            let _ = std::thread::Builder::new()
                .name("phoecord-lost-page".into())
                .spawn(|| {
                    if let Err(e) = Desktop.open(page(&language()).as_ref()) {
                        Logger::from_env().log(&format!("lost hooks: the page did not open ({e})"));
                    }
                });
        }
    }
    rest
}

/// Waits for the start's hooks and shows the card if it is due. Call once, early.
pub fn start(build: Option<&str>, log: &Logger) {
    if !testing() && !build.is_some_and(new_build) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("phoecord-lost-hooks".into())
        .spawn(wait_and_tell);
    if let Err(e) = spawned {
        log.log(&format!("lost hooks: the user is not told ({e})"));
    }
}

fn wait_and_tell() {
    let started = Instant::now();
    let mut seen = 0;
    let mut changed = started;
    let mut due: Option<Instant> = None;
    while started.elapsed() < GIVE_UP {
        std::thread::sleep(POLL);
        let heard = HEARD.lock().unwrap_or_else(PoisonError::into_inner).clone();
        if heard.len() != seen {
            seen = heard.len();
            changed = Instant::now();
        }
        if seen == 0 || changed.elapsed() < QUIET {
            continue;
        }
        let paths = Paths::resolve();
        let config = Config::load(&paths.config).unwrap_or_default();
        let ids = affected(&heard, |id| config.is_enabled(id));
        if ids.is_empty() {
            continue;
        }
        let names: Vec<String> = ids
            .iter()
            .map(|id| crate::ui::safe_mode::plugin_name(id))
            .collect();
        let tr = Localizer::new(&crate::ui::settings::language(&config));
        let words = words(&tr, &names);
        let since = *due.get_or_insert_with(Instant::now);
        match SharedSink.open(OWNER, card(&words)) {
            Ok(()) => {
                Logger::from_env().log(&format!("lost hooks: card shown ({})", ids.join(", ")));
                return;
            }
            Err(why) if since.elapsed() >= NO_WINDOW => {
                Logger::from_env().log(&format!(
                    "lost hooks: no card can be shown ({why}); told by a notification ({})",
                    ids.join(", ")
                ));
                phoecord_transport::host::desktop_notify(
                    &words.title,
                    &format!("{} {} {}", words.body, words.plugins, words.later),
                );
                return;
            }
            Err(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(keys: &[&str]) -> BTreeSet<String> {
        keys.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_lost_hook_is_heard_from_its_line() {
        for (line, want) in [
            ("chat bar: off (chat_bar: no match)", &["chat bar"][..]),
            ("typing rows: off, no frames (x)", &["typing rows"]),
            ("gif_paste: off (gif_paste: no match)", &["gif_paste"]),
            ("context menu: user menu off (x)", &["context menu"]),
            ("better_settings organizeMenu off (x)", &[]),
            (
                "hide_nitro_clutter questCard: off (x)",
                &["hide_nitro_clutter"],
            ),
            (
                "image zoom: viewer off (build not checked)",
                &["image zoom"],
            ),
            (
                "split_large_messages, formatting_bar: off (hook set poisoned)",
                &["split_large_messages", "formatting_bar"],
            ),
            ("view wrap: member_row_render off (x)", &["member rows"]),
            ("view wrap: composer_buttons_render off (x)", &["chat bar"]),
            ("view wrap: avatar_render_2 off (x)", &[]),
            ("view wrap: on (app_render)", &[]),
            ("message rows: body colour: off (x)", &["message_logger"]),
            (
                "names: activity pictures off, glyphs only (x)",
                &["better_activities"],
            ),
            (
                "context menu: entry icons off, PhoeCord's entries keep theirs (x)",
                &[],
            ),
        ] {
            assert_eq!(keys(line, false), want, "{line}");
        }
    }

    #[test]
    fn a_choice_or_another_platform_is_not_a_loss() {
        for line in [
            "dm name: off (PHOECORD_SKIP)",
            "server row: off (skipped)",
            "message rows: body colour: off (Windows only for now)",
            "no_server_emojis: off (shownEmojis = all keeps every emoji)",
            "restart: off (not started by phoecord launch)",
            "theme: installed: 273 colours painted",
            "no_system_badge: patched (taskbar badge off, tray picture state 1 drawn as 0)",
            "context menu: plugin submenus off, grouped entries stay flat (x)",
        ] {
            assert!(keys(line, false).is_empty(), "{line}");
        }
        assert_eq!(keys("dm name: off (PHOECORD_SKIP)", true), ["dm name"]);
    }

    #[test]
    fn only_plugins_that_are_on_are_named_once() {
        let heard = set(&["chat bar", "context menu", "gif_paste", "theme", "modal"]);
        assert!(affected(&heard, |_| false).is_empty());
        let on = affected(&heard, |id| ["translate", "gif_paste"].contains(&id));
        assert_eq!(on, ["gif_paste", "translate"]);
    }

    #[test]
    fn every_surface_names_built_in_plugins() {
        let builtin: Vec<String> = phoecord_plugins::builtin()
            .iter()
            .map(|p| p.manifest().id.clone())
            .collect();
        for (key, plugins) in SURFACES {
            for id in *plugins {
                assert!(builtin.iter().any(|i| i == id), "{key}: {id}");
            }
        }
        for (view, surfaces) in VIEWS {
            for name in *surfaces {
                assert!(surface(name), "{view}: {name}");
            }
        }
    }

    /// A surface whose line is worded anew would drop out of the card without a word.
    #[test]
    fn every_surface_is_a_line_the_loader_writes() {
        let sources = [
            include_str!("worker.rs"),
            include_str!("entry.rs"),
            include_str!("hooks/collapsible_ui.rs"),
        ]
        .concat();
        for (key, _) in SURFACES {
            // These are the values of an `{id}` in the line.
            if key.starts_with("role_color_") || *key == "picture_hook" {
                continue;
            }
            assert!(sources.contains(&format!("\"{key}: ")), "{key}");
        }
    }

    #[test]
    fn a_listed_build_is_not_new() {
        assert!(!new_build("2.0.102170"));
        assert!(!new_build("0.1.0.2498"));
        assert!(new_build("2.0.999999"));
    }

    #[test]
    fn the_card_is_translated_and_counts_the_rest() {
        let names: Vec<String> = (0..NAMED + 3).map(|i| format!("P{i}")).collect();
        for lang in ["en", "ru", "pl", "es", "tr", "id"] {
            let tr = Localizer::new(lang);
            let words = words(&tr, &names);
            assert!(words.plugins.contains('3'), "{lang}: {}", words.plugins);
            assert!(!words.plugins.contains(&format!("P{NAMED}")), "{lang}");
            assert!(!words.title.starts_with("phoenix-"), "{lang}");
            let card = card(&words);
            assert!(card.check().is_ok(), "{lang}");
            assert!(card.card);
        }
        assert_eq!(page("ru"), "https://phoecord.dev/ru/faq#broke-after-update");
        assert_eq!(page("es"), "https://phoecord.dev/faq#broke-after-update");
    }

    #[test]
    fn only_its_own_cards_events_are_taken() {
        let said = |plugin: &str| Outgoing::Action {
            plugin: plugin.into(),
            modal: CARD.into(),
            action: "close".into(),
        };
        assert_eq!(own(vec![said(OWNER), said("raw")]), [said("raw")]);
    }
}
