# Governance, access and secrets

Checked against code: the secrets table and the release steps against `.github/workflows` on 2026-12-31, after the plugin system, the traffic proxy, Electron and Android support and the bypass/Flow service were removed. What remains: themes and Quick CSS, PhoeCord's settings pages, localization, Phoenix fetch/update/launch and the installer.

## Team

| Who | Role | Discord | Telegram |
|:---|:---|:---|:---|
| **Nanda** | Project lead | `nandak070` | [@nanda070](https://t.me/nanda070) |

Copyright holder: **Cheterin Group** (see [`NOTICE`](../NOTICE)). License: GPL-3.0-or-later ([`LICENSE`](../LICENSE)); third-party notices live in [`LICENSES/`](../LICENSES/).

## Who decides what

- **Nanda** leads development: architecture, task priorities, review and merging into `main`, releases, repository access.
- **Contributors** work through branches and Pull Requests ([`CONTRIBUTING.md`](../CONTRIBUTING.md)); themes, tests, fixtures, docs, translations and research are open to everyone. Every pull request is assigned to Nanda070 and goes through Nanda070's review (`.github/CODEOWNERS` and the `assign` workflow do this automatically).
- Disputed technical questions are decided by Nanda, recorded as a `Ruling:` line in the plan's ledger ([`_template/ruling.md`](_template/ruling.md)) and collected in [`DECISIONS.md`](DECISIONS.md).
- Changes to the loader, the installer, Phoenix fetch/launch, updates and release signing always need my review ([`SECURITY.md`](../SECURITY.md)).
- Every problem, bug and theme or feature idea: [Issues](https://github.com/Nanda070/phoecord/issues). Leaks of personal data or secrets, and vulnerabilities: privately, [DM `nandak070` on Discord](https://discord.com/users/1219803151180370021) (user ID `1219803151180370021`), per [`SECURITY.md`](../SECURITY.md).

## Secrets

**Values never go here.** A new key, access or storage place is added to this table in the same commit.

| Secret | Where | Who holds it | Who uses it |
|:---|:---|:---|:---|
| GitHub repository admin | GitHub account `Nanda070` | Nanda | Repository settings, secrets, releases |
| `DISCORD_ISSUES_WEBHOOK` (a Discord channel webhook URL; never printed) | Repository settings → Secrets | Nanda | `.github/workflows/issue-feed.yml`: the issue feed to #new-issue |
| `DISCORD_BUILDS_WEBHOOK` (a Discord channel webhook URL; never printed) | Repository settings → Secrets | Nanda | `.github/workflows/discord-watch.yml`: the build watch's posts to #discord-builds; nothing is posted without it |
| `MACOS_SIGN_P12`, `MACOS_SIGN_PASSWORD` (the Mac app's own certificate with its key, and the password of that file; never printed) | Repository settings → Secrets | Nanda | `.github/workflows/package.yml` and `release.yml`: `scripts/package/sign-macos.sh` |
| `RPM_SIGNING_KEY`, `RPM_SIGNING_PASSPHRASE` (the armored OpenPGP private key that signs the release's `.rpm`, and its passphrase; never printed; the public half is `packaging/phoecord-rpm.asc`) | Repository settings → Secrets | Nanda | `.github/workflows/release.yml` and `package.yml`: `scripts/sign-rpm.sh`, on a tag or `main` only ([`RUNBOOK.md`](RUNBOOK.md#the-rpms-key)) |
| The minisign secret key that signs `SHA256SUMS` | Offline on the owner's trusted computer, with a backup; never in the repository, GitHub secrets or CI | Nanda | `scripts/sign-release.ps1`, by hand after a release run leaves its draft |
| Other GitHub Actions secrets | Repository settings → Secrets; none other than those above | Nanda | CI |

The project never needs a Discord token: tests do not log in, and no part of PhoeCord sits in Discord's traffic, so there is no local certificate authority and no session data to hold. Releases are built only by CI.

A secret that reached the repository, a chat, a log or a screenshot counts as leaked: rotate it, do not just delete it.

| Leaked | What to do |
|:---|:---|
| The minisign secret key | Stop publishing, make a new key pair (`scripts/new-update-key.ps1`), ship the new public key in a release users install by hand, and say so in the release notes: installed copies trust only the key they carry |
| The `.rpm` signing key or the macOS signing certificate | Delete the repository secrets at once, replace the key/certificate, and tell users to remove the old `.rpm` key they imported (see [`RUNBOOK.md`](RUNBOOK.md)) |
| GitHub access | Revoke the token or remove the collaborator, review recent pushes and releases |

Tell me right away in every case. I grant and revoke write access; when someone leaves, their access is revoked the same day.

## Releases

- **Who tags.** Only I push release tags (`v<major>.<minor>.<patch>`, a `-` suffix such as `v0.5.0-rc.1` makes a prerelease). Contributors never push `v*` tags, to the main repository or to a fork.
- **Before the tag.** `[workspace.package] version` in `Cargo.toml` equals the tag without `v` (the release run stops otherwise, because installer names and `phoecord --version` come from it), and the release notes exist: `docs/releases/<version>.md` (a short, user-facing text; since 0.10.2) or, without it, a `## [<version>]` section in `docs/CHANGELOG.md`; the release run takes the first one it finds and links the full CHANGELOG.
- **What CI does.** `.github/workflows/release.yml` calls `package.yml`, which builds the CLI, the settings window and the loader once for Linux, Windows and macOS (Apple Silicon only since 0.10.1), and packs the installers and the archives (with `LICENSE`, `NOTICE`, `LICENSES/` and all three terms texts, `docs/TERMS.md`, `docs/TERMS.ru.md` and `docs/TERMS.ja.md`) from the same files; then it writes one `SHA256SUMS` over every file and leaves the GitHub release as a draft with the unsigned-build note. The Windows archive `phoecord-<tag>-windows-x86_64.zip` (built by `scripts/package/windows-zip.sh`: `phoecord.exe`, `loader\version.dll`, the licences, no top folder, no installer, no window) is also the `app\` folder of PhoeCord Portable; its launcher matches `^phoecord-.*-windows-x86_64\.zip$`, so that name and layout do not change without a task in `phoecord/phoecord-portable`. `release.yml` fails the release build if the zip lacks the two files and `SHA256SUMS` if it does not list a zip with that name; `scripts/sign-release.ps1` requires every asset to be listed in `SHA256SUMS`, so the owner's signature of `SHA256SUMS` covers the zip. To check a release: `minisign -Vm SHA256SUMS -p update-key-2.pub` (`update-key.pub` up to 0.10.4), then `sha256sum -c SHA256SUMS --ignore-missing`, then `unzip -l phoecord-<tag>-windows-x86_64.zip` must show `phoecord.exe` and `loader/version.dll` at the root. Its secrets are `GITHUB_TOKEN`, the two Mac signing ones and the two of the `.rpm`'s OpenPGP key (table above). The dependencies a release restores from the Actions cache were compiled by a run on `main`: only such runs save them, and GitHub never lets a tag read a cache of a pull request or of another branch. A tag fails if `crates/phoecord-installer/update-key.pub` holds no key.
- **When to tag.** Tag once the release commit is on `main` and the required checks (rustfmt, generated docs, check / clippy / test on Ubuntu, Windows and macOS, MSRV) are green; do not wait for checks that are not required, such as a slow installer build: the tag run builds every installer again (owner, 2026-12-08). A push to main warms the release caches (`release.yml` without publishing), so the tag run is incremental.
- **Signing and publishing.** Before signing, check the draft's packages and archives actually carry `TERMS.ja.md` next to `TERMS.md` and `TERMS.ru.md` (the installer window embeds all three texts, but the payload copies are made by the packaging scripts, so a missing copy is a packaging bug to fix and re-tag, not to sign over). `scripts/sign-release.ps1 -Tag v<version>` is run on a trusted computer, not in CI: it downloads every file of the draft, checks each against `SHA256SUMS`, signs `SHA256SUMS` with the offline minisign key (trusted comment `phoecord <version>`), checks the signature with the committed public key, uploads `SHA256SUMS.minisig`, publishes and starts the site's rebuild (`pages.yml`), so its download buttons point at the new release. Installed copies accept only releases signed this way (audit A1, 2.4.6). The key is made once with `scripts/new-update-key.ps1`; the secret key is kept offline with a backup and never goes into the repository, GitHub secrets or CI. A lost key cuts installed copies off automatic updates until they are reinstalled by hand with a build that carries the new public key. A manual run (`workflow_dispatch`, dry run by default) builds everything and publishes nothing.
- **Announcing.** Every published release gets a short update in the community Discord (what changed, what is new, download links). The community bot posts it; nothing in this repository sends it (the release webhook workflow was removed 2026-11-27); the two workflows above post only the issue feed and the build watch's results. Write the `docs/CHANGELOG.md` section for readers: it is the source of that text.
- **Unsigned binaries.** No paid code signing: the Mac app is signed with PhoeCord's own certificate, so macOS keeps its permissions, and `SHA256SUMS` is signed with minisign ([`DECISIONS.md`](DECISIONS.md)).

