//! KeepBluetoothQuality: the phone's audio is set back from call mode while you are in no call.
//!
//! A thread of ours asks Android's `AudioManager` for its mode every few seconds while the plugin
//! is on. `MODE_IN_COMMUNICATION` with none of your accounts in a voice channel or a call (the
//! plugin follows that in the gateway) is Discord holding call mode with nothing to talk to: a
//! Bluetooth headset then sits in its mono call profile and everything else on the phone sounds
//! like a call. After a few seconds of that it is set back: the communication device cleared
//! (Android 12 and later), Bluetooth SCO stopped and the mode set to `MODE_NORMAL`, as Discord does
//! itself when a call ends.
//!
//! In a call, and for a few seconds after joining or leaving one, nothing is touched. If Discord
//! takes call mode back again and again, this stops for the rest of the start with a line in the
//! log, so the two never fight.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// `AudioManager.MODE_IN_COMMUNICATION`.
pub const MODE_IN_COMMUNICATION: i32 = 3;
/// `AudioManager.MODE_NORMAL`.
pub const MODE_NORMAL: i32 = 0;

/// How long after the last call ended call mode is left to Discord: it may still be leaving, or
/// joining the next one before the gateway says so.
const GRACE: Duration = Duration::from_secs(6);
/// Rounds in a row that have to see call mode before it is set back.
const ROUNDS: u32 = 2;
/// More resets than this within [`WINDOW`]: Discord wants call mode, and is left to it.
const MAX_RESETS: usize = 5;
const WINDOW: Duration = Duration::from_secs(120);

#[derive(Debug, PartialEq, Eq)]
pub enum Act {
    Nothing,
    /// Set the audio back to normal.
    Reset,
    /// Stop for this start; say so once.
    GiveUp,
}

#[derive(Debug, Default)]
pub struct Watcher {
    rounds: u32,
    resets: VecDeque<Instant>,
    gave_up: bool,
}

impl Watcher {
    #[cfg(test)]
    fn gave_up(&self) -> bool {
        self.gave_up
    }

    /// One round at `now`: `free_since` is when the last call ended (`None`: in one now), `mode`
    /// the phone's audio mode.
    pub fn step(&mut self, now: Instant, free_since: Option<Instant>, mode: i32) -> Act {
        if self.gave_up {
            return Act::Nothing;
        }
        let free = free_since.is_some_and(|at| now.saturating_duration_since(at) >= GRACE);
        if !free || mode != MODE_IN_COMMUNICATION {
            self.rounds = 0;
            return Act::Nothing;
        }
        self.rounds += 1;
        if self.rounds < ROUNDS {
            return Act::Nothing;
        }
        self.rounds = 0;
        while self
            .resets
            .front()
            .is_some_and(|at| now.saturating_duration_since(*at) > WINDOW)
        {
            self.resets.pop_front();
        }
        if self.resets.len() >= MAX_RESETS {
            self.gave_up = true;
            return Act::GiveUp;
        }
        self.resets.push_back(now);
        Act::Reset
    }
}

#[cfg(target_os = "android")]
pub use android::run;

#[cfg(target_os = "android")]
mod android {
    use anyhow::bail;
    use jni_sys::{JNIEnv, jmethodID, jobject, jvalue};
    use phoecord_plugins::keep_bluetooth_quality::{PLUGIN_ID, voice_state};
    use std::ptr;
    use std::time::{Duration, Instant};

    use super::{Act, MODE_NORMAL, Watcher};
    use crate::calls::Calls;
    use crate::env::{self, checked, clear_exception, jni};
    use crate::log;

    /// How often the mode is asked while the plugin is on.
    const EVERY: Duration = Duration::from_secs(3);
    /// How often the switch is looked at while the plugin is off.
    const OFF_EVERY: Duration = Duration::from_secs(10);

    struct Audio {
        manager: jobject,
        get_mode: jmethodID,
        set_mode: jmethodID,
        stop_sco: jmethodID,
        set_sco: jmethodID,
        /// Android 12 and later.
        clear_device: Option<jmethodID>,
    }

    /// Watches the audio mode for as long as the app runs.
    ///
    /// # Safety
    /// `env` is the current thread's, with no exception pending, and stays attached for as long as
    /// this runs; `application` is a live reference on it.
    pub unsafe fn run(env: *mut JNIEnv, application: jobject, calls: &Calls) -> anyhow::Result<()> {
        // SAFETY: by the contract above.
        let audio = unsafe { audio(env, application) }?;
        let mut watcher = Watcher::default();
        loop {
            if !calls.plugin_on(PLUGIN_ID) {
                std::thread::sleep(OFF_EVERY);
                continue;
            }
            std::thread::sleep(EVERY);
            // SAFETY: the method takes nothing and gives an int; no local reference is made, so
            // none piles up on this thread.
            let mode = unsafe {
                jni!(
                    env,
                    CallIntMethodA,
                    audio.manager,
                    audio.get_mode,
                    ptr::null()
                )
            };
            // SAFETY: as above.
            if unsafe { clear_exception(env) } {
                bail!("the audio mode cannot be read");
            }
            match watcher.step(Instant::now(), voice_state().free_since(), mode) {
                Act::Nothing => {}
                Act::Reset => {
                    // SAFETY: as above.
                    unsafe { reset(env, &audio) };
                    log::line("bluetooth: call mode while in no call, set back to normal");
                }
                Act::GiveUp => {
                    log::line(
                        "bluetooth: Discord keeps taking call mode back, left to it until the \
                         next start",
                    );
                }
            }
        }
    }

    /// # Safety
    /// As [`run`].
    unsafe fn audio(env: *mut JNIEnv, application: jobject) -> anyhow::Result<Audio> {
        // SAFETY: every id is looked up on the class it is used with and has the signature it is
        // called by, and no exception stays behind.
        unsafe {
            let context = env::system_class(env, c"android/content/Context")?;
            let service = env::method(
                env,
                context,
                c"getSystemService",
                c"(Ljava/lang/String;)Ljava/lang/Object;",
            )?;
            let name = jni!(env, NewStringUTF, c"audio".as_ptr());
            let name = checked(env, name, "string")?;
            let manager = env::call(env, application, service, &[jvalue { l: name }], "audio")?;
            let class = env::system_class(env, c"android/media/AudioManager")?;
            let clear_device = jni!(
                env,
                GetMethodID,
                class,
                c"clearCommunicationDevice".as_ptr(),
                c"()V".as_ptr()
            );
            let clear_device =
                (!clear_exception(env) && !clear_device.is_null()).then_some(clear_device);
            Ok(Audio {
                manager,
                get_mode: env::method(env, class, c"getMode", c"()I")?,
                set_mode: env::method(env, class, c"setMode", c"(I)V")?,
                stop_sco: env::method(env, class, c"stopBluetoothSco", c"()V")?,
                set_sco: env::method(env, class, c"setBluetoothScoOn", c"(Z)V")?,
                clear_device,
            })
        }
    }

    /// What Discord does itself when a call ends. A refused step is passed over.
    ///
    /// # Safety
    /// As [`run`].
    unsafe fn reset(env: *mut JNIEnv, audio: &Audio) {
        // SAFETY: each method is the manager's, takes what is given and returns nothing.
        unsafe {
            if let Some(clear) = audio.clear_device {
                jni!(env, CallVoidMethodA, audio.manager, clear, ptr::null());
                clear_exception(env);
            }
            jni!(
                env,
                CallVoidMethodA,
                audio.manager,
                audio.stop_sco,
                ptr::null()
            );
            clear_exception(env);
            let off = [jvalue { z: false }];
            jni!(
                env,
                CallVoidMethodA,
                audio.manager,
                audio.set_sco,
                off.as_ptr()
            );
            clear_exception(env);
            let normal = [jvalue { i: MODE_NORMAL }];
            jni!(
                env,
                CallVoidMethodA,
                audio.manager,
                audio.set_mode,
                normal.as_ptr()
            );
            clear_exception(env);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(start: Instant, secs: u64) -> Instant {
        start + Duration::from_secs(secs)
    }

    #[test]
    fn call_mode_outside_a_call_is_set_back_after_two_rounds() {
        let start = Instant::now();
        let mut w = Watcher::default();
        let free = Some(start);
        assert_eq!(
            w.step(at(start, 7), free, MODE_IN_COMMUNICATION),
            Act::Nothing
        );
        assert_eq!(
            w.step(at(start, 10), free, MODE_IN_COMMUNICATION),
            Act::Reset
        );
        assert_eq!(w.step(at(start, 13), free, MODE_NORMAL), Act::Nothing);
    }

    #[test]
    fn in_a_call_and_just_after_it_nothing_is_touched() {
        let start = Instant::now();
        let mut w = Watcher::default();
        for s in [3, 6, 9, 12] {
            assert_eq!(
                w.step(at(start, s), None, MODE_IN_COMMUNICATION),
                Act::Nothing
            );
        }
        // Left at 12: the grace runs till 18.
        let left = Some(at(start, 12));
        assert_eq!(
            w.step(at(start, 15), left, MODE_IN_COMMUNICATION),
            Act::Nothing
        );
        assert_eq!(
            w.step(at(start, 17), left, MODE_IN_COMMUNICATION),
            Act::Nothing
        );
        assert_eq!(
            w.step(at(start, 18), left, MODE_IN_COMMUNICATION),
            Act::Nothing
        );
        assert_eq!(
            w.step(at(start, 21), left, MODE_IN_COMMUNICATION),
            Act::Reset
        );
    }

    #[test]
    fn a_normal_round_starts_the_count_again() {
        let start = Instant::now();
        let mut w = Watcher::default();
        let free = Some(start);
        assert_eq!(
            w.step(at(start, 10), free, MODE_IN_COMMUNICATION),
            Act::Nothing
        );
        assert_eq!(w.step(at(start, 13), free, MODE_NORMAL), Act::Nothing);
        assert_eq!(
            w.step(at(start, 16), free, MODE_IN_COMMUNICATION),
            Act::Nothing
        );
        assert_eq!(
            w.step(at(start, 19), free, MODE_IN_COMMUNICATION),
            Act::Reset
        );
    }

    #[test]
    fn it_stops_when_discord_keeps_taking_call_mode_back() {
        let start = Instant::now();
        let mut w = Watcher::default();
        let free = Some(start);
        let mut resets = 0;
        let mut s = 10;
        loop {
            match w.step(at(start, s), free, MODE_IN_COMMUNICATION) {
                Act::Reset => resets += 1,
                Act::GiveUp => break,
                Act::Nothing => {}
            }
            s += 3;
            assert!(s < 200, "never gave up");
        }
        assert_eq!(resets, MAX_RESETS);
        assert!(w.gave_up());
        assert_eq!(
            w.step(at(start, s + 3), free, MODE_IN_COMMUNICATION),
            Act::Nothing
        );
    }

    #[test]
    fn resets_far_apart_go_on_for_good() {
        let start = Instant::now();
        let mut w = Watcher::default();
        let free = Some(start);
        for n in 0..20u64 {
            let s = 10 + n * 60;
            assert_eq!(
                w.step(at(start, s), free, MODE_IN_COMMUNICATION),
                Act::Nothing
            );
            assert_eq!(
                w.step(at(start, s + 3), free, MODE_IN_COMMUNICATION),
                Act::Reset
            );
            assert_eq!(w.step(at(start, s + 6), free, MODE_NORMAL), Act::Nothing);
        }
    }
}
