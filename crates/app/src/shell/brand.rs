//! The bunny (Charles, 17 Dec 2026, the winking one; it replaced the pufferfish on 16 Dec):
//! Cauldron's mark, in place of the name. The SVGs are built by `tools/brand/build.py` from
//! Charles's outline bunny into `assets/brand/`, and drawn with `svg()` so they stay sharp at any
//! size: the ink (one even-odd path whose holes are the face and ears) over the face layer.
//!
//! - [`Cauldron::app_mark`]: the bunny itself, no background, in the sidebar's top-left, with a fake-3D side
//!   under it. The tile with the gradient is the app icon only (exe, tray, installer).
//! - [`Cauldron::plain_mark`]: the ink alone, in one quiet colour, above the new stream's box.

use super::*;

const INK: &str = "brand/bunny-plain.svg";
const BELLY: &str = "brand/bunny-belly.svg";

fn layer(path: &'static str, size: f32, color: Hsla) -> Svg {
    svg().path(path).absolute().left_0().top_0().size(px(size)).text_color(color)
}

/// The whole bunny (ink and face) in one colour, `dx` px right and `dy` px down: a slice of its
/// extruded side.
fn slab(size: f32, dx: f32, dy: f32, color: Hsla) -> Div {
    div().absolute().left(px(dx)).top(px(dy)).size(px(size)).child(layer(BELLY, size, color)).child(layer(INK, size, color))
}

impl Cauldron {
    /// Charles's bunny as he drew it (ink and cream), standing up off the frame: under it a
    /// black side, a few slices deep and leaning right, then a faint contact shadow,
    /// so it reads as a chunky 3D badge (after Capy's and Hoplite's marks). The app icon's tile is
    /// for the app icon only (Charles, 10 Dec).
    pub(super) fn app_mark(&self, size: f32, pal: &'static Palette) -> Div {
        let dark = pal.panel.0 < 0x80;
        let depth = (size / 14.0).round().max(2.0);
        // Thin (Charles, 17 Dec: "too thick"), and leaning right as it goes down ("skewed to the right").
        let lean = 0.6;
        let mut m = div().relative().flex_none().w(px(size + depth * lean + 1.0)).h(px(size + depth + 1.0));
        // The contact shadow, one slice past the side.
        m = m.child(slab(size, (depth + 1.0) * lean, depth + 1.0, hsla(0., 0., 0., if dark { 0.45 } else { 0.18 })));
        let steps = depth as usize;
        for k in (1..=steps).rev() {
            // A black side, not white (Charles, 17 Dec: "darker black ... to give that 3D depth"),
            // a touch lighter toward the bottom so the slices read as depth, not a blur.
            let t = k as f32 / steps as f32;
            let l = 0.03 + 0.07 * t;
            m = m.child(slab(size, k as f32 * lean, k as f32, hsla(0., 0., l, 1.0)));
        }
        m.child(layer(BELLY, size, rgb(0xfdf8f5).into())).child(layer(INK, size, rgb(0x070707).into()))
    }

    /// The bunny in one flat colour, `size` wide.
    pub(super) fn plain_mark(&self, size: f32, ink: Rgb) -> Div {
        div().relative().flex_none().size(px(size)).child(layer(INK, size, c(ink)))
    }
}
