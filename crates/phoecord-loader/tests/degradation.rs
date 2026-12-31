//! The degradation scenarios, automated with fake locator results and a fake `.text`. What
//! these do not cover is the run inside a real Phoenix process; that stays a manual check on
//! Windows.

use phoecord_loader::plan::{Plan, Reason, Target, UiFeature};
use phoecord_loader::signatures::{ResolveError, SignatureSet, resolve_all};
use phoecord_loader::version::{ClientKind, ClientVersion};

const TEXT_RVA: u32 = 0x1000;

fn version(file_version: &str) -> ClientVersion {
    ClientVersion {
        file_version: Some(file_version.into()),
        text_hash: "00".into(),
        text_rva: TEXT_RVA,
        text_len: 0x100,
    }
}

/// A fake `.text` with a few unique byte runs to match.
fn text() -> Vec<u8> {
    let mut t = vec![0xCCu8; 0x100];
    t[0x10..0x14].copy_from_slice(&[0x48, 0x89, 0x5C, 0x24]);
    t[0x40..0x44].copy_from_slice(&[0x55, 0x41, 0x57, 0x41]);
    t[0x80..0x84].copy_from_slice(&[0x56, 0x57, 0x48, 0x83]);
    t
}

// Only names the loader uses: a table naming any other is refused whole.
const TABLE: &str = r#"
[build."0.1.0.2208"]
element_div = { aob = "48 89 5C 24" }
settings_sidebar_list = { aob = "55 41 57 41" }
element_text = { aob = "56 57 48 83" }
"#;

/// Scenario 1: no table for this build. The UI layer is off; only the access gate still runs.
#[test]
fn scenario_1_unknown_build_has_no_ui() {
    let set = SignatureSet::parse(TABLE).unwrap();
    assert!(set.select(&version("0.1.0.9999")).is_none());

    let plan = Plan::unknown_build();
    assert!(!plan.all_on());
    for f in UiFeature::ALL {
        assert_eq!(plan.ui_off(f), Some(&Reason::UnknownBuild));
    }
    assert_eq!(plan.report().len(), UiFeature::ALL.len());
}

/// Scenario 2, signature level: a table for this build with one pattern that matches nothing
/// gives exactly one error, and every other signature still resolves.
#[test]
fn scenario_2_one_broken_signature_fails_alone() {
    let broken = TABLE.replace(
        "[build.\"0.1.0.2208\"]",
        "[build.\"0.1.0.2208\"]\nelement_group = { aob = \"DE AD BE EF DE AD BE EF DE AD BE EF\" }",
    );
    let set = SignatureSet::parse(&broken).unwrap();
    let (key, sigs) = set.select(&version("0.1.0.2208")).unwrap();
    assert_eq!(key, "0.1.0.2208");
    let results = resolve_all(sigs, &text(), TEXT_RVA);
    assert_eq!(results.len(), 4);
    let failed: Vec<_> = results.iter().filter(|(_, r)| r.is_err()).collect();
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0].0, "element_group");
    assert_eq!(failed[0].1, Err(ResolveError::NotFound));
    for (name, r) in &results {
        match *name {
            "element_div" => assert_eq!(*r, Ok(TEXT_RVA + 0x10)),
            "settings_sidebar_list" => assert_eq!(*r, Ok(TEXT_RVA + 0x40)),
            "element_text" => assert_eq!(*r, Ok(TEXT_RVA + 0x80)),
            _ => {}
        }
    }
}

/// Scenario 2, plan level: one missing locator turns off its own UI feature, nothing else.
#[test]
fn scenario_2_one_missing_locator_costs_only_its_feature() {
    for missing in UiFeature::ALL {
        let plan = Plan::resolve(|t| {
            if t == Target::Ui(missing) {
                Err("signature missing_on_purpose: no match".into())
            } else {
                Ok(())
            }
        });
        assert!(!plan.all_on());
        for f in UiFeature::ALL {
            assert_eq!(plan.ui_off(f).is_some(), f == missing, "{}", f.name());
        }
        assert_eq!(plan.report().len(), 1);
    }

    let plan = Plan::resolve(|_| Ok(()));
    assert!(plan.all_on());
    assert!(plan.report().is_empty());
}

/// Scenario 3: the loader beside an Electron client recognises it is not Phoenix, so no Phoenix
/// hook is attempted and the client runs as without the loader.
#[test]
fn scenario_3_electron_client_is_not_phoenix() {
    for exe in [
        r"C:\Users\a\AppData\Local\Discord\app-1.0.9200\Discord.exe",
        r"C:\Users\a\AppData\Local\DiscordCanary\app-1.0.1364\DiscordCanary.exe",
        r"C:\Users\a\AppData\Local\DiscordPTB\app-1.0.1200\DiscordPTB.exe",
    ] {
        assert_eq!(
            ClientKind::of(exe, Some("1.0.9200.0")),
            ClientKind::Electron
        );
    }
    assert_eq!(
        ClientKind::of(
            r"C:\Users\a\AppData\Local\DiscordPhoenix\app\Discord.exe",
            Some("0.1.0.2208")
        ),
        ClientKind::Phoenix
    );
}
