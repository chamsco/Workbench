//! What stands round the cards in the Crew's sidebar, for work spread over many folders (Charles, 27
//! Dec): every bunny in one pill over the list, Now (what waits on you, then what is working,
//! whoever has it), and under the list the bunnies at rest and the archive.

use super::crew::{ago, art, leaf, Bunny, CHIEF, PIXEL};
use super::*;
use gpui_kit::prelude::FluentBuilder;
use std::time::Instant;

const HOUR: u64 = 3_600_000;
/// How long a question or a failure you have seen stays in Now.
const WAITS: u64 = 72 * HOUR;
/// Faces in the pill and in the resting row.
const FACE: f32 = 25.0;
const REST: f32 = 32.0;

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

    fn tone(self) -> Hsla {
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
    /// Whether `k` rests under the list. A picked crew keeps the agents you have not talked to in it.
    pub(super) fn crew_rests(&self, k: &Bunny, on: bool, now: u64) -> bool {
        resting(k, on, now) && !(self.crew.pick.is_some() && k.chats.is_empty())
    }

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
        self.crew.peek = None;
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

    /// Every bunny side by side in a pill, `w` wide at most.
    #[inline(never)]
    pub(super) fn crew_pill(&self, w: f32, here: Option<&str>, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let now = backspace_core::chat::now_ms();
        let bunnies = self.crew_shown();
        let step = FACE + 8.0;
        let fits = (((w - 14.0) / step).floor().max(2.0)) as usize;
        // The last place counts those that do not fit; the list under has them all.
        let room = if bunnies.len() > fits { fits - 1 } else { fits };
        let more = bunnies.len().saturating_sub(room);
        let mut row = div().id("crew-pill").h(px(FACE + 11.0)).px(px(7.)).flex().items_center().gap(px(8.)).rounded_full().bg(ca(pal.fg, 0.05)).border_1().border_color(ca(pal.fg, 0.05));
        for (i, k) in bunnies.iter().take(room).enumerate() {
            let asks = k.chats.iter().any(|t| Now::of(t, now) == Some(Now::Asks));
            row = row.child(self.hop(("pill", i), asks, div().flex_none().child(self.crew_dot_face("pill", i, k, FACE, here == Some(k.key.as_str()), now, pal, cx)), cx));
        }
        if more > 0 {
            row = row.child(div().min_w(px(FACE)).flex_none().whitespace_nowrap().text_center().font_family(PIXEL).text_size(px(12.)).text_color(c(pal.fg3)).child(format!("+{more}")));
        }
        div().flex().flex_none().pb(px(8.)).child(row.test_support()).into_any_element()
    }

    /// Now: the chats that wait on you, then the ones working, from every bunny. `room` rows until
    /// "more" is pressed. Nothing at all when all is quiet.
    #[inline(never)]
    pub(super) fn crew_now(&self, room: usize, pal: &'static Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let now = backspace_core::chat::now_ms();
        let bunnies = self.crew_shown();
        // The chat in front of you is no news once it has stopped.
        let mut rows: Vec<(Now, &ThreadInfo, usize)> = bunnies
            .iter()
            .enumerate()
            .flat_map(|(i, k)| k.chats.iter().filter_map(move |t| Some((Now::of(t, now)?, *t, i))))
            .filter(|(s, t, _)| *s != Now::Finished || self.open.as_deref() != Some(t.id.as_str()))
            .collect();
        if rows.is_empty() {
            // Said once there is something it could have been about.
            return bunnies.iter().any(|k| !k.chats.is_empty()).then(|| {
                div().id("now-none").h(px(32.)).flex_none().px(px(14.)).flex().items_center().gap(px(8.)).text_size(px(12.5)).text_color(c(pal.fg3)).aria_label("All caught up").child(glyph("check", 13., c(pal.ok))).child("All caught up").test_support().into_any_element()
            });
        }
        // Working ones by age, which does not change as they write, so no row jumps under the pointer.
        rows.sort_by_key(|(s, t, _)| (*s, if *s == Now::Working { t.created } else { u64::MAX - t.updated }));
        let (total, waits) = (rows.len(), rows.iter().filter(|r| r.0 != Now::Working).count());
        let all = self.crew.now_all;
        let mut list = div().id("crew-now-list").flex().flex_col().when(all, |d| d.max_h(px(31.0 * 9.5)).overflow_y_scroll());
        for (n, (s, t, i)) in rows.into_iter().take(if all { usize::MAX } else if total > room { room.saturating_sub(1).max(1) } else { room }).enumerate() {
            let k = &bunnies[i];
            let open = self.open.as_deref() == Some(t.id.as_str());
            let says = match s {
                Now::Asks => self.news_line(t),
                Now::Failed => t.failed.as_deref().filter(|f| !f.trim().is_empty()).map_or_else(|| "Failed".into(), |f| super::thread::failure(f).reason),
                Now::Finished => "Finished".into(),
                Now::Working => self.crew.doing.get(&t.id).cloned().unwrap_or_else(|| "Working".into()),
            };
            let (id, menu, over) = (t.id.clone(), t.id.clone(), t.id.clone());
            let tone = match s { Now::Asks => said(AMBER, pal), Now::Failed => said(RED, pal), Now::Working => said(BLUE, pal), Now::Finished => s.tone() };
            let sign = if s == Now::Working {
                glyph("loader-circle", 13., tone).with_animation(("now-spin", n), Animation::new(Duration::from_millis(1100)).repeat(), |g, p| g.with_transformation(gpui::Transformation::rotate(gpui::percentage(p)))).into_any_element()
            } else {
                div().size(px(8.)).rounded_full().bg(tone).into_any_element()
            };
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
                    .child(div().w(px(13.)).flex_none().flex().justify_center().child(sign))
                    .child(div().flex_1().min_w_0().truncate().text_color(c(pal.fg)).child(t.title.clone()))
                    .child(div().flex_none().max_w(px(132.)).truncate().text_size(px(12.)).text_color(if matches!(s, Now::Asks | Now::Failed) { tone } else { c(pal.fg3) }).child(says))
                    .child(self.hop(("now", n), s == Now::Asks, div().flex_none().child(img(art(k.coat, self.crew_mood(i, k, false, 8., now).0, true)).size(px(20.)).rounded(px(6.))), cx))
                    .on_hover(cx.listener(move |this, h: &bool, window, cx| {
                        if s != Now::Working {
                            this.ask_hover(over.clone(), *h, window, cx);
                        }
                    }))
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
            .h(px(28.))
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(8.))
            .font_family(PIXEL)
            .text_size(px(13.))
            .text_color(c(pal.fg2))
            .child("NOW")
            .child(div().text_color(c(pal.fg3)).child(total.to_string()))
            .child(div().flex_1())
            .when(waits > 0, |d| d.child(div().font_family(SANS).text_size(px(12.)).text_color(c(pal.fg3)).child(format!("{waits} for you"))));
        let toggle = (total > room).then(|| {
            div()
                .id("now-more")
                .h(px(27.))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(6.))
                .rounded(px(9.))
                .cursor_pointer()
                .hover(|d| d.bg(ca(pal.fg, 0.05)))
                .text_size(px(12.))
                .text_color(c(pal.fg3))
                .child(glyph(if all { "chevron-up" } else { "chevron-down" }, 13., c(pal.fg3)))
                .child(if all { "Show fewer".to_string() } else { format!("{} more", total - room.saturating_sub(1).max(1)) })
                .on_click(cx.listener(|this, _, _, cx| {
                    this.crew.now_all = !this.crew.now_all;
                    cx.notify();
                }))
                .test_support()
        });
        Some(
            div()
                .id("crew-now")
                .flex_none()
                .flex()
                .flex_col()
                .mb(px(8.))
                .px(px(4.))
                .pb(px(4.))
                .rounded(px(14.))
                .border_1()
                .border_color(ca(pal.fg, 0.09))
                .bg(linear_gradient(180., linear_color_stop(ca(pal.fg, 0.05), 0.), linear_color_stop(ca(pal.fg, 0.02), 1.)))
                .child(head)
                .child(list)
                .children(toggle)
                .test_support()
                .into_any_element(),
        )
    }

    /// Under the list: the bunnies at rest, then the archive, which opens upward in place.
    #[inline(never)]
    pub(super) fn crew_rest(&self, tall: bool, here: Option<&str>, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let (fg2, fg3) = (c(pal.fg2), c(pal.fg3));
        let now = backspace_core::chat::now_ms();
        let bunnies = self.crew_shown();
        let rest: Vec<(usize, &Bunny)> = bunnies.iter().enumerate().filter(|(_, k)| self.crew_rests(k, here == Some(k.key.as_str()), now)).collect();
        let mut away: Vec<&ThreadInfo> = match &self.threads {
            Threads::Ready(v) => v.iter().filter(|t| t.archived).collect(),
            _ => Vec::new(),
        };
        away.sort_by_key(|t| std::cmp::Reverse(t.updated));
        let label = |s: &'static str, n: usize| div().flex().items_center().gap(px(8.)).font_family(PIXEL).text_size(px(12.)).text_color(fg2).child(s).child(div().text_color(fg3).child(n.to_string()));
        let mut foot = div().flex_none().flex().flex_col();
        if !rest.is_empty() {
            let mut faces = div().id("crew-resting").flex().gap(px(8.)).when(tall, |d| d.flex_wrap());
            for (i, k) in &rest {
                faces = faces.child(div().opacity(0.6).hover(|d| d.opacity(1.)).child(self.crew_dot_face("rest", *i, k, REST, false, now, pal, cx)));
            }
            foot = foot.child(div().flex().flex_col().gap(px(7.)).px(px(6.)).pt(px(8.)).pb(px(9.)).border_t_1().border_color(ca(pal.fg, 0.06)).child(label("RESTING", rest.len())).child(faces.test_support()));
        }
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
