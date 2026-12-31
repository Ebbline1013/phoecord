# PhoeCord terms of use

Version: 4

Please read this before you install PhoeCord. It is short. You must accept it once; if it changes, you will be asked again.

## 1. What PhoeCord is

PhoeCord is an unofficial, open-source modification for the Discord client. It is **not affiliated with, endorsed by or supported by Discord Inc.** "Discord" is a trademark of its owner.

## 2. It breaks Discord's rules, and your account is at risk

Modifying the Discord client is against Discord's Terms of Service. Discord may limit, suspend or ban an account that uses a client modification. **You accept that risk.** Nobody on the PhoeCord team can restore a banned account.

## 3. No warranty, no liability

PhoeCord is provided "as is". The developers are not liable for any loss or damage from using it. The exact wording is in sections 15 and 16 of the GPL-3.0-or-later in the [`LICENSE`](https://github.com/Nanda070/phoecord/blob/main/LICENSE) file.

## 4. What PhoeCord does on your computer

- It works **inside Discord Phoenix only** (Windows, Linux, macOS with Apple Silicon): themes, Quick CSS and PhoeCord's own settings page. It does not support Discord's Electron client, Android or iPhone.
- It **never sits in your traffic**: no proxy, no local certificate authority, nothing added to your trust store.
- It can **start at startup**, if you leave that on.
- It **updates itself**, if you leave that on. At most once an hour it contacts `api.github.com` and GitHub's download servers, or PhoeCord's own site `phoecord.dev` when GitHub can't be reached (GitHub, which also hosts the site, sees your IP address; nothing about you or your Discord account is sent) and downloads the installer for this system, `SHA256SUMS` and `SHA256SUMS.minisig`. It installs only if `SHA256SUMS` is signed with the owner's offline minisign key (the public key is built into PhoeCord) for that same version and the installer's SHA-256 matches; otherwise nothing is installed. The update is installed when you start Discord with PhoeCord's shortcut while no Discord is open, when the PhoeCord window starts, or in the background once Discord is closed, never in the middle of a session; on Linux the window asks for your password. Turn it off in Settings in the window or with `[update] auto = false` in `config.toml`; `phoecord upgrade` checks by hand. CLI archives and source builds are never updated automatically.
- There is **no telemetry**. PhoeCord has no account and collects nothing about you for its developers.
- It **contacts other sites**, and each of them sees your IP address. None of them gets your Discord token. On its own PhoeCord asks Discord for new builds of Phoenix, and the site of a theme or an icon pack you installed for its updates and pictures.

To remove all of it, run `phoecord uninstall`. It undoes everything `phoecord setup` did, and cleans up data left by older versions.

## 5. Unsigned releases

Releases are not code-signed (the binaries have no publisher certificate), so your system may warn you when you run them. Check the file against `SHA256SUMS` from the release page, and `SHA256SUMS` itself with `minisign -Vm SHA256SUMS -p update-key-2.pub` (the owner's public key, `crates/phoecord-installer/update-key-2.pub`; for 0.10.4 and older, `update-key.pub`). Since 1.6.12 the `.rpm` for Linux also has an OpenPGP signature.

## 6. Where to report

- Any problem, bug or question: [GitHub Issues](https://github.com/Nanda070/phoecord/issues).
- A leak of personal data or secrets, or a vulnerability: **privately** to `nandak070` on Discord, as described in [`SECURITY.md`](https://github.com/Nanda070/phoecord/blob/main/SECURITY.md). Never in a public issue.

## 7. Changes

These terms can change. Every version has a number. When the number goes up, PhoeCord shows the terms again and you must accept them again.
