//! What gives an avatar's status mark the shape of a phone, which PlatformIndicators'
//! `colorMobileIndicator` allows in every status (Windows x86-64).
//!
//! The avatar's body picks the kind of its mark once, near its start: 3 while the user types;
//! else, for an online user only, 2 in VR, 1 on a phone and 0 otherwise. Any other status is
//! always 0, its own shape. Every later step (the size of the mark, its hole, its picture) goes by
//! that kind, and the colour by the status, so a phone of an idle user is drawn right as soon as
//! the kind is 1. Read on Stable 2.0.101989:
//!
//! ```text
//! mov ecx, 2          the VR kind
//! cmove ecx, eax      or whether it is a phone
//! xor r15d, r15d
//! test r13b, r13b     the status: 0 is online
//! cmove r15d, ecx
//! jmp ...
//! ```
//!
//! The `test` becomes `cmp al, al`, which always answers "equal". Nothing the avatar's body loads or
//! calls names it alone, but these instructions are in the program once. Canary 2.0.102278 keeps
//! the kind in `ebx` and has them twice: the avatar's body and a smaller one beside it, which reads
//! the same fields and picks the kind the same way, so both are patched.
//!
//! Discord has a second avatar, a GPUI component (the member list of 2.0.102170), that picks the
//! kind for itself by the same rule ([`any_status_view`]):
//!
//! ```text
//! mov eax, 2          the VR kind
//! test r15b, r15b
//! jne +2
//! mov eax, [rcx]      or whether it is a phone
//! xor ecx, ecx
//! cmp byte [status], 0
//! mov dword [typing], 0
//! cmovne eax, ecx     any status but online: its own shape
//! ```
//!
//! Canary 2.0.102242 no longer sets the typing slot in between. That `cmovne` becomes a `nop`, which gives the hole the phone's shape. The mark in the hole is
//! made by two more functions, [`mark_at_rest`] nearly all the time and [`mark_shape`] while it
//! changes. Both are told of the phone and heed it for an online user only.

use crate::{
    Found,
    index::{Index, Isa},
    locate::{CodePatch, color_sighted},
};

/// `mov ecx, 2; cmove ecx, eax`.
const KIND: [u8; 8] = [0xB9, 2, 0, 0, 0, 0x0F, 0x44, 0xC8];
/// How many bytes after them are read.
const REST: usize = 15;
/// `cmp al, al`, padded with `nop` to the length of the `test` it takes the place of, before the
/// byte after that `test`: a patch is written with one store.
const ALWAYS: [u8; 2] = [0x38, 0xC0];
/// The most avatar bodies that pick the kind of the mark.
const MOST_BODIES: usize = 2;

/// The patches that let the mark be a phone's whatever the status, one per avatar body, in the
/// order of their sites.
pub fn any_status(ix: &Index<'_>) -> Found<Vec<CodePatch>> {
    if !matches!(ix.isa, Isa::X86_64 { win64: true }) {
        return Err("the phone's mark is patched on Windows x86-64 only".into());
    }
    let mut sites: Vec<(usize, usize, u8)> = ix
        .image
        .find_bytes(&KIND)
        .into_iter()
        .map(|at| at + KIND.len())
        .filter(|&at| ix.image.is_code(at))
        .filter_map(|at| {
            let (test, len, next) = status_test(ix.image.read(at, REST)?)?;
            Some((at + test, len, next))
        })
        .collect();
    sites.sort_unstable();
    if sites.is_empty() || sites.len() > MOST_BODIES {
        return Err(format!("avatar: {} choices of a mark, not 1", sites.len()));
    }
    sites
        .into_iter()
        .map(|(site, len, next)| {
            let mut patched = ALWAYS.to_vec();
            patched.resize(len, 0x90);
            patched.push(next);
            CodePatch::at(ix, site, &patched)
        })
        .collect()
}

/// Where `code`, what follows [`KIND`], tests the status, the length of that `test` and the byte
/// after it: `xor kind, kind; test status, status; cmove kind, ecx; jmp`. The kind is in `eax` to
/// `edi` or `r8d` to `r15d`; the status in a byte register.
fn status_test(code: &[u8]) -> Option<(usize, usize, u8)> {
    let twice = |modrm: u8| modrm >= 0xC0 && modrm >> 3 & 7 == modrm & 7;
    // `xor kind, kind`, with both REX bits for r8d to r15d.
    let (wide, at) = match code {
        [0x45, 0x31, zero, ..] if twice(*zero) => (true, 1),
        [0x31, zero, ..] if twice(*zero) => (false, 0),
        _ => return None,
    };
    let zero = code[at + 1];
    let test = at + 2;
    // `test status, status`: no REX for al to bl, 0x40 for spl to dil, 0x45 for r8b to r15b.
    let (rex, op) = match code.get(test..)? {
        [0x84, modrm, ..] if twice(*modrm) && *modrm & 7 < 4 => (0, test),
        [0x40 | 0x45, 0x84, modrm, ..] if twice(*modrm) => (1, test + 1),
        _ => return None,
    };
    let after = op + 2;
    let take = 0xC1 | (zero & 7) << 3;
    let jmp = match (wide, code.get(after..)?) {
        (true, [0x44, 0x0F, 0x44, cmov, jmp, ..]) if *cmov == take => *jmp,
        (false, [0x0F, 0x44, cmov, jmp, ..]) if *cmov == take => *jmp,
        _ => return None,
    };
    matches!(jmp, 0xEB | 0xE9).then_some((test, rex + 2, code[after]))
}

/// The component's choice up to the frame slot of the status; `None`: any byte.
const VIEW_KIND: [Option<u8>; 16] = [
    Some(0xB8),
    Some(2),
    Some(0),
    Some(0),
    Some(0),
    Some(0x45),
    Some(0x84),
    None,
    Some(0x75),
    Some(2),
    Some(0x8B),
    Some(0x01),
    Some(0x31),
    Some(0xC9),
    Some(0x80),
    Some(0xBD),
];
/// How many bytes are read from its start.
const VIEW_LEN: usize = 35;

/// The patch that lets the mark of the second avatar be a phone's whatever the status.
pub fn any_status_view(ix: &Index<'_>) -> Found<CodePatch> {
    if !matches!(ix.isa, Isa::X86_64 { win64: true }) {
        return Err("the phone's mark is patched on Windows x86-64 only".into());
    }
    let sites: Vec<(usize, u8)> = ix
        .image
        .find_bytes(&[0xB8, 2, 0, 0, 0, 0x45, 0x84])
        .into_iter()
        .filter(|&at| ix.image.is_code(at))
        .filter_map(|at| {
            let (cmov, next) = view_cmov(ix.image.read(at, VIEW_LEN)?)?;
            Some((at + cmov, next))
        })
        .collect();
    let [(site, next)] = sites[..] else {
        return Err(format!(
            "avatar component: {} choices of a mark, not 1",
            sites.len()
        ));
    };
    CodePatch::at(ix, site, &[0x0F, 0x1F, 0x00, next])
}

/// Where `code`, from the start of [`VIEW_KIND`], drops the kind of a status that is not online,
/// and the byte after that `cmovne eax, ecx`.
fn view_cmov(code: &[u8]) -> Option<(usize, u8)> {
    let starts = code.len() >= VIEW_LEN
        && VIEW_KIND
            .iter()
            .zip(code)
            .all(|(want, byte)| want.is_none_or(|want| want == *byte));
    // The status' slot, compared with 0; another slot set to 0, or not; the `cmovne`.
    let rest = code.get(VIEW_KIND.len()..VIEW_LEN)?;
    let cmov = if rest[5..7] == [0xC7, 0x85] && rest[11..15] == [0; 4] {
        15
    } else {
        5
    };
    (starts && rest[4] == 0 && rest[cmov..cmov + 3] == [0x0F, 0x45, 0xC1])
        .then_some((VIEW_KIND.len() + cmov, rest[cmov + 3]))
}

/// `xor al, 1; and dil, r9b; and dil, al; test dil, dil`: a phone is drawn for a user who is online,
/// on a phone and not typing.
const SHAPE: [u8; 11] = [
    0x34, 0x01, 0x44, 0x20, 0xCF, 0x40, 0x20, 0xC7, 0x40, 0x84, 0xFF,
];

/// The second avatar's `mark_at_rest(out, status: u8, size: f32, phone: bool)`, which makes the
/// outline of a mark that is not changing and nothing of its colour. Only its case for the status 0,
/// online, reads `phone`. It is the function whose table ColorSighted patches (Stable 2.0.102170,
/// `0xb2bdb10`).
pub fn mark_at_rest(ix: &Index<'_>) -> Found<usize> {
    if !matches!(ix.isa, Isa::X86_64 { win64: true }) {
        return Err("the mark at rest is hooked on Windows x86-64 only".into());
    }
    let site = color_sighted::mark_at_rest_win64(ix)?;
    ix.function(site)
        .map(|func| func.start)
        .ok_or_else(|| format!("mark at rest at {site:#x} is in no function"))
}

/// The second avatar's `mark_shape(out, size: u8, status: u8, phone: bool, typing: bool)`, which
/// makes the outline of a mark on the move and nothing of its colour. For the status 0, online, it draws a
/// phone where `phone` is set. Its choice is in the program once (Stable 2.0.102170, `0xb2485b0`).
pub fn mark_shape(ix: &Index<'_>) -> Found<usize> {
    if !matches!(ix.isa, Isa::X86_64 { win64: true }) {
        return Err("the mark's shape is hooked on Windows x86-64 only".into());
    }
    let sites: Vec<usize> = ix
        .image
        .find_bytes(&SHAPE)
        .into_iter()
        .filter(|&at| ix.image.is_code(at))
        .collect();
    let [site] = sites[..] else {
        return Err(format!("mark shape: {} matches, not 1", sites.len()));
    };
    ix.function(site)
        .map(|func| func.start)
        .ok_or_else(|| format!("mark shape at {site:#x} is in no function"))
}

/// `cmp byte [r13 - 8], 0; je`, then past its distance `cmp byte [r13 - 4], 0; setne al`: the end
/// of [`on_mobile`].
const MOBILE: [u8; 6] = [0x41, 0x80, 0x7D, 0xF8, 0x00, 0x74];
const MOBILE_ANSWER: [u8; 8] = [0x41, 0x80, 0x7D, 0xFC, 0x00, 0x0F, 0x95, 0xC0];

/// The client's `is_on_mobile(state, user id) -> bool`: whether the DM list, the Friends page and
/// others are to draw a user's phone. It reads the user's presence and says yes for
/// "online" only. Its last instructions are in the program once (Stable 2.0.102170, `0xccdc130`).
pub fn on_mobile(ix: &Index<'_>) -> Found<usize> {
    if !matches!(ix.isa, Isa::X86_64 { win64: true }) {
        return Err("the phone's check is hooked on Windows x86-64 only".into());
    }
    let sites: Vec<usize> = ix
        .image
        .find_bytes(&MOBILE)
        .into_iter()
        .filter(|&at| ix.image.is_code(at))
        .filter(|&at| {
            let answer = at + MOBILE.len() + 1;
            ix.image.read(answer, MOBILE_ANSWER.len()) == Some(&MOBILE_ANSWER[..])
        })
        .collect();
    let [site] = sites[..] else {
        return Err(format!("phone check: {} matches, not 1", sites.len()));
    };
    ix.function(site)
        .map(|func| func.start)
        .ok_or_else(|| format!("phone check at {site:#x} is in no function"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Stable 2.0.101989 at `0xa839448`.
    const CODE: [u8; 11] = [
        0x45, 0x31, 0xFF, 0x45, 0x84, 0xED, 0x44, 0x0F, 0x44, 0xF9, 0xEB,
    ];

    #[test]
    fn the_test_of_the_status_is_found() {
        assert_eq!(status_test(&CODE), Some((3, 3, 0x44)));
    }

    /// Canary 2.0.102278: the kind in `ebx`, and the second body's `jmp` a near one.
    #[test]
    fn the_kind_in_a_low_register() {
        let short = [0x31, 0xDB, 0x45, 0x84, 0xF6, 0x0F, 0x44, 0xD9, 0xEB, 0x1B];
        assert_eq!(status_test(&short), Some((2, 3, 0x0F)));
        let near = [0x31, 0xDB, 0x45, 0x84, 0xF6, 0x0F, 0x44, 0xD9, 0xE9, 0x02];
        assert_eq!(status_test(&near), Some((2, 3, 0x0F)));
        // The status in `bl`, a test with no REX.
        let low = [0x31, 0xC0, 0x84, 0xDB, 0x0F, 0x44, 0xC1, 0xEB];
        assert_eq!(status_test(&low), Some((2, 2, 0x0F)));
        // `cmove ebx, ecx` into another register; a `call` where the `jmp` was.
        for (at, byte) in [(7, 0xC1), (8, 0xE8)] {
            let mut code = short;
            code[at] = byte;
            assert_eq!(status_test(&code), None, "{at}");
        }
    }

    /// Stable 2.0.102170 at `0xb48c28c`.
    const VIEW: [u8; VIEW_LEN] = [
        0xB8, 0x02, 0x00, 0x00, 0x00, 0x45, 0x84, 0xFF, 0x75, 0x02, 0x8B, 0x01, 0x31, 0xC9, 0x80,
        0xBD, 0x28, 0x0F, 0x00, 0x00, 0x00, 0xC7, 0x85, 0xF8, 0x0E, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x0F, 0x45, 0xC1, 0x88,
    ];

    #[test]
    fn the_component_drops_the_kind_with_a_cmov() {
        assert_eq!(view_cmov(&VIEW), Some((31, 0x88)));
        // Another first value, a compare with another status, another instruction; cut short.
        for (at, byte) in [(1, 3), (20, 1), (32, 0x44)] {
            let mut code = VIEW;
            code[at] = byte;
            assert_eq!(view_cmov(&code), None, "{at}");
        }
        assert_eq!(view_cmov(&VIEW[..34]), None);
    }

    /// Canary 2.0.102242 at `0xcf272c4`: nothing between the compare and the `cmovne`.
    #[test]
    fn the_component_without_the_typing_slot() {
        let mut code: [u8; VIEW_LEN] = [
            0xB8, 0x02, 0x00, 0x00, 0x00, 0x45, 0x84, 0xE4, 0x75, 0x02, 0x8B, 0x01, 0x31, 0xC9,
            0x80, 0xBD, 0x18, 0x10, 0x00, 0x00, 0x00, 0x0F, 0x45, 0xC1, 0x88, 0x85, 0xEA, 0x0F,
            0x00, 0x00, 0x80, 0xBD, 0x18, 0x10, 0x00,
        ];
        assert_eq!(view_cmov(&code), Some((21, 0x88)));
        code[22] = 0x44;
        assert_eq!(view_cmov(&code), None);
    }

    #[test]
    fn other_registers_that_do_not_fit_are_not_it() {
        // Zeroed one register and moved into another; a test of two registers; cut short.
        for (at, byte) in [(2, 0xF6), (5, 0xEC), (9, 0xF1), (10, 0x90)] {
            let mut code = CODE;
            code[at] = byte;
            assert_eq!(status_test(&code), None, "{at}");
        }
        assert_eq!(status_test(&CODE[..10]), None);
    }
}
