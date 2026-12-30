# Discord's own bugs we work around

Each workaround is marked in the code with a `// DISCORD-BUG:` comment that says what Discord does wrong and when to remove it. When Discord fixes one, the workaround goes: delete the code, its comment and its row here.

| Workaround | Code | Discord's bug | How to see it is fixed |
|:---|:---|:---|:---|
| RichPresenceBridge | `crates/phoecord-plugins/src/rich_presence_bridge.rs`, `crates/phoecord-loader/src/rpc_endpoint.rs` | The native client serves the local RPC endpoint (`discord-ipc-N`) and accepts apps, but the activity an app sets with `SET_ACTIVITY` does not show on the profile | With the plugin off, a game or app with Rich Presence shows its activity on your profile |
# Discord's own bugs

Where PhoeCord works around a bug of Discord itself, or answers users about one. Each workaround in the code carries a `// DISCORD-BUG:` comment with the same text, so it can be found and removed once Discord fixes the bug. A row that names only a FAQ answer has no code: the answer goes when the bug does.

| Workaround | Code | Discord's bug | How to see it is fixed |
|:---|:---|:---|:---|
| FAQ: start Discord with `INTEL_DEBUG=noccs` | `site/src/lib/faq.ts`, `green-stream` | On Linux with Intel Xe2 graphics and later, Mesa keeps Go Live frames compressed and Discord reads them as uncompressed buffers: streams are green or striped | A stream watched on such a PC without the variable looks right |
| FAQ: remove the replaced emoji font | `site/src/lib/faq.ts`, `blank-emoji` | Phoenix on Windows draws only layered (COLR) colour glyphs; an emoji font with picture glyphs, put in place of Segoe UI Emoji, gives blank emoji | With such a font installed, emoji show in Phoenix |
| FAQ: start Discord with `env -u WAYLAND_DISPLAY` | `site/src/lib/faq.ts`, `unknown-dock-icon` | On GNOME Wayland Discord hides its window without closing it, and the dock lists it as "Unknown" | On GNOME Wayland, without the workaround, the dock shows no "Unknown" entry beside Discord |
