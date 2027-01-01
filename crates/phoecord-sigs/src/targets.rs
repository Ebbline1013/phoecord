//! The in-process transport's hook targets on one Desktop Phoenix image, found structurally:
//! the HTTP transport (`send`, the response future's vtable, the request and response layouts),
//! the host allocator shims, the gateway's inflater, per-frame handler, encoder and `send_text`,
//! and the two functions a next-frame callback is asked for with.
//!
//! Every address is an RVA (relative to the image base), so a result found in one process, or in
//! the exe on disk, is reused in another at a different base. Each target is located on its own:
//! a miss turns off only what needs it. [`Targets`] serializes, for the loader's per-build cache,
//! which trusts an entry only when [`crate::SOURCE`] (the locators' source hash) matches.

use crate::{
    Found,
    index::{Index, Isa},
    locate::{
        autocomplete::Autocomplete,
        calls::CallButtons,
        channel::SidebarWidths,
        chat::PaneCommands,
        composer_draft::ComposerDraft,
        ctrl_enter::CtrlEnter,
        edit_last::EditLast,
        elements::{ElementIds, ElementLayout, ElementRules},
        folder_icon::FolderGrid,
        frames::WindowRefresh,
        friends_page::FriendsPage,
        home_nav::NavSlot,
        http::{RequestLayout, ResponseLayout},
        loading_tip::LoadingTip,
        mana_theme::ManaTheme,
        media_viewer::AvatarViewer,
        member_header::MemberHeader,
        mention_avatars::MentionAvatars,
        message::UpdateParse,
        mosaic::Mosaic,
        panel_height::PanelHeight,
        quick_switcher::QuickSwitcher,
        reactions::BurstToggle,
        settings_menu::SettingsMenu,
        settings_page::SettingsPageFns,
        sounds::SoundCommands,
        system_badge::TrayIcon,
        text_selection::TextSelection,
        transport,
        voice_join::VoiceJoin,
        voice_name_view::VoiceNameView,
        voice_user_row::VoiceUserRow,
    },
};

/// `send` and what it reads and returns.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Http {
    /// Entry of `ReqwestTransport::send`.
    pub send: usize,
    /// The response future's vtable; `poll` is its slot `+0x18`.
    pub poll_vtable: usize,
    /// The `poll` function that slot holds.
    pub poll: usize,
    /// Where `send`'s request keeps its body, URL and method.
    pub request: RequestLayout,
    /// How `poll` hands back an answer, or why it was not decoded.
    pub response: Found<ResponseLayout>,
}

/// The host's `__rust_alloc` and `__rust_dealloc`, both or neither.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Allocator {
    pub alloc: usize,
    pub dealloc: usize,
}

/// The client's overlay render, `Workspace::render_overlays`: a function the UI thread runs while
/// it draws the main window, with the window and its `&mut Context` as its last two arguments.
/// The theme hook applies a theme there, where the client's `&mut App` is at hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OverlayRender {
    pub render: usize,
    /// How many arguments it takes counting the return slot first: five, four from build 2383.
    pub args: usize,
}

/// The names [`Targets::report`] prints, the signature names of `signatures/*.toml` where one
/// exists, in its order.
pub const NAMES: &[&str] = &[
    "rust_alloc",
    "rust_dealloc",
    "frame_schedule",
    "app_notify",
    "overlay_render",
    "mana_theme",
];

/// One locator, panics turned into its miss: a locator bug on a new build
/// must turn off only its own target, never take the loader down.
pub(crate) fn guard<T>(what: &str, run: impl FnOnce() -> Found<T>) -> Found<T> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)) {
        Ok(found) => found,
        Err(_) => Err(format!("the {what} locator panicked")),
    }
}

const UNUSED: &str = "not used by this loader";

/// Every target, each located on its own.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Targets {
    pub http: Found<Http>,
    pub allocator: Found<Allocator>,
    pub gateway_frames: Found<transport::GatewayFrames>,
    pub gateway_send: Found<usize>,
    pub gateway_send_text: Found<usize>,
    /// `schedule`, `closure_vtable` and `notify` are RVAs; `callbacks` is a field offset.
    pub frames: Found<transport::FrameRequests>,
    /// `bytes`'s static `Bytes` vtable, for replacing a request body.
    pub bytes_static: Found<usize>,
    /// The `ClientState` serializer `IDENTIFY` carries (the `full_ready` hook).
    pub client_state: Found<transport::ClientStateSerializer>,
    /// The client's theme global: every function is an RVA, `size`, `colors_size` and `layout`
    /// are sizes and offsets read from its code.
    pub mana_theme: Found<ManaTheme>,
    /// Where the theme hook applies a theme on the UI thread.
    pub overlay_render: Found<OverlayRender>,
    /// The client behaviour switches of the 2.4.23 plugins, each on its own.
    pub tweaks: Tweaks,
    /// The DM header's call buttons function ([`CallButtons`]), `func`'s RVA; NoAccidentalCalls
    /// (2.4.23) replaces the whole function. Kept apart from [`Targets::report`] like `tweaks`:
    /// a plugin's miss is not a failed build check.
    pub calls: Found<CallButtons>,
    /// `ChannelSidebar::column`'s RVA (`locate::channel::channel_sidebar`); CollapseChannels
    /// (2.4.23) replaces the whole function. Kept apart from [`Targets::report`] like `tweaks`.
    pub collapse_channels: Found<usize>,
    /// What sizes the server rail and the channel column (`locate::channel::sidebar_widths`), as
    /// RVAs; CollapsibleUI answers for a hidden list in them. Kept apart from
    /// [`Targets::report`] like `tweaks`.
    #[serde(default = "sidebar_widths_not_run")]
    pub sidebar_widths: Found<SidebarWidths>,
    /// The sender of the app sounds' commands and their layout (`locate::sounds`), `send` as an
    /// RVA; NotificationVolume (P.103) turns the volume down in them. Kept apart from
    /// [`Targets::report`] like `tweaks`.
    #[serde(default = "sounds_not_run")]
    pub sounds: Found<SoundCommands>,
    /// What gives the connecting screen its tip (`locate::loading_tip`), `pick` as an RVA;
    /// LoadingQuotes (P.78) answers in its place. Kept apart from [`Targets::report`] like
    /// `tweaks`.
    #[serde(default = "loading_tip_not_run")]
    pub loading_tip: Found<LoadingTip>,
    /// The picker's GIF send (`locate::gif_send`), which GifPaste takes. Kept apart from
    /// [`Targets::report`] like `tweaks`.
    pub gif_send: Found<usize>,
    /// The reaction picker's Super Reaction toggle (`locate::reactions::burst_toggle`), `model`
    /// and a `New` picker constructor as RVAs; SuperReactionTweaks (P.45) turns it on. Kept apart from [`Targets::report`]
    /// like `tweaks`.
    #[serde(default = "burst_toggle_not_run")]
    pub burst_toggle: Found<BurstToggle>,
    /// The chat autocomplete's emoji collect step and its match layout (`locate::autocomplete`),
    /// `build` and `collect` as RVAs; NoServerEmojis (P.39) takes custom emoji out of the matches
    /// before the step collects them. Kept apart from [`Targets::report`] like `tweaks`.
    #[serde(default = "autocomplete_not_run")]
    pub autocomplete: Found<Autocomplete>,
    /// The quick switcher's search and how its rows are laid out (`locate::quick_switcher`),
    /// `search` and `drop_row` as RVAs; QuickSwitcherFilter (P.108) moves other people's rows
    /// down, or takes them out, as it returns. Kept apart from [`Targets::report`] like `tweaks`.
    #[serde(default = "quick_switcher_not_run")]
    pub quick_switcher: Found<QuickSwitcher>,
    /// The Friends page's list, its rows and its tabs' texts (`locate::friends_page`), `list`,
    /// `gather` and `label.text` as RVAs; BetterFriendList orders the rows as they are gathered.
    /// Kept apart from [`Targets::report`] like `tweaks`.
    #[serde(default = "friends_page_not_run")]
    pub friends_page: Found<FriendsPage>,
    /// The check the Up arrow asks of each message (`locate::edit_last`), `check` as an RVA;
    /// MessageLogger answers no for a message it keeps after its deletion. macOS only. Kept apart
    /// from [`Targets::report`] like `tweaks`.
    #[serde(default = "edit_last_not_run")]
    pub edit_last: Found<EditLast>,
    /// The join functions a sidebar voice channel click reaches (`locate::voice_join`), as RVAs;
    /// VoiceChatDoubleClick (P.74) skips a single click. Kept apart from [`Targets::report`] like
    /// `tweaks`.
    pub voice_join: Found<VoiceJoin>,
    /// The "switch voice channel?" check (`locate::voice_switch`), as an RVA; VoiceChatDoubleClick
    /// answers no to it so the first click of a double click is not taken by the confirmation.
    #[serde(default = "voice_switch_not_run")]
    pub voice_switch: Found<crate::locate::voice_switch::SwitchConfirm>,
    /// The handler every keybind key reaches (`locate::global_key`, Windows), as an RVA; the
    /// loader lets a mouse button press heard by the OS-wide listener through while the client's
    /// window is in front, which the fullscreen stream viewer needs for push-to-talk.
    #[serde(default = "global_key_not_run")]
    pub global_key: Found<usize>,
    /// The dispatcher, focus observer, message box render and `Div::id` CtrlEnterSend (P.87) hooks
    /// (`locate::ctrl_enter`), as RVAs; the layouts are offsets. Kept apart from
    /// [`Targets::report`] like `tweaks`.
    pub ctrl_enter: Found<CtrlEnter>,
    /// Where a rich-text editor keeps its selection (`locate::text_selection`), offsets in its
    /// state; ComposerSelect (P.88) reads the caret there. Kept apart from [`Targets::report`]
    /// like `tweaks`.
    #[serde(default = "text_selection_not_run")]
    pub text_selection: Found<TextSelection>,
    /// Discord's parse of a `MESSAGE_UPDATE` (`locate::message::update_parse`, an RVA) and where
    /// its `Message` keeps its id, channel and edit time; HideMedia's stickers (`message_whole`).
    /// x86-64 only. Kept apart from [`Targets::report`] like `tweaks`.
    #[serde(default = "update_parse_not_run")]
    pub message_update_parse: Found<UpdateParse>,
    /// Where the message box's draft is on macOS arm64 (`locate::composer_draft`), offsets only;
    /// CharacterCounter reads it there. Kept apart from [`Targets::report`] like `tweaks`.
    #[serde(default = "composer_draft_not_run")]
    pub composer_draft: Found<ComposerDraft>,
    /// GPUI's `TextSystem::resolve_font` RVA (`locate::resolve_font`); FontChanger (2.4.27)
    /// rewrites the family it is given. Kept apart from [`Targets::report`] like `tweaks`.
    pub resolve_font: Found<usize>,
    /// The chat pane's reply and edit commands (`locate::chat::pane_commands`), as RVAs;
    /// MessageClickActions (2.4.18) runs them on a double click. Kept apart from
    /// [`Targets::report`] like `tweaks`.
    pub pane_commands: Found<PaneCommands>,
    /// The builder of the menu on a person (`locate::menu::user_menu_builder`), an RVA: it takes the
    /// person's id in its first argument after the return slot and the server's in the third; the
    /// user context menu hook reads them there. Kept apart from [`Targets::report`] like `tweaks`.
    pub user_menu: Found<usize>,
    /// The server list's entry function and render (`locate::rail`); the plugin buttons under
    /// Home (2.4.24). Kept apart from [`Targets::report`] like `tweaks`.
    pub rail: Found<Rail>,
    /// The server list in a row (HorizontalServerList).
    pub server_row: Found<ServerRow>,
    /// Its render and its open folder's area where they give UI nodes back, as RVAs: `server_row`
    /// misses there, and nothing hooks these yet (#1646).
    #[serde(default = "server_row_nodes_not_run")]
    pub server_row_nodes: Found<crate::locate::server_row::RailNodes>,
    /// What opens and closes a server folder, and where a server keeps its id
    /// (`locate::folder_switch`): BetterFolders' settings that open and close folders.
    #[serde(default = "folder_switch_not_run")]
    pub folder_switch: Found<crate::locate::folder_switch::FolderSwitch>,
    /// What gives the server list's entries their tooltips, with the argument their side is.
    pub rail_tooltips: Found<Vec<crate::locate::server_row::Tooltip>>,
    /// The server that is open, as the server list keeps it (`locate::rail::open_server`): the
    /// entry function, which reads it, as an RVA, and where `Rail` keeps it. The member list's
    /// marks (ForceOwnerCrown, ShowHiddenThings) read the server from it. Kept apart from
    /// [`Targets::report`] like `tweaks`.
    #[serde(default = "open_server_not_run")]
    pub open_server: Found<OpenServer>,
    /// What draws a server's tooltip in the server list (`locate::server_tooltip`): the render's RVA
    /// and where its `self` keeps the server's id. MemberCount's counts (P.81) are put under the
    /// tooltip's line. Kept apart from [`Targets::report`] like `tweaks`.
    #[serde(default = "server_tooltip_not_run")]
    pub server_tooltip: Found<ServerTooltip>,
    /// The message's media mosaic (`locate::mosaic::mosaic`), `func` and `child` as RVAs;
    /// NoMosaic (2.4.15) detours `func`. Kept apart from [`Targets::report`] like `tweaks`.
    pub mosaic: Found<Mosaic>,
    /// The grid a collapsed server folder draws its servers' icons in (`locate::folder_icon`),
    /// checked for the arguments a Win64 hook takes, its functions as RVAs; PlainFolderIcon (P.67)
    /// detours `grid`. Kept apart from [`Targets::report`] like `tweaks`.
    #[serde(default = "folder_grid_not_run")]
    pub folder_grid: Found<FolderGrid>,
    /// The chat model's markup walk, its text run push, its inline item push and the custom emoji
    /// URL (`locate::mention_avatars`), as RVAs; MentionAvatars (P.36) detours `run_push` and
    /// `emoji_url`. Kept apart from [`Targets::report`] like `tweaks`.
    #[serde(default = "mention_avatars_not_run")]
    pub mention_avatars: Found<MentionAvatars>,
    /// The drawing of a frame on Windows (`locate::frame_draw`), as an RVA; `Err` elsewhere.
    pub frame_draw: Found<usize>,
    /// The wrapper of `ITaskbarList3::SetOverlayIcon` (`locate::system_badge`), as an RVA;
    /// NoSystemBadge (P.64) detours it so the taskbar button gets no unread overlay. Kept apart
    /// from [`Targets::report`] like `tweaks`.
    #[serde(default = "not_run")]
    pub taskbar_overlay: Found<usize>,
    /// The tray icon's picture picker (`locate::system_badge`), as an RVA, and its unread and plain
    /// states; NoSystemBadge (P.64) detours it so the tray keeps its plain picture. Kept apart from
    /// [`Targets::report`] like `tweaks`.
    #[serde(default = "tray_icon_not_run")]
    pub tray_icon: Found<TrayIcon>,
    /// The member list's role group header builder and the item builder calling it
    /// (`locate::member_header`), as RVAs; RoleColorEverywhere's `memberList` (P.57) detours
    /// `builder`. Kept apart from [`Targets::report`] like `tweaks`.
    #[serde(default = "member_header_not_run")]
    pub member_header: Found<MemberHeader>,
    /// The channel list's voice user row builder, its theme lookup and the name colour's palette
    /// offset (`locate::voice_user_row`), as RVAs; RoleColorEverywhere's `voiceUsers` (P.97)
    /// detours `builder`. Kept apart from [`Targets::report`] like `tweaks`.
    #[serde(default = "voice_user_row_not_run")]
    pub voice_user_row: Found<VoiceUserRow>,
    /// The render of a voice user's name in the new channel list (`locate::voice_name_view`), its
    /// theme lookup and the name colour's palette offset, as RVAs; `voiceUsers` (P.97) detours
    /// `render`. A build without the new list has none. Kept apart from [`Targets::report`] like
    /// `tweaks`.
    #[serde(default = "voice_name_view_not_run")]
    pub voice_name_view: Found<VoiceNameView>,
    /// The message hover bar's builder, wrapper, native button builder and append
    /// (`locate::hover_bar::hover_bar`) with the node calls that add to it, as RVAs;
    /// Translate's button in the native hover bar (P.96) detours `build` and `wrap`. Kept apart
    /// from [`Targets::report`] like `tweaks`.
    #[serde(default = "hover_bar_not_run")]
    pub hover_bar: Found<crate::locate::hover_bar::HoverBar>,
    /// The builder of the media viewer's start for an avatar (`locate::media_viewer`), `build` as
    /// an RVA, and where its flags sit; ViewIcons (P.1) turns copy and save on once it returns.
    /// Kept apart from [`Targets::report`] like `tweaks`.
    #[serde(default = "avatar_viewer_not_run")]
    pub avatar_viewer: Found<AvatarViewer>,
    /// The settings cog's right-click menu (`locate::settings_menu`), its functions as RVAs;
    /// BetterSettings' `organizeMenu` (P.76) points `finish_call` at its own function. Kept apart
    /// from [`Targets::report`] like `tweaks`.
    #[serde(default = "settings_menu_not_run")]
    pub settings_menu: Found<SettingsMenu>,
    /// The image element's `into_any_element` (`locate::image::image_into_any`, #438) as an RVA,
    /// and the element's size: the loader's `element_image_into_any` in place of a per-build
    /// signature, taken only when the size is the one the loader builds.
    pub image_into_any: Found<(usize, usize)>,
    /// Each view render of [`crate::locate::views::VIEW_TYPES`] by its loader name, as an RVA
    /// (2.4.30): the loader's `*_render` targets in place of per-build signatures.
    #[serde(default)]
    pub view_renders: Vec<(String, Found<usize>)>,
    /// The names of [`Targets::view_renders`] found as a traced render
    /// ([`crate::locate::views::view_traced_render`], Canary 2.0.102293 on): their output is the
    /// `AnyElement` itself, not the view's own element.
    #[serde(default)]
    pub traced_views: Vec<String>,
    /// The names of the signature table that a structural locator also finds
    /// ([`crate::table`]), for builds without a table of their own.
    #[serde(default)]
    pub table: Vec<(String, Found<usize>)>,
    /// The struct layouts the hooks read ([`crate::table::Layouts`]).
    pub layouts: crate::table::Layouts,
    /// What PhoeCord's settings page hooks and calls, as RVAs
    /// ([`crate::locate::settings_page`]), where the loader's own AOBs miss (Discord 2.0.x).
    #[serde(default = "settings_page_not_run")]
    pub settings_page: Found<SettingsPageFns>,
    /// The `ClientAccessGate` read (`locate::access_gate`), an RVA: the loader patches it to
    /// [`crate::locate::NO_GATE`] so Phoenix's sign-in path always sees "no gate" (P.89, the macOS
    /// access screen; Windows has its own early hook, `hooks::access_gate`). Kept apart from
    /// [`Targets::report`] like `tweaks`: a miss turns this one feature off, it is not a failed
    /// build check.
    #[serde(default = "access_gate_not_run")]
    pub access_gate: Found<usize>,
    /// `client_access::enforced` (`locate::access_enforced`), an RVA: while it answers true the
    /// client drops every message alert. On macOS the loader patches it to
    /// [`crate::locate::RETURN_FALSE`] so a gated account, once past the access screen, still gets
    /// its alerts. Kept apart from [`Targets::report`] like `access_gate`.
    #[serde(default = "access_gate_not_run")]
    pub access_enforced: Found<usize>,
    /// The access module's "are message alerts held?" (`locate::alert_hold`), an RVA: on Windows,
    /// Linux and macOS the loader answers it with "no", so an account past the access screen still gets
    /// its alerts (#1096). Kept apart from [`Targets::report`] like `access_gate`.
    #[serde(default = "access_gate_not_run")]
    pub alert_hold: Found<usize>,
    /// The inlined copies of `client_access::enforced` when it has no function of its own
    /// (arm64 2.0.101652, `locate::access_enforced_inlined`), as the RVAs of the `ldrb` of the
    /// flag in each: the loader rewrites each with [`crate::locate::flag_set`].
    #[serde(default = "access_inlined_not_run")]
    pub access_enforced_inlined: Found<Vec<usize>>,
    /// Discord's build-expiry state (`locate::build_expiry`), as RVAs: `state` is where `tail`'s
    /// `len` bytes ("not expiring") are written when `[phoenix] no_expiry` is on. Kept apart from
    /// [`Targets::report`] like `access_gate`.
    #[serde(default = "build_expiry_not_run")]
    pub build_expiry: Found<crate::locate::build_expiry::BuildExpiry>,
    /// GPUI's container layout and the window's element ID stack (`locate::elements`, from
    /// The reference mod's element rules): `layout.div_layout` and `layout.children_layout` as RVAs, the
    /// rest offsets. The element ID recorder (`hooks::element_ids`) hooks `div_layout` while it
    /// records. Kept apart from [`Targets::report`] like `tweaks`.
    #[serde(default = "element_ids_not_run")]
    pub element_ids: Found<ElementIds>,
    /// Everything the element rules engine hooks and writes (`locate::elements::element_rules`,
    /// from the reference mod's element rules): its code addresses ([`ElementRules::code`]) as RVAs, the
    /// rest offsets; `svg`, `nodes` and `paints` each may miss alone. Kept apart from
    /// [`Targets::report`] like `element_ids`.
    #[serde(default = "element_rules_not_run")]
    pub element_rules: Found<ElementRules>,
    /// GPUI's `TextSystem::add_fonts` RVA (`locate::add_fonts`): a theme's `@font-face` files are
    /// handed to it. Kept apart from [`Targets::report`] like `element_ids`.
    #[serde(default = "not_run")]
    pub add_fonts: Found<usize>,
    /// What picks a display name's font (`locate::name_font`): Discord keeps the widths of names by
    /// the family it names, so a theme's `@font-face` family goes there too. Kept apart from
    /// [`Targets::report`] like `element_ids`.
    #[serde(default = "not_run")]
    pub name_font: Found<usize>,
    /// GPUI's inlined `Window::refresh` (`locate::frames::window_refresh`): `set_dirty` as an RVA,
    /// the window's `invalidator` and `refreshing` offsets. The element rules engine refreshes the
    /// window when its rules change, so views GPUI caches render with them at once. Kept apart from
    /// [`Targets::report`] like `element_ids`.
    #[serde(default = "window_refresh_not_run")]
    pub window_refresh: Found<WindowRefresh>,
    /// The user panel's height the sidebar's lists leave room for
    /// (`locate::panel_height::panel_height`, Windows, Linux and macOS): `scale` and `scale_key` as RVAs,
    /// the rest offsets. SpotifyControls' card adds its own height there. Kept apart from
    /// [`Targets::report`] like `element_ids`.
    #[serde(default = "panel_height_not_run")]
    pub panel_height: Found<PanelHeight>,
    /// GPUI's `TaffyLayoutEngine::layout_bounds` RVA (`locate::elements::layout_bounds`): the
    /// element ID recorder reads each container's laid-out bounds from what it returns. Kept apart
    /// from [`Targets::report`] like `element_ids`.
    #[serde(default = "not_run")]
    pub layout_bounds: Found<usize>,
    /// GPUI's `App::read_from_primary` RVA (`locate::middle_paste::read_from_primary`): with
    /// NoMiddleClickPaste (P.38) on and `pasteScope = "always"`, the Linux loader overwrites it with
    /// [`crate::locate::middle_paste::X86_NO_PRIMARY`], so no middle click pastes. Kept apart from
    /// [`Targets::report`] like `access_gate`.
    #[serde(default = "not_run")]
    pub read_from_primary: Found<usize>,
    /// The rich-text field's middle press (`locate::middle_paste::middle_press`): `press` as an
    /// RVA, the rest offsets. NoMiddleClickPaste's `pasteScope = "focus"` hooks it. Kept apart
    /// like `read_from_primary`.
    #[serde(default = "middle_press_not_run")]
    pub middle_press: Found<crate::locate::middle_paste::MiddlePress>,
    /// The client's text area of several lines (`locate::fields::text_area`): the Quick CSS
    /// editor. Its functions as RVAs. Kept apart from [`Targets::report`] like `element_ids`.
    #[serde(default = "text_area_not_run")]
    pub text_area: Found<crate::locate::fields::TextArea>,
    /// Where a bundled icon is asked for and read (`locate::svg::bundled_icons`), as RVAs: an icon
    /// pack answers there. Kept apart from [`Targets::report`] like `element_ids`.
    #[serde(default = "bundled_icons_not_run")]
    pub bundled_icons: Found<crate::locate::svg::BundledIcons>,
    /// Where a standard emoji's picture is read, its names and the picker's sheets
    /// (`locate::emoji_art`), as RVAs: EmojiSet answers there. Kept apart from
    /// [`Targets::report`] like `element_ids`.
    #[serde(default = "emoji_art_not_run")]
    pub emoji_art: Found<crate::locate::emoji_art::EmojiArt>,
}

fn emoji_art_not_run() -> Found<crate::locate::emoji_art::EmojiArt> {
    Err("not located by this locator code".to_owned())
}

fn text_area_not_run() -> Found<crate::locate::fields::TextArea> {
    Err("not located by this locator code".to_owned())
}

fn bundled_icons_not_run() -> Found<crate::locate::svg::BundledIcons> {
    Err("not located by this locator code".to_owned())
}

fn voice_switch_not_run() -> Found<crate::locate::voice_switch::SwitchConfirm> {
    Err("not located by this locator code".to_owned())
}

fn global_key_not_run() -> Found<usize> {
    Err("not located by this locator code".to_owned())
}

fn middle_press_not_run() -> Found<crate::locate::middle_paste::MiddlePress> {
    Err("not located by this locator code".to_owned())
}

fn panel_height_not_run() -> Found<PanelHeight> {
    Err("not located by this locator code".to_owned())
}

fn window_refresh_not_run() -> Found<WindowRefresh> {
    Err("not located by this locator code".to_owned())
}

fn element_rules_not_run() -> Found<ElementRules> {
    Err("not located by this locator code".to_owned())
}

fn element_ids_not_run() -> Found<ElementIds> {
    Err("not located by this locator code".to_owned())
}

fn text_selection_not_run() -> Found<TextSelection> {
    Err("not located by this locator code".to_owned())
}

fn update_parse_not_run() -> Found<UpdateParse> {
    Err("not located by this locator code".to_owned())
}

fn composer_draft_not_run() -> Found<ComposerDraft> {
    Err("not located by this locator code".to_owned())
}

fn burst_toggle_not_run() -> Found<BurstToggle> {
    Err("not located by this locator code".to_owned())
}

fn sidebar_widths_not_run() -> Found<SidebarWidths> {
    Err("not located by this locator code".to_owned())
}

fn loading_tip_not_run() -> Found<LoadingTip> {
    Err("not located by this locator code".to_owned())
}

fn sounds_not_run() -> Found<SoundCommands> {
    Err("not located by this locator code".to_owned())
}

fn autocomplete_not_run() -> Found<Autocomplete> {
    Err("not located by this locator code".to_owned())
}

fn quick_switcher_not_run() -> Found<QuickSwitcher> {
    Err("not located by this locator code".to_owned())
}

fn friends_page_not_run() -> Found<FriendsPage> {
    Err("not located by this locator code".to_owned())
}

fn edit_last_not_run() -> Found<EditLast> {
    Err("not located by this locator code".to_owned())
}

fn access_gate_not_run() -> Found<usize> {
    Err("not located by this locator code".to_owned())
}

fn access_inlined_not_run() -> Found<Vec<usize>> {
    Err("not located by this locator code".to_owned())
}

fn build_expiry_not_run() -> Found<crate::locate::build_expiry::BuildExpiry> {
    Err("not located by this locator code".to_owned())
}

fn settings_page_not_run() -> Found<SettingsPageFns> {
    Err("not located by this locator code".to_owned())
}

fn muted_badge_not_run() -> Found<Patch> {
    Err("not run on this cached result".into())
}

fn message_buttons_not_run() -> Found<Patch> {
    Err("not run on this cached result".into())
}

fn phone_mark_not_run() -> Found<Patch> {
    Err("not run on this cached result".into())
}

fn phone_marks_not_run() -> Found<Vec<Patch>> {
    Err("not run on this cached result".into())
}

fn on_mobile_not_run() -> Found<usize> {
    Err("not run on this cached result".into())
}

fn stream_gates_not_run() -> Found<Vec<Patch>> {
    Err("not run on this cached result".into())
}

fn stream_hd_not_run() -> Found<Patch> {
    Err("not run on this cached result".into())
}

fn pfw_not_run() -> Found<Patch> {
    Err("not run on this cached result".into())
}

fn animate_not_run() -> Found<Patch> {
    Err("not run on this cached result".into())
}

fn settings_fade_not_run() -> Found<[Patch; 3]> {
    Err("not run on this cached result".into())
}

fn settings_menu_not_run() -> Found<SettingsMenu> {
    Err("not located by this locator code".to_owned())
}

fn avatar_viewer_not_run() -> Found<AvatarViewer> {
    Err("not located by this locator code".to_owned())
}

fn member_header_not_run() -> Found<MemberHeader> {
    Err("not located by this locator code".to_owned())
}

fn voice_user_row_not_run() -> Found<VoiceUserRow> {
    Err("not located by this locator code".to_owned())
}

fn voice_name_view_not_run() -> Found<VoiceNameView> {
    Err("not located by this locator code".to_owned())
}

fn hover_bar_not_run() -> Found<crate::locate::hover_bar::HoverBar> {
    Err("not located by this locator code".to_owned())
}

fn mention_avatars_not_run() -> Found<MentionAvatars> {
    Err("not located by this locator code".to_owned())
}

fn not_run() -> Found<usize> {
    Err("not located by this locator code".to_owned())
}

fn tray_icon_not_run() -> Found<TrayIcon> {
    Err("not located by this locator code".to_owned())
}

fn folder_grid_not_run() -> Found<FolderGrid> {
    Err("not located by this locator code".to_owned())
}

fn folder_parts_not_run() -> Found<crate::locate::server_row::FolderParts> {
    Err("not run".into())
}

fn entry_parts_not_run() -> Found<crate::locate::server_row::EntryParts> {
    Err("not run".into())
}

fn server_row_nodes_not_run() -> Found<crate::locate::server_row::RailNodes> {
    Err("not located by this locator code".to_owned())
}

fn folder_switch_not_run() -> Found<crate::locate::folder_switch::FolderSwitch> {
    Err("not located by this locator code".to_owned())
}

fn open_server_not_run() -> Found<OpenServer> {
    Err("not located by this locator code".to_owned())
}

fn server_tooltip_not_run() -> Found<ServerTooltip> {
    Err("not located by this locator code".to_owned())
}

/// The server list's tooltip ([`crate::locate::server_tooltip::tooltip`]): `render` (an RVA) is
/// `fn(out: &mut Option<AnyElement>, &self, window, cx) -> out`, and `self` keeps the server's id
/// (a `u64`) at `guild`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ServerTooltip {
    pub render: usize,
    pub guild: isize,
}

/// Where the server list keeps the server that is open ([`crate::locate::rail::open_server`]):
/// an `Option<GuildId>` in `Rail`, its tag (1 when a server is open) a whole word at `field` and
/// the server's id at `field + 8`, read by the entry function `item` (an RVA), whose second
/// argument is the `Rail`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OpenServer {
    pub item: usize,
    pub field: isize,
}

/// The server list's entry function and render, with where its list state sits (RVAs and field
/// offsets, [`crate::locate::rail`]): the buttons under Home (2.4.24) draw in the entry function
/// and make the list measure its entries anew from the render.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Rail {
    /// `fn(out, &Rail, index, u32, bool, window, cx) -> out`, which draws entry `index`.
    pub item: usize,
    /// `fn(out, &Rail, window, cx) -> out`, the list's render.
    pub render: usize,
    /// Where `Rail` keeps its `ListState` (a pointer to the box of an `Rc<RefCell<_>>`).
    pub field: isize,
    /// Where that box keeps the `RefCell`'s borrow count.
    pub borrow: isize,
    /// `ListState::remeasure(&self)`.
    pub remeasure: usize,
    /// Whether the render is `fn(&Rail, window, cx) -> node` instead (Canary 2.0.102293 on): a UI
    /// node back in the return register, no return slot, the list first.
    #[serde(default)]
    pub node: bool,
}

/// What the server list in a row needs besides [`Rail`] ([`crate::locate::server_row`]), code as
/// RVAs.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ServerRow {
    pub folders: crate::locate::server_row::Folders,
    /// The closure that sizes an open folder's servers.
    pub area: usize,
    /// Whether [`ServerRow::area`] is `fn(node, &captures) -> node` (Canary 2.0.102272 and later)
    /// and not `fn(out, div, &captures) -> out`.
    #[serde(default)]
    pub area_node: bool,
    /// The calls that put an open folder together, where it is made of nodes.
    #[serde(default = "folder_parts_not_run")]
    pub parts: Found<crate::locate::server_row::FolderParts>,
    /// The calls that make elements of the list's line and entries, where they are nodes.
    #[serde(default = "entry_parts_not_run")]
    pub entries: Found<crate::locate::server_row::EntryParts>,
    /// The folder's open transition.
    pub transition: usize,
    pub width: crate::locate::server_row::RailWidth,
}

/// A one-instruction rewrite of the client's code ([`CodePatch`] with its site as an RVA): `len`
/// bytes at `site`, `shipped` as the build has them and `patched` as the plugin wants them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Patch {
    pub site: usize,
    pub len: usize,
    pub shipped: [u8; 8],
    pub patched: [u8; 8],
}

impl Patch {
    /// The bytes the build has at `site`.
    pub fn shipped(&self) -> &[u8] {
        &self.shipped[..self.len.min(8)]
    }

    /// The bytes that replace them.
    pub fn patched(&self) -> &[u8] {
        &self.patched[..self.len.min(8)]
    }
}

/// What the 2.4.23 plugins that change the client's behaviour patch or replace, each located on
/// its own: a miss turns off only the plugin (or the switch) that needs it. RVAs.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Tweaks {
    /// SpotifyTweaks `keepPlayingInVoice`: the entry of the function that pauses Spotify after
    /// 30 s of talking in voice, made to return at once.
    pub spotify_auto_pause: Found<Patch>,
    /// SpotifyTweaks `keepActivityWhenIdle`: the presence builder's idle test, made to keep the
    /// Spotify activity.
    pub spotify_idle_activity: Found<Patch>,
    /// MoreQuickReactions: the RVA of the message hover bar's quick reaction count (the `3` of its
    /// `take(3)`) and the four code bytes that hold it — an `imm32` on x86-64, a `movz` on arm64.
    /// The count is set from config, so the loader rewrites these bytes rather than sigs building a
    /// finished patch.
    pub quick_reactions: Found<(usize, [u8; 4])>,
    /// MoreAccounts: every immediate that keeps the account switcher to five accounts
    /// (`locate::more_accounts`), the split of the saved list first. Like `quick_reactions`, the
    /// count comes from config, so the loader rewrites these for it; all of them or none.
    #[serde(default = "more_accounts_not_run")]
    pub more_accounts: Found<Vec<crate::locate::more_accounts::Limit>>,
    /// SendAndForget: the entry of the function the forward dialog calls to open the one
    /// destination's channel, made to return at once.
    pub stay_after_forward: Found<Patch>,
    /// HideComposerButtons `gift`: the branch that leaves the chat bar's Nitro gift button out,
    /// made unconditional.
    pub composer_gift: Found<Patch>,
    /// AlwaysExpandRoles: the two patches that draw every role of a profile popout and leave
    /// out the "View All Roles" button (`locate::profile_roles`), in the order to write them.
    pub expand_roles: Found<[Patch; 2]>,
    /// DisableCallIdle `dmCall`: the entry of the solo DM call timer's `poll`, made to end its
    /// future at once.
    pub call_idle_dm: Found<Patch>,
    /// DisableCallIdle `guildAfk`: the entries of the server AFK move and disconnect timers'
    /// `poll`s, made to end their futures at once, in that order.
    pub call_idle_afk: Found<[Patch; 2]>,
    /// NoPendingCount `hideFriendRequestsCount`: the friend requests count made to answer 0, at
    /// its entry on x86-64, and on macOS arm64 at the end of it and of the Home count's and badge's
    /// copies of it (`locate::counts::friend_requests_patches`), in that order.
    pub no_friend_count: Found<Vec<Patch>>,
    /// NoAnimations `messageFade`: the two calls to Mana's instant-motion check in the message
    /// arrival and deleted row renders, made to answer true, in that order.
    pub no_message_fade: Found<[Patch; 2]>,
    /// NoOnboardingDelay: the two 3-second waits of a server's onboarding page, made zero
    /// (`locate::onboarding`), in address order.
    pub onboarding_delay: Found<[Patch; 2]>,
    /// ColorSighted: what shapes a status mark made to see every status as online
    /// (`locate::color_sighted`): on x86-64 the hole of a mark at rest, then the two patches of
    /// its animation; on arm64 the animation's two only.
    pub status_shape: Found<Vec<Patch>>,
    /// DontRoundMyTimestamps: relative timestamps rounded down (`locate::relative_time`), the
    /// six rounds of `relativeTime` (on Linux their one load of `round`) and the next-change one
    /// made `floor`, then its `0.5` read at a `1.0`, in that order.
    pub round_down: Found<Vec<Patch>>,
    /// MutedServersActivityBadge: the server activity summary made to treat a muted server as any
    /// other (`locate::muted_media`).
    #[serde(default = "muted_badge_not_run")]
    pub muted_badge: Found<Patch>,
    /// ShowAllMessageButtons: the message hover bar's extra buttons without Shift
    /// (`locate::message_buttons`).
    #[serde(default = "message_buttons_not_run")]
    pub message_buttons: Found<Patch>,
    /// PlatformIndicators: an avatar's phone mark in every status (`locate::phone_mark`), one
    /// patch per avatar body.
    #[serde(default = "phone_marks_not_run")]
    pub phone_mark: Found<Vec<Patch>>,
    /// The same on the client's second avatar (`locate::phone_mark::any_status_view`).
    #[serde(default = "phone_mark_not_run")]
    pub phone_mark_view: Found<Patch>,
    /// The function drawing the second avatar's mark while it changes
    /// (`locate::phone_mark::mark_shape`), as an RVA. Not a patch.
    #[serde(default = "on_mobile_not_run")]
    pub mark_shape: Found<usize>,
    /// The one drawing it the rest of the time (`locate::phone_mark::mark_at_rest`), as an RVA.
    /// Not a patch.
    #[serde(default = "on_mobile_not_run")]
    pub mark_at_rest: Found<usize>,
    /// PlatformIndicators: the client's own `is_on_mobile(state, user)` (`locate::phone_mark`), as
    /// an RVA. Not a patch.
    #[serde(default = "on_mobile_not_run")]
    pub on_mobile: Found<usize>,
    /// StreamerModeOnStream: the client's own `set_streamer_mode(enabled, automatic, cx)`
    /// (`locate::streamer_mode`), which `Host::set_streamer_mode` calls. Not a patch.
    pub streamer_mode: Found<usize>,
    /// InstantScreenshare: the client's own Go Live start and stop (`locate::go_live`), as RVAs.
    /// Not a patch; here so a miss is no failed build check.
    #[serde(default = "go_live_not_run")]
    pub go_live: Found<crate::locate::go_live::GoLive>,
    /// InstantScreenshare's `source` = a camera: the client's list of devices and the choice of
    /// one (`locate::go_live::cameras`), as RVAs. Not a patch.
    #[serde(default = "go_live_cameras_not_run")]
    pub go_live_cameras: Found<crate::locate::go_live::Cameras>,
    /// InstantScreenshare `autoMute` and `autoDeafen`: the client's own mute and deafen of
    /// yourself (`locate::self_mute`), as RVAs. Not a patch.
    #[serde(default = "self_mute_not_run")]
    pub self_mute: Found<crate::locate::self_mute::SelfMute>,
    /// VoicePing `others`: the voice gateway's text frame decoder (`locate::voice_gateway`), as
    /// an RVA. Not a patch: its entry is detoured to read who sends which audio stream.
    #[serde(default = "voice_gateway_not_run")]
    pub voice_gateway: Found<usize>,
    /// FakeNitro `enableStreamQualityBypass`: one 4-byte patch per gated row of Phoenix's static
    /// `ApplicationStreamSettingRequirements` tables (`locate::stream::requirement_gates`), each
    /// opening the row's premium gates, in address order.
    #[serde(default = "stream_gates_not_run")]
    pub stream_gates: Found<Vec<Patch>>,
    /// FakeNitro `enableStreamQualityBypass`, the viewer tile's "HD" button: the premium check
    /// `can_use_hd_stream` answering true (`locate::stream::hd_gate_patch`), which the tile's
    /// quality state reads besides the tables above.
    #[serde(default = "stream_hd_not_run")]
    pub stream_hd: Found<Patch>,
    /// AlwaysAnimate: the `animate_emoji` setting's getter answering true
    /// (`locate::animate::emoji_patch`).
    #[serde(default = "animate_not_run")]
    pub animate_emoji: Found<Patch>,
    /// AlwaysAnimate: the `gif_auto_play` setting's getter answering true
    /// (`locate::animate::gif_patch`).
    #[serde(default = "animate_not_run")]
    pub animate_gifs: Found<Patch>,
    /// AlwaysAnimate: the `animate_stickers` setting's getter answering "always animate"
    /// (`locate::animate::sticker_patch`).
    #[serde(default = "animate_not_run")]
    pub animate_stickers: Found<Patch>,
    /// AlwaysAnimate: the profile banner's hover gate made to ask the media policy also for the
    /// DM's user profile panel (`locate::animate::hover_patch`, #1010).
    #[serde(default = "animate_not_run")]
    pub animate_hover: Found<Patch>,
    /// BetterSettings `disableFade`: the layer host's open, close and sidebar fade branches
    /// rewritten so the settings layers show and go at once (`locate::settings_fade`), in that
    /// order.
    #[serde(default = "settings_fade_not_run")]
    pub settings_fade: Found<[Patch; 3]>,
    /// MediaPlaybackSpeed: the video speed slider made to go from 0.25 to 3
    /// (`locate::playback_speed::video`).
    #[serde(default = "playback_speed_not_run")]
    pub video_speed: Found<Vec<Patch>>,
    /// MediaPlaybackSpeed: the voice message button made to go through eight speeds from 0.25 to
    /// 3 (`locate::playback_speed::voice`).
    #[serde(default = "playback_speed_not_run")]
    pub voice_speed: Found<Vec<Patch>>,
    /// PermissionFreeWill `lockout`: the lockout test of Discord's own channel permission editor
    /// made to find no permission taken away (`locate::permission_editor`).
    #[serde(default = "pfw_not_run")]
    pub pfw_lockout: Found<Patch>,
    /// PermissionFreeWill `onboarding`: the same editor's branch into the onboarding check made
    /// to always skip it (`locate::permission_editor`).
    #[serde(default = "pfw_not_run")]
    pub pfw_onboarding: Found<Patch>,
    /// The `Svg` element builders, as RVAs: what draws PhoeCord's icon buttons with the client's
    /// bundled icons (`locate::svg`). Not a patch; here so a miss is no failed build check.
    pub svg: Found<crate::locate::svg::SvgBuilders>,
    /// GPUI's `Img` builders (`locate::image`), as RVAs: `img(&str)` makes a picture from a URL
    /// the client's HTTP client loads, which the theme's background picture is drawn with where
    /// the client's own image element is not located (arm64). Not a patch; here so a miss is no
    /// failed build check.
    #[serde(default = "img_not_run")]
    pub img: Found<crate::locate::image::ImgBuilders>,
    /// HideNitroClutter: the Nitro Home row's slot above the DM list
    /// (`locate::home_nav`), its address and its `visible` function as RVAs (0 for none).
    #[serde(default = "nav_not_run")]
    pub nav_nitro: Found<NavSlot>,
    /// HideNitroClutter: the Shop row's slot.
    #[serde(default = "nav_not_run")]
    pub nav_shop: Found<NavSlot>,
    /// HideNitroClutter: the Quests row's slot.
    #[serde(default = "nav_not_run")]
    pub nav_quests: Found<NavSlot>,
    /// HideNitroClutter: the "In case you missed it" row's slot.
    #[serde(default = "nav_not_run")]
    pub nav_icymi: Found<NavSlot>,
}

fn playback_speed_not_run() -> Found<Vec<Patch>> {
    Err("not run on this cached result".into())
}

fn nav_not_run() -> Found<NavSlot> {
    Err("not run on this cached result".into())
}

fn go_live_not_run() -> Found<crate::locate::go_live::GoLive> {
    Err("not run on this cached result".into())
}

fn go_live_cameras_not_run() -> Found<crate::locate::go_live::Cameras> {
    Err("not run on this cached result".into())
}

fn self_mute_not_run() -> Found<crate::locate::self_mute::SelfMute> {
    Err("not run on this cached result".into())
}

fn voice_gateway_not_run() -> Found<usize> {
    Err("not run on this cached result".into())
}

fn img_not_run() -> Found<crate::locate::image::ImgBuilders> {
    Err("not run on this cached result".into())
}

fn more_accounts_not_run() -> Found<Vec<crate::locate::more_accounts::Limit>> {
    Err("not run on this cached result".into())
}

/// The names [`Tweaks::report`] prints, in its order.
pub const TWEAK_NAMES: &[&str] = &[
    "spotify_auto_pause",
    "spotify_idle_activity",
    "quick_reactions",
    "more_accounts",
    "stay_after_forward",
    "composer_gift",
    "expand_roles",
    "call_idle_dm",
    "call_idle_afk",
    "no_friend_count",
    "no_message_fade",
    "onboarding_delay",
    "status_shape",
    "round_down",
    "muted_badge",
    "message_buttons",
    "phone_mark",
    "phone_mark_view",
    "mark_shape",
    "mark_at_rest",
    "on_mobile",
    "streamer_mode",
    "go_live",
    "go_live_cameras",
    "self_mute",
    "voice_gateway",
    "stream_gates",
    "stream_hd",
    "animate_emoji",
    "animate_gifs",
    "animate_stickers",
    "animate_hover",
    "settings_fade",
    "video_speed",
    "voice_speed",
    "pfw_lockout",
    "pfw_onboarding",
    "svg",
    "img",
    "nav_nitro",
    "nav_shop",
    "nav_quests",
    "nav_icymi",
];

impl Tweaks {
    /// Every tweak missed for the same reason.
    pub fn missed(why: &str) -> Tweaks {
        Tweaks {
            spotify_auto_pause: Err(why.to_owned()),
            spotify_idle_activity: Err(why.to_owned()),
            quick_reactions: Err(why.to_owned()),
            more_accounts: Err(why.to_owned()),
            stay_after_forward: Err(why.to_owned()),
            composer_gift: Err(why.to_owned()),
            expand_roles: Err(why.to_owned()),
            call_idle_dm: Err(why.to_owned()),
            call_idle_afk: Err(why.to_owned()),
            no_friend_count: Err(why.to_owned()),
            no_message_fade: Err(why.to_owned()),
            onboarding_delay: Err(why.to_owned()),
            status_shape: Err(why.to_owned()),
            round_down: Err(why.to_owned()),
            muted_badge: Err(why.to_owned()),
            message_buttons: Err(why.to_owned()),
            phone_mark: Err(why.to_owned()),
            phone_mark_view: Err(why.to_owned()),
            mark_shape: Err(why.to_owned()),
            mark_at_rest: Err(why.to_owned()),
            on_mobile: Err(why.to_owned()),
            streamer_mode: Err(why.to_owned()),
            go_live: Err(why.to_owned()),
            go_live_cameras: Err(why.to_owned()),
            self_mute: Err(why.to_owned()),
            voice_gateway: Err(why.to_owned()),
            stream_gates: Err(why.to_owned()),
            stream_hd: Err(why.to_owned()),
            animate_emoji: Err(why.to_owned()),
            animate_gifs: Err(why.to_owned()),
            animate_stickers: Err(why.to_owned()),
            animate_hover: Err(why.to_owned()),
            settings_fade: Err(why.to_owned()),
            video_speed: Err(why.to_owned()),
            voice_speed: Err(why.to_owned()),
            pfw_lockout: Err(why.to_owned()),
            pfw_onboarding: Err(why.to_owned()),
            svg: Err(why.to_owned()),
            img: Err(why.to_owned()),
            nav_nitro: Err(why.to_owned()),
            nav_shop: Err(why.to_owned()),
            nav_quests: Err(why.to_owned()),
            nav_icymi: Err(why.to_owned()),
        }
    }

    /// Only the builders the loader draws with; the plugin-era tweaks are
    /// no longer computed.
    fn locate(ix: &Index<'_>, rva: impl Fn(usize) -> usize + Copy) -> Tweaks {
        let mut tweaks = Tweaks::missed(UNUSED);
        tweaks.svg = guard("svg builders", || {
            crate::locate::svg::svg_builders(ix).map(|s| crate::locate::svg::SvgBuilders {
                new: rva(s.new),
                path: rva(s.path),
                into_any: rva(s.into_any),
                ..s
            })
        });
        tweaks.img = guard("img builders", || {
            crate::locate::gpui::gpui(ix)
                .and_then(|gpui| crate::locate::gpui_layout::gpui_layouts(ix, &gpui))
                .and_then(|layouts| {
                    crate::locate::image::img_builders(ix, layouts.div.interactivity_size)
                })
                .map(|i| crate::locate::image::ImgBuilders {
                    new: rva(i.new),
                    into_any: rva(i.into_any),
                    inline_media: i.inline_media.map(rva),
                    inline_prepaint: i.inline_prepaint.map(rva),
                    location: i.location.map(rva),
                    ..i
                })
        });
        tweaks
    }

    /// One line per tweak, `(name, Ok(RVA) or Err(why))`, in [`TWEAK_NAMES`]' order. Kept apart
    /// from [`Targets::report`]: a plugin's miss is not a failed build check.
    pub fn report(&self) -> Vec<(&'static str, Result<String, String>)> {
        let patch = |p: &Found<Patch>| {
            p.as_ref()
                .map(|p| {
                    format!(
                        "{:#010x} {:02x?} -> {:02x?}",
                        p.site,
                        p.shipped(),
                        p.patched()
                    )
                })
                .map_err(Clone::clone)
        };
        let pair = |p: &Found<[Patch; 2]>| {
            p.as_ref()
                .map(|[a, b]| {
                    let one = |p: &Patch| {
                        format!(
                            "{:#010x} {:02x?} -> {:02x?}",
                            p.site,
                            p.shipped(),
                            p.patched()
                        )
                    };
                    format!("{}; {}", one(a), one(b))
                })
                .map_err(Clone::clone)
        };
        // The first site and how many: most of a speed list's patches are its numbers.
        let sites = |p: &Found<Vec<Patch>>| {
            p.as_ref()
                .map(|all| {
                    let first = all.first().map_or(0, |p| p.site);
                    format!("{first:#010x} and {} more", all.len().saturating_sub(1))
                })
                .map_err(Clone::clone)
        };
        vec![
            ("spotify_auto_pause", patch(&self.spotify_auto_pause)),
            ("spotify_idle_activity", patch(&self.spotify_idle_activity)),
            (
                "quick_reactions",
                self.quick_reactions
                    .as_ref()
                    .map(|(site, code)| format!("{site:#010x} {code:02x?}"))
                    .map_err(Clone::clone),
            ),
            (
                "more_accounts",
                self.more_accounts
                    .as_ref()
                    .map(|all| {
                        all.iter()
                            .map(|l| format!("{:#010x} {:02x?}", l.site, &l.shipped[..l.len()]))
                            .collect::<Vec<_>>()
                            .join("; ")
                    })
                    .map_err(Clone::clone),
            ),
            ("stay_after_forward", patch(&self.stay_after_forward)),
            ("composer_gift", patch(&self.composer_gift)),
            ("expand_roles", pair(&self.expand_roles)),
            ("call_idle_dm", patch(&self.call_idle_dm)),
            ("call_idle_afk", pair(&self.call_idle_afk)),
            (
                "no_friend_count",
                self.no_friend_count
                    .as_ref()
                    .map(|all| {
                        all.iter()
                            .map(|p| format!("{:#010x}", p.site))
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .map_err(Clone::clone),
            ),
            ("no_message_fade", pair(&self.no_message_fade)),
            ("onboarding_delay", pair(&self.onboarding_delay)),
            (
                "status_shape",
                self.status_shape
                    .as_ref()
                    .map(|all| {
                        all.iter()
                            .map(|p| {
                                format!(
                                    "{:#010x} {:02x?} -> {:02x?}",
                                    p.site,
                                    p.shipped(),
                                    p.patched()
                                )
                            })
                            .collect::<Vec<_>>()
                            .join("; ")
                    })
                    .map_err(Clone::clone),
            ),
            (
                "round_down",
                self.round_down
                    .as_ref()
                    .map(|all| {
                        all.iter()
                            .map(|p| {
                                format!(
                                    "{:#010x} {:02x?} -> {:02x?}",
                                    p.site,
                                    p.shipped(),
                                    p.patched()
                                )
                            })
                            .collect::<Vec<_>>()
                            .join("; ")
                    })
                    .map_err(Clone::clone),
            ),
            ("muted_badge", patch(&self.muted_badge)),
            ("message_buttons", patch(&self.message_buttons)),
            (
                "phone_mark",
                self.phone_mark
                    .as_ref()
                    .map(|all| {
                        all.iter()
                            .map(|p| {
                                format!(
                                    "{:#010x} {:02x?} -> {:02x?}",
                                    p.site,
                                    p.shipped(),
                                    p.patched()
                                )
                            })
                            .collect::<Vec<_>>()
                            .join("; ")
                    })
                    .map_err(Clone::clone),
            ),
            ("phone_mark_view", patch(&self.phone_mark_view)),
            (
                "mark_shape",
                self.mark_shape
                    .as_ref()
                    .map(|v| format!("{v:#010x}"))
                    .map_err(Clone::clone),
            ),
            (
                "mark_at_rest",
                self.mark_at_rest
                    .as_ref()
                    .map(|v| format!("{v:#010x}"))
                    .map_err(Clone::clone),
            ),
            (
                "on_mobile",
                self.on_mobile
                    .as_ref()
                    .map(|v| format!("{v:#010x}"))
                    .map_err(Clone::clone),
            ),
            (
                "streamer_mode",
                self.streamer_mode
                    .as_ref()
                    .map(|v| format!("{v:#010x}"))
                    .map_err(Clone::clone),
            ),
            (
                "go_live",
                self.go_live
                    .as_ref()
                    .map(|found| format!("{found:x?}"))
                    .map_err(Clone::clone),
            ),
            (
                "go_live_cameras",
                self.go_live_cameras
                    .as_ref()
                    .map(|found| format!("{found:x?}"))
                    .map_err(Clone::clone),
            ),
            (
                "self_mute",
                self.self_mute
                    .as_ref()
                    .map(|found| format!("{found:x?}"))
                    .map_err(Clone::clone),
            ),
            (
                "voice_gateway",
                self.voice_gateway
                    .as_ref()
                    .map(|rva| format!("{rva:#010x}"))
                    .map_err(Clone::clone),
            ),
            (
                "stream_gates",
                self.stream_gates
                    .as_ref()
                    .map(|all| {
                        all.iter()
                            .map(|p| format!("{:#010x}", p.site))
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .map_err(Clone::clone),
            ),
            (
                "stream_hd",
                self.stream_hd
                    .as_ref()
                    .map(|p| format!("{:#010x}", p.site))
                    .map_err(Clone::clone),
            ),
            ("animate_emoji", patch(&self.animate_emoji)),
            ("animate_gifs", patch(&self.animate_gifs)),
            ("animate_stickers", patch(&self.animate_stickers)),
            ("animate_hover", patch(&self.animate_hover)),
            (
                "settings_fade",
                self.settings_fade
                    .as_ref()
                    .map(|all| {
                        all.iter()
                            .map(|p| {
                                format!(
                                    "{:#010x} {:02x?} -> {:02x?}",
                                    p.site,
                                    p.shipped(),
                                    p.patched()
                                )
                            })
                            .collect::<Vec<_>>()
                            .join("; ")
                    })
                    .map_err(Clone::clone),
            ),
            ("video_speed", sites(&self.video_speed)),
            ("voice_speed", sites(&self.voice_speed)),
            ("pfw_lockout", patch(&self.pfw_lockout)),
            ("pfw_onboarding", patch(&self.pfw_onboarding)),
            (
                "svg",
                self.svg
                    .as_ref()
                    .map(|s| format!("{s:x?}"))
                    .map_err(Clone::clone),
            ),
            (
                "img",
                self.img
                    .as_ref()
                    .map(|i| format!("{i:x?}"))
                    .map_err(Clone::clone),
            ),
            ("nav_nitro", nav_line(&self.nav_nitro)),
            ("nav_shop", nav_line(&self.nav_shop)),
            ("nav_quests", nav_line(&self.nav_quests)),
            ("nav_icymi", nav_line(&self.nav_icymi)),
        ]
    }
}

/// [`Tweaks::report`]'s line for a row's slot.
fn nav_line(n: &Found<NavSlot>) -> Result<String, String> {
    n.as_ref()
        .map(|n| format!("{:#010x} (visible {:#x})", n.slot, n.visible))
        .map_err(Clone::clone)
}

/// [`crate::locate::server_row::nodes`] as RVAs from `base`.
impl Targets {
    /// Whether everything a full start rests on was found: the allocator, the
    /// frame requests, the theme global, the overlay render, and the switch-row
    /// and settings-page layouts the settings surface reads. (The transport,
    /// gateway and `ClientState` fields are kept for cache compatibility and
    /// no longer located, so they are not part of this.) A build where this
    /// holds starts with every hook
    /// (`[phoenix] gate_only = "auto"`), each of which still turns off alone when its own target
    /// misses.
    #[must_use]
    pub fn core_found(&self) -> bool {
        self.allocator.is_ok()
            && self.frames.is_ok()
            && self.mana_theme.is_ok()
            && self.overlay_render.is_ok()
            && self.layouts.switch_row.is_ok()
            && self.layouts.settings_page_byte.is_ok()
    }

    /// Whether enough of what the loader uses was found to cache: a
    /// mostly-miss result (wrong image, transient unreadable code) must
    /// not stick in the per-build cache and shadow a later good locate.
    #[must_use]
    pub fn worth_keeping(&self) -> bool {
        let used = [
            self.allocator.is_ok(),
            self.frames.is_ok(),
            self.mana_theme.is_ok(),
            self.overlay_render.is_ok(),
            self.settings_page.is_ok(),
            self.element_ids.is_ok(),
            self.element_rules.is_ok(),
            self.layouts.switch_row.is_ok(),
            self.layouts.settings_page_byte.is_ok(),
            self.table.iter().any(|(_, found)| found.is_ok()),
            self.view_renders.iter().any(|(_, found)| found.is_ok()),
        ];
        used.iter().filter(|&&ok| ok).count() * 2 >= used.len()
    }

    /// Targets that all miss with `why`.
    fn missed_all(why: &str) -> Targets {
        let not_x86 = || why.to_owned();
        Targets {
            http: Err(not_x86()),
            allocator: Err(not_x86()),
            gateway_frames: Err(not_x86()),
            gateway_send: Err(not_x86()),
            gateway_send_text: Err(not_x86()),
            frames: Err(not_x86()),
            bytes_static: Err(not_x86()),
            client_state: Err(not_x86()),
            mana_theme: Err(not_x86()),
            overlay_render: Err(not_x86()),
            tweaks: Tweaks::missed(&not_x86()),
            calls: Err(not_x86()),
            collapse_channels: Err(not_x86()),
            sidebar_widths: Err(not_x86()),
            sounds: Err(not_x86()),
            loading_tip: Err(not_x86()),
            gif_send: Err(not_x86()),
            burst_toggle: Err(not_x86()),
            autocomplete: Err(not_x86()),
            quick_switcher: Err(not_x86()),
            friends_page: Err(not_x86()),
            edit_last: Err(not_x86()),
            voice_join: Err(not_x86()),
            voice_switch: Err(not_x86()),
            global_key: Err(not_x86()),
            ctrl_enter: Err(not_x86()),
            text_selection: Err(not_x86()),
            message_update_parse: Err(not_x86()),
            composer_draft: Err(not_x86()),
            resolve_font: Err(not_x86()),
            pane_commands: Err(not_x86()),
            user_menu: Err(not_x86()),
            rail: Err(not_x86()),
            server_row: Err(not_x86()),
            server_row_nodes: Err(not_x86()),
            folder_switch: Err(not_x86()),
            rail_tooltips: Err(not_x86()),
            open_server: Err(not_x86()),
            server_tooltip: Err(not_x86()),
            mosaic: Err(not_x86()),
            folder_grid: Err(not_x86()),
            frame_draw: Err(not_x86()),
            taskbar_overlay: Err(not_x86()),
            tray_icon: Err(not_x86()),
            avatar_viewer: Err(not_x86()),
            settings_menu: Err(not_x86()),
            mention_avatars: Err(not_x86()),
            member_header: Err(not_x86()),
            voice_user_row: Err(not_x86()),
            voice_name_view: Err(not_x86()),
            hover_bar: Err(not_x86()),
            image_into_any: Err(not_x86()),
            view_renders: Vec::new(),
            traced_views: Vec::new(),
            table: Vec::new(),
            layouts: crate::table::Layouts::missed(&not_x86()),
            settings_page: Err(not_x86()),
            access_gate: Err(not_x86()),
            access_enforced: Err(not_x86()),
            alert_hold: Err(not_x86()),
            access_enforced_inlined: Err(not_x86()),
            build_expiry: Err(not_x86()),
            element_ids: Err(not_x86()),
            element_rules: Err(not_x86()),
            add_fonts: Err(not_x86()),
            name_font: Err(not_x86()),
            window_refresh: Err(not_x86()),
            panel_height: Err(not_x86()),
            layout_bounds: Err(not_x86()),
            read_from_primary: Err(not_x86()),
            middle_press: Err(not_x86()),
            text_area: Err(not_x86()),
            bundled_icons: Err(not_x86()),
            emoji_art: Err(not_x86()),
        }
    }

    /// Runs every target's locator on `ix`: an x86-64 Windows image whose function table carries
    /// its image base, or an x86-64 Linux ELF (System V), a PIE linked at 0, whose RVAs are its
    /// link addresses (task 3.4.2).
    pub fn locate(ix: &Index<'_>) -> Targets {
        let base = match (ix.isa, ix.image.pdata) {
            (Isa::X86_64 { win64: true }, Some(pdata)) => pdata.image_base,
            (Isa::X86_64 { win64: false }, None)
                if ix.image.format == crate::image::Format::Elf =>
            {
                0
            }
            // macOS Phoenix (P.89): RVAs from `__TEXT`, where dyld puts the Mach header (the
            // base `LC_FUNCTION_STARTS` counts from; the image's segments are its sections).
            // Every locator runs; the ones that decode x86-64 code answer that they miss.
            (Isa::Aarch64, _) if ix.image.format == crate::image::Format::MachO => {
                match ix.image.function_starts.as_ref() {
                    Some(starts) => starts.text,
                    None => {
                        return Targets::missed_all("a Mach-O without LC_FUNCTION_STARTS");
                    }
                }
            }
            _ => return Targets::missed_all("not an x86-64 Windows or Linux image"),
        };
        let rva = |addr: usize| addr.wrapping_sub(base);
        // Only what the loader still uses is computed, each locator guarded
        // so a panic is its own miss. The plugin-era fields stay in the
        // struct for cache compatibility and answer UNUSED.
        let (((tweaks, view_renders), (table, layouts)), (element_rules, window_refresh)) =
            crate::both(
                || {
                    crate::both(
                        || {
                            crate::both(
                                || Tweaks::locate(ix, rva),
                                || guard("view renders", || Ok(view_renders(ix, rva))),
                            )
                        },
                        || {
                            crate::both(
                                || guard("table names", || Ok(crate::table::locate(ix, &rva))),
                                || guard("layouts", || Ok(crate::table::Layouts::locate(ix, &rva))),
                            )
                        },
                    )
                },
                || {
                    crate::both(
                        || {
                            guard("element rules", || {
                                crate::locate::elements::element_rules(ix)
                            })
                        },
                        || {
                            guard("window refresh", || {
                                crate::locate::frames::window_refresh(ix)
                            })
                        },
                    )
                },
            );
        let table = table.unwrap_or_default();
        let layouts = layouts.unwrap_or_else(|why| crate::table::Layouts::missed(&why));
        let view_renders = view_renders.unwrap_or_default();
        // The allocator stands alone now: GPUI's switch row names
        // `alloc_or_oom`, whose first call is `__rust_alloc`.
        let allocator = guard("allocator", || {
            let gpui = crate::locate::gpui::gpui(ix)
                .map_err(|why| format!("needs the GPUI builders ({why})"))?;
            crate::locate::http::host_allocator(ix, gpui.alloc_or_oom)
                .map(|(alloc, dealloc)| Allocator { alloc, dealloc })
        });
        let frames = allocator
            .as_ref()
            .map_err(|_| "needs the host allocator".to_owned())
            .and_then(|a| guard("frame requests", || transport::frame_requests(ix, a.alloc)))
            .map(|f| transport::FrameRequests {
                schedule: rva(f.schedule),
                callbacks: f.callbacks,
                closure_vtable: rva(f.closure_vtable),
                notify: rva(f.notify),
            });
        fn unused<T>() -> Result<T, String> {
            Err(UNUSED.to_owned())
        }
        Targets {
            http: unused(),
            allocator: allocator.map(|a| Allocator {
                alloc: rva(a.alloc),
                dealloc: rva(a.dealloc),
            }),
            gateway_frames: unused(),
            gateway_send: unused(),
            gateway_send_text: unused(),
            frames,
            bytes_static: unused(),
            client_state: unused(),
            mana_theme: guard("mana theme", || crate::locate::mana_theme::mana_theme(ix)).map(
                |t| ManaTheme {
                    set_global: rva(t.set_global),
                    global: rva(t.global),
                    sync_pool: rva(t.sync_pool),
                    sync_theme: rva(t.sync_theme),
                    drop_in_place: rva(t.drop_in_place),
                    get_mut: rva(t.get_mut),
                    ..t
                },
            ),
            overlay_render: guard("overlay render", || overlay_render(ix)).map(|o| OverlayRender {
                render: rva(o.render),
                ..o
            }),
            tweaks,
            calls: unused(),
            collapse_channels: unused(),
            sidebar_widths: unused(),
            loading_tip: unused(),
            sounds: unused(),
            gif_send: unused(),
            burst_toggle: unused(),
            autocomplete: unused(),
            quick_switcher: unused(),
            friends_page: unused(),
            edit_last: unused(),
            voice_join: unused(),
            voice_switch: unused(),
            global_key: unused(),
            ctrl_enter: unused(),
            text_selection: unused(),
            message_update_parse: unused(),
            composer_draft: unused(),
            resolve_font: guard("resolve font", || crate::locate::resolve_font(ix))
                .map(|f| rva(f.start)),
            pane_commands: unused(),
            user_menu: unused(),
            rail: unused(),
            server_row: unused(),
            server_row_nodes: unused(),
            folder_switch: unused(),
            rail_tooltips: unused(),
            open_server: unused(),
            server_tooltip: unused(),
            mosaic: unused(),
            folder_grid: unused(),
            frame_draw: unused(),
            taskbar_overlay: unused(),
            tray_icon: unused(),
            mention_avatars: unused(),
            member_header: unused(),
            voice_name_view: unused(),
            voice_user_row: unused(),
            hover_bar: unused(),
            avatar_viewer: unused(),
            settings_menu: unused(),
            image_into_any: guard("image into_any", || {
                crate::locate::image::image_into_any(ix)
            })
            .map(|(f, size)| (rva(f), size)),
            traced_views: view_renders
                .iter()
                .filter(|(_, (_, traced))| *traced)
                .map(|(name, _)| name.clone())
                .collect(),
            view_renders: view_renders
                .into_iter()
                .map(|(name, (found, _))| (name, found))
                .collect(),
            table,
            settings_page: guard("settings page", || {
                crate::locate::settings_page::settings_page(ix)
            })
            .map(|s| SettingsPageFns {
                render: rva(s.render),
                switch_row: rva(s.switch_row),
                switch_label: rva(s.switch_label),
                switch_into_any: rva(s.switch_into_any),
            }),
            access_gate: guard("access gate", || {
                crate::locate::access_gate(ix)
                    .map(|f| rva(f.start))
                    .or_else(|_| crate::locate::access_gate_compare(ix).map(rva))
            }),
            access_enforced: guard("access enforced", || {
                crate::locate::access_enforced(ix).map(|f| rva(f.start))
            }),
            alert_hold: guard("alert hold", || {
                crate::locate::alert_hold::alert_hold(ix).map(rva)
            }),
            access_enforced_inlined: guard("access enforced inlined", || {
                crate::locate::access_enforced_inlined(ix)
                    .map(|sites| sites.into_iter().map(&rva).collect())
            }),
            build_expiry: guard("build expiry", || {
                crate::locate::build_expiry::state(ix).map(|e| {
                    crate::locate::build_expiry::BuildExpiry {
                        state: rva(e.state),
                        tail: rva(e.tail),
                        len: e.len,
                    }
                })
            }),
            element_ids: guard("element ids", || crate::locate::elements::element_ids(ix)).map(
                |e| ElementIds {
                    layout: ElementLayout {
                        div_layout: rva(e.layout.div_layout),
                        children_layout: rva(e.layout.children_layout),
                        ..e.layout
                    },
                    ..e
                },
            ),
            element_rules: element_rules.map(|e| e.map_code(rva)),
            add_fonts: guard("add fonts", || crate::locate::add_fonts(ix).map(rva)),
            name_font: guard("name font", || {
                crate::locate::name_font(ix)
                    .and_then(|func| crate::locate::hookable(ix, func).map(|_| rva(func)))
            }),
            window_refresh: window_refresh.map(|w| WindowRefresh {
                set_dirty: rva(w.set_dirty),
                ..w
            }),
            panel_height: unused(),
            layout_bounds: guard("layout bounds", || {
                crate::locate::elements::layout_bounds(ix).map(rva)
            }),
            read_from_primary: unused(),
            middle_press: unused(),
            text_area: guard("text area", || crate::locate::fields::text_area(ix)).map(|a| {
                crate::locate::fields::TextArea {
                    new: rva(a.new),
                    area: rva(a.area),
                    into_any: rva(a.into_any),
                    ..a
                }
            }),
            bundled_icons: guard("bundled icons", || crate::locate::svg::bundled_icons(ix)).map(
                |i| crate::locate::svg::BundledIcons {
                    load: rva(i.load),
                    path: rva(i.path),
                },
            ),
            emoji_art: unused(),
            layouts,
        }
    }

    /// The used targets apart from [`Targets::report`], like
    /// [`Tweaks::report`]: a miss is not a failed build check.
    pub fn calls_report(&self) -> Vec<(&'static str, Result<String, String>)> {
        vec![
            (
                "resolve_font",
                self.resolve_font
                    .as_ref()
                    .map(|&v| format!("{v:#010x}"))
                    .map_err(Clone::clone),
            ),
            (
                "layout_bounds",
                self.layout_bounds
                    .as_ref()
                    .map(|&v| format!("{v:#010x}"))
                    .map_err(Clone::clone),
            ),
        ]
    }

    /// One line per target, `(name, Ok(RVAs) or Err(why))`, in a fixed order: what `phoecord sigs`
    /// and `phoecord check` print.
    pub fn report(&self) -> Vec<(&'static str, Result<String, String>)> {
        let hex = |v: usize| format!("{v:#010x}");
        vec![
            (
                "rust_alloc",
                self.allocator
                    .as_ref()
                    .map(|a| hex(a.alloc))
                    .map_err(Clone::clone),
            ),
            (
                "rust_dealloc",
                self.allocator
                    .as_ref()
                    .map(|a| hex(a.dealloc))
                    .map_err(Clone::clone),
            ),
            (
                "frame_schedule",
                self.frames
                    .as_ref()
                    .map(|f| format!("{} (callbacks +{:#x})", hex(f.schedule), f.callbacks))
                    .map_err(Clone::clone),
            ),
            (
                "app_notify",
                self.frames
                    .as_ref()
                    .map(|f| hex(f.notify))
                    .map_err(Clone::clone),
            ),
            (
                "overlay_render",
                self.overlay_render
                    .as_ref()
                    .map(|o| format!("{} ({} args)", hex(o.render), o.args))
                    .map_err(Clone::clone),
            ),
            (
                "mana_theme",
                self.mana_theme
                    .as_ref()
                    .map(|t| {
                        format!(
                            "set_global {} global {} sync {} pool {} drop {} get_mut {} \
                             size {:#x} colors {:#x} {:x?}",
                            hex(t.set_global),
                            hex(t.global),
                            hex(t.sync_theme),
                            hex(t.sync_pool),
                            hex(t.drop_in_place),
                            hex(t.get_mut),
                            t.size,
                            t.colors_size,
                            t.layout
                        )
                    })
                    .map_err(Clone::clone),
            ),
        ]
    }
}

/// `Workspace::render_overlays`, found through the GPUI builders and layouts the native modal's
/// locator needs; addresses, not RVAs.
fn overlay_render(ix: &Index<'_>) -> Found<OverlayRender> {
    let gpui = crate::locate::gpui::gpui(ix).map_err(|e| format!("needs the builders ({e})"))?;
    let layouts = crate::locate::gpui_layout::gpui_layouts(ix, &gpui)
        .map_err(|e| format!("needs the layouts ({e})"))?;
    let modal = crate::locate::modal::modal(ix, gpui.div_into_any, &layouts.div)?;
    Ok(OverlayRender {
        render: modal.overlay_render,
        args: modal.overlay_args,
    })
}
/// [`Targets::view_renders`]: every view of `VIEW_TYPES` found from its type name, given
/// `Div::into_any_element` from the GPUI builders; nothing when the builders miss. With each,
/// whether it was found as a traced render ([`Targets::traced_views`]).
fn view_renders(
    ix: &Index<'_>,
    rva: impl Fn(usize) -> usize,
) -> Vec<(String, (Found<usize>, bool))> {
    let Ok(gpui) = crate::locate::gpui::gpui(ix) else {
        return Vec::new();
    };
    crate::locate::views::VIEW_TYPES
        .iter()
        .filter(|&&(name, _)| name == "app_render")
        .map(|&(name, type_name)| {
            let found =
                crate::locate::views::view_render(ix, type_name.as_bytes(), gpui.div_into_any)
                    .map(&rva);
            // The root view's render closure is not reached by its type name on arm64: it is found
            // by what it draws.
            let found = match found {
                Err(_) if name == "app_render" && ix.isa == crate::index::Isa::Aarch64 => {
                    crate::locate::app::app_render(ix, gpui.div_into_any).map(&rva)
                }
                // 2.0.101652+: the video player is a component, no view; its own render has the
                // shape of a view's (#1154).
                Err(view) if name == "video_player_render" => {
                    crate::locate::video_player::video_player_render(ix)
                        .map(&rva)
                        .map_err(|element| format!("{view}; as a component: {element}"))
                }
                found => found,
            };
            // Canary 2.0.102293 on: the body runs inside a tracing span, behind a short render.
            let found = match found {
                Err(view) => crate::locate::views::view_traced_render(ix, type_name.as_bytes())
                    .map(&rva)
                    .map(|render| (Ok(render), true))
                    .unwrap_or((Err(view), false)),
                found => (found, false),
            };
            (name.to_owned(), found)
        })
        .collect()
}
