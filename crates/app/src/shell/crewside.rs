//! What stands round the threads in the Crew's sidebar: one line for what waits on you with the other
//! bunnies, those at rest, and the archive.

use super::crew::{ago, art, leaf, Bunny, CHIEF, PIXEL};
use super::*;
use gpui_kit::prelude::FluentBuilder;
use std::time::Instant;

const HOUR: u64 = 3_600_000;
/// How long a question or a failure you have seen stays in Now.
const WAITS: u64 = 72 * HOUR;
/// Faces in the resting row.
const REST: f32 = 26.0;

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

/// Nothing going on there and a day since the last word: it rests under the list. The chief never does.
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

    /// A bunny's face alone: a rest on it shows its chats, a click opens its newest.
    fn crew_dot_face(&self, group: &'static str, i: usize, k: &Bunny, size: f32, on: bool, now: u64, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let (face, _) = self.crew_mood(i, k, on, 8., now);
        let state = k.chats.iter().filter_map(|t| Now::of(t, now)).min();
        let spot = format!("{group}:{}", k.key);
        let shown = self.crew.peek.as_deref() == Some(spot.as_str());
        let (over, go) = (spot.clone(), (k.key.clone(), k.chats.first().map(|t| t.id.clone()), k.folder.clone()));
        div()
            .id((group, i))
            .relative()
            .size(px(size))
            .flex_none()
            .cursor_pointer()
            .aria_label(k.name.clone())
            .aria_selected(on)
            .child(
                div()
                    .size_full()
                    .overflow_hidden()
                    .rounded_full()
                    .bg(ca(pal.fg, if on { 0.16 } else { 0.05 }))
                    .hover(|d| d.bg(ca(pal.fg, 0.2)))
                    .child(img(art(k.coat, face, true)).size(px(size)).rounded_full()),
            )
            .when(on, |d| d.child(div().absolute().inset(px(-2.)).rounded_full().border_1().border_color(ca(pal.fg, 0.7))))
            .children(state.map(|s| div().absolute().right(px(-2.)).bottom(px(-2.)).size(px(10.)).rounded_full().border_2().border_color(c(pal.frame)).bg(s.tone())))
            .on_hover(cx.listener(move |this, h: &bool, _, cx| this.crew_peek(h.then(|| over.clone()), cx)))
            .on_click(cx.listener(move |this, _, window, cx| {
                let (key, first, folder) = go.clone();
                this.crew_go(key, first, folder, window, cx);
            }))
            .when(shown, |d| d.child(self.crew_card(k, spot, now, pal, cx)))
            .test_support()
            .into_any_element()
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

    /// The threads at work, whoever has them, a card each.
    #[inline(never)]
    pub(super) fn crew_works(&self, pal: &'static Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let now = backspace_core::chat::now_ms();
        let bunnies = self.bunnies();
        let mut rows: Vec<(&ThreadInfo, &Bunny)> = bunnies.iter().flat_map(|k| k.chats.iter().filter(move |t| Now::of(t, now) == Some(Now::Working)).map(move |t| (*t, k))).collect();
        if rows.is_empty() {
            return None;
        }
        // By age, which does not change as they write, so no card jumps under the pointer.
        rows.sort_by_key(|(t, _)| t.created);
        let mut list = div().id("crew-works").flex_none().flex().flex_col().gap(px(6.)).child(super::crewtree::rule("WORKING".into(), said(BLUE, pal), pal));
        for (n, (t, k)) in rows.into_iter().enumerate() {
            let helpers = k.chats.iter().filter(|x| [&x.under, &x.side_of].into_iter().any(|p| p.as_deref() == Some(t.id.as_str()))).count();
            list = list.child(self.work_card(n, t, k, helpers, now, pal, cx));
        }
        Some(list.test_support().into_any_element())
    }

    /// One thread at work: its bunny, whose it is and its title. One that opened others is the top of a
    /// stack: their cards' edges peek out under it, each fainter than the last (Charles, 27 Dec).
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn work_card(&self, n: usize, t: &ThreadInfo, k: &Bunny, helpers: usize, now: u64, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        const TALL: f32 = 48.0;
        const PEEK: f32 = 5.0;
        let on = self.open.as_deref() == Some(t.id.as_str());
        let under = helpers.min(2);
        let tone = |a: f32| super::thread::mix(pal.frame, pal.fg, a);
        let (id, menu) = (t.id.clone(), t.id.clone());
        let edge = |d: usize| {
            let (inset, rim, a) = [(9.0, 0.24, 0.15), (19.0, 0.15, 0.09)][d];
            div().absolute().left(px(inset)).right(px(inset)).top(px(20.)).h(px(TALL - 20.0 + PEEK * (d + 1) as f32)).rounded_b(px(12.)).border_1().border_color(tone(rim)).bg(tone(a * 0.6))
        };
        let card = div()
            .id(("work", n))
            .h(px(TALL))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(11.))
            .pr(px(12.))
            .rounded(px(13.))
            .border_1()
            .border_color(tone(if on { 0.22 } else { 0.12 }))
            .bg(tone(if on { 0.1 } else { 0.045 }))
            .when(!on, |d| d.hover(|d| d.bg(tone(0.08))))
            .overflow_hidden()
            .cursor_pointer()
            .aria_label(format!("{}, {}, working", t.title, k.name))
            .aria_selected(on)
            .child(img(art(k.coat, super::crew::Face::Work, true)).size(px(TALL)).flex_none().rounded_tl(px(12.)).rounded_bl(px(12.)))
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
                            .child(div().min_w_0().truncate().font_family(super::crew::PIXEL).text_size(px(13.)).line_height(px(18.)).text_color(c(pal.fg2)).child(k.name.to_uppercase()))
                            .child(div().size(px(7.)).flex_none().rounded_full().bg(Now::Working.tone()))
                            .child(div().ml_auto().flex_none().text_size(px(12.)).text_color(c(pal.fg3)).child(super::crew::ago(t.updated, now))),
                    )
                    .child(div().truncate().text_size(px(13.)).line_height(px(18.)).text_color(c(pal.fg)).child(t.title.clone())),
            )
            .on_drag(super::sidechat::ChatDrag::new(t), super::sidechat::drag_chip(k.coat, pal, cx))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, ev: &MouseDownEvent, _, cx| this.open_stream_menu(menu.clone(), ev.position, cx)))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.settings = None;
                this.section = 0;
                this.open_thread(id.clone());
                cx.notify();
            }))
            .test_support();
        div().relative().flex_none().pb(px(PEEK * under as f32)).children((0..under).rev().map(edge)).child(card).into_any_element()
    }

    /// One thread in one line: whose it is, its title, and a word. `asks`: resting on it shows what it said.
    #[allow(clippy::too_many_arguments)]
    fn crew_line(&self, key: (&'static str, usize), t: &ThreadInfo, k: &Bunny, face: super::crew::Face, (word, tone): (String, Hsla), asks: bool, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let on = self.open.as_deref() == Some(t.id.as_str());
        let (id, menu, over) = (t.id.clone(), t.id.clone(), t.id.clone());
        div()
            .id(key)
            .h(px(34.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(10.))
            .pl(px(9.))
            .pr(px(11.))
            .rounded(px(9.))
            .when(on, |d| d.bg(ca(pal.fg, 0.1)))
            .hover(|d| d.bg(ca(pal.fg, 0.07)))
            .cursor_pointer()
            .text_size(px(13.5))
            .text_color(c(pal.fg))
            .aria_label(format!("{}, {}, {word}", t.title, k.name))
            .aria_selected(on)
            .child(img(art(k.coat, face, true)).size(px(22.)).flex_none().rounded(px(6.)))
            .child(div().flex_1().min_w_0().truncate().child(t.title.clone()))
            .child(div().flex_none().max_w(px(110.)).truncate().text_size(px(12.)).text_color(tone).child(word))
            .when(asks, |d| d.on_hover(cx.listener(move |this, h: &bool, window, cx| this.ask_hover(over.clone(), *h, window, cx))))
            .on_drag(super::sidechat::ChatDrag::new(t), super::sidechat::drag_chip(k.coat, pal, cx))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, ev: &MouseDownEvent, _, cx| this.open_stream_menu(menu.clone(), ev.position, cx)))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.settings = None;
                this.section = 0;
                this.open_thread(id.clone());
                cx.notify();
            }))
            .test_support()
            .into_any_element()
    }

    /// What waits on you with the bunnies you are not with (`here`), a line each. Nothing at all when
    /// nobody waits.
    #[inline(never)]
    pub(super) fn crew_now(&self, here: &str, pal: &'static Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        const SHOWN: usize = 3;
        let now = backspace_core::chat::now_ms();
        let bunnies = self.bunnies();
        let mut rows: Vec<(Now, &ThreadInfo, &Bunny)> = bunnies
            .iter()
            .filter(|k| k.key != here)
            .flat_map(|k| k.chats.iter().filter_map(move |t| Some((Now::of(t, now)?, *t, k))))
            .filter(|(s, _, _)| matches!(s, Now::Asks | Now::Failed))
            .collect();
        if rows.is_empty() {
            return None;
        }
        rows.sort_by_key(|(s, t, _)| (*s, u64::MAX - t.updated));
        let (total, all) = (rows.len(), self.crew.all.contains("waits"));
        let mut list = div().id("crew-now").flex_none().flex().flex_col().child(super::crewtree::rule("FOR YOU".into(), said(AMBER, pal), pal));
        // One left over takes the place of "1 more".
        let room = if all || total <= SHOWN + 1 { total } else { SHOWN };
        for (n, (s, t, k)) in rows.into_iter().take(room).enumerate() {
            let (word, tone, face) = if s == Now::Asks { ("asks", AMBER, super::crew::Face::Curious) } else { ("failed", RED, super::crew::Face::Oops) };
            list = list.child(self.crew_line(("now", n), t, k, face, (word.into(), said(tone, pal)), true, pal, cx));
        }
        if room < total || all && total > SHOWN + 1 {
            list = list.child(self.more_row("waits-more", if all { "Show fewer".into() } else { format!("{} more", total - room) }, all, "waits", pal, cx));
        }
        Some(list.test_support().into_any_element())
    }

    /// The bunnies at rest, side by side in one line.
    pub(super) fn crew_resting(&self, here: Option<&str>, pal: &'static Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let now = backspace_core::chat::now_ms();
        let bunnies = self.bunnies();
        let rest: Vec<(usize, &Bunny)> = bunnies.iter().enumerate().filter(|(_, k)| resting(k, here == Some(k.key.as_str()), now)).collect();
        if rest.is_empty() {
            return None;
        }
        let mut faces = div().id("crew-resting").flex_1().min_w_0().flex().flex_wrap().gap(px(6.));
        for (i, k) in &rest {
            faces = faces.child(div().opacity(0.6).hover(|d| d.opacity(1.)).child(self.crew_dot_face("rest", *i, k, REST, false, now, pal, cx)));
        }
        let label = div().flex_none().flex().gap(px(8.)).font_family(PIXEL).text_size(px(12.5)).text_color(c(pal.fg3)).child("RESTING").child(rest.len().to_string());
        Some(div().flex_none().flex().items_center().gap(px(12.)).pl(px(9.)).pr(px(11.)).mt(px(14.)).child(label).child(faces.test_support()).into_any_element())
    }

    /// The archive, at the foot of the sidebar; it opens upward in place.
    #[inline(never)]
    pub(super) fn crew_rest(&self, tall: bool, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let (fg2, fg3) = (c(pal.fg2), c(pal.fg3));
        let now = backspace_core::chat::now_ms();
        let mut away: Vec<&ThreadInfo> = match &self.threads {
            Threads::Ready(v) => v.iter().filter(|t| t.archived).collect(),
            _ => Vec::new(),
        };
        away.sort_by_key(|t| std::cmp::Reverse(t.updated));
        let label = |s: &'static str, n: usize| div().flex().items_center().gap(px(8.)).font_family(PIXEL).text_size(px(12.)).text_color(fg2).child(s).child(div().text_color(fg3).child(n.to_string()));
        let mut foot = div().flex_none().flex().flex_col();
        let open = self.archive_open && !away.is_empty();
        if open {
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
            foot = foot.child(div().border_t_1().border_color(ca(pal.fg, 0.06)).pt(px(4.)).child(list.test_support()));
        }
        foot.child(
            div()
                .id("crew-archive")
                .h(px(34.))
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(6.))
                .border_t_1()
                .border_color(ca(pal.fg, 0.06))
                .cursor_pointer()
                .when(away.is_empty(), |d| d.opacity(0.5).cursor_default())
                .hover(|d| d.bg(ca(pal.fg, 0.03)))
                .aria_label("Archived")
                .aria_expanded(open)
                .child(glyph("archive", 14., fg3))
                .child(label("ARCHIVED", away.len()))
                .child(div().flex_1())
                .child(glyph(if open { "chevron-down" } else { "chevron-right" }, 13., fg3))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.archive_open = !this.archive_open;
                    cx.notify();
                }))
                .test_support(),
        )
        .into_any_element()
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
