# What to do when something breaks (runbook)

Checked against code: dfaf06f, 2026-12-31; the fingerprint lock, the update source and the command names, 2027-01-01 (1.7.0). Whoever re-checks this document against the code updates this line (rule in [`AGENTS.md`](AGENTS.md)).

Short steps for when PhoeCord stops working on someone's machine, and for the maintainer work around it: building, signing, releasing, following a new Phoenix build, themes and localization checks.

Scope: PhoeCord today is themes and Quick CSS, PhoeCord's settings pages inside Discord Phoenix, localization, Phoenix fetch/update/launch and the installer (Windows, Linux, macOS with Apple Silicon). The plugin system, the traffic proxy, Electron and Android support and the bypass/Flow service were removed; documents about them ([`BYPASS.md`](BYPASS.md) and friends, the closed phase plans) are history — do not follow their steps on a current build. PhoeCord never sits in Discord's traffic: there is no proxy, no local certificate authority and no token handling, so a connection problem inside Discord is Discord's or the network's, not PhoeCord's.

Related: [`CODE_MAP.md`](CODE_MAP.md) for where things live; [`ARCHITECTURE.md`](ARCHITECTURE.md) for how the layers fit; [`GOVERNANCE.md`](GOVERNANCE.md#secrets) for keys; [`SECURITY.md`](../SECURITY.md) for anything that looks like a leak.

---

## 0. The first two minutes

```bash
phoecord --version         # which PhoeCord
phoecord paths             # where config.toml, themes and the data folder live
phoecord log               # newest lines of PhoeCord's own log
```

The logs, all in the data folder `phoecord paths` prints:

| File | Written by | Answers |
|:---|:---|:---|
| `loader.log` | the loader inside Phoenix | theme/Quick CSS/settings-page hooks: what was found, what stayed off and why |
| `phoecord.log` | the `phoecord` command (launch, setup, update checks) | which Phoenix was picked and started, update refusals |
| `phoenix-update.log` | the background Phoenix download | why a Phoenix build did not download |
| `install.log` | setup/install/uninstall steps (JSON lines) | what PhoeCord changed on the machine; `uninstall` undoes it newest-first |
| `launch.log` | the installer window starting Discord | the launch output the window showed |

On Windows and macOS the window's **Collect logs** button packs the redacted logs into a zip for a report. Write down right away: when it started (UTC), the OS, the PhoeCord version, the Discord Phoenix build and release (Stable/Canary), what the user sees, and the log lines around it. Never ask for a Discord token, and never put one in an issue.

First split, before anything else: quit Discord fully and start it once **without** PhoeCord (Discord's own shortcut). Still broken there: it is Discord or the machine — see [`DISCORD-BUGS.md`](DISCORD-BUGS.md) for the known ones and their FAQ answers. Only broken through PhoeCord: keep going below.

## 1. Discord opens, but PhoeCord is not in it

No PhoeCord settings pages, no theme, Discord itself fine. That is the designed degradation: a hook target that is not found turns that layer off and leaves the client untouched.

| Symptom | What to do |
|:---|:---|
| Started from Discord's own shortcut | PhoeCord only loads through its own start: quit Discord fully, use the **Discord Phoenix (PhoeCord)** shortcut or `phoecord launch --channel phoenix` |
| `loader.log` has no new session at all | The loader never got in: on Windows the loader DLL beside `phoecord` (or in its `loader` folder) is missing — reinstall PhoeCord; on Linux/macOS check the launch output in `phoecord.log` for the loader path it looked for |
| `loader.log` says a locator missed / a feature is off | A Discord build PhoeCord does not know yet, or a signature table that does not cover it: §5 (new Phoenix build). The theme colours may still apply while element rules or the settings pages stay off — each layer degrades on its own |
| It worked until Discord updated | Same as above: Discord put a new build in a new folder. The shortcut starts the newest one; nothing to copy by hand. Check the build watch (§5) before debugging locally |
| A foreign `version.dll` is in the way (Windows) | Another tool put its own DLL where an older PhoeCord tracked one. PhoeCord never overwrites a file whose hash it did not record. Decide which tool you want, remove or rename the other file, then launch again. `uninstall` likewise leaves a file that is no longer the one PhoeCord wrote |

Do not copy `version.dll` next to Phoenix's `Discord.exe` by hand: it is not tracked, `uninstall` leaves it, and Phoenix started from its own shortcut does not load it. On Windows the loader is injected at launch; on Linux it is preloaded (`LD_PRELOAD`); on macOS it goes into PhoeCord's re-signed copy of Phoenix.

## 2. Is it a PhoeCord hook? `PHOECORD_SKIP`

A debug switch: it leaves parts of the loader out of one launch. Quit Phoenix, then:

```powershell
$env:PHOECORD_SKIP="theme,settings"; phoecord launch --channel phoenix
```

```bash
PHOECORD_SKIP=theme,settings phoecord launch --channel phoenix
```

Names, comma-separated: `app_render` (the background hook's view), `patches` (every other hook and byte patch), `element_ids` (the element ID recorder), `element_rules`, `message_alerts`, `theme`, `settings`, `backdrop`. Bisect with them: if the problem goes away with a part skipped, report that part's name with the build and the `loader.log` lines. On macOS a few parts stay out until they have run on a Mac (`backdrop`, `message_alerts`, `pictures`, `text_fields`); `PHOECORD_MAC_TRY=<name>` lets one in for a launch, for a live test.

## 3. Themes and Quick CSS do nothing, or look wrong

The language is [`themes.md`](themes.md); element rules are [`element-rules.md`](element-rules.md).

| Symptom | What to do |
|:---|:---|
| Theme picked, almost nothing changes | Discord's own colour theme is on (Settings → Appearance, e.g. a gradient theme): it paints its own backgrounds over the palette. Switch Discord to Dark or Light |
| A shipped theme did not change after a PhoeCord update | Shipped themes update themselves at start only when the file was not edited: `loader.log` says `theme <id> updated to the new shipped version`, or `… kept your edited file`. An edited file is kept on purpose — delete it or pick the theme again to take the shipped text |
| Colours apply, element rules do not | Read `loader.log`: `element rules: ready …` is the working line; `element rules: off on this build (…)` means this build's locators missed (`phoecord sigs <exe>`, rows `element layout`, `element styles`, `element paints`, `element nodes`, `element svg`, `add fonts`) and the colours still apply. A skipped declaration or rule is logged with its line in `theme.toml` — fix it there |
| A rule matches nothing | Record the IDs (§4) and compare the selector with the paths in `element-ids.json`; `>` needs the very next level and a container without an ID is a `div` level. Only the dark sheet applies: rules in `.theme-light` do nothing yet |
| Quick CSS hides the settings themselves | `phoecord theme quick-css off` from a terminal turns the rules off and keeps the file (`path` shows where it is, `on` uses it again). A saved edit applies within two seconds; a mistake leaves out only its own declaration and is listed by line |
| A theme from a link will not install | `phoecord theme install <https link>` (add `--apply` to make it active): only `https` links, a PhoeCord `theme.toml` or a Vencord/BetterDiscord CSS theme. `phoecord theme import <file.css>` converts a local Vencord theme's colour variables |
| Legacy `[elements]` keys (`server_row` and friends) | Accepted so an old theme loads, but never read since the plugin removal. Move the rules into `css` or `file` |
| Discord closes or draws wrongly with rules on | Remove `[elements]` from `theme.toml` (the hooks come out within two seconds), or start once with `PHOECORD_SKIP=element_rules` (§2), and report it with the rule and the build |

## 4. Recording element IDs (porting a CSS theme)

A theme that styles Discord's panels needs the element IDs Phoenix lays its containers out with. Phoenix has no DOM: the loader records them while Discord runs.

1. Start Discord Phoenix through PhoeCord (`phoecord launch --channel phoenix`).
2. `phoecord theme elements on`. It answers `Recording.` within a second or two; `loader.log` says `element ids: recording (container layout hooked)`.
3. Open what the theme styles: Home and the DM list, a server and its channels, a DM, the member list, the user panel, settings.
4. `phoecord theme elements dump` prints the paths laid out most often and writes them all to `element-ids.json` in the data folder (`--out <file>` copies it). Each path is the IDs from the window's root down, the container's own last; `div` is a container without an ID.
5. `phoecord theme elements tree --under app-body` shows the layout under an ID: bounds (Windows), the `:nth-child` place, and the style Discord gave it before any rule. A level without `nth` was rendered by a component: `:nth-child` never matches it.
6. `phoecord theme elements off` takes the hooks out; what was recorded is kept until `phoecord theme elements reset`.

Trouble: **"the recorder is off in this Discord"** — the build's container layout was not found (`phoecord sigs <exe>`, row `element layout`); nothing else is affected, restart Discord to try again. **No answer** — Discord is not running through PhoeCord, or its loader is older than the command; `on`/`off` are kept in `element-ids-control.json` and apply at the next start. **Discord closes while recording** — start once with `PHOECORD_SKIP=element_ids`, run `phoecord theme elements off`, and report the crash with the build. The recorder only reads; its hooks are in only between `on` and `off`.

## 5. A new Phoenix build (Discord updated)

How PhoeCord follows Phoenix: it reads Discord's own manifest for the release the user follows (Stable by default, or Canary; `[phoenix] release` in `config.toml`, `--release` for one launch), downloads the newest build from Discord's hosts, checks its SHA-256 and size before unpacking, and installs it beside the current one. Nothing downloaded is run or changed. `phoecord phoenix install [--release stable|canary]` does the first install by hand; `phoecord phoenix-update` (hidden; the window and `launch` run it) downloads the newest build for the next start; `--build latest|installed|<version>` picks one build for a launch, `[phoenix] build` pins it. A build that does not pass the check is not preferred over an older one that does.

**The build watch.** `.github/workflows/discord-watch.yml` runs every 30 minutes and by hand: it reads the Stable and Canary manifests for Windows x64, Linux x64 and macOS arm64, runs `phoecord sigs` on any build it has not checked before (macOS is held to `signatures/macos-needed.txt`), and opens an issue with the misses. A red watch issue breaks nothing for users: they stay on the previous build that passes.

**Checking a build by hand:**

```bash
phoecord sigs <path to the client exe>     # every structural locator: found, or missed with why
phoecord check <exe> --signatures signatures --no-addresses   # the signature-table verdict
```

Unpack a `full.distro` (a brotli tar; the client is `files/<runtime_executable>` from `files/discord-packaging.json`) to get an exe to check. Never commit a Discord binary or a disassembly of it.

**Fixing a miss.** Take the missed locators from the watch issue to `phoecord sigs` on that build, give each chain a second route (see [`ARCHITECTURE.md`](ARCHITECTURE.md), "Surviving a new Discord build": one lost anchor must cost one locator, not a subtree), then update the per-build layouts and, for 0.1.0 builds, the table in `signatures/phoenix.toml`. A signature table can also be hot-fixed without a release on Windows: `phoecord signatures install <file.toml>` checks it and puts it where the loader reads it, replacing the compiled-in table of the same build key; `phoecord signatures list` shows what the loader would read. A smaller hot-fix table turns the entries it leaves out off — that is the usual cause of "many hooks of a known build are suddenly off".

**A Phoenix build does not download.** The card or the launch says why, and `phoenix-update.log` has the detail. No connection: the next try resumes the partial file. Hash mismatch: the file was deleted, try again. Disk full: the package plus its files need about four times its size. "Another download is running" means a running PhoeCord holds it; wait for that one.

## 5b. The fingerprint lock

Off by default (`[phoenix] fingerprint_lock`); the switch is on PhoeCord's settings page inside Discord, and turning it on or off asks for Windows Hello or Touch ID once there. With it on, `phoecord launch` asks before Phoenix starts and starts nothing on a cancel or a failure.

| Symptom | What to do |
|:---|:---|
| The switch refuses to turn on | No verification is available on this PC (no reader, nothing enrolled, policy), or it is Linux, which has no implementation yet. The settings page and `phoecord.log` say why. This is by design: nobody is locked out by a reader PhoeCord cannot talk to |
| Locked out (reader broke, PIN forgotten) | Edit `config.toml` (`phoecord paths` says where) and set `fingerprint_lock = false` under `[phoenix]`, or delete that line. The setting is one plain line on purpose; that is the way back in |
| Discord opened without asking | It was started directly (Discord's own shortcut, the executable, the tray icon of a running client), not through PhoeCord. The lock guards PhoeCord's shortcut only; nothing is encrypted |

## 6. Starting, installing and updating PhoeCord

Which file to install: `PhoeCord_<version>_x64-setup.exe` (Windows, per-user, no administrator prompt), `PhoeCord_<version>_aarch64.dmg` (Mac, Apple Silicon only; an Intel Mac builds from source), `PhoeCord_<version>_amd64.deb` or `_arm64.deb`, `PhoeCord_<version>_x86_64.rpm`, `PhoeCord_<version>_x86_64.AppImage` / `.flatpak`, or the command-line archives. NixOS: [`NIXOS.md`](NIXOS.md).

- **First start.** The window shows the terms of use first (`docs/TERMS.md`, `docs/TERMS.ru.md`, `docs/TERMS.ja.md` — the text for the chosen language) and installs nothing before they are accepted. `phoecord setup` does the same from a terminal: config, shortcuts through PhoeCord, and Discord through PhoeCord at sign-in (Windows; `--no-discord-autostart` skips that part). `phoecord autostart discord on|off` and `phoecord shortcuts discord on|off` flip those two pieces later.
- **Discord opens at sign-in without PhoeCord, or twice (Windows).** The sign-in option replaces Discord's own Run entries with one of PhoeCord's; if Discord wrote its entry back, the next `phoecord launch` takes it away again. `phoecord autostart discord off` hands sign-in back to Discord.
- **No console window (Windows).** Started from the shortcut, autostart or a double click, `phoecord launch` restarts itself without a window and writes to `phoecord.log`. Run it from a terminal to see the output there. A window that stays open means the copy could not start.
- **Running from inside a packaged app (Windows).** Started from an MSIX/Store app's terminal, Windows redirects AppData and registry writes into that app's private cache: setup seems to work and nothing lands in the real profile. Use a normal terminal.
- **Antivirus or SmartScreen blocks it.** Release binaries carry no publisher certificate (only `SHA256SUMS` is signed, with PhoeCord's minisign key), so SmartScreen shows "Windows protected your PC" (**More info**, **Run anyway**) and macOS Gatekeeper blocks the first start (System Settings, Privacy and Security, **Open Anyway**). Check the file against `SHA256SUMS` from the same release first; a mismatch is §10, not a click-through.
- **macOS: "PhoeCord is damaged and can't be opened".** A build without a valid signature (0.5.0). Install a current release; on 0.5.0, `xattr -dr com.apple.quarantine /Applications/PhoeCord.app`.
- **macOS: no Discord Phoenix tile and no Discord build row.** PhoeCord looks in `~/Library/Application Support/discord/phoenix-<version>/Discord.app` (Canary under `discordcanary/`). macOS privacy (TCC) can hide Discord's folder from programs not allowed to read other apps' data: allow PhoeCord when macOS asks, or under System Settings, Privacy and Security, Full Disk Access, then restart the window. macOS 13 (Ventura) or later is required.
- **AppImage and Flatpak** only carry the programs: at each start they copy `phoecord`, `phoecord-installer` and the loader into `~/.local/share/phoecord/appimage/` or `.../flatpak/` and run them from there. AppImage: `chmod +x`, then run it (`APPIMAGE_EXTRACT_AND_RUN=1` without FUSE); it updates itself only while the file stays where it was last run from. Flatpak: `flatpak install --user ./<file>`; its sandbox cannot start Discord with a library preloaded, so the entry point runs the copy on the host (`flatpak-spawn --host`, which is full access to the account — that is asked for openly in the manifest). It does not update itself: install the new file. Removing either: `phoecord uninstall` first, then delete the AppImage or `flatpak uninstall dev.phoecord.PhoeCord`, and delete the copy folder.

**Self-update.** An installed copy checks GitHub at most once an hour (in the window's background, and a few seconds after a launch started the client, never before it), downloads the file for its kind of install plus `SHA256SUMS` and its signature, and installs at the next window start, the next launch with no Discord running, or when Discord closes. `phoecord upgrade` checks at once. Command-line archives, the Nix package and builds from source are only told that a release is out. `[update] auto = false` in `config.toml` (or the Settings switch) turns the automatic part off; `phoecord upgrade` still works when asked.

| Symptom | What to do |
|:---|:---|
| "the update was refused: … does not match its line in SHA256SUMS" | The download is not what the release lists: a broken download, or a release that was changed. Nothing was installed. Run `phoecord upgrade` again; if it still fails, report it privately (§10) with the release and the file name |
| "the release has no …" / "… is not listed in SHA256SUMS" | The release is missing that file (a half-finished release run, §7). Nothing was installed; the next check tries again |
| "SHA256SUMS.minisig does not verify with PhoeCord's key" / "… was made for another release" | The list is not signed with PhoeCord's release key for that version. Nothing was installed. **Report it privately (§10) at once**, with the release |
| "the release has no SHA256SUMS.minisig" | Published without its signature (a signing step was skipped, §7). Nothing was installed; tell the maintainer |
| "this build has no update signing key" | A build from a tree without a key in `crates/phoecord-installer/update-key-2.pub`. It never updates itself; install a release by hand |
| "the update check failed: …" | GitHub could not be reached (offline, blocked, rate limit). Nothing to do; it tries again within the hour |
| Windows: the setup says a file cannot be written | A `phoecord.exe` is still running from the install folder (another user's, or an elevated one). Quit Discord and PhoeCord and run the setup again |
| macOS: the update did not go in | PhoeCord could not write next to `PhoeCord.app`. Install the new `.dmg` by hand, or move the app to a folder you can write |
| Linux: "Open the PhoeCord window to install it" | The command line cannot ask for the administrator password; the window runs `pkexec dpkg -i` / `pkexec rpm -U` and asks |
| Updating by hand | Install the new file over the old one: run the new setup, drag the new app into Applications, or install the new `.deb`/`.rpm`. Settings and themes live in the data folder and stay |

## 7. Building, signing and releasing (maintainer)

The eight crates: `phoecord-cli`, `phoecord-core`, `phoecord-i18n`, `phoecord-installer`, `phoecord-installer-gui`, `phoecord-loader`, `phoecord-sigs`, `phoecord-transport` ([`CODE_MAP.md`](CODE_MAP.md) §2–3).

```bash
cargo run                       # the CLI (default member), Rust 1.88+
cargo test --workspace          # tests never call Discord and never need a token
bash scripts/check.sh           # fmt, clippy -D warnings, tests, DECISIONS freshness, CODE_MAP, i18n
                                # Windows: powershell -File scripts/check.ps1
python3 scripts/check_code_map.py   # every source file has a CODE_MAP row, every path exists
```

**A release.** Only the owner pushes `v*` tags ([`GOVERNANCE.md`](GOVERNANCE.md#releases) is the rule book; this is the short form):

1. `[workspace.package] version` in `Cargo.toml` equals the tag without `v`, the release notes exist (`docs/releases/<version>.md`, else a `## [<version>]` section in [`CHANGELOG.md`](CHANGELOG.md)), and the required checks on `main` are green. A `-` suffix (`v0.5.0-rc.1`) makes a prerelease.
2. The tag run (`.github/workflows/release.yml` calling `package.yml`) builds the CLI, the window and the loader once per OS, packs the installers, the AppImage/Flatpak, the Windows zip and the archives from the same files, signs the `.rpm` (below), writes one `SHA256SUMS` over every file, and leaves the GitHub release as a **draft**. Nothing is published by CI.
3. Before signing, open the draft and check the packages and archives carry `LICENSE`, `NOTICE`, `LICENSES/` and all three terms texts — `TERMS.md`, `TERMS.ru.md` **and `TERMS.ja.md`**. The window embeds the three texts, but the payload copies are made by the packaging scripts; a missing `TERMS.ja.md` is a packaging bug: fix it, delete the tag, tag again. Do not sign over it.
4. `powershell -File scripts/sign-release.ps1 -Tag v<version>` on a trusted computer (needs `gh` signed in and `minisign`): downloads every file of the draft, checks each against `SHA256SUMS`, signs `SHA256SUMS` with the offline minisign key (trusted comment `phoecord <version>`), verifies it with the committed public key (`crates/phoecord-installer/update-key-2.pub`), uploads `SHA256SUMS.minisig` and publishes. Installed copies accept only releases signed this way. **Fork warning:** the public keys committed in this tree are the upstream project's; a fork release can only be signed with a secret key whose public half is committed here, so replacing the key (and telling users to install that build by hand once) is a release prerequisite, not a detail. The site rebuild (`pages.yml`) runs in the upstream repository only.
5. Announce from the `docs/CHANGELOG.md` section. (The community Discord is the upstream project's.)

To verify a release by hand: `minisign -Vm SHA256SUMS -p crates/phoecord-installer/update-key-2.pub`, then `sha256sum -c SHA256SUMS --ignore-missing`, then `unzip -l phoecord-<tag>-windows-x86_64.zip` must show `phoecord.exe` and `loader/version.dll` at the root (that name and layout are PhoeCord Portable's contract).

**A release run failed:**

| Failure | What to do |
|:---|:---|
| `tag matches Cargo.toml` | The tag and the workspace version differ. Delete the tag, merge a version bump, tag again |
| A build or packaging job | Nothing was published. Fix on `main`, delete the tag, push it again |
| Publishing, after the release was created | Delete the half-made release on GitHub, then re-run the failed job |
| The draft is missing a file, or `TERMS.ja.md` is not in a package | Fix the packaging, delete the tag and the draft, tag again — never publish around it |

**Keys.** The minisign secret key is made once with `scripts/new-update-key.ps1`, kept offline with a backup, and never goes into the repository, GitHub secrets or CI; a lost key cuts installed copies off automatic updates until they are reinstalled by hand with a build carrying the new public key. The Mac app is signed with PhoeCord's own certificate (`scripts/package/sign-macos.sh`; secrets `MACOS_SIGN_P12`, `MACOS_SIGN_PASSWORD`) so macOS keeps its permissions across updates. There is no paid code signing for Windows or macOS.

### The `.rpm`'s key

rpm 6 can refuse a package without an OpenPGP signature (Fedora does so by default from 45), so the release signs the `.rpm` (`scripts/sign-rpm.sh`, in `.github/actions/pack`, before any `SHA256SUMS`) and checks it against `packaging/phoecord-rpm.asc` alone. The secrets are `RPM_SIGNING_KEY` and `RPM_SIGNING_PASSPHRASE`, used on a tag or `main` only.

**Make the key** (once, on a trusted computer, in a Linux shell or Git Bash — not PowerShell, whose `>` writes UTF-16):

```bash
gpg --quick-gen-key "PhoeCord releases" rsa4096 sign 0      # asks for a passphrase; 0 = never expires
gpg --list-secret-keys "PhoeCord releases"                   # the fingerprint
gpg --armor --export-secret-keys <fingerprint> | gh secret set RPM_SIGNING_KEY -R Ebbline1013/phoecord
gh secret set RPM_SIGNING_PASSPHRASE -R Ebbline1013/phoecord    # asks for the value
gpg --armor --output packaging/phoecord-rpm.asc --export <fingerprint>
```

Commit `packaging/phoecord-rpm.asc`; keep the private key and its revocation certificate (`~/.gnupg/openpgp-revocs.d/`) backed up offline. Users import the public half once, from this repository: `sudo rpm --import https://raw.githubusercontent.com/Ebbline1013/phoecord/main/packaging/phoecord-rpm.asc`. (phoecord.dev serves the upstream key; do not send fork users there.)

**Renew.** A key with an expiry: `gpg --quick-set-expire <fingerprint> 2y`, then export both halves again as above. A new key instead: make it, replace both secrets and the file, merge so the site serves it, then tag, and say in the release notes that the key changed; a user who imported the old one removes it first (`rpm -qa 'gpg-pubkey*'` lists them).

**If it leaks.** Delete both secrets at once, make a new key as above, commit the new public file, publish the old key's revocation certificate, and tell users in the release notes and on Discord to remove the old key and import the new one: a key they imported stays trusted on their computer until they remove it, whatever we do.

| Release run says | What to do |
|:---|:---|
| "the secret RPM_SIGNING_KEY is missing or empty" | Set the two secrets, then re-run (or delete the tag and push it again) |
| "packaging/phoecord-rpm.asc is missing" | Commit the public key, delete the tag and push it again |
| "rpmsign failed" | The passphrase does not fit the key, or the secret is not the armored private key |
| "is not signed by the key in …" | The public file and the secret are of different keys (or the file was not exported again after a change) |

**A pull request is marked slower or heavier (`Performance`).** `.github/workflows/perf.yml` runs `scripts/perf.sh` on pull requests that change code: it builds the pull request and its base on one machine and compares the structural locators' instruction count on a stand-in program (callgrind, Linux) and the sizes of the three programs (`phoecord`, the loader, `phoecord-installer`). Limits live in `scripts/ci/perf_table.py` (instructions +10 %, size +5 %; small absolute growth is never too much). The check is not required for a merge. Red and wanted: label the pull request `perf-ok` and re-run. By hand: `scripts/perf.sh [base] [head]` (on Windows and macOS instructions are left out; `PERF_SIZES=0` skips the programs). It cannot see waiting time or Windows/macOS-only code, and the programs are built without link-time optimisation, so the sizes are not a release's.

## 8. Localization checks

User-facing text goes through `phoecord-i18n` (Fluent): one bundle per language, `crates/phoecord-i18n/i18n/<lang>/main.ftl`. English (`en`) is the source and every language (`ru`, `pl`, `es`, `tr`, `id`, `ar`, `ja`) must be complete: a missing key would fall back to English in the middle of a localized screen. Log lines stay English.

```bash
python3 -I scripts/check_i18n.py    # also part of scripts/check.sh and CI
```

It fails when any language is missing a key of `en`, carries a key `en` does not have, defines an id twice, or uses a different set of `{ $variables }` for a message. There is no partial language and no warning level: a new English string is not done until all seven translations carry it. The terms texts are separate files (`docs/TERMS.md`, `docs/TERMS.ru.md`, `docs/TERMS.ja.md`) with one shared `TERMS_VERSION` in `crates/phoecord-installer/src/terms.rs`: bump it when any text changes in substance, keep the version line in all three, and remember §7 step 3 — all three ship in every package.

To see a language: set `language` in `config.toml` (or `--lang ja` on the command line) and restart the window and Discord. Check the installer window (terms screen first), the CLI help (`phoecord --lang ja --help`), and PhoeCord's settings pages in Discord; a raw message id on screen (`cli-…`, `gui-…`) is a missing key the check should have caught — report the id.

## 9. Removing everything

```bash
phoecord uninstall   # undo autostart, shortcuts, loader copies and the files setup created
```

Your `config.toml`, themes and Quick CSS stay; delete them and the data folder by hand if you want nothing left (`phoecord paths` says where). Removing the program itself: on Windows, removing PhoeCord in Settings → Installed apps runs `phoecord uninstall` first. macOS and Linux have no such hook: press **Uninstall** in the window (or run the command) before moving `PhoeCord.app` to the Bin or running `sudo apt remove phoecord` / `sudo dnf remove phoecord`. Old keys of the removed systems in an old `config.toml` are stripped on load and never written back; nothing of them needs cleaning by hand.

## 10. Suspected security problem

A signature that does not verify, a release file that does not match `SHA256SUMS`, a leaked key, or personal data in a log or screenshot: stop, do not publish or install around it, and report privately per [`SECURITY.md`](../SECURITY.md) — never in a public issue. A secret that reached the repository, a chat, a log or a screenshot counts as leaked: rotate it, do not just delete it ([`GOVERNANCE.md`](GOVERNANCE.md#secrets) says how, per key).

## 11. After a breakage

- A test that catches it, a new row in this runbook, or both — in the same commit as the fix.
- If it was a new Discord build: the locator fix gets a second route (§5), and the watch issue is closed by the run that goes green, not by hand.
- If a document sent you to a removed feature, fix the document in the same commit; history stays labelled as history.
