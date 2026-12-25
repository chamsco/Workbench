//! Questions as a card (Charles, 9 Dec: "like Claude does it"). When a stream's last reply ends
//! with a fenced `ask` block (core asks for one, chat.rs ASK_BRIEF), its questions dock over the
//! chat box one step at a time: each says whether you choose one or any, marks the option the
//! agent recommends, and always has a field for your own words. Back and Next move between them;
//! the last step sends every answer as one message. Typing in the chat box instead answers too:
//! anything you send there replaces the card.

use super::*;
use backspace_core::chat::{Role, Status, Thread};
use gpui_kit::prelude::FluentBuilder;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Choice {
    pub(crate) label: String,
    pub(crate) note: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Question {
    pub(crate) title: String,
    pub(crate) text: String,
    pub(crate) multiple: bool,
    pub(crate) options: Vec<Choice>,
    pub(crate) recommended: Option<usize>,
}

/// Where you are in one reply's questions.
#[derive(Default)]
pub(crate) struct AskState {
    pub(crate) msg: String,
    pub(crate) step: usize,
    pub(crate) picks: Vec<std::collections::BTreeSet<usize>>,
    pub(crate) notes: Vec<(Entity<InputState>, Subscription)>,
}

fn question(v: &serde_json::Value) -> Option<Question> {
    let s = |k: &str| v[k].as_str().unwrap_or("").trim().to_string();
    let options: Vec<Choice> = v["options"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|o| match o {
                    serde_json::Value::String(l) => Some(Choice { label: l.trim().to_string(), note: String::new() }),
                    o => Some(Choice { label: o["label"].as_str()?.trim().to_string(), note: o["note"].as_str().unwrap_or("").trim().to_string() }),
                })
                .filter(|c| !c.label.is_empty())
                .take(8)
                .collect()
        })
        .unwrap_or_default();
    let recommended = v["recommended"]
        .as_u64()
        .map(|i| i as usize)
        .or_else(|| v["options"].as_array()?.iter().position(|o| o["recommended"].as_bool() == Some(true)))
        .filter(|&i| i < options.len());
    let (title, text) = (s("title"), s("question"));
    if text.is_empty() && title.is_empty() {
        return None;
    }
    Some(Question { title, text, multiple: v["multiple"].as_bool().unwrap_or(false), options, recommended })
}

/// The questions in an `ask` block's body: `{"questions": [...]}`, or one question on its own.
pub(crate) fn parse_body(body: &str) -> Option<Vec<Question>> {
    let v: serde_json::Value = serde_json::from_str(body.trim()).ok()?;
    let qs: Vec<Question> = match v["questions"].as_array() {
        Some(a) => a.iter().filter_map(question).take(8).collect(),
        None => question(&v).into_iter().collect(),
    };
    (!qs.is_empty()).then_some(qs)
}

/// The questions of the last `ask` block in `text`, if it has one that reads.
pub(crate) fn parse(text: &str) -> Option<Vec<Question>> {
    let start = text.rfind("```ask")?;
    let body = &text[start + 6..];
    let body = body.split_once("```").map_or(body, |(b, _)| b);
    parse_body(body)
}

/// The reply the card is for: the thread's last message, a finished reply that asks. None while it
/// runs, after a failure, or once you have written since.
pub(crate) fn card_for(t: &Thread) -> Option<(String, Vec<Question>)> {
    let m = t.messages.last()?;
    if m.role == Role::User || m.status != Status::Done || m.error.is_some() {
        return None;
    }
    parse(&m.text).map(|q| (m.id.clone(), q))
}

/// What Send answers sends: one numbered line per question, with your note under it. A question
/// left blank says so, so the agent knows it is its call.
pub(crate) fn message(qs: &[Question], picks: &[std::collections::BTreeSet<usize>], notes: &[String]) -> String {
    let mut out = String::from("My answers:\n");
    for (i, q) in qs.iter().enumerate() {
        let name = if q.title.is_empty() { q.text.clone() } else { q.title.clone() };
        let chosen: Vec<&str> = picks.get(i).into_iter().flatten().filter_map(|&k| q.options.get(k)).map(|c| c.label.as_str()).collect();
        let note = notes.get(i).map(|n| n.trim()).unwrap_or("");
        let answer = match (chosen.is_empty(), note.is_empty()) {
            (true, true) => "no preference, your call".to_string(),
            (true, false) => note.to_string(),
            (false, _) => chosen.join(", "),
        };
        out.push_str(&format!("\n{}. {name}: {answer}", i + 1));
        if !chosen.is_empty() && !note.is_empty() {
            out.push_str(&format!("\n   Note: {note}"));
        }
    }
    out
}

impl Cauldron {
    /// The fields for the open stream's questions, made with the window they live in.
    pub(super) fn ensure_ask_card(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((msg, qs)) = self.thread.as_ref().and_then(card_for) else { return };
        if self.ask_card.msg == msg {
            return;
        }
        let notes = (0..qs.len())
            .map(|_| {
                let st = cx.new(|cx| InputState::new(window, cx).placeholder("Add a note, or answer in your own words"));
                let sub = cx.subscribe_in(&st, window, |this, _, ev: &InputEvent, window, cx| {
                    if let InputEvent::PressEnter { .. } = ev {
                        this.ask_next(window, cx);
                    }
                });
                (st, sub)
            })
            .collect();
        self.ask_card = AskState { msg, step: 0, picks: vec![Default::default(); qs.len()], notes };
    }

    fn ask_pick(&mut self, k: usize, multiple: bool, cx: &mut Context<Self>) {
        let st = &mut self.ask_card;
        let Some(p) = st.picks.get_mut(st.step) else { return };
        if !p.remove(&k) {
            if !multiple {
                p.clear();
            }
            p.insert(k);
        }
        cx.notify();
    }

    fn ask_focus_note(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((st, _)) = self.ask_card.notes.get(self.ask_card.step) {
            let f = st.read(cx).focus_handle(cx);
            window.focus(&f, cx);
        }
    }

    fn ask_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.ask_card.step = self.ask_card.step.saturating_sub(1);
        self.ask_focus_note(window, cx);
        cx.notify();
    }

    /// Next, or on the last step Send answers.
    fn ask_next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, qs)) = self.thread.as_ref().and_then(card_for) else { return };
        if self.ask_card.step + 1 < qs.len() {
            self.ask_card.step += 1;
            self.ask_focus_note(window, cx);
            cx.notify();
            return;
        }
        let (Some(id), Some((_, chats))) = (self.open.clone(), self.core.as_ref()) else { return };
        let chats = chats.clone();
        let notes: Vec<String> = self.ask_card.notes.iter().map(|(st, _)| st.read(cx).value().to_string()).collect();
        let text = message(&qs, &self.ask_card.picks, &notes);
        self.session_pick = None;
        match chats.send(&id, &text, Vec::new(), None, self.mode_ctx()) {
            Ok(()) => self.send_error = None,
            Err(e) => self.send_error = Some(e.to_string()),
        }
        self.ask_card = AskState::default();
        self.refresh();
        cx.notify();
    }

    /// The card over the box, when the open stream's last reply asks.
    #[inline(never)]
    pub(super) fn ask_el(&self, t: &Thread, pal: &'static Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (msg, qs) = card_for(t)?;
        let st = &self.ask_card;
        if st.msg != msg {
            return None;
        }
        let step = st.step.min(qs.len() - 1);
        let q = &qs[step];
        let picked = st.picks.get(step).cloned().unwrap_or_default();
        let (fg, fg2, fg3) = (c(pal.fg), c(pal.fg2), c(pal.fg3));
        let last = step + 1 == qs.len();
        let kind = if q.multiple { "Choose any" } else { "Choose one" };
        let note = st.notes.get(step).map(|(s, _)| s.clone());
        let typed = note.as_ref().is_some_and(|n| !n.read(cx).value().trim().is_empty());

        // The shell's header: what this is, and where you are in it.
        let dots = div().flex().items_center().gap(px(4.)).children((0..qs.len()).map(|i| {
            let answered = st.picks.get(i).is_some_and(|p| !p.is_empty()) || st.notes.get(i).is_some_and(|(n, _)| !n.read(cx).value().trim().is_empty());
            div()
                .h(px(6.))
                .w(px(if i == step { 16. } else { 6. }))
                .rounded_full()
                .bg(if i == step { c(pal.fg) } else if answered { ca(pal.fg, 0.45) } else { ca(pal.fg, 0.16) })
        }));
        let head = div()
            .h(px(36.))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.))
            .pl(px(12.))
            .pr(px(10.))
            .child(glyph("circle-question-mark", 14., fg2))
            .child(div().text_size(px(13.)).text_color(fg).child(if qs.len() == 1 { "A question before I go on".to_string() } else { format!("{} questions before I go on", qs.len()) }))
            .child(div().flex_1())
            .when(qs.len() > 1, |d| d.child(div().text_size(px(12.)).text_color(fg3).font_features(tnum()).child(format!("{} of {}", step + 1, qs.len()))).child(dots));

        // One option: a radio or a box, its label, its note, and the agent's pick marked.
        let mut list = div().flex().flex_col().gap(px(2.));
        for (k, o) in q.options.iter().enumerate() {
            let on = picked.contains(&k);
            let multiple = q.multiple;
            let mark = div()
                .size(px(16.))
                .mt(px(1.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .border_1()
                .border_color(if on { c(pal.accent) } else { c(pal.line_strong) })
                .map(|d| if multiple { d.rounded(px(4.)) } else { d.rounded_full() })
                .when(on && multiple, |d| d.bg(c(pal.accent)).child(glyph("check", 11., c(pal.raised))))
                .when(on && !multiple, |d| d.child(div().size(px(8.)).rounded_full().bg(c(pal.accent))));
            let row = div()
                .id(("ask-opt", k))
                .flex()
                .items_start()
                .gap(px(10.))
                .px(px(10.))
                .py(px(8.))
                .rounded(px(radius::CONTROL))
                .cursor_pointer()
                .when(on, |d| d.bg(ca(pal.fg, 0.06)))
                .hover(|d| d.bg(c(pal.hover)))
                .aria_label(o.label.clone())
                .aria_selected(on)
                .child(div().w(px(16.)).flex_none().text_size(px(11.)).mt(px(2.)).text_color(fg3).font_features(tnum()).child(format!("{}", k + 1)))
                .child(mark)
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
                                .gap(px(8.))
                                .child(div().min_w_0().text_size(px(13.5)).text_color(if on { fg } else { fg2 }).child(o.label.clone()))
                                .when(q.recommended == Some(k), |d| {
                                    d.child(div().flex_none().px(px(6.)).py(px(1.)).rounded(px(radius::CONTROL)).bg(ca(pal.accent, 0.14)).text_size(px(11.)).text_color(c(pal.accent)).child("Recommended"))
                                }),
                        )
                        .when(!o.note.is_empty(), |d| d.child(div().text_size(px(12.)).line_height(px(17.)).text_color(fg3).child(o.note.clone()))),
                )
                .on_click(cx.listener(move |this, _, _, cx| this.ask_pick(k, multiple, cx)))
                .test_support();
            list = list.child(row);
        }

        // Your own words, always there.
        let field = note.map(|n| {
            div()
                .id(("ask-note", step))
                .h(px(34.))
                .px(px(10.))
                .flex()
                .items_center()
                .gap(px(8.))
                .rounded(px(radius::CONTROL))
                .border_1()
                .border_color(c(pal.line))
                .bg(ca(pal.fg, 0.03))
                .child(glyph("pencil", 12., fg3))
                .child(div().flex_1().min_w_0().child(Input::new(&n).appearance(false).text_size(px(13.)).p_0()))
                .test_support()
        });

        let btn = |id: &'static str| div().id(id).h(px(28.)).px(px(12.)).flex().items_center().gap(px(6.)).rounded(px(radius::CONTROL)).cursor_pointer().text_size(px(12.5)).pressed();
        let back = (step > 0).then(|| {
            btn("ask-back")
                .button_face(pal)
                .shadow(super::lift(super::Lift::Button, pal))
                .text_color(fg2)
                .aria_label("Back")
                .child(glyph("chevron-left", 12., fg3))
                .child("Back")
                .on_click(cx.listener(|this, _, window, cx| this.ask_back(window, cx)))
                .test_support()
        });
        let answered = !picked.is_empty() || typed;
        let go = if last { "Send answers" } else if answered { "Next" } else { "Skip" };
        let next = btn("ask-next")
            .primary_face(pal)
            .shadow(super::lift(super::Lift::Button, pal))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(c(Rgb::hex(0x111111)))
            .aria_label(go)
            .child(go)
            .child(glyph(if last { "arrow-up" } else { "chevron-right" }, 12., c(Rgb::hex(0x111111))))
            .on_click(cx.listener(|this, _, window, cx| this.ask_next(window, cx)))
            .test_support();
        let foot = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .pt(px(2.))
            .child(div().text_size(px(11.5)).text_color(fg3).child(kind))
            .child(div().flex_1())
            .children(back)
            .child(next);

        // Tuff UI's Panel, set into the shell like the chat box below.
        let panel = div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .px(px(12.))
            .pt(px(12.))
            .pb(px(10.))
            .rounded(px(super::newthread::PANEL_R))
            .bg(super::well_fill(self.painting, pal, super::backdrop::GLASS_COMPOSER))
            .shadow(super::lift(super::Lift::Well, pal))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .px(px(2.))
                    .when(!q.title.is_empty(), |d| d.child(div().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).text_color(fg).child(q.title.clone())))
                    .when(!q.text.is_empty(), |d| d.child(div().text_size(px(13.)).line_height(px(19.)).text_color(fg2).child(q.text.clone()))),
            )
            .child(list)
            .children(field)
            .child(foot);

        Some(
            div()
                .id("ask-card")
                .flex_none()
                .flex()
                .flex_col()
                .w_full()
                .max_w(px(super::thread::REPLY_W))
                .mx_auto()
                .button_face(pal)
                .shadow(super::lift(super::Lift::Button, pal))
                .rounded(px(super::newthread::CARD_R))
                .px(px(6.))
                .pb(px(6.))
                .child(head)
                .child(panel)
                .child(div().flex().items_center().gap(px(6.)).px(px(12.)).pt(px(6.)).pb(px(1.)).text_size(px(11.5)).text_color(fg3).child(glyph("corner-down-right", 11., fg3)).child("Or type in the chat box below: whatever you send there answers these instead."))
                .test_support()
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::super::thread::tests::{data_replying, open_data};
    use super::{message, parse, Question};
    use backspace_core::chat::Role;
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::{AppContext, TestAppContext};

    /// The mistake: answers kept per screen instead of per question, so Back and Next lose or mix
    /// them. Two steps, one choose-one and one choose-any: picks on each survive moving between
    /// them and all go out as one message.
    #[gpui_kit::test]
    fn the_question_card_walks_steps_and_sends_every_answer(cx: &mut TestAppContext) {
        let reply = "Two things first.\n\n```ask\n{\"questions\": [{\"title\": \"Goal\", \"question\": \"One or many?\", \"options\": [\"One\", \"Many\"], \"recommended\": 1}, {\"title\": \"States\", \"question\": \"Which states?\", \"multiple\": true, \"options\": [{\"label\": \"Streaming\"}, {\"label\": \"Thinking\"}, {\"label\": \"Working\"}]}]}\n```";
        let (handle, chats) = open_data(cx, data_replying(reply));
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.click(("thread", 0usize), cx);
            window.render_frame(cx);
            assert!(window.try_find("ask-card").is_some(), "the questions sit over the box");
            window.click(("ask-opt", 0usize), cx);
            window.click(("ask-opt", 1usize), cx);
            window.render_frame(cx);
            assert_eq!(window.find(("ask-opt", 0usize)).selected(), Some(false), "choose one: a second pick replaces the first");
            window.click("ask-next", cx);
            window.render_frame(cx);
            window.click(("ask-opt", 0usize), cx);
            window.click(("ask-opt", 2usize), cx);
            window.click("ask-back", cx);
            window.render_frame(cx);
            assert_eq!(window.find(("ask-opt", 1usize)).selected(), Some(true), "back keeps the first answer");
            window.click("ask-next", cx);
            window.render_frame(cx);
            window.click("ask-next", cx);
        })
        .unwrap();
        let t = chats.peek("t1").unwrap();
        let sent = t.messages.iter().rev().find(|m| m.role == Role::User).unwrap();
        assert_eq!(sent.text, "My answers:\n\n1. Goal: Many\n2. States: Streaming, Working");
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("ask-card").is_none(), "gone once you have answered");
        })
        .unwrap();
    }

    /// A blank question tells the agent it is its call; a note alone is the answer.
    #[test]
    fn unanswered_and_written_answers_read_plainly() {
        let qs: Vec<Question> = parse("```ask\n{\"questions\": [{\"title\": \"A\", \"question\": \"?\", \"options\": [\"x\"]}, {\"title\": \"B\", \"question\": \"?\", \"options\": [\"y\"]}]}\n```").unwrap();
        let text = message(&qs, &[Default::default(), Default::default()], &["".into(), "neither, use z".into()]);
        assert!(text.contains("1. A: "));
        assert!(!text.contains("1. A: \n"), "{text}");
        assert!(text.contains("2. B: neither, use z"), "{text}");
    }
}
