//! The Routines page (Charles, 27 Dec: "routines should also have a kanban to see what the agents
//! are currently working on if the user prefers this view"): the jobs on a clock as a list, or a
//! board of all the work there is, from what is scheduled to what is done. The board moves by
//! itself: a card stands where its chat stands, so nothing on it is dragged.

use super::crew::{art, leaf, Face};
use super::crewside::{said, Now, AMBER, BLUE, RED};
use super::pagekit::{action, blank, pixel, Blank};
use super::*;
use gpui_kit::prelude::FluentBuilder;

const DAY: u64 = 86_400_000;
/// The least a column is wide; under four of them the board scrolls sideways.
const COL: f32 = 218.0;

const LANES: [(&str, u32, &str); 4] = [
    ("SCHEDULED", 0x8b8b92, "No job on a clock."),
    ("WORKING", 0x7aa5ff, "Nobody is working right now."),
    ("FOR YOU", 0xffb347, "Nothing waits for you."),
    ("DONE", 0x7be495, "Nothing finished in the last day."),
];

/// The board's column for a chat, if it has one: working, waiting for you, or done in the last day.
fn lane(t: &ThreadInfo, now: u64) -> Option<usize> {
    if t.archived || threads::snoozed(t, now) {
        return None;
    }
    match Now::of(t, now) {
        Some(Now::Working) => Some(1),
        Some(Now::Asks | Now::Failed) => Some(2),
        Some(Now::Finished) => Some(3),
        None => (now.saturating_sub(t.updated) < DAY && t.created < t.updated).then_some(3),
    }
}

impl Cauldron {
    #[inline(never)]
    pub(super) fn routines_page(&self, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let board = self.crew.board.unwrap_or_default();
        let mut right = vec![Self::seg("routines-view", &["List", "Board"], board as usize, |this, i, _| {
            this.crew.board = Some(i == 1);
            let mut p = Prefs::load();
            p.routines_board = i == 1;
            p.save();
        }, pal, cx)];
        let crews = !self.start.captains.is_empty();
        if self.autos.form.is_none() && crews {
            right.push(action("new-automation", "plus", "New routine", true, pal).on_click(cx.listener(|this, _, window, cx| this.open_automation_form(None, window, cx))).test_support().into_any_element());
        }
        let mut kids: Vec<AnyElement> = Vec::new();
        if let Some(e) = &self.autos.error {
            kids.push(div().id("auto-error").mb(px(10.)).text_size(px(12.5)).text_color(c(pal.bad)).aria_label(e.clone()).child(e.clone()).test_support().into_any_element());
        }
        if self.autos.form.is_some() {
            kids.push(self.automation_form(pal, cx));
        }
        if self.autos.form.is_some() && board {
            // The form has the page to itself; the board comes back after it.
        } else if board {
            kids.push(self.routines_board(pal, cx));
        } else if self.autos.list.is_empty() && self.autos.form.is_none() {
            let (body, act) = if crews {
                ("A routine is a job a captain starts by itself: a morning look at the open pull requests, a nightly test run, a weekly check of the dependencies.", action("routine-first", "plus", "New routine", true, pal).on_click(cx.listener(|this, _, window, cx| this.open_automation_form(None, window, cx))))
            } else {
                ("A routine is a job a crew's captain starts by itself, on a clock. Make a crew first, then give it one.", action("routine-crew", "plus", "New crew", true, pal).on_click(cx.listener(|this, _, window, cx| this.open_crew_form(super::crews::Kind::Crew, window, cx))))
            };
            kids.push(blank(Blank { id: "auto-empty", coat: 4, face: Face::Sleepy, title: "No routines yet", body }, Some(act.test_support().into_any_element()), pal));
        } else {
            kids.push(self.routine_cards(pal, cx));
        }
        let sub = if board { "What every bunny is on, and what comes next. Cards move by themselves." } else { "Jobs on a clock. They run while Cauldron is open; one missed while it was closed runs when it opens again." };
        self.sheet_page("automations-page", "Routines", sub, right, kids, pal)
    }

    #[inline(never)]
    fn routines_board(&self, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let (fg, fg3) = (c(pal.fg), c(pal.fg3));
        let now = backspace_core::chat::now_ms();
        let (w, h) = self.thread_box.get();
        let w = (w.min(1160.0) - 52.0).max(260.0);
        let col_w = ((w - 36.0) / 4.0).max(COL).floor();
        let col_h = (h - 96.0).max(260.0);
        let bunnies = self.bunnies();
        let mut lanes: [Vec<(u64, AnyElement)>; 4] = Default::default();
        let card = |id: (&'static str, usize)| {
            div()
                .id(id)
                .flex_none()
                .p(px(11.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .rounded(px(12.))
                .border_1()
                .border_color(ca(pal.fg, 0.08))
                .bg(c(pal.panel))
                .hover(|d| d.border_color(ca(pal.fg, 0.2)))
                .cursor_pointer()
        };
        let foot = |coat: usize, face: Face, who: String, when: String| {
            div()
                .flex()
                .items_center()
                .gap(px(7.))
                .text_size(px(12.))
                .text_color(fg3)
                .child(img(art(coat, face, true)).size(px(20.)).flex_none().rounded(px(6.)))
                .child(div().flex_1().min_w_0().truncate().child(who))
                .child(div().flex_none().font_features(tnum()).child(when))
        };
        for (i, (a, r)) in self.autos.list.iter().enumerate() {
            let busy = matches!(&self.threads, Threads::Ready(v) if v.iter().any(|t| t.busy && t.id == r.thread));
            if busy {
                continue;
            }
            let key = format!("agent:{}", a.id);
            let coat = bunnies.iter().find(|k| k.key == key).map_or(0, |k| k.coat);
            let when = if !r.enabled { "Paused".to_string() } else if r.next_run > 0 { super::automations::when(r.next_run) } else { String::new() };
            let (aid, rid) = (a.id.clone(), r.id.clone());
            let hover = SharedString::from(format!("routine-{i}"));
            let el = card(("board-routine", i))
                .group(hover.clone())
                .when(!r.enabled, |d| d.opacity(0.55))
                .aria_label(format!("{}, {}", r.name, r.summary()))
                .child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(6.))
                        .child(div().flex_1().min_w_0().text_size(px(13.)).line_height(px(18.)).line_clamp(2).text_color(fg).child(r.name.clone()))
                        .child(super::crew::round(("board-run", i), "play", "Run it now", pal).mt(px(-4.)).mr(px(-4.)).opacity(0.).group_hover(hover, |s| s.opacity(1.)).on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.run_automation(&aid, &rid, cx);
                        })).test_support()),
                )
                .child(div().text_size(px(12.)).text_color(fg3).child(r.summary()))
                .child(foot(coat, if r.enabled { Face::Calm } else { Face::Sleepy }, a.name.clone(), when))
                .on_click(cx.listener(move |this, _, window, cx| this.open_automation(i, window, cx)))
                .test_support()
                .into_any_element();
            lanes[0].push((if r.enabled { r.next_run } else { u64::MAX }, el));
        }
        let mut n = 0;
        for (i, k) in bunnies.iter().enumerate() {
            for t in &k.chats {
                let Some(l) = lane(t, now) else { continue };
                let says = match Now::of(t, now) {
                    Some(Now::Working) => self.crew.doing.get(&t.id).cloned().unwrap_or_else(|| "Working".into()),
                    Some(Now::Failed) => t.failed.clone().filter(|f| !f.trim().is_empty()).unwrap_or_else(|| "Failed".into()),
                    _ => t.preview.lines().rev().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").to_string(),
                };
                let tone = match Now::of(t, now) {
                    Some(Now::Working) => said(BLUE, pal),
                    Some(Now::Failed) => said(RED, pal),
                    Some(Now::Asks) => said(AMBER, pal),
                    _ => fg3,
                };
                let clock = self.autos.list.iter().any(|(_, r)| r.thread == t.id);
                let (id, menu) = (t.id.clone(), t.id.clone());
                let el = card(("board-chat", n))
                    .aria_label(format!("{}, {says}", t.title))
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .gap(px(7.))
                            .child(div().flex_1().min_w_0().text_size(px(13.)).line_height(px(18.)).line_clamp(2).text_color(fg).child(t.title.clone()))
                            .when(clock, |d| d.child(div().pt(px(3.)).child(glyph("clock", 12., fg3))))
                            .when(t.unread && !t.busy, |d| d.child(div().mt(px(6.)).size(px(7.)).flex_none().rounded_full().bg(said(RED, pal)))),
                    )
                    .when(!says.is_empty(), |d| d.child(div().text_size(px(12.)).line_height(px(17.)).line_clamp(2).text_color(tone).child(says)))
                    .child(foot(k.coat, self.crew_mood(i, k, false, 8., now).0, if k.key.starts_with("dir:") { leaf(&k.name) } else { k.name.clone() }, super::crew::ago(t.updated, now)))
                    .on_mouse_down(MouseButton::Right, cx.listener(move |this, ev: &MouseDownEvent, _, cx| this.open_stream_menu(menu.clone(), ev.position, cx)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.section = 0;
                        this.autos_page = false;
                        this.open_thread(id.clone());
                        cx.notify();
                    }))
                    .test_support()
                    .into_any_element();
                // Working ones by age, so none jumps as they write; the others newest first.
                lanes[l].push((if l == 1 { t.created } else { u64::MAX - t.updated }, el));
                n += 1;
            }
        }
        let mut row = div().id("board").flex().gap(px(12.)).h(px(col_h)).overflow_x_scroll();
        for (i, mut cards) in lanes.into_iter().enumerate() {
            let (name, col, none) = LANES[i];
            cards.sort_by_key(|x| x.0);
            let mut list = div().id(("board-lane", i)).flex_1().min_h_0().overflow_y_scroll().flex().flex_col().gap(px(8.)).px(px(8.)).pb(px(8.));
            let count = cards.len();
            if cards.is_empty() {
                list = list.child(div().flex_1().flex().items_center().justify_center().text_center().px(px(18.)).pb(px(30.)).text_size(px(12.5)).line_height(px(18.)).text_color(fg3).child(none));
            }
            row = row.child(
                div()
                    .w(px(col_w))
                    .h_full()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .rounded(px(15.))
                    .bg(ca(pal.fg, 0.03))
                    .border_1()
                    .border_color(ca(pal.fg, 0.05))
                    .child(
                        div()
                            .h(px(38.))
                            .flex_none()
                            .px(px(13.))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(div().size(px(8.)).rounded(px(2.)).bg(c(Rgb::hex(col))))
                            .child(pixel(12.5).text_color(c(pal.fg2)).child(name))
                            .child(pixel(12.5).text_color(fg3).child(count.to_string())),
                    )
                    .child(list.children(cards.into_iter().map(|x| x.1)).test_support()),
            );
        }
        row.test_support().into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn a_chat_stands_in_the_column_of_what_it_waits_for() {
        let now = 10 * DAY;
        let chat = |f: &dyn Fn(&mut ThreadInfo)| {
            let mut t = threads::fixture(now).remove(0);
            (t.busy, t.unread, t.asking, t.failed, t.archived) = (false, false, false, None, false);
            (t.created, t.updated) = (now - DAY / 2, now - 3_600_000);
            f(&mut t);
            lane(&t, now)
        };
        assert_eq!(chat(&|t| t.busy = true), Some(1));
        assert_eq!(chat(&|t| t.failed = Some("limit".into())), Some(2));
        assert_eq!(chat(&|_| {}), Some(3), "read and finished today");
        assert_eq!(chat(&|t| (t.created, t.updated) = (now - 5 * DAY, now - 2 * DAY)), None, "older than a day");
        assert_eq!(chat(&|t| (t.busy, t.archived) = (true, true)), None);
    }
}
