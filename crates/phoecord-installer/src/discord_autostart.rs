//! Open Discord through PhoeCord at sign-in (Windows).
//!
//! Discord's own installer adds `Discord` (and its other channels' names) to
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (`Update.exe --processStart ...`), so at
//! sign-in the plain client starts, without PhoeCord. With this option on:
//!
//! * PhoeCord writes its own Run value ([`VALUE_NAME`]) that runs the command of the "Discord
//!   (PhoeCord)" shortcut for the picked install;
//! * Discord's own Run values are removed, each one logged as a [`Step::DiscordRunKeyRemoved`], and
//!   Discord's `OPEN_ON_STARTUP` in its `settings.json` is set to `false` (logged too), because
//!   Discord writes its Run value again whenever that setting is on;
//! * Task Manager's "disabled" state of Discord's entry (`...\Explorer\StartupApproved\Run`, first
//!   byte `03`) is carried over: PhoeCord's value gets the same 12 bytes (logged as a
//!   [`Step::DiscordRunKeyDisabledKept`]), so a start-up entry the user switched off stays off;
//! * turning the option off, and `uninstall`, put every removed value and setting back exactly
//!   (Discord's `StartupApproved` state too) and drop PhoeCord's own state;
//! * `phoecord run` and `phoecord launch` call [`enforce`], which takes a value that came back away
//!   again;
//! * Discord's "Start minimized" lives in its own Run value (`--start-minimized`): when the value
//!   PhoeCord's entry replaces has it, PhoeCord's command gets [`MINIMIZED`] too, and follows when
//!   Discord writes its value again with the setting changed ([`follow_minimized`]).
//!
//! The decisions (which values go, what command is written, what is put back) are plain functions;
//! the registry goes through [`System`], so tests use the fake one.
//!
//! Linux (`~/.config/autostart`) and macOS are not covered yet: everything here answers
//! [`Outcome::Unsupported`] there.

use crate::Channel;
use crate::discover::Client;
use crate::log::{Entry, InstallLog, Step};
use crate::shortcut::{self, Target};
use crate::system::{Env, Os, System, bytes_of, hex_of};
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

/// PhoeCord's Run value.
pub const VALUE_NAME: &str = "PhoeCord Discord";
/// The Run values Discord's own installer writes (its channels' names; the early-access
/// Phoenix of each lives in that channel's folder).
pub const DISCORD_VALUES: [&str; 3] = crate::discover::WINDOWS_CHANNEL_DIRS;
/// The folders under the user's config folder (`%APPDATA%`) that hold each channel's
/// `settings.json`.
const SETTINGS_DIRS: [&str; 3] = crate::discover::WINDOWS_CHANNEL_CONFIG_DIRS;
const SETTINGS_KEY: &str = "OPEN_ON_STARTUP";
/// A file in the data folder: the user turned the option off, so a repair or a new setup does not
/// turn it on again.
pub const OPT_OUT_FILE: &str = "no-discord-autostart";

/// The switch of Discord's own Run value that starts it without its window.
pub const START_MINIMIZED: &str = "--start-minimized";
/// What PhoeCord's command adds then: `phoecord launch --minimized` passes [`START_MINIMIZED`] on
/// to Discord Phoenix.
pub const MINIMIZED: &str = "--minimized";

/// What was done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Not on this OS (Linux and macOS: later).
    Unsupported(Os),
    /// The user turned the option off (see [`OPT_OUT_FILE`]); nothing was changed.
    OptedOut,
    /// Portable mode: the PC's Run key and Discord's settings are never touched.
    Portable,
    /// The option is on: PhoeCord's value is written; these are the names of Discord's own Run
    /// values taken away now.
    Enabled { removed: Vec<String> },
}

/// The command PhoeCord's Run value runs: `"<phoecord.exe>" launch --channel <c>`, plus
/// `--client "<folder>"` for an install that is not the first of its channel. Exactly what the
/// "Discord (PhoeCord)" shortcut runs.
#[must_use]
pub fn command(env: &Env, t: &Target) -> String {
    // A quote or control character in the path never ends the quoted program early.
    let exe = shortcut::strip_controls(&env.phoecord_exe.display().to_string()).replace('"', "");
    // A trailing backslash would escape the closing quote.
    let trailing = exe.len() - exe.trim_end_matches('\\').len();
    let exe = format!("{exe}{}", "\\".repeat(trailing));
    format!("\"{exe}\" {}", shortcut::target_arguments(t))
}

/// `command` with [`MINIMIZED`] at its end, or without it.
#[must_use]
pub fn with_minimized(command: &str, on: bool) -> String {
    let base = command
        .strip_suffix(MINIMIZED)
        .map_or(command, str::trim_end);
    if on {
        format!("{base} {MINIMIZED}")
    } else {
        base.to_string()
    }
}

/// Whether Discord's own Run value starts it minimized.
#[must_use]
pub fn starts_minimized(value: &str) -> bool {
    value
        .split(|c: char| c.is_whitespace() || c == '"')
        .any(|w| w == START_MINIMIZED)
}

/// The channel a PhoeCord command starts (`... launch --channel <c> ...`).
fn channel_of(command: &str) -> Option<Channel> {
    let mut words = command.split_whitespace();
    words.find(|w| *w == "--channel")?;
    crate::launch::parse_channel(words.next()?)
}

/// What PhoeCord's command should be after Discord's own value for its channel was taken away:
/// with [`MINIMIZED`] when the newest such value had [`START_MINIMIZED`]. `None`: nothing to
/// change (no such value logged, or the command already says the same).
#[must_use]
pub fn minimized_command(entries: &[Entry]) -> Option<String> {
    let current = entries.iter().rev().find_map(|e| match &e.step {
        Step::DiscordRunKey { value, .. } => Some(value.clone()),
        _ => None,
    })?;
    let own = own_value_of(channel_of(&current)?);
    let minimized = entries.iter().rev().find_map(|e| match &e.step {
        Step::DiscordRunKeyRemoved { name, value, .. } if name.eq_ignore_ascii_case(own) => {
            Some(starts_minimized(value))
        }
        _ => None,
    })?;
    let want = with_minimized(&current, minimized);
    (want != current).then_some(want)
}

/// Brings PhoeCord's Run value in line with Discord's "Start minimized" ([`minimized_command`]):
/// the value is written and its log line changed. `true` when it changed.
pub fn follow_minimized(sys: &dyn System, log: &InstallLog) -> Result<bool> {
    let entries = log.read()?;
    let Some(want) = minimized_command(&entries) else {
        return Ok(false);
    };
    sys.run_key_set(VALUE_NAME, &want)?;
    log.update(|entries| {
        let mut changed = false;
        for e in entries.iter_mut() {
            if let Step::DiscordRunKey { value, .. } = &mut e.step
                && *value != want
            {
                value.clone_from(&want);
                changed = true;
            }
        }
        Ok(changed)
    })?;
    Ok(true)
}

/// Is this Run value one of Discord's own? Its name is one of [`DISCORD_VALUES`] (the registry
/// ignores case) and it starts Discord through `Update.exe`; a value that merely has such a name
/// but runs something else is not touched.
#[must_use]
pub fn is_discord_value(name: &str, value: &str) -> bool {
    if !DISCORD_VALUES.iter().any(|n| n.eq_ignore_ascii_case(name)) {
        return false;
    }
    // The program itself, not the word somewhere in the line: a value named `Discord`
    // that runs something else with `update.exe` in its arguments is not Discord's.
    // Discord's own is `<channel folder>\Update.exe --processStart ...`.
    let value = value.trim_start();
    let program = match value.strip_prefix('"') {
        Some(rest) => rest.split('"').next().unwrap_or_default().to_string(),
        None => {
            // Unquoted, the path may still hold spaces (`C:\Users\John
            // Smith\...\Discord\Update.exe --processStart ...`): the program
            // ends at the `\Update.exe` boundary, not at the first space.
            let lower = value.to_ascii_lowercase();
            let mut found = None;
            for (at, _) in lower.match_indices("update.exe") {
                let before_ok = at > 0 && matches!(lower.as_bytes()[at - 1], b'\\' | b'/');
                let after = &value[at + "update.exe".len()..];
                if before_ok && (after.is_empty() || after.starts_with(char::is_whitespace)) {
                    found = Some(value[..at + "update.exe".len()].to_string());
                    break;
                }
            }
            found.unwrap_or_else(|| {
                value
                    .split_whitespace()
                    .next()
                    .unwrap_or_default()
                    .to_string()
            })
        }
    };
    let program = program.as_str();
    let mut parts = program.rsplit(['\\', '/']);
    let file = parts.next().unwrap_or_default();
    let folder = parts.next().unwrap_or_default();
    file.eq_ignore_ascii_case("Update.exe")
        && DISCORD_VALUES
            .iter()
            .any(|n| n.eq_ignore_ascii_case(folder))
}

/// The values of `run` (a listing of the Run key) that are Discord's own and have to go.
#[must_use]
pub fn values_to_remove(run: &[(String, String)]) -> Vec<(String, String)> {
    run.iter()
        .filter(|(n, v)| is_discord_value(n, v))
        .cloned()
        .collect()
}

/// Is this `StartupApproved\Run` value "disabled"? Task Manager writes 12 bytes whose first byte is
/// `02` (or `06`) for enabled and `03` for disabled; any odd first byte means disabled.
#[must_use]
pub fn is_disabled_state(bytes: &[u8]) -> bool {
    bytes.first().is_some_and(|b| b & 1 == 1)
}

/// The Run value of Discord's own that `channel`'s PhoeCord entry replaces. Phoenix has none of
/// its own: the plain Discord's entry is what it replaces.
#[must_use]
pub fn own_value_of(channel: Channel) -> &'static str {
    match channel {
        Channel::Phoenix => "Discord",
    }
}

/// The state PhoeCord's entry for `channel` inherits: the disabled state of the Discord value it
/// replaces, among `removed` (name, its `StartupApproved` bytes). `None` when that entry was
/// enabled or had no state.
#[must_use]
pub fn state_to_keep(channel: Channel, removed: &[(String, Option<Vec<u8>>)]) -> Option<Vec<u8>> {
    removed
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(own_value_of(channel)))
        .and_then(|(_, b)| b.clone())
        .filter(|b| is_disabled_state(b))
}

/// The state of `name` in a `StartupApproved\Run` listing (the registry ignores case).
fn approved_of(list: &[(String, Vec<u8>)], name: &str) -> Option<Vec<u8>> {
    list.iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, b)| b.clone())
}

/// Did the user switch PhoeCord's entry off in Task Manager? A failed read says no.
#[must_use]
pub fn disabled_in_task_manager(env: &Env, sys: &dyn System) -> bool {
    env.os == Os::Windows
        && !env.portable
        && sys
            .startup_approved_list()
            .ok()
            .and_then(|l| approved_of(&l, VALUE_NAME))
            .is_some_and(|b| is_disabled_state(&b))
}

/// Put a removed Discord Run value back, with the `StartupApproved` state it had.
pub(crate) fn restore_run_value(
    sys: &dyn System,
    name: &str,
    value: &str,
    approved: Option<&str>,
) -> Result<()> {
    sys.run_key_set(name, value)?;
    if let Some(bytes) = approved.and_then(bytes_of) {
        sys.startup_approved_set(name, &bytes)?;
    }
    Ok(())
}

/// What turning the option off puts back: the removed Run values, in the order they were removed.
#[must_use]
pub fn restore_list(entries: &[Entry]) -> Vec<(String, String)> {
    entries
        .iter()
        .filter_map(|e| match &e.step {
            Step::DiscordRunKeyRemoved { name, value, .. } => Some((name.clone(), value.clone())),
            _ => None,
        })
        .collect()
}

/// `settings.json` text with `"OPEN_ON_STARTUP": true` changed to `false` (nothing else touched:
/// spacing and key order stay), or `None` when the key is missing or already not `true`.
#[must_use]
pub fn open_on_startup_off(text: &str) -> Option<String> {
    flip_open_on_startup(text, "true", "false")
}

/// The reverse of [`open_on_startup_off`].
#[must_use]
pub fn open_on_startup_on(text: &str) -> Option<String> {
    flip_open_on_startup(text, "false", "true")
}

fn flip_open_on_startup(text: &str, from: &str, to: &str) -> Option<String> {
    // Only the top-level key counts, as JSON reads it: the same words inside a string or
    // a nested object are not the setting, and an escaped key (`"OPEN_ON_STARTUP"`)
    // is. Every top-level occurrence is flipped, so a duplicated key cannot leave the
    // last one — the one Discord reads — saying the opposite.
    let parsed: serde_json::Value = serde_json::from_str(text).ok()?;
    if parsed
        .get(SETTINGS_KEY)
        .and_then(serde_json::Value::as_bool)
        != Some(from == "true")
    {
        return None;
    }
    let spans = top_level_value_spans(text, SETTINGS_KEY);
    if spans.is_empty() {
        return None;
    }
    let mut out = text.to_string();
    for (at, len) in spans.into_iter().rev() {
        // An earlier duplicate already saying `to` stays; the last one is `from`
        // (that is what the parse above read), so at least that one flips.
        if &out[at..at + len] == from {
            out.replace_range(at..at + len, to);
        }
    }
    serde_json::from_str::<serde_json::Value>(&out).ok()?;
    Some(out)
}

/// The byte spans of the values of the top-level `key` in the JSON object `text`, in
/// order. Empty when `text` is not an object holding it. Strings are read with their
/// escapes, so a key spelled with `\uXXXX` is found and braces in a string do not
/// change the depth.
fn top_level_value_spans(text: &str, key: &str) -> Vec<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut spans = Vec::new();
    let mut i = 0;
    let skip_ws = |mut i: usize| {
        while bytes.get(i).is_some_and(u8::is_ascii_whitespace) {
            i += 1;
        }
        i
    };
    // Reads the JSON string at `i` (a quote): its decoded text and the index past it.
    let read_string = |i: usize| -> Option<(String, usize)> {
        if bytes.get(i) != Some(&b'"') {
            return None;
        }
        let mut j = i + 1;
        while j < bytes.len() {
            match bytes[j] {
                b'\\' => j += 2,
                b'"' => {
                    let raw = &text[i..=j];
                    return Some((serde_json::from_str(raw).ok()?, j + 1));
                }
                _ => j += 1,
            }
        }
        None
    };
    // The index just past the JSON value at `i`.
    fn skip_value(
        text: &str,
        bytes: &[u8],
        mut i: usize,
        read_string: &dyn Fn(usize) -> Option<(String, usize)>,
    ) -> Option<usize> {
        match bytes.get(i)? {
            b'"' => read_string(i).map(|(_, j)| j),
            b'{' | b'[' => {
                let mut depth = 0usize;
                while i < bytes.len() {
                    match bytes[i] {
                        b'"' => i = read_string(i)?.1,
                        b'{' | b'[' => {
                            depth += 1;
                            i += 1;
                        }
                        b'}' | b']' => {
                            depth -= 1;
                            i += 1;
                            if depth == 0 {
                                return Some(i);
                            }
                        }
                        _ => i += 1,
                    }
                }
                None
            }
            _ => {
                while bytes
                    .get(i)
                    .is_some_and(|b| !b.is_ascii_whitespace() && !matches!(b, b',' | b'}' | b']'))
                {
                    i += 1;
                }
                Some(i)
            }
        }
        .filter(|_| !text.is_empty())
    }
    i = skip_ws(i);
    if bytes.get(i) != Some(&b'{') {
        return spans;
    }
    i += 1;
    loop {
        i = skip_ws(i);
        match bytes.get(i) {
            Some(b'}') | None => return spans,
            Some(b',') => {
                i += 1;
                continue;
            }
            _ => {}
        }
        let Some((name, after)) = read_string(i) else {
            return Vec::new();
        };
        i = skip_ws(after);
        if bytes.get(i) != Some(&b':') {
            return Vec::new();
        }
        i = skip_ws(i + 1);
        let Some(end) = skip_value(text, bytes, i, &read_string) else {
            return Vec::new();
        };
        if name == key {
            spans.push((i, end - i));
        }
        i = end;
    }
}

/// Where each Discord client's `settings.json` is.
#[must_use]
pub fn settings_files(env: &Env) -> Vec<PathBuf> {
    SETTINGS_DIRS
        .iter()
        .map(|d| env.config_home.join(d).join("settings.json"))
        .collect()
}

fn opt_out_path(env: &Env) -> PathBuf {
    env.data_dir.join(OPT_OUT_FILE)
}

/// Did the user turn the option off?
#[must_use]
pub fn opted_out(env: &Env) -> bool {
    opt_out_path(env).exists()
}

/// Remember (or forget) that the user turned the option off.
pub fn set_opted_out(env: &Env, off: bool) -> Result<()> {
    let p = opt_out_path(env);
    if off {
        std::fs::create_dir_all(&env.data_dir)?;
        if shortcut::is_symlink(&p) {
            std::fs::remove_file(&p)?;
        }
        std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&p)?;
    } else if let Err(e) = std::fs::remove_file(&p)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        return Err(e).with_context(|| format!("removing {}", p.display()));
    }
    Ok(())
}

/// Is PhoeCord's Run value in place (the install log says so)?
#[must_use]
pub fn is_on(env: &Env) -> bool {
    env.os == Os::Windows
        && InstallLog::in_dir(&env.data_dir).read().is_ok_and(|e| {
            e.iter()
                .any(|e| matches!(e.step, Step::DiscordRunKey { .. }))
        })
}

/// The command PhoeCord's Run value runs now, from the install log; `None` when the option is off.
#[must_use]
pub fn current_command(env: &Env) -> Option<String> {
    InstallLog::in_dir(&env.data_dir)
        .read()
        .ok()?
        .into_iter()
        .rev()
        .find_map(|e| match e.step {
            Step::DiscordRunKey { value, .. } => Some(value),
            _ => None,
        })
}

/// The [`Target`] to open at sign-in when none was picked: the first of `listed`.
#[must_use]
pub fn default_target(listed: &[Client]) -> Option<Target> {
    listed.first().map(|c| Target::of(listed, c))
}

/// Turn the option on for `t`: write PhoeCord's Run value and take Discord's own away. Safe to
/// repeat. Does nothing (and says so) when the user turned the option off.
pub fn enable(env: &Env, sys: &dyn System, log: &InstallLog, t: &Target) -> Result<Outcome> {
    enable_with(env, sys, log, t, true)
}

/// Like [`enable`], for the user asking for it just now (the Settings switch, `phoecord autostart
/// discord on`): a "disabled" state in Task Manager is not carried over, and PhoeCord's own one is
/// cleared, so the entry really is on.
pub fn enable_explicit(
    env: &Env,
    sys: &dyn System,
    log: &InstallLog,
    t: &Target,
) -> Result<Outcome> {
    enable_with(env, sys, log, t, false)
}

fn enable_with(
    env: &Env,
    sys: &dyn System,
    log: &InstallLog,
    t: &Target,
    keep_disabled: bool,
) -> Result<Outcome> {
    if env.skip_host_write("opening Discord at sign-in (Run key, Discord's settings)") {
        return Ok(Outcome::Portable);
    }
    if env.os != Os::Windows {
        return Ok(Outcome::Unsupported(env.os));
    }
    if opted_out(env) {
        return Ok(Outcome::OptedOut);
    }
    let step = Step::DiscordRunKey {
        name: VALUE_NAME.into(),
        value: command(env, t),
    };
    // Log the new value before writing it, and only forget another
    // install's line once the write landed: a failed write must not leave
    // the registry holding a value no log line names, or uninstall would
    // never remove it.
    log.record(step.clone())?;
    if let Step::DiscordRunKey { name, value } = &step {
        sys.run_key_set(name, value)?;
    }
    log.update(|entries| {
        let before = entries.len();
        entries.retain(|e| !matches!(e.step, Step::DiscordRunKey { .. }) || e.step == step);
        Ok(entries.len() != before)
    })?;
    let taken = suppress_states(env, sys, log)?;
    follow_minimized(sys, log)?;
    if keep_disabled {
        let states: Vec<_> = taken.iter().map(|(n, b)| (n.clone(), b.clone())).collect();
        // A first enable cut off after Discord's value was taken away (its
        // disabled state logged with the removal) but before PhoeCord's own
        // state was set: the logged state is applied now, unless PhoeCord's
        // entry already has a state of its own (the user's later choice).
        let logged_state = || {
            let own = own_value_of(t.channel);
            let has_own = sys
                .startup_approved_list()
                .ok()
                .is_some_and(|l| approved_of(&l, VALUE_NAME).is_some());
            if has_own {
                return None;
            }
            log.read()
                .ok()?
                .into_iter()
                .rev()
                .find_map(|e| match e.step {
                    Step::DiscordRunKeyRemoved {
                        name,
                        approved: Some(approved),
                        ..
                    } if name.eq_ignore_ascii_case(own) => {
                        bytes_of(&approved).filter(|b| is_disabled_state(b))
                    }
                    _ => None,
                })
        };
        if let Some(bytes) = state_to_keep(t.channel, &states).or_else(logged_state) {
            let approved = hex_of(&bytes);
            let step = Step::DiscordRunKeyDisabledKept {
                name: VALUE_NAME.into(),
                approved,
            };
            // Log first, so that a crash in between is still undone.
            if !log.read()?.iter().any(|e| e.step == step) {
                log.record(step)?;
            }
            sys.startup_approved_set(VALUE_NAME, &bytes)?;
        }
    } else {
        // Explicit "on": whatever Task Manager state PhoeCord's entry has is cleared.
        let _ = sys.startup_approved_delete(VALUE_NAME);
        log.update(|entries| {
            let before = entries.len();
            entries.retain(|e| !matches!(e.step, Step::DiscordRunKeyDisabledKept { .. }));
            Ok(entries.len() != before)
        })?;
    }
    Ok(Outcome::Enabled {
        removed: taken.into_iter().map(|(n, _)| n).collect(),
    })
}

/// Take Discord's own Run values away (logging each first, so a crash in between still lets
/// `uninstall` put it back) and set Discord's own `OPEN_ON_STARTUP` to `false`. Returns the names
/// of the Run values removed now.
fn suppress(env: &Env, sys: &dyn System, log: &InstallLog) -> Result<Vec<String>> {
    Ok(suppress_states(env, sys, log)?
        .into_iter()
        .map(|(n, _)| n)
        .collect())
}

/// [`suppress`], with the Task Manager state each removed Discord value had. That state is logged
/// with the removal (undoing puts it back) and its orphan is deleted with the value.
fn suppress_states(
    env: &Env,
    sys: &dyn System,
    log: &InstallLog,
) -> Result<Vec<(String, Option<Vec<u8>>)>> {
    let mut removed = Vec::new();
    let list = values_to_remove(&sys.run_key_list()?);
    let approved = if list.is_empty() {
        Vec::new()
    } else {
        sys.startup_approved_list().unwrap_or_else(|e| {
            tracing::warn!("reading Task Manager's start-up states: {e:#}");
            Vec::new()
        })
    };
    for (name, value) in list {
        let state = approved_of(&approved, &name);
        record_removed(log, &name, value, state.as_deref().map(hex_of))?;
        sys.run_key_delete(&name)?;
        if state.is_some() {
            // The orphan would only mislead; undoing writes it back from the log.
            let _ = sys.startup_approved_delete(&name);
        }
        removed.push((name, state));
    }
    for path in settings_files(env) {
        if let Err(e) = switch_off_setting(log, &path) {
            // Not worth failing the option for: the Run value is gone anyway.
            tracing::warn!("{}: {e:#}", path.display());
        }
    }
    Ok(removed)
}

/// Logs a Discord Run value about to be removed. Discord writes its value again when one of its
/// own start-up settings changes: then the line of the earlier one is changed instead of a second
/// one added, so undoing puts back Discord's newest value (and the Task Manager state logged
/// first, when the new value has none).
fn record_removed(
    log: &InstallLog,
    name: &str,
    value: String,
    approved: Option<String>,
) -> Result<()> {
    log.update(|entries| {
        let earlier = entries.iter_mut().find_map(|e| match &mut e.step {
            Step::DiscordRunKeyRemoved {
                name: n,
                value: v,
                approved: a,
            } if n.eq_ignore_ascii_case(name) => Some((v, a)),
            _ => None,
        });
        match earlier {
            Some((v, a)) => {
                *v = value;
                if approved.is_some() {
                    *a = approved;
                }
            }
            None => entries.push(Entry {
                ts: crate::update::now(),
                step: Step::DiscordRunKeyRemoved {
                    name: name.to_string(),
                    value,
                    approved,
                },
            }),
        }
        Ok(true)
    })
}

/// Discord's `settings.json`, read bounded and never through a link: the write below
/// replaces the file itself, and a link would send it into whatever it points at.
fn read_settings(path: &Path) -> Option<String> {
    String::from_utf8(shortcut::read_capped(path, 4 * 1024 * 1024)?).ok()
}

fn switch_off_setting(log: &InstallLog, path: &Path) -> Result<()> {
    if shortcut::is_symlink(path) {
        anyhow::bail!("{} is a link; not rewriting through it", path.display());
    }
    let Some(text) = read_settings(path) else {
        // Missing is fine; present but unreadable (too large, not text) is
        // told, not silently taken for "already off".
        if std::fs::symlink_metadata(path).is_ok() {
            anyhow::bail!("{} could not be read as Discord's settings", path.display());
        }
        return Ok(());
    };
    let Some(new) = open_on_startup_off(&text) else {
        return Ok(());
    };
    // Log before the change, so that a crash in between is still undone.
    log.record(Step::DiscordOpenOnStartup {
        path: path.to_path_buf(),
    })?;
    write_settings_unless_changed(path, &text, &new, true)
}

/// Writes `new` over Discord's settings only while the file still holds
/// `before`: Discord rewrites the file itself, and a change that landed
/// between the read and here must not be overwritten with a stale copy.
/// One retry on the fresh text; `off` says which way the flip goes.
fn write_settings_unless_changed(path: &Path, before: &str, new: &str, off: bool) -> Result<()> {
    if read_settings(path).as_deref() == Some(before) {
        return write_atomic(path, new);
    }
    let Some(fresh) = read_settings(path) else {
        anyhow::bail!("{} changed while it was being rewritten", path.display());
    };
    let redone = if off {
        open_on_startup_off(&fresh)
    } else {
        open_on_startup_on(&fresh)
    };
    match redone {
        Some(text) if read_settings(path).as_deref() == Some(fresh.as_str()) => {
            write_atomic(path, &text)
        }
        // Already in the wanted state, or changed again: leave Discord's
        // newest file alone rather than clobbering it.
        _ => Ok(()),
    }
}

fn write_atomic(path: &Path, text: &str) -> Result<()> {
    // Not `phoecord_core::atomic::write`: that one follows a final link on purpose (a
    // config the user linked elsewhere), and Discord's settings are not PhoeCord's to
    // redirect. The random-name rename replaces the file itself.
    shortcut::write_file_replace(path, text.as_bytes())
}

/// Put Discord's `OPEN_ON_STARTUP` back to `true` where PhoeCord set it to `false`.
pub(crate) fn restore_setting(path: &Path) -> Result<()> {
    if shortcut::is_symlink(path) {
        anyhow::bail!("{} is a link; not rewriting through it", path.display());
    }
    let Some(text) = read_settings(path) else {
        // Present but unreadable: an error, so the log line stays and the
        // restore is retried instead of the setting staying off for good.
        if std::fs::symlink_metadata(path).is_ok() {
            anyhow::bail!("{} could not be read as Discord's settings", path.display());
        }
        return Ok(());
    };
    match open_on_startup_on(&text) {
        Some(new) => write_settings_unless_changed(path, &text, &new, false),
        None => Ok(()),
    }
}

/// On `run` and `launch`: when the option is on and Discord wrote its Run value (or its setting)
/// again, take it away again. Returns the names removed. Never changes anything when the option is
/// off. Errors are for the caller to log: starting Discord must not wait on this.
pub fn enforce(env: &Env, sys: &dyn System) -> Result<Vec<String>> {
    if env.skip_host_write("Discord's own autostart (Run key, Discord's settings)") {
        return Ok(Vec::new());
    }
    if !is_on(env) {
        return Ok(Vec::new());
    }
    let log = InstallLog::in_dir(&env.data_dir);
    let removed = suppress(env, sys, &log)?;
    if !removed.is_empty() && follow_minimized(sys, &log)? {
        tracing::info!("PhoeCord's start-up entry follows Discord's \"Start minimized\" again");
    }
    Ok(removed)
}

/// Turn the option off: delete PhoeCord's Run value, put back every Discord value and setting
/// that was taken away, and drop those steps from the log. Remembers the choice
/// ([`OPT_OUT_FILE`]), so a repair does not turn it on again.
pub fn disable(env: &Env, sys: &dyn System, log: &InstallLog) -> Result<()> {
    if env.skip_host_write("Discord's own autostart (Run key, Discord's settings)") {
        return Ok(());
    }
    if env.os != Os::Windows {
        return Ok(());
    }
    set_opted_out(env, true)?;
    let entries = log.read()?;
    let mut handled: Vec<Step> = Vec::new();
    let mut failed = false;
    for e in entries.into_iter().rev() {
        let done = match &e.step {
            Step::DiscordRunKey { name, .. } => {
                let ok = sys.run_key_delete(name).is_ok();
                let _ = sys.startup_approved_delete(name);
                ok
            }
            Step::DiscordRunKeyDisabledKept { name, .. } => {
                let _ = sys.startup_approved_delete(name);
                true
            }
            Step::DiscordRunKeyRemoved {
                name,
                value,
                approved,
            } => restore_run_value(sys, name, value, approved.as_deref()).is_ok(),
            Step::DiscordOpenOnStartup { path } => restore_setting(path).is_ok(),
            _ => continue,
        };
        if done {
            handled.push(e.step);
        } else {
            failed = true;
        }
    }
    // Only the lines dealt with go, from the log as it is now: a line another process
    // added while this ran is not dropped with them.
    log.update(|entries| {
        let before = entries.len();
        entries.retain(|e| !handled.contains(&e.step));
        Ok(entries.len() != before)
    })?;
    if failed {
        anyhow::bail!("could not put every Discord start-up entry back; try again");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Channel;
    use crate::system::fake::{FakeSystem, env};

    const UPDATE: &str =
        r#""C:\Users\u\AppData\Local\Discord\Update.exe" --processStart Discord.exe"#;

    fn reg(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }

    fn target(root: Option<&str>) -> Target {
        Target {
            channel: Channel::Phoenix,
            root: root.map(PathBuf::from),
        }
    }

    #[test]
    fn command_is_the_shortcuts_command() {
        let t = tempfile::tempdir().unwrap();
        let e = env(Os::Windows, t.path());
        let exe = e.phoecord_exe.display().to_string();
        assert_eq!(
            command(&e, &target(None)),
            format!("\"{exe}\" launch --channel phoenix")
        );
        assert_eq!(
            command(&e, &target(Some(r"D:\Discord Phoenix\app"))),
            format!("\"{exe}\" launch --channel phoenix --client \"D:\\Discord Phoenix\\app\"")
        );
    }

    #[test]
    fn picks_only_discords_own_values() {
        let run = reg(&[
            ("Discord", UPDATE),
            ("discordcanary", UPDATE),
            ("DiscordPTB", UPDATE),
            ("DiscordDevelopment", UPDATE),
            ("PhoeCord", r#""C:\p\phoecord.exe" run"#),
            (
                "PhoeCord Discord",
                r#""C:\p\phoecord.exe" launch --channel phoenix"#,
            ),
            ("Discord", "C:\\tools\\other.exe"),
            // The word in an argument, and another program's Update.exe: not Discord's.
            ("Discord", "C:\\tools\\other.exe --x Discord\\Update.exe"),
            (
                "Discord",
                "\"C:\\tools\\Update.exe\" --processStart Discord.exe",
            ),
            ("Steam", r#""C:\Steam\steam.exe" -silent"#),
        ]);
        let got: Vec<_> = values_to_remove(&run).into_iter().map(|(n, _)| n).collect();
        assert_eq!(
            got,
            // Not DiscordDevelopment: no early-access Phoenix PhoeCord starts there.
            ["Discord", "discordcanary", "DiscordPTB"]
        );
    }

    #[test]
    fn settings_text_changes_only_the_value() {
        let on = "{\n  \"IS_MAXIMIZED\": true,\n  \"OPEN_ON_STARTUP\" :  true ,\n  \"X\": 1\n}";
        let off = open_on_startup_off(on).unwrap();
        assert_eq!(
            off,
            "{\n  \"IS_MAXIMIZED\": true,\n  \"OPEN_ON_STARTUP\" :  false ,\n  \"X\": 1\n}"
        );
        assert_eq!(open_on_startup_on(&off).unwrap(), on);
        // Missing, already off, or not a plain boolean: nothing to do.
        assert_eq!(open_on_startup_off("{\"A\":1}"), None);
        assert_eq!(open_on_startup_off(&off), None);
        assert_eq!(open_on_startup_off("{\"OPEN_ON_STARTUP\":\"true\"}"), None);
        assert_eq!(open_on_startup_off("{\"OPEN_ON_STARTUP\":trueish}"), None);
        // The words in a string or a nested object are not the setting.
        let nested = "{\"X\":\"{\\\"OPEN_ON_STARTUP\\\": true}\",\"Y\":{\"OPEN_ON_STARTUP\":true}}";
        assert_eq!(open_on_startup_off(nested), None);
        // A duplicated key: the last one is what Discord reads, so both flip.
        let dup = "{\"OPEN_ON_STARTUP\":false,\"OPEN_ON_STARTUP\":true}";
        assert_eq!(
            open_on_startup_off(dup).unwrap(),
            "{\"OPEN_ON_STARTUP\":false,\"OPEN_ON_STARTUP\":false}"
        );
        // An escaped key is the same key.
        let escaped = "{\"OPEN_ON_STARTU\\u0050\":true}";
        assert_eq!(
            open_on_startup_off(escaped).unwrap(),
            "{\"OPEN_ON_STARTU\\u0050\":false}"
        );
    }

    #[test]
    fn off_on_other_systems() {
        let t = tempfile::tempdir().unwrap();
        for os in [Os::Linux, Os::MacOs] {
            let e = env(os, t.path());
            let sys = FakeSystem::default();
            let log = InstallLog::in_dir(&e.data_dir);
            assert_eq!(
                enable(&e, &sys, &log, &target(None)).unwrap(),
                Outcome::Unsupported(os)
            );
            assert!(sys.calls().is_empty());
        }
    }

    fn setup() -> (tempfile::TempDir, Env, FakeSystem, InstallLog) {
        let t = tempfile::tempdir().unwrap();
        let e = env(Os::Windows, t.path());
        std::fs::create_dir_all(&e.data_dir).unwrap();
        let sys = FakeSystem::default();
        *sys.run_values.borrow_mut() = reg(&[
            ("Discord", UPDATE),
            ("DiscordCanary", UPDATE),
            ("Steam", "steam.exe"),
        ]);
        let log = InstallLog::in_dir(&e.data_dir);
        (t, e, sys, log)
    }

    fn names(sys: &FakeSystem) -> Vec<String> {
        let mut v: Vec<_> = sys
            .run_values
            .borrow()
            .iter()
            .map(|(n, _)| n.clone())
            .collect();
        v.sort();
        v
    }

    #[test]
    fn enable_swaps_the_values_and_disable_restores_them_exactly() {
        let (_t, e, sys, log) = setup();
        let before = sys.run_values.borrow().clone();
        let out = enable(&e, &sys, &log, &target(None)).unwrap();
        assert_eq!(
            out,
            Outcome::Enabled {
                removed: vec!["Discord".into(), "DiscordCanary".into()]
            }
        );
        assert_eq!(names(&sys), ["PhoeCord Discord", "Steam"]);
        assert!(is_on(&e));
        assert_eq!(restore_list(&log.read().unwrap()).len(), 2);

        // Discord wrote its value again: enforce takes it away, logs it once.
        sys.run_values
            .borrow_mut()
            .push(("Discord".into(), UPDATE.into()));
        assert_eq!(enforce(&e, &sys).unwrap(), ["Discord"]);
        assert_eq!(restore_list(&log.read().unwrap()).len(), 2);
        assert_eq!(enforce(&e, &sys).unwrap(), Vec::<String>::new());

        disable(&e, &sys, &log).unwrap();
        let mut now = sys.run_values.borrow().clone();
        let mut want = before;
        now.sort();
        want.sort();
        assert_eq!(now, want);
        assert!(!is_on(&e));
        assert!(opted_out(&e));
        assert!(log.read().unwrap().is_empty());
        // Off: enabling again is refused until the user turns it on.
        assert_eq!(
            enable(&e, &sys, &log, &target(None)).unwrap(),
            Outcome::OptedOut
        );
        set_opted_out(&e, false).unwrap();
        assert!(matches!(
            enable(&e, &sys, &log, &target(None)).unwrap(),
            Outcome::Enabled { .. }
        ));
    }

    #[test]
    fn enforce_does_nothing_while_off() {
        let (_t, e, sys, _log) = setup();
        assert!(enforce(&e, &sys).unwrap().is_empty());
        assert!(!sys.calls().iter().any(|c| c.starts_with("run_key_delete")));
    }

    #[test]
    fn discords_start_minimized_is_carried_over_and_followed() {
        const MIN: &str = r#""C:\Users\u\AppData\Local\Discord\Update.exe" --processStart Discord.exe --process-start-args "--start-inactive --start-minimized""#;
        const SHOWN: &str = r#""C:\Users\u\AppData\Local\Discord\Update.exe" --processStart Discord.exe --process-start-args "--start-inactive""#;
        let (_t, e, sys, log) = setup();
        *sys.run_values.borrow_mut() = reg(&[("Discord", MIN), ("Steam", "steam.exe")]);
        let phoenix = Target {
            channel: Channel::Phoenix,
            root: None,
        };
        enable(&e, &sys, &log, &phoenix).unwrap();
        let ours = || {
            sys.run_values
                .borrow()
                .iter()
                .find(|(n, _)| n == VALUE_NAME)
                .map(|(_, v)| v.clone())
                .unwrap()
        };
        let exe = e.phoecord_exe.display().to_string();
        assert_eq!(
            ours(),
            format!("\"{exe}\" launch --channel phoenix --minimized")
        );
        assert_eq!(current_command(&e), Some(ours()));
        // The user turned "Start minimized" off in Discord: Discord writes its value again.
        sys.run_values
            .borrow_mut()
            .push(("Discord".into(), SHOWN.into()));
        assert_eq!(enforce(&e, &sys).unwrap(), ["Discord"]);
        assert_eq!(ours(), format!("\"{exe}\" launch --channel phoenix"));
        // One line per Discord value, its newest: that is what goes back.
        assert_eq!(
            restore_list(&log.read().unwrap()),
            [("Discord".to_string(), SHOWN.to_string())]
        );
        disable(&e, &sys, &log).unwrap();
        let mut now = sys.run_values.borrow().clone();
        now.sort();
        assert_eq!(now, reg(&[("Discord", SHOWN), ("Steam", "steam.exe")]));
    }

    #[test]
    fn the_minimized_switch_is_added_and_taken_off_once() {
        assert_eq!(with_minimized("x launch", true), "x launch --minimized");
        assert_eq!(
            with_minimized("x launch --minimized", true),
            "x launch --minimized"
        );
        assert_eq!(with_minimized("x launch --minimized", false), "x launch");
        assert!(starts_minimized(
            r#"a --process-start-args "--start-minimized""#
        ));
        assert!(!starts_minimized(
            r#"a --process-start-args "--start-inactive""#
        ));
        assert!(!starts_minimized("a --start-minimized-later"));
    }

    #[test]
    fn picking_another_install_replaces_the_value() {
        let (_t, e, sys, log) = setup();
        enable(&e, &sys, &log, &target(None)).unwrap();
        enable(&e, &sys, &log, &target(Some(r"D:\P\app"))).unwrap();
        let own: Vec<_> = sys
            .run_values
            .borrow()
            .iter()
            .filter(|(n, _)| n == VALUE_NAME)
            .cloned()
            .collect();
        assert_eq!(own.len(), 1);
        assert!(own[0].1.contains("--client"));
        let n = log
            .read()
            .unwrap()
            .iter()
            .filter(|e| matches!(e.step, Step::DiscordRunKey { .. }))
            .count();
        assert_eq!(n, 1);
    }

    #[test]
    fn settings_json_is_switched_off_and_back() {
        let (_t, e, sys, log) = setup();
        let file = e.config_home.join("discordcanary/settings.json");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let text = "{\"OPEN_ON_STARTUP\": true, \"START_MINIMIZED\": false}";
        std::fs::write(&file, text).unwrap();
        enable(&e, &sys, &log, &target(None)).unwrap();
        assert!(
            std::fs::read_to_string(&file)
                .unwrap()
                .contains("\"OPEN_ON_STARTUP\": false")
        );
        disable(&e, &sys, &log).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    }

    #[test]
    fn a_failed_restore_stays_in_the_log() {
        let (_t, e, sys, log) = setup();
        enable(&e, &sys, &log, &target(None)).unwrap();
        *sys.fail_on.borrow_mut() = Some("run_key_set".into());
        assert!(disable(&e, &sys, &log).is_err());
        assert_eq!(restore_list(&log.read().unwrap()).len(), 2);
    }

    const OFF: [u8; 12] = [3, 0, 0, 0, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff, 0x11, 0x22];
    const ON: [u8; 12] = [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

    fn approved(sys: &FakeSystem, name: &str) -> Option<Vec<u8>> {
        sys.approved
            .borrow()
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, b)| b.clone())
    }

    #[test]
    fn disabled_state_is_the_odd_first_byte() {
        assert!(is_disabled_state(&OFF));
        assert!(!is_disabled_state(&ON));
        assert!(!is_disabled_state(&[6, 0]));
        assert!(!is_disabled_state(&[]));
    }

    #[test]
    fn state_to_keep_looks_at_the_targets_own_value() {
        let removed = vec![
            ("Discord".to_string(), Some(ON.to_vec())),
            ("DiscordCanary".to_string(), Some(OFF.to_vec())),
        ];
        // Phoenix replaces the plain Discord entry, whose state here is enabled.
        assert_eq!(state_to_keep(Channel::Phoenix, &removed), None);
        let phoenix = vec![("discord".to_string(), Some(OFF.to_vec()))];
        assert_eq!(
            state_to_keep(Channel::Phoenix, &phoenix),
            Some(OFF.to_vec())
        );
    }

    #[test]
    fn a_disabled_discord_entry_stays_disabled_after_the_swap() {
        let (_t, e, sys, log) = setup();
        sys.approved
            .borrow_mut()
            .push(("Discord".into(), OFF.to_vec()));
        sys.approved
            .borrow_mut()
            .push(("DiscordCanary".into(), ON.to_vec()));
        let stable = Target {
            channel: Channel::Phoenix,
            root: None,
        };
        enable(&e, &sys, &log, &stable).unwrap();
        // PhoeCord's entry is disabled the same way; Discord's orphan is gone; logged.
        assert_eq!(approved(&sys, VALUE_NAME), Some(OFF.to_vec()));
        assert_eq!(approved(&sys, "Discord"), None);
        assert!(disabled_in_task_manager(&e, &sys));
        assert!(log.read().unwrap().iter().any(|x| matches!(
            &x.step,
            Step::DiscordRunKeyDisabledKept { name, approved } if name == VALUE_NAME && approved == &hex_of(&OFF)
        )));
        // A repair does not log it twice and keeps the state.
        enable(&e, &sys, &log, &stable).unwrap();
        let n = log
            .read()
            .unwrap()
            .iter()
            .filter(|x| matches!(x.step, Step::DiscordRunKeyDisabledKept { .. }))
            .count();
        assert_eq!(n, 1);
        assert_eq!(approved(&sys, VALUE_NAME), Some(OFF.to_vec()));

        // Off: Discord's value comes back with its own state, PhoeCord's state is gone.
        disable(&e, &sys, &log).unwrap();
        assert_eq!(approved(&sys, VALUE_NAME), None);
        assert_eq!(approved(&sys, "Discord"), Some(OFF.to_vec()));
        assert_eq!(approved(&sys, "DiscordCanary"), Some(ON.to_vec()));
        assert!(sys.run_values.borrow().iter().any(|(n, _)| n == "Discord"));
        assert!(log.read().unwrap().is_empty());
    }

    #[test]
    fn an_enabled_discord_entry_carries_nothing_over() {
        let (_t, e, sys, log) = setup();
        sys.approved
            .borrow_mut()
            .push(("Discord".into(), ON.to_vec()));
        enable(&e, &sys, &log, &target(None)).unwrap();
        assert_eq!(approved(&sys, VALUE_NAME), None);
        assert!(!disabled_in_task_manager(&e, &sys));
        assert!(
            !log.read()
                .unwrap()
                .iter()
                .any(|x| matches!(x.step, Step::DiscordRunKeyDisabledKept { .. }))
        );
    }

    #[test]
    fn explicit_on_clears_the_disabled_state() {
        let (_t, e, sys, log) = setup();
        // Phoenix replaces the plain Discord entry, so its disabled state is the one kept.
        sys.approved
            .borrow_mut()
            .push(("Discord".into(), OFF.to_vec()));
        enable(&e, &sys, &log, &target(None)).unwrap();
        assert!(disabled_in_task_manager(&e, &sys));
        enable_explicit(&e, &sys, &log, &target(None)).unwrap();
        assert!(!disabled_in_task_manager(&e, &sys));
        assert!(
            !log.read()
                .unwrap()
                .iter()
                .any(|x| matches!(x.step, Step::DiscordRunKeyDisabledKept { .. }))
        );
    }

    #[test]
    fn uninstall_puts_discords_state_back_and_drops_phoecords() {
        let (_t, e, sys, log) = setup();
        sys.approved
            .borrow_mut()
            .push(("DiscordCanary".into(), OFF.to_vec()));
        enable(&e, &sys, &log, &target(None)).unwrap();
        crate::uninstall::uninstall_all(&e, &sys).unwrap();
        assert_eq!(approved(&sys, VALUE_NAME), None);
        assert_eq!(approved(&sys, "DiscordCanary"), Some(OFF.to_vec()));
    }

    #[test]
    fn old_log_lines_without_a_state_still_read() {
        let line = r#"{"ts":1,"step":"discord_run_key_removed","name":"Discord","value":"x"}"#;
        let e: Entry = serde_json::from_str(line).unwrap();
        assert!(matches!(
            e.step,
            Step::DiscordRunKeyRemoved { approved: None, .. }
        ));
    }

    #[test]
    fn setup_phase_runs_and_uninstall_puts_everything_back() {
        use crate::install::{Phase, PhaseState, install_target_with_progress};
        let (_t, e, sys, _log) = setup();
        let before = sys.run_values.borrow().clone();
        let mut seen = Vec::new();
        let r = install_target_with_progress(&e, &sys, Some(&target(None)), &mut |p, s| {
            seen.push((p, s))
        })
        .unwrap();
        assert!(matches!(r.discord_autostart, Some(Outcome::Enabled { .. })));
        assert!(seen.contains(&(Phase::DiscordAutostart, PhaseState::Done)));
        // No "PhoeCord" Run value of the old proxy: only Discord's entry, swapped.
        assert_eq!(names(&sys), ["PhoeCord Discord", "Steam"]);
        crate::uninstall::uninstall_all(&e, &sys).unwrap();
        let mut now = sys.run_values.borrow().clone();
        let mut want = before;
        now.sort();
        want.sort();
        assert_eq!(now, want);
    }

    #[test]
    fn unquoted_discord_value_with_spaces_is_recognised() {
        assert!(is_discord_value(
            "Discord",
            r"C:\Users\John Smith\AppData\Local\Discord\Update.exe --processStart Discord.exe"
        ));
        assert!(!is_discord_value(
            "Discord",
            r"C:\Users\John Smith\evil.exe --processStart Discord.exe"
        ));
    }
}
