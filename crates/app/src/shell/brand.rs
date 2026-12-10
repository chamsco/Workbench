//! The pufferfish (Charles, 10 Dec 2026): Cauldron's mark, in place of the name. The SVGs are
//! built by `tools/brand/build.py` from Charles's drawing into `assets/brand/`, and drawn with
//! `svg()` so they stay sharp at any size: the ink (one even-odd path whose holes are the belly,
//! eyes and spots) over the belly layer.
//!
//! - [`Cauldron::app_mark`]: the app icon's tile, small, in the sidebar's top-left, standing up
//!   off the frame with a fake-3D ledge under it (after Capy's and Hoplite's marks).
//! - [`Cauldron::plain_mark`]: the ink alone, in one colour, above the new stream's chat box.

use super::*;

const INK: &str = "brand/pufferfish-plain.svg";
const BELLY: &str = "brand/pufferfish-belly.svg";

/// The tile's corner radius at `size` (420 of 1792 in the drawing).
fn tile_r(size: f32) -> f32 {
    size * 420.0 / 1792.0
}

fn layer(path: &'static str, size: f32, color: Hsla) -> Svg {
    svg().path(path).absolute().left_0().top_0().size(px(size)).text_color(color)
}

impl Cauldron {
    /// The pufferfish tile at `size`, raised: a darker lavender ledge under it reads as the tile's
    /// side, a soft shadow under that sets it on the frame, and a thin light along its top edge
    /// rounds the face.
    pub(super) fn app_mark(&self, size: f32, pal: &'static Palette) -> Div {
        let dark = pal.panel.0 < 0x80;
        let r = tile_r(size);
        let depth = (size / 11.0).round().max(1.0);
        let ledge = div()
            .absolute()
            .left_0()
            .top(px(depth))
            .size(px(size))
            .rounded(px(r))
            .bg(rgb(0x8d6cc9))
            .shadow(vec![BoxShadow { color: hsla(0., 0., 0., if dark { 0.55 } else { 0.22 }), offset: point(px(0.), px(depth + 1.0)), blur_radius: px(depth * 2.5), spread_radius: px(0.), inset: false }]);
        // Charles's gradient: cream at the top left to lavender at the bottom right.
        let fish = size * 0.86;
        let at = (size - fish) / 2.0;
        let face = div()
            .absolute()
            .left_0()
            .top_0()
            .size(px(size))
            .rounded(px(r))
            .bg(linear_gradient(135., linear_color_stop(rgb(0xfffff6), 0.), linear_color_stop(rgb(0xc4a2f8), 1.)))
            .shadow(vec![
                BoxShadow { color: hsla(0., 0., 1., 0.8), offset: point(px(0.), px(1.)), blur_radius: px(0.5), spread_radius: px(0.), inset: true },
                BoxShadow { color: hsla(270. / 360., 0.5, 0.3, 0.2), offset: point(px(0.), px(-1.)), blur_radius: px(1.), spread_radius: px(0.), inset: true },
            ])
            .child(div().absolute().left(px(at)).top(px(at)).size(px(fish)).child(layer(BELLY, fish, rgb(0xfdf8f5).into())).child(layer(INK, fish, rgb(0x070707).into())));
        div().relative().flex_none().w(px(size)).h(px(size + depth)).child(ledge).child(face)
    }

    /// The pufferfish in one flat colour, `size` wide.
    pub(super) fn plain_mark(&self, size: f32, ink: Rgb) -> Div {
        div().relative().flex_none().size(px(size)).child(layer(INK, size, c(ink)))
    }
}
