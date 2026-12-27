//! Messages typed while a stream is working (Charles, 10 Dec): they queue in a notch on top of
//! the chat box instead of being refused, and go one by one as each turn ends. Each one can be
//! sent at once instead, which stops the turn in progress and steers the stream with it, pulled
//! back into the box to edit, or dropped.

use super::*;

/// One queued message: what was typed, and the files added with + for it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Queued {
    pub(crate) text: String,
    pub(crate) files: Vec<std::path::PathBuf>,
    /// The message it answers (the Crew look's reply strip).
    pub(crate) reply_to: Option<String>,
}

impl Cauldron {
    /// Sends `text` and `files` to stream `id` now: the files are read first, so a bad one sends
    /// nothing.
    pub(super) fn send_with_files(&self, id: &str, text: &str, files: &[std::path::PathBuf], reply_to: Option<String>) -> anyhow::Result<()> {
        use base64::Engine;
        let Some((_, chats)) = self.core.as_ref() else { anyhow::bail!("Cauldron's core is not running") };
        let mut atts = Vec::new();
        for p in files {
            let name = p.file_name().map_or_else(|| "file".into(), |n| n.to_string_lossy().to_string());
            let b = std::fs::read(p).map_err(|e| anyhow::anyhow!("Couldn't read {name}: {e}"))?;
            atts.push(chats.attach(id, &name, super::newthread::mime(&name), &base64::engine::general_purpose::STANDARD.encode(b))?);
        }
        chats.send(id, text, atts, reply_to, self.mode_ctx())
    }

    /// The Stop button: ends the open stream's turn and holds its queue, so Stop halts the stream
    /// instead of starting the next queued message. Sending again, or Send now, lets it go.
    pub(super) fn stop_open(&mut self) {
        let (Some(id), Some((_, chats))) = (self.open.clone(), self.core.as_ref()) else { return };
        chats.stop(&id);
        if self.queued.get(&id).is_some_and(|q| !q.is_empty()) {
            self.queue_paused.insert(id);
        }
    }

    /// Each stream that is free again sends the first message it has queued. Run on every change
    /// from core, which is how a turn's end arrives.
    pub(super) fn drain_queues(&mut self) {
        let Some((_, chats)) = self.core.as_ref() else { return };
        let chats = chats.clone();
        let ready: Vec<String> = self.queued.iter().filter(|(id, q)| !q.is_empty() && !self.queue_paused.contains(*id) && !chats.is_busy(id) && chats.waiting(id) == 0).map(|(id, _)| id.clone()).collect();
        for id in ready {
            let next = self.queued.get_mut(&id).map(|q| q.remove(0));
            let Some(q) = next else { continue };
            if let Err(e) = self.send_with_files(&id, &q.text, &q.files, q.reply_to.clone()) {
                // Not lost: it waits at the front for the next try, and the error shows.
                self.queued.entry(id.clone()).or_default().insert(0, q);
                if self.open.as_deref() == Some(id.as_str()) {
                    self.send_error = Some(e.to_string());
                }
            }
        }
        self.queued.retain(|_, q| !q.is_empty());
        self.queue_paused.retain(|id| self.queued.contains_key(id));
    }

    /// Steer: stop the turn in progress and send queued message `i` in its place.
    pub(super) fn steer_now(&mut self, id: &str, i: usize) {
        let Some(q) = self.queued.get_mut(id).filter(|q| i < q.len()).map(|q| q.remove(i)) else { return };
        self.queue_paused.remove(id);
        if let Some((_, chats)) = self.core.as_ref() {
            chats.stop(id);
        }
        match self.send_with_files(id, &q.text, &q.files, q.reply_to.clone()) {
            Ok(()) => self.send_error = None,
            Err(e) => {
                self.send_error = Some(e.to_string());
                self.queued.entry(id.to_string()).or_default().insert(i, q);
            }
        }
        self.queued.retain(|_, q| !q.is_empty());
        self.refresh();
    }

    /// Takes queued message `i` back into the box to change it; whatever was typed stays after it.
    pub(super) fn edit_queued(&mut self, id: &str, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(q) = self.queued.get_mut(id).filter(|q| i < q.len()).map(|q| q.remove(i)) else { return };
        self.queued.retain(|_, q| !q.is_empty());
        self.reply_files.extend(q.files);
        if let Some((st, _)) = self.composer.as_ref() {
            st.clone().update(cx, |s, cx| {
                let had = s.value().to_string();
                let v = if had.trim().is_empty() { q.text } else { format!("{}\n{had}", q.text) };
                s.set_value(v, window, cx);
                s.focus(window, cx);
            });
        }
    }

    pub(super) fn unqueue(&mut self, id: &str, i: usize) {
        if let Some(q) = self.queued.get_mut(id).filter(|q| i < q.len()) {
            q.remove(i);
        }
        self.queued.retain(|_, q| !q.is_empty());
    }

    /// The notch on top of the chat box: one row per queued message, with Send now (steer), edit
    /// and remove. Nothing when the stream has none queued.
    #[inline(never)]
    pub(super) fn queue_el(&self, t: &Thread, pal: &'static Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let list = self.queued.get(&t.id).filter(|q| !q.is_empty())?;
        let (fg, fg2, fg3) = (c(pal.fg), c(pal.fg2), c(pal.fg3));
        let busy = self.busy();
        let btn = |id: (&'static str, usize), icon: &'static str, label: &'static str| {
            div().id(id).size(px(22.)).flex().flex_none().items_center().justify_center().rounded(px(radius::TAG)).cursor_pointer().hover(|d| d.bg(c(pal.hover))).aria_label(label).child(glyph(icon, 12., fg2))
        };
        let mut notch = div().id("queue").flex().flex_col().gap(px(2.)).px(px(6.)).pt(px(4.)).pb(px(2.));
        for (i, q) in list.iter().enumerate() {
            let first = q.text.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim().to_string();
            let files = q.files.len();
            let (sid, eid, rid) = (t.id.clone(), t.id.clone(), t.id.clone());
            notch = notch.child(
                div()
                    .id(("queued", i))
                    .h(px(30.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .pl(px(8.))
                    .pr(px(4.))
                    .rounded(px(radius::CONTROL))
                    .bg(super::well_fill(self.painting, pal, super::backdrop::GLASS_COMPOSER))
                    .text_size(px(12.5))
                    .aria_label(format!("Queued: {first}"))
                    .child(glyph("corner-down-right", 13., fg3))
                    .child(div().min_w_0().flex_1().truncate().text_color(fg).child(first))
                    .when_live(files > 0, |d| d.child(div().flex_none().text_size(px(11.)).text_color(fg3).child(if files == 1 { "1 file".to_string() } else { format!("{files} files") })))
                    .when_live(i == 0 && busy, |d| d.child(div().flex_none().text_size(px(11.)).text_color(fg3).child("next")))
                    .child(
                        div()
                            .id(("queued-steer", i))
                            .h(px(22.))
                            .px(px(8.))
                            .flex()
                            .flex_none()
                            .items_center()
                            .gap(px(4.))
                            .rounded(px(radius::TAG))
                            .cursor_pointer()
                            .button_face(pal)
                            .shadow(super::lift(super::Lift::Button, pal))
                            .text_size(px(11.5))
                            .text_color(fg)
                            .aria_label("Send now: stop this turn and steer with it")
                            .child(glyph("arrow-up", 12., fg))
                            .child("Send now")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.steer_now(&sid, i);
                                cx.notify();
                            }))
                            .test_support(),
                    )
                    .child(btn(("queued-edit", i), "pencil", "Edit").on_click(cx.listener(move |this, _, window, cx| {
                        this.edit_queued(&eid, i, window, cx);
                        cx.notify();
                    })).test_support())
                    .child(btn(("queued-remove", i), "x", "Remove from the queue").on_click(cx.listener(move |this, _, _, cx| {
                        this.unqueue(&rid, i);
                        cx.notify();
                    })).test_support())
                    .test_support(),
            );
        }
        let n = list.len();
        let head = div()
            .pl(px(14.))
            .pt(px(8.))
            .text_size(px(11.))
            .text_color(fg3)
            .child(if self.queue_paused.contains(&t.id) {
                format!("{n} queued \u{00b7} held after Stop: send or Send now to go on")
            } else if busy {
                format!("{n} queued \u{00b7} goes when this turn ends")
            } else {
                format!("{n} queued")
            });
        Some(div().id("queue-notch").flex().flex_col().child(head).child(notch).test_support().into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::super::thread::tests::open;
    use super::Queued;

    /// Regression (review on PR 103): Stop with a message queued started that message as the next
    /// turn, so a stream could not be halted. After Stop the queue holds; sending again releases it.
    #[gpui_kit::test]
    fn stop_holds_the_queue_until_the_user_sends_again(cx: &mut gpui_kit::TestAppContext) {
        let (handle, chats) = open(cx);
        let q = || vec![Queued { text: "Then the docs".into(), files: Vec::new(), reply_to: None }];
        handle
            .update(cx, |c, _, _| {
                c.open = Some("t2".into());
                c.queued.insert("t2".into(), q());
                c.stop_open();
                c.drain_queues();
            })
            .unwrap();
        assert!(chats.peek("t2").unwrap().messages.is_empty(), "nothing went after Stop");
        assert_eq!(handle.update(cx, |c, _, _| c.queued.get("t2").cloned()).unwrap(), Some(q()), "the queue is kept");
        handle
            .update(cx, |c, _, _| {
                c.queue_paused.remove("t2");
                c.drain_queues();
            })
            .unwrap();
        assert_eq!(chats.peek("t2").unwrap().messages[0].text, "Then the docs", "it goes once released");
    }
}
