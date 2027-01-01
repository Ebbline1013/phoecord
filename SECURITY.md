# Security

PhoeCord adds themes, Quick CSS and its own settings page to Discord's native Phoenix
client. It does not sit in your traffic: there is no proxy, no local certificate
authority and nothing is added to any trust store. What it does touch is the client
process itself, files it downloads (themes, Phoenix builds, its own updates), and that
is the whole of this document. One version is supported: the latest release and the
`main` branch.

| Version | Supported |
|:---|:---|
| The [latest release](https://github.com/Ebbline1013/phoecord/releases/latest) and `main` | yes |
| Anything older | no: update to the latest release (installed copies do it themselves) |

PhoeCord has no telemetry and no account. The only things it contacts on its own are
listed under updates, Phoenix builds and themes below; each of them sees your IP
address, as with any download, and nothing about your Discord account.

## The loader (inside Discord Phoenix)

The loader is PhoeCord's own library, running inside the Phoenix process to draw
themes, Quick CSS and PhoeCord's settings page. How it gets in:

| | |
|:---|:---|
| **Windows** | `phoecord launch` starts Phoenix suspended and injects the loader DLL (`LoadLibraryW` on the client's own main thread), then resumes it. Phoenix itself is never changed on disk. For an older client that loads a `version.dll`, setup puts PhoeCord's copy beside the client only on an explicit user command, and `phoecord uninstall` removes it |
| **Linux** | `phoecord launch` preloads `libphoecord_loader.so` (`LD_PRELOAD`). The library acts only inside an executable named exactly `discord-phoenix` and returns at once in any other process the variable is inherited by |
| **macOS (Apple Silicon)** | `phoecord launch` makes a copy of Discord's Phoenix app in PhoeCord's data folder, re-signs that copy ad hoc and starts it with `libphoecord_loader.dylib` (`DYLD_INSERT_LIBRARIES`). Discord's own app is not changed |

What that means for safety:

- **The loader is code with the client's rights.** Anything that can replace the
  loader file, or the `phoecord` program that injects it, runs as you inside Discord.
  The loader PhoeCord injects is the one it shipped, from its own install folder; it
  does not download a loader or any other code of its own (the native code it does
  download is Discord's Phoenix package and its own signed updates, below). A
  `version.dll` beside the client whose contents PhoeCord did not record is treated
  as foreign: it is refused, never overwritten.
- **`also_inject` is a deliberate exception, and it is yours to guard.** If
  `config.toml` lists libraries under `[phoenix] also_inject`, `phoecord launch`
  loads each of them into Phoenix next to the loader, with the client's rights.
  Each DLL is pinned by SHA-256 in `[phoenix] also_inject_hashes` when it is added
  (or first seen), and a file at that path whose hash no longer matches is refused
  and Discord is not started; deleting its hash line accepts the new file. That
  catches a swapped file, not a config somebody else wrote with matching hashes. It follows that
  whoever can write your `config.toml` (a shared portable folder, a config somebody
  sent you, another program running as you) can put code inside Discord at the next
  launch. Treat a config you did not write as a program, check `also_inject` in one
  you are given, and keep your own config out of folders other people can write.
  PhoeCord's backup export leaves `also_inject` out, so a restored backup does not
  carry it to another machine.
- **The real system DLL is loaded by its full path** from `System32`, never by search
  order, so PhoeCord does not become a DLL hijacking point itself. The loader is
  never placed beside `phoecord.exe`, where the DLL search order would load it into
  PhoeCord's own programs.
- **It does not touch the client's traffic.** No request is read, changed or sent by
  PhoeCord, and your Discord token is never read, kept or handed to anything. There
  is no plugin system and no third-party code runs inside the client, apart from
  libraries you name yourself in `also_inject` (above). Themes and Quick CSS are
  data (colours, CSS rules, pictures, fonts), parsed by PhoeCord, not programs;
  the parsers for them are still attack surface, which is why their inputs are
  size-bounded and a file that does not parse is refused.
- **If it misses, it stays out.** Hook targets are found structurally in the client's
  own code, and a target is meant to count only when the evidence for it is clear
  (a unique match, or a clear winner with enough supporting sites). On a Discord
  build it does not recognise, the on-screen layer turns off and Discord keeps
  running untouched; a panic in a hook removes the hook and is logged. A locator
  that is fooled anyway can crash the client, so this is a design aim, not a proof.

## The fingerprint lock

Off by default (`[phoenix] fingerprint_lock`). With it on, `phoecord launch` asks the
operating system to verify the person at the keyboard — Windows Hello on Windows,
Touch ID on macOS — and starts Phoenix only when it passes; a cancel or a failure
starts nothing. The OS decides what counts: a PIN or a face passes Windows Hello, and
macOS falls back to the account password. There is no fingerprint-only mode. The
switch is on PhoeCord's settings page inside Discord, and turning it on or off asks
once there too; it cannot be turned on where no verification is available (Linux has
no implementation yet, so the switch refuses there). No biometric data reaches
PhoeCord: the answer is only whether the person verified.

What it is: a casual lock against someone opening Discord from PhoeCord's shortcut
while you are away. What it is not:

- **Starting Phoenix directly still gets in** — Discord's own shortcut or the
  executable itself never asks PhoeCord. The same goes for Discord's tray icon while
  the client is already running, and for a session left open.
- **Editing `config.toml` by hand turns it off.** The setting is one plain line; it is
  not sealed, and anyone who can write your files can remove it (that is also the way
  back in if a reader breaks). A backup never carries it, in either direction.
- **Nothing is encrypted.** Discord's token and caches stay on disk as they were; the
  lock guards the shortcut, not the data.

## Themes from a link

A theme or an icon pack is fetched only from a link you give PhoeCord (in the window,
on the settings page, or with `phoecord theme install`), and re-checked at that same
link for updates and pictures. The fetch is:

- `https://` only, after redirects too, with no user name or password in the link.
  No cookies, no credentials, no proxy.
- **Private addresses are refused.** The addresses a host name stands for are checked
  as the connection is made, for the link and for every redirect: an address of this
  computer or of your own network is refused, so a theme link cannot make PhoeCord
  talk to your router or to a program on this PC.
- Bounded: a time limit, a size limit and at most a few redirects. What arrives is
  parsed as a theme; a file that does not parse is refused and nothing is installed.

A theme is still somebody else's data drawn over your client: its pictures are loaded
from the theme's site (which then sees your IP address), and a theme you did not
write can make the client look like something it is not. Install themes only from
authors you trust. Built-in themes ship with PhoeCord and update with it; a built-in
theme file you edited is kept, never overwritten.

## Automatic updates

An installed PhoeCord updates itself from this repository's GitHub Releases:

| | |
|:---|:---|
| **What it contacts** | At most once an hour: `api.github.com` (the release list; `github.com` when that is rate-limited) and, when a newer release is out, GitHub's download servers for one installer, `SHA256SUMS` and its signature `SHA256SUMS.minisig`. There is no mirror: the upstream project's site carries upstream releases, which this fork never offers. Nothing about you or your Discord account is sent |
| **What it accepts** | Only a published release (no drafts, no prereleases, no `-` tags) newer than the running one, only the installer for your kind of install, and only when `SHA256SUMS` carries PhoeCord's minisign signature for that version (checked with the public keys compiled into PhoeCord: `crates/phoecord-installer/update-key-2.pub`, used since 1.0.0, and `update-key.pub`, used up to 0.10.4) and the installer's SHA-256 matches its line in it. Anything missing, unsigned or different is refused and nothing is installed |
| **When it installs** | At the next start of the PhoeCord window while no Discord is open, before `phoecord launch` starts the client when none is open, or in the background once Discord is closed. The "Update now" button in the window installs at once. The file is hashed again just before it runs |
| **Who can ship an update** | Only whoever holds the owner's offline signing key. CI never sees it: a release is built as a draft and published only after signing (`scripts/sign-release.ps1`). A compromised GitHub account or release cannot ship an update without the key |
| **What it does not protect against** | A stolen signing key. The installers themselves have no publisher certificate, so a file downloaded by hand is checked by you: against `SHA256SUMS`, and `SHA256SUMS` with `minisign -Vm SHA256SUMS -p update-key-2.pub` (`update-key.pub` for 0.10.4 and older; both are in `crates/phoecord-installer/`) |
| **The Mac app's certificate** | Only keeps the app's identity, so macOS remembers the permissions given to it; it proves nothing about an update, which is still checked by the signature above. CI holds its key as a secret of this repository. Whoever stole it could sign an app that macOS takes for PhoeCord, with Full Disk Access where it was given |
| **How to turn it off** | Settings in the PhoeCord window, or `[update] auto = false` in `config.toml`. `phoecord upgrade` still checks when you ask |

## Discord Phoenix builds

When you ask PhoeCord to install or update Phoenix itself (the window's Install tab,
`phoecord phoenix install`, or in the background at a launch of a Phoenix PhoeCord
installed), it takes the newest build of the channel you follow from Discord's own
manifest (`discord.com/api/updates/distributions/phoenix/manifests/latest`):

- A package is accepted only from Discord's download hosts, with a SHA-256 in the
  manifest and a size up to 1 GiB.
- It is downloaded into PhoeCord's data folder and hashed before anything is
  unpacked; a mismatch is refused. Unpacking checks every path, so a package cannot
  write outside its folder.
- The new build is installed beside the current one, and the launch starts the
  newest build that passes PhoeCord's check. Nothing downloaded is run or changed
  before it is installed this way, and PhoeCord never patches Discord's files.

Discord's own early-access Phoenix (inside the ordinary Discord install) is started
as Discord installed it; PhoeCord downloads nothing for it.

## Where to report

| What | Where |
|:---|:---|
| Any problem: a bug, a crash, a broken theme, a question, an idea | [Issues](https://github.com/Ebbline1013/phoecord/issues) of this repository |
| A **leak of personal data or other secret information** (tokens, messages, IDs), or a vulnerability that could cause one | **Privately only:** through this repository's [Security tab](https://github.com/Ebbline1013/phoecord/security) (private vulnerability reporting), never a public issue. A flaw that is also in the upstream project can be reported to upstream as well, but a fork-only flaw (the fingerprint lock, the Japanese localization, the removed systems) belongs here |

**Never put a leak or a vulnerability into a public issue, a pull request or a public channel.** If you already did, report it privately at once so it can be removed and the secret rotated.

In a private report, describe what you found, how to reproduce it and what it affects. We reply within 72 hours and agree on a fix timeline separately. Until it is fixed, do not disclose it.

## What counts as a vulnerability

- The loader loads code PhoeCord did not ship (other than a library you listed in
  `also_inject` yourself), or can be made to load a file somebody else placed (DLL
  hijacking through PhoeCord), or it acts in a process that is not Discord Phoenix.
- A theme link makes PhoeCord contact this computer or the local network, fetch over
  plain `http://`, or write a file outside the themes folder; or a theme file escapes
  being data and runs code.
- An update is accepted without a valid signature for its own version, or with a
  hash that does not match, or from a draft, prerelease or another repository.
- A Phoenix package is accepted from a host that is not Discord's, without its
  manifest hash matching, or unpacks outside its folder.
- Your Discord token, messages or other personal data leave the computer through
  PhoeCord, or are readable by other users of the system because of it.

## Team rules

- Never commit tokens, traffic dumps or `.env` files. Where secrets live:
  [`docs/GOVERNANCE.md`](docs/GOVERNANCE.md#secrets).
- Changes to the loader, the theme fetch, the updater and the Phoenix download are
  reviewed by the repository owner.
- A secret leaked? Tell the repository owner right away.
