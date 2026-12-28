//! What stands round the threads in the Crew's sidebar: one line for what waits on you with the other
//! bunnies, and the archive.

use super::crew::{ago, art, leaf, Bunny, CHIEF, PIXEL};
use super::*;
use gpui_kit::prelude::FluentBuilder;
use std::time::Instant;

const HOUR: u64 = 3_600_000;
/// How long a question or a failure you have seen stays in Now.
const WAITS: u64 = 72 * HOUR;
pub(super) const AMBER: u32 = 0xffb347;
pub(super) const RED: u32 = 0xff6b6b;
pub(super) const BLUE: u32 = 0x7aa5ff;

/// A state's colour as text: deeper on the light theme, where the bright one does not read.
pub(super) fn said(col: u32, pal: &Palette) -> Hsla {
    let dark = pal.panel.0 < 0x80;
    c(Rgb::hex(match col {
        AMBER if !dark => 0xa85b00,
        RED if !dark => 0xc93636,
        BLUE if !dark => 0x2f63d6,
        other => other,
    }))
}
pub(super) const GREEN: u32 = 0x7be495;

/// Why a chat is in Now, the most pressing first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) enum Now {
    Asks,
    Failed,
    Finished,
    Working,
}

impl Now {
    pub(super) fn of(t: &ThreadInfo, now: u64) -> Option<Now> {
        let recent = t.unread || now.saturating_sub(t.updated) < WAITS;
        match threads::Status::of(t)? {
            threads::Status::Working => Some(Now::Working),
            threads::Status::Failed if recent => Some(Now::Failed),
            threads::Status::Input if recent => Some(Now::Asks),
            threads::Status::Done => Some(Now::Finished),
            _ => None,
        }
    }

    pub(super) fn tone(self) -> Hsla {
        c(Rgb::hex(match self {
            Now::Asks => AMBER,
            Now::Failed => RED,
            Now::Finished => GREEN,
            Now::Working => BLUE,
        }))
    }
}

/// Nothing going on there and a day since the last word: it rests at the end of the rail, faded. The chief never does.
pub(super) fn resting(k: &Bunny, on: bool, now: u64) -> bool {
    !on && k.key != CHIEF && k.chats.iter().all(|t| Now::of(t, now).is_none() && now.saturating_sub(t.updated) > 24 * HOUR)
}

/// The folder a new chat is about, by what it says: `known` is each folder with its chats' titles,
/// newest first. A folder's name counts most; without it, two words of its chats' titles are needed,
/// as one alone is chance.
pub(super) fn guess(ask: &str, known: &[(String, Vec<&str>)]) -> Option<String> {
    const COMMON: [&str; 16] = ["with", "from", "that", "this", "what", "make", "have", "into", "when", "then", "should", "could", "would", "please", "about", "want"];
    let words = |s: &str, least: usize| -> std::collections::HashSet<String> { s.to_lowercase().split(|ch: char| !ch.is_alphanumeric()).filter(|w| w.chars().count() >= least && !COMMON.contains(w)).map(str::to_string).collect() };
    let said = words(ask, 3);
    let mut best: Option<(usize, &String)> = None;
    for (folder, titles) in known {
        let named = words(&leaf(folder), 3).intersection(&said).count();
        let told = titles.iter().flat_map(|t| words(t, 4)).collect::<std::collections::HashSet<_>>().intersection(&said).count();
        let score = named * 10 + told;
        if score >= 2 && best.is_none_or(|(b, _)| score > b) {
            best = Some((score, folder));
        }
    }
    best.map(|(_, f)| f.clone())
}

impl Cauldron {
    /// What each working chat is doing, read a few times a second at most.
    pub(super) fn crew_watch(&mut self) {
        if self.crew.read_at.is_some_and(|t| t.elapsed() < Duration::from_millis(600)) {
            return;
        }
        let (Some((_, chats)), Threads::Ready(v)) = (&self.core, &self.threads) else { return };
        self.crew.read_at = Some(Instant::now());
        self.crew.doing = v
            .iter()
            .filter(|t| t.busy)
            .filter_map(|t| {
                let th = chats.peek(&t.id)?;
                let m = th.messages.last()?;
                let live = super::ledger::parts(m, true).into_iter().rev().find_map(|p| match p {
                    super::ledger::Part::Step(s) if s.end.is_none() => Some(s.live),
                    _ => None,
                });
                Some((t.id.clone(), live.unwrap_or_else(|| if m.text.is_empty() { "Thinking".into() } else { "Writing".into() })))
            })
            .collect();
    }

    /// Opens a bunny's newest chat, or a new one with it.
    pub(super) fn crew_go(&mut self, key: String, first: Option<String>, folder: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.section = 0;
        self.settings = None;
        self.usage_page = false;
        self.section_page = false;
        (self.crew.peek, self.crew.peek_wait) = (None, None);
        if let Some(id) = first {
            self.crew.folded.remove(&key);
            self.open_thread(id);
        } else {
            self.crew.cur = Some(key);
            self.start.folder = folder;
            self.crew_new_chat(window, cx);
        }
        cx.notify();
    }

    /// What waits on you with the bunnies you are not with (`here`), in one line that opens. Nothing at
    /// all when nobody waits; those at work are on the rail.
    #[inline(never)]
    pub(super) fn crew_now(&self, here: &str, pal: &'static Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let now = backspace_core::chat::now_ms();
        let bunnies = self.bunnies();
        let mut rows: Vec<(Now, &ThreadInfo, usize)> = bunnies
            .iter()
            .enumerate()
            .filter(|(_, k)| k.key != here)
            .flat_map(|(i, k)| k.chats.iter().filter_map(move |t| Some((Now::of(t, now)?, *t, i))))
            .filter(|(s, _, _)| matches!(s, Now::Asks | Now::Failed))
            .collect();
        if rows.is_empty() {
            return None;
        }
        rows.sort_by_key(|(s, t, _)| (*s, u64::MAX - t.updated));
        let (total, worst) = (rows.len(), rows[0].0);
        let all = self.crew.now_all;
        let mut list = div().id("crew-now-list").flex().flex_col().max_h(px(31.0 * 7.5)).overflow_y_scroll();
        for (n, (s, t, i)) in rows.into_iter().filter(|_| all).enumerate() {
            let k = &bunnies[i];
            let open = self.open.as_deref() == Some(t.id.as_str());
            let says = match s {
                Now::Asks => self.news_line(t),
                Now::Failed => t.failed.as_deref().filter(|f| !f.trim().is_empty()).map_or_else(|| "Failed".into(), |f| super::thread::failure(f).reason),
                _ => String::new(),
            };
            let (id, menu, over) = (t.id.clone(), t.id.clone(), t.id.clone());
            let tone = said(if s == Now::Asks { AMBER } else { RED }, pal);
            list = list.child(
                div()
                    .id(("now", n))
                    .h(px(31.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(7.))
                    .rounded(px(9.))
                    .when(open, |d| d.bg(ca(pal.fg, 0.07)))
                    .hover(|d| d.bg(ca(pal.fg, 0.08)))
                    .cursor_pointer()
                    .text_size(px(12.5))
                    .aria_label(format!("{}, {}, {says}", t.title, k.name))
                    .aria_selected(open)
                    .child(div().size(px(7.)).flex_none().rounded_full().bg(tone))
                    .child(div().flex_1().min_w_0().truncate().text_color(c(pal.fg)).child(t.title.clone()))
                    .child(div().flex_none().max_w(px(104.)).truncate().text_size(px(12.)).text_color(tone).child(says))
                    .child(self.hop(("now", n), s == Now::Asks, div().flex_none().child(img(art(k.coat, self.crew_mood(i, k, false, 8., now).0, true)).size(px(20.)).rounded(px(6.))), cx))
                    .on_hover(cx.listener(move |this, h: &bool, window, cx| this.ask_hover(over.clone(), *h, window, cx)))
                    .on_drag(super::sidechat::ChatDrag::new(t), super::sidechat::drag_chip(k.coat, pal, cx))
                    .on_mouse_down(MouseButton::Right, cx.listener(move |this, ev: &MouseDownEvent, _, cx| this.open_stream_menu(menu.clone(), ev.position, cx)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings = None;
                        this.section = 0;
                        this.open_thread(id.clone());
                        cx.notify();
                    }))
                    .test_support(),
            );
        }
        let head = div()
            .id("crew-now-head")
            .h(px(31.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(7.))
            .rounded(px(9.))
            .cursor_pointer()
            .hover(|d| d.bg(ca(pal.fg, 0.05)))
            .text_size(px(12.5))
            .text_color(c(pal.fg2))
            .aria_expanded(all)
            .child(div().size(px(7.)).flex_none().rounded_full().bg(said(if worst == Now::Asks { AMBER } else { RED }, pal)))
            .child(div().flex_1().min_w_0().truncate().child(if total == 1 { "1 waits for you elsewhere".to_string() } else { format!("{total} wait for you elsewhere") }))
            .child(glyph(if all { "chevron-up" } else { "chevron-down" }, 12., c(pal.fg3)))
            .on_click(cx.listener(|this, _, _, cx| {
                this.crew.now_all = !this.crew.now_all;
                cx.notify();
            }))
            .test_support();
        Some(div().id("crew-now").flex_none().flex().flex_col().mb(px(6.)).rounded(px(11.)).bg(ca(pal.fg, 0.04)).child(head).when(all, |d| d.child(list.test_support())).test_support().into_any_element())
    }

    /// The archive, over the foot of the list while it is open.
    #[inline(never)]
    pub(super) fn crew_away(&self, tall: bool, pal: &'static Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.archive_open {
            return None;
        }
        let (fg2, fg3) = (c(pal.fg2), c(pal.fg3));
        let now = backspace_core::chat::now_ms();
        let mut away: Vec<&ThreadInfo> = match &self.threads {
            Threads::Ready(v) => v.iter().filter(|t| t.archived).collect(),
            _ => Vec::new(),
        };
        away.sort_by_key(|t| std::cmp::Reverse(t.updated));
            let mut list = div().id("crew-archive-list").max_h(px(if tall { 236. } else { 118. })).overflow_y_scroll().flex().flex_col().pb(px(4.));
            for (n, t) in away.iter().enumerate() {
                let on = self.open.as_deref() == Some(t.id.as_str());
                let (id, back, menu) = (t.id.clone(), t.id.clone(), t.id.clone());
                let hover = SharedString::from(format!("away{n}"));
                list = list.child(
                    div()
                        .id(("away", n))
                        .group(hover.clone())
                        .h(px(29.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .px(px(8.))
                        .rounded(px(9.))
                        .when(on, |d| d.bg(ca(pal.fg, 0.07)))
                        .hover(|d| d.bg(ca(pal.fg, 0.06)))
                        .cursor_pointer()
                        .text_size(px(12.5))
                        .text_color(fg3)
                        .aria_label(t.title.clone())
                        .aria_selected(on)
                        .child(div().opacity(0.6).child(self.crew_logo(&t.route, pal)))
                        .child(div().flex_1().min_w_0().truncate().child(t.title.clone()))
                        .child(div().flex_none().text_size(px(12.)).child(ago(t.updated, now)))
                        .child(
                            div()
                                .id(("away-back", n))
                                .size(px(22.))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .opacity(0.35)
                                .group_hover(hover, |s| s.opacity(1.))
                                .hover(|d| d.bg(ca(pal.fg, 0.1)))
                                .aria_label("Unarchive")
                                .child(glyph("archive-restore", 13., fg2))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.archive_stream(&back, false, cx);
                                }))
                                .test_support(),
                        )
                        .on_mouse_down(MouseButton::Right, cx.listener(move |this, ev: &MouseDownEvent, _, cx| this.open_stream_menu(menu.clone(), ev.position, cx)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.settings = None;
                            this.section = 0;
                            this.open_thread(id.clone());
                            cx.notify();
                        }))
                        .test_support(),
                );
            }
            Some(
                div()
                    .flex_none()
                    .border_t_1()
                    .border_color(ca(pal.fg, 0.06))
                    .child(div().px(px(9.)).pt(px(10.)).pb(px(6.)).flex().gap(px(8.)).font_family(PIXEL).text_size(px(12.5)).text_color(fg3).child("ARCHIVED").child(away.len().to_string()))
                    .child(list.test_support())
                    .into_any_element(),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::guess;

    #[test]
    fn an_ask_goes_to_the_folder_it_names_or_whose_chats_it_echoes() {
        let known = vec![("/w/builder".to_string(), vec!["Ship the export button", "Dark mode"]), ("/w/field-notes".to_string(), vec!["Sign up form"]), ("/w/fixer".to_string(), vec!["Flaky login test"])];
        let to = |ask: &str| guess(ask, &known);
        assert_eq!(to("the export button is misaligned").as_deref(), Some("/w/builder"), "two words of a chat's title");
        assert_eq!(to("move the export button into Fixer").as_deref(), Some("/w/fixer"), "a name beats titles");
        assert_eq!(to("a button for the office"), None, "one shared word is chance");
        assert_eq!(to("plan my month"), None);
    }
}
