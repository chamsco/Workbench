//! The effort slider in the new-stream card (Charles, 9 Dec: "the selector should be full with
//! detail, and the higher you go, the more animated it looks"). After the archived Tauri shell's
//! slider (ui/picker.js, itself after Egoist's mygo effort-slider, MIT): a track that fills with
//! shimmering black-and-white pixels up to a button knob; each level adds density, speed and glow,
//! and Max turns it violet with rays, sparkles and a burst around the knob, all inside the track.

use super::*;
use gpui_kit::prelude::FluentBuilder;
use std::time::Instant;

/// The dropped card's height while it shows the slider.
pub(crate) const EFFORT_H: f32 = 160.0;

/// The track's height and its inset from the panel's sides.
const TRACK_H: f32 = 34.0;

/// Where the slider's motion stands: the level it is easing from, when it started, and when
/// it last reached Max (for the burst). Kept on `Start`.
#[derive(Clone, Copy)]
pub(crate) struct Glide {
    from: f32,
    at: Instant,
    top_at: Option<Instant>,
    born: Instant,
}

impl Default for Glide {
    fn default() -> Self {
        let now = Instant::now();
        Glide { from: f32::NAN, at: now, top_at: None, born: now }
    }
}

/// The level shown now: eased over 450 ms from `from` to `to` (ease-out quart).
fn shown(g: &Glide, to: usize) -> f32 {
    if g.from.is_nan() {
        return to as f32;
    }
    let k = (g.at.elapsed().as_secs_f32() / (0.45 * super::motion::slow())).min(1.0);
    let e = 1.0 - (1.0 - k).powi(4);
    g.from + (to as f32 - g.from) * e
}

fn hash(a: f32, b: f32, c: f32) -> f32 {
    let x = (a * 127.1 + b * 311.7 + c * 74.7).sin() * 43_758.547;
    x - x.floor()
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn twinkle(a: f32, b: f32, s: f32) -> f32 {
    let p = 0.7 + 1.1 * hash(a, b, 3.0);
    let on = 0.35 + 0.4 * hash(a, b, 4.0);
    let k = (s / p + hash(a, b, 5.0)).rem_euclid(1.0);
    if k < on {
        (k / on * std::f32::consts::PI).sin()
    } else {
        0.0
    }
}

/// The knob: a house button as tall as the track (Charles, 9 Dec: "a regular button, top to bottom").
const KNOB_W: f32 = 26.0;

/// Level `level` as a fraction of the way along the knob's run: at the last level the knob sits
/// flush with the track's right end, so Max fills it all.
fn frac(level: f32, n: usize) -> f32 {
    level / (n - 1) as f32
}

/// The knob's centre x on a track `tw` wide, for a knob `kw` wide.
fn knob_x(level: f32, n: usize, tw: f32, kw: f32) -> f32 {
    kw / 2.0 + frac(level, n) * (tw - kw)
}

/// Black and white below Max (Charles, 9 Dec); Max keeps the galaxy's colour.
const GREY: [Rgb; 3] = [Rgb(0x6e, 0x6e, 0x72), Rgb(0xb4, 0xb4, 0xb8), Rgb(0xf4, 0xf4, 0xf5)];
const GAL: [Rgb; 5] = [Rgb(0x67, 0xe8, 0xf9), Rgb(0xa7, 0x8b, 0xfa), Rgb(0xf4, 0x72, 0xb6), Rgb(0xff, 0xff, 0xff), Rgb(0x8b, 0x91, 0xfd)];
const RAYS: [Rgb; 3] = [Rgb(0x5f, 0xb4, 0xbd), Rgb(0x9a, 0x9a, 0xac), Rgb(0xb3, 0xa8, 0xf0)];
const BURST: [Rgb; 5] = [Rgb(0x5b, 0x3c, 0xf0), Rgb(0x67, 0xe8, 0xf9), Rgb(0xff, 0xff, 0xff), Rgb(0xf4, 0x72, 0xb6), Rgb(0xa7, 0x8b, 0xfa)];

/// The track: the fill and its pixels up to the knob, and at Max the galaxy around it. `lvl` is
/// the eased level; `heat` 0..1 is how hard the chosen level is (Auto and Low calm, Max wild).
#[allow(clippy::too_many_arguments)]
fn paint_track(window: &mut Window, b: Bounds<Pixels>, kw: f32, lvl: f32, n: usize, heat: f32, top: f32, burst: Option<f32>, secs: f32) {
    let (x0, y0) = (f32::from(b.left()), f32::from(b.top()));
    let (tw, th) = (f32::from(b.size.width), f32::from(b.size.height));
    let kx = x0 + knob_x(lvl, n, tw, kw);
    let ky = y0 + th / 2.0;
    let q = |x: f32, y: f32, s: f32, col: Rgb, a: f32| fill(Bounds::new(point(px(x), px(y)), size(px(s), px(s))), ca(col, a.clamp(0.0, 1.0)));
    // 1. The fill, grey turning violet at Max, up to the knob's far edge.
    let mix = |a: Rgb, b: Rgb, t: f32| Rgb((a.0 as f32 + (b.0 as f32 - a.0 as f32) * t) as u8, (a.1 as f32 + (b.1 as f32 - a.1 as f32) * t) as u8, (a.2 as f32 + (b.2 as f32 - a.2 as f32) * t) as u8);
    let (l0, l1) = (mix(Rgb(0x26, 0x26, 0x28), Rgb(0x1c, 0x18, 0x46), top), mix(Rgb(0x6a, 0x6a, 0x6e), Rgb(0x3b, 0x2b, 0xb0), top));
    let fw = (kx + kw / 2.0 - x0).max(0.0);
    window.paint_quad(fill(Bounds::new(point(px(x0), px(y0)), size(px(fw), px(th))), linear_gradient(90., linear_color_stop(ca(l0, 0.85), 0.), linear_color_stop(ca(l1, 0.85), 1.))).corner_radii(px(9.)));
    // 2. Pixels: denser, brighter and faster with the level.
    let pitch = 4.0;
    let rows = (th / pitch).floor() as i32;
    let speed = 0.4 + 2.2 * heat;
    let mut c = 0;
    while x0 + c as f32 * pitch < kx - 6.0 {
        let x = x0 + c as f32 * pitch + 1.0;
        let u = (x - x0) / (kx - x0).max(1.0);
        for r in 0..rows {
            if hash(c as f32, r as f32, 0.0) > 0.25 + 0.35 * heat + u * 0.8 {
                continue;
            }
            let bright = 0.12 + 0.88 * smooth(0.3, 0.95, u);
            let sh = 0.5 + 0.5 * ((secs * speed / (0.5 + hash(c as f32, r as f32, 1.0))) * std::f32::consts::TAU + hash(c as f32, r as f32, 2.0) * 6.28).sin();
            let grey = GREY[if u > 0.75 { 2 } else if u > 0.4 { 1 } else { 0 }];
            let col = if top > 0.5 { GAL[(hash(c as f32, r as f32, 7.0) * GAL.len() as f32) as usize % GAL.len()] } else { grey };
            window.paint_quad(q(x, y0 + r as f32 * pitch + 1.0, 3.0, col, bright * (0.45 + 0.55 * sh)));
        }
        c += 1;
    }
    // 3. A halo that breathes from High up.
    if heat > 0.55 {
        let pulse = 0.5 + 0.5 * (secs * (1.5 + 2.0 * heat)).sin();
        let glow = if top > 0.5 { Rgb(0x7c, 0x74, 0xff) } else { Rgb(0xff, 0xff, 0xff) };
        for k in 0..6 {
            let r = 10.0 + k as f32 * 5.0;
            let a = (0.10 - k as f32 * 0.015) * (0.6 + 0.4 * pulse) * (heat - 0.4) * 2.0;
            window.paint_quad(fill(Bounds::new(point(px(kx - r), px(ky - r)), size(px(2. * r), px(2. * r))), ca(glow, a)).corner_radii(px(r)));
        }
    }
    // 4. The galaxy at Max: rays, sparkles, then the burst as it lands.
    if top > 0.0 {
        for i in 0..16 {
            let n = i as f32;
            let ang = n / 16.0 * std::f32::consts::TAU + (hash(n, 0.0, 6.0) - 0.5) * 0.3 + secs * 0.25;
            let len = 10.0 + 26.0 * hash(n, 0.0, 6.0) * hash(n, 0.0, 12.0);
            let lit = 0.4 + 0.6 * twinkle(n, 1.0, secs * 1.6);
            let mut d = 0.0;
            while d < len {
                let a = (1.0 - d / len) * 0.65 * lit * top;
                window.paint_quad(q(kx + ang.cos() * (15.0 + d), ky + ang.sin() * (15.0 + d), 1.3, RAYS[i % 3], a));
                d += 2.0;
            }
        }
        for i in 0..14 {
            let n = i as f32;
            let a = twinkle(n, 99.0, secs * 1.3) * top;
            if a > 0.05 {
                window.paint_quad(q(kx + (hash(n, 2.0, 8.0) - 0.5) * 44.0, ky + (hash(n, 3.0, 8.0) - 0.5) * 30.0, 1.7, if i % 3 == 0 { Rgb(0x7d, 0xd3, 0xfc) } else { Rgb(0xff, 0xff, 0xff) }, a));
            }
        }
        if let Some(bk) = burst.filter(|k| *k < 1.0) {
            let ease = 1.0 - (1.0 - bk).powi(3);
            for i in 0..28 {
                let n = i as f32;
                let ang = n / 28.0 * std::f32::consts::TAU;
                let r = 11.0 + (6.0 + 12.0 * hash(n, 1.0, 9.0)) * ease * 1.6;
                window.paint_quad(q(kx + ang.cos() * r * 1.05 - 1.0, ky + ang.sin() * r * 0.95 - 1.0, 2.0, BURST[i % 5], 1.0 - bk * bk));
            }
        }
    }
}

impl Cauldron {
    /// Sets the effort to level `i` (0 Auto … 4 Max), saves it and starts the glide there.
    pub(super) fn set_effort(&mut self, i: usize, cx: &mut Context<Self>) {
        let now = super::thread::EFFORTS.iter().position(|e| *e == Prefs::load().cli_effort.as_deref()).unwrap_or(0);
        if i == now {
            return;
        }
        let g = &mut self.start.glide;
        g.from = shown(g, now);
        g.at = Instant::now();
        if i == super::thread::EFFORTS.len() - 1 {
            g.top_at = Some(Instant::now());
        }
        let mut p = Prefs::load();
        p.cli_effort = super::thread::EFFORTS[i].map(str::to_string);
        p.save();
        cx.notify();
    }

    /// The slider panel in the dropped card: the level and what it means, the track with the
    /// knob, and the five levels to click under it.
    pub(super) fn effort_panel(&self, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let (fg, fg2, fg3) = (c(pal.fg), c(pal.fg2), c(pal.fg3));
        let help = super::chipmenu::EFFORT_HELP;
        let n = help.len();
        let now = super::thread::EFFORTS.iter().position(|e| *e == Prefs::load().cli_effort.as_deref()).unwrap_or(0);
        let is_top = now == n - 1;
        let track = self.effort_track_el("effort-track", TRACK_H, KNOB_W, self.start.effort_track.clone(), pal, cx);
        let lvl_col = if is_top { c(Rgb::hex(0x8f_d3_ff)) } else { fg };
        let head = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(glyph("gauge", 14., fg3))
            .child(div().text_size(px(13.)).text_color(fg3).child("Effort"))
            .child(div().id("effort-level").text_size(px(13.)).font_weight(FontWeight::MEDIUM).text_color(lvl_col).aria_label(help[now].0).child(help[now].0).test_support())
            .child(div().flex_1())
            .child(div().text_size(px(12.)).text_color(fg3).child(help[now].1));
        let mut stops = div().relative().h(px(22.));
        for (i, (label, what)) in help.iter().enumerate() {
            let on = i == now;
            stops = stops.child(
                div()
                    .id(("effort-opt", i))
                    .absolute()
                    .top_0()
                    .left(relative(frac(i as f32, n)))
                    .ml(px(KNOB_W * (0.5 - frac(i as f32, n)) - 30.))
                    .w(px(60.))
                    .h(px(22.))
                    .flex()
                    .justify_center()
                    .items_center()
                    .rounded(px(radius::TAG))
                    .text_size(px(11.5))
                    .text_color(if on { fg } else { fg3 })
                    .cursor_pointer()
                    .hover(|d| d.text_color(fg2))
                    .aria_label(*label)
                    .aria_selected(on)
                    .aria_description(*what)
                    .child(*label)
                    .on_click(cx.listener(move |this, _, _, cx| this.set_effort(i, cx)))
                    .test_support(),
            );
        }
        div()
            .id("effort-panel")
            .size_full()
            .flex()
            .flex_col()
            .gap(px(12.))
            .px(px(18.))
            .pt(px(16.))
            .pb(px(12.))
            .child(head)
            .child(track)
            .child(stops)
            .when(now == 0, |d| d.child(div().text_size(px(11.5)).text_color(fg3).child("Auto leaves it to the CLI, turn by turn.")))
            .test_support()
            .with_animation("effort-in", super::motion::anim(260.), |d, t| d.opacity(t).mt(px(8. * (1. - t))))
            .into_any_element()
    }

    /// The track itself, `th` tall with a knob `kw` wide: the panel's big one and the picker
    /// footer's compact one share it (Charles, 9 Dec). `cell` holds its bounds for presses.
    pub(super) fn effort_track_el(&self, id: &'static str, th: f32, kw: f32, cell: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>, pal: &'static Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let help = super::chipmenu::EFFORT_HELP;
        let n = help.len();
        let now = super::thread::EFFORTS.iter().position(|e| *e == Prefs::load().cli_effort.as_deref()).unwrap_or(0);
        let g = self.start.glide;
        let lvl = shown(&g, now);
        let is_top = now == n - 1;
        // How hard the chosen level is: Auto sits calm like Low.
        let heat = (now.max(1) - 1) as f32 / (n - 2) as f32;
        let top = if is_top { g.top_at.map_or(1.0, |t| (t.elapsed().as_secs_f32() / 0.16).min(1.0)) } else { 0.0 };
        let burst = g.top_at.filter(|_| is_top).map(|t| t.elapsed().as_secs_f32() / 0.65);
        let secs = g.born.elapsed().as_secs_f32();
        let track_at = cell.clone();
        div()
            .id(id)
            .relative()
            .flex_none()
            .h(px(th))
            .rounded(px(if th > 26. { 9. } else { 7. }))
            .bg(ca(pal.fg, 0.06))
            // Everything the slider draws stays inside it (Charles, 9 Dec).
            .overflow_hidden()
            .cursor_pointer()
            .aria_label("Effort")
            .aria_description(help[now].0)
            .child(
                canvas(
                    move |b, _, _| {
                        track_at.set(Some(b));
                        b
                    },
                    move |b, _, window, _| {
                        paint_track(window, b, kw, lvl, n, heat, top, burst, secs);
                        // Always moving while open: the pixels shimmer, faster with the level.
                        window.request_animation_frame();
                    },
                )
                .absolute()
                .inset_0(),
            )
            // The stops, then the knob riding the eased level.
            .children((0..n).map(|i| {
                let f = frac(i as f32, n);
                div().absolute().top(px(th / 2. - 2.)).left(relative(f)).ml(px(kw * (0.5 - f) - 2.)).size(px(4.)).rounded_full().bg(ca(pal.fg, if i as f32 <= lvl { 0.0 } else { 0.25 }))
            }))
            // The knob: the house button's face and lift, the track's full height, a grip on it.
            .child({
                let f = frac(lvl, n);
                let grip = |d: Div| d.w(px(1.)).h(px(th * 0.36)).rounded_full().bg(ca(pal.fg, 0.35));
                div()
                    .id(SharedString::from(format!("{id}-knob")))
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(relative(f))
                    .ml(px(-kw * f))
                    .w(px(kw))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(3.))
                    .rounded(px(if th > 26. { 8. } else { 6. }))
                    .button_face(pal)
                    .shadow(super::lift(super::Lift::Button, pal))
                    .when(is_top, |d| d.border_1().border_color(ca(Rgb::hex(0xa0_8a_f7), 0.8)))
                    .child(grip(div()))
                    .child(grip(div()))
            })
            .on_mouse_down(MouseButton::Left, {
                let cell = cell.clone();
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.effort_at(&cell, kw, e.position.x, n, cx)
                })
            })
            .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
                if e.pressed_button == Some(MouseButton::Left) {
                    this.effort_at(&cell, kw, e.position.x, n, cx);
                }
            }))
            .test_support()
    }

    /// A press or drag at window x on the track: the nearest level.
    fn effort_at(&mut self, cell: &std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>, kw: f32, x: Pixels, n: usize, cx: &mut Context<Self>) {
        let Some(b) = cell.get() else { return };
        let run = (f32::from(b.size.width) - kw).max(1.0);
        let u = (f32::from(x) - f32::from(b.left()) - kw / 2.0) / run;
        let i = (u * (n - 1) as f32).round().clamp(0.0, (n - 1) as f32) as usize;
        self.set_effort(i, cx);
    }
}
