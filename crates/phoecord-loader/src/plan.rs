//! The degradation plan: given what the locators found in this client build, which UI features
//! are on.
//!
//! The rules (`docs/ARCHITECTURE.md`, "Degradation"):
//!
//! - an unknown build: the UI layer is off (the access gate alone still runs);
//! - a failed locator costs only the feature that needs it.
//!
//! No OS code and no binary access: the caller says which locators resolved, so every case is
//! tested on every OS.

/// A feature of the UI layer, each with its own hook.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiFeature {
    /// 2.3.1: the palette hook.
    Theme,
    /// 2.3.3: the PhoeCord settings tab.
    SettingsTab,
}

impl UiFeature {
    /// In declaration order, which is also the index into [`Plan`].
    pub const ALL: [UiFeature; 2] = [UiFeature::Theme, UiFeature::SettingsTab];

    pub fn name(self) -> &'static str {
        match self {
            UiFeature::Theme => "theme",
            UiFeature::SettingsTab => "settings tab",
        }
    }
}

/// What a locator is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Ui(UiFeature),
}

/// `Ok` when everything the target needs was found, else why not (one line, for the log).
pub type Probe = Result<(), String>;

/// A locator's result as a probe, whichever locator framework it comes from. A target that needs
/// several locators joins them with `Result::and`, so the first failure is the one reported.
pub fn probe<T, E: std::fmt::Display>(found: &Result<T, E>) -> Probe {
    found.as_ref().map(|_| ()).map_err(ToString::to_string)
}

/// Why a UI feature is off.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    /// No signatures or locators for this client build.
    UnknownBuild,
    /// The feature's own locator failed.
    Locator(String),
}

impl std::fmt::Display for Reason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Reason::UnknownBuild => f.write_str("unknown client build"),
            Reason::Locator(why) => f.write_str(why),
        }
    }
}

/// The decision for one client build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    /// `None`: the feature is on.
    ui: [Option<Reason>; 2],
}

impl Plan {
    /// The plan for a build nothing is known about: no UI.
    pub fn unknown_build() -> Plan {
        Plan {
            ui: UiFeature::ALL.map(|_| Some(Reason::UnknownBuild)),
        }
    }

    /// The plan for a known build; `probe` runs the locators and is asked once per target.
    pub fn resolve(mut probe: impl FnMut(Target) -> Probe) -> Plan {
        let ui = UiFeature::ALL.map(|f| probe(Target::Ui(f)).err().map(Reason::Locator));
        Plan { ui }
    }

    /// Why a UI feature is off; `None` when it is on.
    pub fn ui_off(&self, feature: UiFeature) -> Option<&Reason> {
        self.ui[feature as usize].as_ref()
    }

    /// Every UI feature is on.
    pub fn all_on(&self) -> bool {
        self.ui.iter().all(Option::is_none)
    }

    /// One line per UI feature that is off, for `loader.log`.
    pub fn report(&self) -> Vec<String> {
        UiFeature::ALL
            .into_iter()
            .filter_map(|f| {
                self.ui_off(f)
                    .map(|why| format!("{}: off ({why})", f.name()))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::locators::{Found, Located, LocatorError};

    /// Fake locators: everything resolves except `missing`.
    fn without(missing: &'static [Target]) -> impl FnMut(Target) -> Probe {
        move |t| {
            if missing.contains(&t) {
                Err("not found".into())
            } else {
                Ok(())
            }
        }
    }

    #[test]
    fn unknown_build_has_no_ui() {
        let plan = Plan::unknown_build();
        for f in UiFeature::ALL {
            assert_eq!(plan.ui_off(f), Some(&Reason::UnknownBuild));
        }
        assert_eq!(plan.report().len(), 2);
        assert!(!plan.all_on());
    }

    #[test]
    fn everything_found_is_on() {
        let plan = Plan::resolve(without(&[]));
        assert!(plan.all_on());
        assert!(plan.report().is_empty());
    }

    #[test]
    fn a_missing_locator_costs_only_that_feature() {
        let plan = Plan::resolve(without(&[Target::Ui(UiFeature::Theme)]));
        assert_eq!(
            plan.ui_off(UiFeature::Theme),
            Some(&Reason::Locator("not found".into()))
        );
        assert!(plan.ui_off(UiFeature::SettingsTab).is_none());
        assert_eq!(plan.report(), ["theme: off (not found)"]);
    }

    #[test]
    fn a_locator_result_becomes_a_probe() {
        let found: Located<u32> = Ok(Found::new(0x1000, "mock"));
        assert_eq!(probe(&found), Ok(()));
        let missing: Located<u32> = Err(LocatorError::Missing {
            what: "palette".into(),
        });
        assert_eq!(probe(&missing), Err("palette: not found".into()));
    }

    #[test]
    fn each_locator_is_asked_once() {
        let mut asked = Vec::new();
        Plan::resolve(|t| {
            asked.push(t);
            Ok(())
        });
        assert_eq!(asked.len(), UiFeature::ALL.len());
        for (i, t) in asked.iter().enumerate() {
            assert!(!asked[..i].contains(t), "{t:?} asked twice");
        }
    }
}
