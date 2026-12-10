//! Quit from the notification-area icon asks first (Charles, 10 Dec, after seeing it in another
//! app): quitting ends every stream and app that is still running in the background, so the card
//! says what would stop and offers "Don't ask when nothing is running". The window's close button
//! is not this: it hides to the tray, as before.

use super::*;
use gpui_kit::prelude::FluentBuilder;

impl Cauldron {
    /// Watches for the tray's Quit. It asks the question here, in the window, rather than quitting.
    pub(super) fn watch_quit_asks(cx: &mut Context<Self>) {
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| loop {
            cx.background_executor().timer(std::time::Duration::from_millis(250)).await;
            if !crate::background::take_quit_ask() {
                continue;
            }
            let alive = this.update(cx, |this, cx| {
                let skip = Prefs::load().quit_skip_idle;
                if skip && this.running_now() == (0, 0) {
                    cx.quit();
                } else {
                    this.quit_ask = Some(false);
                    cx.notify();
                }
            });
            if alive.is_err() {
                break;
            }
        })
        .detach();
    }

    /// (streams working, apps served) right now.
    pub(super) fn running_now(&self) -> (usize, usize) {
        let streams = match &self.threads {
            Threads::Ready(v) => v.iter().filter(|t| t.busy).count(),
            _ => 0,
        };
        (streams, self.served.len())
    }

    /// What quitting would stop, in words.
    fn quit_says(&self) -> String {
        let plural = |n: usize, one: &str, many: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {many}") };
        match self.running_now() {
            (0, 0) => "Nothing is running here right now.".to_string(),
            (s, 0) => format!("{} still working. Quitting stops {}.", plural(s, "stream is", "streams are"), if s == 1 { "it" } else { "them" }),
            (0, a) => format!("{} still running. Quitting stops {}.", plural(a, "app is", "apps are"), if a == 1 { "it" } else { "them" }),
            (s, a) => format!("{} and {} still running. Quitting stops them.", plural(s, "stream", "streams"), plural(a, "app", "apps")),
        }
    }

    pub(super) fn quit_el(&self, pal: &'static Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tick = self.quit_ask?;
        let (fg, fg2, fg3) = (c(pal.fg), c(pal.fg2), c(pal.fg3));
        let btn = |id: &'static str| div().id(id).flex().items_center().justify_center().h(px(30.)).px(px(14.)).rounded(px(radius::INNER)).text_size(px(12.5)).cursor_pointer().shadow(super::lift(super::Lift::Button, pal));
        Some(
            div()
                .id("quit-scrim")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(c(pal.bg).opacity(0.6))
                .occlude()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.quit_ask = None;
                    cx.notify();
                }))
                .child(
                    div()
                        .id("quit-card")
                        .w(px(400.))
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        .p(px(20.))
                        .rounded(px(radius::PANEL))
                        .bg(c(pal.raised))
                        .border_1()
                        .border_color(c(pal.line_strong))
                        .shadow(vec![drop(tokens::shadow::MENU)])
                        .aria_label("Quit Cauldron?")
                        // A click inside is not a click on the scrim.
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).text_color(fg).child("Quit Cauldron?"))
                                .child(
                                    div()
                                        .id("quit-x")
                                        .size(px(24.))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded(px(radius::CONTROL))
                                        .cursor_pointer()
                                        .hover(|d| d.bg(c(pal.hover)))
                                        .aria_label("Cancel")
                                        .child(glyph("x", 13., fg3))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.quit_ask = None;
                                            cx.notify();
                                        }))
                                        .test_support(),
                                ),
                        )
                        .child(div().text_size(px(13.)).text_color(fg3).child(format!("{} Threads can't use this PC's folders until you open Cauldron again.", self.quit_says())))
                        .child(
                            div()
                                .id("quit-tick")
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .cursor_pointer()
                                .aria_label("Don't ask when nothing is running")
                                .aria_selected(tick)
                                .child(
                                    div()
                                        .size(px(15.))
                                        .flex_none()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded(px(4.))
                                        .border_1()
                                        .border_color(if tick { c(pal.accent) } else { c(pal.line_strong) })
                                        .when(tick, |d| d.bg(c(pal.accent)).child(glyph("check", 11., c(pal.raised)))),
                                )
                                .child(div().text_size(px(13.)).text_color(if tick { fg } else { fg2 }).child("Don't ask when nothing is running"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.quit_ask = this.quit_ask.map(|t| !t);
                                    cx.notify();
                                }))
                                .test_support(),
                        )
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .gap(px(8.))
                                .child(btn("quit-cancel").button_face(pal).text_color(fg).aria_label("Cancel quit").child("Cancel").on_click(cx.listener(|this, _, _, cx| {
                                    this.quit_ask = None;
                                    cx.notify();
                                })).pressed().test_support())
                                .child(
                                    btn("quit-go")
                                        .bg(c(pal.bad))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(c(Rgb::hex(0xffffff)))
                                        .aria_label("Quit")
                                        .child("Quit")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if this.quit_ask == Some(true) {
                                                let mut p = Prefs::load();
                                                p.quit_skip_idle = true;
                                                p.save();
                                            }
                                            cx.quit();
                                        }))
                                        .pressed()
                                        .test_support(),
                                ),
                        )
                        .test_support(),
                )
                .test_support()
                .into_any_element(),
        )
    }
}
