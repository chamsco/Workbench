//! Answering without opening the chat (Charles, 27 Dec: "if I hover on the sidebar of a thread that
//! needs my attention ... answer the question without having to click and go into that thread"). A
//! rest on a chat that waits opens a card beside the sidebar: whose it is, what it last said, and its
//! questions one at a time, or a line to write back. Half an answer is kept while the pointer is
//! away. The side chat (sidechat.rs) shows the same questions, so an answer is never far.

use super::askcard::{self, Question};
use super::crew::{ago, art, Bunny, Face};
use super::crewside::{said, Now, AMBER, BLUE, GREEN, RED};
use super::*;
use backspace_core::chat::{Role, Thread};
use gpui_kit::prelude::FluentBuilder;
use std::time::Duration;

const CARD_W: f32 = 380.0;
/// How often a bunny that waits hops, in ms.
pub(super) const BEAT: u64 = 9000;

/// One chat's questions, and how far you are in them.
pub(crate) struct Quiz {
    msg: String,
    qs: Vec<Question>,
    /// It asked in plain words: there is one field, and it is sent as written.
    pub(super) plain: bool,
    step: usize,
    picks: Vec<std::collections::BTreeSet<usize>>,
    notes: Vec<(Entity<InputState>, Subscription)>,
}

#[derive(Default)]
pub(crate) struct Peek {
    /// The chat whose card is open, and where the pointer was when it opened.
    pub(super) id: Option<String>,
    x: f32,
    y: f32,
    wait: Option<Task<()>>,
    /// The pointer is on the card itself.
    inside: bool,
    /// You started answering: only a click outside closes it.
    held: bool,
    pub(super) quiz: std::collections::HashMap<String, Quiz>,
    pub(super) error: Option<String>,
    /// The reply whose questions you put aside to write a message instead.
    pub(super) free: Option<String>,
}

/// What it last said, without its question block and marks.
fn words(t: &Thread) -> String {
    let Some(m) = t.messages.iter().rev().find(|m| m.role != Role::User) else { return String::new() };
    let text = m.text.split("```ask").next().and_then(|t| t.split("```crew").next()).unwrap_or("");
    let said = super::ledger::directives_out(text).lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("```")).collect::<Vec<_>>().join(" ").replace("**", "").replace('`', "");
    super::splitcard::asks(&m.text).map_or(said.clone(), |wants| format!("{said} {wants}."))
}

impl Cauldron {
    /// Gets the chat's questions ready, with their fields. Another reply starts them over.
    pub(super) fn quiz_ready(&mut self, chat: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(t) = self.core.as_ref().and_then(|(_, c)| c.peek(chat)) else { return };
        let Some(m) = t.messages.last().filter(|m| m.role != Role::User) else {
            self.crew.ask.quiz.remove(chat);
            return;
        };
        if self.crew.ask.quiz.get(chat).is_some_and(|q| q.msg == m.id) {
            return;
        }
        let asked = askcard::card_for(&t).map(|c| c.1);
        let plain = asked.is_none();
        let qs = asked.unwrap_or_else(|| vec![Question { title: String::new(), text: String::new(), multiple: false, options: Vec::new(), recommended: None }]);
        let notes = (0..qs.len())
            .map(|i| {
                let hint = if plain { "Write back" } else if qs[i].options.is_empty() { "Your answer" } else { "Or say it in your own words" };
                let st = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
                let id = chat.to_string();
                let sub = cx.subscribe_in(&st, window, move |this, st, ev: &InputEvent, window, cx| match ev {
                    InputEvent::PressEnter { .. } => this.quiz_next(&id, window, cx),
                    InputEvent::Change => {
                        this.crew.ask.held |= !st.read(cx).value().is_empty();
                        cx.notify();
                    }
                    _ => {}
                });
                (st, sub)
            })
            .collect();
        self.crew.ask.quiz.insert(chat.to_string(), Quiz { msg: m.id.clone(), picks: vec![Default::default(); qs.len()], qs, plain, step: 0, notes });
    }

    pub(super) fn quiz_focus(&self, chat: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((st, _)) = self.crew.ask.quiz.get(chat).and_then(|q| q.notes.get(q.step)) {
            st.read(cx).focus_handle(cx).focus(window, cx);
        }
    }

    /// The next question, or on the last one sends every answer.
    fn quiz_next(&mut self, chat: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(q) = self.crew.ask.quiz.get_mut(chat) else { return };
        if q.step + 1 < q.qs.len() {
            q.step += 1;
            self.quiz_focus(chat, window, cx);
            return cx.notify();
        }
        let notes: Vec<String> = q.notes.iter().map(|(st, _)| st.read(cx).value().to_string()).collect();
        let text = if q.plain { notes.concat().trim().to_string() } else { askcard::message(&q.qs, &q.picks, &notes) };
        let Some((_, chats)) = self.core.as_ref().filter(|_| !text.is_empty()) else { return };
        match chats.clone().send(chat, &text, Vec::new(), None, self.mode_ctx()) {
            Ok(()) => {
                self.crew.ask.quiz.remove(chat);
                self.peek_close();
                self.refresh();
            }
            Err(e) => self.crew.ask.error = Some(e.to_string()),
        }
        cx.notify();
    }

    fn quiz_pick(&mut self, chat: &str, k: usize, cx: &mut Context<Self>) {
        self.crew.ask.held = true;
        if let Some(q) = self.crew.ask.quiz.get_mut(chat) {
            let many = q.qs[q.step].multiple;
            let p = &mut q.picks[q.step];
            if !p.remove(&k) {
                if !many {
                    p.clear();
                }
                p.insert(k);
            }
        }
        cx.notify();
    }

    pub(super) fn peek_close(&mut self) {
        let a = &mut self.crew.ask;
        (a.id, a.wait, a.inside, a.held, a.error) = (None, None, false, false, None);
    }

    /// The pointer came onto chat `id`'s row, or left it.
    pub(super) fn ask_hover(&mut self, id: String, over: bool, window: &mut Window, cx: &mut Context<Self>) {
        let a = &self.crew.ask;
        // The row under the card's edge says it was left after the card says it was reached.
        if a.held || (!over && a.inside) || self.crew.drag.is_some() || (over && self.crew.dock.open && self.crew.dock.id.as_ref() == Some(&id)) || (over && self.open.as_ref() == Some(&id) && !self.paged()) || self.stream_menu.is_some() {
            return;
        }
        if over && a.id.as_ref() == Some(&id) {
            self.crew.ask.wait = None;
            return;
        }
        let (x, y) = (f32::from(window.mouse_position().x), f32::from(window.mouse_position().y));
        // Longer when one is open already, so crossing other rows on the way to it does not swap it.
        let ms = if !over { 260 } else if a.id.is_some() { 240 } else { 300 };
        self.crew.ask.wait = Some(cx.spawn_in(window, async move |this: WeakEntity<Self>, cx: &mut AsyncWindowContext| {
            cx.background_executor().timer(Duration::from_millis(ms)).await;
            let _ = this.update_in(cx, |t, window, cx| {
                // Clicked meanwhile, it is open already.
                if t.crew.ask.held || (over && t.open.as_ref() == Some(&id) && !t.paged()) {
                    return;
                }
                t.peek_close();
                if over {
                    t.quiz_ready(&id, window, cx);
                    (t.crew.ask.id, t.crew.ask.x, t.crew.ask.y) = (Some(id), x, y);
                }
                cx.notify();
            });
        }));
    }

    /// The questions themselves: where you are, the choices, your own words, Back and Next.
    #[inline(never)]
    pub(super) fn quiz_view(&self, chat: &str, pal: &'static Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let z = self.crew.ask.quiz.get(chat)?;
        let q = &z.qs[z.step];
        let (fg, fg2, fg3) = (c(pal.fg), c(pal.fg2), c(pal.fg3));
        let last = z.step + 1 == z.qs.len();
        let mut col = div().flex().flex_col().gap(px(10.));
        if !z.plain {
            let (title, more) = if q.text.is_empty() { (&q.title, None) } else { (&q.text, (!q.title.is_empty()).then_some(&q.title)) };
            col = col
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .text_size(px(12.5))
                        .text_color(fg3)
                        .child(more.cloned().unwrap_or_else(|| if q.multiple { "Choose any".into() } else { "Question".into() }))
                        .when(z.qs.len() > 1, |d| d.child(div().font_features(tnum()).child(format!("{} of {}", z.step + 1, z.qs.len())))),
                )
                .child(div().text_size(px(14.)).line_height(px(20.)).text_color(fg).child(title.clone()));
        }
        let mut list = div().flex().flex_col().gap(px(3.));
        let (paper, ink) = super::pagekit::paper(pal);
        for (k, o) in q.options.iter().enumerate() {
            let on = z.picks[z.step].contains(&k);
            let (id, many) = (chat.to_string(), q.multiple);
            list = list.child(
                div()
                    .id(("quiz-opt", k))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(9.))
                    .py(px(7.))
                    .rounded(px(10.))
                    .cursor_pointer()
                    .when(on, |d| d.bg(ca(pal.fg, 0.07)))
                    .hover(|d| d.bg(ca(pal.fg, 0.09)))
                    .aria_label(o.label.clone())
                    .aria_selected(on)
                    .child(
                        div()
                            .size(px(17.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .map(|d| if many { d.rounded(px(5.)) } else { d.rounded_full() })
                            .border_1()
                            .border_color(if on { paper } else { ca(pal.fg, 0.22) })
                            .when(on, |d| d.bg(paper).child(glyph("check", 11., ink))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().flex().items_center().gap(px(8.)).text_size(px(13.)).text_color(if on { fg } else { fg2 }).child(o.label.clone()).when(q.recommended == Some(k), |d| d.child(div().text_size(px(11.5)).text_color(said(BLUE, pal)).child("Recommended"))))
                            .when(!o.note.is_empty(), |d| d.child(div().text_size(px(12.)).line_height(px(16.)).text_color(fg3).child(o.note.clone()))),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.quiz_pick(&id, k, cx)))
                    .test_support(),
            );
        }
        let typed = z.notes.get(z.step).is_some_and(|(s, _)| !s.read(cx).value().trim().is_empty());
        let given = typed || !z.picks[z.step].is_empty();
        let field = z.notes.get(z.step).map(|(st, _)| div().id(("quiz-note", z.step)).h(px(36.)).px(px(12.)).flex().items_center().rounded(px(11.)).border_1().border_color(ca(pal.fg, 0.1)).bg(ca(pal.fg, 0.03)).text_color(fg).child(Input::new(st).appearance(false).text_size(px(13.)).p_0()).test_support());
        let any = given || z.picks.iter().any(|p| !p.is_empty());
        let (to, back) = (chat.to_string(), chat.to_string());
        let go = if z.plain { "Send" } else if last { "Send answers" } else if given { "Next" } else { "Skip" };
        let live = !last || any;
        let foot = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .when(z.step > 0, |d| {
                d.child(super::pagekit::action("quiz-back", "arrow-left", "Back", false, pal).on_click(cx.listener(move |this, _, window, cx| {
                    if let Some(q) = this.crew.ask.quiz.get_mut(&back) {
                        q.step = q.step.saturating_sub(1);
                    }
                    this.quiz_focus(&back, window, cx);
                    cx.notify();
                })).test_support())
            })
            .child(div().flex_1())
            .child(super::pagekit::action("quiz-next", if last { "arrow-up" } else { "arrow-right" }, go, given, pal).when(!live, |d| d.opacity(0.45)).on_click(cx.listener(move |this, _, window, cx| {
                if live {
                    this.quiz_next(&to, window, cx);
                }
            })).test_support());
        Some(col.when(!q.options.is_empty(), |d| d.child(list)).children(field).child(foot).into_any_element())
    }

    /// The card of the row the pointer rests on.
    #[inline(never)]
    pub(super) fn peek_card(&self, pal: &'static Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let id = self.crew.ask.id.clone()?;
        let Threads::Ready(v) = &self.threads else { return None };
        let info = v.iter().find(|t| t.id == id)?;
        let t = self.core.as_ref()?.1.peek(&id)?;
        let now = backspace_core::chat::now_ms();
        let (fg, fg2, fg3) = (c(pal.fg), c(pal.fg2), c(pal.fg3));
        let bunnies = self.bunnies();
        let k: Option<&Bunny> = bunnies.iter().find(|k| k.chats.iter().any(|x| x.id == id));
        let (tone, state) = match Now::of(info, now) {
            Some(Now::Asks) => (said(AMBER, pal), "Needs your answer"),
            Some(Now::Failed) => (said(RED, pal), "It failed"),
            Some(Now::Working) => (said(BLUE, pal), "Working"),
            _ => (c(Rgb::hex(GREEN)), "Finished"),
        };
        let says = match &info.failed {
            Some(f) if !f.trim().is_empty() => super::thread::failure(f).reason,
            _ => words(&t),
        };
        let (go, dock) = (id.clone(), id.clone());
        let side = self.open.is_some() && !self.paged();
        let head = div()
            .p(px(15.))
            .flex()
            .flex_col()
            .gap(px(7.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .child(div().flex_1().min_w_0().truncate().text_size(px(14.)).font_weight(FontWeight::MEDIUM).text_color(fg).child(info.title.clone()))
                    .child(div().flex_none().h(px(24.)).px(px(9.)).flex().items_center().rounded_full().border_1().border_color(tone.opacity(0.35)).bg(tone.opacity(0.12)).text_size(px(12.)).text_color(tone).child(state)),
            )
            .when(!says.is_empty(), |d| d.child(div().text_size(px(13.)).line_height(px(19.)).line_clamp(4).text_color(fg2).child(says)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .text_size(px(12.5))
                    .text_color(fg3)
                    .children(k.map(|k| img(art(k.coat, Face::Calm, true)).size(px(20.)).flex_none().rounded(px(6.))))
                    .child(div().min_w_0().truncate().child(k.map_or_else(String::new, |k| k.name.clone())))
                    .child(div().flex_1())
                    .child(div().flex_none().child(ago(info.updated, now)))
                    .when(side, |d| {
                        d.child(super::crew::round("peek-side", "panel-left", "Open it beside this chat", pal).on_click(cx.listener(move |this, _, window, cx| {
                            this.peek_close();
                            this.dock_open(Some(dock.clone()), None, window, cx);
                        })).test_support())
                    })
                    .child(super::crew::round("peek-open", "maximize-2", "Open the chat", pal).on_click(cx.listener(move |this, _, _, cx| {
                        this.peek_close();
                        (this.settings, this.section) = (None, 0);
                        this.open_thread(go.clone());
                        cx.notify();
                    })).test_support()),
            );
        let again = info.failed.is_some().then(|| {
            let id = id.clone();
            div().flex().pb(px(10.)).child(super::pagekit::action("peek-again", "refresh-cw", "Try again", false, pal).on_click(cx.listener(move |this, _, _, cx| {
                match this.core.as_ref().map(|(_, ch)| ch.clone().retry(&id, this.mode_ctx())) {
                    Some(Err(e)) => this.crew.ask.error = Some(e.to_string()),
                    _ => this.peek_close(),
                }
                this.refresh();
                cx.notify();
            })).test_support())
        });
        let run = self.core.as_ref().and_then(|(_, ch)| ch.asked(&id)).map(|(a, more)| self.run_ask(&id, &a, more, pal, cx));
        let ask = if run.is_some() { run } else if info.busy { None } else { self.quiz_view(&id, pal, cx) };
        let over = id.clone();
        let card = div()
            .id("ask-peek")
            .w(px(CARD_W))
            .rounded(px(18.))
            .bg(c(pal.card))
            .border_1()
            .border_color(ca(pal.fg, 0.1))
            .shadow(vec![drop(tokens::shadow::MENU)])
            .font_family(SANS)
            .font_features(sans_features())
            .occlude()
            .aria_label(format!("{}. {state}", info.title))
            .on_hover(cx.listener(move |this, h: &bool, window, cx| {
                this.crew.ask.inside = *h;
                this.ask_hover(over.clone(), *h, window, cx);
            }))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.peek_close();
                cx.notify();
            }))
            .child(head)
            .children(ask.map(|a| div().border_t_1().border_color(ca(pal.fg, 0.08)).p(px(15.)).children(again).child(a)))
            .children(self.crew.ask.error.clone().map(|e| div().px(px(15.)).pb(px(12.)).text_size(px(12.5)).text_color(c(pal.bad)).child(e)));
        // Beside what it was opened from, so the pointer reaches it: a face on the rail, or a row.
        let rail = super::crew::RAIL + 6.0;
        let at = point(px(if self.crew.ask.x < rail { rail } else { self.sidebar_w + 5.0 }), px(self.crew.ask.y - 34.0));
        Some(deferred(gpui::anchored().position(at).snap_to_window_with_margin(px(10.)).child(card.test_support())).with_priority(4).into_any_element())
    }

    /// A face that hops while its chat waits for an answer: at once, then every nine seconds. A
    /// hop is one short animation, so nothing is redrawn between two.
    pub(super) fn hop(&self, id: (&'static str, usize), asks: bool, face: Div, cx: &Context<Self>) -> AnyElement {
        if !asks || cx.reduce_motion() {
            return face.into_any_element();
        }
        let beat = backspace_core::chat::now_ms() / BEAT;
        face.relative()
            .with_animation(SharedString::from(format!("hop-{}-{}-{beat}", id.0, id.1)), Animation::new(Duration::from_millis(900)), |d, t| {
                // Two hops, the second lower.
                let (h, u) = if t < 0.55 { (7.0, t / 0.55) } else { (3.5, (t - 0.55) / 0.45) };
                d.top(px(-h * 4.0 * u * (1.0 - u)))
            })
            .into_any_element()
    }
}
