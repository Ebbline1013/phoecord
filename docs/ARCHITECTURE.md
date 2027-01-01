# PhoeCord architecture

How PhoeCord is built, why it is built this way, and what breaks when Discord ships an update.

Checked against code: 2026-12-25, 1.5.11; what 1.6.0 changed, 1.6.0; the languages and the self-updating themes, 2026-12-28, 1.6.12; the fork removals, the fingerprint lock and the update source, 2027-01-01, 1.7.0. This fork then removed the plugin system, the MITM proxy, Electron Discord support, the Android version, the iPhone relay, the bypass/Flow service and safe mode, keeping themes and Quick CSS, PhoeCord's settings page, the Japanese localization, Phoenix fetch/update/launch and the installer; the sections below describe what remains.

---

## The core problem

Vencord patches the JavaScript of Discord's web client: the code arrives as text, so it can be found with a regex and rewritten. Project Phoenix is a native Rust + GPUI binary. It has:

- no JavaScript and no source to patch;
- **no stable ABI**: struct layout, symbol names, inlining and function order change from build to build, and symbols are stripped;
- frequent updates, so anything tied to addresses lives until the next patch.

PhoeCord targets **Discord Phoenix only** (Windows, Linux, macOS with Apple Silicon). It
does not support Discord's Electron client, Android or iPhone, and it never sits in the
client's traffic: there is no proxy and no local certificate authority.

So the whole of PhoeCord is one on-screen layer inside the Phoenix process:

| Layer | What it touches | Depends on | Breaks on a Discord update |
|:---|:---|:---|:---|
| **Theme** | GPUI palette, fonts, spacing | The client's theme structure | Rarely |
| **UI** | The client's own code: settings tab, theme and Quick CSS pages | One specific binary build | On every large update; fixed by updating signatures |

---

## Crates

```text
   phoecord-cli ──► phoecord-installer ──► phoecord-core, phoecord-transport (config)
   phoecord-installer-gui (the window) ──► phoecord-installer, phoecord-core
   phoecord-loader (cdylib, inside Discord Phoenix) ──► phoecord-core, phoecord-sigs,
        phoecord-transport (config only), phoecord-i18n
   phoecord-sigs ──► (nothing of ours: structural locators over a client image)
```

| Crate | Responsibility | Must not |
|:---|:---|:---|
| `phoecord-core` | The small shared pieces every other crate needs (atomic file replace, portable folders, profiles, stall and verbose markers) | Do I/O or async, depend on our other crates |
| `phoecord-loader` | Hooks, theme engine, Quick CSS, PhoeCord's settings pages inside Phoenix | Touch the client's traffic |
| `phoecord-sigs` | Structural locators for hook targets and layouts | Depend on the loader |
| `phoecord-installer` | Phoenix discovery/fetch, loader install/remove, updates, uninstall cleanup | Act without an explicit user action |
| `phoecord-installer-gui` | The installer/settings window | Hold install logic of its own |
| `phoecord-cli` | `phoecord …` commands | Hold logic that is not in a library |
| `phoecord-i18n` | The Fluent bundle (`main.ftl` per language) | — |
| `phoecord-transport` | Config and the settings save path shared by the loader and the window | Know about sockets or Discord's protocol |

---

## UI layer: the loader

### Getting into the process (Windows)

**DLL sideloading.** Windows looks for DLLs in the application folder first. `phoecord-loader` is built as `version.dll` (or `winhttp.dll`, chosen from Phoenix's import table) and placed next to the client exe.

1. `DllMain(DLL_PROCESS_ATTACH)`: nothing heavy (loader lock). Load the real `version.dll` from `System32` by full path and start a worker thread.
2. All exports (`GetFileVersionInfoW` and so on) forward to the system DLL.
3. Worker thread: check the client version → load the signature set → install hooks.
4. Discord's updater puts a new version into a new `app-x.y.z` folder → `ensure_loader` copies the DLL there on the next `phoecord launch` or autostart (see "Installer and releases", loader step).

macOS (Apple Silicon) is reached with `DYLD_INSERT_LIBRARIES` into a re-signed copy of Phoenix (below, P.89); Linux Phoenix is reached with `LD_PRELOAD` (below).

**Phoenix is different (2.1.7): launcher injection, not sideload.** the injection in `crates/phoecord-loader/src/inject.rs` (there is no `phoecord dev inject` command; `dev` only has `inspect-pe`): `CreateProcess` suspended, `QueueUserAPC` to call `LoadLibraryW` on PhoeCord's DLL on the target's own main thread, then `ResumeThread`. Confirmed live on a real Phoenix process with PhoeCord's own loader (not a third party): `version.dll` stays the real one from `system32`; the payload is mapped by an ordinary `LoadLibraryW`, `DllMain` and the worker ran, detected the build and degraded cleanly (no signature table for it yet), no crash. A third-party tool already on the owner's machine had shown the same method working, in 858 ms, before this. `phoecord launch --channel phoenix` uses the same injection on every launch (2.2.8), with the loader DLL found next to `phoecord` (`version.dll`, `loader::default_source`); without it, Phoenix starts plainly, without PhoeCord.

**Early-access Phoenix inside ordinary Stable Discord (2026-12-11): launcher injection, not sideload.** Discord's early access (User Settings → Phoenix → Switch to Phoenix) installs Phoenix as `%LOCALAPPDATA%\Discord\phoenix-<version>\Discord.exe` beside the Electron `app-<version>` folders (data in `Discord\phoenix`), and Discord's own launcher starts it when `launcher_settings.toml` says `distribution = "phoenix"`. A `version.dll` beside that exe is never loaded (live check, 2026-12-11: Phoenix resolved `C:\Windows\SYSTEM32\version.dll`; an earlier 0.10.x build tried it), so PhoeCord gets in only through `phoecord launch --channel phoenix`, which starts the newest `phoenix-*\Discord.exe` in place with its own data (never downloading or placing anything in Discord's folder) and always injects the loader (`phoenix::dlls_to_inject`). Users open it with the "Discord Phoenix (PhoeCord)" shortcut (`early_access::ensure_shortcuts`: made by `setup` and `launch`; a second one, "Discord Phoenix (PhoeCord, other install)", only when PhoeCord's own install exists too). A launch through PhoeCord whose `launcher_settings.toml` says `distribution = "phoenix"` starts the early-access Phoenix. After Discord updates Phoenix the shortcut just starts the newer folder; a build that does not pass `phoecord check` starts gate-only. `uninstall` still removes a `version.dll` and `phoecord-loader.txt` an older build placed in the `phoenix-*` folders, and cleans up old plugin data. PhoeCord's own Phoenix install (`DiscordPhoenix\app`) keeps its way (`launch --client <DIR>`).

### Getting into the process (Linux, 3.4.3)

`phoecord launch --channel phoenix` starts Phoenix (`bin/discord-phoenix`, or Discord's `Discord` script that runs it) with `LD_PRELOAD=libphoecord_loader.so` (beside `phoecord`, in its `loader` folder or in `/usr/lib/phoecord-installer`, `loader::default_source`) and the same `PHOECORD_*` variables as on Windows (`crates/phoecord-cli/src/linux_launch.rs`). Linux Phoenix has no access screen, so there is no gate-only start and no access-gate hook; the build is read from its `phoenix-x.y.z` folder. Before the start, the structural locators run on the ELF file when its build has no cached result (`linux::locate`, `locators.json` in the data folder), as `warm_structural` does on Windows.

1. **Constructor** (`linux/entry.rs`, an `.init_array` entry): runs before the client's `main`, single-threaded, like `DllMain` in an injected Phoenix. `LD_PRELOAD` is inherited by every program the client starts, so it acts only in an executable named exactly `discord-phoenix` without `--type=` (not Phoenix's own crash handler) (`linux/start.rs`) and returns at once anywhere else. It starts the worker thread and does not log; there is no separate early-hook step on Linux.
2. **Worker**: reads its own image (`/proc/self/exe`, `/proc/self/maps`, the program headers through `process_vm_readv`), identifies the build (its `phoenix-x.y.z` folder and the SHA-256 of its code segment in the file), takes the structural targets from the cache or runs them, and logs them to `loader.log` in PhoeCord's data folder.
3. **Hooks**: the engine is `hook.rs` on both systems. On Linux the detour is PhoeCord's own (`linux/detour.rs`; `retour` does not build for x86-64 Linux): the prologue is relocated by iced's block encoder into a page mapped within ±2 GB, the target gets a 5-byte `jmp`; the other threads are held by a real-time signal whose handler parks each one and records its `rip` (`linux/suspend.rs`). Nothing in that window allocates.
4. **3.4.4 (1.0.0)**: every detour of the Windows loader reads Win64 registers and the Windows build's layouts, so on Linux a located target is hooked only through a System V entry written for it (`early::sysv_entry` for the early hooks; the worker's steps shared with Windows in `worker.rs` for the rest). Hooked on Linux: the theme (palette, element rules and Quick CSS), the background picture and PhoeCord's settings section and pages — the same on-screen layer as on Windows, minus the parts whose locators or entries have no Linux form yet. A target that cannot be hooked leaves the client untouched, which is also what any failure leads to.

### Phoenix on macOS (P.89: the loader)

`phoecord launch --channel phoenix` starts Discord's own early-access Phoenix (`~/Library/Application Support/discord/phoenix-<version>/Discord.app`, found by P.92) through LaunchServices; since P.89 (#884) it starts PhoeCord's re-signed copy of it (`phoecord_installer::mac_copy`, `<data>/phoenix-macos/Discord.app`, ad hoc, no hardened runtime). The client is then its own responsible process for TCC, which keeps Discord's folder and `libdiscord` its own; `-W` makes `open` return only when that Phoenix quits. Discord's own bundle keeps the hardened runtime, which ignores `DYLD_INSERT_LIBRARIES`, so the loader (`libphoecord_loader.dylib`, `crates/phoecord-loader/src/macos/`, found in PhoeCord.app's `Contents/Frameworks`) goes only into the copy, and its loader variables are also baked into the copy's `LSEnvironment`, so Phoenix's own restart (Cmd+R) keeps PhoeCord. On Apple Silicon the UI layer runs for the hooks whose locators are found on arm64 (PhoeCord's settings page, themes and Quick CSS); the others stay off. The loader patches the access gate and `client_access::enforced` as on Windows (`[phoenix] access_gate = false` leaves them).

### Finding functions

On Phoenix 2.0.x the hook targets and layouts are found structurally, from the code flow (`crates/phoecord-sigs`), with no table per build ([RUNBOOK](RUNBOOK.md) §5). The byte signatures below are the older way.

**AOB signatures** (`crates/phoecord-loader/src/aob.rs`): a byte mask with `??` for addresses and offsets. A signature counts as found only if the match is **unique**.

```toml
# signatures/phoenix.toml (public, compiled in)
[build."0.0.123"]              # version from exe resources + .text hash
theme_palette   = { aob = "48 8D 0D ?? ?? ?? ?? E8 ?? ?? ?? ?? 48 8B D8", rip = 3 }
settings_tabs   = { aob = "...", rip = 3 }
message_render  = { aob = "..." }
```

Process: Ghidra/IDA + the open GPUI (Zed) sources → find the function → make the signature robust (anchor on strings and on calls into GPUI crates, not on Discord's inlined code) → test on a `.text` dump of two adjacent builds. Signatures live apart from the code and update without rebuilding the loader.

**Where tables come from (2.2.10, ruling 2026-11-27).** The tables are public: `signatures/phoenix.toml` is compiled into the loader and `phoecord` (`signatures::BUILTIN`) and reaches users with PhoeCord's signed updates. `%LOCALAPPDATA%\PhoeCord\signatures` is read on top: a table there replaces the compiled-in one of the same build key (a hot-fix, `phoecord signatures install`). The loader, `phoecord check` and the Phoenix launch choice all read them through `SignatureSet::load_with_builtin`.

### Surviving a new Discord build (2.4.30)

What broke from 0.1.0.2498 to Discord 2.0.x, and the second route each chain got, so one lost anchor costs one locator, not a subtree:

| Chain | What broke | Second route |
|:---|:---|:---|
| GPUI builders → layouts, styles, modal, overlay, clickable, folder grid | the tester sign-in button is gone | the Phoenix sign-in button; `on_click` told by its `Rc` handler store; the call after `ActionRow` followed through a jump |
| `mana_html::…` type names (text fields, modal) | the crate is renamed `leyline` | `fields::renamed` tries every known name |
| `App::notify` | no argument reshuffle | its two `u32` arguments spilled side by side |
| handler `Ok` word | a 51/32 vote | the gateway sender's own `Ok` tag settles it |
| settings label, visibility guard | a second `PHOENIX` loader; the guard past a flag test | packed name and id; the sidebar's callees scanned deeper |
| forward switch, emoji check | inlined | the inlined check is matched in place |
| quick reactions | no longer under the chat list | the default reactions' `&str` table |
| message menu, GIF picker | more loaders of the anchor | every loader tried, the one that decodes kept; a second string |
| view renders (`*_render`) | one AOB per view, per build | `views::view_render`: the type name, the closures the code naming it builds, the one whose `call_mut` borrows the entity (two GPUI `app.rs` panics) and hands its long call's output slot to an `into_any_element`; the loader takes it before the table (17 of 20 on 2.0.x; the rest fall back) |
| relationship tallies → pending counts, Home count and badge | Canary 2.0.102037 memoizes each tally in a small wrapper | the tally one call further, through the wrapper |
| `Window::present`, `Window::refresh` | present sets its cell to a flag; `set_dirty(&self)` takes the invalidator's field; the draw sits in a step of its own | the cell set from a register; the field's address (`WindowRefresh::by_ref`, the loader passes it); the draw one call further |
| settings sidebar list | the list method moved to vtable slot `0xc8` | a nearer slot where no far one matches |
| user menu rows pass, DM row menu | the wrapper and the DM builder are inlined into one large caller | the pass among the calls after the builder; `dm_menu_inline`, whose DM channel the loader reads behind the fifth argument |

**Single points of failure left.** Each of these still rests on one anchor: the access gate (`desktop_access_gate_blocked`, from Canary 2.0.101917 `access gate shown blocked`, the reference mod shape; gate-only depends on it), `client_state` (`ClientStateguild_versions`), `ManaTheme`'s type name, the settings section (`account-loading`, which 2.0.101081 already lacks), the message header (`header-app-tag` template), the member row (`member-{}-{}`), and the DM row (`dm-name-bounds`). The AOB tables of `signatures/phoenix.toml` cover 0.1.0 builds only; the loader's per-build layout tables (`switch`, `settings_page`, `view_layout` and others) are used where one exists for the build. When the structural locators miss, the launcher starts the build **gate-only** (`[phoenix] gate_only = "auto"`): the access gate alone, so a new Discord build always opens. The build watch (`.github/workflows/discord-watch.yml`, twice an hour) runs `phoecord sigs` on Discord's newest build of each channel (Windows, Linux, macOS arm64) and opens an issue with the misses.

### Hooks and themes

- **Hooks**: inline detours (`retour` or our own trampoline), installed with threads suspended, removed on unload.
- **Themes**: GPUI draws from a palette (`Hsla` colours in the theme struct). A hook on fetching the active theme replaces palette values from the user's `theme.toml`. The client's theme type is `ManaTheme` (2.3.1, `hooks::mana_theme`).
- **Settings tab**: a hook on the user settings section render adds PhoeCord's page under the developer page, as text and the client's own switch rows with PhoeCord's click; since 2.3.24 PhoeCord also has a section of its own in the settings sidebar (`hooks::settings_sidebar`, pages laid out by `hooks::settings_host`). Settings are read from `config.toml` and saved by writing it directly; old `[plugins.*]` tables are stripped on migration.
- **Where UI hooks attach**: the theme palette fetch, the settings section/sidebar renders, and the container layout and paint paths the element rules and the element ID recorder share (below). Nothing hooks menus, message rows or the client's traffic: themes, Quick CSS and PhoeCord's own pages are the whole on-screen layer.
- **Shipped themes update themselves (1.0.5).** At start the loader (`ui::themes::refresh`) overwrites a shipped theme file (Default, High Contrast, Light, Midnight, the four Catppuccins, ClearVision, system24, Cyberpunk, Modern Glass, Modern Glass Light, Dark Matter, Discord+, NotAnotherAnimeTheme) with PhoeCord's new text when the user has not edited it (it equals what PhoeCord last wrote, kept in a record next to the files), the active file too while it is still a copy of it; an edited file is kept and `loader.log` says so once.
- **Element IDs for CSS themes (a hook put in and taken out at run time).** Phoenix has no DOM, so a CSS theme's element rules need the IDs Phoenix lays its containers out with. While `phoecord theme elements on` holds, `hooks::element_ids` detours GPUI's container layout (`locate::elements`) and counts, for each container with a named ID, its path: the names on the window's element ID stack from the root down, `div` for a container without one. For each path it also keeps the place among the parent's children, the base style Discord gave it and, on Windows, its bounds (a second detour on `layout_bounds`, `phoecord theme elements tree`). It only reads; a panic turns it off for the run. The hook goes in and comes out while Discord runs, with the other threads held (`hook::HookSet`), and passes every argument place on as it came (naked stubs on Win64, eight integer and eight float registers on System V and arm64). The CLI and the loader talk through two JSON files in PhoeCord's data folder (`element-ids-control.json`, `element-ids.json`), not the pipe, which an in-process launch does not have.
- **Element rules (CSS for Phoenix's elements, hooks put in and taken out with the theme).** A theme's `[elements]` CSS (`theme::elements`, the reference mod reader; `docs/element-rules.md`) is applied by `hooks::element_rules`, the reference mod engine: the recorder's container layout detour, shared and in while either needs it, writes each matching rule into the `Div`'s base or hover `StyleRefinement` box as its layout begins, before Discord reads it (never after prepaint), and adds `::before`/`::after` as children of their own built with the client's element builders; `Svg`'s layout and the layout request take `svg` and `node` rules; `Window::paint_glyph`/`paint_image`/`paint_svg`/`paint_quad` get a changed copy of their colour, corners or quad for `::text`/`::image`/`::icon`/`::box`. The locators are `locate::elements::element_rules` and `locate::paint` (the reference mod's, `Targets::element_rules`). Each theme load publishes the rules with a generation number the hooks check on Discord's UI thread, and puts in only the hooks they need. `@font-face` files go to `TextSystem::add_fonts` on the UI thread and Discord's families are mapped in a `resolve_font` detour. Any failure turns element rules off for the run; the palette is untouched.

### Degradation

| What happened | What PhoeCord does |
|:---|:---|
| Unknown client build | The UI layer stays off (gate-only where the access gate is found), a notice says so |
| A signature is missing or ambiguous | Only the feature that depends on it is disabled |
| A panic in a hook | The hook is removed, the error is logged; the client keeps running |

Which entry points and UI features run is decided in one place, `phoecord_loader::plan`, from the locator results.

---

## Installer and releases

- **GUI toolkit: [egui](https://github.com/emilk/egui) (`eframe`).** Pure Rust, one small static binary, mature on Windows, macOS and Linux, no runtime to install. GPUI was considered for practice before Phase 2, but it is heavier and its API still moves; GPUI knowledge comes from the research stage (1.6) instead. The GUI is a thin layer over `phoecord-installer`, so the toolkit can change later without touching install logic. Cyrillic needs an embedded font with Cyrillic glyphs (egui's default font has none). Look: a dark red theme, tabs and motion (egui's `animate_*` helpers with custom easing); the first screen is the terms of use, which must be accepted before anything is installed.
- **Install log and rollback.** Every change outside plain files goes through the `System` trait; each step is appended to `install.log` only after it succeeds, and uninstall undoes the log newest-first, so it never removes what PhoeCord did not create.
- **Loader step (Windows).** Phoenix gets the loader injected at launch (`phoecord launch --channel phoenix`, above), so nothing is copied next to the client: `launch` looks for the loader DLL beside `phoecord`, then in its `loader` folder (`loader::default_source`), and Phoenix starts without PhoeCord when neither is there. (There is no `setup --loader` option any more.) A `version.dll` an older PhoeCord copied into a client folder is still tracked by content (SHA-256 in `install.log`) and removed by `uninstall` while it still holds the bytes PhoeCord wrote; a file whose hash PhoeCord did not record is foreign and is never overwritten or removed.
- **Packages per OS (2.4.5, rulings Q1–Q3).** One installer per OS, built by `.github/workflows/package.yml` from `crates/phoecord-installer-gui/Cargo.toml`: Windows gets the NSIS setup `.exe` only (per-user, no administrator prompt; the WiX `.msi` was dropped), macOS `PhoeCord.app` in a `.dmg` (arm64 only since 0.10.1; Intel Macs build from source), Linux a `.deb` (cargo-packager, x86_64 and aarch64) and an `.rpm` (cargo-generate-rpm, x86_64), built on Ubuntu 22.04 for its older glibc and test-installed in CI on Ubuntu and in a Fedora container; AppImage and Flatpak builds sit beside them (`packaging/appimage/`, `packaging/flatpak/`). Every package carries both binaries side by side, the window (`phoecord-installer`) and `phoecord`, and the licence and terms texts — `LICENSE`, `NOTICE`, `LICENSES/` and all three of `docs/TERMS.md`, `docs/TERMS.ru.md`, `docs/TERMS.ja.md` (the window embeds the same three and shows the one for the chosen language before anything is installed). The Windows setup also carries the loader, in `loader\version.dll`: never next to `phoecord.exe`, where the DLL search order would load it into PhoeCord's own programs; `loader::default_source` looks next to the binary first (the release `.zip`, a build from source), then in `loader\`. The Linux packages carry the loader (`libphoecord_loader.so`, 3.4.3–3.4.5) and `PhoeCord.app` has it in `Contents/Frameworks` (Apple Silicon, P.89).
- **The Windows setup is PhoeCord's own NSIS template** (`crates/phoecord-installer-gui/assets/installer/nsis/installer.nsi`, a marked copy of cargo-packager's, MIT). Before it copies files it runs `phoecord stop` and then ends any `phoecord.exe` still running, because a running binary is locked (Q7). Removing PhoeCord in Windows' Installed apps runs `phoecord uninstall` first, so the autostart, shortcuts and loader copies go too (Q6); the reinstall page passes `/UPDATE` to the old uninstaller, which then keeps them. On macOS and Linux the OS has no such hook: press Uninstall in the window (or run `phoecord uninstall`) before removing the app or the package.
- **Automatic updates (2.4.5, rulings Q4, Q5, Q7; `phoecord-installer::update`).** `[update] auto` in `config.toml` (default on), a switch in Settings; `phoecord upgrade` checks at once.
  - **When.** At most once an hour (`CHECK_EVERY`): in the background of the window, and a few seconds after `phoecord launch` started the client, so Discord's start is never held.
  - **What.** This repository's GitHub release list; the newest release that is not a draft, not a prerelease and has no `-` in its tag. If it is newer, the file for this kind of install (setup `.exe`, `.dmg`, `.deb` or `.rpm`), `SHA256SUMS` and its minisign signature go to `<data>/updates/`.
  - **Trust.** The signature must verify with one of the public keys compiled in (`crates/phoecord-installer/update-key-2.pub`, used since 1.0.0, or `update-key.pub`, used up to 0.10.4) and carry the trusted comment `phoecord <version>` of that release; a missing or bad signature or any hash mismatch is refused, the reason kept in `updates/state.json` and shown in Settings. A compromised GitHub account or release cannot ship an update; `release.yml` leaves a draft, so nobody sees a half-uploaded or unsigned release.
  - **Install.** At the next start of the window (only while no Discord runs; the "Update now" button installs at once), before `phoecord launch` starts the client if none runs, or in the background once Discord is closed. Windows runs the setup silently (`/S`, `/R`, `/LAUNCHCLIENT` with `phoecord resume-launch`), macOS swaps the `.app` from the `.dmg`, Linux runs `pkexec dpkg -i` / `pkexec rpm -U` from the window only. CLI archives and builds from source are only told that a release is out.
  - **Reading the client ahead (Windows).** The first start of a Discord build by a PhoeCord release searches the client's exe for the hook targets. `phoecord warm-client` does that before (idle priority, at most two threads, one search at a time): after a setup, for a downloaded update (its verified setup, started with `/WARMCLIENT`, runs its own `phoecord.exe` from the temporary folder and installs nothing), and for a build that Discord or PhoeCord downloaded. Results of both releases stand side by side in `locators.json`. An entry one release cannot read goes back into the file unchanged. A start that comes meanwhile waits for the search (at most 40 s) and lets it use every core. On battery, behind a full-screen program or with less than 2 GB of free memory `warm-client` starts no search and exits with 75: the loader asks again every minute, an update at its next check; a search that fails is started three times at most.
  - **Telling the user.** The window says once what changed; when it skips a download because a Discord is open it says that too, and a download that waits has "Update now" in the sidebar and in Settings (#1630); the window and Settings show the same state.
- **Discord Phoenix builds (2.4.22 b, 2.4.31).** The user follows a release, Stable or Canary, and PhoeCord takes its newest build from Discord's own manifest (`discord.com/api/updates/distributions/phoenix/manifests/latest`, `phoenix_release`, `discord_build::latest`): the app's Install tab when it is open, `phoecord phoenix install`, and on Windows `phoecord launch` in the background (`phoecord phoenix-update`) when Phoenix is PhoeCord's own install. A package is accepted only from Discord's download hosts, with a SHA-256 and a size up to 1 GiB; it is downloaded in 4 MB ranges into `<data>/discord/`, hashed before anything is unpacked, unpacked with every path checked, and installed beside the current build. The launch starts the newest build that passes the check, else an older one that did, else the newest gate-only (`phoenix_release::pick`). Nothing downloaded is run or changed. `signatures/discord.json` (`phoecord_loader::supported`, compiled in) is what 2.4.22 b had before: it still names 0.1.0.2498, and only the loader's one log line about a differing build reads it. On macOS `[phoenix] no_expiry` (off by default) keeps a build running after Discord's 14 days.
- **No paid code signing.** PhoeCord ships without a publisher certificate, like Vencord's installer (Vencord cites a cost of over 300 € a year); the Mac app is signed with PhoeCord's own certificate (`scripts/package/sign-macos.sh`). Users get a SmartScreen warning on first run; releases carry `SHA256SUMS` from reproducible CI builds and a README note on the warning. Because a `version.dll` next to the client is a pattern antivirus engines watch, the loader is submitted to Microsoft Defender's false-positive portal with each release.

## Fingerprint lock

Off by default (`[phoenix] fingerprint_lock`, `phoecord-core::biometric`). With it on, `phoecord launch` asks the OS to verify the person at the keyboard before Phoenix is started: Windows Hello on Windows, Touch ID (with the Mac's password behind it) on macOS. The OS decides what counts (a PIN or a face passes Windows Hello); there is no fingerprint-only mode, and no biometric data reaches PhoeCord, only whether the person verified. The switch is on PhoeCord's settings page inside Discord, and turning it on or off asks once there; where no verification is available (Linux has no implementation yet) it cannot be turned on, so nobody is locked out by a reader PhoeCord cannot talk to. It guards PhoeCord's shortcut only: starting Phoenix directly, or editing `config.toml` by hand, still gets in, nothing is encrypted, and a backup never carries it. See [`SECURITY.md`](../SECURITY.md), "The fingerprint lock".

## Localization

The app ships in **English** first, with **Russian**, **Polish**, **Spanish**, **Turkish**, **Indonesian**, **Arabic** and **Japanese** complete beside it: every language carries every message. Docs and code comments stay English-only.

- Format: [Fluent](https://projectfluent.org/) (`fluent-bundle`), `.ftl` files per language (`en`, `ru`, `pl`, `es`, `tr`, `id`, `ar`, `ja`): `crates/phoecord-i18n/i18n/<lang>/main.ftl`, the one bundle.
- Language choice: `language` in `config.toml`, defaulting to the OS language, falling back to English for any missing key.
- What is translated: CLI output, installer GUI, notifications, the in-client settings tab. Log lines stay English.
- `scripts/check_i18n.py` (in CI) fails when any language is missing a key of `en`, carries a key `en` does not have, defines an id twice, or uses a different set of `{ $variables }`: there is no partial language.

---

## Security model

- PhoeCord never sits in Discord's traffic: no proxy, no local certificate authority, nothing added to the trust store.
- The loader loads the real system DLL only by full path from `System32`, so it never becomes a DLL hijacking point itself.
- No telemetry and no account. What PhoeCord contacts on its own:
  - **GitHub, for updates**: at most once an hour `api.github.com` (this fork's release list), then the release files. There is no mirror (`mirror_url` is `None`): phoecord.dev carries the upstream project's releases, and this fork must never offer an upstream build over itself; `[update] auto = false` turns it off (2.4.5, Q5).
  - **Discord, for Phoenix builds**: `discord.com/api/updates/…/manifests/latest`, when the app's Install tab shows Phoenix and, on Windows, at a launch of a Phoenix that PhoeCord installed; a newer build comes from Discord's download hosts (2.4.31).
  - **The site of a theme or an icon pack you installed**, for its updates and pictures.

  Each sees the user's IP address and nothing about the account.
