//! Removal-only cleanup of what removed parts of PhoeCord left on the machine.
//!
//! An older PhoeCord trusted a local CA in the OS trust stores (for its proxy) and could install
//! the flow service with its driver (the bypass). Both are gone from PhoeCord; `uninstall` still
//! takes them off, so an upgrade does not leave a trusted CA or a driver behind forever. Nothing
//! here creates or trusts anything.

use anyhow::{Context, Result, bail};
use std::path::PathBuf;

/// The name of the CA an older PhoeCord trusted (`certutil -user -store Root "<name>"` lists it).
pub const CA_NAME: &str = "PhoeCord local CA (this computer only)";

/// Take PhoeCord's CA out of the OS trust stores. Nothing there is not an error.
pub fn untrust_ca() -> Result<()> {
    #[cfg(windows)]
    {
        // `certutil -delstore` fails when the certificate is not there, which is what we want.
        let _ = run(&["certutil", "-user", "-delstore", "Root", CA_NAME]);
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        // `security delete-certificate` fails when there is no such certificate.
        let _ = run(&["security", "delete-certificate", "-c", CA_NAME]);
        Ok(())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        // Linux: the NSS databases Discord's Electron clients read. Each is asked to forget the
        // CA by name; a database that is not there, or has no such entry, is fine.
        for db in nss_databases() {
            let _ = run(&[
                "certutil",
                "-D",
                "-d",
                &format!("sql:{}", db.display()),
                "-n",
                CA_NAME,
            ]);
        }
        Ok(())
    }
}

/// The NSS databases an older PhoeCord trusted its CA in: the user's own and the Flatpak and
/// Snap Discords'.
#[cfg(not(any(windows, target_os = "macos")))]
fn nss_databases() -> Vec<PathBuf> {
    let Some(home) = dirs::home_dir() else {
        return Vec::new();
    };
    [
        ".pki/nssdb",
        ".var/app/com.discordapp.Discord/.pki/nssdb",
        ".var/app/com.discordapp.DiscordCanary/.pki/nssdb",
        "snap/discord/current/.pki/nssdb",
    ]
    .iter()
    .map(|d| home.join(d))
    .filter(|d| d.is_dir())
    .collect()
}

fn run(argv: &[&str]) -> Result<()> {
    let (program, args) = argv.split_first().expect("a program");
    let out = crate::process::command(program)
        .args(args)
        .output()
        .with_context(|| format!("running {program}"))?;
    if !out.status.success() {
        bail!(
            "{program} failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}

/// The flow service's folder and service name, as an older PhoeCord installed them.
#[cfg(windows)]
const FLOW_DIR: &str = "PhoeCord Flow";
#[cfg(windows)]
const FLOW_SERVICE: &str = "PhoeCordFlow";
#[cfg(windows)]
const FLOW_EXE: &str = "phoecord-flow.exe";

/// Stop and remove the flow service, its driver and their folder. Nothing installed is not an
/// error and asks nothing; half of it installed is removed as well. The folder that was removed.
pub fn remove_flow() -> Result<Option<PathBuf>> {
    #[cfg(windows)]
    {
        remove_flow_windows()
    }
    #[cfg(not(windows))]
    {
        Ok(None)
    }
}

#[cfg(windows)]
fn remove_flow_windows() -> Result<Option<PathBuf>> {
    let root = std::env::var_os("ProgramFiles")
        .map(PathBuf::from)
        .context("no Program Files folder")?
        .join(FLOW_DIR);
    let there = || root.symlink_metadata().is_ok();
    if !there() && !service_exists() {
        return Ok(None);
    }
    let exe = root.join("bin").join(FLOW_EXE);
    let done = if exe.is_file() {
        elevated(&exe, "uninstall")
    } else {
        // Its own program is gone (an antivirus, a hand): Windows' tools do it. Stopping the
        // service unloads the driver.
        let system = system32().context("no System32 folder")?;
        elevated(&system.join("cmd.exe"), &by_hand(&system, &root))
    };
    if there() || service_exists() {
        done?;
        bail!("the flow service could not be removed");
    }
    Ok(Some(root))
}

/// Whether the flow service is registered (`sc query` succeeds only then).
#[cfg(windows)]
fn service_exists() -> bool {
    system32().is_some_and(|system| {
        crate::process::command(system.join("sc.exe"))
            .args(["query", FLOW_SERVICE])
            .output()
            .is_ok_and(|out| out.status.success())
    })
}

#[cfg(windows)]
fn system32() -> Option<PathBuf> {
    std::env::var_os("SystemRoot").map(|r| PathBuf::from(r).join("System32"))
}

/// The command that stops and deletes the service and deletes its folder, for `cmd.exe`.
#[cfg(windows)]
fn by_hand(system: &std::path::Path, root: &std::path::Path) -> String {
    let s = system.display();
    format!(
        "/d /s /c \"\"{s}\\net.exe\" stop {FLOW_SERVICE} /y & \"{s}\\sc.exe\" delete \
         {FLOW_SERVICE} & rd /s /q \"{}\"\"",
        root.display()
    )
}

/// Run `exe` with `args` with administrator rights and wait for it (one question).
#[cfg(windows)]
fn elevated(exe: &std::path::Path, args: &str) -> Result<()> {
    let quote = |s: &str| format!("'{}'", s.replace('\'', "''"));
    let script = format!(
        "$p = Start-Process -FilePath {} -ArgumentList {} -Verb RunAs -Wait -PassThru; \
         exit $p.ExitCode",
        quote(&exe.display().to_string()),
        quote(args),
    );
    let out = crate::process::command("powershell")
        .args(["-NoProfile", "-Command", &script])
        .output()
        .context("asking for administrator rights")?;
    if out.status.success() {
        Ok(())
    } else {
        bail!(
            "the administrator step failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn the_fallback_names_the_service_and_the_folder_only() {
        let a = by_hand(
            Path::new(r"C:\Windows\System32"),
            Path::new(r"C:\Program Files\PhoeCord Flow"),
        );
        assert_eq!(
            a,
            r#"/d /s /c ""C:\Windows\System32\net.exe" stop PhoeCordFlow /y & "C:\Windows\System32\sc.exe" delete PhoeCordFlow & rd /s /q "C:\Program Files\PhoeCord Flow"""#
        );
    }
}
