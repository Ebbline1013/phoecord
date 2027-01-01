// FAQ copy in English, Russian and Turkish: a change goes into all three (content.test.ts checks). Facts come from README.md, docs/TERMS.md, SECURITY.md and docs/RUNBOOK.md;
// when those change, update the answers here. Shown on /guides; what a guide or the wiki explains in full
// gets a line or two and a link. Inline formatting: `code`, **bold**, [text](url).
import type { Lang } from "../i18n";
import { CANARY, CANARY_FILES_ONLY, MACOS, STABLE, STABLE_OLDER, list } from "./builds.ts";

/** `id` is the question's own address, `/guides/#<id>`: links to it are out there, so it never changes. */
export interface QA { id: string; q: string; a: string }
export interface Category { id: string; title: string; items: QA[] }

const REPO = "https://github.com/Ebbline1013/phoecord";
const DC = "https://discord.gg/dV3pVd2aDY";

export const FAQ: Record<Lang, Category[]> = {
  en: [
    {
      id: "basics",
      title: "The basics",
      items: [
        {
          id: "what-is-phoecord",
          q: "What is PhoeCord?",
          a: "PhoeCord is a free, open-source mod for Discord's native desktop client (Project Phoenix, built with Rust and GPUI). It adds themes, Quick CSS and its own settings page inside Phoenix. It has no plugins and never sits in your traffic. License: GPL-3.0-or-later.",
        },
        {
          id: "what-is-phoenix",
          q: "What is Discord Phoenix?",
          a: "Phoenix is Discord's new native desktop client: a compiled Rust program instead of a JavaScript app. That is why Vencord cannot patch it, and why PhoeCord works differently from it.",
        },
        {
          id: "vs-vencord",
          q: "How is PhoeCord different from Vencord?",
          a: "Vencord patches JavaScript inside Electron and adds plugins. Phoenix has no JavaScript to patch, and PhoeCord adds no plugins at all: a small loader inside Phoenix applies your theme and Quick CSS and adds PhoeCord's settings pages. Vencord themes convert; Vencord plugins do not come over.",
        },
        {
          id: "ordinary-discord",
          q: "Does it work with the Discord I use now (Electron)?",
          a: "No. PhoeCord works inside Discord Phoenix only, on Windows, Linux and a Mac with Apple Silicon. There is no Android or iPhone version either.",
        },
        {
          id: "free",
          q: "Is it free?",
          a: "Yes, completely. No ads, no accounts, no subscriptions. The code is GPL-3.0-or-later.",
        },
        {
          id: "who",
          q: "Who makes it?",
          a: "This build is the Ebbline1013 fork of PhoeCord by Cheterin Group (led by Nanda), with the plugin system and proxy removed, Japanese localization and a fingerprint lock. Upstream authors are on the [Credits](/credits) page.",
        },
        {
          id: "official",
          q: "Is it official or affiliated with Discord?",
          a: "No. PhoeCord is unofficial and not affiliated with, endorsed by or supported by Discord Inc. or Zed Industries.",
        },
      ],
    },
    {
      id: "safety",
      title: "Safety and rules",
      items: [
        {
          id: "ban",
          q: "Can I get banned for using it?",
          a: "Modifying the Discord client is against Discord's Terms of Service, as with every other client mod. Discord may limit, suspend or ban an account that uses one. You accept that risk when you install PhoeCord; the team cannot restore a banned account. PhoeCord has no plugins and does nothing on your account by itself, which keeps the footprint small, but the risk is not zero.",
        },
        {
          id: "data",
          q: "Does PhoeCord collect my data? Is there telemetry?",
          a: "No telemetry, no analytics, no accounts, and nothing is sent to the developers. PhoeCord itself connects to the internet for these things: its update check on GitHub, in this fork's repository only, with no mirror (at most once an hour, you can turn it off), a newer Discord Phoenix build on Discord's servers when you start a Phoenix that PhoeCord installed (Windows), and a theme or an icon pack (and a theme's picture that is a link) from its site when you install one. The whole list: [what goes over the network](/wiki/privacy#network).",
        },
        {
          id: "certificate",
          q: "Does it install a certificate?",
          a: "No. PhoeCord runs no proxy and installs no certificate, and it never sits in your traffic. Discord talks to the internet exactly as it would without PhoeCord. Older versions left a local certificate behind; uninstalling removes it.",
        },
        {
          id: "token",
          q: "Can PhoeCord read my password or my token?",
          a: "It never asks for your password, and it does not read or keep your token. There are no plugins to call Discord's API, so nothing needs it.",
        },
        {
          id: "fingerprint-lock",
          q: "Can I lock Discord with my fingerprint?",
          a: "Yes, on Windows and macOS: turn on **Fingerprint lock** on PhoeCord's settings page inside Discord (off by default). Opening Discord through PhoeCord then asks for Windows Hello or Touch ID first; a PIN or the password works too, as the OS allows, and turning it on or off asks once there. No biometric data reaches PhoeCord. It guards PhoeCord's shortcut only: starting Phoenix directly, or editing `config.toml` by hand, still gets in, and nothing is encrypted. On Linux it cannot be turned on yet.",
        },
        {
          id: "decrypted",
          q: "Is my traffic decrypted?",
          a: "No. PhoeCord does not intercept, decrypt or rewrite any of your traffic. It changes what Phoenix draws on your screen, nothing on the wire.",
        },
        {
          id: "genuine",
          q: "How do I know a download is genuine?",
          a: "Every release has a `SHA256SUMS` file, and `SHA256SUMS` is signed with one of PhoeCord's minisign release keys (since 1.0.0 the second one). Check the hash of your file against it, and check the signature with `minisign -Vm SHA256SUMS -p update-key-2.pub` (`update-key.pub` for 0.10.4 and older; both are in `crates/phoecord-installer/` in the repository). Only download from this site's [download page](/download) or the [GitHub releases](" + REPO + "/releases).",
        },
        {
          id: "vulnerability",
          q: "I found a vulnerability or a leak. What do I do?",
          a: "Report it privately, never in a public issue, as described in [SECURITY.md](" + REPO + "/blob/main/SECURITY.md).",
        },
      ],
    },
    {
      id: "install",
      title: "Installing and updating",
      items: [
        {
          id: "systems",
          q: "Which systems are supported?",
          a: "Windows 10 and 11 (x64), macOS 13 Ventura or later (Apple Silicon only; Intel Macs build from source since 0.10.1) and Linux x86_64 (`.deb` for Debian, Ubuntu, Mint; `.rpm` for Fedora, openSUSE; `.AppImage` or `.flatpak` for other distributions). There is a command-line archive too. PhoeCord runs inside Discord Phoenix on Windows, on Linux (since 1.0.0, Phoenix Stable) and on macOS with Apple Silicon (since 1.2.0). There is no Android or iPhone version.",
        },
        {
          id: "which-file",
          q: "Which file do I download?",
          a: "The [Download](/download) page offers the right file for your system. All files and what to do with them: [installing PhoeCord](/guides/install-phoecord). On an Intel Mac you [build from source](/wiki/development#build).",
        },
        {
          id: "smartscreen",
          q: "Windows says \"Windows protected your PC\". Is that normal?",
          a: "Yes. The file has no paid publisher certificate, so Windows warns. Press **More info**, then **Run anyway**. How to check the file first: [installing PhoeCord](/guides/install-phoecord).",
        },
        {
          id: "mac-blocked",
          q: "macOS says the app is blocked or \"damaged\".",
          a: "PhoeCord has no Apple developer certificate, so macOS blocks it the first time. You allow it once in **System Settings → Privacy & Security**. Step by step: [Discord Phoenix on a Mac](/guides/discord-phoenix-mac).",
        },
        {
          id: "antivirus",
          q: "My antivirus flags `version.dll` (Windows Defender: `Trojan:Win32/Posilod`).",
          a: "`version.dll` (in PhoeCord's `loader` folder) is PhoeCord's loader, the part that runs inside Discord Phoenix. `phoecord launch` injects it into Discord Phoenix, where it works inside Discord's process; real malware uses the same trick, so Microsoft's cloud heuristic (the `!cl` in the name) flags any unsigned file that does it. If the file's hash matches `SHA256SUMS`, it is a false positive. Until the vendor clears it: Windows Security → Virus & threat protection → **Protection history**, restore the file, then add `%LOCALAPPDATA%\\PhoeCord` under **Exclusions**. Tell us the release and the detection name in [Discord](" + DC + ") so it can be submitted to the vendor. If the hash does not match, do not run it and report it privately.",
        },
        {
          id: "self-update",
          q: "Does it update itself?",
          a: "Yes. It looks for a new version at most once an hour, checks its signature and installs it while Discord is closed, never while you use it. A note in Discord says when one is ready. More: [updates](/wiki/updates#auto-updates).",
        },
        {
          id: "stop-updates",
          q: "How do I stop automatic updates?",
          a: "Turn off \"Install updates automatically\" in the window's Settings, or put `[update] auto = false` in `config.toml`. `phoecord upgrade` still checks when you ask.",
        },
        {
          id: "update-by-hand",
          q: "How do I update by hand?",
          a: "Install the new file over the old one; your settings and themes stay. Step by step: [updating PhoeCord](/guides/update-phoecord). If GitHub doesn't open for you, the [download page](/download#mirror) has the same files from this site.",
        },
        {
          id: "uninstall",
          q: "How do I uninstall it?",
          a: "On Windows through Installed apps. On Linux and Mac press Uninstall in the PhoeCord window first and delete the program after that. What goes and what stays: [uninstalling PhoeCord](/guides/uninstall-phoecord).",
        },
      ],
    },
    {
      id: "using",
      title: "Using it",
      items: [
        {
          id: "get-phoenix",
          q: "How do I get Discord Phoenix?",
          a: "If Discord's settings have a **Phoenix** page, press **Switch to Phoenix** there. If not, PhoeCord installs Discord Phoenix for you on Windows and Linux. Step by step: [getting Discord Phoenix](/guides/get-discord-phoenix). From then on open it with the **Discord Phoenix (PhoeCord)** shortcut.",
        },
        {
          id: "builds",
          q: "Which Discord Phoenix builds are supported?",
          a: "On Windows: **Stable " + STABLE + "** (the default; it is also Discord's early-access Phoenix, opened with the **Discord Phoenix (PhoeCord)** shortcut); the older " + list(STABLE_OLDER, "en") + " still work; and **Canary** " + list(CANARY, "en") + " (" + list(CANARY_FILES_ONLY, "en") + " were checked in Discord's files only, not in a running client). On Linux: the same Stable builds. On macOS (Apple Silicon): Stable " + list(MACOS, "en") + ". A newer build usually works at once, because PhoeCord finds its hooks in Discord's own code; if it cannot find them, Discord opens without PhoeCord's themes and settings page until a PhoeCord update. Development builds are not supported.",
        },
        {
          id: "start-discord",
          q: "How do I start Discord with PhoeCord?",
          a: "With the **Discord Phoenix (PhoeCord)** shortcut (PhoeCord makes it again if it is gone; to keep the desktop one gone, turn off **Keep a shortcut on the desktop** in the PhoeCord window's Settings, which updates and Phoenix installs honour since 1.4.0), or with **Open Discord** in the PhoeCord window. From a terminal: `phoecord launch --channel phoenix` (`--release stable|canary`, Stable is the default; `--build latest` downloads the newest build first).",
        },
        {
          id: "what-works",
          q: "What works on Phoenix?",
          a: "PhoeCord's own section in Discord's settings (**Themes**, **Backup & Restore** and its settings page), themes and Quick CSS on screen, and animated backgrounds on Windows. That is the whole list: there are no plugins.",
        },
        {
          id: "not-yet",
          q: "What does not work yet?",
          a: "Some theme rules do less on Linux and macOS than on Windows; the [themes page](/wiki/themes) says which. A click on a member-list row opens no profile and no menu: that is Phoenix's own issue (it happens without PhoeCord too), so click the author of a message or open the DM instead. A newer Canary may start without PhoeCord's on-screen layer until it is supported.",
        },
        {
          id: "linux",
          q: "Does PhoeCord run in Discord Phoenix on Linux?",
          a: "Yes, since 1.0.0, on Discord Phoenix **Stable** (x86_64): " + list([STABLE, ...STABLE_OLDER], "en") + ". Install the `.deb` or `.rpm` (for the `.rpm`, signed since 1.6.12, import the key first: `sudo rpm --import https://raw.githubusercontent.com/Ebbline1013/phoecord/main/packaging/phoecord-rpm.asc`), or on another distribution the `.AppImage` or the `.flatpak` (the Flatpak copies PhoeCord to your user folder and runs it outside its sandbox), open **PhoeCord** from the app menu, press **Install PhoeCord**, and start Discord with the **Discord Phoenix (PhoeCord)** entry. Themes, Quick CSS and the settings pages work there. Not on Linux: animated backgrounds and a few theme element rules. Phoenix itself needs `libxkbcommon-x11`.",
        },
        {
          id: "settings-place",
          q: "Where are my settings?",
          a: "In `config.toml`, in PhoeCord's settings folder: `%APPDATA%\\phoecord` on Windows, `~/.config/phoecord` on Linux, `~/Library/Application Support/phoecord` on a Mac. You change them in the PhoeCord window or in PhoeCord's section of Discord's settings. All files: [files and logs](/wiki/files).",
        },
        {
          id: "from-vencord",
          q: "Can I move my Vencord theme over?",
          a: "Yes. From a CSS theme the colours come over, with its rules on Discord's main parts. Vencord plugins and their settings do not: PhoeCord has no plugins. Step by step: [Vencord for Discord Phoenix](/guides/vencord-for-discord-phoenix).",
        },
        {
          id: "sign-in",
          q: "Discord opens without PhoeCord after Windows starts.",
          a: "Since 1.0 PhoeCord replaces Discord's own autostart with \"Open Discord with PhoeCord at startup\" (on by default; a switch in the PhoeCord app's Settings, or `phoecord autostart discord on|off`). If Discord's own \"Open Discord\" setting puts its entry back, PhoeCord removes it again the next time it starts. Keep \"Open Discord\" turned off in Discord's own settings, so the two do not race.",
        },
        {
          id: "vpn",
          q: "Can I use it with a VPN or behind a proxy?",
          a: "Yes, with nothing to set. PhoeCord never sits in your traffic, so your VPN or proxy handles Discord exactly as it would without PhoeCord.",
        },
        {
          id: "other-mods",
          q: "Does it work together with other mods?",
          a: "On Phoenix it can load another mod's DLL next to its own loader: `phoecord launch --channel phoenix --also-inject <DLL>` (repeatable) or `[phoenix] also_inject` in `config.toml`.",
        },
        {
          id: "discord-updated",
          q: "Discord updated Phoenix and PhoeCord is gone. What now?",
          a: "Close Discord fully (also from the tray) and start it with the **Discord Phoenix (PhoeCord)** shortcut: it always starts the newest Phoenix with PhoeCord. If that build is not supported yet, Discord opens without PhoeCord's themes and settings page until the next PhoeCord update.",
        },
        {
          id: "newest-phoenix",
          q: "How do I get the newest Phoenix?",
          a: "The early-access Phoenix is updated by Discord itself, and the shortcut starts the new one. A Phoenix PhoeCord installed follows its release by itself: each start looks for a newer build, downloads it in the background (checked against Discord's SHA-256) and uses it next time, once it passes PhoeCord's check; until then you stay on the previous one. In the app, tab **Install**, card **Discord build**, choose **Stable** or **Canary** and press **Update to …**; from a terminal, `phoecord launch --channel phoenix --release canary --build latest`.",
        },
        {
          id: "gate-only",
          q: "What is gate-only?",
          a: "Phoenix started with nothing of PhoeCord on screen (on a Phoenix PhoeCord installed, only its access-screen bypass stays). PhoeCord does it by itself on a Discord build it cannot find its hooks on (for example a newer Canary), so a new build still opens. `phoecord launch` takes `--gate-only`.",
        },
        {
          id: "theme-updates",
          q: "Do themes update themselves?",
          a: "The shipped themes (Default, High Contrast, Light, Midnight, since 1.3.9 ClearVision, system24 and the four Catppuccin flavours, since 1.4.1 Cyberpunk, since 1.4.4 Modern Glass and Modern Glass Light, and since 1.6.0 Dark Matter, Discord+ and NotAnotherAnimeTheme) do, since 1.0.5: when PhoeCord ships a newer version and you have not edited the file, it is replaced on the next start. A theme you edited is left as it is; delete `high-contrast.toml` or `light.toml` in your themes folder to get the new one. A shipped theme that is new (for example Cyberpunk) appears on the Themes page by itself, unless you deleted it before. Since 1.2.0 Midnight brings Midnight's layout too (rounded islands, the small user panel, window control dots): pick it in PhoeCord's Themes with Discord's **Settings → Appearance** on **Dark**.",
        },
        {
          id: "mac",
          q: "Does PhoeCord work in Discord Phoenix on macOS?",
          a: "Yes, on Apple Silicon. The on-screen part runs there since 1.2.0 (Discord Phoenix Stable " + list(MACOS, "en") + "): `phoecord launch --channel phoenix`, or the `Discord <channel> (PhoeCord)` app in `~/Applications` that the setup makes, starts a re-signed copy of Phoenix with PhoeCord's settings page and themes (with a background picture). Some theme rules do less than on Windows. If Discord says \"Build expired\", turn on **Keep using a Discord build that has expired** on PhoeCord's page in Discord's settings (off by default).",
        },
        {
          id: "mac-screen-recording",
          q: "On a Mac, screen sharing shows nothing although Screen Recording is on.",
          a: "macOS ties Screen Recording and Input Monitoring to the signature of the app that asked. PhoeCord starts a copy of Discord Phoenix, and until this fix the copy got a new signature with every Discord update, so the switch in **System Settings → Privacy & Security** stayed on but belonged to the old copy. Now the copy is signed with a key made on your Mac and has its own name for macOS (`dev.phoecord.phoenix.` and twelve characters), so a permission given once stays across updates. After the update macOS asks for it once more, and Discord may ask you to sign in again. If the switch is on and sharing still shows nothing: quit Discord, run `tccutil reset ScreenCapture com.hnc.Discord` in Terminal (with a PhoeCord that already signs the copy, put in the name that `defaults read \"$HOME/Library/Application Support/phoecord/phoenix-macos/Discord.app/Contents/Info\" CFBundleIdentifier` prints), start Discord with PhoeCord, share your screen and allow it again.",
        },
        {
          id: "mac-left-speaker",
          q: "On a MacBook, calls play at full volume in the left speaker and the others hear echo.",
          a: "Discord's own app plays the left speaker of a MacBook quieter during a call, because the microphone sits next to it. In the copy of Discord Phoenix that PhoeCord starts, this may not happen. The copy is signed on your Mac and is not Discord's signed app; which part of that makes the difference is not known yet. Until then use headphones or an external microphone, or start Discord without PhoeCord for the call. Keep **Echo Cancellation** on in **User Settings → Voice & Video**.",
        },
        {
          id: "theme-no-change",
          q: "I picked a PhoeCord theme and nothing changed.",
          a: "Check Discord's own colour theme in **Settings → Appearance**. A Nitro colour theme (for example Midnight Blurple) paints its own backgrounds over PhoeCord's palette, so the theme loads but hardly shows. Switch Discord to **Dark** or **Light**. PhoeCord says so on its Themes page when it sees this.",
        },
        {
          id: "own-css",
          q: "Can I write my own CSS or install a theme from a link?",
          a: "Yes, both since 1.6.0, on PhoeCord's Themes page. Quick CSS holds your own rules for Phoenix; it is not the CSS of Vencord. Step by step: [themes and your own CSS](/guides/themes-and-quick-css).",
        },
        {
          id: "portable",
          q: "Is there a portable version?",
          a: "Not of this fork. PhoeCord Portable is an upstream download and carries the upstream build, with its plugin system; this fork is installed with the installer (or the CLI archive) from the [Download](/download) page. Portable mode itself (`portable.txt` beside the program) still works in this build.",
        },
        {
          id: "languages",
          q: "What languages does it speak?",
          a: "The installer, the window and PhoeCord's pages in Discord come in English, Russian, Polish (since 1.0.8), Spanish (since 1.4.1), Turkish (since 1.5.6), Indonesian (since 1.6.3), Arabic and Japanese: the system's language is picked, and you can change it in the settings. This site, the [guides](/guides) included, is in English, Russian and Turkish.",
        },
        {
          id: "move",
          q: "How do I move everything to another computer?",
          a: "With one backup file from PhoeCord's section in Discord's settings. Step by step: [moving PhoeCord](/guides/move-settings).",
        },
      ],
    },
    {
      id: "problems",
      title: "Something is broken",
      items: [
        {
          id: "connecting",
          q: "Discord says \"connecting\" forever.",
          a: "That is Discord's own connection, which PhoeCord does not touch. Check your internet, quit Discord completely and start it again with the **Discord Phoenix (PhoeCord)** shortcut. If other sites do not open either, it is your network.",
        },
        {
          id: "browser-works",
          q: "It works in the browser but not in the app.",
          a: "Quit Discord completely and start it through PhoeCord (the **Discord Phoenix (PhoeCord)** shortcut or the PhoeCord window). Discord's own shortcut starts Phoenix without PhoeCord.",
        },
        {
          id: "broke-after-update",
          q: "Themes broke after a Discord update.",
          a: "Start Discord with the **Discord Phoenix (PhoeCord)** shortcut first. If Discord opens without PhoeCord's themes and settings page, the new build is not supported yet: that is expected, and a PhoeCord update brings support. Your settings and themes are kept either way.",
        },
        {
          id: "no-access",
          q: "Discord opens on a \"No Access\" screen.",
          a: "Update PhoeCord (it updates itself, or install the new file over the old one) and start Discord with the **Discord Phoenix (PhoeCord)** shortcut. If you still see it, send `%LOCALAPPDATA%\\PhoeCord\\loader.log`.",
        },
        {
          id: "no-notifications",
          q: "New messages give no notification and no sound.",
          a: "On Windows, on accounts Discord itself has not let into Phoenix, Discord held these notifications back. PhoeCord 1.4.4 lets them through: update it and restart Discord. If they are still missing, check Discord's notification settings, mutes and Do Not Disturb, then send the line of `%LOCALAPPDATA%\\PhoeCord\\loader.log` that starts with `message_alerts:`.",
        },
        {
          id: "not-available",
          q: "Phoenix shows \"This app isn't available for your account\".",
          a: "Phoenix was started without PhoeCord. Close it and start it from the PhoeCord window or the **Discord Phoenix (PhoeCord)** shortcut (Discord's own shortcut starts Phoenix without PhoeCord).",
        },
        {
          id: "crash",
          q: "The client crashes on start with the loader installed.",
          a: "Start it once the plain way: `phoecord launch --channel phoenix --gate-only`. Then go through [Discord does not start](/guides/discord-does-not-start).",
        },
        {
          id: "update-refused",
          q: "An update was refused.",
          a: "Nothing was installed, and that is by design: the download did not match `SHA256SUMS`, or `SHA256SUMS` was not signed with one of PhoeCord's release keys. **PhoeCord 0.10.3 and older** know only the first key and cannot verify releases since 1.0.0 (\"SHA256SUMS.minisig does not verify with PhoeCord's key\"): install the latest version of this fork once by hand from the [download page](/download), after that updates install by themselves. Otherwise run `phoecord upgrade` again; if it keeps failing, report it privately, with the release and file name.",
        },
        {
          id: "green-stream",
          q: "Streams I watch are green or striped.",
          a: "**Linux:** with new Intel graphics (Xe2 and later) the driver keeps the frames of a stream compressed, and Discord reads them as plain ones: the picture turns green. It is Discord's own bug and happens without PhoeCord too. Quit Discord fully and start it with compression off for it: `INTEL_DEBUG=noccs phoecord launch`. **Windows:** people with AMD and Intel cards have reported it too. Update the graphics driver from the maker's site and restart Discord. If the picture is still green, quit Discord fully, start it with Discord's own shortcut (that is without PhoeCord) and watch a stream again, then tell me what you saw, your card, its driver version and the stream's video codec (in the stream's info).",
        },
        {
          id: "blank-emoji",
          q: "Emoji are blank spaces on Windows.",
          a: "Phoenix on Windows draws only colour emoji made of layered glyphs, as in Windows' own emoji font. If that font was replaced with another one, for example with Apple-style emoji, its emoji come out empty. A `seguiemj_0.ttf` beside `seguiemj.ttf` in `C:\\Windows\\Fonts` can be a sign of it. It is the client's own limit, and PhoeCord changes no fonts: remove the replacement font and restart Discord.",
        },
        {
          id: "unknown-dock-icon",
          q: "GNOME on Wayland shows an \"Unknown\" icon in the dock.",
          a: "That is Discord's own window: on Wayland Discord hides it without closing it, and GNOME lists it without a name. It happens without PhoeCord too, so the fix has to come from Discord. Until then, quit Discord fully and start it without Wayland: `env -u WAYLAND_DISPLAY phoecord launch`.",
        },
        {
          id: "rtl-names",
          q: "An Arabic or Hebrew name runs over the server tag and the time.",
          a: "That is Discord's own bug in how Phoenix draws right-to-left names in a message's header, and it happens without PhoeCord too, so the fix has to come from Discord. Until then, in direct messages you can use Discord's own friend nickname.",
        },
        {
          id: "ime-stream-preview",
          q: "Korean or other IME typing breaks while a stream preview plays in a DM.",
          a: "PhoeCord does not handle input method composition, so this looks like Discord's own. To check, quit Discord and start it once the plain way: `phoecord launch --channel phoenix --gate-only`. If typing still breaks there, write the text in another program and paste it, or type after the preview has stopped.",
        },
        {
          id: "amd-stream-flash",
          q: "A stream I watch flashes on an AMD RX 560 or RX 580.",
          a: "Drawing a stream is the work of Discord and the graphics driver, so this looks like a problem between those two. Install the latest driver for your card from amd.com and restart the PC. To check that your theme and animated background are not involved, start Discord once the plain way: `phoecord launch --channel phoenix --gate-only`. If it flashes there too, report it to Discord, with your card and driver version.",
        },
        {
          id: "second-account-online",
          q: "My other account shows as online while I use this one.",
          a: "That is how Discord Phoenix works: it keeps every account added to one Discord connected in the background, online and away. That is also why a call goes on when you switch accounts. To keep accounts apart, log the second one out here and give it a profile: a second Discord with its own account and data, open beside the first. Add it in the PhoeCord window under **Settings** > **Profiles** (or `phoecord profiles add <name>`), open its shortcut **Discord (PhoeCord, <name>)** and sign in there yourself. To only hide the account, set its status to Invisible while you are on it. More: [profiles](/wiki/launch#profiles).",
        },
        {
          id: "logs",
          q: "Where do I find the logs?",
          a: "Press **Collect logs** on the first tab of the PhoeCord window (Windows and Mac): a zip appears in Downloads, with tokens, cookies, e-mails and IDs masked as well as PhoeCord can; look through it yourself before sending it to anybody. On Linux you take the files by hand. Step by step: [collecting logs](/guides/collect-logs). What each log is: [files and logs](/wiki/files#logs).",
        },
        {
          id: "report-bug",
          q: "How do I report a bug?",
          a: "Open an [issue](" + REPO + "/issues) or ask in [Discord](" + DC + "). Say when it started (UTC), your Discord client and version, your PhoeCord version, what you see and what the log says.",
        },
      ],
    },
    {
      id: "plugins",
      title: "Themes and helping",
      items: [
        {
          id: "own-plugin",
          q: "Can I write my own plugin?",
          a: "No. PhoeCord has no plugin system and loads no code from other people. What you can make is a theme: colours, a background and Quick CSS rules. See [themes and your own CSS](/guides/themes-and-quick-css).",
        },
        {
          id: "contribute",
          q: "How do I contribute?",
          a: "Fork, branch, open a pull request: see [CONTRIBUTING.md](" + REPO + "/blob/main/CONTRIBUTING.md). Themes, tests, fixtures, docs and research are open to everyone. Every pull request is reviewed and merged by this fork's owner.",
        },
        {
          id: "catalog",
          q: "How do I share my theme?",
          a: "Send the theme file or its link in [our Discord](" + DC + "). Other people add it on the Themes page from the link.",
        },
      ],
    },
  ],
  ru: [
    {
      id: "basics",
      title: "Основы",
      items: [
        {
          id: "what-is-phoecord",
          q: "Что такое PhoeCord?",
          a: "PhoeCord это бесплатный мод с открытым кодом для нативного десктопного клиента Discord (Project Phoenix, написан на Rust и GPUI). Он добавляет темы, Quick CSS и собственную страницу настроек внутри Phoenix. Плагинов в нём нет, и в ваш трафик он никогда не встаёт. Лицензия: GPL-3.0-or-later.",
        },
        {
          id: "what-is-phoenix",
          q: "Что такое Discord Phoenix?",
          a: "Phoenix: новый нативный клиент Discord для компьютера: скомпилированная программа на Rust вместо приложения на JavaScript. Поэтому Vencord не может его патчить, и поэтому PhoeCord работает иначе.",
        },
        {
          id: "vs-vencord",
          q: "Чем PhoeCord отличается от Vencord?",
          a: "Vencord патчит JavaScript внутри Electron и добавляет плагины. В Phoenix патчить нечего, а PhoeCord плагинов не добавляет вовсе: небольшой загрузчик внутри Phoenix применяет вашу тему и Quick CSS и добавляет страницы настроек PhoeCord. Темы Vencord конвертируются, плагины Vencord не переносятся.",
        },
        {
          id: "ordinary-discord",
          q: "Работает ли он с Discord, которым я пользуюсь сейчас (Electron)?",
          a: "Нет. PhoeCord работает только внутри Discord Phoenix, в Windows, Linux и на Mac с Apple Silicon. Версий для Android и iPhone тоже нет.",
        },
        {
          id: "free",
          q: "Это бесплатно?",
          a: "Да, полностью. Без рекламы, аккаунтов и подписок. Код под лицензией GPL-3.0-or-later.",
        },
        {
          id: "who",
          q: "Кто это делает?",
          a: "PhoeCord делает Cheterin Group во главе с Nanda, а также участники на GitHub. См. страницу [Авторы](/ru/credits).",
        },
        {
          id: "official",
          q: "Это официальный продукт или он связан с Discord?",
          a: "Нет. PhoeCord неофициальный и не связан с Discord Inc. и Zed Industries, не одобрен и не поддерживается ими.",
        },
      ],
    },
    {
      id: "safety",
      title: "Безопасность и правила",
      items: [
        {
          id: "ban",
          q: "Могут ли меня забанить?",
          a: "Изменение клиента Discord нарушает Условия использования Discord, как и любой другой мод клиента. Discord может ограничить, приостановить или заблокировать аккаунт, который им пользуется. Устанавливая PhoeCord, вы принимаете этот риск; команда не сможет вернуть заблокированный аккаунт. Плагинов в PhoeCord нет, и сам по себе он ничего не делает на вашем аккаунте, поэтому след небольшой, но риск не нулевой.",
        },
        {
          id: "data",
          q: "PhoeCord собирает мои данные? Есть ли телеметрия?",
          a: "Ни телеметрии, ни аналитики, ни аккаунтов, и разработчикам ничего не отправляется. Сам PhoeCord выходит в интернет за этим: проверка обновлений на GitHub, только в репозитории этого форка и без зеркала (не чаще раза в час, можно выключить), новая сборка Discord Phoenix на серверах Discord при запуске Phoenix, который установил PhoeCord (Windows), и тема или набор иконок (и картинка темы, которая является ссылкой) с их сайта, когда вы их ставите. Весь список: [что уходит в сеть](/ru/wiki/privacy#network).",
        },
        {
          id: "certificate",
          q: "Устанавливает ли он сертификат?",
          a: "Нет. PhoeCord не запускает прокси и не устанавливает сертификат и никогда не встаёт в ваш трафик. Discord общается с интернетом ровно так же, как без PhoeCord. Старые версии оставляли локальный сертификат; удаление его убирает.",
        },
        {
          id: "token",
          q: "Может ли PhoeCord прочитать мой пароль или токен?",
          a: "Пароль он никогда не спрашивает, а токен не читает и не хранит. Плагинов, которые вызывали бы API Discord, нет, поэтому он никому не нужен.",
        },
        {
          id: "fingerprint-lock",
          q: "Можно ли закрыть Discord отпечатком пальца?",
          a: "Да, в Windows и macOS: включите **замок по отпечатку** на странице настроек PhoeCord в Discord (по умолчанию выключен). Тогда открытие Discord через PhoeCord сначала попросит Windows Hello или Touch ID; PIN или пароль тоже подходят, как разрешает ОС, а включение и выключение спрашивают один раз там же. Биометрические данные в PhoeCord не попадают. Он охраняет только ярлык PhoeCord: прямой запуск Phoenix или ручная правка `config.toml` всё равно пускают внутрь, и ничего не шифруется. В Linux включить его пока нельзя.",
        },
        {
          id: "decrypted",
          q: "Мой трафик расшифровывается?",
          a: "Нет. PhoeCord не перехватывает, не расшифровывает и не переписывает никакой ваш трафик. Он меняет то, что Phoenix рисует на экране, а не то, что идёт по сети.",
        },
        {
          id: "genuine",
          q: "Как убедиться, что файл настоящий?",
          a: "У каждого релиза есть файл `SHA256SUMS`, и он подписан одним из ключей релизов PhoeCord (minisign; начиная с 1.0.0 вторым). Сверьте хэш файла с ним и проверьте подпись командой `minisign -Vm SHA256SUMS -p update-key-2.pub` (`update-key.pub` для 0.10.4 и старше; оба лежат в `crates/phoecord-installer/` в репозитории). Скачивайте только со [страницы скачивания](/ru/download) этого сайта или из [релизов GitHub](" + REPO + "/releases).",
        },
        {
          id: "vulnerability",
          q: "Нашёл уязвимость или утечку. Что делать?",
          a: "Сообщите приватно, никогда не в публичном issue, как описано в [SECURITY.md](" + REPO + "/blob/main/SECURITY.md).",
        },
      ],
    },
    {
      id: "install",
      title: "Установка и обновление",
      items: [
        {
          id: "systems",
          q: "Какие системы поддерживаются?",
          a: "Windows 10 и 11 (x64), macOS 13 Ventura и новее (только Apple Silicon; на Intel Mac с 0.10.1 сборка из исходников) и Linux x86_64 (`.deb` для Debian, Ubuntu, Mint; `.rpm` для Fedora, openSUSE; `.AppImage` или `.flatpak` для других дистрибутивов). Есть и архив с консольной программой. PhoeCord работает внутри Discord Phoenix в Windows, в Linux (с 1.0.0, Phoenix Stable) и в macOS с Apple Silicon (с 1.2.0). Версий для Android и iPhone нет.",
        },
        {
          id: "which-file",
          q: "Какой файл скачать?",
          a: "Страница [Скачать](/ru/download) предложит файл для вашей системы. Все файлы и что с ними делать: [установка PhoeCord](/ru/guides/install-phoecord). Для Mac на Intel нужна [сборка из исходников](/ru/wiki/development#build).",
        },
        {
          id: "smartscreen",
          q: "Windows пишет «Система Windows защитила ваш компьютер». Это нормально?",
          a: "Да. У файла нет платного сертификата издателя, поэтому Windows предупреждает. Нажмите **Подробнее**, затем **Выполнить в любом случае**. Как сначала проверить файл: [установка PhoeCord](/ru/guides/install-phoecord).",
        },
        {
          id: "mac-blocked",
          q: "macOS блокирует приложение или пишет «повреждено».",
          a: "У PhoeCord нет сертификата разработчика Apple, поэтому в первый раз macOS его блокирует. Разрешить нужно один раз, в **Системные настройки → Конфиденциальность и безопасность**. По шагам: [Discord Phoenix на Mac](/ru/guides/discord-phoenix-mac).",
        },
        {
          id: "antivirus",
          q: "Антивирус ругается на `version.dll` (Защитник Windows: `Trojan:Win32/Posilod`).",
          a: "`version.dll` (в папке `loader` PhoeCord) это загрузчик PhoeCord, часть, которая работает внутри Discord Phoenix. Discord подгружает его вместо системного `version.dll`, и дальше он работает внутри процесса Discord; так же делают настоящие вирусы, поэтому облачная эвристика Microsoft (`!cl` в названии) помечает любой неподписанный файл с таким поведением. Если хэш файла совпадает с `SHA256SUMS`, это ложное срабатывание. Пока вендор его не снял: Безопасность Windows → Защита от вирусов и угроз → **Журнал защиты**, восстановите файл и добавьте `%LOCALAPPDATA%\\PhoeCord` в **Исключения**. Сообщите нам релиз и название детекта в [Discord](" + DC + "), чтобы файл отправили вендору. Если хэш не совпадает, не запускайте файл и сообщите приватно.",
        },
        {
          id: "self-update",
          q: "Он обновляется сам?",
          a: "Да. Не чаще раза в час он ищет новую версию, проверяет подпись и ставит её, пока Discord закрыт, и никогда во время работы. Когда обновление готово, в Discord появляется уведомление. Подробнее: [обновления](/ru/wiki/updates#auto-updates).",
        },
        {
          id: "stop-updates",
          q: "Как отключить автообновление?",
          a: "Выключите «Устанавливать обновления автоматически» в настройках окна или добавьте `[update] auto = false` в `config.toml`. `phoecord upgrade` по-прежнему проверяет по вашей просьбе.",
        },
        {
          id: "update-by-hand",
          q: "Как обновить вручную?",
          a: "Установите новый файл поверх старого; настройки и темы останутся. По шагам: [обновление PhoeCord](/ru/guides/update-phoecord). Если GitHub у вас не открывается, те же файлы лежат на [странице скачивания](/ru/download#mirror) этого сайта.",
        },
        {
          id: "uninstall",
          q: "Как удалить?",
          a: "На Windows через «Установленные приложения». На Linux и Mac сначала нажмите кнопку удаления в окне PhoeCord и только потом удаляйте программу. Что уйдёт и что останется: [удаление PhoeCord](/ru/guides/uninstall-phoecord).",
        },
      ],
    },
    {
      id: "using",
      title: "Использование",
      items: [
        {
          id: "get-phoenix",
          q: "Как получить Discord Phoenix?",
          a: "Если в настройках Discord есть страница **Phoenix**, нажмите там **Switch to Phoenix**. Если её нет, на Windows и Linux PhoeCord сам установит Discord Phoenix. По шагам: [как получить Discord Phoenix](/ru/guides/get-discord-phoenix). Потом открывайте его ярлыком **Discord Phoenix (PhoeCord)**.",
        },
        {
          id: "builds",
          q: "Какие сборки Discord Phoenix поддерживаются?",
          a: "В Windows: **Stable " + STABLE + "** (по умолчанию; это же Phoenix раннего доступа Discord, открывается ярлыком **Discord Phoenix (PhoeCord)**); более старые " + list(STABLE_OLDER, "ru") + " тоже работают; и **Canary** " + list(CANARY, "ru") + " (" + list(CANARY_FILES_ONLY, "ru") + " проверялись только в файлах Discord, а не в работающем клиенте). В Linux: те же сборки Stable. В macOS (Apple Silicon): Stable " + list(MACOS, "ru") + ". Новая сборка обычно работает сразу, потому что PhoeCord находит свои хуки в коде самого Discord; если не находит, Discord откроется без тем и страницы настроек PhoeCord до обновления PhoeCord. Сборки для разработчиков не поддерживаются.",
        },
        {
          id: "start-discord",
          q: "Как запустить Discord с PhoeCord?",
          a: "Ярлыком **Discord Phoenix (PhoeCord)** (PhoeCord создаёт его заново, если он пропал; чтобы ярлык на рабочем столе не возвращался, выключите **Оставлять ярлык на рабочем столе** в настройках окна PhoeCord, обновления и установка Phoenix учитывают это с 1.4.0) или кнопкой **Открыть Discord** в окне PhoeCord. Из терминала: `phoecord launch --channel phoenix` (`--release stable|canary`, по умолчанию Stable; `--build latest` сначала скачивает самую новую сборку).",
        },
        {
          id: "what-works",
          q: "Что работает в Phoenix?",
          a: "Собственный раздел PhoeCord в настройках Discord (**Темы**, **Резервная копия и восстановление** и его страница настроек), темы и Quick CSS на экране и анимированные фоны в Windows. Это весь список: плагинов нет.",
        },
        {
          id: "not-yet",
          q: "Что пока не работает?",
          a: "Некоторые правила тем в Linux и macOS делают меньше, чем в Windows; какие именно, написано на [странице тем](/ru/wiki/themes). Щелчок по строке в списке участников не открывает ни профиль, ни меню: это собственная проблема Phoenix (она есть и без PhoeCord), поэтому щёлкайте по автору сообщения или открывайте личные сообщения. Новая Canary может запуститься без экранного слоя PhoeCord, пока не появится поддержка.",
        },
        {
          id: "linux",
          q: "Работает ли PhoeCord в Discord Phoenix на Linux?",
          a: "Да, с 1.0.0, в Discord Phoenix **Stable** (x86_64): " + list([STABLE, ...STABLE_OLDER], "ru") + ". Установите `.deb` или `.rpm` (для `.rpm`, подписанного с 1.6.12, сначала добавьте ключ: `sudo rpm --import https://raw.githubusercontent.com/Ebbline1013/phoecord/main/packaging/phoecord-rpm.asc`), а в другом дистрибутиве `.AppImage` или `.flatpak` (Flatpak копирует PhoeCord в вашу папку и запускает его вне песочницы), откройте **PhoeCord** из меню приложений, нажмите **Установить PhoeCord** и запустите Discord через **Discord Phoenix (PhoeCord)**. Темы, Quick CSS и страницы настроек там работают. В Linux нет: анимированных фонов и нескольких правил элементов тем. Самому Phoenix нужен `libxkbcommon-x11`.",
        },
        {
          id: "settings-place",
          q: "Где мои настройки?",
          a: "В файле `config.toml` в папке настроек PhoeCord: `%APPDATA%\\phoecord` на Windows, `~/.config/phoecord` на Linux, `~/Library/Application Support/phoecord` на Mac. Менять их можно в окне PhoeCord или в разделе PhoeCord в настройках Discord. Все файлы: [файлы и логи](/ru/wiki/files).",
        },
        {
          id: "from-vencord",
          q: "Можно ли перенести мою тему из Vencord?",
          a: "Да. Из CSS-темы переносятся цвета и её правила для основных частей Discord. Плагины Vencord и их настройки не переносятся: в PhoeCord плагинов нет. По шагам: [Vencord для Discord Phoenix](/ru/guides/vencord-for-discord-phoenix).",
        },
        {
          id: "sign-in",
          q: "После запуска Windows Discord открывается без PhoeCord.",
          a: "С версии 1.0 PhoeCord заменяет автозапуск Discord своим «Открывать Discord с PhoeCord при запуске Windows» (включено по умолчанию; переключатель в настройках приложения PhoeCord или `phoecord autostart discord on|off`). Если собственная настройка Discord «Open Discord» вернёт его запись, PhoeCord уберёт её при следующем запуске. Держите «Open Discord» в настройках самого Discord выключенной, чтобы они не запускались наперегонки.",
        },
        {
          id: "vpn",
          q: "Можно ли пользоваться с VPN или за прокси?",
          a: "Да, и настраивать ничего не нужно. PhoeCord никогда не встаёт в ваш трафик, поэтому VPN или прокси обрабатывает Discord ровно так же, как без PhoeCord.",
        },
        {
          id: "other-mods",
          q: "Работает ли вместе с другими модами?",
          a: "В Phoenix он может загрузить DLL другого мода рядом со своим загрузчиком: `phoecord launch --channel phoenix --also-inject <DLL>` (можно повторять) или `[phoenix] also_inject` в `config.toml`.",
        },
        {
          id: "discord-updated",
          q: "Discord обновил Phoenix, и PhoeCord пропал. Что делать?",
          a: "Полностью закройте Discord (в том числе в трее) и запустите его ярлыком **Discord Phoenix (PhoeCord)**: он всегда запускает самый новый Phoenix с PhoeCord. Если эта сборка пока не поддерживается, Discord откроется без тем и страницы настроек PhoeCord до следующего обновления PhoeCord.",
        },
        {
          id: "newest-phoenix",
          q: "Как получить новейший Phoenix?",
          a: "Phoenix раннего доступа обновляет сам Discord, а ярлык запускает уже новый. Phoenix, который поставил PhoeCord, сам следит за своим релизом: при каждом запуске ищет сборку новее, скачивает её в фоне (сверяя с SHA-256 от Discord) и берёт в следующий раз, когда она пройдёт проверку PhoeCord; до этого остаётся предыдущая. В приложении на вкладке **Установка**, в карточке **Сборка Discord**, выберите **Stable** или **Canary** и нажмите **Обновить до …**; из терминала: `phoecord launch --channel phoenix --release canary --build latest`.",
        },
        {
          id: "gate-only",
          q: "Что такое gate-only?",
          a: "Phoenix, запущенный без ничего от PhoeCord на экране (в Phoenix, который установил PhoeCord, остаётся только обход экрана доступа). PhoeCord делает так сам на сборке Discord, где не находит свои хуки (например, на новой Canary), чтобы новая сборка всё равно открывалась. У `phoecord launch` есть `--gate-only`.",
        },
        {
          id: "theme-updates",
          q: "Обновляются ли темы сами?",
          a: "Встроенные темы (Default, High Contrast, Light, Midnight, с 1.3.9 ClearVision, system24 и четыре вкуса Catppuccin, с 1.4.1 Cyberpunk, с 1.4.4 Modern Glass и Modern Glass Light, а с 1.6.0 Dark Matter, Discord+ и NotAnotherAnimeTheme) с 1.0.5 да: если вышла новая версия и вы не правили файл, он заменяется при следующем запуске. Отредактированная вами тема остаётся как есть; чтобы получить новую, удалите `high-contrast.toml` или `light.toml` в папке тем. Новая встроенная тема (например, Cyberpunk) появляется на странице тем сама, если вы не удаляли её раньше. С 1.2.0 Midnight переносит и раскладку Midnight (скруглённые острова, маленькая панель пользователя, точки кнопок окна): выберите её в темах PhoeCord, а в Discord поставьте **Настройки → Внешний вид** на **Тёмную**.",
        },
        {
          id: "mac",
          q: "Работает ли PhoeCord в Discord Phoenix на macOS?",
          a: "Да, на Apple Silicon. Экранная часть работает там с 1.2.0 (Discord Phoenix Stable " + list(MACOS, "ru") + "): `phoecord launch --channel phoenix` или приложение `Discord <channel> (PhoeCord)` в `~/Applications`, которое создаёт установка, запускает переподписанную копию Phoenix со страницей настроек и темами PhoeCord (с фоновой картинкой). Некоторые правила тем делают меньше, чем в Windows. Если Discord пишет \"Build expired\", включите **Продолжать использовать сборку Discord с истёкшим сроком** на странице PhoeCord в настройках Discord (по умолчанию выключено).",
        },
        {
          id: "mac-screen-recording",
          q: "На Mac демонстрация экрана пустая, хотя «Запись экрана» включена.",
          a: "macOS привязывает «Запись экрана» и «Мониторинг ввода» к подписи приложения, которое попросило доступ. PhoeCord запускает копию Discord Phoenix, и до этого исправления копия получала новую подпись с каждым обновлением Discord, поэтому переключатель в **Системных настройках → Конфиденциальность и безопасность** оставался включённым, но относился к старой копии. Теперь копия подписана ключом, созданным на вашем Mac, и у неё своё имя для macOS (`dev.phoecord.phoenix.` и двенадцать символов), так что разрешение, выданное один раз, переживает обновления. После обновления macOS спросит его ещё раз, а Discord может попросить войти заново. Если переключатель включён, а демонстрация всё равно пустая: закройте Discord, выполните в Терминале `tccutil reset ScreenCapture com.hnc.Discord` (если PhoeCord уже подписывает копию, подставьте имя, которое выводит `defaults read \"$HOME/Library/Application Support/phoecord/phoenix-macos/Discord.app/Contents/Info\" CFBundleIdentifier`), запустите Discord через PhoeCord, начните демонстрацию и разрешите доступ снова.",
        },
        {
          id: "mac-left-speaker",
          q: "На MacBook в звонке левый динамик играет в полную громкость, и собеседники слышат эхо.",
          a: "Приложение самого Discord во время звонка играет левый динамик MacBook тише, потому что рядом с ним микрофон. В копии Discord Phoenix, которую запускает PhoeCord, этого может не происходить. Копия подписана на вашем Mac, это не подписанное приложение Discord; какое именно отличие на это влияет, пока неизвестно. Пока используйте наушники или внешний микрофон либо запускайте Discord для звонка без PhoeCord. Оставьте **Эхоподавление** включённым в **Настройки пользователя → Голос и видео**.",
        },
        {
          id: "theme-no-change",
          q: "Я выбрал тему PhoeCord, и ничего не изменилось.",
          a: "Проверьте цветовую тему самого Discord в **Настройки → Внешний вид**. Цветовая тема Nitro (например, Midnight Blurple) рисует свои фоны поверх палитры PhoeCord, поэтому тема загружается, но почти не видна. Переключите Discord на **Тёмную** или **Светлую**. Когда PhoeCord это видит, он пишет об этом на своей странице «Темы».",
        },
        {
          id: "own-css",
          q: "Можно ли писать свой CSS или поставить тему по ссылке?",
          a: "Да, и то и другое с 1.6.0, на странице тем PhoeCord. В быстром CSS пишут свои правила для Phoenix, это не CSS из Vencord. По шагам: [темы и свой CSS](/ru/guides/themes-and-quick-css).",
        },
        {
          id: "portable",
          q: "Есть ли портативная версия?",
          a: "У этого форка нет. PhoeCord Portable это загрузка исходного проекта с его сборкой и системой плагинов; этот форк ставится установщиком (или архивом CLI) со [страницы скачивания](/ru/download). Сам портативный режим (`portable.txt` рядом с программой) в этой сборке работает.",
        },
        {
          id: "languages",
          q: "На каких языках он работает?",
          a: "Установщик, окно и страницы PhoeCord в Discord есть на английском, русском, польском (с 1.0.8), испанском (с 1.4.1), турецком (с 1.5.6), индонезийском (с 1.6.3), арабском и японском: выбирается язык системы, сменить можно в настройках. Этот сайт, включая [инструкции](/ru/guides), на английском, русском и турецком.",
        },
        {
          id: "move",
          q: "Как перенести всё на другой компьютер?",
          a: "Одним файлом резервной копии из раздела PhoeCord в настройках Discord. По шагам: [перенос PhoeCord](/ru/guides/move-settings).",
        },
      ],
    },
    {
      id: "problems",
      title: "Что-то сломалось",
      items: [
        {
          id: "connecting",
          q: "Discord вечно «подключается».",
          a: "Это собственное соединение Discord, которого PhoeCord не касается. Проверьте интернет, полностью закройте Discord и запустите его снова ярлыком **Discord Phoenix (PhoeCord)**. Если другие сайты тоже не открываются, дело в вашей сети.",
        },
        {
          id: "browser-works",
          q: "В браузере работает, в приложении нет.",
          a: "Полностью закройте Discord и запустите его через PhoeCord (ярлык **Discord Phoenix (PhoeCord)** или окно PhoeCord). Собственный ярлык Discord запускает Phoenix без PhoeCord.",
        },
        {
          id: "broke-after-update",
          q: "Темы сломались после обновления Discord.",
          a: "Сначала запустите Discord ярлыком **Discord Phoenix (PhoeCord)**. Если Discord открывается без тем и страницы настроек PhoeCord, новая сборка пока не поддерживается: это ожидаемо, и обновление PhoeCord принесёт поддержку. Настройки и темы в любом случае сохраняются.",
        },
        {
          id: "no-access",
          q: "Discord открывается с экраном «No Access».",
          a: "Обновите PhoeCord (он обновляется сам, либо поставьте новый файл поверх старого) и запускайте Discord ярлыком **Discord Phoenix (PhoeCord)**. Если экран остался, пришлите `%LOCALAPPDATA%\\PhoeCord\\loader.log`.",
        },
        {
          id: "no-notifications",
          q: "На новые сообщения нет ни уведомления, ни звука.",
          a: "В Windows на аккаунтах, которым сам Discord не открыл Phoenix, Discord придерживал эти уведомления. PhoeCord 1.4.4 их пропускает: обновите его и перезапустите Discord. Если их всё ещё нет, проверьте настройки уведомлений Discord, заглушённые каналы и режим «Не беспокоить», затем пришлите строку из `%LOCALAPPDATA%\\PhoeCord\\loader.log`, которая начинается с `message_alerts:`.",
        },
        {
          id: "not-available",
          q: "Phoenix показывает «This app isn't available for your account».",
          a: "Phoenix запущен без PhoeCord. Закройте его и запустите из окна PhoeCord или ярлыком **Discord Phoenix (PhoeCord)** (собственный ярлык Discord запускает Phoenix без PhoeCord).",
        },
        {
          id: "crash",
          q: "Клиент падает при запуске с загрузчиком.",
          a: "Один раз запустите его обычным способом: `phoecord launch --channel phoenix --gate-only`. Потом пройдите [Discord не запускается](/ru/guides/discord-does-not-start).",
        },
        {
          id: "update-refused",
          q: "Обновление отклонено.",
          a: "Ничего не установлено, и так задумано: загрузка не совпала с `SHA256SUMS`, либо `SHA256SUMS` не подписан ни одним из ключей релизов PhoeCord. **PhoeCord 0.10.3 и старше** знают только первый ключ и не могут проверить релизы начиная с 1.0.0 (\"SHA256SUMS.minisig does not verify with PhoeCord's key\"): один раз поставьте последнюю версию этого форка вручную со [страницы скачивания](/ru/download), дальше обновления снова ставятся сами. Иначе выполните `phoecord upgrade` ещё раз; если снова отказ, сообщите приватно, указав релиз и имя файла.",
        },
        {
          id: "green-stream",
          q: "Чужие трансляции зелёные или в полосах.",
          a: "**Linux:** на новой графике Intel (Xe2 и новее) драйвер хранит кадры стрима сжатыми, а Discord читает их как обычные: картинка зеленеет. Это собственный баг Discord, он есть и без PhoeCord. Полностью закройте Discord и запустите его с выключенным для него сжатием: `INTEL_DEBUG=noccs phoecord launch`. **Windows:** об этом сообщали и владельцы карт AMD и Intel. Обновите графический драйвер с сайта производителя и перезапустите Discord. Если картинка всё ещё зелёная, полностью закройте Discord, запустите его собственным ярлыком Discord (то есть без PhoeCord), посмотрите стрим ещё раз и напишите мне, что вы увидели, вашу карту, версию драйвера и видеокодек стрима (в информации о стриме).",
        },
        {
          id: "blank-emoji",
          q: "На Windows вместо эмодзи пустые места.",
          a: "Phoenix на Windows рисует только цветные эмодзи из наложенных слоёв, как в родном шрифте эмодзи Windows. Если этот шрифт заменили другим, например эмодзи в стиле Apple, его эмодзи выходят пустыми. Признаком может быть `seguiemj_0.ttf` рядом с `seguiemj.ttf` в `C:\\Windows\\Fonts`. Это ограничение самого клиента, а PhoeCord шрифты не меняет: удалите шрифт-замену и перезапустите Discord.",
        },
        {
          id: "unknown-dock-icon",
          q: "GNOME на Wayland показывает в доке значок «Unknown».",
          a: "Это собственное окно Discord: на Wayland Discord прячет его, не закрывая, и GNOME показывает его без имени. Без PhoeCord это тоже бывает, так что исправлять должен Discord. А пока полностью закройте Discord и запустите его без Wayland: `env -u WAYLAND_DISPLAY phoecord launch`.",
        },
        {
          id: "rtl-names",
          q: "Имя на арабском или иврите наезжает на тег сервера и время.",
          a: "Это собственный баг Discord в том, как Phoenix рисует имена справа налево в заголовке сообщения, и он есть и без PhoeCord, поэтому исправление должно прийти от Discord. Пока что в личных сообщениях можно использовать собственный ник друга в Discord.",
        },
        {
          id: "ime-stream-preview",
          q: "Корейский или другой IME-ввод ломается, пока в ЛС играет превью стрима.",
          a: "PhoeCord не обрабатывает ввод через IME, поэтому это похоже на собственное поведение Discord. Чтобы проверить, закройте Discord и один раз запустите его обычным способом: `phoecord launch --channel phoenix --gate-only`. Если ввод всё равно ломается, пишите текст в другой программе и вставляйте его или печатайте после остановки предпросмотра.",
        },
        {
          id: "amd-stream-flash",
          q: "Чужой стрим мигает на AMD RX 560 или RX 580.",
          a: "Рисование стрима это работа Discord и графического драйвера, поэтому проблема, похоже, между ними. Установите последний драйвер для вашей карты с amd.com и перезапустите компьютер. Чтобы проверить, что тема и анимированный фон ни при чём, один раз запустите Discord обычным способом: `phoecord launch --channel phoenix --gate-only`. Если мигает и там, сообщите в Discord, указав карту и версию драйвера.",
        },
        {
          id: "second-account-online",
          q: "Второй аккаунт виден в сети, пока я сижу в этом.",
          a: "Так работает Discord Phoenix: он держит каждый аккаунт, добавленный в один Discord, подключённым в фоне, в сети и отошедшим. Поэтому звонок продолжается при переключении аккаунтов. Чтобы держать аккаунты отдельно, выйдите из второго здесь и дайте ему профиль: второй Discord со своим аккаунтом и данными, открытый рядом с первым. Добавьте его в окне PhoeCord в **Настройки** > **Профили** (или `phoecord profiles add <name>`), откройте его ярлык **Discord (PhoeCord, <name>)** и войдите там сами. Чтобы только спрятать аккаунт, поставьте ему статус «Невидимка», пока вы на нём. Подробнее: [профили](/ru/wiki/launch#profiles).",
        },
        {
          id: "logs",
          q: "Где логи?",
          a: "Нажмите **Собрать логи** на первой вкладке окна PhoeCord (Windows и Mac): в загрузках появится zip, где токены, cookie, почта и ID скрыты настолько, насколько PhoeCord умеет; просмотрите его сами, прежде чем кому-то отправлять. На Linux файлы берут вручную. По шагам: [как собрать логи](/ru/guides/collect-logs). Какой лог за что отвечает: [файлы и логи](/ru/wiki/files#logs).",
        },
        {
          id: "report-bug",
          q: "Как сообщить об ошибке?",
          a: "Откройте [issue](" + REPO + "/issues) или спросите в [Discord](" + DC + "). Укажите, когда началось (UTC), ваш клиент Discord и его версию, версию PhoeCord, что видите и что пишет лог.",
        },
      ],
    },
    {
      id: "plugins",
      title: "Темы и помощь",
      items: [
        {
          id: "own-plugin",
          q: "Можно ли написать свой плагин?",
          a: "Нет. В PhoeCord нет системы плагинов, и чужой код он не загружает. Сделать можно тему: цвета, фон и правила Quick CSS. См. [темы и свой CSS](/ru/guides/themes-and-quick-css).",
        },
        {
          id: "contribute",
          q: "Как принять участие в разработке?",
          a: "Форк, ветка, pull request: см. [CONTRIBUTING.md](" + REPO + "/blob/main/CONTRIBUTING.md). Темы, тесты, фикстуры, документация и исследования открыты для всех. Каждый pull request проверяет и вливает Nanda.",
        },
        {
          id: "catalog",
          q: "Как поделиться своей темой?",
          a: "Отправьте файл темы или ссылку на него в [наш Discord](" + DC + "). Другие добавят её на странице «Темы» по ссылке.",
        },
      ],
    },
  ],
  tr: [
    {
      id: "basics",
      title: "Temel bilgiler",
      items: [
        {
          id: "what-is-phoecord",
          q: "PhoeCord nedir?",
          a: "PhoeCord, Discord'un yerel masaüstü istemcisi (Rust ve GPUI ile yazılmış Project Phoenix) için ücretsiz ve açık kaynaklı bir moddur. Phoenix'in içine temalar, Quick CSS ve kendi ayar sayfasını ekler. Eklentisi yoktur ve trafiğine hiç girmez. Lisans: GPL-3.0-or-later.",
        },
        {
          id: "what-is-phoenix",
          q: "Discord Phoenix nedir?",
          a: "Phoenix, Discord'un yeni yerel masaüstü istemcisi: JavaScript uygulaması değil, Rust ile yazılıp derlenmiş bir program. Vencord bu yüzden onu değiştiremiyor, PhoeCord da bu yüzden Vencord'dan farklı çalışıyor.",
        },
        {
          id: "vs-vencord",
          q: "PhoeCord'un Vencord'dan farkı ne?",
          a: "Vencord, Electron içindeki JavaScript'i yamalar ve eklenti ekler. Phoenix'te yamalayacak JavaScript yok ve PhoeCord hiç eklenti eklemez: Phoenix'in içindeki küçük bir yükleyici temanızı ve Quick CSS'inizi uygular, PhoeCord'un ayar sayfalarını ekler. Vencord temaları dönüştürülür; Vencord eklentileri gelmez.",
        },
        {
          id: "ordinary-discord",
          q: "Şu an kullandığım Discord'da (Electron) çalışır mı?",
          a: "Hayır. PhoeCord yalnızca Discord Phoenix'in içinde çalışır: Windows, Linux ve Apple Silicon işlemcili Mac'te. Android veya iPhone sürümü de yok.",
        },
        {
          id: "free",
          q: "Ücretsiz mi?",
          a: "Evet, tamamen. Reklam yok, hesap yok, abonelik yok. Kod GPL-3.0-or-later lisanslı.",
        },
        {
          id: "who",
          q: "Kim yapıyor?",
          a: "PhoeCord'u, başında Nanda'nın olduğu Cheterin Group yapıyor, GitHub'dan katkıda bulunanlar da var. [Ekip](/tr/credits) sayfasına bak.",
        },
        {
          id: "official",
          q: "Resmi mi, Discord ile bağlantısı var mı?",
          a: "Hayır. PhoeCord resmi değildir; Discord Inc. veya Zed Industries ile bağlantısı yoktur, onlar tarafından onaylanmaz ve desteklenmez.",
        },
      ],
    },
    {
      id: "safety",
      title: "Güvenlik ve kurallar",
      items: [
        {
          id: "ban",
          q: "Kullandığım için banlanabilir miyim?",
          a: "Discord istemcisini değiştirmek, diğer bütün istemci modları gibi Discord'un Hizmet Koşulları'na aykırıdır. Discord, kullanan bir hesabı sınırlayabilir, askıya alabilir veya yasaklayabilir. PhoeCord'u kurarken bu riski kabul edersin; ekip yasaklanan bir hesabı geri getiremez. PhoeCord'da eklenti yoktur ve kendi başına hesabında bir şey yapmaz, bu yüzden izi küçüktür ama risk sıfır değildir.",
        },
        {
          id: "data",
          q: "PhoeCord verilerimi topluyor mu? Telemetri var mı?",
          a: "Telemetri yok, analiz yok, hesap yok ve geliştiricilere hiçbir şey gönderilmez. PhoeCord'un kendisi internete şunlar için çıkar: GitHub'da güncelleme denetimi, yalnızca bu fork'un deposunda ve aynasız (en çok saatte bir, kapatabilirsin), PhoeCord'un kurduğu bir Phoenix'i başlatırken Discord sunucularındaki daha yeni bir Discord Phoenix sürümü (Windows) ve bir tema veya simge paketi kurarken (ve bağlantı olan tema resmi) kendi sitesinden. Tam liste: [ağdan neler geçer](/tr/wiki/privacy#network).",
        },
        {
          id: "certificate",
          q: "Sertifika kuruyor mu?",
          a: "Hayır. PhoeCord proxy çalıştırmaz, sertifika kurmaz ve trafiğine hiç girmez. Discord internetle, PhoeCord olmasaydı nasıl konuşacaksa öyle konuşur. Eski sürümler yerel bir sertifika bırakırdı; kaldırma onu da siler.",
        },
        {
          id: "token",
          q: "PhoeCord parolamı veya token'ımı okuyabilir mi?",
          a: "Parolanı hiç sormaz, token'ını okumaz ve saklamaz. Discord API'sini çağıracak eklenti olmadığı için kimsenin ona ihtiyacı yok.",
        },
        {
          id: "fingerprint-lock",
          q: "Discord'u parmak izimle kilitleyebilir miyim?",
          a: "Evet, Windows ve macOS'ta: Discord içindeki PhoeCord ayar sayfasında **parmak izi kilidini** aç (varsayılanı kapalı). O zaman Discord'u PhoeCord üzerinden açmak önce Windows Hello veya Touch ID ister; işletim sisteminin izin verdiği gibi PIN veya parola da olur, açıp kapatmak da orada bir kez sorar. Biyometrik veri PhoeCord'a ulaşmaz. Yalnızca PhoeCord kısayolunu korur: Phoenix'i doğrudan başlatmak veya `config.toml` dosyasını elle düzenlemek yine içeri sokar ve hiçbir şey şifrelenmez. Linux'ta henüz açılamaz.",
        },
        {
          id: "decrypted",
          q: "Trafiğim çözülüyor mu?",
          a: "Hayır. PhoeCord trafiğinin hiçbirini yakalamaz, çözmez veya yeniden yazmaz. Ağda gideni değil, Phoenix'in ekranda çizdiğini değiştirir.",
        },
        {
          id: "genuine",
          q: "İndirdiğim dosyanın gerçek olduğunu nasıl anlarım?",
          a: "Her sürümün bir `SHA256SUMS` dosyası var ve bu dosya PhoeCord'un minisign sürüm anahtarlarından biriyle imzalanır (1.0.0'dan beri ikincisiyle). Dosyanın özetini (hash) `SHA256SUMS` ile karşılaştır, imzayı da `minisign -Vm SHA256SUMS -p update-key-2.pub` ile kontrol et (0.10.4 ve öncesi için `update-key.pub`; ikisi de depodaki `crates/phoecord-installer/` klasöründe). Yalnızca bu sitenin [indirme sayfasından](/tr/download) veya [GitHub sürümleri](" + REPO + "/releases) üzerinden indir.",
        },
        {
          id: "vulnerability",
          q: "Bir güvenlik açığı veya sızıntı buldum. Ne yapmalıyım?",
          a: "Özel olarak bildir, asla herkese açık bir issue açma; [SECURITY.md](" + REPO + "/blob/main/SECURITY.md) dosyasında anlatıldığı gibi.",
        },
      ],
    },
    {
      id: "install",
      title: "Kurulum ve güncelleme",
      items: [
        {
          id: "systems",
          q: "Hangi sistemler destekleniyor?",
          a: "Windows 10 ve 11 (x64), macOS 13 Ventura ve sonrası (yalnızca Apple Silicon; Intel Mac'lerde 0.10.1'den beri kaynak koddan derlenir) ve Linux x86_64 (Debian, Ubuntu, Mint için `.deb`; Fedora, openSUSE için `.rpm`; diğer dağıtımlar için `.AppImage` veya `.flatpak`). Komut satırı arşivi de var. PhoeCord, Discord Phoenix'in içinde Windows'ta, Linux'ta (1.0.0'dan beri, Phoenix Stable) ve Apple Silicon işlemcili macOS'ta (1.2.0'dan beri) çalışır. Android veya iPhone sürümü yok.",
        },
        {
          id: "which-file",
          q: "Hangi dosyayı indirmeliyim?",
          a: "[İndir](/tr/download) sayfası sistemine uygun dosyayı sunar. Bütün dosyalar ve ne yapılacağı: [PhoeCord'u kurmak](/tr/guides/install-phoecord). Intel işlemcili Mac'te [kaynak koddan derlenir](/tr/wiki/development#build).",
        },
        {
          id: "smartscreen",
          q: "Windows \"Windows kişisel bilgisayarınızı korudu\" (\"Windows protected your PC\") diyor. Bu normal mi?",
          a: "Evet. Dosyanın ücretli bir yayıncı sertifikası yok, bu yüzden Windows uyarır. **Ek bilgi**, sonra **Yine de çalıştır** düğmesine bas. Dosyayı önce denetlemek için: [PhoeCord'u kurmak](/tr/guides/install-phoecord).",
        },
        {
          id: "mac-blocked",
          q: "macOS uygulamanın engellendiğini veya \"hasarlı\" olduğunu söylüyor.",
          a: "PhoeCord'un Apple geliştirici sertifikası yok, bu yüzden macOS ilk seferde engeller. **Sistem Ayarları → Gizlilik ve Güvenlik** bölümünde bir kez izin verirsin. Adım adım: [Mac'te Discord Phoenix](/tr/guides/discord-phoenix-mac).",
        },
        {
          id: "antivirus",
          q: "Antivirüsüm `version.dll` dosyasını zararlı sayıyor (Windows Defender: `Trojan:Win32/Posilod`).",
          a: "`version.dll` (PhoeCord'un `loader` klasöründe) PhoeCord'un yükleyicisi, yani Discord Phoenix'in içinde çalışan parçası. Discord, Windows'un kendi `version.dll` dosyası yerine onu yükler, o da Discord'un süreci içinde çalışır. Gerçek zararlı yazılımlar da aynı yöntemi kullandığı için Microsoft'un bulut tabanlı tahmini (addaki `!cl`) bunu yapan her imzasız dosyayı işaretler. Dosyanın özeti (hash) `SHA256SUMS` ile aynıysa bu yanlış bir alarmdır. Üretici düzeltene kadar: Windows Güvenliği → Virüs ve tehdit koruması → **Koruma geçmişi** (Protection history) bölümünden dosyayı geri yükle, sonra `%LOCALAPPDATA%\\PhoeCord` klasörünü **Dışlamalar** (Exclusions) listesine ekle. Üreticiye bildirebilmemiz için sürümü ve algılanan adı [Discord](" + DC + ") üzerinden bize yaz. Özet aynı değilse dosyayı çalıştırma ve bunu özel olarak bildir.",
        },
        {
          id: "self-update",
          q: "Kendini günceller mi?",
          a: "Evet. En çok saatte bir yeni sürüm arar, imzasını denetler ve Discord kapalıyken kurar, sen kullanırken asla. Biri hazır olunca Discord'da bir not çıkar. Daha fazlası: [güncellemeler](/tr/wiki/updates#auto-updates).",
        },
        {
          id: "stop-updates",
          q: "Otomatik güncellemeleri nasıl durdururum?",
          a: "Penceredeki Ayarlar'da \"Güncellemeleri otomatik kur\" seçeneğini kapat veya `config.toml` dosyasına `[update] auto = false` yaz. `phoecord upgrade`, sen istediğinde yine kontrol eder.",
        },
        {
          id: "update-by-hand",
          q: "Elle nasıl güncellerim?",
          a: "Yeni dosyayı eskisinin üstüne kur; ayarların ve temaların kalır. Adım adım: [PhoeCord'u güncellemek](/tr/guides/update-phoecord). GitHub açılmıyorsa aynı dosyalar bu sitenin [indirme sayfasında](/tr/download#mirror) da var.",
        },
        {
          id: "uninstall",
          q: "Nasıl kaldırırım?",
          a: "Windows'ta Yüklü uygulamalar üzerinden. Linux ve Mac'te önce PhoeCord penceresindeki kaldırma düğmesine bas, programı ondan sonra sil. Ne gider, ne kalır: [PhoeCord'u kaldırmak](/tr/guides/uninstall-phoecord).",
        },
      ],
    },
    {
      id: "using",
      title: "Kullanım",
      items: [
        {
          id: "get-phoenix",
          q: "Discord Phoenix'i nasıl edinirim?",
          a: "Discord ayarlarında **Phoenix** sayfası varsa orada **Switch to Phoenix** düğmesine bas. Yoksa Windows ve Linux'ta PhoeCord, Discord Phoenix'i senin için kurar. Adım adım: [Discord Phoenix'i kurmak](/tr/guides/get-discord-phoenix). Sonra onu hep **Discord Phoenix (PhoeCord)** kısayoluyla aç.",
        },
        {
          id: "builds",
          q: "Hangi Discord Phoenix sürümleri destekleniyor?",
          a: "Windows'ta: **Stable " + STABLE + "** (varsayılan; Discord'un erken erişim Phoenix'i de budur, **Discord Phoenix (PhoeCord)** kısayoluyla açılır); daha eski " + list(STABLE_OLDER, "tr") + " sürümleri de çalışır; ve **Canary** " + list(CANARY, "tr") + " (" + list(CANARY_FILES_ONLY, "tr") + " yalnızca Discord dosyalarında denetlendi, çalışan istemcide değil). Linux'ta: aynı Stable sürümleri. macOS'ta (Apple Silicon): Stable " + list(MACOS, "tr") + ". Yeni bir sürüm genellikle hemen çalışır, çünkü PhoeCord hook'larını Discord'un kendi kodunda bulur; bulamazsa Discord, PhoeCord güncellemesine kadar temaları ve ayar sayfası olmadan açılır. Geliştirme sürümleri desteklenmez.",
        },
        {
          id: "start-discord",
          q: "Discord'u PhoeCord ile nasıl başlatırım?",
          a: "**Discord Phoenix (PhoeCord)** kısayoluyla (kısayol kaybolursa PhoeCord yeniden yapar; masaüstündekini geri getirmemek için PhoeCord penceresinin Ayarlar bölümünde **Masaüstünde kısayol bırak** anahtarını kapat, güncellemeler ve Phoenix kurulumları bunu 1.4.0'dan beri dikkate alır) veya PhoeCord penceresindeki **Discord'u aç** düğmesiyle. Terminalden: `phoecord launch --channel phoenix` (`--release stable|canary`, varsayılan Stable; `--build latest` önce en yeni sürümü indirir).",
        },
        {
          id: "what-works",
          q: "Phoenix'te neler çalışıyor?",
          a: "Discord ayarlarında PhoeCord'un kendi bölümü (**Temalar**, **Yedekleme ve geri yükleme** ve ayar sayfası), ekranda temalar ve Quick CSS, Windows'ta hareketli arka planlar. Liste bu kadar: eklenti yok.",
        },
        {
          id: "not-yet",
          q: "Henüz ne çalışmıyor?",
          a: "Bazı tema kuralları Linux ve macOS'ta Windows'taki kadar iş görmez; hangileri olduğu [temalar sayfasında](/tr/wiki/themes) yazar. Üye listesindeki bir satıra tıklamak profil de menü de açmaz: bu Phoenix'in kendi sorunu (PhoeCord olmadan da olur), bu yüzden bir mesajın yazarına tıkla veya DM'i aç. Yeni bir Canary, destek gelene kadar PhoeCord'un ekran katmanı olmadan başlayabilir.",
        },
        {
          id: "linux",
          q: "PhoeCord, Linux'taki Discord Phoenix'te çalışır mı?",
          a: "Evet, 1.0.0'dan beri, Discord Phoenix **Stable** (x86_64) üzerinde: " + list([STABLE, ...STABLE_OLDER], "tr") + ". `.deb` veya `.rpm` kur (1.6.12'den beri imzalı `.rpm` için önce anahtarı ekle: `sudo rpm --import https://raw.githubusercontent.com/Ebbline1013/phoecord/main/packaging/phoecord-rpm.asc`), başka bir dağıtımda `.AppImage` veya `.flatpak` kullan (Flatpak, PhoeCord'u kullanıcı klasörüne kopyalar ve korumalı alanın dışında çalıştırır), uygulama menüsünden **PhoeCord** programını aç, **PhoeCord'u kur** düğmesine bas ve Discord'u **Discord Phoenix (PhoeCord)** girişiyle başlat. Temalar, Quick CSS ve ayar sayfaları orada çalışır. Linux'ta olmayanlar: hareketli arka planlar ve birkaç tema öğe kuralı. Phoenix'in kendisinin `libxkbcommon-x11` paketine ihtiyacı var.",
        },
        {
          id: "settings-place",
          q: "Ayarlarım nerede?",
          a: "PhoeCord'un ayar klasöründeki `config.toml` dosyasında: Windows'ta `%APPDATA%\\phoecord`, Linux'ta `~/.config/phoecord`, Mac'te `~/Library/Application Support/phoecord`. Bunları PhoeCord penceresinde veya Discord ayarlarındaki PhoeCord bölümünde değiştirirsin. Bütün dosyalar: [dosyalar ve günlükler](/tr/wiki/files).",
        },
        {
          id: "from-vencord",
          q: "Vencord temamı taşıyabilir miyim?",
          a: "Evet. Bir CSS temasından renkleri ve Discord'un ana bölümlerindeki kuralları gelir. Vencord eklentileri ve ayarları gelmez: PhoeCord'da eklenti yok. Adım adım: [Discord Phoenix için Vencord](/tr/guides/vencord-for-discord-phoenix).",
        },
        {
          id: "sign-in",
          q: "Windows açılışında Discord PhoeCord olmadan açılıyor.",
          a: "PhoeCord, 1.0'dan beri Discord'un kendi otomatik başlatmasının yerine \"Windows açılışında Discord'u PhoeCord ile aç\" seçeneğini koyar (varsayılan olarak açık; PhoeCord uygulamasının Ayarlar'ında bir anahtar veya `phoecord autostart discord on|off`). Discord'un kendi \"Open Discord\" ayarı girdisini geri koyarsa PhoeCord bir sonraki başlayışında onu yine kaldırır. İkisi yarışmasın diye Discord'un kendi ayarlarında \"Open Discord\" kapalı kalsın.",
        },
        {
          id: "vpn",
          q: "VPN ile veya bir proxy arkasında kullanabilir miyim?",
          a: "Evet, ayarlayacak bir şey de yok. PhoeCord trafiğine hiç girmez, bu yüzden VPN'in veya proxy'n Discord'u PhoeCord olmasaydı nasıl işleyecekse öyle işler.",
        },
        {
          id: "other-mods",
          q: "Diğer modlarla birlikte çalışır mı?",
          a: "Phoenix'te, kendi yükleyicisinin yanında başka bir modun DLL'ini de yükleyebilir: `phoecord launch --channel phoenix --also-inject <DLL>` (birden fazla kez yazılabilir) veya `config.toml` dosyasındaki `[phoenix] also_inject`.",
        },
        {
          id: "discord-updated",
          q: "Discord, Phoenix'i güncelledi ve PhoeCord kayboldu. Ne yapmalıyım?",
          a: "Discord'u tamamen kapat (sistem tepsisi dahil) ve **Discord Phoenix (PhoeCord)** kısayoluyla başlat: her zaman en yeni Phoenix'i PhoeCord ile başlatır. O sürüm henüz desteklenmiyorsa Discord, sonraki PhoeCord güncellemesine kadar temaları ve ayar sayfası olmadan açılır.",
        },
        {
          id: "newest-phoenix",
          q: "En yeni Phoenix'i nasıl alırım?",
          a: "Erken erişim Phoenix'ini Discord kendisi günceller, kısayol da yenisini başlatır. PhoeCord'un kurduğu Phoenix ise kendi sürüm kanalını kendiliğinden izler: her başlatmada daha yeni bir sürüm arar, onu arka planda indirir (Discord'un SHA-256 değeriyle kontrol ederek) ve PhoeCord'un kontrolünden geçince bir dahaki sefere kullanır; o zamana kadar öncekinde kalırsın. Uygulamada **Kur** sekmesindeki **Discord sürümü** kartında **Stable** veya **Canary** seç ve **… sürümüne güncelle** düğmesine bas; terminalde `phoecord launch --channel phoenix --release canary --build latest`.",
        },
        {
          id: "gate-only",
          q: "Gate-only nedir?",
          a: "Ekranda PhoeCord'dan hiçbir şey olmadan başlatılan Phoenix (PhoeCord'un kurduğu bir Phoenix'te yalnızca erişim ekranını geçme kısmı kalır). PhoeCord bunu, hook'larını bulamadığı bir Discord sürümünde (örneğin yeni bir Canary) kendisi yapar, böylece yeni sürüm yine açılır. `phoecord launch` komutunda `--gate-only` var.",
        },
        {
          id: "theme-updates",
          q: "Temalar kendiliğinden güncellenir mi?",
          a: "PhoeCord ile gelen temalar 1.0.5'ten beri güncellenir (Default, High Contrast, Light, Midnight; 1.3.9'dan beri ClearVision, system24 ve dört Catppuccin çeşidi; 1.4.1'den beri Cyberpunk; 1.4.4'ten beri Modern Glass ve Modern Glass Light; 1.6.0'dan beri Dark Matter, Discord+ ve NotAnotherAnimeTheme): PhoeCord daha yeni bir hâliyle geldiyse ve dosyayı düzenlemediysen, tema bir sonraki başlatmada değiştirilir. Düzenlediğin tema olduğu gibi kalır; yenisini almak için temalar klasöründeki `high-contrast.toml` veya `light.toml` dosyasını sil. Yeni eklenen bir tema (örneğin Cyberpunk), daha önce silmediysen Temalar sayfasında kendiliğinden çıkar. 1.2.0'dan beri Midnight, Midnight'ın düzenini de getirir (yuvarlak köşeli adalar, küçük kullanıcı paneli, nokta biçiminde pencere düğmeleri): Discord'un **Ayarlar → Görünüm** sayfası **Koyu** iken onu PhoeCord'un Temalar sayfasından seç.",
        },
        {
          id: "mac",
          q: "PhoeCord, macOS'taki Discord Phoenix'te çalışır mı?",
          a: "Evet, Apple Silicon üzerinde. Ekran kısmı orada 1.2.0'dan beri çalışıyor (Discord Phoenix Stable " + list(MACOS, "tr") + "): `phoecord launch --channel phoenix` veya kurulumun yaptığı `~/Applications` içindeki `Discord <channel> (PhoeCord)` uygulaması, Phoenix'in yeniden imzalanmış bir kopyasını PhoeCord ayar sayfası ve temalarıyla (arka plan resmiyle) başlatır. Bazı tema kuralları Windows'taki kadar iş görmez. Discord \"Build expired\" derse Discord ayarlarındaki PhoeCord sayfasında **Süresi dolmuş bir Discord sürümünü kullanmaya devam et** anahtarını aç (varsayılan kapalı).",
        },
        {
          id: "mac-screen-recording",
          q: "Mac'te Ekran Kaydı açık olduğu hâlde ekran paylaşımı boş görünüyor.",
          a: "macOS, Ekran Kaydı ve Girdi İzleme iznini izni isteyen uygulamanın imzasına bağlar. PhoeCord, Discord Phoenix'in bir kopyasını başlatır ve bu düzeltmeye kadar kopya her Discord güncellemesinde yeni bir imza alıyordu; bu yüzden **Sistem Ayarları → Gizlilik ve Güvenlik** içindeki anahtar açık kalsa da eski kopyaya aitti. Artık kopya Mac'inizde oluşturulan bir anahtarla imzalanır ve macOS için kendi adı vardır (`dev.phoecord.phoenix.` ve on iki karakter), böylece bir kez verilen izin güncellemelerden sonra da kalır. Güncellemeden sonra macOS izni bir kez daha ister ve Discord yeniden giriş yapmanızı isteyebilir. Anahtar açıkken paylaşım hâlâ boşsa: Discord'u kapatın, Terminal'de `tccutil reset ScreenCapture com.hnc.Discord` komutunu çalıştırın (kopyayı zaten imzalayan bir PhoeCord'da `defaults read \"$HOME/Library/Application Support/phoecord/phoenix-macos/Discord.app/Contents/Info\" CFBundleIdentifier` komutunun yazdığı adı kullanın), Discord'u PhoeCord ile başlatın, ekranınızı paylaşın ve izni yeniden verin.",
        },
        {
          id: "mac-left-speaker",
          q: "MacBook'ta aramada sol hoparlör tam seste çalıyor ve karşıdakiler yankı duyuyor.",
          a: "Discord'un kendi uygulaması arama sırasında MacBook'un sol hoparlörünü daha kısık çalar, çünkü mikrofon onun yanındadır. PhoeCord'un başlattığı Discord Phoenix kopyasında bu olmayabilir. Kopya senin Mac'inde imzalanır, Discord'un imzalı uygulaması değildir; farkı bunun hangi kısmının yarattığı henüz bilinmiyor. O zamana kadar kulaklık ya da harici mikrofon kullan veya arama için Discord'u PhoeCord olmadan başlat. **Kullanıcı Ayarları → Ses ve Görüntü** içindeki **Yankı Engelleme** açık kalsın.",
        },
        {
          id: "theme-no-change",
          q: "Bir PhoeCord teması seçtim ama hiçbir şey değişmedi.",
          a: "**Ayarlar → Görünüm** sayfasında Discord'un kendi renk temasına bak. Bir Nitro renk teması (örneğin Midnight Blurple) PhoeCord'un renklerinin üzerine kendi arka planlarını çizer, yani tema yüklenir ama neredeyse hiç görünmez. Discord'u **Koyu** veya **Açık** temaya geçir. PhoeCord bunu fark ederse Temalar sayfasında söyler.",
        },
        {
          id: "own-css",
          q: "Kendi CSS'imi yazabilir veya bağlantıdan tema kurabilir miyim?",
          a: "Evet, ikisi de 1.6.0'dan beri PhoeCord'un tema sayfasında. Hızlı CSS'e Phoenix için kendi kurallarını yazarsın, Vencord'un CSS'i değildir. Adım adım: [temalar ve kendi CSS'in](/tr/guides/themes-and-quick-css).",
        },
        {
          id: "portable",
          q: "Taşınabilir bir sürümü var mı?",
          a: "Bu fork için yok. PhoeCord Portable, eklenti sistemiyle birlikte asıl projenin sürümünü taşıyan bir indirmedir; bu fork, [İndir](/tr/download) sayfasındaki kurulum dosyasıyla (veya CLI arşiviyle) kurulur. Taşınabilir modun kendisi (`portable.txt` programın yanında) bu sürümde çalışır.",
        },
        {
          id: "languages",
          q: "Hangi dillerde kullanabilirim?",
          a: "Kurulum programı, pencere ve Discord içindeki PhoeCord sayfaları İngilizce, Rusça, Lehçe (1.0.8'den beri), İspanyolca (1.4.1'den beri), Türkçe (1.5.6'dan beri), Endonezyaca (1.6.3'ten beri), Arapça ve Japonca gelir: sistem dili seçilir, ayarlardan değiştirebilirsin. Bu site, [rehberler](/tr/guides) dahil, İngilizce, Rusça ve Türkçe.",
        },
        {
          id: "move",
          q: "Her şeyi başka bir bilgisayara nasıl taşırım?",
          a: "Discord ayarlarındaki PhoeCord bölümünden alınan tek bir yedek dosyasıyla. Adım adım: [PhoeCord'u taşımak](/tr/guides/move-settings).",
        },
      ],
    },
    {
      id: "problems",
      title: "Bir şey bozuldu",
      items: [
        {
          id: "connecting",
          q: "Discord durmadan \"bağlanıyor\" diyor.",
          a: "Bu, PhoeCord'un dokunmadığı Discord'un kendi bağlantısı. İnternetini denetle, Discord'u tamamen kapat ve **Discord Phoenix (PhoeCord)** kısayoluyla yeniden başlat. Başka siteler de açılmıyorsa sorun ağında.",
        },
        {
          id: "browser-works",
          q: "Tarayıcıda çalışıyor ama uygulamada çalışmıyor.",
          a: "Discord'u tamamen kapat ve PhoeCord üzerinden başlat (**Discord Phoenix (PhoeCord)** kısayolu veya PhoeCord penceresi). Discord'un kendi kısayolu Phoenix'i PhoeCord olmadan başlatır.",
        },
        {
          id: "broke-after-update",
          q: "Discord güncellemesinden sonra temalar bozuldu.",
          a: "Önce Discord'u **Discord Phoenix (PhoeCord)** kısayoluyla başlat. Discord, PhoeCord temaları ve ayar sayfası olmadan açılıyorsa yeni sürüm henüz desteklenmiyor demektir: bu beklenen bir durum, PhoeCord güncellemesi desteği getirir. Ayarların ve temaların her durumda korunur.",
        },
        {
          id: "no-access",
          q: "Discord \"No Access\" ekranıyla açılıyor.",
          a: "PhoeCord'u güncelle (kendini günceller, istersen yeni dosyayı eskisinin üzerine kur) ve Discord'u **Discord Phoenix (PhoeCord)** kısayoluyla başlat. Ekran yine çıkıyorsa `%LOCALAPPDATA%\\PhoeCord\\loader.log` dosyasını gönder.",
        },
        {
          id: "no-notifications",
          q: "Yeni mesajlarda bildirim de ses de gelmiyor.",
          a: "Windows'ta, Discord'un kendisinin henüz Phoenix'e almadığı hesaplarda Discord bu bildirimleri tutuyordu. PhoeCord 1.4.4 onları geçiriyor: güncelle ve Discord'u yeniden başlat. Hâlâ gelmiyorsa Discord'un bildirim ayarlarına, susturduklarına ve Rahatsız Etmeyin durumuna bak, sonra `%LOCALAPPDATA%\\PhoeCord\\loader.log` dosyasının `message_alerts:` ile başlayan satırını gönder.",
        },
        {
          id: "not-available",
          q: "Phoenix \"This app isn't available for your account\" diyor.",
          a: "Phoenix, PhoeCord olmadan başlatılmış. Kapat ve PhoeCord penceresinden veya **Discord Phoenix (PhoeCord)** kısayoluyla başlat (Discord'un kendi kısayolu Phoenix'i PhoeCord olmadan açar).",
        },
        {
          id: "crash",
          q: "Yükleyici kuruluyken istemci açılışta çöküyor.",
          a: "Bir kez düz yolla başlat: `phoecord launch --channel phoenix --gate-only`. Sonra [Discord açılmıyor](/tr/guides/discord-does-not-start) rehberini izle.",
        },
        {
          id: "update-refused",
          q: "Bir güncelleme reddedildi.",
          a: "Hiçbir şey kurulmadı ve böyle olması gerekiyor: indirilen dosya `SHA256SUMS` ile eşleşmedi ya da `SHA256SUMS` PhoeCord'un sürüm anahtarlarından biriyle imzalanmamıştı. **PhoeCord 0.10.3 ve öncesi** yalnızca ilk anahtarı tanır ve 1.0.0'dan sonraki sürümleri doğrulayamaz (\"SHA256SUMS.minisig does not verify with PhoeCord's key\"): bu fork'un en son sürümünü bir kez [indirme sayfasından](/tr/download) elle kur, ondan sonra güncellemeler kendiliğinden kurulur. Başka durumlarda `phoecord upgrade` komutunu yeniden çalıştır; yine olmazsa sürümü ve dosya adını yazarak özel olarak bildir.",
        },
        {
          id: "green-stream",
          q: "İzlediğim yayınlar yeşil veya çizgili.",
          a: "**Linux:** yeni Intel grafiklerinde (Xe2 ve sonrası) sürücü, yayın karelerini sıkıştırılmış tutar ve Discord onları düz kare sanır: görüntü yeşil olur. Bu Discord'un kendi hatası, PhoeCord olmadan da olur. Discord'u tamamen kapat ve onun için sıkıştırma kapalı başlat: `INTEL_DEBUG=noccs phoecord launch`. **Windows:** AMD ve Intel kartı olanlar da bildirdi. Grafik sürücüsünü üreticinin sitesinden güncelle ve Discord'u yeniden başlat. Görüntü hâlâ yeşilse Discord'u tamamen kapat, kendi kısayoluyla (yani PhoeCord olmadan) başlat, yayını yeniden izle, sonra ne gördüğünü, kartını, sürücü sürümünü ve yayının video kodeğini (yayın bilgisinde) bana yaz.",
        },
        {
          id: "blank-emoji",
          q: "Windows'ta emojilerin yerinde boşluk var.",
          a: "Windows'ta Phoenix yalnızca katmanlı şekillerden oluşan renkli emojileri çizer, Windows'un kendi emoji yazı tipindeki gibi. O yazı tipi başka biriyle değiştirildiyse, örneğin Apple tarzı emojilerle, onun emojileri boş çıkar. `C:\\Windows\\Fonts` içinde `seguiemj.ttf` yanında bir `seguiemj_0.ttf` bunun işareti olabilir. Bu istemcinin kendi sınırıdır ve PhoeCord yazı tiplerini değiştirmez: yerine konan yazı tipini kaldır ve Discord'u yeniden başlat.",
        },
        {
          id: "unknown-dock-icon",
          q: "Wayland'daki GNOME, dock'ta \"Unknown\" bir simge gösteriyor.",
          a: "O, Discord'un kendi penceresidir: Wayland'da Discord onu kapatmadan gizler ve GNOME onu adsız gösterir. PhoeCord olmadan da olur, yani düzeltme Discord'dan gelmeli. O zamana kadar Discord'u tamamen kapat ve Wayland olmadan başlat: `env -u WAYLAND_DISPLAY phoecord launch`.",
        },
        {
          id: "rtl-names",
          q: "Arapça veya İbranice bir ad, sunucu etiketinin ve saatin üstüne biniyor.",
          a: "Bu, Phoenix'in mesaj başlığında sağdan sola yazılan adları çizme biçimindeki Discord'un kendi hatası ve PhoeCord olmadan da oluyor, bu yüzden düzeltme Discord'dan gelmeli. O zamana kadar DM'lerde Discord'un kendi arkadaş takma adını kullanabilirsin.",
        },
        {
          id: "ime-stream-preview",
          q: "Bir DM'de yayın önizlemesi oynarken Korece veya başka bir IME yazımı bozuluyor.",
          a: "PhoeCord, giriş yöntemi birleştirmesini işlemez, bu yüzden bu Discord'un kendi davranışı gibi görünüyor. Denetlemek için Discord'u kapat ve bir kez düz yolla başlat: `phoecord launch --channel phoenix --gate-only`. Yazma orada da bozuluyorsa metni başka bir programda yazıp yapıştır veya önizleme durduktan sonra yaz.",
        },
        {
          id: "amd-stream-flash",
          q: "İzlediğim yayın AMD RX 560 veya RX 580'de yanıp sönüyor.",
          a: "Yayını çizmek Discord'un ve grafik sürücüsünün işi, bu yüzden sorun ikisinin arasında gibi görünüyor. Kartının en yeni sürücüsünü amd.com adresinden kur ve bilgisayarı yeniden başlat. Temanın ve hareketli arka planın ilgisi olmadığını denetlemek için Discord'u bir kez düz yolla başlat: `phoecord launch --channel phoenix --gate-only`. Orada da yanıp sönüyorsa kartını ve sürücü sürümünü belirterek Discord'a bildir.",
        },
        {
          id: "second-account-online",
          q: "Bu hesaptayken diğer hesabım çevrimiçi görünüyor.",
          a: "Discord Phoenix böyle çalışır: tek Discord'a eklenen her hesabı arka planda bağlı, çevrimiçi ve uzakta tutar. Hesap değiştirirken aramanın sürmesi de bu yüzden. Hesapları ayrı tutmak için ikincisinden burada çıkış yap ve ona bir profil ver: kendi hesabı ve verileri olan ikinci bir Discord, birincinin yanında açık. PhoeCord penceresinde **Ayarlar** > **Profiller** bölümünden ekle (veya `phoecord profiles add <name>`), **Discord (PhoeCord, <name>)** kısayolunu aç ve orada kendin giriş yap. Hesabı yalnızca gizlemek için, üzerindeyken durumunu Görünmez yap. Daha fazlası: [profiller](/tr/wiki/launch#profiles).",
        },
        {
          id: "logs",
          q: "Günlükleri nerede bulurum?",
          a: "PhoeCord penceresinin ilk sekmesinde **Günlükleri topla** düğmesine bas (Windows ve Mac): İndirilenler'de token, çerez, e-posta ve kimliklerin PhoeCord'un gizleyebildiği kadar gizlendiği bir zip oluşur; birine göndermeden önce kendin göz at. Linux'ta dosyaları elle alırsın. Adım adım: [günlükleri toplamak](/tr/guides/collect-logs). Hangi günlük ne: [dosyalar ve günlükler](/tr/wiki/files#logs).",
        },
        {
          id: "report-bug",
          q: "Hatayı nasıl bildiririm?",
          a: "Bir [issue](" + REPO + "/issues) aç veya [Discord](" + DC + ") sunucumuzda sor. Ne zaman başladığını (UTC), Discord istemcini ve sürümünü, PhoeCord sürümünü, ne gördüğünü ve günlükte ne yazdığını belirt.",
        },
      ],
    },
    {
      id: "plugins",
      title: "Temalar ve yardım",
      items: [
        {
          id: "own-plugin",
          q: "Kendi eklentimi yazabilir miyim?",
          a: "Hayır. PhoeCord'da eklenti sistemi yok ve başkalarının kodunu yüklemez. Yapabileceğin şey tema: renkler, arka plan ve Quick CSS kuralları. Bkz. [temalar ve kendi CSS'in](/tr/guides/themes-and-quick-css).",
        },
        {
          id: "contribute",
          q: "Nasıl katkıda bulunurum?",
          a: "Depoyu fork'la, bir dal aç, pull request gönder: [CONTRIBUTING.md](" + REPO + "/blob/main/CONTRIBUTING.md) dosyasına bak. Temalar, testler, test verileri, belgeler ve araştırma herkese açık. Her pull request'i bu fork'un sahibi inceler ve birleştirir.",
        },
        {
          id: "catalog",
          q: "Temamı nasıl paylaşırım?",
          a: "Tema dosyasını veya bağlantısını [Discord sunucumuzda](" + DC + ") gönder. Başkaları bağlantıdan Temalar sayfasına ekler.",
        },
      ],
    },
  ],
};
