//! The bunny (Charles, 27 Dec: the winking one in heavy line, in a black and a white version; it
//! replaced the 17 Dec one): Cauldron's mark, in place of the name. The SVGs are traced from his two
//! drawings by `tools/brand/build.py` into `assets/brand/`, and drawn with `svg()` so they stay sharp
//! at any size.
//!
//! - [`line`]: the bare line in one colour. White ink takes the white version, whose line is
//!   thinner; dark ink the black one.
//! - [`Cauldron::app_mark`]: the logo. Outside the Crew look it stands up on a fake-3D side.
//! - [`Cauldron::plain_mark`]: the line, quiet, above the new stream's box.

use super::*;

const INK: &str = "brand/bunny-plain.svg";
const NIGHT: &str = "brand/bunny-night.svg";
const BELLY: &str = "brand/bunny-belly.svg";

/// The bunny's line, `size` square.
pub(super) fn line(size: f32, ink: Hsla) -> Svg {
    svg().path(if ink.l > 0.5 { NIGHT } else { INK }).size(px(size)).flex_none().text_color(ink)
}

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
        if self.crew.on {
            return div().flex_none().size(px(size)).child(line(size, c(pal.fg)));
        }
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
        div().relative().flex_none().size(px(size)).child(line(size, c(ink)))
    }
}
