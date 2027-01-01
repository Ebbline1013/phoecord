//! "Verbose logs": the switch testers turn on before sending their logs. It is a marker file in
//! PhoeCord's data folder, so the window, the proxy and the loader can read it without the config.

use std::path::{Path, PathBuf};

/// The marker's file name inside the data folder.
pub const MARKER: &str = "verbose-logs";

/// The marker inside the data folder `data`.
pub fn marker(data: &Path) -> PathBuf {
    data.join(MARKER)
}

/// Whether verbose logs are on. The marker must be a plain file: a link named
/// `verbose-logs` does not turn the logs on, so one planted in the data folder
/// cannot switch on logging (which may hold more than the user sends) by
/// pointing at a file somewhere else.
pub fn is_on(data: &Path) -> bool {
    std::fs::symlink_metadata(marker(data)).is_ok_and(|m| m.file_type().is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_plain_marker_file_turns_it_on() {
        let dir = std::env::temp_dir().join(format!("phoecord-verbose-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!is_on(&dir));
        std::fs::write(marker(&dir), "").unwrap();
        assert!(is_on(&dir));
        std::fs::remove_file(marker(&dir)).unwrap();
        std::fs::create_dir(marker(&dir)).unwrap();
        assert!(!is_on(&dir), "a folder named so is not the marker");
        #[cfg(unix)]
        {
            std::fs::remove_dir(marker(&dir)).unwrap();
            std::fs::write(dir.join("elsewhere"), "").unwrap();
            std::os::unix::fs::symlink(dir.join("elsewhere"), marker(&dir)).unwrap();
            assert!(!is_on(&dir), "a linked marker does not count");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
