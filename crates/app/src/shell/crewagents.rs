//! The Agents screen (Charles, 28 Dec: "agents will be all of the agents spawned, working or
//! decommissioned ... talk to an agent about their current work ... observe agent to agent, group
//! chats ... we can also create a bunny there"). Chats sorts the work by project; this sorts it by
//! who: an agent is a thread somebody works in, so writing to one here is writing in its own thread,
//! and nothing exists twice. A talk is what two threads tell each other, a group what a whole
//! project does; both are read out of the threads, with a box that writes to all of them or to one.

use super::crew::{ago, art, leaf, Face, PIXEL};
use super::crewside::{said, Now, AMBER, BLUE, RED};
use super::crews::Kind;
use super::pagekit::{action, pixel};
use super::*;
use backspace_core::chat::{Said, EVERYONE};
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::prelude::FluentBuilder;
use std::time::Instant;

const HOUR: u64 = 3_600_000;
/// Decommissioned ones listed before "Show all", and talks.
const GONE: usize = 4;
const TALKS: usize = 4;
/// Lines of a room drawn at once.
const FEED: usize = 60;

/// What the card shows when it is not one agent's thread.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Room {
    /// Two threads, by id.
    Talk(String, String),
    /// A project, by its bunny's key.
    Group(String),
}

#[derive(Default)]
pub(crate) struct Staff {
    pub(super) room: Option<Room>,
    /// Who the room's box writes to; None is everyone in it.
    to: Option<String>,
    input: Option<(Entity<TextareaState>, Subscription)>,
    /// The last letter between each two threads, and the open room's lines, read now and then.
    talks: Vec<(String, String, u64)>,
    feed: Vec<Said>,
    read: Option<(Instant, Option<Room>)>,
    scroll: ScrollHandle,
}

/// One that was opened for you and has nothing left to do: put away, or quiet for an hour.
fn gone(t: &ThreadInfo, now: u64) -> bool {
    t.side_of.is_some() && t.agent.is_none() && (t.archived || (Now::of(t, now).is_none() && now.saturating_sub(t.updated) > HOUR))
}

impl Cauldron {
    fn all_threads(&self) -> &[ThreadInfo] {
        match &self.threads {
            Threads::Ready(v) => v,
            _ => &[],
        }
    }

    /// A thread's agent by name: one you keep, else its job.
    fn staff_name(&self, id: &str) -> String {
        let Some(t) = self.all_threads().iter().find(|t| t.id == id) else { return "Somebody".into() };
        t.agent.as_deref().and_then(|a| self.agent_cached(a)).map_or_else(|| t.title.clone(), |a| a.name)
    }

    /// The threads of a room, those still in it.
    fn staff_in(&self, room: &Room) -> Vec<String> {
        let v = self.all_threads();
        match room {
            Room::Talk(a, b) => vec![a.clone(), b.clone()],
            Room::Group(key) => {
                let now = backspace_core::chat::now_ms();
                let mut l: Vec<&ThreadInfo> = v.iter().filter(|t| !t.archived && !gone(t, now) && self.bunny_key(t, v) == *key).collect();
                l.sort_by_key(|t| (t.side_of.is_some(), t.created));
                l.into_iter().map(|t| t.id.clone()).collect()
            }
        }
    }

    /// Re-reads who talks to whom while the Agents screen shows.
    pub(super) fn staff_tick(&mut self) {
        if self.nav_at() != 1 || !matches!(self.threads, Threads::Ready(_)) {
            return;
        }
        let room = self.crew.staff.room.clone();
        if self.crew.staff.read.as_ref().is_some_and(|(at, r)| *r == room && at.elapsed() < Duration::from_millis(500)) {
            return;
        }
        let Some((_, chats)) = &self.core else { return };
        let ids: Vec<String> = self.all_threads().iter().filter(|t| !t.archived).map(|t| t.id.clone()).collect();
        let made = |id: &str| self.all_threads().iter().find(|t| t.id == id).map_or(0, |t| t.created);
        let mut talks: Vec<(String, String, u64)> = Vec::new();
        for s in chats.talk(&ids) {
            let (Some(a), Some(b)) = (s.from, s.to) else { continue };
            // The one that was there first leads.
            let (a, b) = if made(&a) <= made(&b) { (a, b) } else { (b, a) };
            match talks.iter_mut().find(|t| t.0 == a && t.1 == b) {
                Some(t) => t.2 = t.2.max(s.at),
                None => talks.push((a, b, s.at)),
            }
        }
        talks.sort_by_key(|t| std::cmp::Reverse(t.2));
        let feed = room.as_ref().map(|r| chats.talk(&self.staff_in(r))).unwrap_or_default();
        let s = &mut self.crew.staff;
        if feed.len() != s.feed.len() || s.read.as_ref().is_none_or(|r| r.1 != room) {
            s.scroll.scroll_to_bottom();
        }
        (s.talks, s.feed, s.read) = (talks, feed, Some((Instant::now(), room)));
    }

    /// Opens an agent's own thread, here.
    pub(super) fn staff_open(&mut self, id: String, cx: &mut Context<Self>) {
        self.settings = None;
        self.autos_page = false;
        self.agent_open = None;
        self.crew.form = None;
        self.crew.staff.room = None;
        self.select_section(section_of("Agents"), cx);
        self.open_thread(id);
        cx.notify();
    }

    fn staff_room(&mut self, room: Room, cx: &mut Context<Self>) {
        self.settings = None;
        self.autos_page = false;
        self.crew.form = None;
        self.select_section(section_of("Agents"), cx);
        self.crew.staff.room = Some(room);
        self.crew.staff.to = None;
        cx.notify();
    }

    /// Asks a decommissioned one where it stands, which sets it to work again.
    fn staff_wake(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some((_, chats)) = &self.core {
            let _ = chats.archive(id, false);
        }
        let r = self.send_with_files(id, "Back to work. In two lines: what you finished, and what is left to do.", &[], None);
        self.send_error = r.err().map(|e| e.to_string());
        self.refresh();
        cx.notify();
    }

    /// Fills the form in from a thread, so the one who works there stays for good.
    fn staff_keep(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(t) = self.core.as_ref().and_then(|(_, ch)| ch.peek(id)) else { return };
        let job = t.messages.iter().find(|m| m.role == backspace_core::chat::Role::User).map_or_else(String::new, |m| m.text.chars().take(600).collect());
        let coat = self.coat_of(id);
        self.open_crew_form(Kind::Agent(None), window, cx);
        self.start.folder = t.project.clone();
        self.start.route = Some(t.route.clone());
        self.fill_crew_form(&t.title, job.trim(), None, window, cx);
        if let Some(f) = &mut self.crew.form {
            f.keep = Some(id.to_string());
            f.coat = Some(coat as u8);
        }
    }

    // ---- the roster --------------------------------------------------------------------------

    /// The sidebar here: everyone, by what they are at.
    #[inline(never)]
    pub(super) fn roster_list(&self, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let now = backspace_core::chat::now_ms();
        let v = self.all_threads();
        let live: Vec<&ThreadInfo> = v.iter().filter(|t| !t.archived && !threads::snoozed(t, now)).collect();
        let at = |s: &[Now]| {
            let mut l: Vec<&ThreadInfo> = live.iter().copied().filter(|t| Now::of(t, now).is_some_and(|n| s.contains(&n))).collect();
            l.sort_by_key(|t| (Now::of(t, now), t.created));
            l
        };
        let (needs, works) = (at(&[Now::Asks, Now::Failed]), at(&[Now::Working]));
        let mut away: Vec<&ThreadInfo> = v.iter().filter(|t| gone(t, now)).collect();
        away.sort_by_key(|t| std::cmp::Reverse(t.updated));
        // Just finished: still here for an hour, should you have more for it.
        let mut fresh: Vec<&ThreadInfo> = live.iter().copied().filter(|t| t.side_of.is_some() && t.agent.is_none() && !gone(t, now) && !needs.iter().chain(&works).any(|x| x.id == t.id)).collect();
        fresh.sort_by_key(|t| std::cmp::Reverse(t.updated));
        let kept: Vec<&backspace_core::agents::Agent> = self.crew.roster.iter().filter(|a| !needs.iter().chain(&works).any(|t| t.agent.as_deref() == Some(a.id.as_str()))).collect();

        let head = |t: &'static str, n: usize| div().h(px(28.)).mt(px(9.)).flex_none().flex().items_center().gap(px(8.)).pl(px(9.)).font_family(PIXEL).text_size(px(12.5)).text_color(c(pal.fg3)).child(t).when(n > 0, |d| d.child(n.to_string()));
        let mut list = div().id("crew-staff").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().gap(px(3.)).pt(px(10.)).pb(px(8.));
        list = list.child(
            self.staff_card(("staff-new", 0), (1 + self.crew.roster.len() % 7, Face::Curious), "New bunny".into(), ("One you keep".into(), c(pal.fg3)), "+".into(), self.crew.form.is_some() && self.open.is_none(), false, pal)
                .on_click(cx.listener(|this, _, window, cx| this.open_crew_form(Kind::Agent(None), window, cx)))
                .test_support(),
        );
        let mut n = 0;
        let mut row = |this: &Self, t: &ThreadInfo, off: bool, cx: &mut Context<Self>| {
            n += 1;
            this.staff_row(n, t, off, now, pal, cx)
        };
        for (name, l) in [("NEEDS YOU", &needs), ("WORKING", &works)] {
            if !l.is_empty() {
                list = list.child(head(name, l.len()));
                for t in l {
                    list = list.child(row(self, t, false, cx));
                }
            }
        }
        if needs.is_empty() && works.is_empty() {
            list = list.child(div().px(px(9.)).py(px(8.)).text_size(px(12.5)).line_height(px(18.)).text_color(c(pal.fg3)).child("Nobody is working. Projects bring in agents as they need them."));
        }
        if !fresh.is_empty() || !kept.is_empty() {
            list = list.child(head("READY", fresh.len() + kept.len()));
            for t in fresh {
                list = list.child(row(self, t, false, cx));
            }
            for (i, a) in kept.into_iter().enumerate() {
                let id = a.id.clone();
                let on = !self.paged() && self.thread.as_ref().is_some_and(|t| t.agent.as_deref() == Some(id.as_str()));
                let says = a.job.lines().next().filter(|l| !l.trim().is_empty()).unwrap_or("Yours, for whatever you ask").to_string();
                list = list.child(self.staff_card(("staff-kept", i), self.face_of(&id), a.name.clone(), (says, c(pal.fg3)), "yours".into(), on, false, pal).on_click(cx.listener(move |this, _, window, cx| this.show_agent(&id, window, cx))).test_support());
            }
        }
        let bunnies = self.bunnies();
        let groups: Vec<_> = bunnies.iter().filter(|k| k.key.starts_with("dir:") && k.chats.iter().filter(|t| t.side_of.is_some() && !gone(t, now)).count() > 0).collect();
        let talks: Vec<_> = self.crew.staff.talks.iter().take(TALKS).collect();
        if !groups.is_empty() || !talks.is_empty() {
            list = list.child(head("GROUPS AND TALKS", 0));
            for (i, k) in groups.into_iter().enumerate() {
                let room = Room::Group(k.key.clone());
                let on = self.paged() && self.crew.staff.room.as_ref() == Some(&room);
                let n = self.staff_in(&room).len();
                let last = k.chats.first().map_or_else(String::new, |t| ago(t.updated, now));
                list = list.child(self.staff_card(("staff-group", i), (k.coat, Face::Happy), k.name.clone(), (format!("Group, you and {n}"), c(pal.fg3)), last, on, false, pal).on_click(cx.listener(move |this, _, _, cx| this.staff_room(room.clone(), cx))).test_support());
            }
            for (i, (a, b, when)) in talks.into_iter().enumerate() {
                let room = Room::Talk(a.clone(), b.clone());
                let on = self.paged() && self.crew.staff.room.as_ref() == Some(&room);
                // A letter a while ago is not a talk, even if one of them is at work.
                let busy = now.saturating_sub(*when) < HOUR / 6 && v.iter().any(|t| (&t.id == a || &t.id == b) && t.busy);
                list = list.child(
                    self.staff_card(("staff-talk", i), (self.coat_of(b), if busy { Face::Talk } else { Face::Calm }), format!("{} + {}", self.staff_name(a), self.staff_name(b)), (if busy { "Talking, you can watch".into() } else { "They talked".into() }, c(pal.fg3)), ago(*when, now), on, false, pal)
                        .on_click(cx.listener(move |this, _, _, cx| this.staff_room(room.clone(), cx)))
                        .test_support(),
                );
            }
        }
        if !away.is_empty() {
            let all = self.crew.all.contains("staff:gone");
            let total = away.len();
            list = list.child(head("DECOMMISSIONED", total));
            for t in away.into_iter().take(if all { usize::MAX } else { GONE }) {
                list = list.child(row(self, t, true, cx));
            }
            if total > GONE {
                list = list.child(
                    div().id("staff-all").h(px(28.)).flex_none().pl(px(12.)).flex().items_center().rounded(px(9.)).cursor_pointer().hover(|d| d.bg(ca(pal.fg, 0.04))).text_size(px(12.5)).text_color(c(pal.fg3)).child(if all { "Show fewer".to_string() } else { format!("Show all {total}") })
                        .on_click(cx.listener(|this, _, _, cx| {
                            if !this.crew.all.remove("staff:gone") {
                                this.crew.all.insert("staff:gone".into());
                            }
                            cx.notify();
                        }))
                        .test_support(),
                );
            }
        }
        list.test_support().into_any_element()
    }

    fn staff_row(&self, n: usize, t: &ThreadInfo, off: bool, now: u64, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let state = Now::of(t, now);
        let first = |s: &str| s.lines().find(|l| !l.trim().is_empty()).unwrap_or("").replace("**", "");
        let (says, tone, face) = match state {
            Some(Now::Asks) => (self.news_line(t), said(AMBER, pal), Face::Curious),
            Some(Now::Failed) => (self.news_line(t), said(RED, pal), Face::Oops),
            Some(Now::Working) => (self.crew.doing.get(&t.id).cloned().unwrap_or_else(|| "Working".into()), said(BLUE, pal), Face::Work),
            _ => (first(&t.preview), c(pal.fg3), if off { Face::Sleepy } else { Face::Happy }),
        };
        let on = !self.paged() && self.open.as_deref() == Some(t.id.as_str());
        let (id, menu, over) = (t.id.clone(), t.id.clone(), t.id.clone());
        self.staff_card(("staff", n), (self.coat_of(&t.id), face), self.staff_name(&t.id), (says, tone), ago(t.updated, now), on, off, pal)
            .when(matches!(state, Some(Now::Asks | Now::Failed)), |d| d.on_hover(cx.listener(move |this, h: &bool, window, cx| this.ask_hover(over.clone(), *h, window, cx))))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, ev: &MouseDownEvent, _, cx| this.open_stream_menu(menu.clone(), ev.position, cx)))
            .on_click(cx.listener(move |this, _, _, cx| this.staff_open(id.clone(), cx)))
            .test_support()
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn staff_card(&self, id: (&'static str, usize), (coat, face): (usize, Face), name: String, (says, tone): (String, Hsla), when: String, on: bool, off: bool, pal: &'static Palette) -> Stateful<Div> {
        let pic = img(art(coat, face, true)).size(px(46.)).flex_none().rounded_l(px(11.));
        div()
            .id(id)
            .h(px(46.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(10.))
            .pr(px(11.))
            .rounded(px(12.))
            .border_1()
            .border_color(ca(pal.fg, if on { 0.2 } else { 0.0 }))
            .when(on, |d| d.bg(ca(pal.fg, 0.09)))
            .when(!on, |d| d.hover(|d| d.bg(ca(pal.fg, 0.05))))
            .overflow_hidden()
            .cursor_pointer()
            .aria_label(format!("{name}, {says}"))
            .aria_selected(on)
            .child(if off { div().opacity(0.4).child(pic.grayscale(true)).into_any_element() } else { pic.into_any_element() })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(div().flex_1().min_w_0().truncate().font_family(PIXEL).text_size(px(12.5)).line_height(px(17.)).text_color(if off { c(pal.fg3) } else if on { c(pal.fg) } else { c(pal.fg2) }).child(name.to_uppercase()))
                            .child(div().flex_none().text_size(px(12.)).text_color(c(pal.fg3)).child(when)),
                    )
                    .child(div().truncate().text_size(px(12.5)).line_height(px(17.)).text_color(tone).child(says)),
            )
    }

    // ---- over the card -----------------------------------------------------------------------

    /// The row over the card: the bunny's chats, or on the Agents screen who you are talking to.
    #[inline(never)]
    pub(super) fn crew_top(&self, r: Rect, pal: &'static Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        let staff = self.nav_at() == 1 && if self.paged() { self.crew.staff.room.is_some() } else { self.open.is_some() };
        if staff {
            return self.staff_head(r, pal, cx);
        }
        self.crew_tabs(r, pal, cx)
    }

    /// In place of the tabs: who you are talking to, and what you can do with them.
    #[inline(never)]
    pub(super) fn staff_head(&self, r: Rect, pal: &'static Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        let now = backspace_core::chat::now_ms();
        let v = self.all_threads();
        let small = |id: &'static str, icon: &'static str, label: &'static str| action(id, icon, label, false, pal).h(px(26.)).flex_none();
        let place = |t: &ThreadInfo| t.project.as_deref().filter(|p| self.crew.home.as_deref() != Some(*p)).map_or_else(|| "No project".to_string(), leaf);
        let (coat, face, name, sub, tools): (usize, Face, String, String, Vec<AnyElement>) = match self.crew.staff.room.as_ref().filter(|_| self.paged()) {
            Some(room) => {
                let ids = self.staff_in(room);
                match room {
                    Room::Talk(a, b) => (self.coat_of(b), Face::Talk, format!("{} + {}", self.staff_name(a), self.staff_name(b)), "What they tell each other".into(), Vec::new()),
                    Room::Group(key) => (self.bunnies().iter().find(|k| &k.key == key).map_or(0, |k| k.coat), Face::Happy, leaf(key.trim_start_matches("dir:")), format!("Group, you and {}", ids.len()), Vec::new()),
                }
            }
            None => {
                let Some(t) = self.open.as_ref().and_then(|o| v.iter().find(|t| &t.id == o)) else { return abs(r).id("staff-head") };
                let by = t.under.as_ref().or(t.side_of.as_ref()).map(|p| self.staff_name(p));
                let sub = match (&t.agent, by) {
                    (Some(_), _) => format!("Yours, {}", place(t)),
                    (_, Some(by)) => format!("{}, started by {by}", place(t)),
                    _ => format!("{}, started by you", place(t)),
                };
                let off = gone(t, now);
                let (go, wake, keep) = (t.id.clone(), t.id.clone(), t.id.clone());
                let mut tools = Vec::new();
                if t.busy {
                    tools.push(small("staff-stop", "square", "Stop").on_click(cx.listener(|this, _, _, cx| {
                        this.stop_open();
                        cx.notify();
                    })).test_support().into_any_element());
                }
                if off {
                    tools.push(small("staff-wake", "sparkles", "Wake up").on_click(cx.listener(move |this, _, _, cx| this.staff_wake(&wake, cx))).test_support().into_any_element());
                }
                if t.side_of.is_some() && t.agent.is_none() {
                    tools.push(small("staff-keep", "pin", "Keep this one").on_click(cx.listener(move |this, _, window, cx| this.staff_keep(&keep, window, cx))).test_support().into_any_element());
                }
                tools.push(small("staff-go", "message-square", "See it in Chats").on_click(cx.listener(move |this, _, _, cx| {
                    this.section = 0;
                    this.open_thread(go.clone());
                    cx.notify();
                })).test_support().into_any_element());
                (self.coat_of(&t.id), if off { Face::Sleepy } else if t.busy { Face::Work } else { Face::Calm }, self.staff_name(&t.id), sub, tools)
            }
        };
        abs(r)
            .id("staff-head")
            .flex()
            .items_center()
            .gap(px(9.))
            .child(img(art(coat, face, true)).size(px(28.)).flex_none().rounded(px(8.)))
            .child(div().min_w_0().flex_shrink(0.4).truncate().child(pixel(13.).truncate().text_color(c(pal.fg)).child(name.to_uppercase())))
            .child(div().flex_1().min_w_0().truncate().text_size(px(12.5)).text_color(c(pal.fg3)).child(sub))
            .children(tools)
    }

    /// What another thread wrote in this one: on the side the replies are, under its own face, so it
    /// is never taken for something you said. Its name goes to it.
    pub(super) fn letter_el(&self, i: usize, from: &str, l: &super::thread::Line, narrow: bool, pal: &'static Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        let (name, go) = (self.staff_name(from), from.to_string());
        let there = self.all_threads().iter().any(|t| t.id == from);
        div()
            .id(("msg", i))
            .self_start()
            .max_w(relative(if narrow { 0.92 } else { 0.74 }))
            .flex()
            .gap(px(11.))
            .aria_label(format!("{name}: {}", l.text))
            .child(img(art(self.coat_of(from), Face::Calm, true)).size(px(30.)).flex_none().rounded(px(9.)))
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(
                        div()
                            .id(("letter-from", i))
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .text_size(px(12.))
                            .text_color(c(pal.fg3))
                            .child(pixel(12.).truncate().text_color(c(pal.fg2)).child(name.to_uppercase()))
                            .child(div().flex_none().child("wrote here"))
                            .when(there, |d| {
                                d.cursor_pointer().hover(|d| d.text_color(c(pal.fg))).on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_thread(go.clone());
                                    cx.notify();
                                }))
                            })
                            .test_support(),
                    )
                    .child(div().px(px(13.)).py(px(4.)).rounded(px(12.)).border_1().border_color(ca(pal.fg, 0.09)).child(self.md_el(&l.text, &format!("letter:{}", l.id), None, l.at, pal, cx))),
            )
    }

    // ---- a room ------------------------------------------------------------------------------

    /// The room's box, made the first time one is opened.
    pub(super) fn ensure_staff(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.crew.staff.input.is_some() || self.crew.staff.room.is_none() {
            return;
        }
        let st = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 6).submit_on_enter(true).placeholder("Write to them"));
        let sub = cx.subscribe_in(&st, window, |this, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { shift: false, .. } = ev {
                this.staff_say(window, cx);
            }
            cx.notify();
        });
        self.crew.staff.input = Some((st, sub));
    }

    /// Sends the box to everyone in the room, or to the one picked. One at work gets it when free.
    fn staff_say(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(room), Some((st, _))) = (self.crew.staff.room.clone(), self.crew.staff.input.as_ref()) else { return };
        let st = st.clone();
        let words = st.read(cx).value().trim().to_string();
        if words.is_empty() {
            return;
        }
        let (ids, text) = match &self.crew.staff.to {
            Some(id) => (vec![id.clone()], format!("@{} {words}", self.staff_name(id))),
            None => (self.staff_in(&room), format!("{EVERYONE}{words}")),
        };
        self.send_error = None;
        for id in ids {
            let busy = self.core.as_ref().is_some_and(|(_, ch)| ch.is_busy(&id) || ch.waiting(&id) > 0);
            if busy {
                self.queued.entry(id).or_default().push(super::queue::Queued { text: text.clone(), files: Vec::new(), reply_to: None });
            } else if let Err(e) = self.send_with_files(&id, &text, &[], None) {
                self.send_error = Some(e.to_string());
            }
        }
        st.update(cx, |s, cx| s.set_value("", window, cx));
        self.crew.staff.read = None;
        self.refresh();
        cx.notify();
    }

    /// What the threads in `room` tell each other and you, and a box to write to them.
    #[inline(never)]
    pub(super) fn staff_room_page(&self, room: &Room, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let (fg, fg2, fg3) = (c(pal.fg), c(pal.fg2), c(pal.fg3));
        let now = backspace_core::chat::now_ms();
        let ids = self.staff_in(room);
        let feed = &self.crew.staff.feed;
        let mut col = div().id("room-feed").flex_1().min_h_0().w_full().overflow_y_scroll().track_scroll(&self.crew.staff.scroll).flex().flex_col().items_center().pt(px(22.)).pb(px(10.));
        if feed.is_empty() {
            col = col.child(div().py(px(60.)).text_size(px(13.)).text_color(fg3).child("Nothing said here yet. What they tell each other shows up as it happens."));
        }
        let skip = feed.len().saturating_sub(FEED);
        for (i, s) in feed.iter().enumerate().skip(skip) {
            let row = div().w_full().max_w(px(super::thread::REPLY_W)).px(px(4.)).pb(px(16.)).flex_none();
            let Some(from) = &s.from else {
                // You, on the right as in a chat; who it was for is said, as they were not all told.
                let words = s.text.split_once(' ').map_or(s.text.as_str(), |(_, w)| w);
                let (words, to) = match &s.to {
                    None => (words, "To everyone".to_string()),
                    Some(id) => {
                        let name = self.staff_name(id);
                        (s.text.strip_prefix('@').and_then(|t| t.strip_prefix(name.as_str())).map_or(words, str::trim), format!("To {name}"))
                    }
                };
                col = col.child(
                    row.flex().flex_col().items_end().gap(px(4.)).child(div().text_size(px(12.)).text_color(fg3).child(to)).child(div().max_w(relative(0.8)).px(px(14.)).py(px(9.)).rounded(px(16.)).bg(ca(pal.fg, 0.09)).text_size(px(14.)).line_height(px(21.)).text_color(fg).child(words.to_string())),
                );
                continue;
            };
            let (name, to) = (self.staff_name(from), s.to.as_ref().map(|t| self.staff_name(t)));
            let go = from.clone();
            // A report can be pages long: here its start, the rest a press away in its thread.
            let long = s.text.chars().count() > 700;
            let text: String = if long { s.text.chars().take(700).chain("\u{2026}".chars()).collect() } else { s.text.clone() };
            col = col.child(
                row.flex().gap(px(12.)).child(img(art(self.coat_of(from), Face::Calm, true)).size(px(34.)).flex_none().rounded(px(10.))).child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .text_size(px(12.))
                                .text_color(fg3)
                                .child(pixel(12.).text_color(fg2).child(name.to_uppercase()))
                                .child(to.map_or_else(|| "to you".to_string(), |t| format!("to {t}")))
                                .child(div().flex_1())
                                .child(ago(s.at, now)),
                        )
                        .child(div().text_color(fg).child(self.md_el(&text, &format!("room:{i}:{}", s.at), None, s.at, pal, cx)))
                        .when(long, |d| {
                            d.child(div().id(("room-more", i)).text_size(px(12.5)).text_color(fg3).cursor_pointer().hover(|d| d.text_color(fg)).child("Read it all in its thread").on_click(cx.listener(move |this, _, _, cx| this.staff_open(go.clone(), cx))).test_support())
                        }),
                ),
            );
        }
        // Who is at work, under the last line.
        let v = self.all_threads();
        for t in ids.iter().filter_map(|id| v.iter().find(|t| &t.id == id)).filter(|t| t.busy) {
            let does = self.crew.doing.get(&t.id).cloned().unwrap_or_else(|| "Working".into());
            col = col.child(div().w_full().max_w(px(super::thread::REPLY_W)).px(px(4.)).pb(px(8.)).flex_none().flex().items_center().gap(px(12.)).child(img(art(self.coat_of(&t.id), Face::Work, true)).size(px(22.)).ml(px(6.)).mr(px(6.)).rounded(px(6.))).child(div().text_size(px(12.5)).text_color(fg3).truncate().child(format!("{}: {does}", self.staff_name(&t.id)))));
        }
        let who = |id: ElementId, on: bool, label: String| {
            div().id(id).h(px(26.)).max_w(px(190.)).px(px(11.)).flex().items_center().rounded_full().border_1().border_color(ca(pal.fg, if on { 0.24 } else { 0.07 })).bg(ca(pal.fg, if on { 0.11 } else { 0.02 })).hover(|d| d.bg(ca(pal.fg, 0.09))).cursor_pointer().text_size(px(12.5)).text_color(if on { fg } else { fg2 }).aria_label(label.clone()).aria_selected(on).child(div().truncate().child(label))
        };
        let to = &self.crew.staff.to;
        let mut chips = div().flex().flex_wrap().gap(px(6.)).child(who("room-all".into(), to.is_none(), if ids.len() == 2 { "Both".into() } else { "Everyone".into() }).on_click(cx.listener(|this, _, _, cx| {
            this.crew.staff.to = None;
            cx.notify();
        })).test_support());
        for (i, id) in ids.iter().enumerate().take(8) {
            let pick = id.clone();
            chips = chips.child(who(("room-to", i).into(), to.as_ref() == Some(id), self.staff_name(id)).on_click(cx.listener(move |this, _, _, cx| {
                this.crew.staff.to = Some(pick.clone());
                cx.notify();
            })).test_support());
        }
        let note = match (to, ids.len()) {
            (Some(_), _) => "Lands in its own thread too".to_string(),
            (None, n) => format!("Each of the {n} answers, so it costs {n} replies"),
        };
        let input = self.crew.staff.input.as_ref().map(|(st, _)| Textarea::new(st).appearance(false).text_size(px(14.5)).line_height(px(22.)));
        div()
            .id("staff-room")
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .px(px(18.))
            .pb(px(16.))
            .child(col.test_support())
            .children(self.send_error.clone().map(|e| div().w_full().max_w(px(super::thread::REPLY_W)).pb(px(6.)).text_size(px(12.5)).text_color(c(pal.bad)).child(e)))
            .child(
                div()
                    .id("room-box")
                    .w_full()
                    .max_w(px(super::thread::REPLY_W))
                    .flex_none()
                    .p(px(12.))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .rounded(px(15.))
                    .border_1()
                    .border_color(ca(pal.fg, 0.1))
                    .bg(c(pal.panel))
                    .child(chips)
                    .child(div().id("room-input").mx(px(-8.)).text_color(fg).children(input))
                    .child(div().flex().items_center().child(div().flex_1().text_size(px(12.)).text_color(fg3).child(note)).child(action("room-send", "arrow-up", "Send", true, pal).h(px(28.)).on_click(cx.listener(|this, _, window, cx| this.staff_say(window, cx))).test_support()))
                    .test_support(),
            )
            .test_support()
            .into_any_element()
    }
}
