//! The Crew look's folded sidebar (Charles, 27 Dec: "with a collapse sidebar"): the same sidebar with
//! the words taken out. The toolbar stands on end; each bunny keeps its face and its state; the open
//! one's chats are dots under it, the open chat a bar. Resting on a bunny brings its words back, as a
//! card beside the rail.

use super::crew::{ago, art, leaf, nav_mark, round, Bunny, CHIEF, NAV, PIXEL, RAIL};
use super::crewside::{resting, Now};
use super::*;
use gpui_kit::prelude::FluentBuilder;
use std::time::Instant;

/// A bunny's face on the rail.
const FACE: f32 = 40.0;
/// Chats shown as dots, and in the card.
const DOTS: usize = 5;
const CELL: f32 = 32.0;

impl Cauldron {
    #[inline(never)]
    pub(super) fn crew_rail(&self, mac: bool, now: Instant, still: bool, pal: &'static Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let rule = || div().w(px(22.)).h(px(1.)).flex_none().my(px(9.)).bg(ca(pal.fg, 0.1));
        let btn = |id: &'static str, icon: &'static str, label: &'static str| round(id, icon, label, pal).size(px(30.));
        let col = div()
            .w(px(RAIL))
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .pt(px(if mac { 78. } else { 44. }))
            .pb(px(9.))
            .child(self.crew_rail_nav(now, still, pal, window, cx))
            .child(rule())
            .child(self.tipped("rail-search", btn("rail-search", "search", "Search chats"), "Search chats", Side::Right, pal, cx).on_click(cx.listener(|this, _, window, cx| this.open_spotlight(window, cx))).test_support())
            .child(self.tipped("rail-chat", btn("rail-chat", "message-square-plus", "New chat"), "New chat", Side::Right, pal, cx).on_click(cx.listener(|this, _, window, cx| {
                this.section = 0;
                this.settings = None;
                this.new_thread(window, cx);
            })).test_support())
            .child(rule())
            .child(self.crew_rail_list(pal, cx))
            .children(self.update_mark(pal, cx))
            .child(self.usage_button(pal, cx).test_support())
            .child(self.tipped("rail-settings", btn("rail-settings", "settings", "Settings"), "Settings", Side::Right, pal, cx).on_click(cx.listener(|this, _, _, cx| {
                // Settings' own list is the sidebar's, so the sidebar opens with it.
                this.usage_page = false;
                this.section_page = false;
                this.settings = Some(0);
                if this.sidebar_w < metric::SIDEBAR_MIN_W {
                    this.sidebar_w = super::crew::SIDE_W;
                }
                this.sidebar_open = true;
                cx.notify();
            })).test_support());
        col.into_any_element()
    }

    /// The toolbar on end: the white pill slides down the icons.
    fn crew_rail_nav(&self, now: Instant, still: bool, pal: &'static Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        const MS: u64 = 260;
        let sel = self.nav_at();
        let (from, since) = self.crew.rail_from(sel);
        let k = crate::motion::ease_between(0.0, 1.0, since.filter(|_| !still), now, MS);
        if k < 1.0 {
            window.request_animation_frame();
        }
        let y = (from as f32 + (sel as f32 - from as f32) * k) * CELL;
        let dark = pal.panel.0 < 0x80;
        let (paper, ink) = if dark { (Rgb::hex(0xf6f6f7), Rgb::hex(0x0b0b0b)) } else { (Rgb::hex(0x1c1c1f), Rgb::hex(0xffffff)) };
        let mut nav = div()
            .id("crew-rail-nav")
            .relative()
            .flex_none()
            .w(px(CELL + 4.0))
            .h(px(CELL * NAV.len() as f32 + 4.0))
            .rounded_full()
            .bg(ca(pal.fg, 0.05))
            .border_1()
            .border_color(ca(pal.fg, 0.03))
            .child(div().absolute().left(px(1.)).top(px(1.0 + y)).size(px(CELL)).rounded_full().bg(c(paper)));
        for (i, (icon, label)) in NAV.into_iter().enumerate() {
            // The mark turns to ink once the pill is over it.
            let over = (y / CELL - i as f32).abs() < 0.5;
            let col = if over { c(ink) } else { c(pal.fg3) };
            let b = div()
                .id(("rail-nav", i))
                .size(px(CELL))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .when(!over, |d| d.hover(|d| d.bg(ca(pal.fg, 0.09))))
                .aria_label(label)
                .aria_selected(i == sel)
                .child(nav_mark(icon, if icon.is_empty() && !over { c(pal.fg) } else { col }));
            nav = nav.child(div().absolute().left(px(1.)).top(px(1.0 + CELL * i as f32)).child(self.tipped(("rail-nav", i), b, label, Side::Right, pal, cx).on_click(cx.listener(move |this, _, _, cx| this.nav_go(i, cx))).test_support()));
        }
        nav.into_any_element()
    }

    /// The bunnies' faces, the chief first and those at rest last. The open
    /// one's threads are dots under its face.
    #[inline(never)]
    fn crew_rail_list(&self, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let now = backspace_core::chat::now_ms();
        let hiring = self.crew_hiring();
        let here = self.bunny_now().map(|k| k.key).filter(|_| !hiring);
        let mut list = div().id("crew-rail-list").w_full().flex_1().min_h_0().overflow_y_scroll().flex().flex_col().items_center().gap(px(7.)).pt(px(2.)).pb(px(8.));
        let mut all: Vec<_> = self.bunnies().into_iter().enumerate().collect();
        let rests = |k: &Bunny| resting(k, here.as_deref() == Some(k.key.as_str()), now);
        all.sort_by_key(|(_, k)| rests(k));
        for (i, k) in all {
            let rest = rests(&k);
            let on = here.as_deref() == Some(k.key.as_str());
            let (face, _) = self.crew_mood(i, &k, on, 8., now);
            // The most pressing of its chats, as a plain dot: marks on every face were noise.
            let state = k.chats.iter().filter_map(|t| Now::of(t, now)).min();
            let asks = k.chats.iter().find(|t| Now::of(t, now) == Some(Now::Asks)).map(|t| t.id.clone());
            // It opens where you are waited for, else on its main thread.
            let first = asks.clone().or_else(|| Self::main_first(&k.chats).first().map(|t| t.id.clone()));
            let (key, over, folder, waits) = (k.key.clone(), format!("rail:{}", k.key), k.folder.clone(), asks.is_some());
            let asks = asks.filter(|_| !on);
            let shown = self.crew.peek.as_deref() == Some(over.as_str());
            let face = div()
                    .id(("rail-bunny", i))
                    .relative()
                    .size(px(FACE))
                    .flex_none()
                    .cursor_pointer()
                    .aria_label(k.name.clone())
                    .aria_selected(on)
                    // Only the picture hops, so the pointer stays on the button.
                    .child(self.hop(
                        ("rail", i),
                        waits,
                        div()
                            .relative()
                            .size_full()
                            .child(
                                div()
                                    .size_full()
                                    .overflow_hidden()
                                    .rounded(px(12.))
                                    .border_1()
                                    .border_color(ca(pal.fg, if on { 0.6 } else { 0.07 }))
                                    .bg(ca(pal.fg, if on { 0.1 } else { 0.03 }))
                                    .hover(|d| d.border_color(ca(pal.fg, 0.24)))
                                    .child(img(art(k.coat, face, true)).size(px(FACE - 2.0))),
                            )
                            // Its ring is the frame's colour, so the dot is cut out of the face.
                            .children(state.map(|s| div().absolute().right(px(-4.)).top(px(-4.)).size(px(14.)).rounded_full().border_2().border_color(c(pal.frame)).bg(s.tone()))),
                        cx,
                    ))
                    .on_hover(cx.listener(move |this, h: &bool, window, cx| match &asks {
                        // A question is answered right there.
                        Some(id) => this.ask_hover(id.clone(), *h, window, cx),
                        None => this.crew_peek(h.then(|| over.clone()), cx),
                    }))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.crew_go(key.clone(), first.clone(), folder.clone(), window, cx);
                    }))
                    .when(shown, |d| d.child(self.crew_card(&k, format!("rail:{}", k.key), now, pal, cx)))
                    .test_support();
            list = list.child(div().flex_none().when(rest, |d| d.opacity(0.4).hover(|d| d.opacity(1.))).child(face));
            if k.key == CHIEF {
                list = list.child(div().w(px(22.)).h(px(1.)).flex_none().my(px(3.)).bg(ca(pal.fg, 0.1)));
            }
            if !on || k.chats.len() < 2 {
                continue;
            }
            // The open bunny's chats, the main one first. More than fit are in its card.
            let mut dots = div().w(px(FACE)).flex_none().flex().flex_col();
            for (j, t) in Self::main_first(&k.chats).into_iter().take(DOTS).enumerate() {
                let open = self.open.as_deref() == Some(t.id.as_str());
                let tone = if open { ca(pal.fg, 0.95) } else if t.unread { c(Rgb::hex(0xff6b6b)) } else if t.busy { c(Rgb::hex(0x7aa5ff)) } else { ca(pal.fg, 0.28) };
                let id = t.id.clone();
                let dot = div()
                    .id(("rail-chat-dot", j))
                    .w_full()
                    .h(px(15.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .aria_label(t.title.clone())
                    .aria_selected(open)
                    .hover(|d| d.bg(ca(pal.fg, 0.07)).rounded_full())
                    .child(div().h(px(6.)).w(px(if open { 18. } else { 6. })).rounded_full().bg(tone))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.section = 0;
                        this.settings = None;
                        this.open_thread(id.clone());
                        cx.notify();
                    }));
                dots = dots.child(self.tipped(("rail-chat-dot", j), dot, t.title.clone(), Side::Right, pal, cx).test_support());
            }
            list = list.child(dots);
        }
        let hire = div()
            .id("rail-hire")
            .size(px(FACE))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(12.))
            .border_1()
            .border_dashed()
            .border_color(ca(pal.fg, if hiring { 0.5 } else { 0.16 }))
            .cursor_pointer()
            .hover(|d| d.bg(ca(pal.fg, 0.06)))
            .aria_label("New project")
            .aria_selected(hiring)
            .child(glyph("folder-plus", 15., c(if hiring { pal.fg } else { pal.fg3 })));
        list.child(self.tipped("rail-hire", hire, "New project, with its own bunny", Side::Right, pal, cx).on_click(cx.listener(|this, _, window, cx| {
            this.section = 0;
            this.crew_hire(window, cx);
        })).test_support())
        .test_support()
        .into_any_element()
    }

    /// A bunny's name and chats, while the pointer rests on its face or on this. `spot` is which face.
    pub(super) fn crew_card(&self, k: &Bunny, spot: String, now: u64, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let (fg, fg2, fg3) = (c(pal.fg), c(pal.fg2), c(pal.fg3));
        let place = k.folder.as_deref().map_or_else(|| if k.key == CHIEF { "Workspace".into() } else { String::new() }, leaf);
        let mut card = div()
            .id("crew-card")
            .w(px(272.))
            .p(px(7.))
            .flex()
            .flex_col()
            .gap(px(3.))
            .rounded(px(14.))
            .bg(c(pal.card))
            .border_1()
            .border_color(ca(pal.fg, 0.09))
            .shadow(vec![drop(tokens::shadow::MENU)])
            .occlude()
            .cursor_default()
            // The face under it is a button; a click here is the card's own.
            .on_click(|_, _, cx| cx.stop_propagation())
            .on_hover(cx.listener({
                let spot = spot.clone();
                move |this, h: &bool, _, cx| this.crew_peek(h.then(|| spot.clone()), cx)
            }))
            .child(
                div()
                    .h(px(28.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(8.))
                    .child(div().min_w_0().truncate().font_family(PIXEL).text_size(px(14.)).text_color(fg).child(k.name.to_uppercase()))
                    .child(div().flex_1())
                    .when(!place.is_empty() && place != k.name, |d| d.child(div().flex_none().text_size(px(12.)).text_color(fg3).child(place))),
            );
        for (j, t) in Self::main_first(&k.chats).into_iter().take(DOTS).enumerate() {
            let open = self.open.as_deref() == Some(t.id.as_str());
            let id = t.id.clone();
            card = card.child(
                div()
                    .id(("card-chat", j))
                    .h(px(29.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(8.))
                    .rounded(px(9.))
                    .when(open, |d| d.bg(ca(pal.fg, 0.07)))
                    .hover(|d| d.bg(ca(pal.fg, 0.09)))
                    .cursor_pointer()
                    .text_size(px(12.5))
                    .text_color(if open || t.unread { fg } else { fg2 })
                    .aria_label(t.title.clone())
                    .aria_selected(open)
                    .child(self.crew_logo(&t.route, pal))
                    .child(div().flex_1().min_w_0().truncate().child(t.title.clone()))
                    .when(t.unread, |d| d.child(div().size(px(6.)).flex_none().rounded_full().bg(c(Rgb::hex(0xff6b6b)))))
                    .child(div().flex_none().text_size(px(12.)).text_color(fg3).child(if t.busy && t.asking { "asks".into() } else if t.busy { "working".into() } else { ago(t.updated, now) }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.section = 0;
                        this.settings = None;
                        this.crew.peek = None;
                        this.open_thread(id.clone());
                        cx.notify();
                    }))
                    .test_support(),
            );
        }
        if k.chats.is_empty() {
            card = card.child(div().px(px(8.)).pb(px(5.)).text_size(px(12.5)).text_color(fg3).child("Nothing yet. Say hello."));
        } else if k.chats.len() > DOTS {
            card = card.child(div().px(px(8.)).pb(px(5.)).pt(px(2.)).text_size(px(12.)).text_color(fg3).child(format!("{} more", k.chats.len() - DOTS)));
        }
        // Beside a face on the rail, over one at rest.
        let (at, corner) = if spot.starts_with("rest:") { (div().absolute().left(px(-6.)).top(px(-8.)), gpui::Anchor::BottomLeft) } else { (div().absolute().left(px(FACE + 10.0)).top(px(-6.)), gpui::Anchor::TopLeft) };
        at.child(deferred(gpui::anchored().anchor(corner).snap_to_window_with_margin(px(8.)).child(card.test_support())).with_priority(4)).into_any_element()
    }
}
