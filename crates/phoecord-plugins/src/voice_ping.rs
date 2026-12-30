//! VoicePing (Vencord's idea of showing call members' pings, for what can be known here): your own
//! ping to the voice server, with a graph and a warning when it is bad.
//!
//! The switch and the settings only: the measuring and the drawing are the loader's
//! (`phoecord-loader`'s `voice_ping`), which reads `config.toml` itself. Other people's pings are
//! not shown, as the voice server does not tell a client about them. Windows only.

use phoecord_core::{Event, EventKind, Host, Manifest, Plugin, Verdict};

const PLUGIN_ID: &str = "voice_ping";

pub struct VoicePing {
    manifest: Manifest,
}

impl VoicePing {
    pub fn new() -> VoicePing {
        let mut m = Manifest::new(
            PLUGIN_ID,
            "VoicePing",
            env!("CARGO_PKG_VERSION"),
            "Your ping to the voice server, with a graph and a warning when it is bad",
        );
        m.layers = vec![phoecord_core::Layer::Ui];
        VoicePing { manifest: m }
    }
}

impl Default for VoicePing {
    fn default() -> VoicePing {
        VoicePing::new()
    }
}

impl Plugin for VoicePing {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// The loader measures and draws; nothing in the traffic changes.
    fn wants(&self, _: &EventKind) -> bool {
        false
    }

    fn on_event(&self, _: &mut dyn Host, _: Event<'_>) -> Verdict {
        Verdict::Pass
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_a_switch_only() {
        let p = VoicePing::new();
        assert_eq!(p.manifest().id, PLUGIN_ID);
        assert!(!p.wants(&EventKind::Dispatch { name: "READY" }));
    }
}
