<p align="center">
  <img src="assets/logo.svg" alt="PhoeCord" width="88" height="88" />
</p>

<h1 align="center">PhoeCord</h1>

<p align="center">
  <strong>Themes and Quick CSS for Discord Phoenix, Discord's new native client written in Rust (GPUI).</strong><br />
  PhoeCord's own settings page inside the client, and nothing else in your traffic.
</p>

<p align="center">
  <a href="https://github.com/Ebbline1013/phoecord/releases/latest"><img src="https://img.shields.io/github/v/release/Ebbline1013/phoecord?style=flat-square&color=ff8a1f&label=release" alt="Latest release" /></a>
  <a href="https://github.com/Ebbline1013/phoecord/releases"><img src="https://img.shields.io/github/downloads/Ebbline1013/phoecord/total?style=flat-square&color=ff4d1a&label=downloads" alt="Total downloads" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0-3da639?style=flat-square" alt="GPL-3.0" /></a>
  <a href="https://discord.gg/dV3pVd2aDY"><img src="https://img.shields.io/badge/discord-join-5865F2?style=flat-square&logo=discord&logoColor=white" alt="Discord server" /></a>
</p>

<p align="center">
  <a href="https://github.com/Ebbline1013/phoecord/releases/latest"><b>⬇ Download PhoeCord</b></a> ·
  <a href="https://github.com/Ebbline1013/phoecord/releases/latest">Releases</a>
</p>

<p align="center">
  <a href="https://discord.gg/dV3pVd2aDY">Upstream Discord</a> ·
  <a href="docs/README.md">Docs</a> ·
  <a href="CONTRIBUTING.md">Contributing</a>
</p>

---

This is the **Ebbline1013 fork** of [Nanda070/phoecord](https://github.com/Nanda070/phoecord): themes and Quick CSS, PhoeCord's settings page, the Japanese localization and an optional fingerprint lock, with the plugin system, the traffic proxy, Electron/Android support and the iPhone relay removed. Downloads and self-updates come from this repository only; the upstream project's site (phoecord.dev) and releases describe the upstream build, not this one.

## Highlights

- **Themes** that cover the whole Phoenix window (a theme can also style Discord's own panels with CSS rules, [`docs/element-rules.md`](docs/element-rules.md)), themes from a link, Quick CSS, icon packs and animated backgrounds (Windows), plus PhoeCord's own settings pages inside the client.
- **Vencord themes convert** with `phoecord theme import`.
- **Phoenix only**: Windows, Linux and macOS with Apple Silicon. There is no support for Discord's Electron client, Android or iPhone, and no proxy: PhoeCord never sits in your traffic.
- **Structural locators**: hooks are found from the client's own code, not from fixed addresses, so a Discord update is meant to break at most the on-screen layer, not the client; a build PhoeCord does not recognise starts without its layer rather than guessing.
- **Private**: no telemetry, no account, no local certificate authority.
- **Fingerprint lock** (off by default, Windows and macOS): opening Discord through PhoeCord asks for Windows Hello or Touch ID first (a PIN or the password works too, as the OS allows). It guards PhoeCord's shortcut, not Discord's data: starting Phoenix directly, or editing `config.toml` by hand, still gets in. Linux cannot turn it on yet.
- **Signed updates**: installed copies update themselves from this repository and check every file before installing.

## How it works

Phoenix is a compiled Rust binary: there is no JavaScript to patch and no stable ABI between builds. A small in-process loader adds themes, Quick CSS and PhoeCord's settings pages. If it misses after a Discord update, only that layer turns off; Discord itself keeps running untouched.

## Install

Download the installer for Windows, Linux or macOS from the [latest release](https://github.com/Ebbline1013/phoecord/releases/latest) of this repository, run it, then open Discord with the **Discord Phoenix (PhoeCord)** shortcut. Installed copies update themselves from this repository.

**NixOS (x86_64):** `nix run github:Ebbline1013/phoecord -- --help`, or add the flake to your configuration: [`docs/NIXOS.md`](docs/NIXOS.md). Built in CI, not yet tried on a real NixOS system.

Which Discord builds work: see `site/src/lib/builds.ts` and the [runbook](docs/RUNBOOK.md).

## Themes

The built-in themes: Default, High Contrast, Light, Midnight, ClearVision, system24, Catppuccin (four flavours), Cyberpunk, Modern Glass, Modern Glass Light, Dark Matter, Discord+ and NotAnotherAnimeTheme, which update themselves with PhoeCord (a theme you edited is kept); two of them can switch by the time of day or with Windows' light and dark. Writing your own: [`docs/themes.md`](docs/themes.md). Languages: English, Russian, Polish, Spanish, Turkish, Indonesian, Arabic and Japanese.

## Community

Bugs and feature requests for this fork go to [Issues](https://github.com/Ebbline1013/phoecord/issues); vulnerabilities and leaks privately, see [`SECURITY.md`](SECURITY.md). The upstream project's community is **[discord.gg/dV3pVd2aDY](https://discord.gg/dV3pVd2aDY)**; it does not support this fork.

## Around PhoeCord

Upstream, in the [phoecord](https://github.com/phoecord) organization (these carry the upstream build, with its plugin system; this fork has no portable download):

| | |
|:---|:---|
| [phoecord-portable](https://github.com/phoecord/phoecord-portable) | Upstream Discord Phoenix with upstream PhoeCord in one folder, no installer (Windows) |
| [phoecord-bot](https://github.com/phoecord/phoecord-bot) | The bot of the upstream Discord server |

## Build

```bash
git clone https://github.com/Ebbline1013/phoecord && cd phoecord
cargo run                       # Rust 1.88+
bash scripts/check.sh           # all checks (Windows: powershell -File scripts/check.ps1)
```

Branches, commits and PRs: [`CONTRIBUTING.md`](CONTRIBUTING.md). Rules for people and AI agents: [`AGENTS.md`](docs/AGENTS.md). Where every file lives: [`docs/CODE_MAP.md`](docs/CODE_MAP.md).

## Contributors

<!-- contributors:start -->
<p>
  <a href="https://github.com/Nanda070" title="Nanda070"><img src="https://github.com/Nanda070.png?size=96" width="64" height="64" alt="Nanda070" /></a>
  <a href="https://github.com/Kennurken" title="Kennurken"><img src="https://github.com/Kennurken.png?size=96" width="64" height="64" alt="Kennurken" /></a>
  <a href="https://github.com/ctyzc" title="ctyzc"><img src="https://github.com/ctyzc.png?size=96" width="64" height="64" alt="ctyzc" /></a>
  <a href="https://github.com/meeeooooowwwwwww" title="meeeooooowwwwwww"><img src="https://github.com/meeeooooowwwwwww.png?size=96" width="64" height="64" alt="meeeooooowwwwwww" /></a>
  <a href="https://github.com/Jinjer07" title="Jinjer07"><img src="https://github.com/Jinjer07.png?size=96" width="64" height="64" alt="Jinjer07" /></a>
  <a href="https://github.com/buslan07" title="buslan07"><img src="https://github.com/buslan07.png?size=96" width="64" height="64" alt="buslan07" /></a>
  <a href="https://github.com/matveee" title="matveee"><img src="https://github.com/matveee.png?size=96" width="64" height="64" alt="matveee" /></a>
  <a href="https://github.com/ibryew" title="ibryew"><img src="https://github.com/ibryew.png?size=96" width="64" height="64" alt="ibryew" /></a>
  <a href="https://github.com/geetcr4ck" title="geetcr4ck"><img src="https://github.com/geetcr4ck.png?size=96" width="64" height="64" alt="geetcr4ck" /></a>
  <a href="https://github.com/mKonic" title="mKonic"><img src="https://github.com/mKonic.png?size=96" width="64" height="64" alt="mKonic" /></a>
  <a href="https://github.com/C4ptainF0xy" title="C4ptainF0xy"><img src="https://github.com/C4ptainF0xy.png?size=96" width="64" height="64" alt="C4ptainF0xy" /></a>
  <a href="https://github.com/ElPistoleroDev" title="ElPistoleroDev"><img src="https://github.com/ElPistoleroDev.png?size=96" width="64" height="64" alt="ElPistoleroDev" /></a>
  <a href="https://github.com/Tymon3310" title="Tymon3310"><img src="https://github.com/Tymon3310.png?size=96" width="64" height="64" alt="Tymon3310" /></a>
  <a href="https://github.com/KAVALDi" title="KAVALDi"><img src="https://github.com/KAVALDi.png?size=96" width="64" height="64" alt="KAVALDi" /></a>
  <a href="https://github.com/trincaxt" title="trincaxt"><img src="https://github.com/trincaxt.png?size=96" width="64" height="64" alt="trincaxt" /></a>
  <a href="https://github.com/Nescabir" title="Nescabir"><img src="https://github.com/Nescabir.png?size=96" width="64" height="64" alt="Nescabir" /></a>
  <a href="https://github.com/claude" title="claude"><img src="https://github.com/claude.png?size=96" width="64" height="64" alt="claude" /></a>
  <a href="https://github.com/u0f" title="u0f"><img src="https://github.com/u0f.png?size=96" width="64" height="64" alt="u0f" /></a>
  <a href="https://github.com/ItsSKYT" title="ItsSKYT"><img src="https://github.com/ItsSKYT.png?size=96" width="64" height="64" alt="ItsSKYT" /></a>
  <a href="https://github.com/VitzS7" title="VitzS7"><img src="https://github.com/VitzS7.png?size=96" width="64" height="64" alt="VitzS7" /></a>
  <a href="https://github.com/callmejaf" title="callmejaf"><img src="https://github.com/callmejaf.png?size=96" width="64" height="64" alt="callmejaf" /></a>
</p>
<!-- contributors:end -->

Everyone with a merged commit upstream, from the upstream contributors list ([graph](https://github.com/Nanda070/phoecord/graphs/contributors)). The [Contributors workflow](.github/workflows/contributors.yml) that refreshed this block runs in the upstream repository only, so the block is a snapshot. Want to join? See [`CONTRIBUTING.md`](CONTRIBUTING.md).

Also thanks to [mKonic](https://github.com/mKonic) for the Linux port (menus, settings, clipboard, frame scripts and more, #929-#947) and [VitzS7](https://github.com/VitzS7) for Linux 2.0.101652 menus and settings (#948, closed as a duplicate of work that landed the same day).

Thanks to [Zed](https://github.com/zed-industries/zed) for open-sourcing GPUI. Not affiliated with Discord Inc. or Zed Industries.

---

<p align="center">
  <sub>© 2026 Cheterin Group · <a href="LICENSE">GPL-3.0</a> · <a href="SECURITY.md">report a leak privately</a> · terms: <a href="docs/TERMS.md">EN</a> / <a href="docs/TERMS.ru.md">RU</a> / <a href="docs/TERMS.ja.md">JA</a></sub>
</p>
