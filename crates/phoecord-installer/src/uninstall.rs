//! `uninstall_all`: undo every step in `install.log`, newest first, and say what was removed.
//!
//! Only what the log lists is touched. A step that fails stays in the log (so running uninstall again
//! retries it) and is reported; the other steps still run.

use crate::log::{Entry, InstallLog, Step};
use crate::system::{Env, System};
use anyhow::Result;
use std::path::{Path, PathBuf};

#[derive(Debug, Default)]
pub struct UninstallReport {
    /// What was removed.
    pub removed: Vec<Step>,
    /// Things left on purpose (a folder that still holds the user's files) or already gone.
    pub kept: Vec<(Step, Kept)>,
    /// `(step, why)` for steps that could not be undone; they remain in the log. `why` is the
    /// system's own error text.
    pub failed: Vec<(Step, String)>,
    /// Process ids of running PhoeCord processes that were stopped first.
    pub stopped: Vec<u32>,
    /// Why the running processes could not be stopped (the files are removed anyway).
    pub stop_failed: Option<String>,
}

/// Why a step was not undone but is not an error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    AlreadyGone,
    NotEmpty,
    /// The data folder, which still holds the log of failed steps.
    HoldsLog,
    /// A loader DLL whose content is no longer what PhoeCord wrote there: someone else's file now.
    NotOurs,
}

impl Kept {
    /// English text, for logs; the CLI localizes by variant.
    pub fn describe(self) -> &'static str {
        match self {
            Kept::AlreadyGone => "already gone",
            Kept::NotEmpty => "not empty",
            Kept::HoldsLog => "holds the log of failed steps",
            Kept::NotOurs => "changed by another program, left in place",
        }
    }
}

impl UninstallReport {
    pub fn is_clean(&self) -> bool {
        self.failed.is_empty() && self.stop_failed.is_none()
    }
}

enum Outcome {
    Removed,
    Kept(Kept),
}

/// Whether `path` itself is a link (a symlink, a Windows junction), not what it points at.
fn is_link(path: &Path) -> bool {
    path.symlink_metadata()
        .is_ok_and(|m| m.file_type().is_symlink())
}

/// Remove the link at `path`, never what it points at. A link to a folder is a file to unlink
/// on Unix and a folder to remove on Windows; try both, in that order.
fn remove_link(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) => match std::fs::remove_dir(path) {
            Ok(()) => Ok(()),
            Err(_) => Err(e),
        },
    }
}

/// Remove `path` whole: a file, a link (only the link), or a folder with everything in it.
/// Links inside a folder are removed as links, never followed into what they point at, so a
/// folder that was replaced by a link to the user's own files loses only the link.
pub(crate) fn remove_tree(path: &Path) -> std::io::Result<()> {
    remove_tree_inner(path, 0)
}

fn remove_tree_inner(path: &Path, depth: usize) -> std::io::Result<()> {
    if depth > 128 {
        return Err(std::io::Error::other(format!(
            "{} is nested too deep to remove",
            path.display()
        )));
    }
    let meta = std::fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() {
        return remove_link(path);
    }
    if !meta.is_dir() {
        return std::fs::remove_file(path);
    }
    let mut first_err = None;
    for entry in std::fs::read_dir(path)? {
        let entry = match entry {
            Ok(entry) => entry,
            Err(e) => {
                first_err.get_or_insert(e);
                continue;
            }
        };
        if let Err(e) = remove_tree_inner(&entry.path(), depth + 1) {
            first_err.get_or_insert(e);
        }
    }
    match std::fs::remove_dir(path) {
        Ok(()) => match first_err {
            Some(e) => Err(e),
            None => Ok(()),
        },
        Err(e) => Err(first_err.unwrap_or(e)),
    }
}

fn remove_file(path: &Path) -> Result<Outcome> {
    if is_link(path) {
        return match remove_link(path) {
            Ok(()) => Ok(Outcome::Removed),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Ok(Outcome::Kept(Kept::AlreadyGone))
            }
            Err(e) => Err(e.into()),
        };
    }
    match std::fs::remove_file(path) {
        Ok(()) => Ok(Outcome::Removed),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Outcome::Kept(Kept::AlreadyGone)),
        // A logged "file" that is really a folder: the macOS launcher `.app`
        // bundle, removed whole. Any other folder wearing a file's name
        // (terms-accepted, a signature .toml) is not emptied recursively.
        Err(_)
            if path.is_dir()
                && path
                    .extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("app")) =>
        {
            match remove_tree(path) {
                Ok(()) => Ok(Outcome::Removed),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    Ok(Outcome::Kept(Kept::AlreadyGone))
                }
                Err(e) => Err(e.into()),
            }
        }
        Err(e) => Err(e.into()),
    }
}

fn remove_dir(path: &Path) -> Result<Outcome> {
    // A logged folder replaced by a link: the link goes, what it points at stays.
    if is_link(path) {
        return match remove_link(path) {
            Ok(()) => Ok(Outcome::Removed),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Ok(Outcome::Kept(Kept::AlreadyGone))
            }
            Err(e) => Err(e.into()),
        };
    }
    match std::fs::remove_dir(path) {
        Ok(()) => Ok(Outcome::Removed),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Outcome::Kept(Kept::AlreadyGone)),
        // Not empty: it holds something that is not ours (plugins, config). Leave it.
        Err(_) if path.read_dir().is_ok_and(|mut d| d.next().is_some()) => {
            Ok(Outcome::Kept(Kept::NotEmpty))
        }
        Err(e) => Err(e.into()),
    }
}

/// Remove an unlogged file PhoeCord owns by name, and say so either way: gone is nothing, a
/// removal that fails is a failure, never a silent success.
fn note_remove_file(path: &Path, report: &mut UninstallReport) {
    let gone = if is_link(path) {
        remove_link(path)
    } else {
        std::fs::remove_file(path)
    };
    match gone {
        Ok(()) => report.removed.push(Step::File {
            path: path.to_path_buf(),
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => report.failed.push((
            Step::File {
                path: path.to_path_buf(),
            },
            e.to_string(),
        )),
    }
}

/// [`note_remove_file`] for a whole folder only PhoeCord writes to.
fn note_remove_tree(path: &Path, report: &mut UninstallReport) {
    note_remove_tree_owned(path, true, report);
}

/// [`note_remove_tree`], but a folder with anything in it (or a link) is only
/// removed whole from a data folder PhoeCord owns (its marker, see
/// `crate::log::OWNER_MARKER`). Without the marker the folder is left and
/// the refusal reported: fixed names like `cache` and `updates` in a folder
/// PhoeCord never owned are somebody else's, however they are named. An
/// empty folder still goes: nothing of anyone's is in it.
fn note_remove_tree_owned(path: &Path, owned: bool, report: &mut UninstallReport) {
    if !owned {
        let has_anything = is_link(path)
            || std::fs::read_dir(path).is_ok_and(|mut entries| entries.next().is_some());
        if has_anything {
            report.failed.push((
                Step::Dir {
                    path: path.to_path_buf(),
                },
                "left in place: the data folder has no PhoeCord ownership marker, so \
                 this folder was not removed whole; check it and delete it by hand \
                 if it is PhoeCord's"
                    .to_string(),
            ));
            return;
        }
    }
    match remove_tree(path) {
        Ok(()) => report.removed.push(Step::Dir {
            path: path.to_path_buf(),
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => report.failed.push((
            Step::Dir {
                path: path.to_path_buf(),
            },
            e.to_string(),
        )),
    }
}

/// Remove a folder only while it is empty (the user's own files in it stay, on purpose and
/// unreported); an empty one that cannot be removed is a failure.
fn note_remove_empty_dir(path: &Path, report: &mut UninstallReport) {
    if is_link(path) {
        note_remove_tree(path, report);
        return;
    }
    match std::fs::read_dir(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => report.failed.push((
            Step::Dir {
                path: path.to_path_buf(),
            },
            e.to_string(),
        )),
        Ok(mut entries) => {
            if entries.next().is_none() {
                note_remove_tree(path, report);
            }
        }
    }
}

/// Delete a Run value's Task Manager state. Deleting one that is not there fails on Windows,
/// so a failure is only a failure while the state is still listed afterwards.
fn delete_approved(sys: &dyn System, name: &str) -> Result<()> {
    match sys.startup_approved_delete(name) {
        Ok(()) => Ok(()),
        Err(e) => match sys.startup_approved_list() {
            Ok(list) if !list.iter().any(|(n, _)| n.eq_ignore_ascii_case(name)) => Ok(()),
            _ => Err(e),
        },
    }
}

/// A path as comparable parts: `.` dropped, `..` folded where it can be (a
/// `..` that would climb past the start stays, so it matches no root), the
/// Windows verbatim prefix dropped, and case folded on Windows, where the
/// file system folds it too. The log is a file in the data folder: whoever
/// can write it could otherwise name any file on the machine for
/// `uninstall` to delete, restore or run, so every step is checked against
/// what the installer actually creates before anything is undone.
fn normal_parts(path: &Path, os: crate::system::Os) -> Vec<String> {
    use std::path::Component;
    let mut parts: Vec<String> = Vec::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => match parts.last().map(String::as_str) {
                Some("..") | None => parts.push("..".to_string()),
                Some(_) => {
                    parts.pop();
                }
            },
            Component::RootDir => parts.push("/".to_string()),
            Component::Prefix(prefix) => {
                let text = prefix.as_os_str().to_string_lossy();
                let text = text.trim_start_matches(r"\\?\");
                parts.push(text.trim_end_matches(['\\', '/']).to_string());
            }
            Component::Normal(name) => parts.push(name.to_string_lossy().into_owned()),
        }
    }
    if os == crate::system::Os::Windows {
        for part in &mut parts {
            *part = part.to_ascii_lowercase();
        }
    }
    parts
}

/// Whether `path` is `root` itself (`or_equal`) or inside it, by parts, so
/// `/data-evil` is not inside `/data` and `..` cannot climb out unnoticed.
fn inside(path: &Path, root: &Path, os: crate::system::Os, or_equal: bool) -> bool {
    let (path, root) = (normal_parts(path, os), normal_parts(root, os));
    (path.len() > root.len() || (or_equal && path.len() == root.len())) && path.starts_with(&root)
}

/// Whether `path` sits directly in `root`.
fn directly_in(path: &Path, root: &Path, os: crate::system::Os) -> bool {
    let (path, root) = (normal_parts(path, os), normal_parts(root, os));
    path.len() == root.len() + 1 && path.starts_with(&root)
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Whether `name` is a shortcut PhoeCord makes: `Discord Phoenix
/// (PhoeCord)`, its folder-tagged and other-install forms, and a profile's
/// `Discord (PhoeCord, <name>)`.
fn our_shortcut_name(name: &str) -> bool {
    let stem = name
        .strip_suffix(".lnk")
        .or_else(|| name.strip_suffix(".desktop"))
        .or_else(|| name.strip_suffix(".app"))
        .unwrap_or(name);
    stem == "Discord Phoenix (PhoeCord)"
        || stem.starts_with("Discord Phoenix (PhoeCord, ")
        || stem.starts_with("Discord (PhoeCord")
}

/// The folders a `.lnk` PhoeCord made, or one of Discord's own it routed,
/// can be in: the Start menu (and Discord's folder in it), the taskbar pins
/// and the desktop.
/// Whether `path` sits directly in a folder called `Desktop`: the desktop
/// folder itself can be redirected (OneDrive, a moved profile) and `Env`
/// does not carry it, so its name is what can be checked, together with the
/// shortcut's own name.
fn in_desktop_folder(path: &Path) -> bool {
    path.parent()
        .and_then(|dir| dir.file_name())
        .is_some_and(|name| name.eq_ignore_ascii_case("Desktop"))
}

fn lnk_folders(env: &Env) -> Vec<PathBuf> {
    let mut out = vec![env.start_menu.clone(), env.start_menu.join("Discord Inc")];
    if let Some(microsoft) = env.start_menu.ancestors().nth(3) {
        out.push(microsoft.join(r"Internet Explorer\Quick Launch\User Pinned\TaskBar"));
    }
    out.push(env.home.join("Desktop"));
    out.push(env.home.join("OneDrive").join("Desktop"));
    out
}

/// The program a Run value runs, when it runs `phoecord` itself.
fn runs_phoecord(value: &str) -> bool {
    let value = value.trim_start();
    let program = match value.strip_prefix('"') {
        Some(rest) => rest.split('"').next().unwrap_or_default(),
        None => value.split_whitespace().next().unwrap_or_default(),
    };
    let file = program.rsplit(['\\', '/']).next().unwrap_or_default();
    file.eq_ignore_ascii_case("phoecord.exe") || file.eq_ignore_ascii_case("phoecord")
}

fn is_hex(text: &str, bytes: std::ops::RangeInclusive<usize>) -> bool {
    text.len().is_multiple_of(2)
        && bytes.contains(&(text.len() / 2))
        && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Why `step` is not one the installer could have logged, or `None` when it
/// is. A step that fails is not undone at all: it is reported as failed and
/// stays in the log, so a person can look at it instead of `uninstall`
/// acting on a crafted log (deleting a named file, writing a Run value,
/// disabling a named unit, unloading a named plist, retargeting a named
/// shortcut).
fn step_refusal(env: &Env, step: &Step) -> Option<String> {
    let os = env.os;
    let launch_agents = env.home.join("Library").join("LaunchAgents");
    let systemd_user = env.config_home.join("systemd").join("user");
    let applications = env.home.join("Applications");
    let refused = |what: &str| Some(format!("refused: {what} is not one PhoeCord logs"));
    match step {
        Step::Dir { path } => {
            let roots = [
                &env.data_dir,
                &env.loader_dir,
                &env.start_menu,
                &env.applications_dir,
                &applications,
                &launch_agents,
                &systemd_user,
                &env.config_home,
            ];
            // Inside a folder PhoeCord works in, one of those folders, or a
            // folder on the way to one that creating it logged (a few levels
            // up at most, and never the home folder or the root itself).
            let on_the_way = roots.iter().any(|root| {
                let (path, root) = (normal_parts(path, os), normal_parts(root, os));
                root.len() > path.len() && root.len() - path.len() <= 4 && root.starts_with(&path)
            });
            // A folder step only ever removes an empty folder, so a folder
            // on the way (the home folder included, when creating a shortcut
            // folder logged it) is allowed; the file system root is not.
            let allowed = normal_parts(path, os).len() > 1
                && (roots.iter().any(|root| inside(path, root, os, true)) || on_the_way);
            if allowed {
                None
            } else {
                refused("that folder")
            }
        }
        Step::File { path } => {
            let name = file_name(path);
            let lower = name.to_ascii_lowercase();
            let allowed = (directly_in(path, &env.data_dir, os)
                && matches!(name.as_str(), "terms-accepted" | "ca.pem" | "ca.key"))
                || ((directly_in(path, &env.data_dir.join("signatures"), os)
                    || directly_in(path, &env.loader_dir.join("signatures"), os))
                    && lower.ends_with(".toml"))
                || (directly_in(path, &env.start_menu, os)
                    && lower.ends_with(".lnk")
                    && our_shortcut_name(&name))
                || ((lnk_folders(env)
                    .iter()
                    .skip(2)
                    .any(|dir| directly_in(path, dir, os))
                    || in_desktop_folder(path))
                    && lower.ends_with(".lnk")
                    && our_shortcut_name(&name))
                || (directly_in(path, &env.applications_dir, os)
                    && lower.ends_with(".desktop")
                    && our_shortcut_name(&name))
                || (directly_in(path, &applications, os)
                    && lower.ends_with(".app")
                    && our_shortcut_name(&name))
                || (directly_in(path, &launch_agents, os)
                    && lower.ends_with(".plist")
                    && lower.contains("phoecord"))
                || (directly_in(path, &systemd_user, os)
                    && lower.starts_with("phoecord")
                    && lower.ends_with(".service"))
                || (directly_in(path, &env.config_home.join("autostart"), os)
                    && lower.starts_with("phoecord")
                    && lower.ends_with(".desktop"));
            if allowed { None } else { refused("that file") }
        }
        Step::CaTrusted {
            ca_pem,
            fingerprint,
        } => {
            let allowed = directly_in(ca_pem, &env.data_dir, os)
                && file_name(ca_pem) == "ca.pem"
                && fingerprint.as_deref().is_none_or(|f| is_hex(f, 32..=32));
            if allowed {
                None
            } else {
                refused("that CA step")
            }
        }
        // The sign-in entry an older PhoeCord wrote, and PhoeCord's own
        // Discord entry: those names, running `phoecord`, nothing else.
        Step::RunKey { name, value } => {
            if name.eq_ignore_ascii_case("PhoeCord") && runs_phoecord(value) {
                None
            } else {
                refused("that Run value")
            }
        }
        Step::DiscordRunKey { name, value } => {
            if name.eq_ignore_ascii_case(crate::discord_autostart::VALUE_NAME)
                && runs_phoecord(value)
            {
                None
            } else {
                refused("that Run value")
            }
        }
        // Discord's own values go back only while they are Discord's own:
        // a known name running that channel's `Update.exe`.
        Step::DiscordRunKeyRemoved {
            name,
            value,
            approved,
        } => {
            let allowed = crate::discord_autostart::is_discord_value(name, value)
                && approved.as_deref().is_none_or(|a| is_hex(a, 1..=32));
            if allowed {
                None
            } else {
                refused("that Discord Run value")
            }
        }
        Step::DiscordRunKeyDisabledKept { name, approved } => {
            let allowed = name.eq_ignore_ascii_case(crate::discord_autostart::VALUE_NAME)
                && is_hex(approved, 12..=12);
            if allowed {
                None
            } else {
                refused("that Task Manager state")
            }
        }
        Step::DiscordOpenOnStartup { path } => {
            let allowed = ["discord", "discordptb", "discordcanary"]
                .iter()
                .any(|dir| {
                    let want = env.config_home.join(dir).join("settings.json");
                    normal_parts(path, os) == normal_parts(&want, os)
                });
            if allowed {
                None
            } else {
                refused("that settings file")
            }
        }
        Step::DiscordShortcutRouted {
            path,
            target,
            args,
            icon,
            show,
        } => {
            let name = file_name(path);
            let in_place = lnk_folders(env)
                .iter()
                .any(|dir| directly_in(path, dir, os))
                && name.to_ascii_lowercase().ends_with(".lnk")
                && name.to_ascii_lowercase().starts_with("discord");
            let was_discords =
                crate::discord_shortcuts::discord_of(&crate::discord_shortcuts::Link {
                    target: target.clone(),
                    args: args.clone(),
                    icon: icon.clone(),
                    show: *show,
                })
                .is_some();
            if in_place && was_discords && (0..=11).contains(show) {
                None
            } else {
                refused("that shortcut")
            }
        }
        Step::LaunchAgent { label, plist } => {
            let name = file_name(plist);
            let allowed = directly_in(plist, &launch_agents, os)
                && name.to_ascii_lowercase().ends_with(".plist")
                && name.to_ascii_lowercase().contains("phoecord")
                && label.to_ascii_lowercase().contains("phoecord")
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'));
            if allowed {
                None
            } else {
                refused("that LaunchAgent")
            }
        }
        Step::SystemdUnit { unit } => {
            // A unit name, never a path: `../` and `/` cannot appear.
            let pattern =
                regex::Regex::new(r"^phoecord[A-Za-z0-9_.@-]*\.(service|timer|socket|path)$")
                    .expect("a fixed pattern");
            if pattern.is_match(unit) {
                None
            } else {
                refused("that systemd unit")
            }
        }
        Step::LoaderWanted {
            channel,
            client_dir,
        } => {
            let folder = file_name(client_dir);
            let allowed = channel == crate::early_access::CHANNEL
                && crate::discover::WINDOWS_CHANNEL_DIRS
                    .iter()
                    .any(|dir| dir.eq_ignore_ascii_case(&folder))
                && client_dir
                    .parent()
                    .zip(env.loader_dir.parent())
                    .is_some_and(|(parent, local)| {
                        normal_parts(parent, os) == normal_parts(local, os)
                    });
            if allowed {
                None
            } else {
                refused("that loader opt-in")
            }
        }
        Step::LoaderCopy { path, sha256 } => {
            let folder = path
                .parent()
                .map(file_name)
                .unwrap_or_default()
                .to_ascii_lowercase();
            // In a channel folder beside the loader folder (`%LOCALAPPDATA%`),
            // where copies were actually made: a crafted log naming a
            // `version.dll` under any `app-*` folder on the disk, with that
            // file's own hash recorded, must not have it deleted.
            let in_place = path
                .parent()
                .and_then(Path::parent)
                .and_then(Path::parent)
                .zip(env.loader_dir.parent())
                .is_some_and(|(local, want)| normal_parts(local, os) == normal_parts(want, os));
            let allowed = file_name(path).eq_ignore_ascii_case(crate::loader::DLL_NAME)
                && (folder.starts_with("app-") || folder.starts_with("phoenix-"))
                && in_place
                && is_hex(sha256, 32..=32);
            if allowed {
                None
            } else {
                refused("that loader copy")
            }
        }
    }
}

/// Undo one `step`; `entries` is the whole log (a loader copy checks the hashes recorded for it).
fn undo(env: &Env, step: &Step, entries: &[Entry], sys: &dyn System) -> Result<Outcome> {
    match step {
        Step::Dir { path } => remove_dir(path),
        Step::File { path } => remove_file(path),
        Step::CaTrusted { .. } => sys.untrust_ca().map(|()| Outcome::Removed),
        Step::RunKey { name, .. } => sys.run_key_delete(name).map(|()| Outcome::Removed),
        Step::DiscordRunKey { name, .. } => {
            // Its Task Manager state goes with it; either one left behind is a failure, so
            // the step stays in the log and the next run retries it.
            delete_approved(sys, name)?;
            sys.run_key_delete(name).map(|()| Outcome::Removed)
        }
        Step::DiscordRunKeyDisabledKept { name, .. } => {
            delete_approved(sys, name)?;
            Ok(Outcome::Removed)
        }
        // Discord's own entries go back the way they were, Task Manager state included.
        Step::DiscordRunKeyRemoved {
            name,
            value,
            approved,
        } => crate::discord_autostart::restore_run_value(sys, name, value, approved.as_deref())
            .map(|()| Outcome::Removed),
        Step::DiscordOpenOnStartup { path } => {
            crate::discord_autostart::restore_setting(path).map(|()| Outcome::Removed)
        }
        Step::DiscordShortcutRouted { path, .. } => {
            let was = crate::discord_shortcuts::link_of(step).map(|(_, l)| l);
            match was {
                Some(was) => crate::discord_shortcuts::restore_one(env, sys, path, &was)
                    .map(|()| Outcome::Removed),
                None => Ok(Outcome::Removed),
            }
        }
        Step::LaunchAgent { plist, .. } => {
            // Unloading a plist that is already gone fails; that is not worth failing the step.
            if plist.exists() {
                sys.launchctl_unload(plist)?;
            }
            Ok(Outcome::Removed)
        }
        Step::SystemdUnit { unit } => {
            let disabled = sys.systemd_disable(unit);
            let file = env.config_home.join("systemd/user").join(unit);
            if disabled.is_err() && !file.exists() {
                // systemd refuses a unit whose file is gone, and would every time: what is left of
                // it is the link `enable` made. The process itself is stopped already.
                let link = file.with_file_name("default.target.wants").join(unit);
                match std::fs::remove_file(link) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                    _ => return Ok(Outcome::Removed),
                }
            }
            disabled.map(|()| Outcome::Removed)
        }
        // Only a record of the user's choice: nothing on disk to undo.
        Step::LoaderWanted { .. } => Ok(Outcome::Removed),
        // Ours only while it still holds bytes PhoeCord wrote there (this copy or a later update of
        // it); anything else is someone else's file now and stays.
        Step::LoaderCopy { path, .. } => match crate::loader::file_sha256(path)? {
            None => Ok(Outcome::Kept(Kept::AlreadyGone)),
            Some(h) if crate::loader::is_our_copy(entries, path, &h) => remove_file(path),
            Some(_) => Ok(Outcome::Kept(Kept::NotOurs)),
        },
    }
}

/// Stop the running PhoeCord processes (`phoecord stop`): those of this binary and of every
/// binary the install log names. The Windows setup runs this before it replaces files.
pub fn stop_phoecord(env: &Env, sys: &dyn System) -> Result<Vec<u32>> {
    let entries: Vec<Entry> = InstallLog::in_dir(&env.data_dir)
        .read()?
        .into_iter()
        .filter(|e| step_refusal(env, &e.step).is_none())
        .collect();
    sys.stop_phoecord(&phoecord_exes(env, &entries))
}

/// Undo everything the installer logged, newest step first.
pub fn uninstall_all(env: &Env, sys: &dyn System) -> Result<UninstallReport> {
    let log = InstallLog::in_dir(&env.data_dir);
    let entries = log.read()?;
    // Every step is checked against what the installer logs before any of
    // them is acted on (see `step_refusal`): a refused step is reported
    // failed and stays in the log, and nothing below reads it either.
    let refusals: Vec<Option<String>> =
        entries.iter().map(|e| step_refusal(env, &e.step)).collect();
    let valid: Vec<Entry> = entries
        .iter()
        .zip(&refusals)
        .filter(|(_, refusal)| refusal.is_none())
        .map(|(entry, _)| entry.clone())
        .collect();
    // Whether the data folder is PhoeCord's own, asked before anything in
    // it is removed (the marker goes last).
    let owned = crate::log::data_is_owned(&env.data_dir);
    let mut report = UninstallReport::default();
    // A PhoeCord process that keeps running holds its files: stop it before undoing anything.
    match sys.stop_phoecord(&phoecord_exes(env, &valid)) {
        Ok(pids) => report.stopped = pids,
        Err(e) => report.stop_failed = Some(format!("{e:#}")),
    }
    // The flow service an old version installed is outside the user's folders and never logged:
    // its own folder says whether it is there. A refused administrator question leaves it, and is
    // told.
    match sys.remove_flow() {
        Ok(Some(path)) => report.removed.push(Step::Dir { path }),
        Ok(None) => {}
        Err(e) => {
            let path = PathBuf::from("PhoeCord Flow");
            report.failed.push((Step::Dir { path }, format!("{e:#}")));
        }
    }
    let mut failed: Vec<Entry> = Vec::new(); // newest first
    // Every process that writes PhoeCord's state files is stopped before any of those files
    // is removed, in one order: a search that still runs holds its lock and would write its
    // result after it was removed. One that cannot be ended is told, like the processes
    // above, and its files are still tried.
    let ended = match sys.stop_warming(&phoecord_exes(env, &valid)) {
        Ok(pids) => !pids.is_empty(),
        Err(e) => {
            let why = format!("{e:#}");
            match &mut report.stop_failed {
                Some(before) => *before = format!("{before}; {why}"),
                None => report.stop_failed = Some(why),
            }
            false
        }
    };
    remove_own_ca_files(env, &valid, owned, &mut report);
    remove_build_markers(env, &mut report);
    remove_loader_files(env, ended, owned, &mut report);
    // The Phoenix check cache (2.2.8) is written by `launch`, never logged: PhoeCord's by definition.
    let cache = env.data_dir.join(crate::phoenix::CACHE_FILE);
    let cache_was_there = cache.symlink_metadata().is_ok();
    if crate::phoenix::remove_cache(&env.data_dir) {
        report.removed.push(Step::File { path: cache });
    } else if cache_was_there && cache.symlink_metadata().is_ok() {
        report.failed.push((
            Step::File { path: cache },
            "could not be removed".to_string(),
        ));
    }
    // The counts of the old safe mode, written by `launch` too.
    note_remove_tree_owned(&env.data_dir.join("safe-mode"), owned, &mut report);
    // The loader in early-access Phoenix: every `Discord\phoenix-*` folder, also those Discord
    // made after the log's last copy (the logged ones are undone below as well).
    if let Some(discord_dir) = crate::early_access::wanted(&valid) {
        for path in crate::early_access::remove_all(&discord_dir, &valid) {
            report.removed.push(Step::File { path });
        }
    }
    for path in crate::early_access::remove_markers(&env.data_dir) {
        report.removed.push(Step::File { path });
    }
    let had_log = log.path().exists();
    let mut rewrite_failed: Option<String> = None;
    for (i, entry) in entries.iter().enumerate().rev() {
        // The log lives in the data folder: once nothing but folders and the log are left to undo,
        // it goes too, or the folder could never be removed.
        if matches!(&entry.step, Step::Dir { path } if *path == env.data_dir)
            && refusals[i].is_none()
            && failed.is_empty()
            && entries[..i]
                .iter()
                .zip(&refusals[..i])
                .all(|(e, r)| r.is_none() && matches!(e.step, Step::Dir { .. }))
            && std::fs::remove_file(log.path()).is_ok()
        {
            report.removed.push(Step::File {
                path: log.path().to_path_buf(),
            });
            // The marker and the lock go with the log here only while
            // nothing else of the user's is in the folder, so the folder
            // itself can go below; with other files there the folder stays
            // and the marker is taken in `remove_leftovers` instead.
            if only_ours_left(&env.data_dir) {
                let _ = std::fs::remove_file(env.data_dir.join(crate::log::OWNER_MARKER));
                let _ = std::fs::remove_file(log.path().with_extension("log.lock"));
            }
        }
        let is_data_dir = matches!(&entry.step, Step::Dir { path } if *path == env.data_dir);
        let outcome = if let Some(why) = &refusals[i] {
            Some(Err(anyhow::anyhow!(why.clone())))
        } else if is_data_dir && !failed.is_empty() {
            // The log (and what the failed steps still need) lives here: try again next run.
            failed.push(entry.clone());
            report.kept.push((entry.step.clone(), Kept::HoldsLog));
            None
        } else {
            Some(undo(env, &entry.step, &entries, sys))
        };
        match outcome {
            None => {}
            Some(r) => match r {
                Ok(Outcome::Removed) => report.removed.push(entry.step.clone()),
                Ok(Outcome::Kept(why)) => report.kept.push((entry.step.clone(), why)),
                Err(e) => {
                    report.failed.push((entry.step.clone(), format!("{e:#}")));
                    failed.push(entry.clone());
                }
            },
        }
        // Keep the log in step with reality so an interrupted run can be resumed. Best effort: once
        // the data folder is gone there is no log left to write.
        let mut rest = entries[..i].to_vec();
        rest.extend(failed.iter().rev().cloned());
        if log.path().parent().is_some_and(Path::exists)
            && let Err(e) = log.rewrite(&rest)
        {
            // The log no longer matches what is left; a later run may redo a step, but the
            // failure is told instead of passing as a clean uninstall.
            rewrite_failed.get_or_insert_with(|| format!("{e:#}"));
        }
    }
    if let Some(why) = rewrite_failed
        && log.path().exists()
    {
        report.failed.push((
            Step::File {
                path: log.path().to_path_buf(),
            },
            why,
        ));
    }
    if failed.is_empty() {
        remove_leftovers(env, &log, had_log, &mut report);
    }
    Ok(report)
}

/// The text of a small file the log names (a plist, a unit), or empty: a
/// link is not followed and the read is capped, so a crafted log cannot have
/// `uninstall` read an endless or unrelated file to find a process to stop.
fn read_small(path: &Path) -> String {
    use std::io::Read as _;
    let Ok(meta) = path.symlink_metadata() else {
        return String::new();
    };
    if !meta.is_file() || meta.file_type().is_symlink() {
        return String::new();
    }
    let mut bytes = Vec::new();
    match std::fs::File::open(path).and_then(|f| f.take(256 * 1024).read_to_end(&mut bytes)) {
        Ok(_) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(_) => String::new(),
    }
}

/// The binaries that may be running PhoeCord: the one recorded in an old autostart entry, and
/// the current one.
fn phoecord_exes(env: &Env, entries: &[Entry]) -> Vec<PathBuf> {
    let mut out = vec![env.phoecord_exe.clone()];
    let mut add = |p: Option<PathBuf>| {
        if let Some(p) = p.filter(|p| !out.contains(p)) {
            out.push(p);
        }
    };
    for e in entries {
        match &e.step {
            Step::RunKey { value, .. } | Step::DiscordRunKey { value, .. } => {
                // `"<exe>" run` or `"<exe>" launch ...`
                add(value
                    .strip_prefix('"')
                    .and_then(|v| v.split_once('"'))
                    .map(|(exe, _)| PathBuf::from(exe)));
            }
            Step::LaunchAgent { plist, .. } => {
                let text = read_small(plist);
                let after = text.split("<array>").nth(1).unwrap_or("");
                // Only PhoeCord's own program: a crafted plist naming some
                // other program must not have that process stopped.
                add(after
                    .split_once("<string>")
                    .and_then(|(_, r)| r.split_once("</string>"))
                    .map(|(exe, _)| PathBuf::from(exe))
                    .filter(|exe| runs_phoecord(&exe.display().to_string())));
            }
            Step::File { path } if path.extension().is_some_and(|x| x == "service") => {
                let text = read_small(path);
                add(text
                    .lines()
                    .find_map(|l| l.strip_prefix("ExecStart=\""))
                    .and_then(|l| l.split_once('"'))
                    .map(|(exe, _)| PathBuf::from(exe))
                    .filter(|exe| runs_phoecord(&exe.display().to_string())));
            }
            _ => {}
        }
    }
    out
}

/// `ca.pem` and `ca.key` in the data folder are an old version's, whichever command made them.
/// Files the log lists are undone by their own step.
fn remove_own_ca_files(env: &Env, entries: &[Entry], owned: bool, report: &mut UninstallReport) {
    for name in ["ca.pem", "ca.key"] {
        let path = env.data_dir.join(name);
        let logged = entries
            .iter()
            .any(|e| matches!(&e.step, Step::File { path: p } if *p == path));
        if !logged {
            note_remove_file(&path, report);
        }
    }
    // Made while PhoeCord runs, never logged, and PhoeCord's own: the dev console token, the launch
    // log, the window's onboarding marker (a reinstall shows the onboarding again). By name, never
    // by pattern: whatever else is in the folder is the user's. `plugins/` goes only when empty.
    for name in [
        "dev-token",
        // The certificates a Phoenix started on Linux trusted, the old PhoeCord CA among them.
        "ca-bundle.pem",
        crate::phoenix_release::LOCK_FILE,
        crate::loader::PRELOAD_LINK,
        "launch.log",
        "proxy.log",
        "proxy.log.old",
        phoecord_core::verbose::MARKER,
        "onboarded",
        crate::discord_autostart::OPT_OUT_FILE,
        crate::discord_shortcuts::ON_FILE,
        // `phoecord-cli`: what a start without a window and `phoenix-update` print.
        "phoecord.log",
        "phoenix-update.log",
        // The old bypass: its last state and what worked on which network.
        "bypass-status.json",
        "bypass-networks.json",
        crate::phoenix_release::DEVELOPMENT_NOTICE,
    ] {
        note_remove_file(&env.data_dir.join(name), report);
    }
    // The copy's own keychain off the search list and closed before its folder goes (macOS).
    if env.os == crate::system::Os::MacOs {
        crate::mac_sign::forget(&env.data_dir.join(crate::mac_copy::COPY_DIR));
    }
    // Whole folders only PhoeCord writes to: downloads and unpacked builds of Discord waiting to be
    // installed, check results, and the re-signed copy of Discord on macOS (its account data is in
    // Discord's own folder).
    for name in [
        crate::update::DIR,
        crate::discord_build::DIR,
        crate::phoenix_release::UPDATE_DIR,
        crate::phoenix_release::CHECKS_DIR,
        crate::mac_copy::COPY_DIR,
        // The compiled engine of the old `.js` plugins.
        "cache",
    ] {
        note_remove_tree_owned(&env.data_dir.join(name), owned, report);
    }
    // The user's own plugins and themes stay: only an empty folder goes.
    for name in ["plugins", "themes"] {
        note_remove_empty_dir(&env.data_dir.join(name), report);
    }
}

/// The markers the Discord-build work leaves (`crate::discord_build`), never
/// logged and PhoeCord's by name: the build lock and the user's picks of a
/// staged build in the data folder, and the build lock and the version floor
/// beside each installed build's folder. The data folder's ownership marker
/// (`crate::log::OWNER_MARKER`) is not here: it goes last, in
/// [`remove_leftovers`], so a run that fails part way still knows the folder
/// is PhoeCord's when it is tried again. A build in a folder the user picked
/// somewhere discovery does not look keeps its beside markers: nothing here
/// can name that folder without the config, and guessing at folders to
/// delete from is worse than leaving two named files behind.
fn remove_build_markers(env: &Env, report: &mut UninstallReport) {
    use crate::discord_build::{BUILD_LOCK, CHOSEN_PREFIX, VERSION_FLOOR};
    note_remove_file(&env.data_dir.join(BUILD_LOCK), report);
    // The picks: `.phoecord-chosen-<version>`, a version and nothing else
    // after the prefix, so a file that merely starts alike stays.
    match std::fs::read_dir(&env.data_dir) {
        Ok(entries) => {
            for entry in entries {
                match entry {
                    Ok(entry) => {
                        let name = entry.file_name().to_string_lossy().into_owned();
                        if name
                            .strip_prefix(CHOSEN_PREFIX)
                            .is_some_and(|v| phoecord_loader::supported::parts(v).is_some())
                        {
                            note_remove_file(&entry.path(), report);
                        }
                    }
                    Err(e) => report.failed.push((
                        Step::Dir {
                            path: env.data_dir.clone(),
                        },
                        e.to_string(),
                    )),
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => report.failed.push((
            Step::Dir {
                path: env.data_dir.clone(),
            },
            e.to_string(),
        )),
    }
    for dir in beside_marker_dirs(env) {
        note_remove_file(&dir.join(BUILD_LOCK), report);
        note_remove_file(&dir.join(VERSION_FLOOR), report);
    }
}

/// The folders beside an installed Phoenix build that discovery knows: the
/// channel folders and PhoeCord's own install, where `discord_build` keeps
/// its lock and version floor. Derived from `env` alone, as everything else
/// uninstall touches is, so a test's folders are the ones swept.
fn beside_marker_dirs(env: &Env) -> Vec<PathBuf> {
    use crate::discover::{
        LINUX_CONFIG_DIRS, LINUX_PHOENIX_DIR, PHOENIX_DIR, WINDOWS_CHANNEL_DIRS,
    };
    use crate::system::Os;
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut add = |dir: PathBuf| {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    };
    match env.os {
        Os::Windows => {
            // `loader_dir` is `%LOCALAPPDATA%\PhoeCord`; the channel folders
            // and `DiscordPhoenix` sit beside it.
            if let Some(local) = env.loader_dir.parent() {
                for dir in WINDOWS_CHANNEL_DIRS {
                    add(local.join(dir));
                }
                add(local.join(PHOENIX_DIR));
            }
        }
        Os::Linux => {
            for base in [
                env.config_home.clone(),
                env.home.join(".var/app/com.discordapp.Discord/config"),
            ] {
                for dir in LINUX_CONFIG_DIRS {
                    add(base.join(dir));
                }
            }
        }
        Os::MacOs => {
            let base = env.home.join("Library/Application Support");
            for dir in LINUX_CONFIG_DIRS {
                add(base.join(dir));
            }
        }
    }
    if env.os != Os::Windows {
        // PhoeCord's own install, beside the data folder
        // (`~/.local/share/phoecord-phoenix`, and the macOS alike).
        if let Some(parent) = env.data_dir.parent() {
            add(parent.join(LINUX_PHOENIX_DIR));
        }
    }
    dirs
}

/// What the loader inside Discord and the search ahead of its start write, all of it PhoeCord's own
/// and by name: the log, what was found in a build, what is off there. The folder goes with them
/// when it is empty; with the program in it, the setup's uninstaller removes it last.
fn remove_loader_files(env: &Env, ended: bool, owned: bool, report: &mut UninstallReport) {
    // On Linux and macOS both folders are the data folder: each file is tried once, so a
    // failure is reported once.
    let dirs: Vec<&PathBuf> = if env.loader_dir == env.data_dir {
        vec![&env.data_dir]
    } else {
        vec![&env.loader_dir, &env.data_dir]
    };
    for name in [
        "loader.log",
        "loader.log.old",
        "locators.json",
        "locators.json.tmp",
        "structural-ready.json",
        "structural-ready.json.tmp",
        phoecord_loader::search::LOCK_FILE,
        phoecord_loader::search::HURRY_FILE,
        "access-gate.json",
        "alert-hold.json",
        "parts-off.json",
    ] {
        // `parts-off.json` is in the data folder everywhere; on Linux and macOS all of them are.
        for dir in &dirs {
            note_remove_file_of(&dir.join(name), ended, report);
        }
    }
    // The signed plugin data bundle of an old version and the signature table written from it:
    // PhoeCord's by definition, never logged.
    let signatures = env.loader_dir.join("signatures");
    if is_link(&signatures) {
        // A link where the folder was: only the link goes, never the files it points at.
        note_remove_tree(&signatures, report);
        note_remove_tree_owned(&env.data_dir.join("signed"), owned, report);
        if env.loader_dir != env.data_dir {
            note_remove_empty_dir(&env.loader_dir, report);
        }
        return;
    }
    match std::fs::read_dir(&signatures) {
        Ok(entries) => {
            for entry in entries {
                match entry {
                    Ok(entry) => {
                        if entry
                            .file_name()
                            .to_string_lossy()
                            .starts_with(phoecord_loader::signatures::DATA_PREFIX)
                        {
                            note_remove_file_of(&entry.path(), ended, report);
                        }
                    }
                    Err(e) => report.failed.push((
                        Step::Dir {
                            path: signatures.clone(),
                        },
                        e.to_string(),
                    )),
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => report.failed.push((
            Step::Dir {
                path: signatures.clone(),
            },
            e.to_string(),
        )),
    }
    note_remove_empty_dir(&signatures, report);
    note_remove_tree_owned(&env.data_dir.join("signed"), owned, report);
    if env.loader_dir != env.data_dir {
        note_remove_empty_dir(&env.loader_dir, report);
    }
}

/// [`note_remove_file`], waiting a moment first when the file's holder was just ended.
fn note_remove_file_of(path: &Path, ended: bool, report: &mut UninstallReport) {
    match remove_file_of(path, ended) {
        Ok(true) => report.removed.push(Step::File {
            path: path.to_path_buf(),
        }),
        Ok(false) => {}
        Err(e) => report.failed.push((
            Step::File {
                path: path.to_path_buf(),
            },
            e.to_string(),
        )),
    }
}

/// Removes `path`: `Ok(true)` removed, `Ok(false)` already gone. `ended`: its holder was just
/// ended, and Windows takes a moment to let go of it.
fn remove_file_of(path: &Path, ended: bool) -> std::io::Result<bool> {
    let began = std::time::Instant::now();
    loop {
        let gone = if is_link(path) {
            remove_link(path)
        } else {
            std::fs::remove_file(path)
        };
        match gone {
            Ok(()) => return Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(_) if ended && began.elapsed() < std::time::Duration::from_secs(2) => {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(e) => return Err(e),
        }
    }
}

/// Whether nothing but PhoeCord's own log, lock and ownership marker is
/// left in `data`, so all three can go and the folder with them.
fn only_ours_left(data: &Path) -> bool {
    std::fs::read_dir(data).is_ok_and(|entries| {
        entries.flatten().all(|entry| {
            matches!(
                entry.file_name().to_string_lossy().as_ref(),
                crate::log::FILE_NAME | crate::log::OWNER_MARKER | "install.log.lock"
            )
        })
    })
}

/// With every step undone: drop `install.log` if still there and the data folder if it is empty
/// (it may predate PhoeCord's log). `config.toml` and anything else the user put there stays.
fn remove_leftovers(env: &Env, log: &InstallLog, had_log: bool, report: &mut UninstallReport) {
    // The loop deletes the log itself once nothing is left to write to it; report it all the same,
    // but only once it is really gone.
    let already = report
        .removed
        .iter()
        .any(|s| matches!(s, Step::File { path } if path == log.path()));
    match std::fs::remove_file(log.path()) {
        Ok(()) => {
            if had_log && !already {
                report.removed.push(Step::File {
                    path: log.path().to_path_buf(),
                });
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if had_log && !already {
                report.removed.push(Step::File {
                    path: log.path().to_path_buf(),
                });
            }
        }
        Err(e) => report.failed.push((
            Step::File {
                path: log.path().to_path_buf(),
            },
            e.to_string(),
        )),
    }
    // The lock the log rewrites made.
    let _ = std::fs::remove_file(log.path().with_extension("log.lock"));
    // The ownership marker goes last of all, and only once nothing has
    // failed: a folder that stays for the user's own files (`config.toml`)
    // is no longer claimed as PhoeCord's, but a run that still has a
    // failure to retry must keep the marker that lets the retry remove
    // PhoeCord's folders whole.
    if report.failed.is_empty() {
        note_remove_file(&env.data_dir.join(crate::log::OWNER_MARKER), report);
    }
    note_remove_empty_dir(&env.data_dir, report);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::install::install;
    use crate::system::{
        Os,
        fake::{FakeSystem, env},
    };

    /// Every file and folder under `root`, as relative paths.
    fn tree(root: &Path) -> Vec<String> {
        fn walk(dir: &Path, root: &Path, out: &mut Vec<String>) {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                out.push(
                    e.path()
                        .strip_prefix(root)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
                if e.path().is_dir() {
                    walk(&e.path(), root, out);
                }
            }
        }
        let mut v = Vec::new();
        walk(root, root, &mut v);
        v.sort();
        v
    }

    #[test]
    fn the_flow_service_goes_too_and_a_refusal_is_told() {
        let t = tempfile::tempdir().unwrap();
        let e = env(Os::Windows, t.path());
        let sys = FakeSystem::default();
        install(&e, &sys).unwrap();
        let folder = PathBuf::from("Program Files/PhoeCord Flow");
        *sys.flow.borrow_mut() = Some(folder.clone());
        *sys.fail_on.borrow_mut() = Some("remove_flow".into());
        let r = uninstall_all(&e, &sys).unwrap();
        // Only Flow is left: everything else was undone.
        assert_eq!(r.failed.len(), 1);
        assert!(r.failed[0].1.contains("remove_flow"));
        assert_eq!(tree(t.path()), Vec::<String>::new());
        *sys.fail_on.borrow_mut() = None;
        let r = uninstall_all(&e, &sys).unwrap();
        assert!(r.is_clean());
        assert!(r.removed.contains(&Step::Dir { path: folder }));
    }

    #[test]
    fn round_trip_leaves_nothing_on_every_os() {
        for os in [Os::Windows, Os::MacOs, Os::Linux] {
            let t = tempfile::tempdir().unwrap();
            let e = env(os, t.path());
            let sys = FakeSystem::default();
            install(&e, &sys).unwrap();
            assert!(!tree(t.path()).is_empty());

            let r = uninstall_all(&e, &sys).unwrap();
            assert!(r.is_clean(), "{os:?}: {:?}", r.failed);
            assert!(r.kept.is_empty(), "{os:?}: {:?}", r.kept);
            assert_eq!(tree(t.path()), Vec::<String>::new(), "{os:?}: leftovers");
            // Nothing of the old proxy setup is undone, because none was made.
            let calls = sys.calls();
            assert!(
                !calls.contains(&"untrust_ca".to_string()),
                "{os:?}: {calls:?}"
            );
        }
    }
    #[test]
    fn keeps_folders_that_hold_other_files_and_what_it_did_not_create() {
        let t = tempfile::tempdir().unwrap();
        let e = env(Os::Linux, t.path());
        // The user already had a plugins folder in the data dir, and an unrelated ca pair is theirs.
        std::fs::create_dir_all(e.data_dir.join("plugins")).unwrap();
        std::fs::write(e.data_dir.join("plugins/mine.wasm"), b"x").unwrap();
        let sys = FakeSystem::default();
        install(&e, &sys).unwrap();
        let r = uninstall_all(&e, &sys).unwrap();
        assert!(r.is_clean());
        assert!(e.data_dir.join("plugins/mine.wasm").is_file());
        assert!(!e.data_dir.join("ca.key").exists());
        assert!(!e.data_dir.join("install.log").exists());
    }

    #[test]
    fn the_compiled_js_engine_goes() {
        let t = tempfile::tempdir().unwrap();
        let e = env(Os::Windows, t.path());
        let sys = FakeSystem::default();
        install(&e, &sys).unwrap();
        std::fs::create_dir_all(e.data_dir.join("cache")).unwrap();
        std::fs::write(e.data_dir.join("cache/js-engine-1.bin"), b"x").unwrap();
        uninstall_all(&e, &sys).unwrap();
        assert!(!e.data_dir.join("cache").exists());
    }

    #[test]
    fn the_build_markers_go_and_the_ownership_marker_goes_last() {
        for os in [Os::Windows, Os::Linux, Os::MacOs] {
            let t = tempfile::tempdir().unwrap();
            let e = env(os, t.path());
            let sys = FakeSystem::default();
            install(&e, &sys).unwrap();
            // In the data folder: the staging lock and a pick. A file that
            // merely starts like a pick is the user's and stays.
            for name in [".phoecord-build.lock", ".phoecord-chosen-2.0.101321"] {
                std::fs::write(e.data_dir.join(name), b"x").unwrap();
            }
            std::fs::write(e.data_dir.join(".phoecord-chosen-mine"), b"x").unwrap();
            // Beside the installed builds: the lock and the version floor.
            let beside = beside_marker_dirs(&e);
            assert!(!beside.is_empty(), "{os:?}");
            for dir in &beside {
                std::fs::create_dir_all(dir).unwrap();
                std::fs::write(dir.join(".phoecord-build.lock"), b"x").unwrap();
                std::fs::write(dir.join(".phoecord-version-floor"), b"x").unwrap();
            }
            // The user's config stays, so the folder stays; the ownership
            // marker still goes once the run is clean.
            std::fs::write(e.data_dir.join("config.toml"), b"").unwrap();
            assert!(e.data_dir.join(crate::log::OWNER_MARKER).is_file());
            let r = uninstall_all(&e, &sys).unwrap();
            assert!(r.is_clean(), "{os:?}: {:?}", r.failed);
            assert!(!e.data_dir.join(".phoecord-build.lock").exists(), "{os:?}");
            assert!(
                !e.data_dir.join(".phoecord-chosen-2.0.101321").exists(),
                "{os:?}"
            );
            assert!(e.data_dir.join(".phoecord-chosen-mine").is_file(), "{os:?}");
            for dir in &beside {
                assert!(!dir.join(".phoecord-build.lock").exists(), "{os:?}");
                assert!(!dir.join(".phoecord-version-floor").exists(), "{os:?}");
            }
            assert!(e.data_dir.join("config.toml").is_file(), "{os:?}");
            assert!(
                !e.data_dir.join(crate::log::OWNER_MARKER).exists(),
                "{os:?}"
            );
        }
    }

    #[test]
    fn failed_step_stays_in_the_log_and_the_rest_still_runs() {
        let t = tempfile::tempdir().unwrap();
        let e = env(Os::Linux, t.path());
        let sys = FakeSystem::default();
        install(&e, &sys).unwrap();
        // An old version trusted its CA; that step is still undone.
        InstallLog::in_dir(&e.data_dir)
            .record(Step::CaTrusted {
                ca_pem: e.data_dir.join("ca.pem"),
                fingerprint: None,
            })
            .unwrap();
        std::fs::write(e.data_dir.join("ca.key"), b"x").unwrap();
        *sys.fail_on.borrow_mut() = Some("untrust_ca".into());
        let r = uninstall_all(&e, &sys).unwrap();
        assert_eq!(r.failed.len(), 1);
        assert!(matches!(r.failed[0].0, Step::CaTrusted { .. }));
        let left = InstallLog::in_dir(&e.data_dir).read().unwrap();
        assert!(
            left.iter()
                .any(|x| matches!(x.step, Step::CaTrusted { .. }))
        );
        // The data folder cannot go while the log is in it; ca.key is gone though.
        assert!(!e.data_dir.join("ca.key").exists());

        // Fixed: a second run finishes the job.
        *sys.fail_on.borrow_mut() = None;
        let r = uninstall_all(&e, &sys).unwrap();
        assert!(r.is_clean(), "{:?}", r.failed);
        assert!(!e.data_dir.exists());
    }

    #[test]
    fn a_systemd_unit_whose_file_is_gone_is_undone() {
        let t = tempfile::tempdir().unwrap();
        let e = env(Os::Linux, t.path());
        let sys = FakeSystem::default();
        install(&e, &sys).unwrap();
        // An old version's autostart unit, logged the way it logged it.
        let unit = e.config_home.join("systemd/user/phoecord.service");
        std::fs::create_dir_all(unit.parent().unwrap()).unwrap();
        std::fs::write(&unit, b"[Service]").unwrap();
        let log = InstallLog::in_dir(&e.data_dir);
        log.record(Step::File { path: unit.clone() }).unwrap();
        log.record(Step::SystemdUnit {
            unit: "phoecord.service".into(),
        })
        .unwrap();
        // What `systemctl enable` leaves (a link; a file does for the test).
        let link = unit
            .with_file_name("default.target.wants")
            .join("phoecord.service");
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::fs::write(&link, b"").unwrap();
        *sys.fail_on.borrow_mut() = Some("systemd_disable".into());
        // With the file there, a failure is one.
        let r = uninstall_all(&e, &sys).unwrap();
        assert!(!r.is_clean());
        assert!(link.exists());
        // The file went in that run, so systemd refuses for good.
        assert!(!unit.exists());
        let r = uninstall_all(&e, &sys).unwrap();
        assert!(r.is_clean(), "{:?}", r.failed);
        assert!(!link.exists());
    }
    #[test]
    fn what_the_loader_and_the_search_wrote_goes_from_the_folder_it_is_in() {
        let t = tempfile::tempdir().unwrap();
        let e = env(Os::Windows, t.path());
        let sys = FakeSystem::default();
        install(&e, &sys).unwrap();
        std::fs::create_dir_all(&e.loader_dir).unwrap();
        for f in [
            "locators.json",
            "structural-ready.json",
            "locators.lock",
            "locators.hurry",
            "loader.log",
            "access-gate.json",
        ] {
            std::fs::write(e.loader_dir.join(f), b"x").unwrap();
        }
        // The program is in the same folder by default: that is the setup's.
        let program = e.loader_dir.join("phoecord.exe");
        std::fs::write(&program, b"x").unwrap();
        *sys.warming.borrow_mut() = vec![7];
        let r = uninstall_all(&e, &sys).unwrap();
        assert!(r.is_clean(), "{:?}", r.failed);
        assert!(sys.calls().contains(&"stop_warming".to_string()));
        assert_eq!(
            tree(t.path()),
            ["local", "local/PhoeCord", "local/PhoeCord/phoecord.exe"]
        );
        // Installed somewhere else, the folder goes too.
        std::fs::remove_file(&program).unwrap();
        uninstall_all(&e, &sys).unwrap();
        assert!(!e.loader_dir.exists());
    }

    #[test]
    fn removes_ca_files_made_by_launch_and_keeps_the_users_config() {
        let t = tempfile::tempdir().unwrap();
        let e = env(Os::Linux, t.path());
        std::fs::create_dir_all(&e.data_dir).unwrap();
        std::fs::write(e.data_dir.join("config.toml"), b"x").unwrap();
        // What a running PhoeCord leaves: none of it is in the log.
        for f in [
            "dev-token",
            "launch.log",
            "onboarded",
            "phoenix-update.lock",
            "ca-bundle.pem",
            "loader.log",
            "loader.log.old",
            "locators.json",
            "parts-off.json",
        ] {
            std::fs::write(e.data_dir.join(f), b"x").unwrap();
        }
        std::fs::create_dir_all(e.data_dir.join("updates")).unwrap();
        std::fs::write(e.data_dir.join("updates/state.json"), b"{}").unwrap();
        std::fs::create_dir_all(e.data_dir.join("plugins")).unwrap();
        std::fs::create_dir_all(e.data_dir.join("plugins/mine")).unwrap();
        std::fs::create_dir_all(e.data_dir.join("themes")).unwrap();
        let sys = FakeSystem::default();
        install(&e, &sys).unwrap();
        // An old version's CA pair, made after `setup` ran (setup itself
        // takes a pair that is already there off, `cleanup_legacy_proxy`),
        // so the log never claimed the files: uninstall sweeps and reports
        // them as files, apart from the trust-store step below.
        std::fs::write(e.data_dir.join("ca.pem"), b"x").unwrap();
        std::fs::write(e.data_dir.join("ca.key"), b"x").unwrap();
        // The old version's log, naming the CA it trusted: setup alone logs
        // nothing here (the folder was already there), so without this there
        // is no `install.log` to remove or report.
        InstallLog::in_dir(&e.data_dir)
            .record(Step::CaTrusted {
                ca_pem: e.data_dir.join("ca.pem"),
                fingerprint: None,
            })
            .unwrap();
        let r = uninstall_all(&e, &sys).unwrap();
        assert!(r.is_clean(), "{:?}", r.failed);
        for gone in [
            "ca.pem",
            "ca.key",
            "install.log",
            "dev-token",
            "launch.log",
            "onboarded",
            "phoenix-update.lock",
            "ca-bundle.pem",
            "loader.log",
            "loader.log.old",
            "locators.json",
            "parts-off.json",
        ] {
            assert!(!e.data_dir.join(gone).exists(), "{gone} left");
            assert!(
                r.removed
                    .iter()
                    .any(|s| matches!(s, Step::File { path } if path.ends_with(gone))),
                "{gone} not reported: {:?}",
                r.removed
            );
        }
        // And the CA comes out of the trust stores too, reported as its own
        // step, not instead of the `ca.pem` file above.
        assert!(
            r.removed
                .iter()
                .any(|s| matches!(s, Step::CaTrusted { .. })),
            "CA trust not reported: {:?}",
            r.removed
        );
        assert!(!e.data_dir.join("updates").exists());
        assert!(!e.data_dir.join("themes").exists(), "empty");
        // The user's config and plugin packages stay.
        assert!(e.data_dir.join("config.toml").is_file());
        assert!(e.data_dir.join("plugins/mine").is_dir());
        assert!(e.data_dir.exists());
    }

    #[test]
    fn removes_logs_and_builds_phoecord_made_and_keeps_what_is_the_users() {
        let t = tempfile::tempdir().unwrap();
        let e = env(Os::Windows, t.path());
        let sys = FakeSystem::default();
        install(&e, &sys).unwrap();
        let own = [
            "phoecord.log",
            "phoenix-update.log",
            "bypass-status.json",
            "bypass-networks.json",
            "phoenix-development-notice",
            "discord/2.0.1.distro",
            "phoenix-update/discord/2.0.1/Discord.exe",
            "phoenix-checks/2.0.1",
            "phoenix-macos/source.txt",
        ];
        let users = [
            "config.toml",
            "theme.toml",
            "themes/mine.toml",
            "plugins/mine/plugin.toml",
            "my-notes.log",
            "discord-backup/x",
        ];
        for f in own.iter().chain(&users) {
            let path = e.data_dir.join(f);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"x").unwrap();
        }
        let r = uninstall_all(&e, &sys).unwrap();
        assert!(r.is_clean(), "{:?}", r.failed);
        for f in own {
            let top = f.split('/').next().unwrap();
            assert!(!e.data_dir.join(top).exists(), "{top} left");
        }
        for f in users {
            assert!(e.data_dir.join(f).is_file(), "{f} gone");
        }
    }

    #[test]
    fn removes_the_phoenix_check_cache_and_then_the_folder() {
        let t = tempfile::tempdir().unwrap();
        let e = env(Os::Windows, t.path());
        let sys = FakeSystem::default();
        install(&e, &sys).unwrap();
        let cache = e.data_dir.join(crate::phoenix::CACHE_FILE);
        std::fs::write(&cache, b"{}").unwrap();
        let r = uninstall_all(&e, &sys).unwrap();
        assert!(r.is_clean(), "{:?}", r.failed);
        assert!(!cache.exists());
        assert!(
            r.removed
                .iter()
                .any(|s| matches!(s, Step::File { path } if *path == cache))
        );
        assert!(!e.data_dir.exists());
    }

    #[test]
    fn removes_unlogged_ca_and_the_empty_folder_without_any_log() {
        let t = tempfile::tempdir().unwrap();
        let e = env(Os::Linux, t.path());
        std::fs::create_dir_all(&e.data_dir).unwrap();
        std::fs::write(e.data_dir.join("ca.key"), b"x").unwrap();
        let r = uninstall_all(&e, &FakeSystem::default()).unwrap();
        assert!(r.is_clean());
        assert!(!e.data_dir.exists());
        assert!(
            r.removed
                .iter()
                .any(|s| matches!(s, Step::Dir { path } if *path == e.data_dir))
        );
    }

    #[test]
    fn stops_running_proxies_first_and_reports_them() {
        let t = tempfile::tempdir().unwrap();
        let e = env(Os::Windows, t.path());
        let sys = FakeSystem::default();
        install(&e, &sys).unwrap();
        // An old version's log: its Run key may name another binary than the
        // one running uninstall, and its CA is still trusted.
        let log = InstallLog::in_dir(&e.data_dir);
        log.record(Step::RunKey {
            name: "PhoeCord".into(),
            value: "\"D:/old/phoecord.exe\" run".into(),
        })
        .unwrap();
        log.record(Step::CaTrusted {
            ca_pem: e.data_dir.join("ca.pem"),
            fingerprint: None,
        })
        .unwrap();
        *sys.running.borrow_mut() = vec![4242];
        let r = uninstall_all(&e, &sys).unwrap();
        assert_eq!(r.stopped, vec![4242]);
        assert!(r.is_clean());
        let calls = sys.calls();
        let stop = calls
            .iter()
            .position(|c| c.starts_with("stop_phoecord"))
            .unwrap();
        assert_eq!(
            stop,
            calls.len()
                - calls
                    .iter()
                    .rev()
                    .position(|c| c.starts_with("stop_phoecord"))
                    .unwrap()
                - 1
        );
        assert!(stop < calls.iter().position(|c| c == "untrust_ca").unwrap());
        assert!(
            calls[stop].contains("D:/old/phoecord.exe"),
            "{}",
            calls[stop]
        );
        assert!(calls[stop].contains(&e.phoecord_exe.display().to_string()));
    }

    #[test]
    fn a_process_that_cannot_be_stopped_is_reported_and_the_rest_still_runs() {
        let t = tempfile::tempdir().unwrap();
        let e = env(Os::Linux, t.path());
        let sys = FakeSystem::default();
        install(&e, &sys).unwrap();
        // An old version's CA, trusted and on disk: the rest still runs.
        std::fs::write(e.data_dir.join("ca.pem"), b"x").unwrap();
        std::fs::write(e.data_dir.join("ca.key"), b"x").unwrap();
        InstallLog::in_dir(&e.data_dir)
            .record(Step::CaTrusted {
                ca_pem: e.data_dir.join("ca.pem"),
                fingerprint: None,
            })
            .unwrap();
        *sys.fail_on.borrow_mut() = Some("stop_phoecord".into());
        let r = uninstall_all(&e, &sys).unwrap();
        assert!(r.stop_failed.is_some() && !r.is_clean());
        assert!(!e.data_dir.join("ca.key").exists());
        assert!(sys.calls().contains(&"untrust_ca".to_string()));
    }

    #[test]
    fn nothing_logged_means_nothing_to_do() {
        let t = tempfile::tempdir().unwrap();
        let e = env(Os::Linux, t.path());
        let sys = FakeSystem::default();
        let r = uninstall_all(&e, &sys).unwrap();
        assert!(r.removed.is_empty() && r.kept.is_empty() && r.is_clean());
        assert!(r.stopped.is_empty());
        // Only the look for a running process; nothing else touched.
        assert_eq!(
            sys.calls(),
            vec![format!("stop_phoecord {}", e.phoecord_exe.display())]
        );
    }

    #[test]
    fn stop_only_stops_the_processes_of_logged_binaries() {
        let t = tempfile::tempdir().unwrap();
        let e = env(Os::Windows, t.path());
        let sys = FakeSystem::default();
        install(&e, &sys).unwrap();
        let before = sys.calls().len();
        stop_phoecord(&e, &sys).unwrap();
        let calls = sys.calls();
        assert_eq!(calls.len(), before + 1, "{calls:?}");
        assert!(calls[before].starts_with("stop_phoecord"));
        assert!(calls[before].contains(&e.phoecord_exe.display().to_string()));
        assert!(InstallLog::in_dir(&e.data_dir).path().exists());
    }
    #[test]
    fn an_unlogged_file_that_cannot_be_removed_is_a_failure() {
        let t = tempfile::tempdir().unwrap();
        let e = env(Os::Linux, t.path());
        let sys = FakeSystem::default();
        install(&e, &sys).unwrap();
        // `launch.log` replaced by a folder holding a file: not ours to delete whole, and
        // not a success either.
        let log = e.data_dir.join("launch.log");
        std::fs::create_dir_all(&log).unwrap();
        std::fs::write(log.join("mine"), b"x").unwrap();
        let r = uninstall_all(&e, &sys).unwrap();
        assert!(!r.is_clean());
        assert!(
            r.failed
                .iter()
                .any(|(step, _)| matches!(step, Step::File { path } if *path == log)),
            "{:?}",
            r.failed
        );
        assert!(log.join("mine").is_file());
    }

    #[test]
    fn a_warming_process_that_cannot_be_ended_is_told() {
        let t = tempfile::tempdir().unwrap();
        let e = env(Os::Windows, t.path());
        let sys = FakeSystem::default();
        install(&e, &sys).unwrap();
        *sys.warming.borrow_mut() = vec![7];
        *sys.fail_on.borrow_mut() = Some("stop_warming".into());
        let r = uninstall_all(&e, &sys).unwrap();
        assert!(!r.is_clean());
        assert!(
            r.stop_failed
                .as_deref()
                .is_some_and(|why| why.contains("stop_warming")),
            "{:?}",
            r.stop_failed
        );
    }

    #[test]
    fn crafted_log_steps_are_refused_and_the_rest_still_runs() {
        let t = tempfile::tempdir().unwrap();
        let e = env(Os::Linux, t.path());
        let sys = FakeSystem::default();
        install(&e, &sys).unwrap();
        // Files and entries a crafted `install.log` names: none of them is
        // one the installer logs, so none of them may be acted on.
        let victim = t.path().join("victim.txt");
        std::fs::write(&victim, b"mine").unwrap();
        std::fs::write(e.data_dir.join("config.toml"), b"mine").unwrap();
        let log = InstallLog::in_dir(&e.data_dir);
        let crafted = [
            Step::File {
                path: victim.clone(),
            },
            Step::File {
                path: e.data_dir.join("config.toml"),
            },
            Step::Dir {
                path: t.path().join("elsewhere"),
            },
            Step::RunKey {
                name: "Steam".into(),
                value: "\"C:\\Steam\\steam.exe\"".into(),
            },
            Step::DiscordRunKeyRemoved {
                name: "Steam".into(),
                value: "\"C:\\Steam\\steam.exe\"".into(),
                approved: None,
            },
            Step::SystemdUnit {
                unit: "../evil.service".into(),
            },
            Step::SystemdUnit {
                unit: "evil.service".into(),
            },
            Step::LaunchAgent {
                label: "com.evil".into(),
                plist: e.home.join("Library/LaunchAgents/com.evil.plist"),
            },
            Step::DiscordOpenOnStartup {
                path: t.path().join("settings.json"),
            },
            Step::LoaderCopy {
                path: victim.clone(),
                sha256: "ab".repeat(32),
            },
        ];
        for step in &crafted {
            log.record(step.clone()).unwrap();
        }
        let r = uninstall_all(&e, &sys).unwrap();
        assert!(!r.is_clean());
        for step in &crafted {
            assert!(
                r.failed
                    .iter()
                    .any(|(failed, why)| failed == step && why.starts_with("refused:")),
                "{step:?} not refused: {:?}",
                r.failed
            );
        }
        assert!(victim.is_file(), "the named file was deleted");
        assert!(e.data_dir.join("config.toml").is_file());
        let calls = sys.calls();
        assert!(
            !calls
                .iter()
                .any(|c| c.contains("Steam") || c.contains("evil")),
            "{calls:?}"
        );
        // Refused steps stay in the log for a person to look at, with the
        // data folder's own step: the folder holds that log, so it stays too.
        let left = InstallLog::in_dir(&e.data_dir).read().unwrap();
        assert_eq!(left.len(), crafted.len() + 1, "{left:?}");
        for step in &crafted {
            assert!(left.iter().any(|x| &x.step == step), "{step:?} not left");
        }
        assert!(
            left.iter()
                .any(|x| matches!(&x.step, Step::Dir { path } if *path == e.data_dir)),
            "{left:?}"
        );
    }

    #[test]
    fn fixed_name_folders_need_the_ownership_marker() {
        let t = tempfile::tempdir().unwrap();
        let e = env(Os::Linux, t.path());
        // A folder PhoeCord never owned, with fixed names in it.
        std::fs::create_dir_all(e.data_dir.join("cache")).unwrap();
        std::fs::write(e.data_dir.join("cache/mine.bin"), b"x").unwrap();
        std::fs::create_dir_all(e.data_dir.join("updates")).unwrap();
        std::fs::write(e.data_dir.join("updates/mine.bin"), b"x").unwrap();
        let sys = FakeSystem::default();
        let r = uninstall_all(&e, &sys).unwrap();
        assert!(!r.is_clean());
        assert!(e.data_dir.join("cache/mine.bin").is_file());
        assert!(e.data_dir.join("updates/mine.bin").is_file());
        assert!(
            r.failed
                .iter()
                .any(|(_, why)| why.contains("ownership marker")),
            "{:?}",
            r.failed
        );
        // Once PhoeCord has made the folder its own (the marker), the same
        // folders are removed whole.
        install(&e, &sys).unwrap();
        let r = uninstall_all(&e, &sys).unwrap();
        assert!(r.is_clean(), "{:?}", r.failed);
        assert!(!e.data_dir.join("cache").exists());
        assert!(!e.data_dir.join("updates").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_replaced_by_a_link_loses_only_the_link() {
        let t = tempfile::tempdir().unwrap();
        let e = env(Os::Linux, t.path());
        let sys = FakeSystem::default();
        install(&e, &sys).unwrap();
        // The user's own folder, linked where PhoeCord's `cache` folder was.
        let mine = t.path().join("mine");
        std::fs::create_dir_all(&mine).unwrap();
        std::fs::write(mine.join("keep.txt"), b"x").unwrap();
        std::os::unix::fs::symlink(&mine, e.data_dir.join("cache")).unwrap();
        // And a link inside a folder that is removed whole.
        let updates = e.data_dir.join("updates");
        std::fs::create_dir_all(&updates).unwrap();
        std::os::unix::fs::symlink(&mine, updates.join("link")).unwrap();
        let r = uninstall_all(&e, &sys).unwrap();
        assert!(r.is_clean(), "{:?}", r.failed);
        assert!(mine.join("keep.txt").is_file());
        assert!(e.data_dir.join("cache").symlink_metadata().is_err());
        assert!(!updates.exists());
    }

    #[test]
    fn a_folder_wearing_a_logged_files_name_is_not_emptied() {
        let t = tempfile::tempdir().unwrap();
        let folder = t.path().join("terms-accepted");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("keep.txt"), "keep").unwrap();
        assert!(remove_file(&folder).is_err());
        assert!(folder.join("keep.txt").exists());
    }
}
