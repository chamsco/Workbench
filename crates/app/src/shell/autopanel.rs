//! The side panel opens by itself for the stream you are looking at (Charles, 9 Dec, after Tuff UI's
//! coding agent: "a coding agent auto spawn like a side window ... if we have any elements you want
//! to show me"). When the open stream's reply edits a file, the support card opens on Changes; when
//! a command it ran prints a local server's address, the card opens that page in the Browser.
//!
//! Only the stream on screen does this (Charles's pick, 9 Dec: "Auto-open, focused stream only");
//! a stream in the background never moves your screen. A step already there when you open a stream
//! is history and opens nothing. If you shut the card while a reply runs, that reply does not open
//! it again. If the card is already open on another tab, the panel joins the tabs and the card stays
//! where you put it.

use super::*;
use backspace_core::chat::{Act, Role, Status, Thread};

/// What a reply's new steps want shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Want {
    Changes,
    Preview(String),
}

/// Where the open stream's reply was last read up to, and what was done about it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct AutoPanel {
    /// The stream, its reply, and how many of the reply's steps have been read (all ended).
    seen: Option<(String, String, usize)>,
    /// The reply that opened the card, while the card it opened may still be up.
    opened: Option<(String, String)>,
    /// A reply whose card you shut: it opens nothing more.
    shut: Option<(String, String)>,
}

/// What `acts` ask to show, finished steps only: a local server a command printed wins over an
/// edit, since a page says more than a diff. A failed step asks for nothing.
pub(super) fn want(acts: &[Act]) -> Option<Want> {
    let mut out = None;
    for a in acts.iter().filter(|a| a.end.is_some() && !a.error) {
        match a.name.as_str() {
            "Edit" | "MultiEdit" | "Write" | "NotebookEdit" | "edit" | "write" => {
                if out.is_none() {
                    out = Some(Want::Changes);
                }
            }
            "Bash" | "PowerShell" | "bash" | "shell" => {
                if let Some(u) = local_url(&a.output) {
                    out = Some(Want::Preview(u));
                }
            }
            _ => {}
        }
    }
    out
}

/// The first local server address in `text` ("http://localhost:5173").
fn local_url(text: &str) -> Option<String> {
    super::links::find(text, &[], None).into_iter().find_map(|(_, l)| match l {
        super::links::Link::Url(u) => {
            let h = backspace_core::unfurl::host(&u);
            (h.starts_with("localhost") || h.starts_with("127.0.0.1") || h.starts_with("0.0.0.0")).then(|| u.trim_end_matches('/').to_string())
        }
        _ => None,
    })
}

impl AutoPanel {
    /// Reads the open stream `t` again. `card_up` is whether the support card is open now.
    /// Returns what to show, if anything new asks for it.
    pub(super) fn step(&mut self, t: &Thread, card_up: bool) -> Option<Want> {
        let Some(m) = t.messages.last().filter(|m| m.role == Role::Assistant) else {
            return None;
        };
        let key = (t.id.clone(), m.id.clone());
        // The card this reply opened is gone: you shut it, so this reply leaves it shut.
        if self.opened.as_ref() == Some(&key) && !card_up {
            self.shut = Some(key.clone());
            self.opened = None;
        }
        // Steps are read once, in order, up to the first one still running.
        let ended = m.acts.iter().take_while(|a| a.end.is_some()).count();
        let from = match &self.seen {
            Some((tid, mid, n)) if *tid == t.id && *mid == m.id => *n,
            // The same stream, a new reply: from its first step.
            Some((tid, _, _)) if *tid == t.id => 0,
            // Another stream, or the first look: what is there already is history.
            _ => ended,
        };
        self.seen = Some((t.id.clone(), m.id.clone(), ended.max(from)));
        let live = matches!(m.status, Status::Sending | Status::Streaming);
        if !live || from >= ended || self.shut.as_ref() == Some(&key) {
            return None;
        }
        let w = want(&m.acts[from..ended])?;
        self.opened = Some(key);
        Some(w)
    }
}

impl Cauldron {
    /// After the open stream changed: opens the support card on what its reply just made, when it
    /// is the stream on screen (not under Settings or a page).
    pub(super) fn auto_panel(&mut self, cx: &mut Context<Self>) {
        let Some(t) = self.thread.clone() else { return };
        if self.settings.is_some() || self.section_page || self.usage_page {
            return;
        }
        // In the Crew look the side panel does this, unless it is in use.
        let card_up = self.drawer.is_some() || (self.crew.on && self.crew.dock.open);
        let Some(w) = self.auto.step(&t, card_up) else { return };
        if self.crew.on && self.crew.dock.open {
            return;
        }
        match w {
            Want::Changes => {
                if self.drawer.is_none() {
                    self.toggle_panel(Panel::Changes);
                } else if !self.support_tabs.contains(&Panel::Changes) {
                    self.support_tabs.push(Panel::Changes);
                }
            }
            Want::Preview(u) => {
                if self.drawer.is_none() || self.drawer == Some(Panel::Browser) {
                    self.open_link(super::links::Link::Url(u), true, cx);
                } else if self.drawer != Some(Panel::Files) {
                    // The tab waits on the page, so a click on it shows the server just started.
                    self.link = Some(super::links::Link::Url(u));
                    if !self.support_tabs.contains(&Panel::Browser) {
                        self.support_tabs.push(Panel::Browser);
                    }
                }
                // Over the Files tab nothing changes: it and the Browser share one link, so the
                // page would replace the file on screen. The reply's "App running" card still
                // opens it.

            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use backspace_core::chat::Msg;

    fn act(name: &str, out: &str, end: Option<u64>, error: bool) -> Act {
        Act { name: name.into(), output: out.into(), start: 1, end, error, ..Default::default() }
    }

    fn thread(id: &str, msg: &str, status: Status, acts: Vec<Act>) -> Thread {
        let raw = format!(r#"{{"id":"{id}","title":"t","created":1,"updated":1,"route":{{"kind":"cli","provider":"claude","model":null}},"messages":[{{"id":"{msg}","role":"assistant","text":"","at":1,"status":"streaming","reactions":[],"attachments":[]}}]}}"#);
        let mut t: Thread = serde_json::from_str(&raw)
        .unwrap();
        let m: &mut Msg = t.messages.last_mut().unwrap();
        m.status = status;
        m.acts = acts;
        t
    }

    /// An edit still running, or one that failed, has nothing to show yet; a finished one does,
    /// and a local server a command printed is the better thing to show.
    #[::core::prelude::v1::test]
    fn finished_edits_ask_for_changes_and_a_printed_server_for_its_page() {
        assert_eq!(want(&[act("Edit", "", None, false)]), None);
        assert_eq!(want(&[act("Edit", "", Some(2), true)]), None);
        assert_eq!(want(&[act("Edit", "", Some(2), false)]), Some(Want::Changes));
        let dev = act("Bash", "  VITE ready\n  Local: http://localhost:5173/\n", Some(3), false);
        assert_eq!(want(&[act("Write", "", Some(2), false), dev]), Some(Want::Preview("http://localhost:5173".into())));
        assert_eq!(want(&[act("Bash", "see https://example.com", Some(3), false)]), None);
    }

    /// Opening a stream whose reply already edited files opens nothing; the next edit does.
    #[::core::prelude::v1::test]
    fn steps_already_there_when_a_stream_opens_are_history() {
        let mut a = AutoPanel::default();
        let edit = act("Edit", "", Some(2), false);
        assert_eq!(a.step(&thread("s", "m", Status::Streaming, vec![edit.clone()]), false), None);
        assert_eq!(a.step(&thread("s", "m", Status::Streaming, vec![edit.clone(), edit]), false), Some(Want::Changes));
    }

    /// Shutting the card a reply opened keeps that reply from opening it again; the next reply may.
    #[::core::prelude::v1::test]
    fn a_card_you_shut_stays_shut_for_that_reply() {
        let mut a = AutoPanel::default();
        let edit = act("Edit", "", Some(2), false);
        a.step(&thread("s", "m", Status::Streaming, vec![]), false);
        assert_eq!(a.step(&thread("s", "m", Status::Streaming, vec![edit.clone()]), false), Some(Want::Changes));
        // The card was opened; now it is down: you shut it.
        assert_eq!(a.step(&thread("s", "m", Status::Streaming, vec![edit.clone(), edit.clone()]), false), None);
        assert_eq!(a.step(&thread("s", "m2", Status::Streaming, vec![edit]), false), Some(Want::Changes));
    }
}
