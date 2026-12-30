//! Where Discord's GPUI pushes and pops an effect layer in its scene, and where `Window` keeps the
//! scene: what a theme's `backdrop-filter: blur(...)` paints a container's box through.
//!
//! Discord's GPUI has effect layers of its own (`discord_render_effects.rs`, with a renderer for
//! each platform): what is painted between a push and a pop is composited over a blurred copy of
//! what lies behind it.
//!
//! Third-party code (EUPL-1.2): see LICENSES/.

use std::collections::{HashMap, HashSet};

use crate::{
    Found,
    index::{Func, Index, Op},
    locate::{copies, paint::Paints, regs_of},
    one,
};

/// What [`effects`] finds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Effects {
    /// Where `Window` keeps its scene.
    pub scene: usize,
    /// `Scene::push_effect_layer(&mut scene, &EffectLayer)`.
    pub push: usize,
    /// `Scene::pop_effect_layer(&mut scene)`.
    pub pop: usize,
}

/// How many bytes an `EffectLayer` takes: the push copies one whole into the scene.
pub const LAYER: usize = 0xb8;

/// Locates [`Effects`].
///
/// `paint_quad` reaches the scene through the window by one offset on every path that inserts a
/// primitive, while each of the window's own fields is read once. The scene's paint of a layer is
/// the function of `src/scene.rs` that calls into both `discord_render_effects.rs` and
/// `discord_layer_transforms.rs`. Of the effect functions it calls, the push copies a whole
/// [`LAYER`]-byte `EffectLayer`, and the pop takes the scene alone.
pub fn effects(ix: &Index<'_>, paints: &Paints) -> Found<Effects> {
    let quad = ix.func(paints.quad)?;
    let scene = scene_offset(ix, &quad)?;
    let starts = |suffix: &str| {
        ix.source(suffix)
            .iter()
            .map(|func| func.start)
            .collect::<HashSet<_>>()
    };
    let render = starts("discord_render_effects.rs");
    let transforms = starts("discord_layer_transforms.rs");
    let layers = ix
        .source("src/scene.rs")
        .iter()
        .copied()
        .filter(|func| {
            let calls = func.calls();
            calls.iter().any(|call| render.contains(call))
                && calls.iter().any(|call| transforms.contains(call))
        })
        .collect::<Vec<_>>();
    let layer = one("the scene's paint of an effect layer", &layers)?;
    let mut calls = layer.calls();
    calls.sort_unstable();
    calls.dedup();
    let callees = calls
        .into_iter()
        .filter(|call| render.contains(call))
        .filter_map(|call| ix.func(call).ok())
        .collect::<Vec<_>>();
    let push = callees
        .iter()
        .filter(|func| transforms.contains(&func.start) && copies_layer(ix, func))
        .map(|func| func.start)
        .collect::<Vec<_>>();
    let push = one("the scene's effect layer push", &push)?;
    let pop = callees
        .iter()
        .filter(|func| func.start != push)
        .filter(|func| crate::locate::paint::reads(ix, &func.steps(), 1) == (0, false))
        .map(|func| func.start)
        .collect::<Vec<_>>();
    let pop = one("the scene's effect layer pop", &pop)?;
    Ok(Effects { scene, push, pop })
}

/// The offset `paint_quad` adds to the window more than once, off another register than the
/// stack's: the scene's.
fn scene_offset(ix: &Index<'_>, quad: &Func<'_>) -> Found<usize> {
    let sp = ix.isa.sp();
    let mut counts = HashMap::<usize, usize>::new();
    for step in quad.steps() {
        if let Op::Offset { base, offset, .. } = step.op
            && base != sp
            && offset >= 16
            && let Ok(offset) = usize::try_from(offset)
        {
            *counts.entry(offset).or_default() += 1;
        }
    }
    let mut found = counts
        .into_iter()
        .filter_map(|(offset, count)| (count > 1).then_some(offset))
        .collect::<Vec<_>>();
    found.sort_unstable();
    one("the window's scene", &found)
}

fn copies_layer(ix: &Index<'_>, func: &Func<'_>) -> bool {
    let steps = func.steps();
    let regs = regs_of(ix, &steps);
    copies(ix, &steps, &regs)
        .iter()
        .any(|copy| copy.len == LAYER)
}

#[cfg(test)]
mod tests {
    use super::scene_offset;
    use crate::index::test_image::{BASE, arm64};

    #[test]
    fn the_scene_is_the_window_offset_paint_quad_adds_more_than_once() {
        let add = |rd: u32, rn: u32, imm: u32| 0x9100_0000 | (imm << 10) | (rn << 5) | rd;
        arm64(
            &[add(1, 0, 0xdf8), add(2, 0, 0xdf8), add(3, 0, 4), 0xD65F_03C0],
            |ix| {
                assert_eq!(scene_offset(ix, &ix.func(BASE).unwrap()), Ok(0xdf8));
            },
        );
        arm64(&[add(1, 0, 0xdf8), add(3, 0, 4), 0xD65F_03C0], |ix| {
            assert!(scene_offset(ix, &ix.func(BASE).unwrap()).is_err());
        });
    }
}
