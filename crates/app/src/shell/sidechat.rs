//! A second chat docked in the card beside the open one (Charles, 27 Dec: "le sidechat / split chat,
//! left & bottom"): at the left, under it, or at the right, with a line between them to drag. It is
//! a chat like any other: a side question asked off the open one, or one of your chats brought next
//! to it. It shows the words and takes a reply; what needs the full card (its files, an approval)
//! is one press away with "swap", which trades the two places.

use super::crew::{art, Face};
use super::crewside::{said, Now, BLUE};
use super::pagekit::pixel;
use super::*;
use backspace_core::chat::{Role, Status, Thread};
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::prelude::FluentBuilder;

/// The line between the two, and the least each keeps.
const GAP: f32 = 9.0;
const LEAST_W: f32 = 270.0;
const LEAST_H: f32 = 170.0;
/// The newest messages it draws; the rest are in the chat itself.
const SHOWN: usize = 40;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) enum Place {
    #[default]
    Left,
    Bottom,
    Right,
}

const PLACES: [(Place, &str, &str, &str); 3] = [(Place::Left, "left", "panel-left", "Dock it left"), (Place::Bottom, "bottom", "panel-bottom", "Dock it below"), (Place::Right, "right", "panel-right", "Dock it right")];

#[derive(Default)]
pub(crate) struct Dock {
    pub(super) open: bool,
    /// The chat in it. None: it asks which one, or for a question.
    pub(super) id: Option<String>,
    thread: Option<Thread>,
    at: Place,
    /// Its share of the card.
    part: f32,
    drag: bool,
    /// The card's inside, as last drawn.
    area: std::cell::Cell<Option<Rect>>,
    input: Option<(Entity<TextareaState>, Subscription)>,
    scroll: ScrollHandle,
    seen: std::cell::Cell<(usize, usize)>,
    error: Option<String>,
}

/// The card's inside cut in two: the open chat's part, and the docked one's.
fn cut(area: Rect, at: Place, part: f32) -> (Rect, Rect) {
    let size = |all: f32, least: f32| (all * part).min(all - GAP - least).max(least.min((all - GAP) / 2.0)).round();
    match at {
        Place::Bottom => {
            let h = size(area.h, LEAST_H);
            (Rect::new(area.x, area.y, area.w, area.h - h - GAP), Rect::new(area.x, area.y + area.h - h, area.w, h))
        }
        _ => {
            let w = size(area.w, LEAST_W);
            let rest = area.w - w - GAP;
            if at == Place::Left {
                (Rect::new(area.x + w + GAP, area.y, rest, area.h), Rect::new(area.x, area.y, w, area.h))
            } else {
                (Rect::new(area.x, area.y, rest, area.h), Rect::new(area.x + rest + GAP, area.y, w, area.h))
            }
        }
    }
}

impl Cauldron {
    fn dock_on(&self) -> bool {
        self.crew.on && self.crew.dock.open && self.open.is_some() && self.settings.is_none() && !self.paged() && self.familiar.is_none()
    }

    /// Where the open chat goes, and the docked one when there is one.
    pub(super) fn dock_cut(&self, area: Rect) -> (Rect, Option<Rect>) {
        if !self.dock_on() {
            return (area, None);
        }
        self.crew.dock.area.set(Some(area));
        let (main, dock) = cut(area, self.crew.dock.at, self.crew.dock.part);
        (main, Some(dock))
    }

    /// Opens chat `id` beside the open one, or the place to pick one.
    pub(super) fn dock_open(&mut self, id: Option<String>, at: Option<Place>, window: &mut Window, cx: &mut Context<Self>) {
        let p = Prefs::load();
        let d = &mut self.crew.dock;
        if d.part == 0.0 {
            d.at = PLACES.iter().find(|x| x.1 == p.dock_at).map_or(Place::Left, |x| x.0);
            d.part = p.dock_part.filter(|v| (0.1..0.9).contains(v)).unwrap_or(0.4);
        }
        d.open = true;
        d.id = id.filter(|i| self.open.as_ref() != Some(i));
        d.error = None;
        if let Some(at) = at {
            self.dock_move(at);
        }
        self.dock_input(window, cx).read(cx).focus_handle(cx).focus(window, cx);
        self.dock_refresh();
        cx.notify();
    }

    fn dock_move(&mut self, at: Place) {
        self.crew.dock.at = at;
        self.dock_keep();
    }

    fn dock_keep(&self) {
        let mut p = Prefs::load();
        p.dock_at = PLACES.iter().find(|x| x.0 == self.crew.dock.at).map_or("left", |x| x.1).into();
        p.dock_part = Some(self.crew.dock.part);
        p.save();
    }

    fn dock_input(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<TextareaState> {
        if let Some((st, _)) = &self.crew.dock.input {
            return st.clone();
        }
        let st = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 5).submit_on_enter(true).placeholder("Write here"));
        let sub = cx.subscribe_in(&st, window, |this, _, ev: &InputEvent, window, cx| match ev {
            InputEvent::PressEnter { shift: false, .. } => this.dock_send(window, cx),
            InputEvent::Change => cx.notify(),
            _ => {}
        });
        self.crew.dock.input = Some((st.clone(), sub));
        st
    }

    /// Re-reads the docked chat. What it says while it shows is read.
    pub(super) fn dock_refresh(&mut self) {
        // The same chat cannot stand in both places.
        if self.crew.dock.id.is_some() && self.crew.dock.id == self.open {
            self.crew.dock.id = None;
        }
        let on = self.dock_on();
        let Some((_, chats)) = &self.core else { return };
        let d = &mut self.crew.dock;
        d.thread = d.id.as_ref().filter(|_| on).and_then(|id| chats.peek(id));
        if let Some(t) = &d.thread {
            if matches!(&self.threads, Threads::Ready(v) if v.iter().any(|i| i.id == t.id && i.unread)) {
                chats.mark_read(&t.id);
            }
        }
    }

    /// Sends what is written: to the docked chat, or as a side question off the open one.
    fn dock_send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some((_, chats)), Some((st, _)), Some(open)) = (self.core.as_ref(), self.crew.dock.input.as_ref(), self.open.clone()) else { return };
        let (chats, st) = (chats.clone(), st.clone());
        let q = st.read(cx).value().trim().to_string();
        if q.is_empty() {
            return;
        }
        let id = match &self.crew.dock.id {
            Some(id) => Ok(id.clone()),
            None => chats.side(&open, &q, self.side_ctx).map(|t| t.id),
        };
        match id.and_then(|id| chats.send(&id, &q, Vec::new(), None, self.mode_ctx()).map(|_| id)) {
            Ok(id) => {
                (self.crew.dock.id, self.crew.dock.error) = (Some(id), None);
                st.update(cx, |s, cx| s.set_value("", window, cx));
                self.refresh();
            }
            Err(e) => self.crew.dock.error = Some(e.to_string()),
        }
        cx.notify();
    }

    /// The two trade places.
    fn dock_swap(&mut self, cx: &mut Context<Self>) {
        let (Some(id), Some(was)) = (self.crew.dock.id.take(), self.open.clone()) else { return };
        self.open_thread(id);
        self.crew.dock.id = Some(was);
        self.dock_refresh();
        cx.notify();
    }

    /// While the line is held the pointer moves it. True when it was.
    pub(super) fn dock_drag(&mut self, ev: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        if !self.crew.dock.drag {
            return false;
        }
        if ev.pressed_button != Some(MouseButton::Left) {
            self.dock_drop();
        } else if let Some(a) = self.crew.dock.area.get() {
            let (x, y) = (f32::from(ev.position.x), f32::from(ev.position.y));
            let part = match self.crew.dock.at {
                Place::Left => (x - a.x) / a.w,
                Place::Right => (a.x + a.w - x) / a.w,
                Place::Bottom => (a.y + a.h - y) / a.h,
            };
            self.crew.dock.part = part.clamp(0.15, 0.8);
        }
        cx.notify();
        true
    }

    pub(super) fn dock_drop(&mut self) {
        if std::mem::take(&mut self.crew.dock.drag) {
            self.dock_keep();
        }
    }

    /// The card's inside with the docked chat in it. `main` and `dock` are in window coordinates.
    #[inline(never)]
    pub(super) fn dock_stage(&self, area: Rect, main: Rect, dock: Rect, inside: AnyElement, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let local = |r: Rect| Rect::new(r.x - area.x, r.y - area.y, r.w, r.h);
        let down = self.crew.dock.at == Place::Bottom;
        let line = match self.crew.dock.at {
            Place::Left => Rect::new(dock.right(), area.y, GAP, area.h),
            Place::Right => Rect::new(main.right(), area.y, GAP, area.h),
            Place::Bottom => Rect::new(area.x, main.bottom(), area.w, GAP),
        };
        let held = self.crew.dock.drag;
        let mark = ca(pal.fg, if held { 0.3 } else { 0.08 });
        let bar = abs(local(line))
            .id("dock-line")
            .group("dock-line")
            .flex()
            .items_center()
            .justify_center()
            .occlude()
            .when(down, |d| d.cursor_row_resize().child(div().w_full().h(px(1.)).bg(mark).group_hover("dock-line", |s| s.bg(ca(pal.fg, 0.3)))))
            .when(!down, |d| d.cursor_col_resize().child(div().h_full().w(px(1.)).bg(mark).group_hover("dock-line", |s| s.bg(ca(pal.fg, 0.3)))))
            .aria_label("Resize the side chat")
            .on_mouse_down(MouseButton::Left, cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                if ev.click_count >= 2 {
                    this.crew.dock.part = 0.4;
                    this.dock_keep();
                } else {
                    this.crew.dock.drag = true;
                }
                cx.stop_propagation();
                cx.notify();
            }));
        div()
            .relative()
            .size_full()
            .child(abs(local(main)).child(inside))
            .child(abs(local(dock)).id("dock").child(self.dock_chat(dock, pal, cx)).test_support())
            .child(bar.test_support())
            .into_any_element()
    }

    #[inline(never)]
    fn dock_chat(&self, r: Rect, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let (fg, fg2, fg3) = (c(pal.fg), c(pal.fg2), c(pal.fg3));
        let now = backspace_core::chat::now_ms();
        let d = &self.crew.dock;
        let bunnies = self.bunnies();
        let coat = |t: &ThreadInfo| bunnies.iter().find(|k| k.chats.iter().any(|x| x.id == t.id)).map_or(0, |k| k.coat);
        let info = match (&self.threads, &d.id) {
            (Threads::Ready(v), Some(id)) => v.iter().find(|t| &t.id == id),
            _ => None,
        };
        let busy = info.is_some_and(|t| t.busy);
        let tool = |id: &'static str, icon: &'static str, label: &'static str| super::crew::round(id, icon, label, pal);
        let mut head = div().h(px(40.)).flex_none().px(px(12.)).flex().items_center().gap(px(8.));
        head = match info {
            Some(t) => head
                .child(img(art(coat(t), if busy { Face::Work } else { Face::Calm }, true)).size(px(22.)).flex_none().rounded(px(6.)))
                .child(div().id("dock-title").flex_1().min_w_0().truncate().text_size(px(13.)).font_weight(FontWeight::MEDIUM).text_color(fg).aria_label(t.title.clone()).child(t.title.clone()).test_support())
                .child(tool("dock-swap", "arrow-left-right", "Trade places with the open chat").on_click(cx.listener(|this, _, _, cx| this.dock_swap(cx))).test_support())
                .child(tool("dock-pick", "chevrons-up-down", "Another chat").on_click(cx.listener(|this, _, _, cx| {
                    this.crew.dock.id = None;
                    this.dock_refresh();
                    cx.notify();
                })).test_support()),
            None => head.child(pixel(13.).flex_1().text_color(fg2).child("SIDE CHAT")),
        };
        for (i, (at, _, icon, label)) in PLACES.into_iter().enumerate() {
            if at != d.at {
                head = head.child(super::crew::round(("dock-at", i), icon, label, pal).on_click(cx.listener(move |this, _, _, cx| {
                    this.dock_move(at);
                    cx.notify();
                })).test_support());
            }
        }
        head = head.child(tool("dock-close", "x", "Close the side chat").on_click(cx.listener(|this, _, _, cx| {
            this.crew.dock.open = false;
            this.dock_refresh();
            cx.notify();
        })).test_support());

        let mut body = div().id("dock-body").flex_1().min_h_0().overflow_y_scroll().px(px(16.)).pb(px(8.)).flex().flex_col();
        match (&d.thread, info) {
            (Some(t), Some(info)) => {
                body = body.track_scroll(&d.scroll).gap(px(12.));
                let words = t.messages.last().map_or(0, |m| m.text.len());
                let end = -d.scroll.offset().y >= d.scroll.max_offset().y - px(40.);
                let was = d.seen.replace((t.messages.len(), words));
                if was.0 != t.messages.len() || (was.1 != words && end) {
                    d.scroll.scroll_to_bottom();
                }
                let skip = t.messages.len().saturating_sub(SHOWN);
                if skip > 0 {
                    body = body.child(div().text_center().text_size(px(12.)).text_color(fg3).child(format!("{skip} earlier messages are in the chat itself.")));
                }
                for m in &t.messages[skip..] {
                    if m.role == Role::User {
                        body = body.child(div().flex().justify_end().child(div().max_w(relative(0.86)).px(px(12.)).py(px(8.)).rounded(px(14.)).bg(ca(pal.fg, 0.08)).text_size(px(13.)).line_height(px(19.)).text_color(fg).child(super::plan::strip(&m.text))));
                        continue;
                    }
                    let steps = m.acts.len();
                    if steps > 0 {
                        body = body.child(div().text_size(px(12.)).text_color(fg3).child(if steps == 1 { "1 step".to_string() } else { format!("{steps} steps") }));
                    }
                    let text = super::ledger::directives_out(&m.text);
                    if !text.trim().is_empty() {
                        body = body.child(self.md_sized(&text, &format!("dock-{}", m.id), None, (13., 20.), pal, cx));
                    }
                    if m.status == Status::Error {
                        body = body.child(div().text_size(px(12.5)).line_height(px(18.)).text_color(c(pal.bad)).child(m.error.clone().unwrap_or_else(|| "It stopped with an error.".into())));
                    }
                }
                let state = Now::of(info, now);
                if busy {
                    body = body.child(div().id("dock-doing").flex().items_center().gap(px(8.)).text_size(px(12.5)).text_color(said(BLUE, pal)).child(div().size(px(7.)).rounded_full().bg(said(BLUE, pal))).child(div().min_w_0().truncate().child(self.crew.doing.get(&info.id).cloned().unwrap_or_else(|| "Working".into()))));
                }
                if state == Some(Now::Asks) && busy {
                    body = body.child(super::pagekit::action("dock-answer", "arrow-left-right", "It asks something: answer it in the main card", false, pal).on_click(cx.listener(|this, _, _, cx| this.dock_swap(cx))).test_support());
                }
                // Asked off the open chat, its answer can go back there.
                if t.side_of.is_some() && t.side_of == self.side_root && !busy && t.messages.last().is_some_and(|m| m.role != Role::User && m.status == Status::Done) {
                    let id = t.id.clone();
                    body = body.child(div().flex().child(super::pagekit::action("dock-back", "corner-up-left", "Give this answer to the open chat", false, pal).on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(Err(e)) = this.core.as_ref().map(|(_, ch)| ch.send_back(&id, this.mode_ctx())) {
                            this.crew.dock.error = Some(e.to_string());
                        }
                        cx.notify();
                    })).test_support()));
                }
            }
            _ => {
                let tall = r.h > 330.0;
                let mut col = div().w_full().max_w(px(440.)).mx_auto().flex().flex_col().pt(px(if tall { 18. } else { 2. }));
                if tall {
                    col = col.child(div().h(px(84.)).flex().justify_center().overflow_hidden().child(img(art(self.bunny_now().map_or(0, |k| k.coat), Face::Curious, false)).size(px(104.)))).child(div().h(px(1.)).bg(linear_gradient(90., linear_color_stop(ca(pal.fg, 0.02), 0.), linear_color_stop(ca(pal.fg, 0.24), 1.))));
                }
                col = col.child(div().mt(px(12.)).mb(px(14.)).text_center().text_size(px(13.)).line_height(px(19.)).text_color(fg2).child("Ask a side question below: it knows the last reply and the open chat keeps going. Or bring one of your chats here."));
                let mut near: Vec<&ThreadInfo> = match &self.threads {
                    Threads::Ready(v) => v.iter().filter(|t| !t.archived && Some(&t.id) != self.open.as_ref()).collect(),
                    _ => Vec::new(),
                };
                near.sort_by_key(|t| (!t.busy, t.side_of.is_none() || t.side_of != self.side_root, std::cmp::Reverse(t.updated)));
                for (i, t) in near.into_iter().take(6).enumerate() {
                    let id = t.id.clone();
                    col = col.child(
                        div()
                            .id(("dock-near", i))
                            .h(px(34.))
                            .px(px(8.))
                            .flex()
                            .items_center()
                            .gap(px(9.))
                            .rounded(px(10.))
                            .cursor_pointer()
                            .hover(|d| d.bg(ca(pal.fg, 0.05)))
                            .text_size(px(12.5))
                            .aria_label(t.title.clone())
                            .child(img(art(coat(t), Face::Calm, true)).size(px(20.)).flex_none().rounded(px(6.)))
                            .child(div().flex_1().min_w_0().truncate().text_color(fg).child(t.title.clone()))
                            .child(div().flex_none().text_size(px(12.)).text_color(fg3).child(if t.busy { "Working".to_string() } else { super::crew::ago(t.updated, now) }))
                            .on_click(cx.listener(move |this, _, window, cx| this.dock_open(Some(id.clone()), None, window, cx)))
                            .test_support(),
                    );
                }
                body = body.child(col);
            }
        }
        let foot = d.input.as_ref().map(|(st, _)| {
            let ready = !st.read(cx).value().trim().is_empty();
            let stop = d.id.clone().filter(|_| busy);
            div()
                .flex_none()
                .px(px(10.))
                .pb(px(10.))
                .pt(px(4.))
                .children(d.error.clone().map(|e| div().id("dock-error").px(px(6.)).pb(px(6.)).text_size(px(12.)).text_color(c(pal.bad)).child(e)))
                .child(
                    div()
                        .id("dock-box")
                        .flex()
                        .items_end()
                        .gap(px(8.))
                        .pl(px(3.))
                        .pr(px(6.))
                        .py(px(6.))
                        .rounded(px(17.))
                        .border_1()
                        .border_color(ca(pal.fg, 0.1))
                        .bg(ca(pal.fg, 0.04))
                        .child(div().flex_1().min_w_0().py(px(3.)).text_size(px(13.)).text_color(fg).child(Textarea::new(st).appearance(false)))
                        .child(match stop {
                            Some(id) => super::crew::round("dock-stop", "square", "Stop it", pal).bg(ca(pal.fg, 0.1)).on_click(cx.listener(move |this, _, _, cx| {
                                if let Some((_, ch)) = &this.core {
                                    ch.stop(&id);
                                }
                                this.refresh();
                                cx.notify();
                            })).test_support(),
                            None => {
                                let (paper, ink) = super::pagekit::paper(pal);
                                div()
                                    .id("dock-send")
                                    .size(px(28.))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    .bg(if ready { paper } else { ca(pal.fg, 0.07) })
                                    .when(ready, |d| d.cursor_pointer())
                                    .aria_label("Send")
                                    .child(glyph("arrow-up", 14., if ready { ink } else { fg3 }))
                                    .on_click(cx.listener(|this, _, window, cx| this.dock_send(window, cx)))
                                    .test_support()
                            }
                        }),
                )
        });
        div().size_full().flex().flex_col().overflow_hidden().child(head).child(body.test_support()).children(foot).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn the_two_chats_share_the_card_and_neither_closes_up() {
        for area in [Rect::new(10., 20., 1100., 800.), Rect::new(0., 0., 420., 260.)] {
            for (at, ..) in PLACES {
                for part in [0.05, 0.4, 0.95] {
                    let (m, d) = cut(area, at, part);
                    let (all, a, b) = if at == Place::Bottom { (area.h, m.h, d.h) } else { (area.w, m.w, d.w) };
                    assert!((a + b + GAP - all).abs() < 0.01, "{at:?} {part}");
                    assert!(a >= 100.0 && b >= 100.0, "{at:?} {part}: {a} {b}");
                }
            }
        }
    }
}
