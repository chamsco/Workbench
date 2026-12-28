//! The Crew's sidebar (Charles, 28 Dec: "a perfect mix of our work and having less information"): one
//! list of names. A thing is said once and in one line; only what waits on you, or is at work, has a
//! mark; and only the project you are in shows its threads, nested as they were started.

use super::crew::{art, dress_past, round, Bunny, CHIEF, PIXEL};
use super::crewside::{resting, said, Now, AMBER, BLUE, RED};
use super::*;
use gpui_kit::prelude::FluentBuilder;
use std::collections::HashSet;

/// Rows a tree shows before "Show all", not counting those that need no hiding.
const ROWS: usize = 6;
/// Projects and single threads shown before "n more".
const PROJECTS: usize = 5;
const SINGLE: usize = 3;
/// One level in.
const STEP: f32 = 18.0;
const ROW_H: f32 = 31.0;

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

/// A tree without its first thread, whose row is the bunny's own: what that opened moves up a level.
fn under<'a>(rows: &[(usize, &'a ThreadInfo)]) -> Vec<(usize, &'a ThreadInfo)> {
    let own = rows.iter().skip(1).position(|r| r.0 == 0).map_or(rows.len(), |n| n + 1);
    rows.iter().enumerate().skip(1).map(|(i, r)| (if i < own { r.0 - 1 } else { r.0 }, r.1)).collect()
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
        list = list.children(self.crew_now(here.as_deref().unwrap_or(""), pal, cx));
        let mut row = 0usize;
        let branch = |rows: AnyElement| div().flex_none().pl(px(13.)).pb(px(4.)).child(rows);

        // The chief: its main thread with what that opened. Its other chats are the single threads.
        let mut single: Vec<&ThreadInfo> = Vec::new();
        if let Some(k) = bunnies.iter().find(|k| k.key == CHIEF) {
            let main = Self::main_first(&k.chats).first().map(|t| t.id.clone());
            let all = tree(&k.chats, main.as_deref());
            let cut = all.iter().skip(1).position(|r| r.0 == 0).map_or(all.len(), |n| n + 1);
            let (own, rest) = all.split_at(cut);
            single = rest.iter().map(|r| r.1).collect();
            let lit = own.iter().any(|r| self.open.as_deref() == Some(r.1.id.as_str()));
            list = list.child(self.bunny_row(0, k, lit, now, pal, cx));
            if lit && own.len() > 1 {
                list = list.child(branch(self.tree_rows(&under(own), &k.key, k.coat, &mut row, now, pal, cx)));
            }
        }

        let add = self.tipped("crew-hire", round("crew-hire", "plus", "New project", pal), "New project", Side::Below, pal, cx).on_click(cx.listener(|this, _, window, cx| this.crew_hire(window, cx)));
        list = list.child(self.shelf("PROJECTS", add, pal));
        let mut projects: Vec<(usize, &Bunny)> = bunnies.iter().enumerate().filter(|(_, k)| k.key.starts_with("dir:")).collect();
        projects.sort_by_key(|(_, k)| resting(k, on(k), now));
        if projects.is_empty() && matches!(self.threads, Threads::Ready(_)) {
            list = list.child(hint("Work that takes several threads. It gets a folder and a bunny.".into()));
        }
        let whole = self.crew.all.contains("projects");
        let n = projects.len();
        let mut hidden = 0;
        for (at, (i, k)) in projects.into_iter().enumerate() {
            // Those at rest wait under "more", as do the oldest of many. The open one never does.
            if !whole && !on(k) && (at >= PROJECTS || resting(k, false, now)) {
                hidden += 1;
                continue;
            }
            list = list.child(self.bunny_row(i, k, on(k), now, pal, cx));
            if on(k) && k.chats.len() > 1 {
                let main = Self::main_first(&k.chats).first().map(|t| t.id.clone());
                list = list.child(branch(self.tree_rows(&under(&tree(&k.chats, main.as_deref())), &k.key, k.coat, &mut row, now, pal, cx)));
            }
        }
        if hidden > 0 || whole && n > PROJECTS {
            list = list.child(self.more_row("projects-more", if whole { "Show fewer".into() } else { format!("{hidden} more") }, whole, "projects", pal, cx));
        }

        let add = self.tipped("crew-thread", round("crew-thread", "plus", "New thread", pal), "New thread", Side::Below, pal, cx).on_click(cx.listener(|this, _, window, cx| {
            this.settings = None;
            this.new_thread(window, cx);
        }));
        list = list.child(self.shelf("THREADS", add, pal));
        single.sort_by_key(|t| std::cmp::Reverse(t.updated));
        let whole = self.crew.all.contains("single");
        let open = single.iter().position(|t| self.open.as_deref() == Some(t.id.as_str()));
        let shown: Vec<(usize, &ThreadInfo)> = single.iter().enumerate().filter(|(i, _)| whole || *i < SINGLE || open == Some(*i)).map(|(_, t)| (0, *t)).collect();
        if single.is_empty() && matches!(self.threads, Threads::Ready(_)) {
            list = list.child(hint("One question or one job, with no project.".into()));
        } else {
            list = list.child(self.tree_rows(&shown, "single-rows", 0, &mut row, now, pal, cx));
        }
        if shown.len() < single.len() || whole && single.len() > SINGLE {
            list = list.child(self.more_row("single-more", if whole { "Show fewer".into() } else { format!("{} more", single.len() - shown.len()) }, whole, "single", pal, cx));
        }

        let find = div()
            .id("crew-search")
            .h(px(32.))
            .mt(px(4.))
            .mb(px(8.))
            .flex_none()
            .px(px(11.))
            .flex()
            .items_center()
            .gap(px(9.))
            .rounded(px(10.))
            .bg(ca(pal.fg, 0.04))
            .hover(|d| d.bg(ca(pal.fg, 0.07)))
            .cursor_pointer()
            .text_size(px(13.))
            .text_color(fg3)
            .aria_label("Search chats")
            .child(glyph("search", 13., fg3))
            .child("Search")
            .on_click(cx.listener(|this, _, window, cx| this.open_spotlight(window, cx)))
            .test_support();
        let away = div()
            .id("crew-archive")
            .h(px(32.))
            .flex_none()
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(10.))
            .rounded(px(9.))
            .cursor_pointer()
            .hover(|d| d.bg(ca(pal.fg, 0.04)))
            .text_size(px(12.5))
            .text_color(fg3)
            .aria_expanded(self.archive_open)
            .child(glyph("archive", 13., fg3))
            .child("Archived")
            .on_click(cx.listener(|this, _, _, cx| {
                this.archive_open = !this.archive_open;
                cx.notify();
            }))
            .test_support();
        div().flex_1().min_h_0().flex().flex_col().child(find).child(list.test_support()).children(self.crew_away(h >= 700.0, pal, cx)).child(away).into_any_element()
    }

    /// A shelf's name and its +.
    fn shelf(&self, name: &'static str, add: Stateful<Div>, pal: &'static Palette) -> AnyElement {
        div().h(px(30.)).mt(px(14.)).flex_none().flex().items_center().pl(px(9.)).pr(px(2.)).font_family(PIXEL).text_size(px(12.5)).text_color(c(pal.fg3)).child(div().flex_1().child(name)).child(add.test_support()).into_any_element()
    }

    /// A bunny in one line, which is its main thread's too: its face, its name, and a dot while
    /// something there is at work. What waits on you is said above the list, or, in the open one, here
    /// and among its threads.
    fn bunny_row(&self, i: usize, k: &Bunny, on: bool, now: u64, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let (face, _) = self.crew_mood(i, k, on, 8., now);
        let main = Self::main_first(&k.chats).first().copied();
        let open = on && main.is_some_and(|t| self.open.as_deref() == Some(t.id.as_str()));
        let word = main.filter(|_| on).and_then(|t| match Now::of(t, now)? {
            Now::Asks => Some(("asks", said(AMBER, pal))),
            Now::Failed => Some(("failed", said(RED, pal))),
            Now::Working => Some(("working", said(BLUE, pal))),
            Now::Finished => None,
        });
        let works = !on && k.chats.iter().any(|t| Now::of(t, now) == Some(Now::Working));
        let first = main.map(|t| t.id.clone());
        let (key, folder, newest) = (k.key.clone(), k.folder.clone(), k.chats.first().copied());
        div()
            .id(("bunny", i))
            .h(px(36.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(10.))
            .pl(px(7.))
            .pr(px(11.))
            .rounded(px(10.))
            .hover(|d| d.bg(ca(pal.fg, 0.05)))
            .when(open, |d| d.bg(ca(pal.fg, 0.1)))
            .cursor_pointer()
            .text_size(px(14.))
            .text_color(if on { c(pal.fg) } else { c(pal.fg2) })
            .aria_label(if works { format!("{}, working", k.name) } else { k.name.clone() })
            .aria_selected(on)
            .child(img(art(k.coat, face, true)).size(px(26.)).flex_none().rounded(px(7.)))
            .child(div().flex_1().min_w_0().truncate().when(on, |d| d.font_weight(FontWeight::MEDIUM)).child(k.name.clone()))
            .children(word.map(|(w, tone)| div().flex_none().text_size(px(12.)).text_color(tone).child(w)))
            .when(works, |d| d.child(div().size(px(7.)).flex_none().rounded_full().bg(said(BLUE, pal))))
            .when_some(newest, |d, t| d.on_drag(super::sidechat::ChatDrag::new(t), super::sidechat::drag_chip(k.coat, pal, cx)))
            .on_click(cx.listener(move |this, _, window, cx| this.crew_go(key.clone(), first.clone(), folder.clone(), window, cx)))
            .test_support()
            .into_any_element()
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
                // A quiet one says nothing: its name is enough.
                _ => (String::new(), fg3),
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
                        .aria_label(if word.is_empty() { t.title.clone() } else { format!("{}, {word}", t.title) })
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
