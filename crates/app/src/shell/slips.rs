//! What an open chat needs from you, in one place (Charles, 27 Dec: "in a working thread how would
//! you show an error, a follow up, a question"). In the bunnies' look a slip rises from behind the
//! chat box, with the bunny on top of it: red when the reply stopped, blue for what you lined up,
//! green when it is done. Questions take the box's own place, so there is one field to answer in.
//! The chat itself keeps a quiet line. What it says and does is the cards' (thread.rs `failure`,
//! askcard.rs, donecard.rs, queue.rs), as the other looks show them.

use super::crewside::{said, AMBER, BLUE, GREEN, RED};
use super::pagekit::action;
use super::*;
use backspace_core::chat::{Asked, Role, Say, Status, Thread};
use gpui_kit::prelude::FluentBuilder;

/// How far the box's edges stand out past a slip's.
const INSET: f32 = 12.0;

pub(super) fn slip(id: &'static str, pal: &'static Palette) -> Stateful<Div> {
    div()
        .id(id)
        .mx(px(INSET))
        .flex_none()
        .flex()
        .flex_col()
        .px(px(13.))
        .py(px(9.))
        .rounded_t(px(14.))
        .border_1()
        .border_b_0()
        .border_color(ca(pal.fg, 0.08))
        .bg(super::thread::mix(pal.panel, pal.fg, 0.025))
        .text_size(px(13.))
        .line_height(px(19.))
}

/// The state's dot and its word.
pub(super) fn state(word: &'static str, tone: u32, pal: &'static Palette) -> Div {
    let col = if tone == GREEN && pal.panel.0 < 0x80 { c(Rgb::hex(GREEN)) } else if tone == GREEN { c(pal.ok) } else { said(tone, pal) };
    div().flex_none().flex().items_center().gap(px(8.)).font_weight(FontWeight::MEDIUM).text_color(col).child(div().size(px(7.)).rounded_full().bg(col)).child(word)
}

/// The command an approval is about, or the tool's input when it is not a command.
fn command(a: &Asked) -> String {
    let v: serde_json::Value = serde_json::from_str(&a.input).unwrap_or_default();
    v["command"].as_str().map(str::to_string).unwrap_or_else(|| a.input.clone())
}

/// "Wants to run pnpm deploy", for a line.
pub(super) fn wants(a: &Asked) -> String {
    if a.tool == "Bash" { format!("Wants to run {}", command(a).lines().next().unwrap_or_default()) } else { format!("Wants to use {}", a.tool) }
}

/// What a command does that is hard to take back, in plain words. A help to notice, not a check:
/// a command without a line here is not thereby safe.
fn risk(cmd: &str) -> Option<&'static str> {
    let words: Vec<&str> = cmd.split(|ch: char| ch.is_whitespace() || matches!(ch, ';' | '|' | '&' | '(' | ')')).filter(|w| !w.is_empty()).collect();
    let has = |w: &str| words.contains(&w);
    let pair = |a: &str, b: &str| words.windows(2).any(|w| w[0] == a && w[1] == b);
    if has("sudo") {
        Some("Runs with administrator rights")
    } else if ["rm", "rmdir", "del", "Remove-Item"].iter().any(|w| has(w)) || pair("git", "clean") {
        Some("Deletes files")
    } else if pair("git", "reset") && has("--hard") || pair("git", "checkout") && has("--") || pair("git", "restore") {
        Some("Throws away changes that are not committed")
    } else if pair("git", "push") {
        Some(if has("--force") || has("-f") { "Rewrites what is on the remote" } else { "Sends commits to the remote" })
    } else if has("publish") || has("deploy") {
        Some("Makes something public")
    } else if (has("curl") || has("wget") || has("iwr")) && (has("sh") || has("bash") || has("iex")) {
        Some("Runs a script from the internet")
    } else {
        None
    }
}

/// What a yes for the whole chat would cover, short enough for a button.
fn always(rules: &[String]) -> Option<String> {
    let one = match rules {
        [] => return None,
        [r] => r.strip_prefix("Bash(").and_then(|r| r.strip_suffix(')')).map(|r| r.trim_end_matches(":*").trim_end_matches(" *").to_string()),
        _ => None,
    };
    Some(one.filter(|r| r.chars().count() <= 26).map_or_else(|| "Always in this chat".into(), |r| format!("Always allow {r}")))
}

/// The question a reply ends on, when it asks in plain words.
pub(super) fn question(text: &str) -> Option<String> {
    let l = text.trim_end().lines().rev().map(str::trim).find(|l| !l.is_empty())?.trim_end_matches(['*', '_']);
    let from = l[..l.len().checked_sub(1)?].rfind(['.', '!', '?', ':']).filter(|i| l[i + 1..].starts_with([' ', '*'])).map_or(0, |i| i + 1);
    l.ends_with('?').then(|| l[from..].trim_matches(['*', ' ']).to_string())
}

/// It can be answered with a yes or a no: it opens like one, and offers no other choice.
fn yes_no(q: &str) -> bool {
    let first = q.split_whitespace().next().unwrap_or("").to_lowercase();
    !format!(" {} ", q.to_lowercase()).contains(" or ") && !q.to_lowercase().contains(" ou ") && ["should", "shall", "do", "does", "is", "are", "can", "could", "would", "will", "want", "ready", "ok", "okay", "may"].contains(&first.as_str())
}

/// The failed reply a slip speaks for: the last one, unless you wrote since.
fn failed(t: &Thread) -> Option<(&str, &str)> {
    let m = t.messages.last().filter(|m| m.role != Role::User && m.status == Status::Error)?;
    Some((m.id.as_str(), m.error.as_deref().unwrap_or("It stopped with an error.")))
}

impl Cauldron {
    /// The open chat's questions stand where its box does, until you ask for the box back.
    pub(super) fn asks_in_box(&self, t: &Thread) -> bool {
        self.crew.on && self.crew.ask.free.as_ref() != t.messages.last().map(|m| &m.id) && super::askcard::card_for(t).is_some() && self.crew.ask.quiz.contains_key(&t.id)
    }

    /// All that stands on the box, joined to it: the plan at the back, then what the chat needs.
    pub(super) fn box_top(&self, t: &Thread, pal: &'static Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let front = self.slips(t, pal, cx);
        let two = front.is_some() && !self.asks_in_box(t) || self.queued.get(&t.id).is_some_and(|q| !q.is_empty());
        let plan = self.plan_el(t, pal, cx).map(|p| div().when(two, |d| d.px(px(INSET))).child(p));
        if plan.is_none() && front.is_none() {
            return None;
        }
        // The column leaves a gap over the box; this closes it.
        let gap = if self.asks_in_box(t) { 0. } else { -6. };
        Some(div().w_full().max_w(px(super::thread::REPLY_W)).mx_auto().mb(px(gap)).flex().flex_col().children(plan).children(front).into_any_element())
    }

    /// What stands on the box, or in its place.
    #[inline(never)]
    pub(super) fn slips(&self, t: &Thread, pal: &'static Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        if let Some((a, more)) = self.core.as_ref().and_then(|(_, ch)| ch.asked(&t.id)) {
            let body = self.run_ask(&t.id, &a, more, pal, cx);
            return Some(slip("run-slip", pal).child(body).test_support().into_any_element());
        }
        if self.asks_in_box(t) {
            return self.ask_box(t, pal, cx);
        }
        if super::askcard::card_for(t).is_some() {
            return Some(self.ask_slip(pal, cx));
        }
        if let Some((msg, e)) = failed(t) {
            return Some(self.stop_slip(t, msg, e, pal, cx));
        }
        self.split_slip(t, pal, cx).or_else(|| self.done_slip(t, pal, cx)).or_else(|| self.words_slip(t, pal, cx))
    }

    /// A working reply waits for your yes: what it wants to run, what is hard to take back about it,
    /// and the answers. Stands on the box, in the sidebar's card and in the side panel.
    #[inline(never)]
    pub(super) fn run_ask(&self, chat: &str, a: &Asked, more: usize, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let cmd = command(a);
        let why = serde_json::from_str::<serde_json::Value>(&a.input).ok().and_then(|v| v["description"].as_str().map(str::to_string)).filter(|_| a.tool == "Bash");
        let risk = risk(&cmd).filter(|_| a.tool == "Bash");
        let btn = |id: &'static str, icon: &'static str, label: String, strong: bool, say: Say, cx: &mut Context<Self>| {
            let (chat, ask) = (chat.to_string(), a.id.clone());
            action(id, icon, label, strong, pal)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some((_, ch)) = &this.core {
                        ch.say(&chat, &ask, say);
                    }
                    this.refresh();
                    cx.notify();
                }))
                .test_support()
        };
        let word: &'static str = if a.tool == "Bash" { "Wants to run" } else { "Wants to use a tool" };
        div()
            .flex()
            .flex_col()
            .gap(px(9.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .text_size(px(13.))
                    .child(state(word, AMBER, pal))
                    .child(div().flex_1().min_w_0().truncate().text_color(c(pal.fg3)).child(why.unwrap_or_else(|| if a.tool == "Bash" { "a command".into() } else { a.tool.clone() })))
                    .when(more > 0, |d| d.child(div().flex_none().text_size(px(12.)).text_color(c(pal.fg3)).child(format!("{more} more after this")))),
            )
            .child(div().id("run-command").max_h(px(112.)).overflow_y_scroll().px(px(11.)).py(px(8.)).rounded(px(10.)).bg(ca(pal.fg, 0.05)).font_family(crate::ui::SANS_MONO).text_size(px(12.)).line_height(px(18.)).text_color(c(pal.fg)).children(cmd.lines().map(|l| div().child(l.to_string()))))
            .children(risk.map(|r| div().flex().items_center().gap(px(7.)).text_size(px(12.5)).text_color(said(RED, pal)).child(glyph("triangle-alert", 13., said(RED, pal))).child(r)))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(7.))
                    .child(btn("run-yes", "check", "Allow".into(), risk.is_none(), Say::Once, cx))
                    // A risky one is asked about every time.
                    .children(always(&a.rules).filter(|_| risk.is_none()).map(|l| btn("run-always", "", l, false, Say::Always, cx)))
                    .child(btn("run-no", "x", "No".into(), false, Say::No, cx)),
            )
            .into_any_element()
    }

    /// It asked in plain words: the question, and a yes or a no where those answer it.
    fn words_slip(&self, t: &Thread, pal: &'static Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let m = t.messages.last().filter(|m| m.role != Role::User && m.status == Status::Done)?;
        let q = question(&super::ledger::directives_out(&m.text))?;
        let quick = yes_no(&q);
        let btn = |id: &'static str, label: &'static str, strong: bool, cx: &mut Context<Self>| {
            let chat = t.id.clone();
            action(id, "", label, strong, pal)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.send_error = this.send_with_files(&chat, label, &[], None).err().map(|e| e.to_string());
                    this.refresh();
                    cx.notify();
                }))
                .test_support()
        };
        Some(
            slip("words-slip", pal)
                .child(
                    div()
                        .min_h(px(29.))
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(state("Asks you", AMBER, pal))
                        .child(div().flex_1().min_w_0().line_clamp(2).text_color(c(pal.fg)).child(q))
                        .when(quick, |d| d.child(btn("words-yes", "Yes", true, cx)).child(btn("words-no", "No", false, cx)))
                        // The bunny sits over the right end.
                        .when(!quick, |d| d.child(div().flex_none().text_color(c(pal.fg3)).child("Answer below"))),
                )
                .test_support()
                .into_any_element(),
        )
    }

    fn ask_box(&self, t: &Thread, pal: &'static Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let msg = t.messages.last()?.id.clone();
        let quiz = self.quiz_view(&t.id, pal, cx)?;
        Some(
            div()
                .id("ask-box")
                .flex_none()
                .w_full()
                .max_w(px(super::thread::REPLY_W))
                .mx_auto()
                .flex()
                .flex_col()
                .gap(px(10.))
                .px(px(16.))
                .pt(px(12.))
                .pb(px(14.))
                .rounded_t(px(15.))
                .border_1()
                .border_b_0()
                .border_color(ca(pal.fg, 0.08))
                .bg(c(if pal.panel.0 < 0x80 { pal.card } else { pal.panel }))
                .child(
                    div().flex().items_center().text_size(px(13.)).child(state("Needs your answer", AMBER, pal)).child(div().flex_1()).child(
                        div()
                            .id("ask-free")
                            .px(px(8.))
                            .py(px(3.))
                            .rounded_full()
                            .cursor_pointer()
                            .hover(|d| d.bg(ca(pal.fg, 0.07)))
                            .text_size(px(12.5))
                            .text_color(c(pal.fg3))
                            .aria_label("Write a message instead")
                            .child("Write a message instead")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.crew.ask.free = Some(msg.clone());
                                cx.notify();
                            }))
                            .test_support(),
                    ),
                )
                .child(quiz)
                .children(self.crew.ask.error.clone().map(|e| div().text_size(px(12.5)).text_color(c(pal.bad)).child(e)))
                .test_support()
                .into_any_element(),
        )
    }

    /// You took the box back: the questions wait on it.
    fn ask_slip(&self, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        slip("ask-slip", pal)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(state("Needs your answer", AMBER, pal))
                    .child(div().flex_1().min_w_0().truncate().text_color(c(pal.fg3)).child("What you send replaces the answers"))
                    .child(action("ask-again", "", "Show the questions", false, pal).on_click(cx.listener(|this, _, _, cx| {
                        this.crew.ask.free = None;
                        cx.notify();
                    })).test_support()),
            )
            .test_support()
            .into_any_element()
    }

    /// The reply stopped: why, and the ways on.
    fn stop_slip(&self, t: &Thread, msg: &str, e: &str, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let f = super::thread::failure(e);
        let shown = self.err_open.contains(msg);
        let (tid, id, mid) = (t.id.clone(), t.id.clone(), msg.to_string());
        // Out of quota, trying the same model again stops the same way: another one leads.
        let why = f.reason.to_lowercase();
        let limit = ["limit", "quota", "credit"].iter().any(|w| why.contains(w));
        let out = ["sign in", "signed in", "logged in", "unauthorized", "401"].iter().any(|w| e.to_lowercase().contains(w));
        let limit = limit || out;
        let enter = out.then(|| self.start.providers.iter().find(|s| s.provider == t.route.provider)).flatten().map(|s| {
            let (prov, login) = (s.provider.clone(), s.logins.get(s.active).and_then(|l| l.id.clone()));
            action("slip-sign-in", "", format!("Sign in to {}", s.name), true, pal).on_click(cx.listener(move |this, _, _, cx| this.sign_in(&prov, login.as_deref(), cx))).test_support()
        });
        let retry = action("slip-retry", "refresh-cw", "Try again", !limit, pal).on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(Err(e)) = this.core.as_ref().map(|(_, ch)| ch.clone().retry(&id, this.mode_ctx())) {
                            this.send_error = Some(e.to_string());
                        }
                        this.refresh();
                        cx.notify();
                    })).test_support();
        let model = action("slip-model", "", "Change model", limit && enter.is_none(), pal).on_click(cx.listener(move |this, _, _, cx| {
                        this.start.route_menu = Some(super::subs::PickFor::Thread(tid.clone()));
                        cx.notify();
                    })).test_support();
        slip("stop-slip", pal)
            .gap(px(8.))
            .aria_label(e.to_string())
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(10.))
                    .child(state("Stopped", RED, pal))
                    .child(div().flex_1().min_w_0().text_color(c(pal.fg)).child(f.reason.clone()).children(f.hint.map(|h| div().text_size(px(12.5)).text_color(c(pal.fg3)).child(h)))),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .children(enter)
                    .children(if limit { [model, retry] } else { [retry, model] })
                    .when(!f.output.is_empty(), |d| {
                        d.child(action("slip-output", if shown { "chevron-down" } else { "chevron-right" }, if shown { "Hide output" } else { "Show output" }, false, pal).on_click(cx.listener(move |this, _, _, cx| {
                            if !this.err_open.remove(&mid) {
                                this.err_open.insert(mid.clone());
                            }
                            cx.notify();
                        })).test_support())
                    }),
            )
            .when(shown && !f.output.is_empty(), |d| {
                d.child(div().id("slip-lines").max_h(px(150.)).overflow_y_scroll().p(px(10.)).rounded(px(10.)).bg(ca(pal.fg, 0.04)).font_family(crate::ui::SANS_MONO).text_size(px(11.5)).line_height(px(17.)).text_color(c(pal.fg3)).children(f.output.iter().map(|l| div().child(l.clone()))))
            })
            .test_support()
            .into_any_element()
    }

    /// It finished: what could come next, to tick and send.
    fn done_slip(&self, t: &Thread, pal: &'static Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (msg, items) = super::donecard::card_for(t)?;
        let mine = self.done_card.msg == msg;
        let on = |i: usize| mine && self.done_card.picked.contains(&i);
        let n = (0..items.len()).filter(|i| on(*i)).count();
        // Why the one picked last helps, in place of a "?" on each.
        let why = if mine { self.done_card.why.and_then(|i| items.get(i)).map(|x| x.why.clone()).filter(|w| !w.is_empty()) } else { None };
        let (paper, ink) = super::pagekit::paper(pal);
        let mut chips = div().flex().flex_wrap().gap(px(6.));
        for (i, it) in items.iter().enumerate() {
            let (lit, m) = (on(i), msg.clone());
            chips = chips.child(
                div()
                    .id(("slip-next", i))
                    .min_h(px(29.))
                    .px(px(12.))
                    .py(px(4.))
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .rounded(px(15.))
                    .border_1()
                    .border_color(ca(pal.fg, if lit { 0.4 } else { 0.08 }))
                    .bg(ca(pal.fg, if lit { 0.12 } else { 0.035 }))
                    .hover(|d| d.bg(ca(pal.fg, 0.1)))
                    .cursor_pointer()
                    .text_size(px(12.5))
                    .text_color(if lit { c(pal.fg) } else { c(pal.fg2) })
                    .aria_label(it.text.clone())
                    .aria_selected(lit)
                    .when(lit, |d| d.child(div().size(px(14.)).flex().flex_none().items_center().justify_center().rounded_full().bg(paper).child(glyph("check", 10., ink))))
                    .child(div().min_w_0().child(it.text.clone()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let st = this.done_state(&m);
                        if st.picked.remove(&i) {
                            st.why = None;
                        } else {
                            st.picked.insert(i);
                            st.why = Some(i);
                        }
                        cx.notify();
                    }))
                    .test_support(),
            );
        }
        let head = div()
            .h(px(29.))
            .flex()
            .items_center()
            .gap(px(10.))
            .child(state("Done", GREEN, pal))
            .child(div().flex_1().min_w_0().truncate().text_color(c(pal.fg3)).child(why.unwrap_or_else(|| "What next?".into())))
            // The bunny sits over the right end; the box's own button stays the last thing here.
            .when(n == 0, |d| d.child(action("slip-archive", "archive", "Archive", false, pal).on_click(cx.listener(|this, _, _, cx| this.done_archive(cx))).test_support()))
            .when(n > 0, |d| {
                let label = if n == 1 { "Do it".to_string() } else { format!("Do these {n}") };
                d.child(action("slip-go", "arrow-up", label, true, pal).on_click(cx.listener(move |this, _, _, cx| this.done_continue(msg.clone(), items.clone(), cx))).test_support())
            });
        Some(slip("done-slip", pal).gap(px(8.)).child(head).child(chips).test_support().into_any_element())
    }

    /// What you lined up while it works, the next one first.
    #[inline(never)]
    pub(super) fn queue_slip(&self, t: &Thread, pal: &'static Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let list = self.queued.get(&t.id).filter(|q| !q.is_empty())?;
        let held = self.queue_paused.contains(&t.id);
        let mut col = slip("queue-slip", pal).py(px(6.)).pr(px(7.)).gap(px(1.));
        for (i, q) in list.iter().enumerate() {
            let first = q.text.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim().to_string();
            let (sid, eid, rid) = (t.id.clone(), t.id.clone(), t.id.clone());
            let files = q.files.len();
            let word = if i > 0 { div().flex_none().text_color(c(pal.fg3)).child("Then") } else { state(if held { "On hold" } else { "Up next" }, if held { AMBER } else { BLUE }, pal) };
            col = col.child(
                div()
                    .id(("slip-queued", i))
                    .h(px(32.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .aria_label(format!("Queued: {first}"))
                    .child(div().w(px(74.)).flex_none().flex().when(i > 0, |d| d.pl(px(15.))).child(word))
                    .child(div().flex_1().min_w_0().truncate().text_color(c(pal.fg)).child(first))
                    .when(files > 0, |d| d.child(div().flex_none().text_size(px(12.)).text_color(c(pal.fg3)).child(if files == 1 { "1 file".to_string() } else { format!("{files} files") })))
                    .when(i == 0, |d| {
                        d.child(action("slip-steer", "", "Send now", false, pal).h(px(25.)).on_click(cx.listener(move |this, _, _, cx| {
                            this.steer_now(&sid, i);
                            cx.notify();
                        })).test_support())
                    })
                    .child(super::crew::round(("slip-edit", i), "pencil", "Edit", pal).on_click(cx.listener(move |this, _, window, cx| {
                        this.edit_queued(&eid, i, window, cx);
                        cx.notify();
                    })).test_support())
                    .child(super::crew::round(("slip-drop", i), "x", "Remove", pal).on_click(cx.listener(move |this, _, _, cx| {
                        this.unqueue(&rid, i);
                        cx.notify();
                    })).test_support())
                    .test_support(),
            );
        }
        Some(col.test_support().into_any_element())
    }

    /// Where a reply stopped, said quietly in the chat; the slip has the ways on. An older one can
    /// still show its output.
    pub(super) fn stop_line(&self, i: usize, msg: &str, e: &str, last: bool, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let f = super::thread::failure(e);
        let shown = !last && self.err_open.contains(msg);
        let more = !last && !f.output.is_empty();
        let mid = msg.to_string();
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .id(("msg-error", i))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(12.5))
                    .text_color(c(pal.fg3))
                    .aria_label(e.to_string())
                    .child(div().size(px(6.)).flex_none().rounded_full().bg(said(RED, pal)))
                    .child(if last { "Stopped here".to_string() } else { format!("Stopped here: {}", f.reason) })
                    .when(more, |d| {
                        d.cursor_pointer().hover(|d| d.text_color(c(pal.fg2))).child(glyph(if shown { "chevron-down" } else { "chevron-right" }, 12., c(pal.fg3))).on_click(cx.listener(move |this, _, _, cx| {
                            if !this.err_open.remove(&mid) {
                                this.err_open.insert(mid.clone());
                            }
                            cx.notify();
                        }))
                    })
                    .test_support(),
            )
            .when(shown, |d| d.child(div().p(px(10.)).rounded(px(10.)).bg(ca(pal.fg, 0.04)).font_family(crate::ui::SANS_MONO).text_size(px(11.5)).line_height(px(17.)).text_color(c(pal.fg3)).children(f.output.iter().map(|l| div().child(l.clone())))))
            .into_any_element()
    }
}
