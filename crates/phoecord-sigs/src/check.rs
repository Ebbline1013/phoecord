//! The desktop locators the loader still uses on one image, as
//! `phoecord sigs` prints them, then the targets ([`crate::targets::Targets`]).

use crate::{
    Found,
    image::Image,
    index::Index,
    locate::{self, Family, LOCATORS},
    targets::Targets,
    x86,
};

/// One locator's name and what it found, or why it missed.
pub type Line = (String, Found<String>);

/// The registered locators whose results the loader stands on.
const USED_LOCATORS: &[&str] = &[
    "access gate",
    "build expiry",
    "gpui builders",
    "native text fields",
    "element layout",
    "dismiss stack",
    "svg builders",
    "image element",
    "settings label",
    "settings visibility",
    "settings section",
    "settings sidebar rows",
    "settings sidebar group",
    "settings title",
    "settings page changed",
    "settings layer",
    "animation frame",
    "mana theme",
    "resolve font",
    "add fonts",
    "name font",
    "layout bounds",
    "element styles",
    "element paints",
    "element nodes",
    "element svg",
    "window refresh",
];

/// Runs the used desktop locators on `ix` and the targets.
pub fn desktop(ix: &Index<'_>) -> (Vec<Line>, Targets) {
    let mut lines: Vec<Line> = Vec::new();
    let mut report = |name: &str, found: Found<String>| lines.push((name.to_owned(), found));
    let at = |addr: usize| format!("{addr:#x}");
    report(
        "host allocator",
        crate::targets::guard("allocator", || {
            let gpui =
                locate::gpui::gpui(ix).map_err(|why| format!("needs the GPUI builders ({why})"))?;
            locate::http::host_allocator(ix, gpui.alloc_or_oom)
        })
        .map(|(alloc, dealloc)| format!("alloc {}, dealloc {}", at(alloc), at(dealloc))),
    );
    report(
        "access enforced",
        locate::access_enforced(ix)
            .map(|func| at(func.start))
            .or_else(|e| {
                locate::access_enforced_inlined(ix)
                    .map(|sites| format!("{} inlined copies", sites.len()))
                    .map_err(|_| e)
            }),
    );
    // Guarded like the registered locators below: a panic in one is that
    // locator's miss, not the whole check dying with no report at all.
    let gpui = crate::targets::guard("gpui builders", || locate::gpui::gpui(ix));
    let layouts = gpui
        .as_ref()
        .map_err(|_| "needs the builders".to_owned())
        .and_then(|gpui| {
            crate::targets::guard("gpui layouts", || {
                locate::gpui_layout::gpui_layouts(ix, gpui)
            })
        });
    report(
        "gpui layouts",
        layouts
            .as_ref()
            .map(|l| format!("{:x?} {:x?} {:x?}", l.div, l.switch, l.button))
            .map_err(Clone::clone),
    );
    report(
        "style offsets",
        layouts
            .as_ref()
            .map(|l| format!("{:x?}", l.style))
            .map_err(|_| "needs the layouts".to_owned()),
    );
    report(
        "hover style",
        gpui.as_ref()
            .ok()
            .zip(layouts.as_ref().ok())
            .ok_or_else(|| "needs the GPUI builders and layouts".to_owned())
            .and_then(|(gpui, layout)| {
                crate::targets::guard("hover style", || {
                    locate::gpui::hover_style(ix, gpui, layout)
                })
            })
            .map(|hover| {
                let init = hover.default.map_or_else(|| "inlined".to_owned(), at);
                format!("slot +{:#x}, initializer {init}", hover.slot)
            }),
    );
    report(
        "img builders",
        layouts
            .as_ref()
            .map_err(|_| "needs the layouts".to_owned())
            .and_then(|l| {
                crate::targets::guard("img builders", || {
                    locate::image::img_builders(ix, l.div.interactivity_size)
                })
            })
            .map(|img| format!("{img:x?}")),
    );
    report(
        "native modal",
        gpui.as_ref()
            .map_err(|_| "needs the builders".to_owned())
            .and_then(|gpui| {
                let layouts = layouts
                    .as_ref()
                    .map_err(|_| "needs the layouts".to_owned())?;
                crate::targets::guard("native modal", || {
                    locate::modal::modal(ix, gpui.div_into_any, &layouts.div)
                })
            })
            .map(|found| modal_line(&found)),
    );
    for locator in LOCATORS.iter().filter(|locator| {
        locator.families.contains(&Family::Desktop) && USED_LOCATORS.contains(&locator.name)
    }) {
        report(
            locator.name,
            crate::targets::guard(locator.name, || (locator.run)(ix)),
        );
    }
    let targets = Targets::locate(ix);
    for (name, found) in targets.report() {
        report(name, found);
    }
    (lines, targets)
}

fn modal_line(found: &locate::modal::Modal) -> String {
    format!(
        "overlay {:#x} ({} args), push {:#x}, new {:#x}, into_any {:#x}, child {:#x}, footer {:#x}, \
       div_id {:#x}, {:x?}, {:x?}",
        found.overlay_render,
        found.overlay_args,
        found.vec_push_any,
        found.modal_new,
        found.modal_into_any,
        found.modal_child_div,
        found.modal_footer_button,
        found.div_id,
        found.dismiss,
        found.layout,
    )
}

/// Signature-table names a build may do without: the context clone is
/// inlined on some builds, where the loader copies the context itself.
pub const OPTIONAL_TABLE: &[&str] = &["settings_sidebar_clone_context"];

/// Targets of one platform only, a miss of which is listed apart elsewhere.
const WINDOWS_ONLY: &[&str] = &["taskbar_overlay", "tray_icon", "global_key"];
const MACOS_ONLY: &[&str] = &["access_gate", "access_enforced"];
/// Targets of Linux only.
const LINUX_ONLY: &[&str] = &["read_from_primary", "middle_press"];

/// What the loader needs at runtime beyond the locators [`desktop`]
/// reports: the used builders, the signature-table names and the app
/// render, and the text field's whole set. `required` fails the build
/// check; `optional` is only listed.
pub struct Runtime {
    pub required: Vec<Line>,
    pub optional: Vec<Line>,
}

/// [`Runtime`] for `targets`, located on `image`.
pub fn runtime(image: &Image<'_>, targets: &Targets) -> Runtime {
    let abi = x86::Abi::of(image);
    let mut required: Vec<Line> = Vec::new();
    let mut optional: Vec<Line> = Vec::new();
    let elf = image.format == crate::image::Format::Elf;
    for (name, found) in targets
        .tweaks
        .report()
        .into_iter()
        .filter(|(name, _)| matches!(*name, "svg" | "img"))
        .chain(targets.calls_report())
    {
        let line = (format!("plugin {name}"), found);
        if elsewhere(name, abi, elf) {
            optional.push(line);
        } else {
            required.push(line);
        }
    }
    let hex = |r: &Found<usize>| r.as_ref().map(|v| format!("{v:#x}")).map_err(Clone::clone);
    for (name, found) in &targets.table {
        let line = (format!("table {name}"), hex(found));
        // Where the render has no list function and makes the list's `dyn`
        // call itself, the loader redirects that call.
        let inlined = name == "settings_sidebar_list"
            && found.is_err()
            && targets.layouts.sidebar_list_call.is_ok();
        if OPTIONAL_TABLE.contains(&name.as_str()) || inlined || elsewhere(name, abi, elf) {
            optional.push(line);
        } else {
            required.push(line);
        }
    }
    if !targets
        .view_renders
        .iter()
        .any(|(name, _)| name == "app_render")
    {
        // The builders missed, so no view was even asked for: that is the
        // app render missing, not a check with nothing required of it.
        required.push((
            "view app_render".to_owned(),
            Err("not located (the GPUI builders missed)".to_owned()),
        ));
    }
    for (name, found) in &targets.view_renders {
        let mut line = (format!("view {name}"), hex(found));
        if targets.traced_views.contains(name) {
            line.1 = line
                .1
                .map(|found| format!("{found} (traced: gives the AnyElement)"));
        }
        required.push(line);
    }
    let table = |name: &str| -> Found<usize> {
        targets
            .table
            .iter()
            .find(|(n, _)| n == name)
            .map_or_else(|| Err(format!("{name} not located")), |(_, r)| r.clone())
    };
    required.push(("check text field".into(), text_field(&table, targets)));
    optional.push((
        "check settings carrier".into(),
        targets
            .layouts
            .settings_carrier
            .as_ref()
            .map(|page| format!("page {page}"))
            .map_err(Clone::clone),
    ));
    Runtime { required, optional }
}

/// What the macOS client has in another shape, found under a name of its
/// own there.
const NOT_MACOS: &[&str] = &["last_editable_pick"];

/// Takes the lines of another platform's targets out of `lines`, which
/// count as needed: they are only listed on `image`.
pub fn take_elsewhere(image: &Image<'_>, lines: &mut Vec<Line>) -> Vec<Line> {
    let abi = x86::Abi::of(image);
    let elf = image.format == crate::image::Format::Elf;
    lines
        .extract_if(.., |(name, _)| elsewhere(name, abi, elf))
        .collect()
}

/// Whether the target `name` belongs to another platform than this
/// image's, so its miss is only listed. macOS is System V and not ELF;
/// Linux is System V ELF.
fn elsewhere(name: &str, abi: x86::Abi, elf: bool) -> bool {
    let macos = abi == x86::Abi::SysV && !elf;
    (LINUX_ONLY.contains(&name) && !(elf && abi == x86::Abi::SysV))
        || (NOT_MACOS.contains(&name) && macos)
        || (MACOS_ONLY.contains(&name) && !macos)
        || (WINDOWS_ONLY.contains(&name) && abi != x86::Abi::Win64)
}

/// The text field is built whole or not at all: its constructor, the
/// state's read and value pick, the bar and `into_any`, and the allocator.
fn text_field(table: &dyn Fn(&str) -> Found<usize>, targets: &Targets) -> Found<String> {
    all_of(
        table,
        &[
            "element_input_new",
            "element_input_read",
            "element_input_value",
            "element_input_bar",
            "element_input_into_any",
        ],
    )?;
    targets
        .allocator
        .as_ref()
        .map_err(|e| format!("no allocator ({e})"))?;
    let field = targets
        .layouts
        .text_field
        .as_ref()
        .map_err(|e| format!("no text field layout ({e})"))?;
    if field.bar_len > crate::table::TEXT_FIELD_MAX {
        return Err(format!(
            "the text field takes {:#x} bytes, more than the loader's {:#x}",
            field.bar_len,
            crate::table::TEXT_FIELD_MAX
        ));
    }
    Ok("constructor, read and value, bar, into_any, allocator".to_owned())
}

/// `Ok` when every name of `names` was found, else the first miss.
fn all_of(table: &dyn Fn(&str) -> Found<usize>, names: &[&str]) -> Found<()> {
    for name in names {
        table(name).map_err(|e| format!("{name}: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod runtime_tests {
    use super::*;

    #[test]
    fn linux_targets_are_required_on_a_linux_build_only() {
        for name in LINUX_ONLY {
            assert!(!elsewhere(name, x86::Abi::SysV, true));
            assert!(elsewhere(name, x86::Abi::SysV, false));
            assert!(elsewhere(name, x86::Abi::Win64, false));
        }
        assert!(elsewhere("tray_icon", x86::Abi::SysV, true));
        assert!(!elsewhere("tray_icon", x86::Abi::Win64, false));
    }

    #[test]
    fn macos_targets_are_required_on_macos() {
        for name in MACOS_ONLY {
            // macOS: System V, not ELF.
            assert!(!elsewhere(name, x86::Abi::SysV, false), "{name}");
            assert!(elsewhere(name, x86::Abi::SysV, true), "{name}");
            assert!(elsewhere(name, x86::Abi::Win64, false), "{name}");
        }
    }

    #[test]
    fn what_macos_has_under_another_name_is_required_elsewhere() {
        for name in NOT_MACOS {
            assert!(elsewhere(name, x86::Abi::SysV, false));
            assert!(!elsewhere(name, x86::Abi::SysV, true));
            assert!(!elsewhere(name, x86::Abi::Win64, false));
        }
    }

    #[test]
    fn every_used_locator_is_registered_once() {
        // A renamed or mistyped name here would silently drop that locator
        // from the check instead of failing it.
        for name in USED_LOCATORS {
            assert_eq!(
                LOCATORS.iter().filter(|l| l.name == *name).count(),
                1,
                "{name} is not registered exactly once"
            );
        }
        let mut names: Vec<&str> = LOCATORS.iter().map(|l| l.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(
            names.len(),
            LOCATORS.len(),
            "a locator name is registered twice"
        );
    }

    #[test]
    fn a_missing_name_is_named() {
        let no_bar = |name: &str| -> Found<usize> {
            if name == "element_input_bar" {
                Err("missed".into())
            } else {
                Ok(0x1000)
            }
        };
        let err = all_of(&no_bar, &["element_input_new", "element_input_bar"]).unwrap_err();
        assert!(err.starts_with("element_input_bar"), "{err}");
    }
}
