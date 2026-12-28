//! The Crew's sidebar (Charles, 28 Dec: two shelves were "WAYY too charged", so "Rail of projects"):
//! the bunnies on a rail, and beside it only the one you are with: its threads, nested as they were
//! started (the main one, what it opened, and their helpers). The single threads are the chief's.

use super::crew::{dress_past, round, CHIEF, PIXEL, RAIL};
use super::crewside::{said, Now, AMBER, BLUE, RED};
use super::*;
use gpui_kit::prelude::FluentBuilder;
use std::collections::HashSet;

/// Rows a tree shows before "Show all", not counting those that need no hiding.
const ROWS: usize = 12;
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

    /// The sidebar: the rail, and the threads of the bunny you are with.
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
        let k = bunnies.iter().find(|k| here.as_deref() == Some(k.key.as_str())).or_else(|| bunnies.iter().find(|k| k.key == CHIEF));
        let mut list = div().id("crew-list").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().pb(px(8.));
        match &self.threads {
            Threads::Loading => list = list.child(hint("Waking the crew\u{2026}".into())),
            Threads::Error(e) => list = list.child(hint(format!("Chats could not load: {e}")).text_color(c(pal.bad))),
            Threads::Ready(_) => {}
        }
        if let Some(k) = k {
            let main = Self::main_first(&k.chats).first().map(|t| t.id.clone());
            let all = tree(&k.chats, main.as_deref());
            // The chief's first is its main thread, with what that opened. Its others are the single threads.
            let cut = if k.key == CHIEF { all.iter().skip(1).position(|r| r.0 == 0).map_or(all.len(), |n| n + 1) } else { all.len() };
            let (own, single) = all.split_at(cut);
            let mut row = 0usize;
            if own.is_empty() && matches!(self.threads, Threads::Ready(_)) {
                list = list.child(hint("Nothing yet. Say hello.".into()));
            }
            list = list.child(self.tree_rows(own, &k.key, k.coat, &mut row, now, pal, cx));
            if !single.is_empty() {
                list = list
                    .child(div().pl(px(9.)).pt(px(16.)).pb(px(6.)).font_family(PIXEL).text_size(px(12.5)).text_color(fg3).child("THREADS"))
                    .child(self.tree_rows(single, "threads", k.coat, &mut row, now, pal, cx));
            }
        }
        let tool = |id: &'static str, icon: &'static str, label: &'static str| round(id, icon, label, pal);
        let head = div()
            .h(px(40.))
            .flex_none()
            .flex()
            .items_center()
            .pl(px(9.))
            .child(div().flex_1().min_w_0().truncate().font_family(PIXEL).text_size(px(15.)).text_color(c(pal.fg)).child(k.map_or_else(String::new, |k| k.name.to_uppercase())))
            .child(self.tipped("crew-search", tool("crew-search", "search", "Search chats"), "Search chats", Side::Below, pal, cx).on_click(cx.listener(|this, _, window, cx| this.open_spotlight(window, cx))).test_support())
            .child(self.tipped("crew-chat", tool("crew-chat", "plus", "New thread"), "New thread here", Side::Below, pal, cx).on_click(cx.listener(|this, _, window, cx| this.crew_new_chat(window, cx))).test_support());
        let away = div()
            .id("crew-archive")
            .size(px(32.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .cursor_pointer()
            .hover(|d| d.bg(ca(pal.fg, 0.07)))
            .aria_label("Archived")
            .aria_expanded(self.archive_open)
            .child(glyph("archive", 14., if self.archive_open { c(pal.fg) } else { fg3 }));
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .child(
                div()
                    .w(px(RAIL))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .items_center()
                    .pt(px(4.))
                    .pb(px(6.))
                    .border_r_1()
                    .border_color(ca(pal.fg, 0.06))
                    .child(self.crew_rail_list(true, pal, cx))
                    .child(self.tipped("crew-archive", away, "Archived chats", Side::Right, pal, cx).on_click(cx.listener(|this, _, _, cx| {
                        this.archive_open = !this.archive_open;
                        cx.notify();
                    })).test_support()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .pl(px(6.))
                    .child(head)
                    .children(self.crew_now(k.map_or("", |k| k.key.as_str()), pal, cx))
                    .child(list.test_support())
                    .children(self.crew_away(h >= 700.0, pal, cx)),
            )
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
