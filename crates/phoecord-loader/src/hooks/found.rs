//! Typed locators: `Found<T>` for the theme, background and settings hook targets.
//!
//! A locator resolves one named entry of the `signatures/*.toml` table of the running build
//! (format: `signatures/README.md`) and tags the address with what it is. The "unique or off" rule
//! of [`crate::signatures`] applies: zero matches, several matches and an address outside the
//! module are all failures, and each failure disables only the hook that needed the locator.
//!
//! Entry names this module asks for:
//!
//! | Name | Target | Used by |
//! |:---|:---|:---|
//! | `rust_alloc`, `rust_dealloc` | the host's allocator shims | PhoeCord's own elements |
//! | `app_render` ([`View::App`]) | entry of the root view's `Render::render` | the background |
//! | `element_div`, `element_push_child`, `element_into_any` | GPUI's `div()`, the push of a child onto a `Div` and `Div`'s `into_any_element` ([`ElementBuilders`], all or none) | PhoeCord's own elements |
//! | `element_layout` | the whole of `StyleRefinement::default()` ([`ElementLayout`]) | the layout and colours of PhoeCord's own divs |
//! | `element_click`, `element_id` | where paint takes a `Div`'s click listeners and where layout reads its element id ([`ElementClicks`]) | clicks on PhoeCord's own divs |
//! | `element_input_new`, `_read`, `_value`, `_bar`, `_into_any` | the client's text field ([`ElementInput`]) | text fields on PhoeCord's pages |
//! | `element_image`, `element_image_source`, `element_image_into_any` | the client's image element ([`ElementImage`], all or none) | pictures on PhoeCord's pages |
//! | `element_text` | entry of `<SharedString as IntoElement>::into_any_element` ([`ElementText`]) | text in PhoeCord's own elements |
//! | `element_style`, `element_group`, `element_style_default` | a `Div`'s base style, its interactivity and `StyleRefinement::default` ([`ElementStyling`], all or none) | styling PhoeCord's own divs |
//! | `settings_header`, `settings_title` | the settings pane's header and the page title function ([`SettingsTitle`], both or none) | the title of PhoeCord's pages |
//! | `settings_sidebar_list`, `settings_sidebar_row`, `settings_sidebar_row_vtable`, `settings_sidebar_push`, `settings_sidebar_clone_context`, `settings_sidebar_clone_weak` | the settings sidebar list, row builder, row click vtable and copies ([`SettingsSidebar`], all or none) | PhoeCord's settings section |
//! | `dismiss_build`, `dismiss_register` | a dismiss stack entry's builder and registrar | PhoeCord's settings pages |
//! | `frame_schedule`, `app_notify` | the next-frame callback list and `App::notify` ([`FrameRequests`]) | redraws of PhoeCord's own elements |

use crate::signatures::{ResolveError, Signature};
use std::fmt;

pub const RUST_ALLOC: &str = "rust_alloc";
pub const RUST_DEALLOC: &str = "rust_dealloc";

pub const ELEMENT_DIV: &str = "element_div";
pub const ELEMENT_PUSH_CHILD: &str = "element_push_child";
pub const ELEMENT_INTO_ANY: &str = "element_into_any";
pub const ELEMENT_TEXT: &str = "element_text";
pub const ELEMENT_IMAGE: &str = "element_image";
pub const ELEMENT_IMAGE_SOURCE: &str = "element_image_source";
pub const ELEMENT_IMAGE_INTO_ANY: &str = "element_image_into_any";
/// Where, in the image element's constructor (the `element_image` signature's bytes), it calls
/// `StyleRefinement::default`.
pub const IMAGE_STYLE_CALL: u32 = 0x4b;
pub const ELEMENT_STYLE: &str = "element_style";
pub const ELEMENT_GROUP: &str = "element_group";
pub const ELEMENT_STYLE_DEFAULT: &str = "element_style_default";
pub const SETTINGS_HEADER: &str = "settings_header";
pub const SETTINGS_TITLE: &str = "settings_title";
pub const SIDEBAR_LIST: &str = "settings_sidebar_list";
pub const SIDEBAR_ROW: &str = "settings_sidebar_row";
pub const SIDEBAR_ROW_VTABLE: &str = "settings_sidebar_row_vtable";
pub const SIDEBAR_PUSH: &str = "settings_sidebar_push";
pub const SIDEBAR_CLONE_CONTEXT: &str = "settings_sidebar_clone_context";
pub const SIDEBAR_CLONE_WEAK: &str = "settings_sidebar_clone_weak";
pub const ELEMENT_LAYOUT: &str = "element_layout";
pub const ELEMENT_CLICK: &str = "element_click";
pub const ELEMENT_ID: &str = "element_id";

pub const DISMISS_BUILD: &str = "dismiss_build";
pub const DISMISS_REGISTER: &str = "dismiss_register";
pub const ELEMENT_INPUT_NEW: &str = "element_input_new";
pub const ELEMENT_INPUT_READ: &str = "element_input_read";
pub const ELEMENT_INPUT_VALUE: &str = "element_input_value";
pub const ELEMENT_INPUT_BAR: &str = "element_input_bar";
pub const ELEMENT_INPUT_INTO_ANY: &str = "element_input_into_any";
pub const FRAME_SCHEDULE: &str = "frame_schedule";
pub const APP_NOTIFY: &str = "app_notify";

/// Why a locator found nothing usable.
#[derive(Debug, PartialEq, Eq)]
pub enum LocatorError {
    /// The signature table of this build has no entry of that name.
    Missing(&'static str),
    /// The entry exists but did not resolve to exactly one place.
    Unresolved(&'static str, ResolveError),
    /// It resolved to an address outside the module image.
    OutOfImage(&'static str, u32),
    /// A `call` was expected at the address and something else is there.
    NotACall(&'static str, u32),
    /// It resolved, but not to the function another entry of the same thing leads to.
    Disagrees(&'static str, u32),
    /// It resolved to something the image says that name may not point at
    /// ([`phoecord_sigs::validate::check`]), or there is no image to check it against: a
    /// crafted table must not be able to aim a detour at data, so this is a miss. The
    /// reason already names the entry.
    Invalid(&'static str, String),
    /// The structural locator missed and the signature table has no entry either.
    Structural(&'static str, String),
    /// The target was found, but a field offset it holds could not be read from its code.
    NoOffset(&'static str, u32),
    /// The function was found, but this build is not known to lay out what PhoeCord writes into
    /// what it makes as PhoeCord does.
    Layout(&'static str, String),
}

impl fmt::Display for LocatorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LocatorError::Missing(n) => write!(f, "{n}: no signature for this build"),
            LocatorError::Unresolved(n, e) => write!(f, "{n}: {e}"),
            LocatorError::OutOfImage(n, rva) => write!(f, "{n}: rva {rva:#x} is outside the image"),
            LocatorError::NotACall(n, rva) => write!(f, "{n}: no call at rva {rva:#x}"),
            LocatorError::Structural(n, why) => {
                write!(f, "{n}: {why}; no signature for this build")
            }
            LocatorError::NoOffset(n, rva) => {
                write!(f, "{n}: no field offset read from the code at rva {rva:#x}")
            }
            LocatorError::Layout(n, why) => {
                write!(f, "{n}: not used on this build: {why}")
            }
            LocatorError::Invalid(_, why) => write!(f, "{why}"),
            LocatorError::Disagrees(n, rva) => {
                write!(
                    f,
                    "{n}: rva {rva:#x} is not where the other signature leads"
                )
            }
        }
    }
}

impl std::error::Error for LocatorError {}

/// A located address (an RVA) tagged with what it points at.
#[derive(Debug, PartialEq, Eq)]
pub struct Found<T> {
    pub rva: u32,
    pub target: T,
}

/// The host's `__rust_alloc` and `__rust_dealloc` (the second is `dealloc_rva`).
#[derive(Debug, PartialEq, Eq)]
pub struct Allocator {
    pub dealloc_rva: u32,
}

/// The root view whose render the background hook wraps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    /// `app::DiscordApp`, the root of the whole client.
    App,
}

impl View {
    pub const ALL: [View; 1] = [View::App];

    /// The name of the signature that finds this view's render function.
    pub fn signature(self) -> &'static str {
        match self {
            View::App => "app_render",
        }
    }
}

/// Entry of a view's `Render::render`.
#[derive(Debug, PartialEq, Eq)]
pub struct ViewRender {
    pub view: View,
}

/// GPUI's `div()` (the `Found` RVA) with the two functions needed to give it children and hand
/// it back as an element (`crate::hooks::element`).
#[derive(Debug, PartialEq, Eq)]
pub struct ElementBuilders {
    /// Pushes an `AnyElement` onto a `Div`'s children.
    pub push_child_rva: u32,
    /// Turns a `Div` into an `AnyElement`.
    pub into_any_rva: u32,
}

/// What `crate::hooks::element::Styling` needs: `Styled::style` of a `Div` (the `Found` RVA)
/// and the three other functions.
#[derive(Debug, PartialEq, Eq)]
pub struct ElementStyling {
    /// A `Div`'s interactivity.
    pub interactivity_rva: u32,
    /// `StyleRefinement::default()`.
    pub default_style_rva: u32,
    /// `__rust_alloc`.
    pub alloc_rva: u32,
}

/// What `crate::hooks::settings_sidebar` hooks (the `Found` RVA: the function that takes the
/// sidebar's finished list) and builds with (2.3.24).
#[derive(Debug, PartialEq, Eq)]
pub struct SettingsSidebar {
    /// The page row builder.
    pub row_rva: u32,
    /// The vtable of a page row's click, in the read-only data.
    pub row_vtable_rva: u32,
    /// `Vec<Item>::push`, or only the growth of the list's buffer where `push_grows`.
    pub push_rva: u32,
    /// Whether the build's render copies and counts a pushed item itself (2.0.101652).
    pub push_grows: bool,
    /// The copies of a row's click: its context and its weak handle. No context clone where the
    /// render makes that copy itself (2.0.101652): PhoeCord then makes it too
    /// (`hooks::settings_sidebar::clone_counted`).
    pub clone_context_rva: Option<u32>,
    pub clone_weak_rva: u32,
    /// What the `Found` RVA is: the list's function, or the render's own call of the list's
    /// method where the build inlines that function (2.0.x).
    pub list: SidebarList,
}

/// What a build's sidebar render does in its own code instead of calling a function, as the
/// structural locators read it (`phoecord_sigs::table::settings::Captures`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SidebarInlined {
    /// The clone of a row's context.
    pub context: bool,
    /// The copy and the count of a pushed item.
    pub push: bool,
}

/// Where the settings sidebar's finished list is caught.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidebarList {
    /// The entry of the function the render hands the list to (`settings_sidebar_list`, the list
    /// in `r9`): an inline hook (0.1.0.2208, 0.1.0.2498).
    Function,
    /// The render's `call qword ptr [rip + slot]` (Control Flow Guard's dispatch, the method in
    /// `rax`) that hands the list to its method, the list in the first stack argument: the call is
    /// redirected (2.0.x, found structurally as `sidebar_list_call`).
    Call,
    /// System V (Linux 2.0.x, 3.4.4): the render's `call reg` to the list's method, the list in
    /// `r8`; the instruction that loads the register is redirected
    /// (`hooks::settings_sidebar::redirect_dyn_call`). On arm64 (macOS, P.89) the render's
    /// `blr xN`, the list in `x3`: it and the instruction before it are redirected
    /// (`hooks::settings_sidebar::redirect_blr`).
    Register,
}

/// `call qword ptr [rip + disp32]`'s opcode, the list call 2.0.x makes.
pub const CALL_RIP_SLOT: [u8; 2] = [0xFF, 0x15];

/// What `crate::hooks::settings_title` hooks: the `Found` RVA is the settings pane's header, and
/// this is the function that gives a page's title (2.3.24).
#[derive(Debug, PartialEq, Eq)]
pub struct SettingsTitle {
    pub title_rva: u32,
}

/// The whole of `StyleRefinement::default()`, the `Found` RVA: it names the offset and the unset
/// tag of every field `crate::hooks::style` writes.
#[derive(Debug, PartialEq, Eq)]
pub struct ElementLayout;

/// What `crate::hooks::click::Clicks` needs. The `Found` RVA is where paint takes a `Div`'s
/// click listeners, which fixes their offset.
#[derive(Debug, PartialEq, Eq)]
pub struct ElementClicks {
    /// Where layout reads a `Div`'s element id, which fixes its offset.
    pub id_read_rva: u32,
    /// A `Div`'s interactivity.
    pub interactivity_rva: u32,
    /// `__rust_alloc`.
    pub alloc_rva: u32,
}

/// What `crate::hooks::frames::Frames` needs. The `Found` RVA is the function that puts a
/// callback on a window's next-frame list.
#[derive(Debug, PartialEq, Eq)]
pub struct FrameRequests {
    /// `App::notify` of one entity, its id in two halves.
    pub notify_rva: u32,
    /// Offset in a `Window` of its next-frame callbacks, from the function's own
    /// `mov r14, [rsi + disp32]` (`0x3070` on 0.1.0.2208, `0x3558` on 0.1.0.2498).
    pub callbacks: usize,
}

/// What `crate::hooks::input::Inputs` needs. The `Found` RVA is the constructor of an input
/// state that holds a value.
#[derive(Debug, PartialEq, Eq)]
pub struct ElementInput {
    /// The state behind its entity.
    pub read_rva: u32,
    /// A state's text.
    pub value_rva: u32,
    /// A search bar over a state.
    pub bar_rva: u32,
    /// The bar's `into_any_element`.
    pub into_any_rva: u32,
    /// `__rust_dealloc`.
    pub dealloc_rva: u32,
}

/// GPUI's text element: `into_any_element` of a `SharedString`.
#[derive(Debug, PartialEq, Eq)]
pub struct ElementText;

/// What `crate::hooks::image::Images` needs (2.4.12). The `Found` RVA is the client's image
/// element constructor.
#[derive(Debug, PartialEq, Eq)]
pub struct ElementImage {
    /// `ImageSource` from a `&str`.
    pub source_rva: u32,
    /// The element's `into_any_element`.
    pub into_any_rva: u32,
}

/// What a locator scans: the signatures of the selected build and the client's `.text`, and what
/// the structural locators found on it (2.4.22), which comes first.
#[derive(Clone, Copy)]
pub struct Scan<'a> {
    pub sigs: &'a [Signature],
    pub text: &'a [u8],
    pub text_rva: u32,
    /// `SizeOfImage`: every result must lie below it.
    pub image_len: u32,
    /// The structural targets of this build; a name they cover and find is taken from them, a
    /// miss falls back to the signature table.
    pub structural: Option<&'a crate::structural::Structural>,
    /// The key [`signatures::SignatureSet::select`] matched `sigs` on (`"<version>"` or
    /// `"<version>+<hash prefix>"`), for the layout checks that are build-specific.
    pub build: &'a str,
    /// The whole image a result is checked against before it is taken
    /// ([`phoecord_sigs::validate::check`]): its segments and function table, at the
    /// addresses [`Scan::base`] counts from. `None` when no image could be built for this
    /// client, and then every name misses: an unchecked result is never used.
    pub image: Option<&'a phoecord_sigs::image::Image<'a>>,
    /// What an RVA is added to to get its address in [`Scan::image`]: the module's
    /// running base on Windows and Linux, the header's running address on macOS, the
    /// preferred `ImageBase` for an exe read from disk.
    pub base: usize,
}

/// A made-up image for the tests: code at `0x1000..exec_end` with no function table (so
/// an entry there is taken on its segment alone, as [`phoecord_sigs::validate`] does
/// without one), and data after it holding a vtable at `exec_end + 0x100` whose drop is
/// the entry at `0x1010`. Results are RVAs, so a test's [`Scan::base`] is 0.
#[cfg(test)]
pub(crate) fn test_image(exec_end: usize) -> phoecord_sigs::image::Image<'static> {
    use phoecord_sigs::image::{DataHits, Format, Segment};
    use std::borrow::Cow;
    let mut data = vec![0u8; 0x1000];
    for (at, value) in [(0x100usize, 0x1010usize), (0x108, 0x30), (0x110, 8)] {
        data[at..at + 8].copy_from_slice(&value.to_le_bytes());
    }
    let segment = |addr: usize, bytes: Vec<u8>, executable: bool| Segment {
        addr,
        bytes: Cow::Owned(bytes),
        executable,
        writable: false,
    };
    phoecord_sigs::image::Image {
        path: String::new(),
        format: Format::Pe,
        build_id: None,
        segments: vec![
            segment(0x1000, vec![0xCC; exec_end - 0x1000], true),
            segment(exec_end, data, false),
        ],
        eh_frame_hdr: None,
        arm_exidx: None,
        pdata: None,
        pointer_width: 8,
        function_starts: None,
        data_hits: DataHits::default(),
    }
}

/// `mov r14, [rsi + disp32]`: how `frame_schedule` reads the window's next-frame list.
const CALLBACKS_LOAD: [u8; 3] = [0x4C, 0x8B, 0xB6];
/// How far into `frame_schedule` that load is looked for.
const CALLBACKS_REACH: usize = 0x40;

impl Scan<'_> {
    /// [`Scan::rva`] for tests outside this module.
    #[cfg(test)]
    pub fn rva_of(&self, name: &'static str) -> Result<u32, LocatorError> {
        self.rva(name)
    }

    fn rva(&self, name: &'static str) -> Result<u32, LocatorError> {
        self.located(name).map(|(rva, _)| rva)
    }

    /// [`Scan::rva`], and whether a structural locator found it (`true`) rather than the
    /// signature table.
    fn located(&self, name: &'static str) -> Result<(u32, bool), LocatorError> {
        let mut structural_why = None;
        let structural = match self.structural.and_then(|s| s.rva(name)) {
            Some(Ok(rva)) if rva < self.image_len => match self.validate(name, rva) {
                Ok(()) => Some(rva),
                // What the locators (or their cache) named is not what that name may
                // point at in this image: not trusted, but the table may still place it.
                Err(why) => {
                    structural_why = Some(why.to_string());
                    None
                }
            },
            // Out of image: not trusted, but the table may still place it.
            Some(Ok(_)) => None,
            Some(Err(why)) => {
                return self.from_table(name, Some(why));
            }
            None => None,
        };
        match self.from_table(name, structural_why) {
            Ok((table, _)) => {
                if let Some(found) = structural
                    && found != table
                {
                    eprintln!(
                        "phoecord: {name}: structural {found:#x} disagrees with the table \
                         {table:#x}; the table wins"
                    );
                }
                Ok((table, false))
            }
            Err(err) => match structural {
                Some(rva) => Ok((rva, true)),
                None => Err(err),
            },
        }
    }

    fn from_table(
        &self,
        name: &'static str,
        structural_why: Option<String>,
    ) -> Result<(u32, bool), LocatorError> {
        let Some(sig) = self.sigs.iter().find(|s| s.name == name) else {
            return Err(match structural_why {
                Some(why) => LocatorError::Structural(name, why),
                None => LocatorError::Missing(name),
            });
        };
        let rva = sig
            .resolve(self.text, self.text_rva)
            .map_err(|e| LocatorError::Unresolved(name, e))?;
        if rva >= self.image_len {
            return Err(LocatorError::OutOfImage(name, rva));
        }
        self.validate(name, rva)?;
        Ok((rva, false))
    }

    /// Whether `rva` may be used as `name` in this image
    /// ([`phoecord_sigs::validate::check`]): a function entry, a code site or the vtable,
    /// by the name's kind. No image to check against is a miss, never a pass. No
    /// [`phoecord_sigs::index::Index`] is at hand here (building one is the seconds the
    /// structural cache exists to skip, and the early hooks cannot spend them), so this
    /// is the image check, not `check_indexed`.
    fn validate(&self, name: &'static str, rva: u32) -> Result<(), LocatorError> {
        let Some(image) = self.image else {
            return Err(LocatorError::Invalid(
                name,
                format!("{name}: no image to check it against; not used"),
            ));
        };
        let Some(addr) = self.base.checked_add(rva as usize) else {
            return Err(LocatorError::Invalid(
                name,
                format!("{name}: rva {rva:#x} wraps past the image base"),
            ));
        };
        // `element_layout` is the whole of `StyleRefinement::default()`, the very
        // function `element_style_default` names ([`Scan::element_layout`] refuses a
        // build where they differ), so it is checked as that entry.
        let checked = if name == ELEMENT_LAYOUT {
            ELEMENT_STYLE_DEFAULT
        } else {
            name
        };
        phoecord_sigs::validate::check(image, checked, addr)
            .map_err(|why| LocatorError::Invalid(name, why.replacen(checked, name, 1)))
    }

    /// Whether `rva` is a call site in this image's code, for the sidebar list call the
    /// structural locators name ([`Scan::settings_sidebar_with`]): inside an executable
    /// segment, as a code site is, and no image is a miss as in [`Scan::validate`].
    fn validate_call_site(&self, name: &'static str, rva: u32) -> Result<(), LocatorError> {
        let Some(image) = self.image else {
            return Err(LocatorError::Invalid(
                name,
                format!("{name}: no image to check it against; not used"),
            ));
        };
        let addr = self.base.checked_add(rva as usize);
        let in_code = addr.is_some_and(|addr| {
            image
                .segments
                .iter()
                .any(|segment| segment.executable && segment.contains(addr))
        });
        if in_code {
            Ok(())
        } else {
            Err(LocatorError::Invalid(
                name,
                format!("{name}: rva {rva:#x} is not in an executable segment"),
            ))
        }
    }

    /// Where the `call rel32` at `rva` goes; `None` if there is none there.
    fn call_target(&self, rva: u32) -> Option<u32> {
        let at = rva.checked_sub(self.text_rva)? as usize;
        let [0xE8, a, b, c, d] = *self.text.get(at..at.checked_add(5)?)? else {
            return None;
        };
        rva.checked_add(5)?
            .checked_add_signed(i32::from_le_bytes([a, b, c, d]))
    }

    /// Both shims or neither: memory allocated by one and freed by the wrong one corrupts the heap.
    pub fn allocator(&self) -> Result<Found<Allocator>, LocatorError> {
        let alloc = self.rva(RUST_ALLOC)?;
        let dealloc_rva = self.rva(RUST_DEALLOC)?;
        Ok(Found {
            rva: alloc,
            target: Allocator { dealloc_rva },
        })
    }

    /// The render function of one view; each is located on its own.
    pub fn view_render(&self, view: View) -> Result<Found<ViewRender>, LocatorError> {
        Ok(Found {
            rva: self.rva(view.signature())?,
            target: ViewRender { view },
        })
    }

    /// All three element functions, or none: a half of them cannot leave a valid element.
    pub fn element_builders(&self) -> Result<Found<ElementBuilders>, LocatorError> {
        let rva = self.rva(ELEMENT_DIV)?;
        // The `Div` is made in PhoeCord's own room and its children pushed at PhoeCord's offset.
        #[cfg(feature = "dll")]
        crate::div_layout::confirm(self.structural, self.build, |at| {
            crate::hooks::element::div_moved(&at.div)
        })
        .map_err(|e| LocatorError::Layout(ELEMENT_DIV, e))?;
        Ok(Found {
            rva,
            target: ElementBuilders {
                push_child_rva: self.rva(ELEMENT_PUSH_CHILD)?,
                into_any_rva: self.rva(ELEMENT_INTO_ANY)?,
            },
        })
    }

    /// The settings sidebar's functions and vtable, or none: a section built with some of them
    /// would hand the client half-made rows.
    ///
    /// The list is caught at its function's entry; on a build that inlines that function (2.0.x)
    /// at the render's call of the list's method, found structurally
    /// ([`crate::structural::layouts`]'s `sidebar_list_call`).
    pub fn settings_sidebar(&self) -> Result<Found<SettingsSidebar>, LocatorError> {
        let layouts = self.structural.map(|s| &s.targets.layouts);
        let inlined = layouts
            .and_then(|l| l.sidebar_captures.as_ref().ok())
            .map_or_else(SidebarInlined::default, |c| SidebarInlined {
                context: c.inlined,
                push: c.push_grows,
            });
        self.settings_sidebar_with(layouts.map(|l| l.sidebar_list_call.clone()), inlined)
    }

    /// [`Scan::settings_sidebar`] with the structural list call (an RVA, or why it missed) given,
    /// and what the render was read to do itself.
    fn settings_sidebar_with(
        &self,
        list_call: Option<Result<usize, String>>,
        inlined: SidebarInlined,
    ) -> Result<Found<SettingsSidebar>, LocatorError> {
        let clone_context_rva = match self.rva(SIDEBAR_CLONE_CONTEXT) {
            Ok(rva) => Some(rva),
            Err(_) if inlined.context => None,
            Err(missed) => return Err(missed),
        };
        let (rva, list) = match self.rva(SIDEBAR_LIST) {
            Ok(rva) => (rva, SidebarList::Function),
            Err(missed) => match list_call {
                Some(Ok(call)) => {
                    let call = u32::try_from(call)
                        .map_err(|_| LocatorError::OutOfImage(SIDEBAR_LIST, u32::MAX))?;
                    if call >= self.image_len {
                        return Err(LocatorError::OutOfImage(SIDEBAR_LIST, call));
                    }
                    self.validate_call_site(SIDEBAR_LIST, call)?;
                    if self.calls_through_slot(call) {
                        (call, SidebarList::Call)
                    } else if self.calls_register(call) {
                        (call, SidebarList::Register)
                    } else {
                        return Err(LocatorError::NotACall(SIDEBAR_LIST, call));
                    }
                }
                _ => return Err(missed),
            },
        };
        Ok(Found {
            rva,
            target: SettingsSidebar {
                row_rva: self.rva(SIDEBAR_ROW)?,
                row_vtable_rva: self.rva(SIDEBAR_ROW_VTABLE)?,
                push_rva: self.rva(SIDEBAR_PUSH)?,
                push_grows: inlined.push,
                clone_context_rva,
                clone_weak_rva: self.rva(SIDEBAR_CLONE_WEAK)?,
                list,
            },
        })
    }

    /// Whether a `call r64` (`FF D0+r`, or `41 FF D0+r` for `r8`..`r15`) is at `rva`.
    fn calls_register(&self, rva: u32) -> bool {
        // arm64 (macOS, P.89): `blr xN`.
        if cfg!(target_arch = "aarch64") {
            return rva
                .checked_sub(self.text_rva)
                .map(|at| at as usize)
                .and_then(|at| self.text.get(at..at.checked_add(4)?))
                .is_some_and(|code| {
                    let word = u32::from_le_bytes([code[0], code[1], code[2], code[3]]);
                    word & 0xFFFF_FC1F == 0xD63F_0000
                });
        }
        rva.checked_sub(self.text_rva)
            .map(|at| at as usize)
            .and_then(|at| self.text.get(at..at.checked_add(3)?))
            .is_some_and(|code| match code {
                [0xFF, modrm, _] | [0x41, 0xFF, modrm] => modrm & 0xF8 == 0xD0,
                _ => false,
            })
    }

    fn calls_through_slot(&self, rva: u32) -> bool {
        rva.checked_sub(self.text_rva)
            .map(|at| at as usize)
            .and_then(|at| self.text.get(at..at.checked_add(6)?))
            .is_some_and(|code| code[..2] == CALL_RIP_SLOT)
    }

    /// The pane's header and the page title function, both or none.
    pub fn settings_title(&self) -> Result<Found<SettingsTitle>, LocatorError> {
        Ok(Found {
            rva: self.rva(SETTINGS_HEADER)?,
            target: SettingsTitle {
                title_rva: self.rva(SETTINGS_TITLE)?,
            },
        })
    }

    /// The text element, apart from [`Scan::element_builders`]: without it a surface can still
    /// wrap an element, only not write in it.
    pub fn element_text(&self) -> Result<Found<ElementText>, LocatorError> {
        Ok(Found {
            rva: self.rva(ELEMENT_TEXT)?,
            target: ElementText,
        })
    }

    /// The image element's functions, or none (2.4.12). The constructor writes a
    /// `StyleRefinement` PhoeCord then sizes, so its call of the default must be the very
    /// function [`Scan::element_layout`] takes: else the build is not the one read.
    pub fn element_image(&self) -> Result<Found<ElementImage>, LocatorError> {
        let (rva, structural) = self.located(ELEMENT_IMAGE)?;
        let layout = self.element_layout()?.rva;
        // The structural locator takes only a constructor whose one call is the style default
        // (`phoecord_sigs::table::elements::image_news`), whatever its encoding: on Linux it is
        // `call [rip + slot]` through the GOT. A table match is checked at its known place.
        if !structural {
            let Some(call) = rva.checked_add(IMAGE_STYLE_CALL) else {
                return Err(LocatorError::NotACall(ELEMENT_IMAGE, rva));
            };
            match self.call_target(call) {
                None => return Err(LocatorError::NotACall(ELEMENT_IMAGE, call)),
                Some(to) if to != layout => {
                    return Err(LocatorError::Disagrees(ELEMENT_IMAGE, to));
                }
                Some(_) => {}
            }
        }
        Ok(Found {
            rva,
            target: ElementImage {
                source_rva: self.rva(ELEMENT_IMAGE_SOURCE)?,
                into_any_rva: self.rva(ELEMENT_IMAGE_INTO_ANY)?,
            },
        })
    }

    /// The style functions with the allocator, or none: a boxed style from the wrong allocator,
    /// or without its default, would corrupt the client's element.
    pub fn element_styling(&self) -> Result<Found<ElementStyling>, LocatorError> {
        self.style_confirmed()?;
        Ok(Found {
            rva: self.rva(ELEMENT_STYLE)?,
            target: ElementStyling {
                interactivity_rva: self.rva(ELEMENT_GROUP)?,
                default_style_rva: self.rva(ELEMENT_STYLE_DEFAULT)?,
                alloc_rva: self.allocator()?.rva,
            },
        })
    }

    /// The style layout `crate::hooks::style` writes. It must be the very function
    /// [`Scan::element_styling`] takes for the default, or the build is not the one read, and the
    /// style decoded from a new build's code must be laid out as PhoeCord writes it.
    pub fn element_layout(&self) -> Result<Found<ElementLayout>, LocatorError> {
        let rva = self.rva(ELEMENT_LAYOUT)?;
        if rva != self.rva(ELEMENT_STYLE_DEFAULT)? {
            return Err(LocatorError::Disagrees(ELEMENT_LAYOUT, rva));
        }
        self.style_confirmed()?;
        Ok(Found {
            rva,
            target: ElementLayout,
        })
    }

    /// The structural locator finds the style's default wherever its fields sit: whether this
    /// build has them where PhoeCord writes them.
    fn style_confirmed(&self) -> Result<(), LocatorError> {
        #[cfg(feature = "dll")]
        crate::div_layout::confirm(self.structural, self.build, |at| {
            crate::hooks::style::moved(&at.style)
        })
        .map_err(|e| LocatorError::Layout(ELEMENT_LAYOUT, e))?;
        Ok(())
    }

    /// Both offsets with the two functions, or none: a listener without an id is never called,
    /// and its list must come from the client's allocator. Where the structural locators ran, both
    /// offsets must be known for this build (`crate::div_layout`).
    pub fn element_clicks(&self) -> Result<Found<ElementClicks>, LocatorError> {
        if let Some(s) = self.structural {
            let layouts = &s.targets.layouts;
            let ids = s.targets.element_ids.as_ref().ok();
            crate::div_layout::click_listeners(layouts, self.build)
                .map_err(|e| LocatorError::Layout(ELEMENT_CLICK, e))?;
            crate::div_layout::element_id(layouts, ids.map(|i| i.layout.element_id), self.build)
                .map_err(|e| LocatorError::Layout(ELEMENT_ID, e))?;
        }
        Ok(Found {
            rva: self.rva(ELEMENT_CLICK)?,
            target: ElementClicks {
                id_read_rva: self.rva(ELEMENT_ID)?,
                interactivity_rva: self.rva(ELEMENT_GROUP)?,
                alloc_rva: self.allocator()?.rva,
            },
        })
    }

    /// Asking the client for one more frame: both functions and the window's list offset, or
    /// none. The offset is read from `frame_schedule`'s own code, never assumed.
    pub fn frame_requests(&self) -> Result<Found<FrameRequests>, LocatorError> {
        let (rva, structural) = self.located(FRAME_SCHEDULE)?;
        // A structural match brings the offset its locator decoded: on Linux the window comes in
        // `rdi`, so the Windows `mov r14, [rsi + disp32]` the table route looks for is not there.
        let decoded = self
            .structural
            .filter(|_| structural)
            .and_then(|s| s.targets.frames.as_ref().ok())
            .map(|f| f.callbacks)
            .filter(|c| (0x1000..0x10_0000).contains(c));
        let callbacks = decoded
            .or_else(|| self.callbacks_offset(rva))
            .ok_or(LocatorError::NoOffset(FRAME_SCHEDULE, rva))?;
        Ok(Found {
            rva,
            target: FrameRequests {
                notify_rva: self.rva(APP_NOTIFY)?,
                callbacks,
            },
        })
    }

    /// The `disp32` of the one `mov r14, [rsi + disp32]` in the first bytes of the function at
    /// `rva`, when it is a plausible `Window` field (`0x1000..0x100000`).
    fn callbacks_offset(&self, rva: u32) -> Option<usize> {
        let at = rva.checked_sub(self.text_rva)? as usize;
        let head = self.text.get(at..)?;
        let head = &head[..head.len().min(CALLBACKS_REACH + 7)];
        let mut hits = head
            .windows(7)
            .filter(|w| w[..3] == CALLBACKS_LOAD)
            .map(|w| u32::from_le_bytes([w[3], w[4], w[5], w[6]]) as usize);
        let disp = hits.next()?;
        (hits.next().is_none() && (0x1000..0x10_0000).contains(&disp)).then_some(disp)
    }

    /// The builder of a dismiss stack entry, and the registrar.
    pub fn dismiss_stack(&self) -> Result<(u32, u32), LocatorError> {
        Ok((self.rva(DISMISS_BUILD)?, self.rva(DISMISS_REGISTER)?))
    }

    /// All of the text field, or none: a state that cannot be read, or text that cannot be
    /// freed, is no field.
    pub fn element_input(&self) -> Result<Found<ElementInput>, LocatorError> {
        Ok(Found {
            rva: self.rva(ELEMENT_INPUT_NEW)?,
            target: ElementInput {
                read_rva: self.rva(ELEMENT_INPUT_READ)?,
                value_rva: self.rva(ELEMENT_INPUT_VALUE)?,
                bar_rva: self.rva(ELEMENT_INPUT_BAR)?,
                into_any_rva: self.rva(ELEMENT_INPUT_INTO_ANY)?,
                dealloc_rva: self.allocator()?.target.dealloc_rva,
            },
        })
    }
}

#[cfg(test)]
mod element_tests {
    use super::*;
    use crate::signatures::SignatureSet;

    fn version(file: &str) -> crate::version::ClientVersion {
        crate::version::ClientVersion {
            file_version: Some(file.into()),
            text_hash: "00".into(),
            text_rva: 0x1000,
            text_len: 0,
        }
    }

    #[test]
    fn the_element_builders_come_all_three_or_not_at_all() {
        // Made-up code: two one-byte-tagged places and a `call` whose target is at +0x40.
        let mut text = vec![0xCCu8; 0x100];
        text[0x10..0x12].copy_from_slice(&[0xAA, 0x01]);
        text[0x20..0x22].copy_from_slice(&[0xAA, 0x02]);
        text[0x30..0x37].copy_from_slice(&[0xE8, 0x0B, 0, 0, 0, 0xAA, 0x03]);
        let table = "[build.\"1\"]\n\
            element_div = { aob = \"AA 01\" }\n\
            element_push_child = { aob = \"AA 02\" }\n\
            element_into_any = { aob = \"E8 ?? ?? ?? ?? AA 03\", rip = 1 }\n";
        let set = SignatureSet::parse(table).unwrap();
        let (_, sigs) = set.select(&version("1")).unwrap();
        let find = |sigs| {
            Scan {
                sigs,
                text: &text,
                text_rva: 0x1000,
                image_len: 0x2000,
                structural: None,
                build: "",
                image: Some(Box::leak(Box::new(test_image(0x1700)))),
                base: 0,
            }
            .element_builders()
        };
        assert_eq!(
            find(sigs),
            Ok(Found {
                rva: 0x1010,
                target: ElementBuilders {
                    push_child_rva: 0x1020,
                    into_any_rva: 0x1040,
                },
            })
        );
        let without_the_last: Vec<_> = sigs
            .iter()
            .filter(|s| s.name != ELEMENT_INTO_ANY)
            .cloned()
            .collect();
        assert_eq!(
            find(&without_the_last),
            Err(LocatorError::Missing(ELEMENT_INTO_ANY))
        );
    }

    /// A result the image says that name may not point at is a miss, from the table and
    /// from the structural locators alike, and so is every result with no image to check
    /// it against: a crafted table cannot aim a hook at data.
    #[test]
    fn a_result_the_image_refuses_is_a_miss() {
        let mut text = vec![0xCCu8; 0x100];
        text[0x10..0x12].copy_from_slice(&[0xAA, 0x01]);
        // A `call` at +0x20 whose target is the vtable at 0x1800, in the data.
        text[0x20..0x27].copy_from_slice(&[0xE8, 0xDB, 0x07, 0, 0, 0xAA, 0x02]);
        let table = "[build.\"1\"]\n\
            element_div = { aob = \"AA 01\" }\n\
            element_push_child = { aob = \"E8 ?? ?? ?? ?? AA 02\", rip = 1 }\n";
        let set = SignatureSet::parse(table).unwrap();
        let (_, sigs) = set.select(&version("1")).unwrap();
        let scan = Scan {
            sigs,
            text: &text,
            text_rva: 0x1000,
            image_len: 0x2000,
            structural: None,
            build: "",
            image: Some(Box::leak(Box::new(test_image(0x1700)))),
            base: 0,
        };
        assert_eq!(scan.rva_of(ELEMENT_DIV), Ok(0x1010));
        assert!(matches!(
            scan.rva_of(ELEMENT_PUSH_CHILD),
            Err(LocatorError::Invalid(ELEMENT_PUSH_CHILD, _))
        ));
        // No image: even the entry in the code is not used unchecked.
        let unchecked = Scan {
            image: None,
            ..scan
        };
        assert!(matches!(
            unchecked.rva_of(ELEMENT_DIV),
            Err(LocatorError::Invalid(ELEMENT_DIV, _))
        ));
        // A structural result in the data is refused the same way, and the table's own
        // entry in the code is taken instead.
        let mut targets = crate::structural::tests::targets(0x1110);
        targets.table = vec![(ELEMENT_DIV.to_owned(), Ok(0x1800))];
        let structural = crate::structural::Structural { targets };
        let scan = Scan {
            structural: Some(&structural),
            ..scan
        };
        assert_eq!(scan.rva_of(ELEMENT_DIV), Ok(0x1010));
    }

    #[test]
    fn the_blocks_locators_come_whole_or_not_at_all() {
        let mut text = vec![0xCCu8; 0x100];
        for (at, tag) in [(0x10, 0x21), (0x20, 0x22), (0x40, 0x24), (0x50, 0x25)] {
            text[at..at + 2].copy_from_slice(&[0xAA, tag]);
        }
        // A `call` to +0x80, which `element_style_default` and `element_group` follow.
        text[0x30..0x37].copy_from_slice(&[0xE8, 0x4B, 0, 0, 0, 0xAA, 0x23]);
        text[0x80..0x82].copy_from_slice(&[0xAA, 0x26]);
        let table = "[build.\"1\"]
            element_click = { aob = \"AA 21\" }
            element_id = { aob = \"AA 22\" }
            element_group = { aob = \"E8 ?? ?? ?? ?? AA 23\", rip = 1 }
            element_style_default = { aob = \"E8 ?? ?? ?? ?? AA 23\", rip = 1 }
            element_layout = { aob = \"AA 26\" }
            rust_alloc = { aob = \"AA 24\" }
            rust_dealloc = { aob = \"AA 25\" }
";
        let set = SignatureSet::parse(table).unwrap();
        let (_, sigs) = set.select(&version("1")).unwrap();
        let scan = |sigs| Scan {
            sigs,
            text: &text,
            text_rva: 0x1000,
            image_len: 0x2000,
            structural: None,
            build: "",
            image: Some(Box::leak(Box::new(test_image(0x1700)))),
            base: 0,
        };
        assert_eq!(
            scan(sigs).element_clicks(),
            Ok(Found {
                rva: 0x1010,
                target: ElementClicks {
                    id_read_rva: 0x1020,
                    interactivity_rva: 0x1080,
                    alloc_rva: 0x1040,
                },
            })
        );
        assert_eq!(
            scan(sigs).element_layout(),
            Ok(Found {
                rva: 0x1080,
                target: ElementLayout,
            })
        );
        for name in [ELEMENT_CLICK, ELEMENT_ID, ELEMENT_GROUP, RUST_ALLOC] {
            let rest: Vec<_> = sigs.iter().filter(|s| s.name != name).cloned().collect();
            assert!(
                Scan {
                    sigs: &rest,
                    text: &text,
                    text_rva: 0x1000,
                    image_len: 0x2000,
                    structural: None,
                    build: "",
                    image: Some(Box::leak(Box::new(test_image(0x1700)))),
                    base: 0,
                }
                .element_clicks()
                .is_err(),
                "{name}"
            );
        }
        // A layout that resolves somewhere else is not the client's default.
        let mut moved = sigs.to_vec();
        let other = SignatureSet::parse(
            "[build.\"1\"]
element_layout = { aob = \"AA 21\" }",
        )
        .unwrap();
        let (_, other) = other.select(&version("1")).unwrap();
        moved.retain(|s| s.name != ELEMENT_LAYOUT);
        moved.extend_from_slice(other);
        assert_eq!(
            scan(&moved).element_layout(),
            Err(LocatorError::Disagrees(ELEMENT_LAYOUT, 0x1010))
        );
        // The real table has all three.
        let set = SignatureSet::parse(crate::signatures::BUILTIN).unwrap();
        let (_, sigs) = set.select(&version("0.1.0.2208")).unwrap();
        for name in [ELEMENT_LAYOUT, ELEMENT_CLICK, ELEMENT_ID] {
            assert!(sigs.iter().any(|s| s.name == name), "{name}");
        }
    }

    /// The structural locators find the functions of a new build wherever their fields sit; what
    /// PhoeCord writes into what they make goes by the decoded layout.
    #[cfg(feature = "dll")]
    #[test]
    fn a_new_builds_element_functions_are_used_only_with_the_known_layout() {
        use crate::div_layout::tests::{NEW, layouts, stable};
        use phoecord_sigs::table::elements::ElementWrites;
        type Element = Result<ElementWrites, String>;
        let with = |element: Element, build: &'static str| {
            let mut targets = crate::structural::tests::targets(0x1110);
            targets.layouts = layouts(element);
            targets.allocator = Ok(phoecord_sigs::targets::Allocator {
                alloc: 0x1110,
                dealloc: 0x1120,
            });
            // The fixture's own table already names `element_div` (out of this
            // image); a second entry of a name is never read (`find` takes the
            // first), so the names below replace what the fixture put there.
            targets.table.clear();
            for name in [
                ELEMENT_DIV,
                ELEMENT_PUSH_CHILD,
                ELEMENT_INTO_ANY,
                ELEMENT_STYLE,
                ELEMENT_GROUP,
                ELEMENT_STYLE_DEFAULT,
                ELEMENT_LAYOUT,
                ELEMENT_CLICK,
                ELEMENT_ID,
            ] {
                targets.table.push((name.to_owned(), Ok(0x1200)));
            }
            let structural = crate::structural::Structural { targets };
            let scan = Scan {
                sigs: &[],
                text: &[],
                text_rva: 0x1000,
                image_len: 0x2000,
                structural: Some(&structural),
                build,
                image: Some(Box::leak(Box::new(test_image(0x1700)))),
                base: 0,
            };
            // (the Div, the style, the clicks)
            [
                scan.element_builders().map(|_| ()),
                scan.element_layout()
                    .and(scan.element_styling().map(|_| ())),
                scan.element_clicks().map(|_| ()),
            ]
            .map(|found| match found {
                Ok(()) => true,
                Err(LocatorError::Layout(..)) => false,
                Err(e) => panic!("{e}"),
            })
        };
        let changed = |change: &dyn Fn(&mut ElementWrites)| {
            let mut element = stable();
            change(&mut element);
            with(Ok(element), NEW)
        };
        assert_eq!(changed(&|_| ()), [true, true, true]);
        // A Div with one more pair of words does not fit the room it is made in.
        assert_eq!(changed(&|e| e.div.size = 0x98), [false, true, true]);
        assert_eq!(changed(&|e| e.div.children = 0x48), [false, true, true]);
        assert_eq!(changed(&|e| e.style.bytes = 0x288), [true, false, true]);
        assert_eq!(changed(&|e| e.style.size[0] += 8), [true, false, true]);
        assert_eq!(changed(&|e| e.style.max_size[1] += 8), [true, false, true]);
        assert_eq!(changed(&|e| e.style.position -= 1), [true, false, true]);
        // An offset that moved is followed (`div_layout`); one not decoded turns the clicks off.
        let listeners = |at: Result<usize, String>| changed(&|e| e.click_listeners = at.clone());
        assert_eq!(listeners(Ok(0x300)), [true, true, true]);
        let id = changed(&|e| e.element_id = Err("missed".into()));
        assert_eq!(id, [true, true, false]);
        // Nothing decoded: off on a new build, as before on one that was read.
        assert_eq!(with(Err("missed".into()), NEW), [false; 3]);
        for build in ["0.1.0.2498", "2.0.101652", "2.0.101989", "2.0.102113"] {
            assert_eq!(with(Err("missed".into()), build), [true; 3], "{build}");
        }
        // Between those the id moved; the Div and its style did not.
        let between = with(Err("missed".into()), "2.0.101722");
        assert_eq!(between, [true, true, false]);
    }

    #[test]
    fn the_image_locators_come_whole_and_with_the_known_style() {
        let mut text = vec![0xCCu8; 0x200];
        // The constructor at +0x100, its call of the default at IMAGE_STYLE_CALL to +0x80.
        text[0x100..0x102].copy_from_slice(&[0xAA, 0x31]);
        let call = 0x100 + IMAGE_STYLE_CALL as usize;
        let rel = (0x80i32 - (call as i32 + 5)).to_le_bytes();
        text[call] = 0xE8;
        text[call + 1..call + 5].copy_from_slice(&rel);
        text[0x80..0x82].copy_from_slice(&[0xAA, 0x26]);
        // A `call` of the source at +0x40 to +0x60, then the element's into_any at +0x70.
        text[0x40..0x47].copy_from_slice(&[0xE8, 0x1B, 0, 0, 0, 0xAA, 0x32]);
        text[0x70..0x72].copy_from_slice(&[0xAA, 0x33]);
        let table = |layout: &str, skip: &str| {
            let mut t = "[build.\"1\"]\n".to_owned();
            for (name, aob) in [
                (ELEMENT_IMAGE, "aob = \"AA 31\""),
                (
                    ELEMENT_IMAGE_SOURCE,
                    "aob = \"E8 ?? ?? ?? ?? AA 32\", rip = 1",
                ),
                (ELEMENT_IMAGE_INTO_ANY, "aob = \"AA 33\""),
                (ELEMENT_STYLE_DEFAULT, "aob = \"AA 26\""),
                (ELEMENT_LAYOUT, layout),
            ] {
                if name != skip {
                    t.push_str(&format!("{name} = {{ {aob} }}\n"));
                }
            }
            SignatureSet::parse(&t).unwrap()
        };
        let image = |set: &SignatureSet| {
            let (_, sigs) = set.select(&version("1")).unwrap();
            Scan {
                sigs,
                text: &text,
                text_rva: 0x1000,
                image_len: 0x2000,
                structural: None,
                build: "",
                image: Some(Box::leak(Box::new(test_image(0x1700)))),
                base: 0,
            }
            .element_image()
        };
        assert_eq!(
            image(&table("aob = \"AA 26\"", "")),
            Ok(Found {
                rva: 0x1100,
                target: ElementImage {
                    source_rva: 0x1060,
                    into_any_rva: 0x1070,
                },
            })
        );
        for name in [
            ELEMENT_IMAGE,
            ELEMENT_IMAGE_SOURCE,
            ELEMENT_IMAGE_INTO_ANY,
            ELEMENT_LAYOUT,
        ] {
            assert!(image(&table("aob = \"AA 26\"", name)).is_err(), "{name}");
        }
        // A constructor whose default is not the one PhoeCord knows.
        let mut moved = text.clone();
        moved[0x80..0x82].copy_from_slice(&[0xCC, 0xCC]);
        moved[0x90..0x92].copy_from_slice(&[0xAA, 0x26]);
        let set = table("aob = \"AA 26\"", "");
        let (_, sigs) = set.select(&version("1")).unwrap();
        assert_eq!(
            Scan {
                sigs,
                text: &moved,
                text_rva: 0x1000,
                image_len: 0x2000,
                structural: None,
                build: "",
                image: Some(Box::leak(Box::new(test_image(0x1700)))),
                base: 0,
            }
            .element_image(),
            Err(LocatorError::Disagrees(ELEMENT_IMAGE, 0x1080))
        );
        // No call where the default is called.
        let mut no_call = text.clone();
        no_call[call] = 0x90;
        assert_eq!(
            Scan {
                sigs,
                text: &no_call,
                text_rva: 0x1000,
                image_len: 0x2000,
                structural: None,
                build: "",
                image: Some(Box::leak(Box::new(test_image(0x1700)))),
                base: 0,
            }
            .element_image(),
            Err(LocatorError::NotACall(ELEMENT_IMAGE, 0x1000 + call as u32))
        );
        // The real table has all three.
        let set = SignatureSet::parse(crate::signatures::BUILTIN).unwrap();
        let (_, sigs) = set.select(&version("0.1.0.2208")).unwrap();
        for name in [ELEMENT_IMAGE, ELEMENT_IMAGE_SOURCE, ELEMENT_IMAGE_INTO_ANY] {
            assert!(sigs.iter().any(|s| s.name == name), "{name}");
        }
    }

    #[test]
    fn frame_requests_need_both_functions() {
        // `frame_schedule` at 0x1002, its `mov r14, [rsi + 0x3558]`, then `app_notify` at 0x100c.
        let text = [
            0xCCu8, 0xCC, 0xAA, 0x01, 0x4C, 0x8B, 0xB6, 0x58, 0x35, 0x00, 0x00, 0xCC, 0xAA, 0x02,
        ];
        let table = |names: &[&str]| {
            let mut t = "[build.\"1\"]
"
            .to_string();
            for (i, name) in names.iter().enumerate() {
                t.push_str(&format!(
                    "{name} = {{ aob = \"AA {:02X}\" }}
",
                    i + 1
                ));
            }
            t
        };
        let both = SignatureSet::parse(&table(&[FRAME_SCHEDULE, APP_NOTIFY])).unwrap();
        let (_, sigs) = both.select(&version("1")).unwrap();
        let scan = Scan {
            sigs,
            text: &text,
            text_rva: 0x1000,
            image_len: 0x2000,
            structural: None,
            build: "",
            image: Some(Box::leak(Box::new(test_image(0x1700)))),
            base: 0,
        };
        assert_eq!(
            scan.frame_requests(),
            Ok(Found {
                rva: 0x1002,
                target: FrameRequests {
                    notify_rva: 0x100c,
                    callbacks: 0x3558
                }
            })
        );
        let one = SignatureSet::parse(&table(&[FRAME_SCHEDULE])).unwrap();
        let (_, sigs) = one.select(&version("1")).unwrap();
        let scan = Scan {
            sigs,
            text: &text,
            text_rva: 0x1000,
            image_len: 0x2000,
            structural: None,
            build: "",
            image: Some(Box::leak(Box::new(test_image(0x1700)))),
            base: 0,
        };
        assert_eq!(
            scan.frame_requests(),
            Err(LocatorError::Missing(APP_NOTIFY))
        );
        // Without the list's load the offset is not known: nothing is guessed.
        let bare = [0xCCu8, 0xCC, 0xAA, 0x01, 0xCC, 0xCC, 0xAA, 0x02];
        let scan = Scan {
            sigs: both.select(&version("1")).unwrap().1,
            text: &bare,
            text_rva: 0x1000,
            image_len: 0x2000,
            structural: None,
            build: "",
            image: Some(Box::leak(Box::new(test_image(0x1700)))),
            base: 0,
        };
        assert_eq!(
            scan.frame_requests(),
            Err(LocatorError::NoOffset(FRAME_SCHEDULE, 0x1002))
        );
    }

    #[test]
    fn the_text_field_comes_whole_or_not_at_all() {
        let names = [
            ELEMENT_INPUT_NEW,
            ELEMENT_INPUT_READ,
            ELEMENT_INPUT_VALUE,
            ELEMENT_INPUT_BAR,
            ELEMENT_INPUT_INTO_ANY,
            RUST_ALLOC,
            RUST_DEALLOC,
        ];
        let mut text = vec![0xCCu8; 0x100];
        let mut table = "[build.\"1\"]\n".to_string();
        for (i, name) in names.iter().enumerate() {
            text[0x10 * (i + 1)..][..2].copy_from_slice(&[0xAA, i as u8]);
            table.push_str(&format!("{name} = {{ aob = \"AA {i:02X}\" }}\n"));
        }
        let set = SignatureSet::parse(&table).unwrap();
        let (_, sigs) = set.select(&version("1")).unwrap();
        fn find(sigs: &[Signature], text: &[u8]) -> Result<Found<ElementInput>, LocatorError> {
            Scan {
                sigs,
                text,
                text_rva: 0x1000,
                image_len: 0x2000,
                structural: None,
                build: "",
                image: Some(Box::leak(Box::new(test_image(0x1700)))),
                base: 0,
            }
            .element_input()
        }
        assert_eq!(
            find(sigs, &text),
            Ok(Found {
                rva: 0x1010,
                target: ElementInput {
                    read_rva: 0x1020,
                    value_rva: 0x1030,
                    bar_rva: 0x1040,
                    into_any_rva: 0x1050,
                    dealloc_rva: 0x1070,
                },
            })
        );
        for name in names {
            let rest: Vec<_> = sigs.iter().filter(|s| s.name != name).cloned().collect();
            assert!(find(&rest, &text).is_err(), "{name}");
        }
        let set = SignatureSet::parse(crate::signatures::BUILTIN).unwrap();
        let (_, sigs) = set.select(&version("0.1.0.2208")).unwrap();
        for name in names {
            assert!(sigs.iter().any(|s| s.name == name), "{name}");
        }
    }

    #[test]
    fn the_text_converter_is_located_on_its_own() {
        let set = SignatureSet::parse("[build.\"1\"]\nelement_text = { aob = \"AA 07\" }").unwrap();
        let (_, sigs) = set.select(&version("1")).unwrap();
        let scan = Scan {
            sigs,
            text: &[0xCC, 0xAA, 0x07],
            text_rva: 0x1000,
            image_len: 0x2000,
            structural: None,
            build: "",
            image: Some(Box::leak(Box::new(test_image(0x1700)))),
            base: 0,
        };
        assert_eq!(
            scan.element_text(),
            Ok(Found {
                rva: 0x1001,
                target: ElementText,
            })
        );
        // The other element functions do not depend on it.
        assert_eq!(
            scan.element_builders(),
            Err(LocatorError::Missing(ELEMENT_DIV))
        );
        let set = SignatureSet::parse(crate::signatures::BUILTIN).unwrap();
        let (_, sigs) = set.select(&version("0.1.0.2208")).unwrap();
        assert!(sigs.iter().any(|s| s.name == ELEMENT_TEXT));
    }

    #[test]
    fn the_styling_comes_whole_with_the_allocator_or_not_at_all() {
        // Made-up code: tagged places, and two `call`s whose targets are at +0x80 and +0x90.
        let mut text = vec![0xCCu8; 0x100];
        text[0x10..0x12].copy_from_slice(&[0xAA, 0x11]);
        text[0x20..0x27].copy_from_slice(&[0xE8, 0x5B, 0, 0, 0, 0xAA, 0x12]);
        text[0x30..0x37].copy_from_slice(&[0xE8, 0x5B, 0, 0, 0, 0xAA, 0x13]);
        text[0x40..0x42].copy_from_slice(&[0xAA, 0x14]);
        text[0x50..0x52].copy_from_slice(&[0xAA, 0x15]);
        let table = "[build.\"1\"]\n\
            element_style = { aob = \"AA 11\" }\n\
            element_group = { aob = \"E8 ?? ?? ?? ?? AA 12\", rip = 1 }\n\
            element_style_default = { aob = \"E8 ?? ?? ?? ?? AA 13\", rip = 1 }\n\
            rust_alloc = { aob = \"AA 14\" }\n\
            rust_dealloc = { aob = \"AA 15\" }\n";
        let set = SignatureSet::parse(table).unwrap();
        let (_, sigs) = set.select(&version("1")).unwrap();
        fn find(sigs: &[Signature], text: &[u8]) -> Result<Found<ElementStyling>, LocatorError> {
            Scan {
                sigs,
                text,
                text_rva: 0x1000,
                image_len: 0x2000,
                structural: None,
                build: "",
                image: Some(Box::leak(Box::new(test_image(0x1700)))),
                base: 0,
            }
            .element_styling()
        }
        assert_eq!(
            find(sigs, &text),
            Ok(Found {
                rva: 0x1010,
                target: ElementStyling {
                    interactivity_rva: 0x1080,
                    default_style_rva: 0x1090,
                    alloc_rva: 0x1040,
                },
            })
        );
        for (name, without) in [
            (ELEMENT_STYLE, ELEMENT_STYLE),
            (ELEMENT_GROUP, ELEMENT_GROUP),
            (ELEMENT_STYLE_DEFAULT, ELEMENT_STYLE_DEFAULT),
            (RUST_ALLOC, RUST_ALLOC),
        ] {
            let fewer: Vec<_> = sigs.iter().filter(|s| s.name != without).cloned().collect();
            assert_eq!(find(&fewer, &text), Err(LocatorError::Missing(name)));
        }
    }

    #[test]
    fn the_built_in_phoenix_table_names_the_element_builders() {
        let set = SignatureSet::parse(crate::signatures::BUILTIN).unwrap();
        let (_, sigs) = set.select(&version("0.1.0.2208")).unwrap();
        for name in [
            ELEMENT_DIV,
            ELEMENT_PUSH_CHILD,
            ELEMENT_INTO_ANY,
            ELEMENT_STYLE,
            ELEMENT_GROUP,
            ELEMENT_STYLE_DEFAULT,
        ] {
            assert!(sigs.iter().any(|s| s.name == name), "{name}");
        }
    }
}

#[cfg(test)]
mod sidebar_tests {
    use super::*;
    use crate::signatures::SignatureSet;

    use super::{SETTINGS_HEADER as HEADER, SETTINGS_TITLE as TITLE};

    const NAMES: [&str; 6] = [
        SIDEBAR_LIST,
        SIDEBAR_ROW,
        SIDEBAR_ROW_VTABLE,
        SIDEBAR_PUSH,
        SIDEBAR_CLONE_CONTEXT,
        SIDEBAR_CLONE_WEAK,
    ];

    fn version(file: &str) -> crate::version::ClientVersion {
        crate::version::ClientVersion {
            file_version: Some(file.into()),
            text_hash: "00".into(),
            text_rva: 0x1000,
            text_len: 0,
        }
    }

    #[test]
    fn the_settings_sidebar_comes_whole_or_not_at_all() {
        // Made-up code: tagged places; the vtable's operand points past the code, at 0x1800,
        // and the push is the target of a `call`, at 0x1090.
        let mut text = vec![0xCCu8; 0x100];
        text[0x10..0x12].copy_from_slice(&[0xAA, 0x21]);
        text[0x20..0x22].copy_from_slice(&[0xAA, 0x22]);
        text[0x30..0x35].copy_from_slice(&[0xE8, 0xCB, 0x07, 0, 0]);
        text[0x35..0x37].copy_from_slice(&[0xAA, 0x23]);
        text[0x40..0x45].copy_from_slice(&[0xE8, 0x4B, 0, 0, 0]);
        text[0x45..0x47].copy_from_slice(&[0xAA, 0x24]);
        text[0x50..0x52].copy_from_slice(&[0xAA, 0x25]);
        text[0x60..0x62].copy_from_slice(&[0xAA, 0x26]);
        let table = "[build.\"1\"]\n\
            settings_sidebar_list = { aob = \"AA 21\" }\n\
            settings_sidebar_row = { aob = \"AA 22\" }\n\
            settings_sidebar_row_vtable = { aob = \"E8 ?? ?? ?? ?? AA 23\", rip = 1 }\n\
            settings_sidebar_push = { aob = \"E8 ?? ?? ?? ?? AA 24\", rip = 1 }\n\
            settings_sidebar_clone_context = { aob = \"AA 25\" }\n\
            settings_sidebar_clone_weak = { aob = \"AA 26\" }\n";
        let set = SignatureSet::parse(table).unwrap();
        let (_, sigs) = set.select(&version("1")).unwrap();
        fn find(sigs: &[Signature], text: &[u8]) -> Result<Found<SettingsSidebar>, LocatorError> {
            Scan {
                sigs,
                text,
                text_rva: 0x1000,
                image_len: 0x2000,
                structural: None,
                build: "",
                image: Some(Box::leak(Box::new(test_image(0x1700)))),
                base: 0,
            }
            .settings_sidebar()
        }
        assert_eq!(
            find(sigs, &text),
            Ok(Found {
                rva: 0x1010,
                target: SettingsSidebar {
                    row_rva: 0x1020,
                    row_vtable_rva: 0x1800,
                    push_rva: 0x1090,
                    push_grows: false,
                    clone_context_rva: Some(0x1050),
                    clone_weak_rva: 0x1060,
                    list: SidebarList::Function,
                },
            })
        );
        for name in NAMES {
            let fewer: Vec<_> = sigs.iter().filter(|s| s.name != name).cloned().collect();
            assert_eq!(find(&fewer, &text), Err(LocatorError::Missing(name)));
        }
    }

    /// x86-64 encodings; an arm64 client's call is a `blr` (`calls_register`).
    #[test]
    #[cfg(target_arch = "x86_64")]
    fn the_settings_sidebar_takes_the_list_call_where_the_list_function_is_inlined() {
        // As above, without `settings_sidebar_list`, and a `call [rip + slot]` at 0x1070.
        let mut text = vec![0xCCu8; 0x100];
        text[0x20..0x22].copy_from_slice(&[0xAA, 0x22]);
        text[0x30..0x35].copy_from_slice(&[0xE8, 0xCB, 0x07, 0, 0]);
        text[0x35..0x37].copy_from_slice(&[0xAA, 0x23]);
        text[0x40..0x45].copy_from_slice(&[0xE8, 0x4B, 0, 0, 0]);
        text[0x45..0x47].copy_from_slice(&[0xAA, 0x24]);
        text[0x50..0x52].copy_from_slice(&[0xAA, 0x25]);
        text[0x60..0x62].copy_from_slice(&[0xAA, 0x26]);
        text[0x70..0x76].copy_from_slice(&[0xFF, 0x15, 0x10, 0x20, 0x30, 0x00]);
        // System V: `call r10` at 0x1080.
        text[0x80..0x83].copy_from_slice(&[0x41, 0xFF, 0xD2]);
        let table = "[build.\"1\"]\n\
            settings_sidebar_row = { aob = \"AA 22\" }\n\
            settings_sidebar_row_vtable = { aob = \"E8 ?? ?? ?? ?? AA 23\", rip = 1 }\n\
            settings_sidebar_push = { aob = \"E8 ?? ?? ?? ?? AA 24\", rip = 1 }\n\
            settings_sidebar_clone_context = { aob = \"AA 25\" }\n\
            settings_sidebar_clone_weak = { aob = \"AA 26\" }\n";
        let set = SignatureSet::parse(table).unwrap();
        let (_, sigs) = set.select(&version("1")).unwrap();
        let scan = Scan {
            sigs,
            text: &text,
            text_rva: 0x1000,
            image_len: 0x2000,
            structural: None,
            build: "",
            image: Some(Box::leak(Box::new(test_image(0x1700)))),
            base: 0,
        };
        let found = scan
            .settings_sidebar_with(Some(Ok(0x1070)), SidebarInlined::default())
            .unwrap();
        assert_eq!(found.rva, 0x1070);
        assert_eq!(found.target.list, SidebarList::Call);
        assert_eq!(found.target.row_rva, 0x1020);
        let dynamic = scan
            .settings_sidebar_with(Some(Ok(0x1080)), SidebarInlined::default())
            .unwrap();
        assert_eq!(dynamic.target.list, SidebarList::Register);
        // Not a `call [rip + slot]` there: refused, never patched.
        assert_eq!(
            scan.settings_sidebar_with(Some(Ok(0x1060)), SidebarInlined::default()),
            Err(LocatorError::NotACall(SIDEBAR_LIST, 0x1060))
        );
        // No list call either: the list's own miss.
        assert_eq!(
            scan.settings_sidebar_with(Some(Err("inlined".into())), SidebarInlined::default()),
            Err(LocatorError::Missing(SIDEBAR_LIST))
        );
        assert_eq!(
            scan.settings_sidebar_with(None, SidebarInlined::default()),
            Err(LocatorError::Missing(SIDEBAR_LIST))
        );
        // The context's clone may be missing only where the render was read to inline it.
        assert_eq!(found.target.clone_context_rva, Some(0x1050));
        let fewer: Vec<_> = sigs
            .iter()
            .filter(|s| s.name != SIDEBAR_CLONE_CONTEXT)
            .cloned()
            .collect();
        let scan = Scan {
            sigs: &fewer,
            ..scan
        };
        let inlined = scan
            .settings_sidebar_with(
                Some(Ok(0x1070)),
                SidebarInlined {
                    context: true,
                    push: true,
                },
            )
            .unwrap();
        assert_eq!(inlined.target.clone_context_rva, None);
        assert!(inlined.target.push_grows && !found.target.push_grows);
        assert_eq!(
            scan.settings_sidebar_with(Some(Ok(0x1070)), SidebarInlined::default()),
            Err(LocatorError::Missing(SIDEBAR_CLONE_CONTEXT))
        );
    }

    #[test]
    fn the_settings_title_comes_whole_or_not_at_all() {
        let mut text = vec![0xCCu8; 0x100];
        text[0x10..0x12].copy_from_slice(&[0xAA, 0x31]);
        text[0x20..0x22].copy_from_slice(&[0xAA, 0x32]);
        let table = "[build.\"1\"]
            settings_header = { aob = \"AA 31\" }
            settings_title = { aob = \"AA 32\" }
";
        let set = SignatureSet::parse(table).unwrap();
        let (_, sigs) = set.select(&version("1")).unwrap();
        let scan = |sigs: &[Signature]| {
            Scan {
                sigs,
                text: &text,
                text_rva: 0x1000,
                image_len: 0x2000,
                structural: None,
                build: "",
                image: Some(Box::leak(Box::new(test_image(0x1700)))),
                base: 0,
            }
            .settings_title()
        };
        assert_eq!(
            scan(sigs),
            Ok(Found {
                rva: 0x1010,
                target: SettingsTitle { title_rva: 0x1020 },
            })
        );
        let fewer: Vec<_> = sigs.iter().filter(|s| s.name != TITLE).cloned().collect();
        assert_eq!(scan(&fewer), Err(LocatorError::Missing(TITLE)));
    }

    #[test]
    fn the_built_in_phoenix_table_names_the_settings_title() {
        let set = SignatureSet::parse(crate::signatures::BUILTIN).unwrap();
        let (_, sigs) = set.select(&version("0.1.0.2208")).unwrap();
        for name in [HEADER, TITLE] {
            assert!(sigs.iter().any(|s| s.name == name), "{name}");
        }
    }

    #[test]
    fn the_built_in_phoenix_table_names_the_settings_sidebar() {
        let set = SignatureSet::parse(crate::signatures::BUILTIN).unwrap();
        let (_, sigs) = set.select(&version("0.1.0.2208")).unwrap();
        for name in NAMES {
            assert!(sigs.iter().any(|s| s.name == name), "{name}");
        }
    }
}

#[cfg(test)]
mod view_tests {
    use super::*;
    use crate::signatures::SignatureSet;

    #[test]
    fn each_view_asks_for_its_own_signature() {
        // Made-up code and signatures: the n-th view's pattern is one byte of its own.
        let toml: String = View::ALL
            .iter()
            .enumerate()
            .map(|(i, v)| format!("{} = {{ aob = \"AA {i:02X}\" }}\n", v.signature()))
            .collect();
        let set = SignatureSet::parse(&format!("[build.\"1\"]\n{toml}")).unwrap();
        let version = crate::version::ClientVersion {
            file_version: Some("1".into()),
            text_hash: "00".into(),
            text_rva: 0x1000,
            text_len: 0,
        };
        let (_, sigs) = set.select(&version).unwrap();
        let text: Vec<u8> = (0..View::ALL.len() as u8).flat_map(|i| [0xAA, i]).collect();
        let scan = Scan {
            sigs,
            text: &text,
            text_rva: 0x1000,
            image_len: 0x2000,
            structural: None,
            build: "",
            image: Some(Box::leak(Box::new(test_image(0x1700)))),
            base: 0,
        };
        for (i, view) in View::ALL.into_iter().enumerate() {
            let found = scan.view_render(view).unwrap();
            assert_eq!(found.rva, 0x1000 + 2 * i as u32);
            assert_eq!(found.target.view, view);
        }
    }

    #[test]
    fn the_built_in_phoenix_table_names_the_app_view() {
        let set = crate::signatures::SignatureSet::parse(crate::signatures::BUILTIN).unwrap();
        let version = crate::version::ClientVersion {
            file_version: Some("0.1.0.2208".into()),
            text_hash: "00".into(),
            text_rva: 0x1000,
            text_len: 0,
        };
        let (_, sigs) = set.select(&version).unwrap();
        assert!(sigs.iter().any(|s| s.name == View::App.signature()));
    }
}
