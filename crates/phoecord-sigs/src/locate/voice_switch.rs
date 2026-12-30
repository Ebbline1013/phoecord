//! The client's "switch voice channel?" check, which VoiceChatDoubleClick answers no to (third-party
//! code, EUPL-1.2: see LICENSES/).
//!
//! From 2.0, a join while you are already in a call first asks a `(client, channel) -> bool`
//! function in `ops/voice_options.rs` that reads the `libdiscord.voice.channel_change_alert`
//! preference: `true` opens the confirmation (the join runs only after it is confirmed), `false`
//! joins at once. The same file has the settings sync codec, which loads the same key next to
//! `switch_channel_warning_enabled`; that one is left out. Builds before 2.0 never ask.

use crate::{
    Found,
    index::Index,
    locate::{stack_arity, voice_join::JOIN_VOICE_RUN_OP},
};

const CHANNEL_CHANGE_ALERT: &[u8] = b"libdiscord.voice.channel_change_alert";
/// Leaves out the preference's getter elsewhere, which loads the same key.
const VOICE_OPTIONS: &str = "ops/voice_options.rs";
/// Loaded by the settings sync codec in the same file, never by the check.
const SYNC_NAME: &[u8] = b"switch_channel_warning_enabled";
/// Argument words the loader's detour forwards, all in registers on every target.
pub const MAX_CHECK_ARGS: usize = 4;
/// Callers the check may have before it looks like a shared helper.
const MAX_CALLERS: usize = 4;

/// What [`switch_confirm`] found.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SwitchConfirm {
    /// The check's entry (an RVA once [`crate::targets::Targets`] has it).
    Check(usize),
    /// A build from before 2.0, whose joins never ask.
    BeforeJoinOps,
}

/// Locates the function deciding whether a voice channel switch asks first.
pub fn switch_confirm(ix: &Index<'_>) -> Found<SwitchConfirm> {
    if ix.literal(JOIN_VOICE_RUN_OP).is_empty() {
        return Ok(SwitchConfirm::BeforeJoinOps);
    }
    let codecs = ix.literal(SYNC_NAME);
    let check = ix
        .literal(CHANNEL_CHANGE_ALERT)
        .and(&ix.source(VOICE_OPTIONS))
        .filter(|func| codecs.iter().all(|codec| codec.start != func.start))
        .one("voice switch confirmation check")?;
    let callers = check.callers().len();
    if !(1..=MAX_CALLERS).contains(&callers) {
        return Err(format!(
            "voice switch check at {:#x} has {callers} callers, expected 1 to {MAX_CALLERS}",
            check.start
        ));
    }
    match stack_arity(ix, &check) {
        Some(arity) if arity > MAX_CHECK_ARGS => Err(format!(
            "voice switch check at {:#x} takes {arity} arguments, expected at most {MAX_CHECK_ARGS}",
            check.start
        )),
        _ => Ok(SwitchConfirm::Check(check.start)),
    }
}
