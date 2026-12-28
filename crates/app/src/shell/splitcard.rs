//! A new project shows its split before anything starts (Charles, 28 Dec: "Build it, show me
//! first"): the main thread ends its reply with a `crew` block (core's `SPLIT_BRIEF`), and the slip
//! on the chat box lists the threads it wants, each to keep or leave out. Until Start is pressed
//! core gives the thread no way to open any.

use super::crewside::BLUE;
use super::pagekit::{action, paper};
use super::slips::{slip, state};
use super::*;
use backspace_core::chat::{Role, Status, Thread};
use gpui_kit::prelude::FluentBuilder;
use std::collections::HashSet;

/// A thread the project wants: its name and its job.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Piece {
    pub title: String,
    pub job: String,
}

/// The split in a `crew` block's body.
pub(super) fn parse_body(body: &str) -> Vec<Piece> {
    let v: serde_json::Value = serde_json::from_str(body.trim()).unwrap_or_default();
    let word = |i: &serde_json::Value, k: &str| i[k].as_str().unwrap_or("").trim().to_string();
    v["threads"].as_array().into_iter().flatten().map(|i| Piece { title: word(i, "title"), job: word(i, "job") }).filter(|p| !p.title.is_empty()).take(backspace_core::chat::MAX_SIDES as usize).collect()
}

/// The split waiting for your yes: in the last reply of a project that has not started.
fn card_for(t: &Thread) -> Option<(String, Vec<Piece>)> {
    let m = t.messages.last().filter(|m| t.split && m.role != Role::User && m.status == Status::Done && m.error.is_none())?;
    let body = &m.text[m.text.rfind("```crew")? + 7..];
    let list = parse_body(body.split_once("```").map_or(body, |(b, _)| b));
    (!list.is_empty()).then(|| (m.id.clone(), list))
}

/// The split as a line in the sidebar.
pub(super) fn asks(text: &str) -> Option<String> {
    let body = &text[text.rfind("```crew")? + 7..];
    match parse_body(body.split_once("```").map_or(body, |(b, _)| b)).len() {
        0 => None,
        1 => Some("Wants to open a thread".into()),
        n => Some(format!("Wants to open {n} threads")),
    }
}

/// What Start sends.
fn message(list: &[Piece], left: &HashSet<usize>) -> String {
    let mut s = String::from("Start these threads now:\n");
    for (n, (_, p)) in list.iter().enumerate().filter(|(i, _)| !left.contains(i)).enumerate() {
        s.push_str(&format!("\n{}. {}: {}", n + 1, p.title, p.job));
    }
    let out: Vec<&str> = list.iter().enumerate().filter(|(i, _)| left.contains(i)).map(|(_, p)| p.title.as_str()).collect();
    if !out.is_empty() {
        s.push_str(&format!("\n\nLeave out: {}.", out.join(", ")));
    }
    s
}

impl Cauldron {
    #[inline(never)]
    pub(super) fn split_slip(&self, t: &Thread, pal: &'static Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (msg, list) = card_for(t)?;
        let none = HashSet::new();
        let left = if self.crew.split.0 == msg { &self.crew.split.1 } else { &none };
        let n = list.len() - left.len();
        let (white, ink) = paper(pal);
        let mut rows = div().id("split-rows").max_h(px(230.)).overflow_y_scroll().flex().flex_col();
        for (i, p) in list.iter().enumerate() {
            let (on, m) = (!left.contains(&i), msg.clone());
            let tick = div().mt(px(2.)).size(px(16.)).flex_none().flex().items_center().justify_center().rounded(px(5.)).border_1();
            rows = rows.child(
                div()
                    .id(("split-row", i))
                    .flex()
                    .gap(px(11.))
                    .px(px(6.))
                    .py(px(6.))
                    .rounded(px(9.))
                    .cursor_pointer()
                    .hover(|d| d.bg(ca(pal.fg, 0.05)))
                    .when(!on, |d| d.opacity(0.5))
                    .aria_label(p.title.clone())
                    .aria_selected(on)
                    .child(if on { tick.border_color(white).bg(white).child(glyph("check", 11., ink)) } else { tick.border_color(ca(pal.fg, 0.3)) })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_color(c(pal.fg)).font_weight(FontWeight::MEDIUM).child(p.title.clone()))
                            .when(!p.job.is_empty(), |d| d.child(div().text_size(px(12.5)).line_height(px(18.)).line_clamp(2).text_color(c(pal.fg2)).child(p.job.clone()))),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.crew.split.0 != m {
                            this.crew.split = (m.clone(), HashSet::new());
                        }
                        if !this.crew.split.1.remove(&i) {
                            this.crew.split.1.insert(i);
                        }
                        cx.notify();
                    }))
                    .test_support(),
            );
        }
        let (id, text) = (t.id.clone(), message(&list, left));
        let head = div()
            .h(px(29.))
            .flex()
            .items_center()
            .gap(px(10.))
            .child(state("The split", BLUE, pal))
            .child(div().flex_1().min_w_0().truncate().text_color(c(pal.fg3)).child("Nothing starts before your yes"));
        let go = match n {
            0 => "Pick one".to_string(),
            1 => "Start it".into(),
            _ if left.is_empty() => format!("Start all {n}"),
            _ => format!("Start {n}"),
        };
        let foot = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .pt(px(4.))
            .child(action("split-go", "play", go, true, pal).when(n == 0, |d| d.opacity(0.4)).when(n > 0, |d| {
                d.on_click(cx.listener(move |this, _, _, cx| {
                    let Some((_, chats)) = &this.core else { return };
                    let done = chats.start_split(&id).and_then(|_| this.send_with_files(&id, &text, &[], None));
                    this.send_error = done.err().map(|e| e.to_string());
                    this.refresh();
                    cx.notify();
                }))
            }).test_support())
            .child(div().text_size(px(12.5)).text_color(c(pal.fg3)).child("Or say below what to change"));
        Some(slip("split-slip", pal).gap(px(6.)).child(head).child(rows.test_support()).child(foot).test_support().into_any_element())
    }
}
