//! Which transcript rows to build. A row costs about a millisecond to lay out, so only the rows
//! near the view are; the others are boxes of the height they measured, or of a guess until then.
//!
//! A guess that turns out wrong must not move what is being read. So a row above the view is first
//! laid out off screen (`measure`), and the scroll moves by the difference in the frame that uses
//! its real height; only then can it scroll into view.

use super::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// Space between rows, as `thread_view` sets it.
pub(super) const GAP: f32 = 12.;
/// Rows laid out off screen per frame.
const PER_FRAME: usize = 4;
/// Built past the view's edges.
const MARGIN: f32 = 200.;

/// What to do with one row this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Place {
    Build,
    /// A box this tall.
    Box(f32),
    /// A box this tall now, and the row laid out off screen for its real height.
    Measure(f32),
}

#[derive(Default)]
pub(super) struct Rows {
    thread: String,
    /// Each row's height and the width it was measured at. At another width it is a good guess.
    known: HashMap<String, (i32, f32)>,
    /// The rows built last frame, by index, and the width they were built at.
    built: Vec<(usize, String)>,
    width: i32,
    /// Heights measured off screen since the last frame, with the box each row had: (id, was, is).
    fresh: Vec<(String, f32, f32)>,
}

impl Rows {
    /// Plans a frame: `rows` are (id, guessed height, always build it). `to_end` when the frame
    /// scrolls to the newest row. Gives each row's place, and how far to move the scroll so that
    /// what is in view stays where it is.
    pub(super) fn plan(&mut self, thread: &str, width: i32, top: f32, view: f32, to_end: bool, rows: &[(&str, f32, bool)], height_of: impl Fn(usize) -> Option<f32>) -> (Vec<Place>, f32) {
        if self.thread != thread {
            *self = Rows { thread: thread.to_string(), ..Rows::default() };
        }
        for (i, id) in std::mem::take(&mut self.built) {
            if let Some(h) = height_of(i).filter(|h| *h > 0.) {
                self.known.insert(id, (self.width, h));
            }
        }
        let fresh: HashMap<String, (f32, f32)> = std::mem::take(&mut self.fresh).into_iter().map(|(id, was, is)| (id, (was, is))).collect();
        let mut moved = 0.;
        // Where each row starts, as it was drawn last frame, for the rows measured since.
        let mut y = 0.;
        for (id, guess, _) in rows {
            let now = self.known.get(*id).map_or(*guess, |k| k.1);
            let was = fresh.get(*id).map_or(now, |f| f.0);
            if was != now && !to_end && y + was <= top {
                moved += now - was;
            }
            y += was + GAP;
        }
        self.width = width;
        let heights: Vec<(f32, bool)> = rows.iter().map(|(id, guess, _)| self.known.get(*id).map_or((*guess, false), |k| (k.1, k.0 == width))).collect();
        let total = heights.iter().map(|h| h.0 + GAP).sum::<f32>() - GAP;
        let top = if to_end { total - view } else { (top + moved).min(total - view) }.max(0.);
        // Scrolling to the end settles after layout, so no row there can move the view; guesses may
        // be too tall, so more of them are built.
        let above = if to_end { view.max(MARGIN) } else { MARGIN };
        let mut out = Vec::with_capacity(rows.len());
        let mut y = 0.;
        for ((_, _, always), (h, exact)) in rows.iter().zip(&heights) {
            let end = y + h;
            out.push(if *always || (end >= top - above && y <= top + view + MARGIN && (*exact || to_end || end > top)) {
                Place::Build
            } else if !exact && end <= top && end > top - view * 1.5 {
                Place::Measure(*h)
            } else {
                Place::Box(*h)
            });
            y = end + GAP;
        }
        // The nearest to the view first; the rest wait for the next frames.
        for p in out.iter_mut().rev().filter(|p| matches!(p, Place::Measure(_))).skip(PER_FRAME) {
            if let Place::Measure(h) = *p {
                *p = Place::Box(h);
            }
        }
        self.built = out.iter().enumerate().filter(|(_, p)| **p == Place::Build).map(|(i, _)| (i, rows[i].0.to_string())).collect();
        (out, moved)
    }

    fn measured(&mut self, id: String, was: f32, is: f32) {
        self.known.insert(id.clone(), (self.width, is));
        self.fresh.push((id, was, is));
    }
}

/// A row's height before it was ever laid out.
pub(super) fn guess(mine: bool, text: &str, width: f32) -> f32 {
    let per_line = (width / 7.5).max(20.);
    let lines: f32 = text.lines().map(|l| (l.len() as f32 / per_line).ceil().max(1.)).sum();
    lines.max(1.) * 22. + if mine { 16. } else { 70. }
}

/// Lays rows (id, the box each has now, the row) out off screen at `width` and records what they
/// measure; the next frame uses it. Draws nothing.
pub(super) fn measure(rows: Vec<(String, f32, AnyElement)>, width: f32, into: Rc<RefCell<Rows>>) -> impl IntoElement {
    canvas(
        move |_, window, cx| {
            for (id, was, el) in rows {
                let mut el = div().w(px(width)).flex().flex_col().child(el).into_any_element();
                let is = el.layout_as_root(size(AvailableSpace::Definite(px(width)), AvailableSpace::MinContent), window, cx).height;
                into.borrow_mut().measured(id, was, f32::from(is));
            }
        },
        |_, _, window, _| window.request_animation_frame(),
    )
    .absolute()
    .size_0()
}

#[cfg(test)]
mod tests {
    use super::{Place, Rows, GAP};

    /// Rows above the view that turn out taller than guessed push the text being read down the
    /// screen unless the scroll moves with them, once.
    #[test]
    fn measuring_rows_above_the_view_moves_the_scroll_by_what_they_gained() {
        let ids: Vec<String> = (0..100).map(|i| format!("m{i}")).collect();
        let rows: Vec<(&str, f32, bool)> = ids.iter().map(|id| (id.as_str(), 100., false)).collect();
        let mut r = Rows::default();
        let top = 50. * (100. + GAP);
        let (places, moved) = r.plan("t", 700, top, 600., false, &rows, |_| None);
        assert_eq!(moved, 0.);
        let waiting: Vec<usize> = (0..100).filter(|&i| matches!(places[i], Place::Measure(_))).collect();
        assert!(!waiting.is_empty() && waiting.iter().all(|&i| i < 50), "laid out off screen, above the view: {waiting:?}");
        assert!((0..50).all(|i| places[i] != Place::Build), "none of unknown height is built above the view");
        assert!((50..55).all(|i| places[i] == Place::Build), "the view itself is");
        for &i in &waiting {
            r.measured(ids[i].clone(), 100., 130.);
        }
        let (_, moved) = r.plan("t", 700, top, 600., false, &rows, |_| None);
        assert_eq!(moved, 30. * waiting.len() as f32);
        let (_, moved) = r.plan("t", 700, top + moved, 600., false, &rows, |_| None);
        assert_eq!(moved, 0., "counted once");
    }
}
