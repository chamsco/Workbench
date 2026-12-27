//! The first launch in the Crew look (Charles, 27 Dec: "les 1st states"): the chief says hello and
//! the three things a first chat needs stand in a row, each showing whether it is done already.
//! It is there while there is no chat at all, and gone after "Start".

use super::crew::{art, leaf, Face};
use super::pagekit::{action, pixel, sheet};
use super::*;
use gpui_kit::prelude::FluentBuilder;

impl Cauldron {
    /// Nothing has ever been started here.
    pub(super) fn first_run(&self) -> bool {
        self.crew.on && !self.crew.greeted && self.open.is_none() && self.core.is_some() && self.crew.roster.is_empty() && matches!(&self.threads, Threads::Ready(v) if v.is_empty())
    }

    #[inline(never)]
    pub(super) fn welcome(&self, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let (fg, fg2, fg3) = (c(pal.fg), c(pal.fg2), c(pal.fg3));
        let (w, h) = self.thread_box.get();
        let wide = w >= 760.0;
        let mut clis: Vec<_> = self.start.providers.iter().filter(|s| s.installed).collect();
        clis.sort_by_key(|s| !s.ready());
        let ready = clis.iter().any(|s| s.ready());
        let step = |n: usize, done: bool, title: &'static str, body: String, act: AnyElement| {
            sheet(pal)
                .when(wide, |d| d.flex_1().min_w_0())
                .when(!wide, |d| d.w_full())
                .p(px(16.))
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(9.))
                        .child(div().size(px(22.)).flex_none().flex().items_center().justify_center().rounded_full().bg(if done { c(Rgb::hex(0x2f9e5b)) } else { ca(pal.fg, 0.1) }).child(if done { glyph("check", 12., gpui_kit::white()).into_any_element() } else { pixel(12.).text_color(fg).child(n.to_string()).into_any_element() }))
                        .child(pixel(13.).text_color(fg).child(title)),
                )
                .child(div().flex_1().text_size(px(12.5)).line_height(px(18.)).text_color(fg2).child(body))
                .child(div().flex().flex_wrap().gap(px(6.)).child(act))
        };
        let looking = self.start.providers.is_empty();
        let mut found = div().flex().flex_wrap().gap(px(6.));
        for (i, s) in clis.iter().take(4).enumerate() {
            let ok = s.ready();
            let (prov, login) = (s.provider.clone(), s.logins.get(s.active).and_then(|l| l.id.clone()));
            found = found.child(
                action(("hello-cli", i), "", if ok { s.name.clone() } else { format!("Sign in to {}", s.name) }, false, pal)
                    .child(div().size(px(7.)).rounded_full().bg(if ok { c(Rgb::hex(0x7be495)) } else { c(Rgb::hex(0xffb347)) }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !ok {
                            this.sign_in(&prov, login.as_deref(), cx);
                        }
                    }))
                    .test_support(),
            );
        }
        if clis.is_empty() {
            found = found.child(action("hello-setup", "settings", if looking { "Looking" } else { "How to install one" }, false, pal).on_click(cx.listener(|this, _, _, cx| {
                this.settings = Some(0);
                cx.notify();
            })).test_support());
        }
        let folder = self.start.folder.as_deref().map(leaf);
        let steps = div()
            .w_full()
            .flex()
            .when(!wide, |d| d.flex_col())
            .gap(px(12.))
            .child(step(1, ready, "WHO DOES THE WORK", if ready { "Found on this computer, with the accounts you already use. You can switch at any time.".into() } else { "Cauldron runs the coding tools you have, on your own subscriptions: Claude Code, Codex, OpenCode and others.".into() }, found.into_any_element()))
            .child(step(
                2,
                folder.is_some(),
                "WHERE",
                "Pick a project folder and it gets a bunny that keeps its chats. Skip it and the folder is guessed from what you ask.".into(),
                action("hello-folder", "folder", folder.unwrap_or_else(|| "Pick a folder".into()), false, pal).on_click(cx.listener(|this, _, window, cx| this.pick_folder(window, cx))).test_support().into_any_element(),
            ))
            .child(step(
                3,
                false,
                "WITH WHOM",
                "Talk to me, or make a crew for one purpose: a captain, and agents with their own jobs.".into(),
                action("hello-crew", "bot", "Make a crew", false, pal).on_click(cx.listener(|this, _, window, cx| {
                    this.crew.greeted = true;
                    this.open_crew_form(super::crews::Kind::Crew, window, cx);
                })).test_support().into_any_element(),
            ));
        let big = if h > 640.0 { 176.0 } else { 120.0 };
        div()
            .id("welcome")
            .size_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .items_center()
            .px(px(26.))
            .pt(px(((h - 560.0) * 0.4).clamp(8.0, 90.0)))
            .pb(px(24.))
            .child(
                div()
                    .w_full()
                    .max_w(px(860.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(div().h(px(big * 0.82)).overflow_hidden().child(img(art(0, Face::Happy, false)).size(px(big))))
                    .child(div().w(px(260.)).h(px(1.)).bg(ca(pal.fg, 0.2)))
                    .child(pixel(24.).mt(px(20.)).text_center().text_color(fg).child("HI, I AM THE CHIEF"))
                    .child(div().mt(px(6.)).mb(px(24.)).max_w(px(480.)).text_center().text_size(px(14.)).line_height(px(21.)).text_color(fg3).child("Tell me what you need. I do it, or I pass it to the bunny who knows that project, and you see who is on what at the left."))
                    .child(steps)
                    .child(div().mt(px(22.)).child(action("hello-start", "arrow-right", "Start the first chat", true, pal).on_click(cx.listener(|this, _, window, cx| {
                        this.crew.greeted = true;
                        if let Some((st, _)) = &this.start.input {
                            st.read(cx).focus_handle(cx).focus(window, cx);
                        }
                        cx.notify();
                    })).test_support())),
            )
            .test_support()
            .into_any_element()
    }
}
