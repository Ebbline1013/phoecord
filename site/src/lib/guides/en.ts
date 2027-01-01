import type { Guide } from "./types.ts";
import { MACOS, STABLE, STABLE_OLDER, list } from "../builds.ts";

const DC = "https://discord.gg/dV3pVd2aDY";
const SHORTCUT = "**Discord Phoenix (PhoeCord)**";

export const en: Guide[] = [
  {
    slug: "vencord-for-discord-phoenix",
    title: "Vencord for Discord Phoenix",
    description: "Vencord cannot run in Discord Phoenix. How to move your theme to PhoeCord, what Quick CSS can do there, and what will not come with you.",
    lead: "Vencord itself does not run in Phoenix. Here is how to take your theme with you, and what you will miss.",
    sections: [
      {
        title: "Why Vencord does not work in Phoenix",
        blocks: [
          { p: "Vencord changes the JavaScript of the ordinary Discord app. Phoenix is a compiled Rust program and has no JavaScript to change, so there is nothing for Vencord to hook into." },
          { p: "PhoeCord is a separate, free mod made for Phoenix: themes, Quick CSS and its own settings page inside the client. It has no plugins and never sits in your traffic. It is not made by Vencord's team." },
        ],
      },
      {
        title: "Move your theme",
        howto: true,
        blocks: [
          { ol: [
            `Open Discord with the ${SHORTCUT} shortcut and go to Discord's settings.`,
            "At the end of the list on the left find PhoeCord's section and open **{phoenix-sidebar-themes}**.",
            "Press **{phoenix-themes-import}** and pick the theme's `.css` file.",
            "Click the theme in the list. In **Settings → Appearance** Discord itself should be on Dark or Light: a Nitro colour theme paints over PhoeCord's.",
          ] },
          { p: "Only the colours come over. Layout, fonts and other CSS rules do not, because Phoenix is not a web page. Midnight, system24, ClearVision and the four Catppuccin flavours are already in the list, so you do not have to import those." },
        ],
      },
      {
        title: "What you will not find",
        blocks: [
          { ul: [
            "Vencord's plugins do not come over: PhoeCord has no plugin system, in Phoenix or anywhere else.",
            "Vencord's CSS snippets do not work: there is no web page to style. PhoeCord has a Quick CSS of its own since 1.6.0, with [rules for Phoenix](/wiki/themes#quick-css).",
            "Fixes for the web app and the browser's developer tools have nothing to do in Phoenix.",
            "On a Mac some theme rules do less than on Windows and Linux. See [Discord Phoenix on a Mac](/guides/discord-phoenix-mac).",
          ] },
        ],
      },
    ],
    questions: [
      { q: "Can I keep Vencord in my old Discord?", a: "Yes. PhoeCord does not touch Vencord's files, and Phoenix is kept beside the ordinary Discord." },
      { q: "Does PhoeCord work in the ordinary Discord too?", a: "No. PhoeCord works inside Discord Phoenix only: themes, Quick CSS and its settings page." },
      { q: "Do Vencord userplugins work?", a: "No. Their TypeScript code cannot run in Phoenix, and PhoeCord loads no plugins of any kind." },
    ],
  },
  {
    slug: "get-discord-phoenix",
    title: "How to get Discord Phoenix",
    description: "Two ways to get Discord Phoenix: the switch in Discord's settings if you have early access, or an install through PhoeCord if there is no Phoenix page.",
    lead: "Phoenix is Discord's new native desktop client. If Discord offers it to you, one switch is enough. If not, PhoeCord can install it on Windows and Linux.",
    sections: [
      {
        title: "You have early access",
        howto: true,
        blocks: [
          { ol: [
            "Open Discord and go to **User Settings → Phoenix**.",
            "Press **Switch to Phoenix**. Discord restarts as Phoenix.",
          ] },
          { p: "You can switch back on the same page. The switch counts for this PC only. Discord updates this Phoenix itself." },
          { p: `If you want themes in it, [install PhoeCord](/download) and from then on open Discord with the ${SHORTCUT} shortcut. Discord's own shortcut starts Phoenix without PhoeCord.` },
        ],
      },
      {
        title: "There is no Phoenix page in your settings",
        howto: true,
        blocks: [
          { p: "This works on Windows 10 and 11 (x64) and on Linux (x86_64)." },
          { ol: [
            "[Download PhoeCord](/download), install it and open its window.",
            "On the **{gui-tab-install}** tab find the card **{gui-phoenix-install-title}**.",
            "Leave the release on **{gui-dbuild-channel-stable}** and press **{gui-phoenix-install-action|Stable}**. PhoeCord downloads Discord's own package from Discord and checks its SHA-256.",
            "Press **{gui-install-action}** if you have not done so before.",
            `Open Discord with the ${SHORTCUT} shortcut and sign in.`,
          ] },
          { p: "In a terminal: `phoecord phoenix install`. Add `--release canary` for Canary." },
        ],
      },
      {
        title: "On a Mac",
        blocks: [
          { p: "PhoeCord does not install Phoenix on a Mac. You need early access from Discord. After that PhoeCord works in it on Macs with Apple Silicon: see [Discord Phoenix on a Mac](/guides/discord-phoenix-mac)." },
        ],
      },
      {
        title: "Stable or Canary",
        blocks: [
          { p: `Take Stable. Checked with this release of PhoeCord: Stable ${STABLE}. Canary gets changes earlier and breaks more often. Every supported build is listed in the [requirements](/wiki/start#requirements).` },
          { p: "On Windows, when PhoeCord does not know a new build yet, Discord still opens, but without PhoeCord's themes and settings page until PhoeCord is updated." },
        ],
      },
    ],
    questions: [
      { q: "Does Phoenix replace my old Discord?", a: "No. It is kept beside it, and you can go on using the old one." },
      { q: "Discord says \"This app isn't available for your account\".", a: `Phoenix was started without PhoeCord. Close it and open it with the ${SHORTCUT} shortcut or from the PhoeCord window.` },
      { q: "Discord says \"Build expired\".", a: "Discord stops a build 14 days after it was made. Update it: on the **{gui-tab-install}** tab, card **{gui-dbuild-title}**. If there is no newer one, turn on **{phoenix-pc-no-expiry}** on PhoeCord's page in Discord's settings. Discord may still refuse a very old build." },
      { q: "Can I try it without installing anything?", a: "Not with a download of this fork: PhoeCord Portable is an upstream download carrying the upstream build. Install this fork from the [download page](/download); portable mode (`portable.txt` beside the program) then keeps its data in that folder." },
    ],
  },
  {
    slug: "betterdiscord-on-discord-phoenix",
    title: "BetterDiscord themes on Discord Phoenix",
    description: "BetterDiscord plugins do not run in Discord Phoenix, but a theme can bring its colours. How to import one, and what stays behind.",
    lead: "BetterDiscord's plugin files do not run in Phoenix. Themes can bring their colours, and PhoeCord has Quick CSS of its own.",
    sections: [
      {
        title: "What happens to .plugin.js and .theme.css files",
        blocks: [
          { ul: [
            "A `.plugin.js` file is JavaScript for the ordinary Discord app. Phoenix has no JavaScript inside, so the file cannot run there, with PhoeCord or without it.",
            "A `.theme.css` file can be imported. Its colours come over, the rest of the CSS does not.",
            "There is no import of BetterDiscord's plugin list or settings, and PhoeCord has no plugins to turn on.",
          ] },
        ],
      },
      {
        title: "Import a BetterDiscord theme",
        howto: true,
        blocks: [
          { ol: [
            "In Phoenix open Discord's settings, then **{phoenix-sidebar-themes}** in PhoeCord's section.",
            "Press **{phoenix-themes-import}** and pick the `.theme.css` file. The button says Vencord, but both mods use the same kind of file.",
            "Click the imported theme to apply it.",
          ] },
          { p: "A theme made mostly of colours looks close to the original. A theme that moves things around will look like Discord in other colours." },
        ],
      },
    ],
    questions: [
      { q: "Can I use BetterDiscord and PhoeCord on one PC?", a: "Yes. BetterDiscord stays in your ordinary Discord, and PhoeCord works in Phoenix, which is a separate program." },
      { q: "My theme looks wrong after the import.", a: "Only its colours came over. For the rest, PhoeCord's Quick CSS has [rules for Phoenix](/wiki/themes#quick-css); if you are stuck, ask in [our Discord](" + DC + ")." },
    ],
  },
  {
    slug: "discord-phoenix-linux",
    title: "Discord Phoenix on Linux",
    description: "Install Discord Phoenix on Debian, Ubuntu, Mint, Fedora, openSUSE or Arch with PhoeCord: packages, needed libraries, commands, and what does not work.",
    lead: "Phoenix has a Linux version. This page installs it with PhoeCord, names the libraries it needs and says what does not work there yet.",
    sections: [
      {
        title: "What you need",
        blocks: [
          { ul: [
            "A 64-bit Intel or AMD PC (x86_64).",
            "`libxkbcommon-x11`, or Phoenix does not start. Debian, Ubuntu and Mint: `sudo apt install libxkbcommon-x11-0`. Arch: `sudo pacman -S libxkbcommon-x11`.",
          ] },
        ],
      },
      {
        title: "Install it",
        howto: true,
        blocks: [
          { ol: [
            "[Download PhoeCord](/download): the `.deb` for Debian, Ubuntu and Mint, the `.rpm` for Fedora and openSUSE.",
            "Install the file with `sudo apt install ./<file>` or `sudo dnf install ./<file>`.",
            "Open **PhoeCord** from the app menu.",
            "No Phoenix yet? On the **{gui-tab-install}** tab press **{gui-phoenix-install-action|Stable}**. PhoeCord downloads Discord's own Linux package.",
            "Press **{gui-install-action}**.",
            `Close any open Discord and start it with the ${SHORTCUT} entry in the app menu.`,
          ] },
          { p: "Fedora: the `.rpm` is signed with PhoeCord's key. Import the key once, then install. Fedora is moving to refusing packages whose signature it cannot check." },
          { code: "sudo rpm --import https://raw.githubusercontent.com/Ebbline1013/phoecord/main/packaging/phoecord-rpm.asc\nsudo dnf install ./PhoeCord_<version>_x86_64.rpm" },
          { p: "Without the key, or for a release from before the signature: `sudo rpm -U --nosignature ./PhoeCord_<version>_x86_64.rpm`. It installs no missing dependencies by itself and checks no signature, so compare the file with `SHA256SUMS` first." },
          { p: "On Arch and other distributions take the `phoecord-*-linux-x86_64.tar.gz` archive from the [releases](https://github.com/Ebbline1013/phoecord/releases). It is the command line tool without a window:" },
          { code: "phoecord phoenix install             # if there is no Phoenix yet\nphoecord setup\nphoecord launch --channel phoenix" },
        ],
      },
      {
        title: "What works and what does not",
        blocks: [
          { p: `PhoeCord supports Phoenix Stable on Linux: ${list([STABLE, ...STABLE_OLDER], "en")}. Themes, Quick CSS and the settings pages work.` },
          { p: "Not on Linux:" },
          { ul: [
            "Animated backgrounds are Windows only.",
            "A few theme element rules do nothing yet: made hover styles, `::before` and `::after`, and `@font-face` files.",
            "Anything the [themes page](/wiki/themes) calls Windows only.",
          ] },
          { p: "Discord itself is the same program as on Windows; only PhoeCord's on-screen layer differs." },
        ],
      },
      {
        title: "If something is wrong",
        blocks: [
          { ul: [
            "Discord does not start: check `libxkbcommon-x11` first.",
            "Discord never connects: that is Discord's own network path, which PhoeCord does not touch. Check your connection and start Discord again.",
            "Nothing of PhoeCord shows: most likely Discord was started from its own menu entry. If it was not, read `loader.log` in `~/.local/share/phoecord/`.",
          ] },
        ],
      },
    ],
    questions: [
      { q: "Does it work with Discord from Flatpak?", a: "PhoeCord sees a Phoenix that sits in the Flatpak folder, but starting it from outside the sandbox has not been tested. Take the Phoenix that PhoeCord installs." },
      { q: "How is PhoeCord updated on Linux?", a: "The `.deb` and `.rpm` versions look for updates themselves. The PhoeCord window asks for your password to install one. The archive is never updated by itself." },
      { q: "How do I remove it?", a: "Press **{gui-uninstall}** in the PhoeCord window, then run `sudo apt remove phoecord` or `sudo dnf remove phoecord`." },
    ],
  },
  {
    slug: "discord-phoenix-mac",
    title: "Discord Phoenix on a Mac",
    description: "Discord Phoenix with themes on a Mac with Apple Silicon: what you need, how to get past the macOS warnings, and what works there.",
    lead: "PhoeCord works in Phoenix on Macs with Apple Silicon. macOS asks for a few permissions on the way. This page goes through them in order.",
    sections: [
      {
        title: "What you need",
        blocks: [
          { ul: [
            "A Mac with an M1 chip or newer. For Intel Macs there is no ready download, only [building from source](/wiki/development#build).",
            "macOS 13 Ventura or later.",
            "Discord Phoenix from Discord itself: **User Settings → Phoenix → Switch to Phoenix**. PhoeCord cannot install Phoenix on a Mac, so without that page in your settings you have to wait for early access.",
          ] },
        ],
      },
      {
        title: "Install PhoeCord",
        howto: true,
        blocks: [
          { ol: [
            "[Download](/download) the `.dmg` for Apple Silicon and drag **PhoeCord** into **Applications**.",
            "Open PhoeCord. macOS says it cannot verify the app. Press **Done**, not Move to Bin.",
            "Open **System Settings → Privacy & Security**, scroll down to the line about PhoeCord and press **Open Anyway**. You do this once.",
            "On the **{gui-tab-install}** tab press **{gui-install-action}**.",
            "If Discord Phoenix is not in the list, macOS is hiding Discord's folder. Press **{gui-open-privacy}**, open **Full Disk Access**, turn PhoeCord on, then press **{gui-check-again}**.",
            "Quit Discord completely. Then open it from the PhoeCord window or with the `Discord … (PhoeCord)` app that PhoeCord puts into your own Applications folder. You can find it in Spotlight.",
          ] },
          { p: "Discord opened from the Dock or Finder starts without PhoeCord." },
        ],
      },
      {
        title: "What works",
        blocks: [
          { p: `PhoeCord supports Phoenix Stable ${list(MACOS, "en")} on a Mac. Themes, Quick CSS and PhoeCord's settings pages work where their hooks are found on Apple Silicon.` },
          { p: "PhoeCord starts its own re-signed copy of Phoenix and does not change Discord's app, so you may have to sign in once more." },
        ],
      },
      {
        title: "If something is wrong",
        blocks: [
          { ul: [
            "\"PhoeCord is damaged\": run `xattr -dr com.apple.quarantine /Applications/PhoeCord.app` in Terminal and open the app again.",
            "Discord is not started at all: quit it completely, then open it from the PhoeCord window so the re-signed copy is the one that runs.",
            "Phoenix is gone from the list after an update to 1.5.10 or newer: remove PhoeCord from Full Disk Access and add it again.",
            "\"Build expired\": turn on **{phoenix-pc-no-expiry}** on PhoeCord's page in Discord's settings.",
          ] },
        ],
      },
    ],
    questions: [
      { q: "Can PhoeCord open Phoenix without early access on a Mac?", a: "No. It cannot download Phoenix there, and on current Mac builds it cannot get past Discord's own access screen either." },
      { q: "How do I remove PhoeCord?", a: "Press **{gui-uninstall}** in the PhoeCord window first, then move the app to the Bin." },
    ],
  },
];
