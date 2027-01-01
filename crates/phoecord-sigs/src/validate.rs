//! What a signature-table result (`signatures/phoenix.toml`, and a hot-fix table of the same
//! shape) may point at, checked against the image it was resolved on.
//!
//! Resolution alone only proves the result is an RVA inside the module: a crafted table can
//! pick a pattern whose `rip` displacement lands on a vtable or an IAT slot in `.rdata`, in the
//! middle of an instruction, or on a different function with a different ABI, and the loader
//! would then detour data or call the wrong function (the allocator shims above all). The
//! checks here are what the image itself can prove, by the kind of thing each name is:
//!
//! - a function entry lies in an executable segment and starts a function: an exact start in
//!   the unwind table (`.pdata`, `.eh_frame_hdr`, `LC_FUNCTION_STARTS`), or, for a leaf the
//!   table leaves out, a gap between listed functions with entry evidence (below). A point
//!   inside a listed function that is not its start is refused, so a detour never lands
//!   mid-function or mid-instruction there.
//! - a code site (`element_click`, `element_id`, whose values only fix a field offset) lies
//!   inside a listed function, not at its start by necessity.
//! - a vtable lies in a non-executable segment, pointer-aligned, and holds what a Rust vtable
//!   holds: a drop function that itself passes the entry check, a size and an alignment.
//!
//! What this cannot prove is that an entry is the *right* function: pointing `rust_alloc` at
//! another real entry passes. That takes the structural locator's answer to disagree with, in
//! the loader. [`check_indexed`] is the stricter form for where an [`Index`] is at hand: an
//! entry must start a function the index knows, a listed one or a leaf some call reaches, so
//! an uncalled aligned point inside a leaf is refused too.
//!
//! The leaf gap is deliberately not "exact unwind start or nothing": Win64 leaf functions
//! need no unwind data, so `.pdata` omits them, and known table entries are leaves
//! (`settings_sidebar_clone_weak` and, on 0.1.0.2208, `settings_sidebar_clone_context` start
//! with no frame; the `element_group` getter a `call` reaches may be one too). A gap entry is
//! accepted on entry evidence instead: 16-byte alignment (what the linker gives a function)
//! or `int3` padding right before it, and a first byte that can open a function. A crafted
//! displacement into padding, a jump table or the middle of a leaf still has to land on such
//! a point to pass, and never on data.

use crate::{Found, image::Image, index::Index};

/// What one signature name points at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetKind {
    /// A function entry, detoured or called.
    Function,
    /// A point inside a function, read for the offset its instruction carries.
    CodeSite,
    /// A Rust vtable in data.
    Vtable,
}

/// Every signature name, with what it points at. A name not here is refused: the loader asks
/// for exactly these, and an unknown one has no kind to check it by.
pub const NAMES: &[(&str, TargetKind)] = &[
    ("app_notify", TargetKind::Function),
    ("app_render", TargetKind::Function),
    ("dismiss_build", TargetKind::Function),
    ("dismiss_register", TargetKind::Function),
    ("element_click", TargetKind::CodeSite),
    ("element_div", TargetKind::Function),
    ("element_group", TargetKind::Function),
    ("element_id", TargetKind::CodeSite),
    ("element_image", TargetKind::Function),
    ("element_image_into_any", TargetKind::Function),
    ("element_image_source", TargetKind::Function),
    ("element_input_bar", TargetKind::Function),
    ("element_input_into_any", TargetKind::Function),
    ("element_input_new", TargetKind::Function),
    ("element_input_read", TargetKind::Function),
    ("element_input_value", TargetKind::Function),
    ("element_into_any", TargetKind::Function),
    ("element_layout", TargetKind::Function),
    ("element_push_child", TargetKind::Function),
    ("element_style", TargetKind::Function),
    ("element_style_default", TargetKind::Function),
    ("element_text", TargetKind::Function),
    ("frame_schedule", TargetKind::Function),
    ("rust_alloc", TargetKind::Function),
    ("rust_dealloc", TargetKind::Function),
    ("settings_header", TargetKind::Function),
    ("settings_sidebar_clone_context", TargetKind::Function),
    ("settings_sidebar_clone_weak", TargetKind::Function),
    ("settings_sidebar_list", TargetKind::Function),
    ("settings_sidebar_push", TargetKind::Function),
    ("settings_sidebar_row", TargetKind::Function),
    ("settings_sidebar_row_vtable", TargetKind::Vtable),
    ("settings_title", TargetKind::Function),
];

/// What `name` points at, or `None` for a name no table may carry.
#[must_use]
pub fn kind(name: &str) -> Option<TargetKind> {
    NAMES
        .iter()
        .find(|&&(known, _)| known == name)
        .map(|&(_, kind)| kind)
}

/// Whether `addr`, what a table resolved `name` to, may be used as that name. `addr` is an
/// address in `image` (the loader adds its base to the RVA first).
pub fn check(image: &Image<'_>, name: &str, addr: usize) -> Found<()> {
    match kind(name) {
        Some(TargetKind::Function) => function_entry(image, name, addr),
        Some(TargetKind::CodeSite) => code_site(image, name, addr),
        Some(TargetKind::Vtable) => vtable(image, name, addr),
        None => Err(format!("{name}: not a signature name with a known kind")),
    }
}

/// [`check`], with an index: a function entry must also start a function the index knows
/// (listed, or a leaf a call reaches), and a code site must lie in one.
pub fn check_indexed(ix: &Index<'_>, name: &str, addr: usize) -> Found<()> {
    check(ix.image, name, addr)?;
    match kind(name) {
        Some(TargetKind::Function) => ix
            .func(addr)
            .map(|_| ())
            .map_err(|_| format!("{name}: {addr:#x} starts no function the index knows")),
        Some(TargetKind::CodeSite) => ix
            .function(addr)
            .map(|_| ())
            .ok_or_else(|| format!("{name}: {addr:#x} is in no function the index knows")),
        // A vtable's drop is reached through the vtable alone and may be an uncalled leaf,
        // so it keeps the image check `check` already made.
        Some(TargetKind::Vtable) | None => Ok(()),
    }
}

/// The executable segment holding `addr`, with at least `least` bytes from it to the
/// segment's end: a detour patches an entry, a site is read through.
fn code_from<'a>(
    image: &'a Image<'_>,
    name: &str,
    addr: usize,
    least: usize,
) -> Found<&'a crate::image::Segment<'a>> {
    image
        .segments
        .iter()
        .find(|segment| {
            segment.executable
                && segment.contains(addr)
                && segment.bytes.len() - (addr - segment.addr) >= least
        })
        .ok_or_else(|| format!("{name}: {addr:#x} is not in an executable segment"))
}

/// Whether the image carries a function table that bounds its functions
/// (`.pdata`, `.eh_frame_hdr`, or Mach-O `LC_FUNCTION_STARTS`, whose starts
/// bound each function by the next), so "inside a listed function" and "in a
/// gap between them" are both meaningful. Leaving function starts out let a
/// code site anywhere executable pass on a Mach-O, inside no function at all.
fn exact_table(image: &Image<'_>) -> bool {
    image.pdata.is_some() || image.eh_frame_hdr.is_some() || image.function_starts.is_some()
}

fn function_entry(image: &Image<'_>, name: &str, addr: usize) -> Found<()> {
    // A detour needs its patch inside the segment.
    let segment = code_from(image, name, addr, 5)?;
    if image.is_function(addr) {
        return Ok(());
    }
    if image.function_starts.is_some() {
        // `LC_FUNCTION_STARTS` lists leaf functions too, so a start it does not list is not
        // one.
        return Err(format!("{name}: {addr:#x} starts no listed function"));
    }
    if !exact_table(image) {
        // No table to be inside or between: executable is all the image proves. (ARM32's
        // `.ARM.exidx` merges adjacent entries, so it is not held to exact starts either;
        // the signature tables are x86-64 PE, whose `.pdata` is exact.)
        return Ok(());
    }
    if let Some((start, end)) = image.function_bounds(addr) {
        return Err(format!(
            "{name}: {addr:#x} is inside the function {start:#x}..{end:#x}, not at its start"
        ));
    }
    // A leaf the table leaves out, in a gap between listed functions. Entry evidence: the
    // alignment a linker gives a function, or the `int3` padding it puts before one, and a
    // first byte that can open a function (not padding, a return, or an indirect jump).
    let offset = addr - segment.addr;
    let first = segment.bytes[offset];
    let padded = offset > 0 && segment.bytes[offset - 1] == 0xCC;
    if !matches!(first, 0x00 | 0xC2 | 0xC3 | 0xCC | 0xF1 | 0xFF)
        && (addr % 16 == 0 || padded || offset == 0)
    {
        return Ok(());
    }
    Err(format!(
        "{name}: {addr:#x} starts no listed function and shows no leaf entry"
    ))
}

fn code_site(image: &Image<'_>, name: &str, addr: usize) -> Found<()> {
    code_from(image, name, addr, 8)?;
    if exact_table(image) && image.function_bounds(addr).is_none() {
        return Err(format!("{name}: {addr:#x} is inside no listed function"));
    }
    Ok(())
}

fn vtable(image: &Image<'_>, name: &str, addr: usize) -> Found<()> {
    let width = image.pointer_width;
    if !matches!(width, 4 | 8) {
        // `is_multiple_of(0)` panics and a wider "pointer" is no image this
        // check understands: refuse, never guess.
        return Err(format!("{name}: {addr:#x} holds no whole vtable"));
    }
    let segment = image
        .segments
        .iter()
        .find(|segment| !segment.executable && segment.contains(addr))
        .filter(|_| !image.is_code(addr))
        .ok_or_else(|| format!("{name}: {addr:#x} is not in a data segment"))?;
    if !addr.is_multiple_of(width) || segment.bytes.len() - (addr - segment.addr) < 4 * width {
        return Err(format!("{name}: {addr:#x} holds no whole vtable"));
    }
    // `[drop, size, align, method..]`: the drop is a function entry, the size is the
    // closure's (small), the alignment a power of two.
    let drop = image
        .read_usize(addr)
        .ok_or_else(|| format!("{name}: {addr:#x} holds no whole vtable"))?;
    function_entry(image, name, drop)
        .map_err(|_| format!("{name}: the vtable at {addr:#x} drops through {drop:#x}"))?;
    let size = image.read_usize(addr + width).unwrap_or(0);
    let align = image.read_usize(addr + 2 * width).unwrap_or(0);
    if size == 0 || size > 0x1_0000 || !align.is_power_of_two() || align > 0x1000 {
        return Err(format!(
            "{name}: the vtable at {addr:#x} has size {size:#x} and alignment {align:#x}"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use super::*;
    use crate::{
        image::{DataHits, Format, FunctionStarts, Pdata, Segment},
        index::Isa,
    };

    const BASE: usize = 0x1_4000_0000;
    const TEXT: usize = BASE + 0x1000;
    const RDATA: usize = BASE + 0x3000;
    const PDATA: usize = BASE + 0x4000;
    /// A listed function, a leaf in the gap after it, and a second listed function.
    const ENTRY: usize = TEXT + 0x100;
    const LEAF: usize = TEXT + 0x190;
    const SECOND: usize = TEXT + 0x200;
    const VTABLE: usize = RDATA + 0x40;

    fn image() -> Image<'static> {
        let mut text = vec![0xCC; 0x1000];
        // `push rbp; mov rbp, rsp; call leaf; ret`, the leaf `movsd xmm0, [rdx]; ret`, and a
        // second entry, so the index reaches the leaf by its call.
        text[0x100..0x10A].copy_from_slice(&[0x55, 0x48, 0x89, 0xE5, 0xE8, 0x87, 0, 0, 0, 0xC3]);
        text[0x190..0x195].copy_from_slice(&[0xF2, 0x0F, 0x10, 0x02, 0xC3]);
        // An aligned, padded point in the gap that nothing calls.
        text[0x1B0..0x1B4].copy_from_slice(&[0x48, 0x89, 0xC8, 0xC3]);
        text[0x200..0x202].copy_from_slice(&[0x55, 0xC3]);
        let mut rdata = vec![0; 0x1000];
        let mut slot = |at: usize, value: usize| {
            rdata[at..at + 8].copy_from_slice(&value.to_le_bytes());
        };
        slot(0x40, SECOND);
        slot(0x48, 0x30);
        slot(0x50, 8);
        slot(0x58, ENTRY);
        // An IAT-like slot and a second vtable whose drop points into data.
        slot(0x80, SECOND);
        slot(0xC0, RDATA + 0x80);
        slot(0xC8, 0x30);
        slot(0xD0, 8);
        let mut pdata = Vec::new();
        for (begin, end) in [(0x1100, 0x1180), (0x1200, 0x1280)] {
            pdata.extend(u32::try_from(begin).unwrap().to_le_bytes());
            pdata.extend(u32::try_from(end).unwrap().to_le_bytes());
            pdata.extend(0x5000_u32.to_le_bytes());
        }
        let segment = |addr: usize, bytes: Vec<u8>, executable: bool| Segment {
            addr,
            bytes: Cow::Owned(bytes),
            executable,
            writable: false,
        };
        Image {
            path: String::new(),
            format: Format::Pe,
            build_id: None,
            segments: vec![
                segment(TEXT, text, true),
                segment(RDATA, rdata, false),
                segment(PDATA, pdata, false),
            ],
            eh_frame_hdr: None,
            arm_exidx: None,
            pdata: Pdata::new(0x8664, BASE, PDATA, 24),
            pointer_width: 8,
            function_starts: None,
            data_hits: DataHits::default(),
        }
    }

    #[test]
    fn every_name_has_a_kind_and_only_the_vtable_and_sites_differ() {
        assert_eq!(NAMES.len(), 33);
        let of = |kind: TargetKind| {
            NAMES
                .iter()
                .filter(|&&(_, known)| known == kind)
                .map(|&(name, _)| name)
                .collect::<Vec<_>>()
        };
        assert_eq!(of(TargetKind::Vtable), ["settings_sidebar_row_vtable"]);
        assert_eq!(of(TargetKind::CodeSite), ["element_click", "element_id"]);
        assert_eq!(of(TargetKind::Function).len(), 30);
        assert_eq!(kind("rust_alloc"), Some(TargetKind::Function));
        assert_eq!(kind("theme_palette"), None);
    }

    #[test]
    fn a_function_entry_must_start_a_function() {
        let image = image();
        assert!(check(&image, "rust_alloc", ENTRY).is_ok());
        // A leaf `.pdata` leaves out, aligned and after `int3` padding.
        assert!(check(&image, "settings_sidebar_clone_weak", LEAF).is_ok());
        // Mid-function, mid-instruction, data, an IAT slot, and the vtable itself.
        for at in [ENTRY + 1, ENTRY + 5, RDATA + 0x80, VTABLE, BASE] {
            assert!(check(&image, "rust_alloc", at).is_err(), "{at:#x}");
        }
        // In the gap but neither aligned nor after padding, and on padding itself.
        assert!(check(&image, "rust_alloc", LEAF + 4).is_err());
        assert!(check(&image, "rust_alloc", TEXT + 0x1A0).is_err());
        // An unknown name has no kind to check by.
        assert!(check(&image, "theme_palette", ENTRY).is_err());
    }

    #[test]
    fn a_code_site_must_lie_in_a_function() {
        let image = image();
        assert!(check(&image, "element_click", ENTRY + 4).is_ok());
        assert!(check(&image, "element_id", ENTRY).is_ok());
        for at in [LEAF + 1, VTABLE, RDATA] {
            assert!(check(&image, "element_click", at).is_err(), "{at:#x}");
        }
        // The same point is no function entry.
        assert!(check(&image, "element_div", ENTRY + 4).is_err());
    }

    #[test]
    fn a_code_site_on_a_mach_o_must_lie_in_a_listed_function() {
        // `LC_FUNCTION_STARTS` alone, no `.pdata`: the starts bound each
        // function by the next, so a site in the gap after the last listed
        // function's section end is in no function and is refused. (Before,
        // only `.pdata`/`.eh_frame_hdr` counted, and any executable address
        // passed as a code site on a Mach-O.)
        let mut image = image();
        image.pdata = None;
        image.format = Format::MachO;
        let starts_at = PDATA + 0x1000;
        image.segments.push(Segment {
            addr: starts_at,
            // Deltas from TEXT: ENTRY (+0x100), SECOND (+0x100 more), end.
            bytes: Cow::Owned(vec![0x80, 0x02, 0x80, 0x02, 0]),
            executable: false,
            writable: false,
        });
        image.function_starts = Some(FunctionStarts::new(starts_at, 5, TEXT));
        assert!(check(&image, "element_click", ENTRY + 4).is_ok());
        assert!(check(&image, "element_click", SECOND + 4).is_ok());
        // Before the first listed function: inside none of them.
        assert!(check(&image, "element_click", TEXT + 0x40).is_err());
        // And an entry the starts do not list is refused, as before.
        assert!(check(&image, "rust_alloc", LEAF).is_err());
        assert!(check(&image, "rust_alloc", ENTRY).is_ok());
    }

    #[test]
    fn a_vtable_must_be_data_holding_a_drop_size_and_alignment() {
        let image = image();
        assert!(check(&image, "settings_sidebar_row_vtable", VTABLE).is_ok());
        // In code, unaligned, dropping through data, and a function entry as a vtable.
        for at in [ENTRY, VTABLE + 4, RDATA + 0xC0, SECOND] {
            assert!(
                check(&image, "settings_sidebar_row_vtable", at).is_err(),
                "{at:#x}"
            );
        }
    }

    #[test]
    fn the_indexed_check_refuses_an_uncalled_gap_point() {
        let image = image();
        let ix = Index::new(&image, Isa::X86_64 { win64: true });
        assert!(check_indexed(&ix, "rust_alloc", ENTRY).is_ok());
        // The leaf is reached by the entry's call, so the index knows it.
        assert!(check_indexed(&ix, "settings_sidebar_clone_weak", LEAF).is_ok());
        // Aligned, after padding, a plausible first byte: the image check passes it, the
        // index does not, because nothing calls there.
        let uncalled = TEXT + 0x1B0;
        assert!(check(&image, "rust_alloc", uncalled).is_ok());
        assert!(check_indexed(&ix, "rust_alloc", uncalled).is_err());
        assert!(check_indexed(&ix, "element_click", ENTRY + 4).is_ok());
        assert!(check_indexed(&ix, "settings_sidebar_row_vtable", VTABLE).is_ok());
    }
}
