# Discord's own bugs

Where PhoeCord works around a bug of Discord itself, or answers users about one. Each workaround in the code carries a `// DISCORD-BUG:` comment with the same text, so it can be found and removed once Discord fixes the bug. A row that names only a FAQ answer has no code: the answer goes when the bug does.

| Workaround | Code | Discord's bug | How to see it is fixed |
|:---|:---|:---|:---|
| FAQ: start Discord with `INTEL_DEBUG=noccs` | `site/src/lib/faq.ts`, `green-stream` | On Linux with Intel Xe2 graphics and later, Mesa keeps Go Live frames compressed and Discord reads them as uncompressed buffers: streams are green or striped | A stream watched on such a PC without the variable looks right |
| FAQ: remove the replaced emoji font | `site/src/lib/faq.ts`, `blank-emoji` | Phoenix on Windows draws only layered (COLR) colour glyphs; an emoji font with picture glyphs, put in place of Segoe UI Emoji, gives blank emoji | With such a font installed, emoji show in Phoenix |
| FAQ: start Discord with `env -u WAYLAND_DISPLAY` | `site/src/lib/faq.ts`, `unknown-dock-icon` | On GNOME Wayland Discord hides its window without closing it, and the dock lists it as "Unknown" | On GNOME Wayland, without the workaround, the dock shows no "Unknown" entry beside Discord |
| RichPresenceBridge | `crates/phoecord-plugins/src/rich_presence_bridge.rs`, `crates/phoecord-loader/src/rpc_endpoint.rs` | The native client serves the local RPC endpoint (`discord-ipc-N`) and accepts apps, but the activity an app sets with `SET_ACTIVITY` does not show on the profile | With the plugin off, a game or app with Rich Presence shows its activity on your profile |
| A minimized start shows no empty window frame (Windows) | `crates/phoecord-loader/src/hooks/start_minimized.rs` | Started with `--start-minimized`, the client sets the display affinity of its hidden window to `WDA_NONE`, which it already is; Windows then draws the hidden window's empty, see-through frame on the desktop until the window is shown once | Start a new build without PhoeCord with `--start-minimized` on Windows 11: no frame on the desktop |
Each row is a workaround for a bug of Discord itself. The code carries a `// DISCORD-BUG:` comment at the workaround. When Discord fixes the bug, the workaround and its row go.

| Workaround | Code | Discord's bug | How to see it is fixed |
|:---|:---|:---|:---|
| FAQ: start Discord with `INTEL_DEBUG=noccs` | `site/src/lib/faq.ts`, `green-stream` | On Linux with Intel Xe2 graphics and later, Mesa keeps Go Live frames compressed and Discord reads them as uncompressed buffers: streams are green or striped | A stream watched on such a PC without the variable looks right |
| FAQ: remove the replaced emoji font | `site/src/lib/faq.ts`, `blank-emoji` | Phoenix on Windows draws only layered (COLR) colour glyphs; an emoji font with picture glyphs, put in place of Segoe UI Emoji, gives blank emoji | With such a font installed, emoji show in Phoenix |
| FAQ: start Discord with `env -u WAYLAND_DISPLAY` | `site/src/lib/faq.ts`, `unknown-dock-icon` | On GNOME Wayland Discord hides its window without closing it, and the dock lists it as "Unknown" | On GNOME Wayland, without the workaround, the dock shows no "Unknown" entry beside Discord |
| RichPresenceBridge | `crates/phoecord-plugins/src/rich_presence_bridge.rs`, `crates/phoecord-loader/src/rpc_endpoint.rs` | The native client serves the local RPC endpoint (`discord-ipc-N`) and accepts apps, but the activity an app sets with `SET_ACTIVITY` does not show on the profile | With the plugin off, a game or app with Rich Presence shows its activity on your profile |
| Push-to-talk on a mouse button in the fullscreen stream viewer (`ptt_mouse`, Windows) | `crates/phoecord-loader/src/hooks/ptt_mouse.rs`, `crates/phoecord-sigs/src/locate/global_key.rs` | With a Discord window in front, the client drops a mouse button press heard by its OS-wide listener and leaves it to the listener inside the window, which only the account panel has. The fullscreen stream viewer does not draw that panel, so a mouse button bound to push-to-talk does nothing there until the window loses the focus. Keyboard keys work, they have a window-wide listener. | Start Discord with `PHOECORD_SKIP=ptt_mouse`, open a stream in fullscreen and hold the mouse button bound to push-to-talk: if you are heard (the ring around your avatar lights up), Discord fixed it. |
# Workarounds for Discord's own bugs

Each row is code PhoeCord carries only because Discord itself does something wrong. When Discord fixes it, the workaround goes. In the code each one has a `// DISCORD-BUG:` comment.

| Workaround | Code | Discord's bug | How to see it is fixed |
|:---|:---|:---|:---|
| HideMedia's stickers: a local update is taken whole | `crates/phoecord-loader/src/hooks/message_whole.rs`, `crates/phoecord-plugins/src/hide_media.rs` (`WHOLE_MARK`) | Phoenix applies only some fields of a `MESSAGE_UPDATE` to a message that was never edited; `sticker_items` is not one of them, so a sticker already drawn cannot be hidden or shown again | Switch the hook off (no `message update parse` target), hide the media of a never edited message with a sticker: if the sticker goes at once, the hook can go |
