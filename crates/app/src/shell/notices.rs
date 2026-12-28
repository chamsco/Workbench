//! News for someone who is not looking: a desktop notification when a chat asks, fails or finishes
//! while the window is behind another, and, once you are back after a while, a card that says what
//! happened (Charles, 27 Dec: "continue with what is left off"). Both read the same list of changes.

use super::crewside::{said, AMBER, BLUE, GREEN, RED};
use super::pagekit::action;
use super::*;
use gpui::{SystemNotification, SystemNotificationResponse};
use gpui_kit::prelude::FluentBuilder;
use std::collections::HashMap;

/// Gone for less than this, there is nothing to catch up on.
const AWAY: u64 = 10 * 60_000;
const ROWS: usize = 5;

/// Where a chat stands, for telling a change.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) enum Stand {
    Asks,
    Failed,
    Finished,
    Working,
}

fn stand(t: &ThreadInfo) -> Stand {
    match threads::Status::of(t) {
        Some(threads::Status::Input) => Stand::Asks,
        Some(threads::Status::Failed) => Stand::Failed,
        Some(threads::Status::Working) => Stand::Working,
        _ => Stand::Finished,
    }
}

#[derive(Default)]
pub(crate) struct News {
    was: HashMap<String, Stand>,
    /// When the window went behind.
    left: Option<u64>,
    /// The chats that changed since.
    since: Vec<String>,
    /// What the card shows, after how long.
    recap: Option<(u64, Vec<String>)>,
    /// Each waiting chat's question, for the reply it was read from.
    asked: std::cell::RefCell<HashMap<String, (u64, String)>>,
    /// The system knows our name and where a click goes.
    known: bool,
}

/// The chats whose work came to a stop since the last look, each with how it stands. A chat you
/// started yourself, or one seen for the first time, is no news.
fn stops(was: &mut HashMap<String, Stand>, list: &[ThreadInfo]) -> Vec<(String, Stand)> {
    let mut out = Vec::new();
    for t in list {
        let now = stand(t);
        let before = was.insert(t.id.clone(), now);
        // A side chat reports to its main one: only its questions are for you.
        let quiet = t.archived || t.side_of.is_some() && now != Stand::Asks;
        if !quiet && now != Stand::Working && before == Some(Stand::Working) {
            out.push((t.id.clone(), now));
        }
    }
    was.retain(|id, _| list.iter().any(|t| &t.id == id));
    out
}

impl Cauldron {
    /// What a waiting, failed or finished chat says, in a line.
    pub(super) fn news_line(&self, t: &ThreadInfo) -> String {
        match stand(t) {
            Stand::Asks if t.busy => self.core.as_ref().and_then(|(_, ch)| ch.asked(&t.id)).map_or_else(|| "Waits for your yes".into(), |(a, _)| super::slips::wants(&a)),
            Stand::Asks => {
                let mut seen = self.crew.news.asked.borrow_mut();
                if seen.get(&t.id).is_none_or(|(at, _)| *at != t.updated) {
                    // The list keeps only the reply's first words, and a question ends it.
                    let whole = self.core.as_ref().and_then(|(_, ch)| ch.peek(&t.id)).and_then(|x| x.messages.last().map(|m| m.text.clone())).unwrap_or_default();
                    let card = super::askcard::parse(&whole).and_then(|q| q.first().map(|q| if q.text.is_empty() { q.title.clone() } else { q.text.clone() }));
                    seen.insert(t.id.clone(), (t.updated, card.or_else(|| super::splitcard::asks(&whole)).or_else(|| super::slips::question(&whole)).unwrap_or_else(|| "Asks you something".into())));
                }
                seen.get(&t.id).map_or_else(String::new, |s| s.1.clone())
            }
            Stand::Failed => t.failed.as_deref().filter(|f| !f.trim().is_empty()).map_or_else(|| "It stopped with an error".into(), |f| super::thread::failure(f).reason),
            Stand::Working => self.crew.doing.get(&t.id).cloned().unwrap_or_else(|| "Working".into()),
            Stand::Finished => t.preview.split_once(". ").map_or(t.preview.as_str(), |(a, _)| a).trim().replace("**", ""),
        }
    }

    /// After every change: what stopped while nobody looked is kept, and told to the desktop.
    pub(super) fn news_tick(&mut self, cx: &mut Context<Self>) {
        let Threads::Ready(list) = &self.threads else { return };
        let new = stops(&mut self.crew.news.was, list);
        if !self.crew.on || cx.active_window().is_some() || new.is_empty() {
            return;
        }
        let tell = Prefs::load().notify;
        let mut notes = Vec::new();
        for (id, s) in &new {
            let Some(t) = list.iter().find(|t| &t.id == id) else { continue };
            if matches!(tell.as_str(), "off" | "app") || tell == "asks" && *s == Stand::Finished {
                continue;
            }
            let title = match s {
                Stand::Asks => format!("{} needs you", t.title),
                Stand::Failed => format!("{} stopped", t.title),
                _ => format!("{} is done", t.title),
            };
            notes.push(SystemNotification { tag: id.clone().into(), title: title.into(), body: self.news_line(t).into(), actions: Vec::new() });
        }
        for (id, _) in new {
            self.crew.news.since.retain(|x| *x != id);
            self.crew.news.since.push(id);
        }
        if notes.is_empty() || cfg!(test) {
            return;
        }
        if !self.crew.news.known {
            self.crew.news.known = true;
            let channel = backspace_core::instance::channel();
            cx.set_app_identity(&format!("Workbench.{}", channel.app_name().replace(' ', "")), channel.app_name());
            let (this, window) = (cx.weak_entity(), cx.windows().first().copied());
            cx.on_system_notification_response(move |r: SystemNotificationResponse, cx| {
                if let Some(w) = window {
                    let _ = w.update(cx, |_, window, cx| crate::background::show(window, cx));
                }
                let _ = this.update(cx, |c, cx| {
                    (c.settings, c.section) = (None, 0);
                    c.open_thread(r.tag.to_string());
                    cx.notify();
                });
            });
        }
        for n in notes {
            cx.show_system_notification(n);
        }
    }

    /// Each render says whether the window is in front; coming back after a while opens the recap.
    pub(super) fn news_front(&mut self, front: bool) {
        let now = backspace_core::chat::now_ms();
        let n = &mut self.crew.news;
        if !front {
            n.left.get_or_insert(now);
            return;
        }
        let Some(left) = n.left.take() else { return };
        let gone = std::mem::take(&mut n.since);
        let least = if cfg!(debug_assertions) { std::env::var("CAULDRON_AWAY_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(AWAY) } else { AWAY };
        // One thing alone is already in Now.
        if self.crew.on && now - left >= least && gone.len() > 1 {
            self.crew.news.recap = Some((now - left, gone));
        }
    }

    /// The recap, over the page's top right corner until it is closed or its last row is opened.
    #[inline(never)]
    pub(super) fn recap_card(&self, pal: &'static Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (gone, ids) = self.crew.news.recap.as_ref()?;
        let Threads::Ready(list) = &self.threads else { return None };
        let mut rows: Vec<&ThreadInfo> = ids.iter().filter_map(|id| list.iter().find(|t| &t.id == id)).collect();
        if rows.is_empty() {
            return None;
        }
        rows.sort_by_key(|t| (stand(t), u64::MAX - t.updated));
        let count = |s: Stand| rows.iter().filter(|t| stand(t) == s).count();
        let mut says: Vec<String> = [(Stand::Asks, "needs you", "need you"), (Stand::Failed, "stopped", "stopped"), (Stand::Finished, "finished", "finished")]
            .into_iter()
            .filter_map(|(s, one, many)| match count(s) {
                0 => None,
                1 => Some(format!("1 {one}")),
                n => Some(format!("{n} {many}")),
            })
            .collect();
        let still = list.iter().filter(|t| stand(t) == Stand::Working && !t.archived && t.side_of.is_none()).count();
        if still > 0 {
            says.push(format!("{still} still working"));
        }
        let mins = gone / 60_000;
        let time = if mins < 60 { format!("{} min", mins.max(1)) } else { format!("{} h {:02}", mins / 60, mins % 60) };
        let bunnies = self.bunnies();
        let coat = |id: &str| bunnies.iter().find(|k| k.chats.iter().any(|t| t.id == id)).map_or(0, |k| k.coat);
        let close = |this: &mut Self| this.crew.news.recap = None;
        let mut col = div().flex().flex_col().px(px(7.)).pb(px(7.));
        for (i, t) in rows.iter().take(ROWS).enumerate() {
            let s = stand(t);
            let tone = match s { Stand::Asks => said(AMBER, pal), Stand::Failed => said(RED, pal), Stand::Working => said(BLUE, pal), Stand::Finished => c(Rgb::hex(GREEN)) };
            let id = t.id.clone();
            col = col.child(
                div()
                    .id(("recap", i))
                    .px(px(8.))
                    .py(px(7.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .rounded(px(11.))
                    .cursor_pointer()
                    .hover(|d| d.bg(ca(pal.fg, 0.07)))
                    .aria_label(format!("Open {}", t.title))
                    .child(
                        div().relative().flex_none().child(img(super::crew::art(coat(&t.id), super::crew::Face::Calm, true)).size(px(30.)).rounded(px(9.))).child(div().absolute().right(px(-3.)).bottom(px(-3.)).size(px(11.)).rounded_full().border_2().border_color(c(pal.card)).bg(tone)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().text_size(px(13.)).line_height(px(18.)).text_color(c(pal.fg)).child(t.title.clone()))
                            .child(div().truncate().text_size(px(12.)).line_height(px(16.)).text_color(if s <= Stand::Failed { tone } else { c(pal.fg3) }).child(self.news_line(t))),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some((_, ids)) = &mut this.crew.news.recap {
                            ids.retain(|x| *x != id);
                        }
                        (this.settings, this.section) = (None, 0);
                        this.open_thread(id.clone());
                        cx.notify();
                    }))
                    .test_support(),
            );
        }
        let more = rows.len().saturating_sub(ROWS);
        let head = div()
            .pl(px(15.))
            .pr(px(9.))
            .pt(px(12.))
            .pb(px(8.))
            .flex()
            .items_start()
            .gap(px(8.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(super::pagekit::pixel(14.).text_color(c(pal.fg)).child("WHILE YOU WERE AWAY"))
                    .child(div().text_size(px(12.5)).line_height(px(18.)).text_color(c(pal.fg3)).child(format!("{time}: {}", says.join(", ")))),
            )
            .child(super::crew::round("recap-close", "x", "Close", pal).on_click(cx.listener(move |this, _, _, cx| {
                close(this);
                cx.notify();
            })).test_support());
        Some(
            div()
                .id("recap-card")
                .absolute()
                .right(px(22.))
                .top(px(88.))
                .w(px(336.))
                .rounded(px(18.))
                .bg(c(pal.card))
                .border_1()
                .border_color(ca(pal.fg, 0.1))
                .shadow(vec![drop(tokens::shadow::MENU)])
                .font_family(SANS)
                .font_features(sans_features())
                .occlude()
                .child(head)
                .child(col)
                .when(more > 0, |d| d.child(div().px(px(15.)).pb(px(12.)).text_size(px(12.)).text_color(c(pal.fg3)).child(format!("And {more} more in the sidebar"))))
                .test_support()
                .into_any_element(),
        )
    }

    /// On the new chat's page, in its box: the tool that will answer is signed out.
    pub(super) fn signed_out(&self, pal: &'static Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let r = self.start.route.as_ref()?;
        let s = self.start.providers.iter().find(|s| s.installed && s.provider == r.provider)?;
        let l = s.logins.get(s.active).filter(|l| l.signed_in == backspace_core::harnesses::Auth::Unauthenticated)?;
        let (prov, login) = (s.provider.clone(), l.id.clone());
        Some(
            div()
                .id("signed-out")
                .pl(px(16.))
                .pr(px(9.))
                .py(px(8.))
                .border_b_1()
                .border_color(ca(pal.fg, 0.07))
                .text_size(px(13.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(super::slips::state("Signed out", AMBER, pal))
                        .child(div().flex_1().min_w_0().truncate().text_color(c(pal.fg3)).child(format!("{} can't answer until you sign in", s.name)))
                        .child(action("signed-out-go", "", "Sign in", true, pal).on_click(cx.listener(move |this, _, _, cx| this.sign_in(&prov, login.as_deref(), cx))).test_support()),
                )
                .test_support()
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Told once, when work stops, and never for what was already so when the app opened.
    #[::core::prelude::v1::test]
    fn only_work_that_stops_is_news() {
        let t = |id: &str, busy: bool, asking: bool| ThreadInfo { busy, asking, ..threads::sample(id, id) };
        let side = |busy: bool| ThreadInfo { side_of: Some("a".into()), ..t("s", busy, false) };
        let mut was = HashMap::new();
        assert_eq!(stops(&mut was, &[t("a", true, false), t("old", false, true), side(true)]), vec![]);
        // Waiting for a yes in the middle of a run counts as a question; a side chat's end is its main chat's news.
        assert_eq!(stops(&mut was, &[t("a", true, true), t("old", false, true), side(false)]), vec![("a".to_string(), Stand::Asks)]);
        assert_eq!(stops(&mut was, &[t("a", true, true)]), vec![]);
        assert_eq!(stops(&mut was, &[t("a", true, false)]), vec![]);
        assert_eq!(stops(&mut was, &[t("a", false, false)]), vec![("a".to_string(), Stand::Finished)]);
    }
}
