# phoecord-installer-gui

The PhoeCord installer window (`phoecord-installer`), without a terminal: the terms of use, then
the tabs Install (install, repair and uninstall for Discord Phoenix), Themes, Settings and About.
All changes to the computer's Discord go through `phoecord-installer`, the same code
`phoecord setup` and `phoecord uninstall` run.

The window starts the `phoecord` binary for shortcuts and "Open Discord", so ship both files in
one folder (or point `PHOECORD_BIN` at it).

```bash
cargo build -p phoecord-cli -p phoecord-installer-gui
./target/debug/phoecord-installer                    # the real thing
./target/debug/phoecord-installer --dry-run --demo   # sandbox + made-up Discord Phoenix installs
```

`--dry-run` keeps every folder under `PHOECORD_GUI_SANDBOX` (default `<temp>/phoecord-gui-dry-run`)
and simulates the registry, launchd and systemd; nothing outside the sandbox changes.

Look: one palette in `src/theme.rs`, motion in `src/motion.rs` (interruptible tweens, custom
easing, "Reduce motion" in Settings). Font: SF Pro from the system when installed (never shipped), else the bundled Fluxer Sans,
with Onest also bundled and pickable in Settings (both SIL OFL 1.1); icons:
Phosphor (MIT, through `egui-phosphor`). Japanese uses the OS Japanese font.
