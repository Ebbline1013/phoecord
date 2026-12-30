//! VoicePing on screen: after `PanelView`'s render, while a voice connection runs, a small chip
//! above the voice panel with your ping, coloured by how good it is, and its recent history
//! ([`crate::voice_ping`]). One notification when the connection turns bad.
//!
//! The panel is asked to draw again once a second, as CallTimer asks ([`Frames::request_in`]), so
//! the chip moves and a call that begins is noticed. The place is read from CallTimer's, one line
//! above the voice panel's "Voice Connected". Not run on Phoenix.

use crate::hooks::abi::Memory;
use crate::hooks::account::PANEL_INSET;
use crate::hooks::element::{Block, Builders, Child, Placement, holds_element};
use crate::hooks::frames::{Frames, has_come, now_ms};
use crate::hooks::guard::LogFn;
use crate::hooks::style::{Align, Direction, Edges, Hsla, Length, Style};
use crate::hooks::view_wrap::{RenderCall, ViewHook};
use crate::voice_ping::{self, Alarm, Options, Quality};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

/// The chip's element ID (element rules: `#phoecord-voice-ping`).
const ID: &str = "phoecord-voice-ping";

/// Above the voice panel, at its left.
const AT: Placement = Placement {
    top: PANEL_INSET + 130.0,
    right: PANEL_INSET + 8.0,
    from_bottom: true,
    from_left: true,
};

fn style(quality: Quality) -> Style {
    let color = match quality {
        Quality::Good => 0x3b_a5_5d,
        Quality::Poor => 0xf0_b2_32,
        Quality::Bad => 0xf2_3f_43,
    };
    Style {
        flex: Some(Direction::Row),
        align: Some(Align::Center),
        height: Some(Length::Px(20.0)),
        padding: Some(Edges::xy(6.0, 0.0)),
        background: Some(Hsla::rgb(0x11_12_14, 1.0)),
        radius: Some(4.0),
        text_size: Some(12.0),
        text_color: Some(Hsla::rgb(color, 1.0)),
        ..Style::default()
    }
}

/// Shows the warning: the notification's title and text.
pub type Warn = Box<dyn Fn() + Send + Sync>;

/// Whether the plugin is still on (it may be switched off while Discord runs).
pub type Enabled = Box<dyn Fn() -> bool + Send + Sync>;

/// The surface.
pub struct VoicePingHook<M> {
    memory: M,
    builders: Builders,
    frames: Option<Frames>,
    options: Options,
    enabled: Enabled,
    warn: Warn,
    alarm: Mutex<Alarm>,
    log: LogFn,
    off: AtomicBool,
    shown: AtomicBool,
    due: AtomicU32,
}

impl<M: Memory + Send + Sync + 'static> VoicePingHook<M> {
    /// # Safety
    /// `builders` (with text, styling and layout) and `frames` must be the client's own
    /// functions, and the hook registered only on `PanelView`'s render in that client.
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn new(
        memory: M,
        builders: Builders,
        frames: Option<Frames>,
        options: Options,
        enabled: Enabled,
        warn: Warn,
        log: LogFn,
    ) -> VoicePingHook<M> {
        VoicePingHook {
            memory,
            builders,
            frames,
            options,
            enabled,
            warn,
            alarm: Mutex::default(),
            log,
            off: AtomicBool::new(false),
            shown: AtomicBool::new(false),
            due: AtomicU32::new(0),
        }
    }

    fn turn_off(&self, why: &str) {
        if !self.off.swap(true, Ordering::AcqRel) {
            (self.log)(&format!("voice ping: off ({why})"));
        }
    }

    fn ask_for_next_second(&self, call: &RenderCall) {
        let Some(frames) = &self.frames else {
            return;
        };
        let now = now_ms();
        let due = self.due.load(Ordering::Acquire);
        if due != 0 && !has_come(now, due) {
            return;
        }
        let wait = Duration::from_secs(1);
        // SAFETY: the window and context of the render that is running now.
        if unsafe { frames.request_in(&self.memory, call.window, call.cx, wait) }.is_ok() {
            self.due.store(
                now.wrapping_add(wait.as_millis() as u32).max(1),
                Ordering::Release,
            );
        }
    }
}

impl<M: Memory + Send + Sync + 'static> ViewHook for VoicePingHook<M> {
    fn after(&self, call: &RenderCall) {
        if self.off.load(Ordering::Acquire) || !(self.enabled)() {
            return;
        }
        self.ask_for_next_second(call);
        let now = u64::from(now_ms());
        let reading = voice_ping::shared().reading(voice_ping::clock());
        let Some(reading) = reading else {
            return;
        };
        let warn = self
            .alarm
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .step(&reading, self.options.warn_ms, now);
        if warn && self.options.notify {
            (self.warn)();
        }
        if !holds_element(&self.memory, call.out) {
            self.turn_off("the render's output is not an element");
            return;
        }
        let children: Vec<Child> = voice_ping::pieces(&reading, self.options)
            .into_iter()
            .map(Child::Text)
            .collect();
        let block = Block {
            style: style(reading.quality(self.options.warn_ms)),
            children: &children,
            ..Block::default()
        };
        // SAFETY: `new`'s contract: the client's own functions, from the wrap of `PanelView`'s
        // render, right after it, on the UI thread. The chip is used once, right here.
        let drawn = unsafe {
            match self.builders.block(&block) {
                Ok(built) if built.styled => {
                    self.builders
                        .overlay_named(&self.memory, call.out, &[built.element], AT, ID)
                }
                Ok(_) => return self.turn_off("the style layout is not in this client"),
                Err(e) => Err(e),
            }
        };
        match drawn {
            Ok(true) => {
                if !self.shown.swap(true, Ordering::Relaxed) {
                    (self.log)("voice ping: drawn above the voice panel");
                }
            }
            Ok(false) => self.turn_off("the chip cannot be pinned in this client"),
            Err(e) => self.turn_off(&format!("nothing added: {e:?}")),
        }
    }
}
