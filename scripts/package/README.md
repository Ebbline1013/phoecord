# Native installers

The installer window ships as a real installer on each OS, built by
[`cargo-packager`](https://github.com/crabnebula-dev/cargo-packager) from the
`[package.metadata.packager]` table in `crates/phoecord-installer-gui/Cargo.toml` (the `.rpm`:
[`cargo-generate-rpm`](https://github.com/cat-in-136/cargo-generate-rpm) from
`[package.metadata.generate-rpm]` in the same file):

| OS | Files | Notes |
|:---|:---|:---|
| Windows | `PhoeCord_<version>_x64-setup.exe` (NSIS, PhoeCord's own template `assets/installer/nsis/installer.nsi`) | Per-user install, no administrator prompt; Start menu entry and uninstaller; the loader in `loader\version.dll`; removing PhoeCord runs `phoecord uninstall` first |
| macOS | `PhoeCord_<version>_<arch>.dmg` with `PhoeCord.app` | Drag into Applications; the DMG shows the GPL first |
| Linux | `PhoeCord_<version>_amd64.deb`, `PhoeCord_<version>_x86_64.rpm` | Both binaries in `/usr/bin`, a menu entry for the window; built on Ubuntu 22.04 (glibc 2.35) |
| Linux, any distribution | `PhoeCord_<version>_<arch>.AppImage`, `PhoeCord_<version>_<arch>.flatpak` | `build-appimage.sh`, `build-flatpak.sh` (after the release build; both carry what `linux-payload.sh` collects and copy it to the data folder at start, `packaging/linux/unpack.sh`) |
| Linux ARM64 | `PhoeCord_<version>_arm64.deb`, `PhoeCord_<version>_aarch64.rpm`, `phoecord-<tag>-linux-aarch64.tar.gz` | The same, built on GitHub's `ubuntu-22.04-arm` runner. Discord ships no Phoenix for Linux on ARM64 yet, and the loader's hooks read x86-64 code only: on ARM64 `libphoecord_loader.so` holds no hooks |

The file names are a contract: installed copies look for exactly these names when they update
themselves (`phoecord_installer::update::asset_name`).

The Windows `phoecord-<tag>-windows-x86_64.zip` (no installer, for PhoeCord Portable) is packed by `scripts/package/windows-zip.sh` and the command-line archives by `package.yml`, all from the same built files as the installers.

Both binaries go in: the window (`phoecord-installer`) and the command line (`phoecord`), side by side,
because the window looks for `phoecord` next to itself. `LICENSE`, `NOTICE` and `LICENSES/` travel
with every package (the installers take them from `[package.metadata.packager]` /
`[package.metadata.generate-rpm]`), and the terms of use (`TERMS.md`, `TERMS.ru.md`, `TERMS.ja.md`)
go into every package (the installers through the same metadata, the AppImage and Flatpak
through `linux-payload.sh`, the Windows zip through `windows-zip.sh`, the command-line
archives through the pack action); the window also carries the terms in the
binary and shows them before anything is installed.

## Build locally

```bash
cargo install cargo-packager --locked --version 0.11.8
cd crates/phoecord-installer-gui
cargo packager --release -f app -f dmg      # macOS (or, from the repository root, the next line)
#   bash scripts/package/build-dmg.sh        # macOS: the same, and still builds the .dmg when Finder styling fails
cargo packager --release -f nsis            # Windows (downloads NSIS on first run)
cargo packager --release -f deb             # Linux; then, from the repository root:
#   cargo install cargo-generate-rpm --locked --version 0.21.1
#   cargo generate-rpm -p crates/phoecord-installer-gui -o target/packages/ --auto-req scripts/package/find-requires.sh
cd ../.. && bash scripts/package/name-files.sh
```

**The .dmg and Finder.** cargo-packager makes the .dmg window pretty (background picture, icon
positions) by driving Finder with `osascript`. That needs a logged-in desktop session and the
Automation permission, so it fails in a background job, over ssh or in an agent's shell, and it
leaves a half-made `rw.*.dmg` and a mounted volume behind. `scripts/package/build-dmg.sh` cleans up
after that failure and builds again with `CI=true`, which makes create-dmg skip the Finder step: the
.dmg is complete and opens, its window just has no background picture. CI sets `CI=true` itself, so
the released .dmg is built this way. Then run `bash scripts/package/sign-macos.sh` (ad-hoc
signature). CI signs with PhoeCord's own certificate, from the repository's secrets.

Results land in `target/packages/`. cargo-packager names the `.exe` and `.deb` after the main
binary (`phoecord-installer_…`) and cargo-generate-rpm writes `phoecord-<version>-1.x86_64.rpm`;
`name-files.sh` renames them to `PhoeCord_…` like the `.dmg`. The NSIS template is a marked copy of
cargo-packager's (every change says `PhoeCord:`): compare it with the upstream file when bumping
cargo-packager. The
Custom strings of cargo-packager's own NSIS pages (Russian, Polish, Spanish, Turkish,
Indonesian, Arabic, Japanese) come from `crates/phoecord-installer-gui/assets/installer/nsis/*.nsh`
(UTF-8 with BOM, same keys as cargo-packager's `English.nsh`; check them when bumping
cargo-packager). Actions builds the same on PRs that touch how the packages are made (the
paths in `.github/workflows/package.yml`), on every push to main through `release.yml`, and
on `v*` tags, and keeps them as workflow artifacts.

## Artwork

`python scripts/package/make_art.py` renders the app icons (`assets/icon/`) and the installer
pictures (`assets/installer/`: NSIS header and sidebar, WiX banner and dialog, DMG background) from
`assets/icon/icon.svg`. It needs `rsvg-convert` and Pillow (`iconutil` on macOS for the `.icns`).
Commit what it writes; packaging only reads those files.

## Updates

Installed copies update themselves from GitHub Releases (task 2.4.5; `docs/ARCHITECTURE.md`,
"Installer and releases"). The Windows setup understands `/S` (silent), `/R` (start the window
afterwards) and `/LAUNCHCLIENT` (start again the launch that handed over to the update,
`phoecord resume-launch`); an uninstall with `/UPDATE` keeps what `phoecord setup` did. CLI archives are never updated automatically.

## Not signed

Releases have no publisher certificate (rulings, 1.4.5 and 2.4.5 Q8); the Mac app's own one only keeps
its identity between versions. Windows SmartScreen and macOS Gatekeeper
warn on first start: on macOS, right-click PhoeCord.app → Open. Check downloads against `SHA256SUMS`.
