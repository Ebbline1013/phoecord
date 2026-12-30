# Discord's own bugs

Where PhoeCord works around a bug of Discord itself, or answers users about one. Each workaround in the code carries a `// DISCORD-BUG:` comment with the same text, so it can be found and removed once Discord fixes the bug. A row that names only a FAQ answer has no code: the answer goes when the bug does.

| Workaround | Code | Discord's bug | How to see it is fixed |
|:---|:---|:---|:---|
| FAQ: start Discord with `INTEL_DEBUG=noccs` | `site/src/lib/faq.ts`, `green-stream` | On Linux with Intel Xe2 graphics and later, Mesa keeps Go Live frames compressed and Discord reads them as uncompressed buffers: streams are green or striped | A stream watched on such a PC without the variable looks right |
| FAQ: remove the replaced emoji font | `site/src/lib/faq.ts`, `blank-emoji` | Phoenix on Windows draws only layered (COLR) colour glyphs; an emoji font with picture glyphs, put in place of Segoe UI Emoji, gives blank emoji | With such a font installed, emoji show in Phoenix |
| FAQ: start Discord with `env -u WAYLAND_DISPLAY` | `site/src/lib/faq.ts`, `unknown-dock-icon` | On GNOME Wayland Discord hides its window without closing it, and the dock lists it as "Unknown" | On GNOME Wayland, without the workaround, the dock shows no "Unknown" entry beside Discord |
| RichPresenceBridge | `crates/phoecord-plugins/src/rich_presence_bridge.rs`, `crates/phoecord-loader/src/rpc_endpoint.rs` | The native client serves the local RPC endpoint (`discord-ipc-N`) and accepts apps, but the activity an app sets with `SET_ACTIVITY` does not show on the profile | With the plugin off, a game or app with Rich Presence shows its activity on your profile |
# Discord's own bugs that PhoeCord works around

Each row is a workaround for something Discord itself does wrong. The code carries a
`// DISCORD-BUG:` comment at the workaround. Once Discord fixes its side (the last column says how
to see that), the workaround and its row go.

| Workaround | Code | Discord's bug | How to see it is fixed |
|:---|:---|:---|:---|
| A minimized start shows no empty window frame (Windows) | `crates/phoecord-loader/src/hooks/start_minimized.rs` | Started with `--start-minimized`, the client sets the display affinity of its hidden window to `WDA_NONE`, which it already is; Windows then draws the hidden window's empty, see-through frame on the desktop until the window is shown once | Start a new build without PhoeCord with `--start-minimized` on Windows 11: no frame on the desktop |
