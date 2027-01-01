//! `PHOECORD_SKIP`: parts of the loader left out of one launch, to find which one breaks
//! something in the client. A comma-separated list of part names: `app_render` (the background
//! hook's view), `patches` (every other hook and byte patch), `element_ids` (the element ID
//! recorder), `element_rules`, `message_alerts`, `theme`, `settings` and `backdrop`.

/// The environment variable.
pub const VAR: &str = "PHOECORD_SKIP";

/// Whether `list` names `part`.
pub fn names(list: &str, part: &str) -> bool {
    list.split(',').any(|one| one.trim() == part)
}

/// Whether `list` leaves `part` out: named itself, or covered by `patches`
/// (every hook and byte patch but the background's `app_render`).
pub fn names_part(list: &str, part: &str) -> bool {
    names(list, part) || (part != "app_render" && names(list, "patches"))
}

/// Whether this launch leaves `part` out.
pub fn skipped(part: &str) -> bool {
    std::env::var(VAR).is_ok_and(|list| names_part(&list, part))
}

/// Parts that have not run on a Mac yet, by their [`names`]. They stay out there until a live
/// test, which names them in [`TRY`]; one that passed it leaves this list.
#[cfg(any(target_os = "macos", test))]
const NOT_RUN_ON_MAC: [&str; 4] = ["backdrop", "message_alerts", "pictures", "text_fields"];

/// The environment variable that lets parts of [`NOT_RUN_ON_MAC`] in for one launch, a list as
/// [`VAR`]'s.
#[cfg(any(target_os = "macos", test))]
pub const TRY: &str = "PHOECORD_MAC_TRY";

/// Why macOS leaves `part` out of this launch, if it does.
#[cfg(target_os = "macos")]
pub fn not_run_on_mac(part: &str) -> Option<String> {
    held_back(part, &std::env::var(TRY).unwrap_or_default())
}

/// [`not_run_on_mac`] with the list of [`TRY`].
#[cfg(any(target_os = "macos", test))]
fn held_back(part: &str, tried: &str) -> Option<String> {
    (NOT_RUN_ON_MAC.contains(&part) && !names(tried, part))
        .then(|| format!("not run on a Mac yet, {TRY}={part} tries it"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_is_skipped_only_by_its_whole_name() {
        assert!(names("app_render, patches", "patches"));
        assert!(!names("app_render", "render"));
        assert!(!names("", "patches"));
        // `patches` covers every other part, but not the background's view.
        assert!(names_part("patches", "settings"));
        assert!(names_part("patches", "element_ids"));
        assert!(!names_part("patches", "app_render"));
        assert!(names_part("app_render", "app_render"));
    }

    #[test]
    fn a_part_not_run_on_a_mac_waits_for_its_name() {
        for part in NOT_RUN_ON_MAC {
            assert!(held_back(part, "").is_some(), "{part}");
            assert!(held_back(part, part).is_none(), "{part}");
        }
        assert!(held_back("backdrop", "pictures").is_some());
        assert!(held_back("app_render", "").is_none());
    }
}
