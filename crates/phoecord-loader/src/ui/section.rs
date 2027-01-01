//! What the pages of PhoeCord's settings section show, and what a click on them does (task
//! 2.3.24), as plain data. The models are [`super::phoecord_page`], [`super::themes_page`] and
//! [`super::backup`]; this module lays each out as a tree of [`Node`]s after Vencord's pages,
//! which `hooks::section_draw` turns into the client's elements, and keeps what a page remembers
//! between draws ([`State`]). A click is a [`Press`]; [`State::press`] either changes the state
//! or gives the [`Effect`] the host runs.
//!
//! A confirm step (restart, restore, install a theme) is a modal ([`Node::Modal`]): the last
//! node of a page, drawn over it, closed by its X, a click outside or Escape
//! ([`State::escape`]).
//!
//! **Text fields:** where the client's text input is located a [`Node::Field`] is one; elsewhere
//! it is drawn as its value. What is typed goes to [`State::typed`].

use super::backup::{self, Plan};
use super::phoecord_page::{self, QuickAction};
use super::theme_schedule::{self, Mode, Slot};
use super::themes_page;
use crate::theme::Hsla;
use crate::theme::link::Preview;
use crate::theme::looks;
use phoecord_transport::config::Config;

/// A localized string by key, with named values put in.
pub type Ui<'a> = &'a dyn Fn(&str, &[(&str, &str)]) -> String;

/// The most lines of changes, or of skipped things, a restore's report writes.
const REPORT_LINES: usize = 30;

/// The keys of the strings only the drawing uses, so a test can check both languages have them.
pub const KEYS: &[&str] = &[
    "phoenix-section-ok",
    "phoenix-section-busy",
    "phoenix-section-config-broken",
    "phoenix-section-read-only",
    "phoenix-section-empty",
    "phoenix-section-more",
    "phoenix-section-restart-title",
    "phoenix-section-restart-body",
    "phoenix-section-theme-imported",
    "phoenix-section-theme-skipped",
    "phoenix-section-themes-added",
    "phoenix-section-themes-complete",
    "phoenix-section-warning",
    "phoenix-section-local-themes",
    "phoenix-backup-contents",
    "phoenix-backup-contents-theme",
    "phoenix-backup-contents-own",
    "phoenix-backup-contents-never",
];

/// One of the section's pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SectionPage {
    PhoeCord,
    Themes,
    Backup,
}

/// How a button looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonTone {
    Primary,
    Plain,
    Danger,
    /// The picked one of a group (a choice).
    Selected,
}

/// How a card looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardTone {
    Plain,
    Warning,
    /// The theme in use.
    Active,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Button {
    pub label: String,
    pub tone: ButtonTone,
    pub press: Press,
}

/// Which text a [`Node::Field`] holds.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum FieldId {
    /// The link a theme is installed from.
    ThemeLink,
    /// The user's own CSS.
    QuickCss,
    /// The link an icon pack is installed from.
    IconPackLink,
}

impl FieldId {
    /// How many lines the field shows, for one that holds more than one.
    pub fn lines(&self) -> Option<u8> {
        match self {
            FieldId::QuickCss => Some(12),
            _ => None,
        }
    }
}

/// A modal over the page: a title with an X ([`Modal::close`], also a click outside and Escape),
/// then its nodes.
#[derive(Clone, Debug, PartialEq)]
pub struct Modal {
    pub title: String,
    pub close: Press,
    /// Small buttons beside the title, before the X.
    pub links: Vec<Button>,
    pub children: Vec<Node>,
}

/// A slim row of a [`Node::List`]: a round badge, a title with a line under it, then a note and
/// buttons at the end.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListRow {
    /// Its first letter is on the badge, and gives the badge its colour.
    pub badge: String,
    pub title: String,
    /// The green tick after the title.
    pub verified: bool,
    pub subtitle: String,
    pub note: String,
    /// A click on the row, beside its buttons; the row then has a "›".
    pub press: Option<Press>,
    pub buttons: Vec<Button>,
    /// A click on the bin at the end; `None` draws none.
    pub delete: Option<Press>,
}

/// One thing on a page, in drawing order.
#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    /// The page's title.
    Title(String),
    /// The title of a part of the page.
    Heading(String),
    /// Rows under each other with a line between them.
    List(Vec<ListRow>),
    Text(String),
    /// Secondary text.
    Muted(String),
    /// Text that warns.
    Alert(String),
    /// A picture of PhoeCord's own loopback server, in a box of this many pixels.
    Picture {
        url: String,
        width: u16,
        height: u16,
    },
    /// A theme's colours, as squares.
    Swatches(Vec<Hsla>),
    /// The client's own switch row.
    Switch {
        label: String,
        on: bool,
        press: Press,
    },
    /// A setting's label, and right after its text a compact "↺" that puts the setting back to its
    /// default. `reset` is `Some` only while the value differs from the default.
    Label {
        text: String,
        reset: Option<Press>,
    },
    /// A flag setting that is off its default: the label with the "↺" right after the text, and
    /// the client's switch, drawn without a label of its own, at the far end of the row.
    ResetSwitch {
        label: String,
        on: bool,
        press: Press,
        reset: Press,
    },
    /// Buttons side by side, wrapping.
    Buttons(Vec<Button>),
    /// Vencord's quick action tiles: buttons of one width, wrapping.
    Tiles(Vec<Button>),
    /// A note for a page whose text fields cannot be typed in (the client's field was not
    /// located): drawn as muted text then, and not at all beside a field.
    NoInput(String),
    /// Where a text field goes; `shown` is what it holds now, which a new field does not show.
    Field {
        id: FieldId,
        /// What the field would hold.
        value: String,
        /// The value as text for now; empty draws nothing.
        shown: String,
    },
    Card {
        tone: CardTone,
        /// A click anywhere on the card.
        press: Option<Press>,
        children: Vec<Node>,
    },
    /// Up to two cards side by side; one alone takes half the width.
    Columns(Vec<Node>),
    /// Drawn over the page; only as a page's last node.
    Modal(Modal),
    /// Vencord's "Support the Project" card: a coloured banner with its mascot.
    Banner {
        title: String,
        body: String,
        buttons: Vec<Button>,
    },
    /// Vencord's filter dropdown: the picked option on a bar that opens the list under it.
    Dropdown {
        label: String,
        open: bool,
        toggle: Press,
        /// The options; the picked one is [`ButtonTone::Selected`].
        options: Vec<Button>,
    },
}

/// What the user clicked. A switch also says the state it now shows.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Press {
    Quick(QuickAction),
    AskRestart,
    Language(Option<String>),
    Font(Option<String>),
    NoExpiry,
    /// Discord's own tray icon on or off.
    DiscordTray,
    /// The modal's X, a click outside it.
    Close,
    Theme(String),
    ThemeAction(themes_page::Action),
    /// Shows what the link typed in [`FieldId::ThemeLink`] holds.
    ThemeLook,
    /// "Check for updates" of the theme of this id, which came from a link.
    ThemeUpdate(String),
    /// Whether that theme updates by itself.
    ThemeAuto(String),
    /// Quick CSS on or off.
    QuickCss,
    /// Quick CSS's file in an editor.
    QuickCssOpen,
    /// An icon pack from the typed link, and from a file.
    IconPackInstall,
    IconPackFile,
    /// An icon pack in use or not.
    IconPack(String),
    IconPackRemove(String),
    /// The theme by the time of day: a mode, a half's theme, or its start moved.
    Schedule(theme_schedule::Edit),
    /// The list of themes for a half: opens or closes it.
    ScheduleMenu(Slot),
    /// The animated background.
    Backdrop(crate::backdrop::settings::Edit),
    /// A video file for the background, picked in Windows' dialog.
    BackdropPick,
    /// The list of Wallpaper Engine's video wallpapers: opens or closes it.
    Wallpapers,
    /// Another page of that list.
    WallpapersPage(usize),
    Export,
    Import,
    /// Of a confirm step.
    Yes,
    No,
    /// Closes the notice.
    Dismiss,
    /// Automatic updates on or off.
    AutoUpdate,
    /// The fingerprint lock on or off; the switch shows the state asked for, and the
    /// setting changes only after the OS verifies the person ([`Effect::FingerprintLock`]).
    FingerprintLock,
    /// Opens a link in the browser.
    Link(String),
}

/// What the host has to do for a click.
#[derive(Clone, Debug)]
pub enum Effect {
    Quick(QuickAction),
    /// Open this `https://` link.
    Link(String),
    Own(phoecord_page::Edit),
    SelectTheme(String),
    ThemeAction(themes_page::Action),
    /// Fetch this link and show what it holds ([`Pending::ThemeInstall`]).
    ThemeLook(String),
    ThemeInstall(Box<Preview>),
    ThemeUpdate(String),
    ThemeAuto {
        id: String,
        on: bool,
    },
    /// Turn the fingerprint lock on or off, after the OS verifies the person at the
    /// keyboard; without a pass the setting stands as it was.
    FingerprintLock(bool),
    /// The user's own CSS was typed.
    QuickCss(String),
    QuickCssOpen,
    IconPackInstall(String),
    IconPackFile,
    IconPackRemove(String),
    /// Ask for a video file and make it the background.
    BackdropPick,
    /// Look for Wallpaper Engine's video wallpapers, for [`State::wallpapers`].
    Wallpapers,
    Export,
    PickBackup,
    Restore(Box<Plan>),
}

/// A confirm step waiting for the user.
#[derive(Clone, Debug)]
pub enum Pending {
    /// Restart Discord.
    Restart,
    Restore(Box<Plan>),
    /// Install the theme a link holds.
    ThemeInstall(Box<Preview>),
}

/// How something went, shown at the top of the page until closed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub failed: bool,
    pub lines: Vec<String>,
}

/// What the pages remember between draws.
#[derive(Default)]
pub struct State {
    page: Option<SectionPage>,
    /// The list of Wallpaper Engine's wallpapers, while it is open.
    pub wallpapers: Option<Wallpapers>,
    /// The half of the theme schedule whose list of themes is open.
    schedule_menu: Option<Slot>,
    pub pending: Option<Pending>,
    pub notice: Option<Notice>,
    /// The link typed on the Themes page.
    theme_link: String,
    /// What is typed as the link of an icon pack.
    icon_link: String,
    /// Counts the times a field's kept text stops being the field's (a page left, a link
    /// cleared after its install): a hidden field drawn for an earlier count starts from the
    /// value it is drawn with ([`State::opening`]).
    opening: u64,
    /// Why `config.toml` cannot be read, while it cannot: every page warns, and a click that
    /// would change a setting does nothing ([`State::press`]).
    pub config_broken: Option<String>,
    /// The fingerprint lock state asked for while the OS prompt is up: the switch shows
    /// this, not the file's, until the answer settles it ([`State::press`] takes no
    /// second ask meanwhile). The host clears it when the ask ends, however it ends.
    pub fingerprint_pending: Option<bool>,
}

impl State {
    /// Called by each draw: another page than the last drops what was waiting on the other.
    pub fn enter(&mut self, page: SectionPage) {
        if self.page.replace(page).is_some_and(|last| last != page) {
            self.pending = None;
            self.notice = None;
            self.schedule_menu = None;
            self.wallpapers = None;
            self.opening += 1;
        }
    }

    /// The opening the settings' fields are drawn for now
    /// ([`crate::hooks::input::Fields::opened`]).
    pub fn opening(&self) -> u64 {
        self.opening
    }

    /// The page last drawn.
    pub fn page(&self) -> Option<SectionPage> {
        self.page
    }

    /// Whether a modal is open: a confirm step.
    pub fn modal_open(&self) -> bool {
        self.pending.is_some()
    }

    /// Escape, or the page left while a modal was open: closes it. Whether one was.
    pub fn escape(&mut self) -> bool {
        let was = self.modal_open();
        self.pending = None;
        was
    }

    pub fn tell(&mut self, failed: bool, lines: Vec<String>) {
        self.notice = Some(Notice { failed, lines });
    }

    /// The theme of the typed link is installed: its field is empty again. Until then the link
    /// stays, so that one that failed can be tried again.
    pub fn theme_installed(&mut self) {
        self.theme_link.clear();
        self.opening += 1;
    }

    /// As [`State::theme_installed`], for the icon pack of `link`; another link typed meanwhile
    /// stays.
    pub fn icons_installed(&mut self, link: &str) {
        if self.icon_link.trim() == link {
            self.icon_link.clear();
            self.opening += 1;
        }
    }

    /// A click on `press`; `on` is what a switch shows after it.
    pub fn press(&mut self, press: &Press, on: bool) -> Option<Effect> {
        // With `config.toml` unreadable the pages show the defaults, which are not the
        // user's settings: nothing that would change one runs until the file reads again.
        // Looking (a list, a menu, a link) and leaving a confirm step still work.
        if let Some(why) = &self.config_broken
            && !matches!(
                press,
                Press::Close
                    | Press::No
                    | Press::Dismiss
                    | Press::Link(_)
                    | Press::Wallpapers
                    | Press::WallpapersPage(_)
                    | Press::ScheduleMenu(_)
            )
        {
            let why = why.clone();
            self.tell(true, vec![why]);
            return None;
        }
        // One fingerprint ask at a time: a second click on its switch while the OS
        // prompt is up is not another ask, and does not queue one either.
        if matches!(press, Press::FingerprintLock) && self.fingerprint_pending.is_some() {
            return None;
        }
        // A click on anything else leaves the confirm step and the last notice behind.
        if !matches!(press, Press::Yes) {
            self.pending = None;
        }
        self.notice = None;
        let menu = self.schedule_menu.take();
        Some(match press {
            Press::Quick(action) => Effect::Quick(*action),
            Press::AskRestart => {
                self.pending = Some(Pending::Restart);
                return None;
            }
            Press::Language(language) => {
                Effect::Own(phoecord_page::Edit::Language(language.clone()))
            }
            Press::Font(font) => Effect::Own(phoecord_page::Edit::Font(font.clone())),
            Press::NoExpiry => Effect::Own(phoecord_page::Edit::NoExpiry(on)),
            Press::DiscordTray => Effect::Own(phoecord_page::Edit::DiscordTray(on)),
            Press::AutoUpdate => Effect::Own(phoecord_page::Edit::AutoUpdate(on)),
            Press::FingerprintLock => {
                self.fingerprint_pending = Some(on);
                Effect::FingerprintLock(on)
            }
            Press::Link(url) => Effect::Link(url.clone()),
            Press::Close => return None,
            Press::Theme(id) => Effect::SelectTheme(id.clone()),
            Press::ThemeAction(action) => Effect::ThemeAction(*action),
            Press::ThemeLook => {
                let link = self.theme_link.trim();
                if link.is_empty() {
                    return None;
                }
                Effect::ThemeLook(link.to_string())
            }
            Press::ThemeUpdate(id) => Effect::ThemeUpdate(id.clone()),
            Press::ThemeAuto(id) => Effect::ThemeAuto { id: id.clone(), on },
            Press::QuickCss => Effect::Own(phoecord_page::Edit::Looks(looks::Edit::QuickCss(on))),
            Press::QuickCssOpen => Effect::QuickCssOpen,
            Press::IconPackInstall => {
                let link = self.icon_link.trim().to_string();
                if link.is_empty() {
                    return None;
                }
                Effect::IconPackInstall(link)
            }
            Press::IconPackFile => Effect::IconPackFile,
            Press::IconPack(id) => Effect::Own(phoecord_page::Edit::Looks(looks::Edit::IconPack(
                on.then(|| id.clone()),
            ))),
            Press::IconPackRemove(id) => Effect::IconPackRemove(id.clone()),
            Press::Schedule(edit) => Effect::Own(phoecord_page::Edit::ThemeSchedule(edit.clone())),
            Press::Backdrop(edit) => Effect::Own(phoecord_page::Edit::Backdrop(edit.clone())),
            Press::BackdropPick => Effect::BackdropPick,
            Press::Wallpapers => {
                if self.wallpapers.take().is_some() {
                    return None;
                }
                self.wallpapers = Some(Wallpapers::default());
                Effect::Wallpapers
            }
            Press::WallpapersPage(page) => {
                if let Some(list) = &mut self.wallpapers {
                    list.page = *page;
                }
                return None;
            }
            Press::ScheduleMenu(slot) => {
                self.schedule_menu = (menu != Some(*slot)).then_some(*slot);
                return None;
            }
            Press::Export => Effect::Export,
            Press::Import => Effect::PickBackup,
            Press::Yes => match self.pending.take()? {
                Pending::Restart => Effect::Quick(QuickAction::RestartDiscord),
                Pending::Restore(plan) => Effect::Restore(plan),
                Pending::ThemeInstall(preview) => Effect::ThemeInstall(preview),
            },
            Press::No | Press::Dismiss => return None,
        })
    }

    /// Text typed into the field `id`: where a text input, once there is one, reports.
    pub fn typed(&mut self, id: &FieldId, text: &str) -> Option<Effect> {
        if self.config_broken.is_some() {
            return None;
        }
        Some(match id {
            FieldId::ThemeLink => {
                self.theme_link = text.to_string();
                return None;
            }
            FieldId::IconPackLink => {
                self.icon_link = text.to_string();
                return None;
            }
            FieldId::QuickCss => Effect::QuickCss(text.to_string()),
        })
    }
}

/// `text` cut to at most `max` characters, at a space when there is one near the end, with an
/// ellipsis when anything was cut.
pub fn clamp(text: &str, max: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= max {
        return text.to_string();
    }
    let cut: String = text.chars().take(max.saturating_sub(1)).collect();
    let cut = match cut.rfind(' ') {
        Some(at) if at * 4 >= cut.len() * 3 => &cut[..at],
        _ => cut.as_str(),
    };
    format!("{}…", cut.trim_end_matches([' ', ',', '.', ';', ':']))
}

fn button(label: String, tone: ButtonTone, press: Press) -> Button {
    Button { label, tone, press }
}

fn card(children: Vec<Node>) -> Node {
    toned(CardTone::Plain, children)
}

fn toned(tone: CardTone, children: Vec<Node>) -> Node {
    Node::Card {
        tone,
        press: None,
        children,
    }
}

/// `nodes` two to a row, as [`Node::Columns`].
fn pairs(nodes: Vec<Node>) -> Vec<Node> {
    let mut out = Vec::new();
    let mut pair = Vec::with_capacity(2);
    for node in nodes {
        pair.push(node);
        if pair.len() == 2 {
            out.push(Node::Columns(std::mem::take(&mut pair)));
        }
    }
    if !pair.is_empty() {
        out.push(Node::Columns(pair));
    }
    out
}

/// A confirm step as a modal: what is asked, then yes and no.
fn confirm_modal(
    title: String,
    lines: Vec<String>,
    yes: String,
    no: String,
    tone: ButtonTone,
) -> Node {
    let mut children: Vec<Node> = lines.into_iter().map(Node::Text).collect();
    children.push(Node::Buttons(vec![
        button(yes, tone, Press::Yes),
        button(no, ButtonTone::Plain, Press::No),
    ]));
    Node::Modal(Modal {
        title,
        close: Press::Close,
        links: Vec::new(),
        children,
    })
}

/// The restart step of the restart action.
fn restart_modal(ui: Ui<'_>) -> Node {
    let plain = |key: &str| ui(key, &[]);
    confirm_modal(
        plain("phoenix-section-restart-title"),
        vec![plain("phoenix-section-restart-body")],
        plain("phoenix-pc-restart"),
        plain("gui-cancel"),
        ButtonTone::Danger,
    )
}

/// Title, subtitle and the notice, which every page starts with.
fn top(state: &State, title: String, subtitle: String, ui: Ui<'_>) -> Vec<Node> {
    let mut out = vec![Node::Title(title), Node::Muted(subtitle)];
    if let Some(why) = &state.config_broken {
        out.push(toned(
            CardTone::Warning,
            vec![
                Node::Heading(ui("phoenix-section-warning", &[])),
                Node::Alert(why.clone()),
            ],
        ));
    }
    if let Some(notice) = &state.notice {
        let (tone, line): (_, fn(String) -> Node) = if notice.failed {
            (CardTone::Warning, Node::Alert)
        } else {
            (CardTone::Plain, Node::Text)
        };
        let mut children: Vec<Node> = notice.lines.iter().cloned().map(line).collect();
        children.push(Node::Buttons(vec![button(
            ui("phoenix-section-ok", &[]),
            ButtonTone::Plain,
            Press::Dismiss,
        )]));
        out.push(toned(tone, children));
    }
    out
}

/// The PhoeCord page, after Vencord's: the support banner, the quick actions as tiles in a card,
/// then the settings as plain rows (a switch, or a label and its choices), each with its note under it.
pub fn phoecord(state: &State, config: &Config, ui: Ui<'_>) -> Vec<Node> {
    let plain = |key: &str| ui(key, &[]);
    let page = phoecord_page::page(config, &plain);
    let mut out = top(state, page.title, page.subtitle, ui);

    // Vencord's "Support the Project" card: what PhoeCord is and where to help.
    out.push(Node::Banner {
        title: plain("phoenix-pc-banner-title"),
        body: plain("phoenix-pc-banner-body"),
        buttons: vec![
            button(
                plain("phoenix-pc-star"),
                ButtonTone::Primary,
                Press::Quick(QuickAction::Star),
            ),
            button(
                plain("phoenix-pc-community"),
                ButtonTone::Plain,
                Press::Quick(QuickAction::Community),
            ),
        ],
    });

    let actions = page
        .actions
        .into_iter()
        .map(|(action, label)| match action {
            // Restarting ends the client at once, so it asks first.
            QuickAction::RestartDiscord => button(label, ButtonTone::Plain, Press::AskRestart),
            other => button(label, ButtonTone::Plain, Press::Quick(other)),
        })
        .collect();
    out.push(Node::Heading(page.actions_title));
    out.push(card(vec![Node::Tiles(actions)]));

    out.push(Node::Heading(page.settings_title));
    for field in page.fields {
        match field.input {
            phoecord_page::Input::Switch { on } => out.push(Node::Switch {
                label: field.label,
                // While the OS prompt for the fingerprint lock is up, its switch shows
                // the state asked for; the file still holds the old one.
                on: match field.setting {
                    phoecord_page::Setting::FingerprintLock => {
                        state.fingerprint_pending.unwrap_or(on)
                    }
                    _ => on,
                },
                press: match field.setting {
                    phoecord_page::Setting::NoExpiry => Press::NoExpiry,
                    phoecord_page::Setting::DiscordTray => Press::DiscordTray,
                    phoecord_page::Setting::AutoUpdate => Press::AutoUpdate,
                    phoecord_page::Setting::FingerprintLock => Press::FingerprintLock,
                    phoecord_page::Setting::Language => Press::Language(None),
                    phoecord_page::Setting::Font => Press::Font(None),
                },
            }),
            phoecord_page::Input::Choice { options, selected } => {
                out.push(Node::Text(field.label));
                let buttons = options.into_iter().enumerate().map(|(i, (value, label))| {
                    let tone = if i == selected {
                        ButtonTone::Selected
                    } else {
                        ButtonTone::Plain
                    };
                    let press = match field.setting {
                        phoecord_page::Setting::Font => {
                            Press::Font((!value.is_empty()).then_some(value))
                        }
                        _ => Press::Language((!value.is_empty()).then_some(value)),
                    };
                    button(label, tone, press)
                });
                out.push(Node::Buttons(buttons.collect()));
            }
        }
        out.extend(field.hint.map(Node::Muted));
        out.extend(field.restart_note.map(Node::Muted));
        out.extend(field.warning.map(Node::Alert));
    }
    if let Some(Pending::Restart) = state.pending {
        out.push(restart_modal(ui));
    }
    out
}

fn schedule_card(state: &State, page: &themes_page::Page, ui: Ui<'_>) -> Node {
    let plain = |key: &str| ui(&format!("phoenix-themes-schedule-{key}"), &[]);
    let schedule = &page.schedule.schedule;
    let tone = |picked: bool| match picked {
        true => ButtonTone::Selected,
        false => ButtonTone::Plain,
    };
    let press = Press::Schedule;
    let modes = Mode::offered().iter().map(|mode| {
        let key = mode.name();
        let edit = theme_schedule::Edit::Mode(*mode);
        button(plain(key), tone(*mode == schedule.mode), press(edit))
    });
    let mut out = vec![
        Node::Heading(plain("title")),
        Node::Muted(plain("hint")),
        Node::Buttons(modes.collect()),
    ];
    if schedule.mode == Mode::Off {
        return card(out);
    }
    for (slot, key, from) in [
        (Slot::Day, "day", schedule.day_from),
        (Slot::Night, "night", schedule.night_from),
    ] {
        let id = schedule.theme(slot);
        let name = page.entries.iter().find(|e| e.id == id);
        let mut label = plain(key);
        if page.schedule.now == Some(slot) {
            label = format!("{label} · {}", plain("now"));
        }
        out.push(Node::Label {
            text: label,
            reset: None,
        });
        out.push(Node::Dropdown {
            label: name.map_or_else(|| id.to_string(), |e| e.name.clone()),
            open: state.schedule_menu == Some(slot),
            toggle: Press::ScheduleMenu(slot),
            options: page
                .entries
                .iter()
                .map(|e| {
                    let edit = theme_schedule::Edit::Theme(slot, e.id.clone());
                    button(e.name.clone(), tone(e.id == id), press(edit))
                })
                .collect(),
        });
        if schedule.mode == Mode::Time {
            let step = |label: &str, by| {
                let edit = theme_schedule::Edit::Move(slot, by);
                button(label.to_string(), ButtonTone::Plain, press(edit))
            };
            let from = theme_schedule::time_text(from);
            let text = ui(
                &format!("phoenix-themes-schedule-{key}-from"),
                &[("time", &from)],
            );
            out.push(Node::Text(text));
            out.push(Node::Buttons(vec![
                step("−", -theme_schedule::STEP),
                step("+", theme_schedule::STEP),
            ]));
        }
    }
    card(out)
}

/// The wallpapers on one page of the list.
pub const WALLPAPERS_PER_PAGE: usize = 8;

/// The list of Wallpaper Engine's video wallpapers as the Themes page shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Wallpapers {
    /// `None` while they are looked for.
    pub found: Option<crate::backdrop::wallpapers::Found>,
    /// From 0.
    pub page: usize,
}

/// The wallpapers: each with its preview and title, a click on a card takes it.
fn wallpapers_list(list: &Wallpapers, chosen: Option<&std::path::Path>, ui: Ui<'_>) -> Vec<Node> {
    use crate::backdrop::settings::Edit;
    let text = |key: &str, args: &[(&str, &str)]| {
        ui(&format!("phoenix-themes-backdrop-wallpapers-{key}"), args)
    };
    let Some(found) = &list.found else {
        return vec![Node::Muted(text("looking", &[]))];
    };
    if !found.steam {
        return vec![Node::Muted(text("nosteam", &[]))];
    }
    let mut out = vec![Node::Muted(text("only", &[]))];
    if found.items.is_empty() {
        out.push(Node::Muted(text("none", &[])));
        return out;
    }
    let pages = found.items.len().div_ceil(WALLPAPERS_PER_PAGE);
    let page = list.page.min(pages - 1);
    let cards = found
        .items
        .iter()
        .skip(page * WALLPAPERS_PER_PAGE)
        .take(WALLPAPERS_PER_PAGE)
        .map(|item| {
            let taken = chosen == Some(item.video.as_path());
            let mut children = Vec::new();
            if let Some(url) = &item.preview_url {
                children.push(Node::Picture {
                    url: url.clone(),
                    width: 160,
                    height: 90,
                });
            }
            children.push(Node::Text(item.title.clone()));
            Node::Card {
                tone: if taken {
                    CardTone::Active
                } else {
                    CardTone::Plain
                },
                press: (!taken).then(|| Press::Backdrop(Edit::Video(item.video.clone()))),
                children,
            }
        });
    out.extend(pairs(cards.collect()));
    if pages > 1 {
        let (number, all) = ((page + 1).to_string(), pages.to_string());
        out.push(Node::Muted(text(
            "page",
            &[("page", &number), ("pages", &all)],
        )));
        let step = |label: &str, to: usize| {
            button(
                label.to_string(),
                ButtonTone::Plain,
                Press::WallpapersPage(to),
            )
        };
        let back = (page > 0).then(|| step("\u{2039}", page - 1));
        let on = (page + 1 < pages).then(|| step("\u{203a}", page + 1));
        out.push(Node::Buttons(back.into_iter().chain(on).collect()));
    }
    out
}

/// What moves behind the client: the choice, and while something may, how fast, how much of it
/// shows and when it stops.
fn backdrop_card(
    view: &crate::backdrop::settings::View,
    wallpapers: Option<&Wallpapers>,
    ui: Ui<'_>,
) -> Node {
    use crate::backdrop::Status;
    use crate::backdrop::settings::{Choice, Edit, FPS_STEP, PANELS_STEP};
    let text =
        |key: &str, args: &[(&str, &str)]| ui(&format!("phoenix-themes-backdrop-{key}"), args);
    let settings = &view.settings;
    let choices = Choice::all().map(|choice| {
        let tone = if choice == settings.choice {
            ButtonTone::Selected
        } else {
            ButtonTone::Plain
        };
        button(
            text(choice.name(), &[]),
            tone,
            Press::Backdrop(Edit::Choice(choice)),
        )
    });
    let mut out = vec![
        Node::Heading(text("title", &[])),
        Node::Muted(text("hint", &[])),
        Node::Buttons(choices.collect()),
        Node::Muted(text("video-hint", &[])),
    ];
    let video = settings.choice == Choice::Video;
    let tone = |on: bool| match on {
        true => ButtonTone::Selected,
        false => ButtonTone::Plain,
    };
    out.push(Node::Buttons(vec![
        button(text("video", &[]), tone(video), Press::BackdropPick),
        button(
            text("wallpapers", &[]),
            tone(wallpapers.is_some()),
            Press::Wallpapers,
        ),
    ]));
    if let Some(file) = settings.video.as_deref().filter(|_| video) {
        let name = file.file_name().unwrap_or(file.as_os_str());
        out.push(Node::Text(text(
            "video-now",
            &[("name", &name.to_string_lossy())],
        )));
    }
    if let Some(list) = wallpapers {
        out.extend(wallpapers_list(list, settings.video.as_deref(), ui));
    }
    if settings.choice == Choice::Off {
        return card(out);
    }
    if view.status == Status::Failed {
        out.push(Node::Alert(text("failed", &[])));
    }
    let steps = |edit: fn(i32) -> Edit, by: i32| {
        let step = |label: &str, by| {
            button(
                label.to_string(),
                ButtonTone::Plain,
                Press::Backdrop(edit(by)),
            )
        };
        Node::Buttons(vec![step("−", -by), step("+", by)])
    };
    out.push(Node::Text(text(
        "fps",
        &[("fps", &settings.fps.to_string())],
    )));
    out.push(steps(Edit::Fps, FPS_STEP));
    if matches!(settings.choice, Choice::Effect(_) | Choice::Video) {
        let percent = settings.panels.to_string();
        out.push(Node::Text(text("panels", &[("percent", &percent)])));
        out.push(steps(Edit::Panels, PANELS_STEP));
    }
    out.push(Node::Switch {
        label: text("pause", &[]),
        on: settings.pause_unfocused,
        press: Press::Backdrop(Edit::PauseUnfocused(!settings.pause_unfocused)),
    });
    out.push(Node::Muted(text("stops", &[])));
    card(out)
}

/// Where a theme is installed from a link.
fn theme_link_card(state: &State, ui: Ui<'_>) -> Node {
    let plain = |key: &str| ui(&format!("phoenix-themes-link-{key}"), &[]);
    let value = state.theme_link.clone();
    card(vec![
        Node::Heading(plain("title")),
        Node::Muted(plain("hint")),
        Node::Field {
            id: FieldId::ThemeLink,
            shown: match value.is_empty() {
                true => plain("empty"),
                false => value.clone(),
            },
            value,
        },
        Node::Buttons(vec![button(
            plain("look"),
            ButtonTone::Primary,
            Press::ThemeLook,
        )]),
        Node::NoInput(ui("phoenix-section-read-only", &[])),
    ])
}

/// The user's own CSS: its switch, its text and what of it is left out.
fn quick_css_card(quick: &themes_page::Quick, ui: Ui<'_>) -> Node {
    /// How many mistakes are listed.
    const LISTED: usize = 8;
    let plain = |key: &str| ui(&format!("phoenix-quick-css-{key}"), &[]);
    let mut out = vec![
        Node::Heading(plain("title")),
        Node::Muted(plain("hint")),
        Node::Switch {
            label: plain("on"),
            on: quick.on,
            press: Press::QuickCss,
        },
    ];
    out.push(match &quick.css {
        Some(css) => Node::Field {
            id: FieldId::QuickCss,
            value: css.clone(),
            shown: match css.is_empty() {
                true => plain("empty"),
                false => css.clone(),
            },
        },
        None => Node::Muted(plain("long")),
    });
    let more = quick.problems.len().saturating_sub(LISTED);
    out.extend(quick.problems.iter().take(LISTED).map(|p| {
        Node::Alert(match p.line {
            0 => ui("phoenix-quick-css-whole", &[("why", &p.why)]),
            line => {
                let line = line.to_string();
                let args = [("line", line.as_str()), ("why", p.why.as_str())];
                ui("phoenix-quick-css-line", &args)
            }
        })
    }));
    if more > 0 {
        let count = more.to_string();
        out.push(Node::Muted(ui(
            "phoenix-section-more",
            &[("count", &count)],
        )));
    }
    out.push(Node::Buttons(vec![
        button(plain("open"), ButtonTone::Plain, Press::QuickCssOpen),
        button(
            plain("help"),
            ButtonTone::Plain,
            Press::Link(format!(
                "{}/blob/main/docs/element-rules.md",
                phoecord_page::SOURCE_URL.trim_end_matches('/')
            )),
        ),
    ]));
    out.push(Node::NoInput(ui("phoenix-section-read-only", &[])));
    card(out)
}

/// The icon packs: where one is installed from, then each with its switch.
fn icon_packs(state: &State, icons: &themes_page::IconPacks, ui: Ui<'_>) -> Vec<Node> {
    let plain = |key: &str| ui(&format!("phoenix-icon-packs-{key}"), &[]);
    let value = state.icon_link.clone();
    let mut top = vec![Node::Heading(plain("title")), Node::Muted(plain("hint"))];
    if let Some(why) = &icons.off {
        top.push(Node::Alert(ui("phoenix-icon-packs-off", &[("why", why)])));
    }
    top.extend([
        Node::Field {
            id: FieldId::IconPackLink,
            shown: match value.is_empty() {
                true => plain("empty"),
                false => value.clone(),
            },
            value,
        },
        Node::Buttons(vec![
            button(
                plain("install"),
                ButtonTone::Primary,
                Press::IconPackInstall,
            ),
            button(plain("file"), ButtonTone::Plain, Press::IconPackFile),
        ]),
        Node::NoInput(ui("phoenix-section-read-only", &[])),
    ]);
    let cards = icons.packs.iter().map(|pack| {
        let count = pack.icons.to_string();
        let mut children = vec![
            Node::Heading(pack.name.clone()),
            Node::Muted(ui("phoenix-icon-packs-about", &[("count", &count)])),
        ];
        if !pack.author.is_empty() {
            let args = [("author", pack.author.as_str())];
            children.push(Node::Muted(ui("phoenix-icon-packs-author", &args)));
        }
        children.push(Node::Switch {
            label: plain("use"),
            on: icons.active.as_ref() == Some(&pack.id),
            press: Press::IconPack(pack.id.clone()),
        });
        children.push(Node::Buttons(vec![button(
            plain("remove"),
            ButtonTone::Danger,
            Press::IconPackRemove(pack.id.clone()),
        )]));
        card(children)
    });
    let mut out = vec![card(top)];
    out.extend(pairs(cards.collect()));
    out
}

/// The themes that came from a link: each with its update button and the switch that lets it
/// update by itself.
fn linked_themes(linked: &[themes_page::Linked], ui: Ui<'_>) -> Vec<Node> {
    if linked.is_empty() {
        return Vec::new();
    }
    let mut out = vec![Node::Heading(ui("phoenix-themes-linked-title", &[]))];
    let cards = linked.iter().map(|theme| {
        card(vec![
            Node::Heading(theme.name.clone()),
            Node::Muted(ui("phoenix-themes-linked-from", &[("host", &theme.host)])),
            Node::Switch {
                label: ui("phoenix-themes-linked-auto", &[]),
                on: theme.auto,
                press: Press::ThemeAuto(theme.id.clone()),
            },
            Node::Buttons(vec![button(
                ui("phoenix-themes-linked-check", &[]),
                ButtonTone::Plain,
                Press::ThemeUpdate(theme.id.clone()),
            )]),
        ])
    });
    out.extend(pairs(cards.collect()));
    out
}

/// The Themes page, from its model, after Vencord's: the actions as tiles, then the themes as
/// cards two to a row; a click on one applies it.
pub fn themes(state: &State, page: themes_page::Page, ui: Ui<'_>) -> Vec<Node> {
    let schedule = schedule_card(state, &page, ui);
    let mut out = top(state, page.title, page.subtitle, ui);
    out.push(Node::Heading(ui("phoenix-section-local-themes", &[])));
    let actions = page
        .actions
        .into_iter()
        .map(|(action, label)| button(label, ButtonTone::Plain, Press::ThemeAction(action)));
    out.push(card(vec![Node::Tiles(actions.collect())]));
    out.push(theme_link_card(state, ui));
    out.push(schedule);
    out.extend(
        page.backdrop
            .as_ref()
            .map(|view| backdrop_card(view, state.wallpapers.as_ref(), ui)),
    );
    out.extend(page.empty.map(Node::Muted));
    out.extend(page.conflict.map(Node::Alert));
    let cards = page.entries.into_iter().map(|entry| {
        let mut children = vec![Node::Heading(entry.name)];
        if entry.active {
            children.push(Node::Text(page.active_label.clone()));
        }
        if !entry.preview.is_empty() {
            children.push(Node::Swatches(
                entry.preview.into_iter().map(|(_, c)| c).collect(),
            ));
        }
        Node::Card {
            tone: if entry.active {
                CardTone::Active
            } else {
                CardTone::Plain
            },
            press: (!entry.active).then_some(Press::Theme(entry.id)),
            children,
        }
    });
    out.extend(pairs(cards.collect()));
    out.extend(linked_themes(&page.linked, ui));
    out.push(quick_css_card(&page.quick, ui));
    out.extend(icon_packs(state, &page.icons, ui));
    out.push(Node::Muted(page.note));
    if let Some(Pending::ThemeInstall(preview)) = &state.pending {
        out.push(confirm_modal(
            ui("phoenix-themes-link-ask", &[("name", &preview.name)]),
            preview.lines(ui),
            ui("phoenix-themes-link-yes", &[]),
            ui("phoenix-themes-link-no", &[]),
            ButtonTone::Primary,
        ));
    }
    out
}

/// `lines`, at most [`REPORT_LINES`] of them.
fn report(lines: Vec<String>, ui: Ui<'_>) -> Vec<String> {
    let more = lines.len().saturating_sub(REPORT_LINES);
    let mut out: Vec<String> = lines.into_iter().take(REPORT_LINES).collect();
    if more > 0 {
        out.push(ui("phoenix-section-more", &[("count", &more.to_string())]));
    }
    out
}

/// The Backup & Restore page, after Vencord's: the warning card, what a backup holds, then
/// import and export.
pub fn backup(state: &State, ui: Ui<'_>) -> Vec<Node> {
    let plain = |key: &str| ui(key, &[]);
    let page = backup::page(&plain);
    let mut out = top(state, page.title, page.subtitle, ui);
    out.push(toned(
        CardTone::Warning,
        vec![
            Node::Heading(plain("phoenix-section-warning")),
            Node::Text(page.warning),
        ],
    ));
    out.push(Node::Heading(plain("phoenix-backup-contents")));
    for key in [
        "phoenix-backup-contents-theme",
        "phoenix-backup-contents-own",
    ] {
        out.push(Node::Text(format!("— {}", plain(key))));
    }
    out.push(Node::Muted(plain("phoenix-backup-contents-never")));
    out.push(Node::Buttons(vec![
        button(page.import_label, ButtonTone::Primary, Press::Import),
        button(page.export_label, ButtonTone::Primary, Press::Export),
    ]));
    if let Some(Pending::Restore(plan)) = &state.pending {
        let confirm = plan.confirm(ui);
        let mut lines = report(confirm.changes, ui);
        lines.extend(report(confirm.skipped, ui));
        lines.extend(confirm.restart_note);
        lines.push(confirm.warning);
        out.push(confirm_modal(
            confirm.title,
            lines,
            confirm.yes,
            confirm.no,
            ButtonTone::Danger,
        ));
    }
    out
}

/// Every [`Press`] of `nodes`, in drawing order; a modal's close comes before its children.
pub fn presses(nodes: &[Node]) -> Vec<&Press> {
    let mut out = Vec::new();
    for node in nodes {
        match node {
            Node::Switch { press, .. } => out.push(press),
            Node::ResetSwitch { press, reset, .. } => out.extend([reset, press]),
            Node::Label { reset, .. } => out.extend(reset.as_ref()),
            Node::Buttons(buttons) | Node::Tiles(buttons) => {
                out.extend(buttons.iter().map(|b| &b.press))
            }
            Node::Card {
                press, children, ..
            } => {
                out.extend(press);
                out.extend(presses(children));
            }
            Node::Columns(children) => out.extend(presses(children)),
            Node::List(rows) => {
                for row in rows {
                    out.extend(&row.press);
                    out.extend(row.buttons.iter().map(|b| &b.press));
                    out.extend(&row.delete);
                }
            }
            Node::Dropdown {
                toggle,
                options,
                open,
                ..
            } => {
                out.push(toggle);
                if *open {
                    out.extend(options.iter().map(|b| &b.press));
                }
            }
            Node::Modal(modal) => {
                out.push(&modal.close);
                out.extend(modal.links.iter().map(|b| &b.press));
                out.extend(presses(&modal.children));
            }
            Node::Banner { buttons, .. } => out.extend(buttons.iter().map(|b| &b.press)),
            _ => {}
        }
    }
    out
}

/// Whether `node` is, or holds, a dropdown; with `open`, one whose list is open.
pub fn has_dropdown(node: &Node, open: bool) -> bool {
    match node {
        Node::Dropdown { open: is, .. } => *is || !open,
        Node::Columns(children) | Node::Card { children, .. } => {
            children.iter().any(|n| has_dropdown(n, open))
        }
        _ => false,
    }
}

/// The page's modal, if its last node is one, and the nodes under it.
pub fn split_modal(nodes: &[Node]) -> (&[Node], Option<&Modal>) {
    match nodes.split_last() {
        Some((Node::Modal(modal), rest)) => (rest, Some(modal)),
        _ => (nodes, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_broken_config_disables_the_settings_but_not_looking() {
        let mut state = State {
            config_broken: Some("broken".into()),
            ..State::default()
        };
        assert!(state.press(&Press::NoExpiry, true).is_none());
        assert!(state.notice.is_some(), "the click says why");
        assert!(state.press(&Press::Export, false).is_none());
        assert!(state.typed(&FieldId::QuickCss, ".a {}").is_none());
        // Looking still works, and leaving a confirm step.
        assert!(matches!(
            state.press(&Press::Wallpapers, false),
            Some(Effect::Wallpapers)
        ));
        assert!(state.wallpapers.is_some());
        assert!(state.press(&Press::Close, false).is_none());
        // Whole again: the same click runs.
        state.config_broken = None;
        assert!(matches!(
            state.press(&Press::NoExpiry, true),
            Some(Effect::Own(_))
        ));
    }

    #[test]
    fn the_fingerprint_switch_asks_once_and_shows_the_ask() {
        let mut state = State::default();
        assert!(matches!(
            state.press(&Press::FingerprintLock, true),
            Some(Effect::FingerprintLock(true))
        ));
        assert_eq!(state.fingerprint_pending, Some(true));
        // No second ask while the prompt is up, either way.
        assert!(state.press(&Press::FingerprintLock, false).is_none());
        assert_eq!(state.fingerprint_pending, Some(true));
        // The switch shows the state asked for, not the file's.
        let ui = |key: &str, _: &[(&str, &str)]| format!("<{key}>");
        let nodes = phoecord(&state, &Config::default(), &ui);
        assert!(nodes.iter().any(|n| matches!(
            n,
            Node::Switch {
                on: true,
                press: Press::FingerprintLock,
                ..
            }
        )));
        // Settled (the host clears it): the next ask runs.
        state.fingerprint_pending = None;
        assert!(matches!(
            state.press(&Press::FingerprintLock, false),
            Some(Effect::FingerprintLock(false))
        ));
    }

    #[test]
    fn the_opening_moves_when_a_field_stops_holding_its_text() {
        let mut state = State::default();
        let start = state.opening();
        state.enter(SectionPage::Themes);
        assert_eq!(state.opening(), start, "the first page is no move");
        state.enter(SectionPage::Themes);
        assert_eq!(state.opening(), start, "the same page again is none either");
        state.enter(SectionPage::Backup);
        assert_eq!(state.opening(), start + 1, "leaving a page is");
        state.typed(&FieldId::ThemeLink, "https://example.invalid/t.css");
        state.theme_installed();
        assert_eq!(state.opening(), start + 2, "a cleared link field is");
        state.typed(&FieldId::IconPackLink, "https://example.invalid/i.zip");
        state.icons_installed("https://example.invalid/other.zip");
        assert_eq!(
            state.opening(),
            start + 2,
            "another link typed meanwhile stays"
        );
        state.icons_installed("https://example.invalid/i.zip");
        assert_eq!(state.opening(), start + 3);
    }
}
