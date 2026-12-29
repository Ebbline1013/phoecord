//! Profile backgrounds (USRBG's `profileBackgrounds`): a picture behind a user's whole profile
//! card, which PhoeCord users send in through our Discord bot as they do banners. The client has
//! no such picture, so nothing of its data is changed: the profile surface draws it itself.
//!
//! * **Whose and which:** the viewed user's id is read from `ProfileView` as the profile surface
//!   reads it (`view_layout::current().profile_user`), and their picture is looked up in the
//!   process's [`PictureOverrides`] by their key ([`PictureOverrides::profile`]). On a proxy
//!   launch the proxy's USRBG fills it over the pipe (`super::picture_feed`, `pictures.sub` with
//!   `profile`); in an in-process launch the plugin fills it here.
//! * **Where:** in the card's body (`profile-body`), the call the profile surface redirects to put
//!   its sections in ([`super::profile::install_card`]): the body is everything under the banner,
//!   and the theme of a Nitro profile is what its own content is drawn on. A `div` pinned to the
//!   body's four edges goes first among its children ([`Builders::backdrop`]): it is painted over
//!   every background of the card and under its content, and takes no room. It holds the picture,
//!   covering the body (GPUI's `img` with `object-fit: cover` where it is located, else the
//!   client's image element, fitted whole), and a veil of black at [`VEIL_ALPHA`] over it, as
//!   Discord darkens a Nitro profile theme, so the text stays readable.
//! * **When something misses:** no body call, no image builders or children that do not look as
//!   expected turn it off for the run, said once in the loader log; nothing is drawn then, and
//!   the card is as the client made it.
//!
//! Static only: built against Stable 2.0.102170 and Canary 2.0.102275 (Windows x64 and Linux x64)
//! through the same finders as the profile surface; not run on Phoenix yet.

use crate::hooks::abi::Memory;
use crate::hooks::element::{Builders, ChildrenLayout, ElementError};
use crate::hooks::guard::LogFn;
use crate::hooks::image::Size;
use crate::hooks::style::Hsla;
use crate::hooks::view_wrap::RenderCall;
use phoecord_plugins::picture_overrides::PictureOverrides;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

/// How dark the veil over the picture is: black at this alpha.
pub const VEIL_ALPHA: f32 = 0.5;

/// The veil's colour.
pub fn veil() -> Hsla {
    Hsla::rgb(0x00_0000, VEIL_ALPHA)
}

/// What the drawing needs of the running client.
pub trait BackdropClient: Send + Sync + 'static {
    /// Puts the picture at `url` behind what the `Div` at `body` holds; `Err` says why not.
    fn draw(&self, call: &RenderCall, body: usize, url: &str) -> Result<(), String>;
}

/// Draws a user's profile background into their card's body.
pub struct Backdrop<C, M> {
    client: C,
    memory: M,
    pictures: Arc<PictureOverrides>,
    log: LogFn,
    off: AtomicBool,
    /// The first picture drawn was logged.
    drawn_said: AtomicBool,
}

impl<C: BackdropClient, M: Memory + Send + Sync + 'static> Backdrop<C, M> {
    pub fn new(client: C, memory: M, pictures: Arc<PictureOverrides>, log: LogFn) -> Self {
        Backdrop {
            client,
            memory,
            pictures,
            log,
            off: AtomicBool::new(false),
            drawn_said: AtomicBool::new(false),
        }
    }

    /// Turns the drawing off for the rest of the run, saying why the first time.
    fn turn_off(&self, why: &str) {
        if !self.off.swap(true, Ordering::AcqRel) {
            (self.log)(&format!("profile backgrounds: off ({why})"));
        }
    }

    /// The viewed user's picture behind the card's body at `body`, during `call`, the render of
    /// their `ProfileView`. Nothing when they have none.
    pub fn draw(&self, call: &RenderCall, body: usize) {
        if self.off.load(Ordering::Acquire) {
            return;
        }
        let at = call.state + crate::hooks::view_layout::current().profile_user;
        let Some(user) = self.memory.word(at).map(|w| w as u64) else {
            return self.turn_off("the view's user id cannot be read");
        };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64);
        if !super::profile::is_snowflake(user, now) {
            return;
        }
        let Some(url) = self.pictures.profile(user) else {
            return;
        };
        match self.client.draw(call, body, &url) {
            Ok(()) => {
                if !self.drawn_said.swap(true, Ordering::AcqRel) {
                    (self.log)(&format!(
                        "profile backgrounds: first picture drawn (user {user}, {url})"
                    ));
                }
            }
            Err(why) => self.turn_off(&why),
        }
    }
}

/// The [`BackdropClient`] of the running client: its element, style and image builders.
pub struct PhoenixBackdrop<M> {
    builders: Builders,
    memory: M,
    log: LogFn,
    /// How the client keeps a `Div`'s children, found once from its own push.
    layout: OnceLock<Option<ChildrenLayout>>,
}

impl<M: Memory + Send + Sync + 'static> PhoenixBackdrop<M> {
    /// # Safety
    /// `builders` are the running client's, with styling, layout and images, and every call this
    /// client is given comes from `ProfileView`'s render on the client's UI thread, with `body` a
    /// live `Div` of that render.
    pub unsafe fn new(builders: Builders, memory: M, log: LogFn) -> PhoenixBackdrop<M> {
        PhoenixBackdrop {
            builders,
            memory,
            log,
            layout: OnceLock::new(),
        }
    }
}

impl<M: Memory + Send + Sync + 'static> BackdropClient for PhoenixBackdrop<M> {
    fn draw(&self, call: &RenderCall, body: usize, url: &str) -> Result<(), String> {
        let b = &self.builders;
        let Some(images) = b.images else {
            return Err("no image builders".into());
        };
        let layout = self.layout.get_or_init(|| {
            // SAFETY: `new`'s contract: a draw on the UI thread; the probe's `Div` is of this
            // render's frame.
            let found = unsafe { b.probe_children(&self.memory) };
            if let Err(why) = &found {
                (self.log)(&format!(
                    "profile backgrounds: children layout not found: {why}"
                ));
            }
            found.ok()
        });
        let Some(layout) = layout else {
            return Err("the layout of a div's children was not found".into());
        };
        let app = super::background::app_of(&self.memory, call);
        // SAFETY: as above; the picture is used once, right here.
        let Some(image) = (unsafe { images.served_image_at(url, Size::Fill, app, true) }) else {
            // Not an https link: this one picture is left out, the others still show.
            return Ok(());
        };
        // SAFETY: as above, `body` is a live `Div` of this render.
        match unsafe { b.backdrop(&self.memory, layout, body, image.element, veil()) } {
            Ok(true) => Ok(()),
            Ok(false) => Err(format!(
                "the card's body is not as expected: {}",
                b.explain_children(&self.memory, body, Some(layout), 0)
            )),
            Err(ElementError::Unreadable) => Err("the card's body cannot be read".into()),
            Err(e) => Err(format!("the picture was not put in the card's body: {e:?}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::found::View;
    use std::sync::Mutex;

    const USER: u64 = 715_548_813_896_581_222;
    const STATE: usize = 0x5000_0000;

    /// The view's user id word, wherever the running build keeps it.
    struct Id(Option<u64>);

    impl Memory for Id {
        fn read(&self, addr: usize, buf: &mut [u8]) -> bool {
            let at = STATE + crate::hooks::view_layout::current().profile_user;
            match self.0 {
                Some(id) if addr == at && buf.len() == 8 => {
                    buf.copy_from_slice(&id.to_le_bytes());
                    true
                }
                _ => false,
            }
        }
    }

    #[derive(Default)]
    struct Seen {
        drawn: Mutex<Vec<(usize, String)>>,
        fail: Option<&'static str>,
    }

    impl BackdropClient for Arc<Seen> {
        fn draw(&self, _call: &RenderCall, body: usize, url: &str) -> Result<(), String> {
            if let Some(why) = self.fail {
                return Err(why.into());
            }
            self.drawn.lock().unwrap().push((body, url.to_string()));
            Ok(())
        }
    }

    fn call() -> RenderCall {
        RenderCall {
            view: View::Profile,
            out: 0x100,
            state: STATE,
            window: 0x300,
            cx: 0x400,
        }
    }

    type Said = Arc<Mutex<Vec<String>>>;

    fn backdrop(id: Option<u64>, seen: Arc<Seen>) -> (Backdrop<Arc<Seen>, Id>, Said) {
        let pictures = Arc::new(PictureOverrides::default());
        pictures.set_profiles(vec![(
            phoecord_plugins::usrbg::banner_key(USER),
            "https://raw.githubusercontent.com/phoecord/phoecord-banners/main/k-p-0123abcd.png"
                .into(),
        )]);
        let said = Arc::new(Mutex::new(Vec::new()));
        let log = said.clone();
        let log: LogFn = Arc::new(move |l: &str| log.lock().unwrap().push(l.to_string()));
        (Backdrop::new(seen, Id(id), pictures, log), said)
    }

    #[test]
    fn a_listed_user_gets_their_picture_in_the_body_and_others_nothing() {
        let seen = Arc::new(Seen::default());
        let (b, said) = backdrop(Some(USER), seen.clone());
        b.draw(&call(), 0x700);
        b.draw(&call(), 0x700);
        let drawn = seen.drawn.lock().unwrap().clone();
        assert_eq!(drawn.len(), 2);
        assert_eq!(drawn[0].0, 0x700);
        assert!(drawn[0].1.ends_with("k-p-0123abcd.png"));
        let firsts = said
            .lock()
            .unwrap()
            .iter()
            .filter(|l| l.contains("first picture"))
            .count();
        assert_eq!(firsts, 1, "said once");
        let other = Arc::new(Seen::default());
        let (b, _) = backdrop(Some(USER + 1), other.clone());
        b.draw(&call(), 0x700);
        assert!(other.drawn.lock().unwrap().is_empty());
        // No snowflake there: that view is left alone.
        let (b, said) = backdrop(Some(0x1234), other.clone());
        b.draw(&call(), 0x700);
        assert!(other.drawn.lock().unwrap().is_empty());
        assert!(said.lock().unwrap().is_empty());
    }

    #[test]
    fn a_miss_turns_it_off_once_and_for_the_run() {
        let seen = Arc::new(Seen {
            fail: Some("no image builders"),
            ..Seen::default()
        });
        let (b, said) = backdrop(Some(USER), seen.clone());
        b.draw(&call(), 0x700);
        b.draw(&call(), 0x700);
        assert_eq!(
            *said.lock().unwrap(),
            ["profile backgrounds: off (no image builders)"]
        );
        let (b, said) = backdrop(None, Arc::new(Seen::default()));
        b.draw(&call(), 0x700);
        assert_eq!(
            *said.lock().unwrap(),
            ["profile backgrounds: off (the view's user id cannot be read)"]
        );
    }

    #[test]
    fn the_veil_is_translucent_black() {
        assert_eq!(veil(), Hsla::rgb(0, VEIL_ALPHA));
        const { assert!(VEIL_ALPHA > 0.0 && VEIL_ALPHA < 1.0) };
    }
}
