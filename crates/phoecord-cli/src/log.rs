//! `phoecord log [-n N]`: print the newest lines of PhoeCord's own log
//! (`<data>/proxy.log`, written while verbose logs are on; see `verbose_log`).

use crate::tf;
use anyhow::Result;
use phoecord_i18n::Localizer;
use phoecord_transport::config::Paths;

pub fn run(paths: &Paths, n: usize, l10n: &Localizer) -> Result<()> {
    let file = paths.data.join(crate::verbose_log::FILE);
    let body = std::fs::read_to_string(&file).unwrap_or_default();
    let lines = tail(&body, n);
    if lines.is_empty() {
        println!(
            "{}",
            tf(
                l10n,
                "cli-log-empty",
                &[("path", &file.display().to_string())]
            )
        );
    }
    for l in lines {
        println!("{l}");
    }
    Ok(())
}

/// The last `n` non-empty lines.
fn tail(body: &str, n: usize) -> Vec<&str> {
    let all: Vec<&str> = body.lines().filter(|l| !l.trim().is_empty()).collect();
    all[all.len().saturating_sub(n)..].to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tail_keeps_the_newest_lines() {
        let body = "a\n\nb\nc\n";
        assert_eq!(tail(body, 2), vec!["b", "c"]);
        assert_eq!(tail(body, 10), vec!["a", "b", "c"]);
        assert!(tail("", 5).is_empty());
    }
}
