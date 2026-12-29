//! The Crew's sidebar (Charles, 28 Dec: "a perfect mix of our work and having less information"):
//! the threads at work, what waits on you, the projects as a grid of bunnies, the threads of the open
//! one nested as they were started, those at rest, the single threads, and at the foot the archive.

use super::crew::{ago, art, dress_past, round, Bunny, CHIEF, PIXEL};
use super::crewside::{resting, said, Now, AMBER, BLUE, RED};
use super::*;
use gpui_kit::prelude::FluentBuilder;
use std::collections::HashSet;

/// Rows a tree shows before "Show all", not counting those that need no hiding.
const ROWS: usize = 6;
/// The same, of the single threads.
const SINGLE: usize = 3;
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

/// `rows` without those at work, which have their own list; one that others hang from stays.
fn quiet<'a>(rows: &[(usize, &'a ThreadInfo)], now: u64) -> Vec<(usize, &'a ThreadInfo)> {
    let mut out: Vec<(usize, &ThreadInfo)> = Vec::new();
    for r in rows.iter().rev() {
        if Now::of(r.1, now) != Some(Now::Working) || out.last().is_some_and(|k| k.0 > r.0) {
            out.push(*r);
        }
    }
    out.reverse();
    out
}

/// A part's name, with a line that runs out beside it.
pub(super) fn rule(name: String, tone: Hsla, pal: &'static Palette) -> Div {
    div().h(px(30.)).mt(px(10.)).flex_none().flex().items_center().gap(px(11.)).pl(px(9.)).pr(px(11.)).font_family(PIXEL).text_size(px(12.5)).text_color(tone).child(div().min_w_0().truncate().child(name)).child(div().flex_1().min_w(px(20.)).h(px(1.)).bg(linear_gradient(90., linear_color_stop(ca(pal.fg, 0.16), 0.), linear_color_stop(ca(pal.fg, 0.03), 1.))))
}

/// The rows of a long tree worth keeping: what is open or going on, then the newest, each with
/// what it hangs from.
fn brief<'a>(rows: &[(usize, &'a ThreadInfo)], most: usize, open: Option<&str>, now: u64) -> Vec<(usize, &'a ThreadInfo)> {
    if rows.len() <= most + 1 {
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
        if keep.iter().filter(|k| **k).count() >= most {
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

    /// The sidebar: what waits on you, the chief, the projects, the single threads.
    #[inline(never)]
    pub(super) fn crew_list(&self, h: f32, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        if self.nav_at() == 1 {
            return self.roster_list(pal, cx);
        }
        let fg3 = c(pal.fg3);
        let now = backspace_core::chat::now_ms();
        let hint = |t: String| div().px(px(9.)).py(px(4.)).text_size(px(12.5)).line_height(px(18.)).text_color(fg3).child(t);
        let bunnies = self.bunnies();
        let here = self.bunny_now().map(|k| k.key).filter(|_| !self.crew_hiring());
        let on = |k: &Bunny| here.as_deref() == Some(k.key.as_str());
        let mut list = div().id("crew-list").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().pb(px(10.));
        match &self.threads {
            Threads::Loading => list = list.child(hint("Waking the crew\u{2026}".into())),
            Threads::Error(e) => list = list.child(hint(format!("Chats could not load: {e}")).text_color(c(pal.bad))),
            Threads::Ready(_) => {}
        }
        list = list.children(self.crew_works(pal, cx));
        list = list.children(self.crew_now(here.as_deref().unwrap_or(""), pal, cx));
        let mut row = 0usize;

        // The single threads are the chief's, the main chat always first, with what it opened.
        let mut single: Vec<(usize, &ThreadInfo)> = Vec::new();
        if let Some(k) = bunnies.iter().find(|k| k.key == CHIEF) {
            let main = Self::main_first(&k.chats).first().map(|t| t.id.clone());
            single = quiet(&tree(&k.chats, main.as_deref()), now);
        }

        let add = self.tipped("crew-hire", round("crew-hire", "plus", "New project", pal), "New project", Side::Below, pal, cx).on_click(cx.listener(|this, _, window, cx| this.crew_hire(window, cx)));
        list = list.child(self.shelf("PROJECTS", add, pal));
        let projects: Vec<(usize, &Bunny)> = bunnies.iter().enumerate().filter(|(_, k)| k.key.starts_with("dir:")).collect();
        if projects.is_empty() && matches!(self.threads, Threads::Ready(_)) {
            list = list.child(hint("Work that takes several threads. It gets a folder and a bunny.".into()));
        }
        let whole = self.crew.all.contains("projects");
        let room = if h >= 1000.0 { 9 } else { 6 };
        // The latest ones, and always the open one. Each keeps its place, by when it began: a grid is
        // learnt by where things are.
        let mut awake: Vec<(usize, &Bunny)> = projects.into_iter().filter(|(_, k)| !resting(k, on(k), now)).collect();
        let closed = awake.len();
        awake.sort_by_key(|(_, k)| (!on(k), std::cmp::Reverse(k.chats.iter().map(|t| t.updated).max())));
        if !whole {
            awake.truncate(room);
        }
        let hidden = closed - awake.len();
        awake.sort_by_key(|(_, k)| k.chats.iter().map(|t| t.created).min());
        let mut grid = div().id("crew-grid").flex_none().flex().flex_wrap();
        for (i, k) in awake {
            grid = grid.child(self.bunny_tile(i, k, on(k), now, pal, cx));
        }
        list = list.child(grid.test_support());
        if hidden > 0 || whole && closed > room {
            list = list.child(self.more_row("projects-more", if whole { "Show fewer".into() } else { format!("{hidden} more") }, whole, "projects", pal, cx));
        }

        if let Some(k) = bunnies.iter().find(|k| on(k) && k.key != CHIEF) {
            let main = Self::main_first(&k.chats).first().map(|t| t.id.clone());
            let rows = quiet(&tree(&k.chats, main.as_deref()), now);
            list = list.child(rule(k.name.to_uppercase(), c(pal.fg3), pal)).child(self.tree_rows(&rows, &k.key, ROWS, k.coat, &mut row, now, pal, cx));
        }

        let add = self.tipped("crew-thread", round("crew-thread", "plus", "New thread", pal), "New thread", Side::Below, pal, cx).on_click(cx.listener(|this, _, window, cx| {
            this.settings = None;
            this.new_thread(window, cx);
        }));
        list = list.children(self.crew_resting(here.as_deref(), pal, cx));
        list = list.child(self.shelf("THREADS", add, pal));
        if single.is_empty() && matches!(self.threads, Threads::Ready(_)) {
            list = list.child(hint("One question or one job, with no project.".into()));
        } else {
            list = list.child(self.tree_rows(&single, "single", SINGLE, 0, &mut row, now, pal, cx));
        }

        div().flex_1().min_h_0().flex().flex_col().pt(px(4.)).child(list.test_support()).child(self.crew_rest(h >= 700.0, pal, cx)).into_any_element()
    }

    /// A shelf's name and its +.
    fn shelf(&self, name: &'static str, add: Stateful<Div>, pal: &'static Palette) -> AnyElement {
        div().h(px(30.)).mt(px(14.)).flex_none().flex().items_center().pl(px(9.)).pr(px(2.)).font_family(PIXEL).text_size(px(12.5)).text_color(c(pal.fg3)).child(div().flex_1().child(name)).child(add.test_support()).into_any_element()
    }

    /// One project's tile: its bunny over its name, with how it stands at the corner (Charles, 28 Dec,
    /// from Capy's captains): a dot that asks or failed, or three dots at work.
    fn bunny_tile(&self, i: usize, k: &Bunny, on: bool, now: u64, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        const FACE: f32 = 50.0;
        let (face, _) = self.crew_mood(i, k, on, 8., now);
        let state = k.chats.iter().filter_map(|t| Now::of(t, now)).min();
        let works = k.chats.iter().filter(|t| Now::of(t, now) == Some(Now::Working)).count();
        let asks = k.chats.iter().find(|t| Now::of(t, now) == Some(Now::Asks)).map(|t| t.id.clone());
        let first = asks.clone().or_else(|| Self::main_first(&k.chats).first().map(|t| t.id.clone()));
        let (key, folder, asks) = (k.key.clone(), k.folder.clone(), asks.filter(|_| !on));
        let ring = |d: Div| d.border_2().border_color(c(pal.frame));
        let mark = state.map(|s| {
            let at = div().absolute().right(px(-5.)).bottom(px(-2.)).rounded_full();
            if s == Now::Working {
                ring(at.h(px(16.)).px(px(4.)).flex().items_center().gap(px(2.)).bg(s.tone())).children((0..3).map(|_| div().size(px(3.)).rounded_full().bg(gpui::white())))
            } else {
                ring(at.size(px(15.)).bg(s.tone()))
            }
        });
        // At work besides what the corner says.
        let count = (works > 0 && (works > 1 || state != Some(Now::Working))).then(|| div().absolute().right(px(-9.)).top(px(-1.)).h(px(17.)).px(px(6.)).flex().items_center().rounded_full().bg(super::thread::mix(pal.frame, pal.fg, 0.15)).text_size(px(11.)).text_color(c(pal.fg2)).child(works.to_string()));
        div()
            .id(("bunny", i))
            .w(gpui::relative(1. / 3.))
            .h(px(88.))
            .p(px(2.))
            .cursor_pointer()
            .aria_label(if works > 0 { format!("{}, {works} working", k.name) } else { k.name.clone() })
            .aria_selected(on)
            .child(
                div()
                    .size_full()
                    .px(px(4.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(5.))
                    .rounded(px(13.))
                    .when(on, |d| d.bg(ca(pal.fg, 0.09)))
                    .when(!on, |d| d.hover(|d| d.bg(ca(pal.fg, 0.05))))
                    .child(div().relative().size(px(FACE)).flex_none().child(img(art(k.coat, face, true)).size(px(FACE)).rounded(px(11.))).children(mark).children(count))
                    .child(div().w_full().truncate().text_center().text_size(px(13.)).line_height(px(17.)).text_color(if on { c(pal.fg) } else { c(pal.fg2) }).child(k.name.clone())),
            )
            .when_some(asks, |d, id| d.on_hover(cx.listener(move |this, h: &bool, window, cx| this.ask_hover(id.clone(), *h, window, cx))))
            .on_click(cx.listener(move |this, _, window, cx| this.crew_go(key.clone(), first.clone(), folder.clone(), window, cx)))
            .test_support()
            .into_any_element()
    }

    /// Threads under one another as they were started, joined by lines. `row` numbers them down the
    /// whole sidebar.
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn tree_rows(&self, all: &[(usize, &ThreadInfo)], key: &str, most: usize, coat: usize, row: &mut usize, now: u64, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let (fg, fg3) = (c(pal.fg), c(pal.fg3));
        let whole = self.crew.all.contains(key);
        let rows = if whole { all.to_vec() } else { brief(all, most, self.open.as_deref(), now) };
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
        if whole && all.len() > most + 1 || rows.len() < all.len() {
            col = col.child(self.more_row(("bunny-all", *row), if whole { "Show fewer".into() } else { format!("Show all {}", all.len()) }, whole, key, pal, cx));
        }
        col.into_any_element()
    }

    /// The row that shows the rest of a list, or less of it again.
    pub(super) fn more_row(&self, id: impl Into<ElementId>, label: String, whole: bool, key: &str, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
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
