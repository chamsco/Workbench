//! The Crew's sidebar as two shelves (Charles, 28 Dec, from four drawings: "Projects and Threads
//! shelves"): the chief on top, then the projects, each a bunny with its threads nested as they were
//! started (the main one, what it opened, and their helpers), then the single threads, which belong
//! to no project. Each shelf has its own + and folds, so a big project cannot hide the other.

use super::crew::{ago, art, dress_past, round, Bunny, CHIEF, PIXEL};
use super::crewside::{resting, said, Now, AMBER, BLUE, RED};
use super::*;
use gpui_kit::prelude::FluentBuilder;
use std::collections::HashSet;

/// How far each card under a closed bunny shows.
const PEEK: f32 = 5.0;
/// Rows a tree shows before "Show all", not counting those that need no hiding.
const ROWS: usize = 6;
/// Closed projects shown before "n more"; one that is busy or waits for you always shows.
const OTHERS: usize = 3;
/// One level in.
const STEP: f32 = 18.0;
const ROW_H: f32 = 29.0;

/// `chats` as they were started: each with its depth, right under the one that opened it. `first`
/// leads, then the newest; what a thread opened keeps its order. One whose parent is gone stands on
/// its own, so nothing is ever lost from the list.
pub(super) fn tree<'a>(chats: &[&'a ThreadInfo], first: Option<&str>) -> Vec<(usize, &'a ThreadInfo)> {
    let here: HashSet<&str> = chats.iter().map(|t| t.id.as_str()).collect();
    let up = |t: &'a ThreadInfo| [&t.under, &t.side_of].into_iter().filter_map(|p| p.as_deref()).find(|p| here.contains(p) && *p != t.id);
    let mut roots: Vec<&ThreadInfo> = chats.iter().copied().filter(|t| up(t).is_none()).collect();
    roots.sort_by_key(|t| (Some(t.id.as_str()) != first, std::cmp::Reverse(t.updated)));
    let mut seen: HashSet<&str> = HashSet::new();
    let mut out = Vec::new();
    // Those left once every root is placed point at each other in a ring: each starts its own.
    for root in roots.into_iter().chain(chats.iter().copied()) {
        let mut todo = vec![(0, root)];
        while let Some((depth, t)) = todo.pop() {
            if !seen.insert(t.id.as_str()) {
                continue;
            }
            out.push((depth, t));
            let mut kids: Vec<&ThreadInfo> = chats.iter().copied().filter(|k| up(k) == Some(t.id.as_str())).collect();
            kids.sort_by_key(|k| std::cmp::Reverse(k.created));
            todo.extend(kids.into_iter().map(|k| (depth + 1, k)));
        }
    }
    out
}

/// The rows of a long tree worth keeping: what is open or going on, then the newest, each with
/// what it hangs from.
fn brief<'a>(rows: &[(usize, &'a ThreadInfo)], open: Option<&str>, now: u64) -> Vec<(usize, &'a ThreadInfo)> {
    if rows.len() <= ROWS + 1 {
        return rows.to_vec();
    }
    let mut keep = vec![false; rows.len()];
    let mark = |i: usize, keep: &mut Vec<bool>| {
        keep[i] = true;
        let mut depth = rows[i].0;
        for j in (0..i).rev() {
            if rows[j].0 < depth {
                (keep[j], depth) = (true, rows[j].0);
            }
        }
    };
    mark(0, &mut keep);
    for (i, (_, t)) in rows.iter().enumerate() {
        if open == Some(t.id.as_str()) || Now::of(t, now).is_some() {
            mark(i, &mut keep);
        }
    }
    let mut newest: Vec<usize> = (0..rows.len()).collect();
    newest.sort_by_key(|&i| std::cmp::Reverse(rows[i].1.updated));
    for i in newest {
        if keep.iter().filter(|k| **k).count() >= ROWS {
            break;
        }
        mark(i, &mut keep);
    }
    rows.iter().zip(keep).filter(|(_, k)| *k).map(|(r, _)| *r).collect()
}

impl Cauldron {
    /// The coat of the bunny in thread `id`: an agent's own; a project's, in the threads you started;
    /// and in one that was opened for you, a coat of its own, so each of a project's threads is
    /// somebody.
    pub(super) fn coat_of(&self, id: &str) -> usize {
        let Threads::Ready(v) = &self.threads else { return 0 };
        let Some(t) = v.iter().find(|t| t.id == id) else { return self.bunny_now().map_or(0, |k| k.coat) };
        if let Some(a) = t.agent.as_deref().filter(|a| self.crew.roster.iter().any(|x| &x.id == a)) {
            return self.agent_coat(a);
        }
        let key = self.bunny_key(t, v);
        let base = self.bunnies().iter().find(|k| k.key == key).map_or(0, |k| k.coat);
        if t.side_of.is_none() {
            return base;
        }
        let mut sides: Vec<&ThreadInfo> = v.iter().filter(|x| x.side_of.is_some() && x.agent.is_none() && self.bunny_key(x, v) == key).collect();
        sides.sort_by_key(|x| (x.created, &x.id));
        dress_past(Some(base), &sides.iter().map(|x| x.id.as_str()).collect::<Vec<_>>()).get(id).copied().unwrap_or(base)
    }

    /// A shelf's name, which folds it, and its +.
    fn shelf(&self, i: usize, name: &'static str, n: usize, add: Stateful<Div>, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let key = format!("shelf:{name}");
        let shut = self.crew.folded.contains(&key);
        let hover = SharedString::from(format!("shelf-{i}"));
        div()
            .group(hover.clone())
            .h(px(32.))
            .mt(px(8.))
            .flex_none()
            .flex()
            .items_center()
            .child(
                div()
                    .id(("shelf", i))
                    .flex_1()
                    .h_full()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .pl(px(9.))
                    .cursor_pointer()
                    .font_family(PIXEL)
                    .text_size(px(12.5))
                    .text_color(c(pal.fg3))
                    .hover(|d| d.text_color(c(pal.fg2)))
                    .aria_label(name)
                    .aria_expanded(!shut)
                    .child(name)
                    .when(shut && n > 0, |d| d.child(n.to_string()))
                    .child(div().opacity(if shut { 1. } else { 0. }).group_hover(hover, |s| s.opacity(1.)).child(glyph(if shut { "chevron-right" } else { "chevron-down" }, 12., c(pal.fg3))))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.crew.folded.remove(&key) {
                            this.crew.folded.insert(key.clone());
                        }
                        cx.notify();
                    }))
                    .test_support(),
            )
            .child(add.mr(px(6.)).test_support())
            .into_any_element()
    }

    /// The sidebar: every bunny and what is going on now, the chief, then the two shelves, and under
    /// them those at rest and the archive.
    #[inline(never)]
    pub(super) fn crew_list(&self, w: f32, h: f32, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        if self.nav_at() == 1 {
            return self.roster_list(pal, cx);
        }
        let fg3 = c(pal.fg3);
        let now = backspace_core::chat::now_ms();
        let mut list = div().id("crew-list").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().gap(px(4.)).pb(px(8.));
        match &self.threads {
            Threads::Loading => list = list.child(div().p(px(8.)).text_size(px(12.5)).text_color(fg3).child("Waking the crew\u{2026}")),
            Threads::Error(e) => list = list.child(div().p(px(8.)).text_size(px(12.5)).text_color(c(pal.bad)).child(format!("Chats could not load: {e}"))),
            Threads::Ready(_) => {}
        }
        let here = self.bunny_now().map(|k| k.key).filter(|_| !self.crew_hiring());
        let bunnies = self.bunnies();
        let open = self.open.as_deref();
        let mut row = 0usize;

        // The chief: its main thread with what that opened. Its other chats are the single threads.
        let mut single: Vec<&ThreadInfo> = Vec::new();
        if let Some(k) = bunnies.iter().find(|k| k.key == CHIEF) {
            let main = Self::main_first(&k.chats).first().map(|t| t.id.clone());
            let all = tree(&k.chats, main.as_deref());
            let cut = all.iter().skip(1).position(|r| r.0 == 0).map_or(all.len(), |n| n + 1);
            let (own, rest) = all.split_at(cut);
            single = rest.iter().map(|r| r.1).collect();
            let on = own.iter().any(|r| open == Some(r.1.id.as_str()));
            let mine = Bunny { key: k.key.clone(), name: k.name.clone(), coat: k.coat, folder: None, chats: { let mut v: Vec<&ThreadInfo> = own.iter().map(|r| r.1).collect(); v.sort_by_key(|t| std::cmp::Reverse(t.updated)); v } };
            list = list.child(self.bunny_card(0, &mine, on, now, pal, cx));
            if on && own.len() > 1 && !self.crew.folded.contains(&k.key) {
                list = list.child(self.tree_rows(own, &k.key, k.coat, &mut row, now, pal, cx));
            }
        }

        let projects: Vec<(usize, &Bunny)> = bunnies.iter().enumerate().filter(|(_, k)| k.key.starts_with("dir:")).collect();
        let hire = self.tipped("crew-hire", round("crew-hire", "plus", "New project", pal), "New project, with its own bunny", Side::Below, pal, cx).on_click(cx.listener(|this, _, window, cx| this.crew_hire(window, cx)));
        list = list.child(self.shelf(0, "PROJECTS", projects.len(), hire, pal, cx));
        let hint = |t: &'static str| div().px(px(9.)).pb(px(4.)).text_size(px(12.5)).line_height(px(18.)).text_color(fg3).child(t);
        if projects.is_empty() && matches!(self.threads, Threads::Ready(_)) {
            list = list.child(hint("Work that takes several threads. It gets a folder and a bunny."));
        }
        let mut more = 0;
        if !self.crew.folded.contains("shelf:PROJECTS") {
            // Beside an open project only the newest few others show, so the threads stay in reach.
            let whole = self.crew.all.contains("shelf:PROJECTS");
            let shown: Vec<_> = projects.into_iter().filter(|(_, k)| !resting(k, here.as_deref() == Some(k.key.as_str()), now)).collect();
            let busy = |k: &Bunny| k.chats.iter().any(|t| Now::of(t, now).is_some_and(|n| n != Now::Finished));
            let mut closed = 0;
            for (i, k) in shown {
                let on = here.as_deref() == Some(k.key.as_str());
                closed += !on as usize;
                if !whole && !on && closed > OTHERS && !busy(k) {
                    more += 1;
                    continue;
                }
                list = list.child(self.bunny_card(i, k, on, now, pal, cx));
                if on && !self.crew.folded.contains(&k.key) && !k.chats.is_empty() {
                    let main = Self::main_first(&k.chats).first().map(|t| t.id.clone());
                    list = list.child(self.tree_rows(&tree(&k.chats, main.as_deref()), &k.key, k.coat, &mut row, now, pal, cx));
                }
            }
        }

        let whole = self.crew.all.contains("shelf:PROJECTS");
        if more > 0 || whole {
            list = list.child(self.more_row("projects-more", if whole { "Show fewer".into() } else { format!("{more} more") }, whole, "shelf:PROJECTS", pal, cx));
        }

        let add = self.tipped("crew-thread", round("crew-thread", "plus", "New thread", pal), "New thread", Side::Below, pal, cx).on_click(cx.listener(|this, _, window, cx| {
            this.settings = None;
            this.new_thread(window, cx);
        }));
        list = list.child(self.shelf(1, "THREADS", single.len(), add, pal, cx));
        if single.is_empty() && matches!(self.threads, Threads::Ready(_)) {
            list = list.child(hint("One question or one job, with no project."));
        } else if !self.crew.folded.contains("shelf:THREADS") {
            list = list.child(self.tree_rows(&tree(&single, None), "shelf:THREADS", 0, &mut row, now, pal, cx));
        }

        // Short windows give Now fewer rows, so some of the list is always there.
        let rows = (((h - 440.0) / 62.0).floor().clamp(3.0, 6.0)) as usize;
        let tool = |id: &'static str, icon: &'static str, label: &'static str| round(id, icon, label, pal).mb(px(8.));
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .pt(px(4.))
                    .child(self.crew_pill(w - 12.0 - 60.0, here.as_deref(), pal, cx))
                    .child(div().flex_1())
                    .child(self.tipped("crew-search", tool("crew-search", "search", "Search chats"), "Search chats", Side::Below, pal, cx).on_click(cx.listener(|this, _, window, cx| this.open_spotlight(window, cx))).test_support())
                    .child(self.tipped("crew-chat", tool("crew-chat", "message-square-plus", "New"), "New thread or project", Side::Below, pal, cx).on_click(cx.listener(|this, _, window, cx| {
                        this.settings = None;
                        this.new_thread(window, cx);
                    })).test_support()),
            )
            .children(self.crew_now(rows, pal, cx))
            .child(list.test_support())
            .child(self.crew_rest(h >= 700.0, here.as_deref(), pal, cx))
            .into_any_element()
    }

    /// One bunny's card. Closed with more threads than one, it is the top of a stack: their cards'
    /// edges peek out under it, each fainter than the last (Charles, 27 Dec).
    #[inline(never)]
    fn bunny_card(&self, i: usize, k: &Bunny, on: bool, now: u64, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let (fg, fg3) = (c(pal.fg), c(pal.fg3));
        let (face, state) = self.crew_mood(i, k, on, 16., now);
        let unread = k.chats.iter().any(|t| t.unread);
        let newest = k.chats.first().copied();
        let find = |s: Now| k.chats.iter().filter(move |t| Now::of(t, now) == Some(s)).copied().collect::<Vec<_>>();
        let (asks, works) = (find(Now::Asks), find(Now::Working));
        let folded = self.crew.folded.contains(&k.key);
        let says = match (&asks[..], &works[..]) {
            ([t, ..], _) => format!("{} asks you", t.title),
            (_, [t]) if !on || k.chats.len() == 1 => format!("{} is working", t.title),
            (_, [_, ..]) => format!("{} threads, {} working", k.chats.len(), works.len()),
            _ if on && k.chats.len() > 1 => format!("{} threads", k.chats.len()),
            _ => newest.map_or_else(|| "Nothing yet. Say hello.".to_string(), |t| if t.preview.trim().is_empty() { t.title.clone() } else { t.preview.lines().find(|l| !l.trim().is_empty()).unwrap_or("").to_string() }),
        };
        let asks = asks.first().map(|t| t.id.clone());
        let (key, folder) = (k.key.clone(), k.folder.clone());
        // It opens where you are waited for, else on its main thread.
        let first = asks.clone().or_else(|| Self::main_first(&k.chats).first().map(|t| t.id.clone()));
        let under = if on && !folded { 0 } else { k.chats.len().saturating_sub(1).min(2) };
        let tone = |a: f32| super::thread::mix(pal.frame, pal.fg, a);
        // Closed ones are lower, so more of them and of the threads under them fit.
        let tall = if on || k.key == CHIEF { 56.0 } else { 48.0 };
        let edge = |n: usize| {
            let (inset, rim, a) = [(9.0, 0.24, 0.15), (19.0, 0.15, 0.09)][n];
            div()
                .absolute()
                .left(px(inset))
                .right(px(inset))
                .top(px(20.))
                .h(px(tall - 20.0 + PEEK * (n + 1) as f32))
                .rounded_b(px(12.))
                .border_1()
                .border_color(tone(rim))
                .bg(linear_gradient(180., linear_color_stop(tone(a), 0.6), linear_color_stop(tone(a * 0.3), 1.)))
        };
        let card = div()
            .id(("bunny", i))
            .h(px(tall))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(11.))
            .pr(px(12.))
            .rounded(px(13.))
            .border_1()
            .border_color(if under > 0 { tone(0.12) } else if on { ca(pal.fg, 0.07) } else { gpui_kit::transparent_black() })
            .when(under > 0, |d| d.bg(linear_gradient(180., linear_color_stop(tone(0.035), 0.), linear_color_stop(tone(0.07), 1.))))
            .when(on, |d| d.bg(linear_gradient(90., linear_color_stop(ca(pal.fg, 0.02), 0.), linear_color_stop(ca(pal.fg, 0.05), 1.))))
            .when(!on, |d| d.hover(|d| d.bg(if under > 0 { tone(0.09) } else { ca(pal.fg, 0.035) })))
            .overflow_hidden()
            .cursor_pointer()
            .aria_label(format!("{}, {says}", k.name))
            .aria_selected(on)
            .child(img(art(k.coat, face, true)).size(px(tall)).flex_none().rounded_tl(px(12.)).rounded_bl(px(12.)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .child(div().min_w_0().truncate().font_family(PIXEL).text_size(px(14.)).line_height(px(18.)).text_color(if on { fg } else { c(pal.fg2) }).child(k.name.to_uppercase()))
                            .children(state)
                            .child(div().ml_auto().flex_none().text_size(px(12.5)).text_color(fg3).child(newest.map_or_else(String::new, |t| ago(t.updated, now)))),
                    )
                    .child(div().truncate().text_size(px(13.)).line_height(px(18.)).text_color(if asks.is_some() { said(AMBER, pal) } else if on || unread { fg } else { fg3 }).child(says)),
            )
            .when_some(asks, |d, id| d.on_hover(cx.listener(move |this, h: &bool, window, cx| this.ask_hover(id.clone(), *h, window, cx))))
            .when_some(newest, |d, t| d.on_drag(super::sidechat::ChatDrag::new(t), super::sidechat::drag_chip(k.coat, pal, cx)))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.settings = None;
                let paged = this.paged();
                this.usage_page = false;
                this.section = 0;
                if on && this.open.is_some() && !paged {
                    if !this.crew.folded.remove(&key) {
                        this.crew.folded.insert(key.clone());
                    }
                } else if let Some(id) = first.clone() {
                    this.crew.folded.remove(&key);
                    this.open_thread(id);
                } else {
                    this.crew.cur = Some(key.clone());
                    this.start.folder = folder.clone();
                    this.crew_new_chat(window, cx);
                }
                cx.notify();
            }))
            .test_support();
        div().relative().flex_none().pb(px(PEEK * under as f32)).children((0..under).rev().map(edge)).child(card).into_any_element()
    }

    /// Threads under one another as they were started, joined by lines. `row` numbers them down the
    /// whole sidebar.
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn tree_rows(&self, all: &[(usize, &ThreadInfo)], key: &str, coat: usize, row: &mut usize, now: u64, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let (fg, fg3) = (c(pal.fg), c(pal.fg3));
        let whole = self.crew.all.contains(key);
        let rows = if whole { all.to_vec() } else { brief(all, self.open.as_deref(), now) };
        let line = ca(pal.fg, 0.17);
        let mut col = div().flex().flex_col().flex_none().pb(px(3.));
        for (i, &(depth, t)) in rows.iter().enumerate() {
            let open = self.open.as_deref() == Some(t.id.as_str());
            let state = Now::of(t, now);
            let (id, menu, over) = (t.id.clone(), t.id.clone(), t.id.clone());
            let x = |level: usize| 13.0 + STEP * level as f32;
            // Whether the line at `level` goes on to a row further down.
            let more = |level: usize| rows[i + 1..].iter().find(|r| r.0 <= level).is_some_and(|r| r.0 == level);
            let mut lines = div().absolute().inset_0();
            for level in 1..=depth {
                let at = x(level - 1) + 3.0;
                if level == depth {
                    lines = lines.child(div().absolute().left(px(at)).top_0().w(px(9.)).h(px(ROW_H / 2.0)).border_l_1().border_b_1().rounded_bl(px(5.)).border_color(line));
                }
                if more(level) {
                    lines = lines.child(div().absolute().left(px(at)).top_0().w(px(1.)).h(px(ROW_H)).bg(line));
                }
            }
            let (word, tone) = match state {
                Some(Now::Asks) => ("asks".to_string(), said(AMBER, pal)),
                Some(Now::Failed) => ("failed".to_string(), said(RED, pal)),
                Some(Now::Working) => ("working".to_string(), said(BLUE, pal)),
                _ => (ago(t.updated, now), fg3),
            };
            let dot = state.map_or(ca(pal.fg, 0.22), Now::tone);
            col = col.child(
                div().relative().h(px(ROW_H)).flex_none().child(lines).child(
                    div()
                        .id(("bunny-chat", *row))
                        .absolute()
                        .left(px(x(depth) - 8.0))
                        .right_0()
                        .top(px(1.))
                        .h(px(ROW_H - 2.0))
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .pl(px(8.))
                        .pr(px(11.))
                        .rounded(px(9.))
                        .when(open, |d| d.bg(ca(pal.fg, 0.1)))
                        .when(!open, |d| d.hover(|d| d.bg(ca(pal.fg, 0.06))))
                        .cursor_pointer()
                        .text_size(px(13.))
                        .text_color(if open || state.is_some() { fg } else { c(pal.fg2) })
                        .aria_label(format!("{}, {word}", t.title))
                        .aria_selected(open)
                        .child(div().size(px(7.)).flex_none().rounded_full().bg(dot))
                        .child(div().flex_1().min_w_0().truncate().child(t.title.clone()))
                        .child(div().flex_none().text_size(px(12.)).text_color(tone).child(word))
                        .when(matches!(state, Some(Now::Asks | Now::Failed | Now::Finished)), |d| d.on_hover(cx.listener(move |this, h: &bool, window, cx| this.ask_hover(over.clone(), *h, window, cx))))
                        .on_drag(super::sidechat::ChatDrag::new(t), super::sidechat::drag_chip(coat, pal, cx))
                        .on_mouse_down(MouseButton::Right, cx.listener(move |this, ev: &MouseDownEvent, _, cx| this.open_stream_menu(menu.clone(), ev.position, cx)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.settings = None;
                            this.section = 0;
                            this.open_thread(id.clone());
                            cx.notify();
                        }))
                        .test_support(),
                ),
            );
            *row += 1;
        }
        if whole && all.len() > ROWS + 1 || rows.len() < all.len() {
            col = col.child(self.more_row(("bunny-all", *row), if whole { "Show fewer".into() } else { format!("Show all {}", all.len()) }, whole, key, pal, cx));
        }
        col.into_any_element()
    }

    /// The row that shows the rest of a list, or less of it again.
    fn more_row(&self, id: impl Into<ElementId>, label: String, whole: bool, key: &str, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let key = key.to_string();
        div()
            .id(id)
            .h(px(27.))
            .flex_none()
            .pl(px(12.))
            .flex()
            .items_center()
            .gap(px(7.))
            .rounded(px(9.))
            .cursor_pointer()
            .hover(|d| d.bg(ca(pal.fg, 0.04)))
            .text_size(px(12.5))
            .text_color(c(pal.fg3))
            .child(glyph(if whole { "chevron-up" } else { "chevron-down" }, 12., c(pal.fg3)))
            .child(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.crew.all.remove(&key) {
                    this.crew.all.insert(key.clone());
                }
                cx.notify();
            }))
            .test_support()
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{threads, tree, ThreadInfo};

    #[test]
    fn a_tree_has_every_thread_once_under_the_one_that_opened_it() {
        let t = |id: &str, side_of: Option<&str>, under: Option<&str>, at: u64| ThreadInfo { side_of: side_of.map(Into::into), under: under.map(Into::into), created: at, updated: at, ..threads::sample(id, id) };
        let all = [
            t("helper", Some("main"), Some("side"), 3),
            t("side", Some("main"), None, 2),
            t("main", None, None, 1),
            // What opened these is archived or deleted, or (a damaged file) they name each other.
            t("orphan", Some("gone"), Some("gone too"), 4),
            t("half", Some("main"), Some("gone"), 5),
            t("x", Some("y"), None, 6),
            t("y", Some("x"), None, 7),
        ];
        let got: Vec<(usize, &str)> = tree(&all.iter().collect::<Vec<_>>(), Some("main")).into_iter().map(|(d, t)| (d, t.id.as_str())).collect();
        assert_eq!(got, [(0, "main"), (1, "side"), (2, "helper"), (1, "half"), (0, "orphan"), (0, "x"), (1, "y")]);
    }
}
