//! The app card under a reply that built a web app (Charles, 10 Dec, testing with "make a Pong
//! game"): its name, a small preview and a Start button. Start serves the app's folder on 127.0.0.1
//! (core's `preview`) and opens it in the Browser panel on the right; Stop ends the server.
//! Start/Stop and the green dot follow whether the address answers, checked every 2 s.
//! A server the reply started itself (a localhost URL in its output) is already running, so its
//! card only opens it.

use super::ledger::Part;
use super::*;
use gpui_kit::prelude::FluentBuilder;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Source {
    /// A server the reply started: the URL it printed.
    Running(String),
    /// Static files: the folder and the page in it to open.
    Folder { dir: PathBuf, entry: String },
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct WebApp {
    pub name: String,
    pub source: Source,
}

/// The `.html` files a reply's text names (Markdown links included, Windows paths too).
fn html_named(text: &str) -> Vec<String> {
    text.split(|ch: char| ch.is_whitespace() || matches!(ch, '(' | ')' | '[' | ']' | '<' | '>' | '"' | '\'' | '`'))
        .map(|t| t.trim_end_matches(['.', ',', ';', ':']))
        .filter(|t| {
            let l = t.to_ascii_lowercase();
            (l.ends_with(".html") || l.ends_with(".htm")) && !l.starts_with("http")
        })
        .map(str::to_string)
        .collect()
}

/// The web apps a reply built or started, at most two. `project` is the stream's folder, `during`
/// the reply's span (ms): an `index.html` at the folder's top written in it counts even when the
/// reply never names it (some CLIs do not report their file edits).
pub(super) fn web_apps(parts: &[Part], text: &str, project: Option<&Path>, during: std::ops::Range<u64>) -> Vec<WebApp> {
    let mut out: Vec<WebApp> = Vec::new();
    let mut urls = super::activity::local_apps(parts);
    if parts.is_empty() {
        urls = super::activity::local_apps(&[Part::Text(text.to_string())]);
    }
    for u in urls {
        let name = u.split("://").nth(1).unwrap_or(&u).to_string();
        out.push(WebApp { name, source: Source::Running(u) });
    }
    let mut named: Vec<String> = parts.iter().filter_map(|p| if let Part::Step(s) = p { s.file.clone() } else { None }).filter(|f| !html_named(f).is_empty()).collect();
    named.extend(html_named(text));
    let mut pages: Vec<PathBuf> = named
        .into_iter()
        .map(|f| {
            let p = PathBuf::from(&f);
            if p.is_absolute() { p } else { project.map_or(p.clone(), |d| d.join(&p)) }
        })
        .filter(|p| p.is_file())
        .collect();
    if let Some(d) = project {
        let top = d.join("index.html");
        let fresh = std::fs::metadata(&top).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).is_some_and(|t| during.contains(&(t.as_millis() as u64 + 2000)));
        if fresh {
            pages.push(top);
        }
    }
    // One card per folder, on its index.html when it has one.
    pages.sort_by_key(|p| p.file_name().is_none_or(|n| !n.eq_ignore_ascii_case("index.html")));
    // Start serves the page's whole folder, so only a page inside the stream's own folder gets a
    // card: a path the reply merely names (a note in Documents, a home folder) must not be served.
    let Some(root) = project.and_then(|d| d.canonicalize().ok()) else { return out };
    let mut dirs: Vec<PathBuf> = Vec::new();
    for p in pages {
        let (Some(dir), Some(file)) = (p.parent(), p.file_name()) else { continue };
        let Ok(dir) = dir.canonicalize() else { continue };
        if !dir.starts_with(&root) || dirs.contains(&dir) {
            continue;
        }
        dirs.push(dir.clone());
        let title = std::fs::read_to_string(&p).ok().and_then(|h| backspace_core::preview::title_of(&h));
        let name = title.unwrap_or_else(|| dir.file_name().map_or_else(|| "Web app".to_string(), |n| n.to_string_lossy().to_string()));
        out.push(WebApp { name, source: Source::Folder { dir, entry: file.to_string_lossy().to_string() } });
    }
    out.truncate(2);
    out
}

impl Cauldron {
    /// Starts the app (serving its folder, unless it already runs) and opens it on the right.
    pub(super) fn play_app(&mut self, source: Source, cx: &mut Context<Self>) {
        let url = match source {
            Source::Running(u) => u,
            Source::Folder { dir, entry } => {
                // A server that stopped answering is replaced, not reused.
                let dead = self.served.get(&dir).is_some_and(|s| self.app_alive.borrow().get(&s.url("")).copied().flatten() == Some(false));
                if dead {
                    self.served.remove(&dir);
                }
                match self.served.get(&dir) {
                    Some(s) => s.url(&entry),
                    None => match backspace_core::preview::serve(&dir) {
                        Ok(s) => {
                            let u = s.url(&entry);
                            self.served.insert(dir, s);
                            u
                        }
                        // No port: the file itself still opens.
                        Err(_) => return self.open_link(super::links::Link::File(dir.join(entry)), true, cx),
                    },
                }
            }
        };
        self.open_link(super::links::Link::Url(url), true, cx);
    }

    /// Whether `url` answers, as last checked; None until the first check. The first ask starts a
    /// check every 2 s for as long as the window lives, redrawing when the answer changes.
    fn alive(&self, url: &str, cx: &mut Context<Self>) -> Option<bool> {
        if let Some(a) = self.app_alive.borrow().get(url) {
            return *a;
        }
        self.app_alive.borrow_mut().insert(url.to_string(), None);
        if cfg!(test) {
            return None;
        }
        let (map, url) = (self.app_alive.clone(), url.to_string());
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| loop {
            let u = url.clone();
            let up = cx.background_executor().spawn(async move { backspace_core::preview::answers(&u) }).await;
            let changed = map.borrow().get(&url).copied().flatten() != Some(up);
            map.borrow_mut().insert(url.clone(), Some(up));
            if changed && this.update(cx, |_, cx| cx.notify()).is_err() {
                break;
            }
            if this.upgrade().is_none() {
                break;
            }
            cx.background_executor().timer(std::time::Duration::from_secs(2)).await;
        })
        .detach();
        None
    }

    /// Asks the open stream to start the app at `url` again. While the stream works the message
    /// queues like any other (queue.rs).
    pub(super) fn restart_app(&mut self, url: &str, cx: &mut Context<Self>) {
        let Some(id) = self.open.clone() else { return };
        let text = format!("The app at {url} has stopped. Start it again and tell me when it is running.");
        if self.busy() {
            self.queued.entry(id).or_default().push(super::queue::Queued { text, files: Vec::new(), reply_to: None });
        } else {
            match self.send_with_files(&id, &text, &[], None) {
                Ok(()) => {
                    self.queue_paused.remove(&id);
                    self.send_error = None;
                }
                Err(e) => self.send_error = Some(e.to_string()),
            }
            self.refresh();
        }
        cx.notify();
    }

    /// Ends the app's server, and closes the Browser panel when it shows that app.
    pub(super) fn stop_app(&mut self, dir: &Path, cx: &mut Context<Self>) {
        let Some(s) = self.served.remove(dir) else { return };
        let base = s.url("");
        if matches!(&self.link, Some(super::links::Link::Url(u)) if u.starts_with(&base)) {
            self.link = None;
            if self.drawer == Some(Panel::Browser) {
                self.toggle_panel(Panel::Browser);
            }
        }
        cx.notify();
    }

    /// One app's card: preview on the left; name, where it runs, Start (or Open and Stop).
    pub(super) fn app_card(&self, id: usize, app: WebApp, shot: Option<PathBuf>, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let (fg, fg2, fg3) = (c(pal.fg), c(pal.fg2), c(pal.fg3));
        let ink = c(Rgb::hex(0x111111));
        // Running means the address answers now, not that it once did (Charles, 10 Dec).
        let served = match &app.source {
            Source::Folder { dir, .. } => self.served.get(dir).map(|s| (s.port, s.url(""))),
            Source::Running(_) => None,
        };
        let running = match (&app.source, &served) {
            (Source::Running(u), _) => self.alive(u, cx) != Some(false),
            (Source::Folder { .. }, Some((_, base))) => self.alive(base, cx) != Some(false),
            (Source::Folder { .. }, None) => false,
        };
        let served = served.filter(|_| running).map(|(p, _)| p);
        let sub = match (&app.source, served) {
            (Source::Running(u), _) => if running { u.clone() } else { format!("Stopped · {u}") },
            (Source::Folder { entry, .. }, Some(port)) => format!("127.0.0.1:{port}/{entry}"),
            (Source::Folder { dir, entry }, None) => format!("{} · {}", entry, dir.file_name().map_or_else(String::new, |n| n.to_string_lossy().to_string())),
        };
        if self.crew.on {
            return self.site_card(id, app, shot, running, sub, pal, cx);
        }
        // The preview: a picture the reply took of it, else a little window with the app's name.
        let window_dots = div().flex().gap(px(3.)).children((0..3).map(|_| div().size(px(4.)).rounded_full().bg(ca(pal.fg, 0.25))));
        let face = match shot {
            Some(p) => div().flex_1().min_h_0().child(img(p).size_full().object_fit(ObjectFit::Cover)),
            None => div().flex_1().min_h_0().flex().items_center().justify_center().bg(c(Rgb::hex(0x0b0b0b))).child(
                div().flex().flex_col().items_center().gap(px(4.)).child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).text_color(c(Rgb::hex(0xf2f2f2))).max_w(px(120.)).truncate().child(app.name.clone())).child(div().text_size(px(9.5)).text_color(c(Rgb::hex(0x8a8a8a))).child(if running { "Running" } else { "Not running" })),
            ),
        };
        let play_src = app.source.clone();
        let preview = div()
            .id(("app-shot", id))
            .w(px(152.))
            .h(px(96.))
            .flex_none()
            .flex()
            .flex_col()
            .rounded(px(radius::CONTROL))
            .overflow_hidden()
            .border_1()
            .border_color(c(pal.line))
            .bg(c(pal.inset))
            .cursor_pointer()
            .child(div().h(px(12.)).flex_none().flex().items_center().px(px(5.)).bg(ca(pal.fg, 0.06)).child(window_dots))
            .child(face)
            .aria_label(format!("Preview of {}", app.name))
            .on_click(cx.listener(move |this, _, _, cx| this.play_app(play_src.clone(), cx)));
        let btn = |key: &'static str| div().id((key, id)).flex().items_center().gap(px(6.)).h(px(28.)).px(px(12.)).rounded(px(radius::INNER)).text_size(px(12.5)).cursor_pointer().shadow(super::lift(super::Lift::Button, pal));
        let mut actions = div().flex().items_center().gap(px(6.));
        match (&app.source, running) {
            (_, true) => {
                let open_src = app.source.clone();
                actions = actions.child(btn("app-open").button_face(pal).text_color(fg).aria_label(format!("Open {}", app.name)).child(glyph("globe", 12., fg2)).child("Open").on_click(cx.listener(move |this, _, _, cx| this.play_app(open_src.clone(), cx))).pressed());
                if let Source::Folder { dir, .. } = &app.source {
                    let dir = dir.clone();
                    actions = actions.child(btn("app-stop").button_face(pal).text_color(fg2).aria_label(format!("Stop {}", app.name)).child(div().size(px(9.)).rounded(px(2.)).bg(fg2)).child("Stop").on_click(cx.listener(move |this, _, _, cx| this.stop_app(&dir, cx))).pressed());
                }
            }
            // A server the reply started and that has since stopped: Cauldron doesn't know the
            // command, so the stream is asked to start it again (Charles, 10 Dec: "a way to
            // restart it, because it stopped").
            (Source::Running(u), false) => {
                let url = u.clone();
                actions = actions.child(btn("app-restart").button_face(pal).font_weight(FontWeight::SEMIBOLD).text_color(fg).aria_label(format!("Restart {}", app.name)).child(glyph("refresh-cw", 12., fg2)).child("Restart").on_click(cx.listener(move |this, _, _, cx| this.restart_app(&url, cx))).pressed());
            }
            (Source::Folder { .. }, false) => {
                let src = app.source.clone();
                actions = actions.child(btn("app-start").primary_face(pal).font_weight(FontWeight::SEMIBOLD).text_color(ink).aria_label(format!("Start {}", app.name)).child(glyph("play", 12., ink)).child("Start").on_click(cx.listener(move |this, _, _, cx| this.play_app(src.clone(), cx))).pressed());
            }
        }
        let status = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .text_size(px(11.5))
            .text_color(fg3)
            .min_w_0()
            .child(div().flex_none().size(px(6.)).rounded_full().bg(if running { c(pal.ok) } else { ca(pal.fg, 0.25) }))
            .child(div().min_w_0().truncate().font_family(MONO).child(sub));
        super::surface::block(pal)
            .id(("app-card", id))
            .flex()
            .gap(px(12.))
            .p(px(8.))
            .w(px(440.))
            .child(preview)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .justify_between()
                    .py(px(2.))
                    .child(div().flex().flex_col().gap(px(3.)).child(div().flex().items_center().gap(px(6.)).text_size(px(10.5)).text_color(fg3).child(glyph("globe", 10., fg3)).child("Web app")).child(div().truncate().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).text_color(fg).child(app.name.clone())).child(status))
                    .child(actions),
            )
            .test_support()
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Pong reply (10 Dec, Codex): no file steps, only a Markdown link to a Windows path. The
    /// card must still find the page, by its link or as the folder's fresh index.html.
    #[::core::prelude::v1::test]
    fn a_page_the_reply_links_or_just_wrote_gets_a_card() {
        let d = std::env::temp_dir().join(format!("bs-appcard-{}", backspace_core::chat::now_ms()));
        std::fs::create_dir_all(d.join("game")).unwrap();
        std::fs::write(d.join("game/index.html"), "<html><title>Pong</title></html>").unwrap();
        let linked = format!("Built it in [index.html]({}).", d.join("game/index.html").display());
        let apps = web_apps(&[], &linked, Some(&d), 0..0);
        assert!(matches!(&apps[..], [WebApp { name, source: Source::Folder { entry, .. } }] if name == "Pong" && entry == "index.html"), "{apps:?}");
        let quiet = web_apps(&[], "Done.", Some(&d.join("game")), 0..u64::MAX);
        assert_eq!(quiet.len(), 1, "{quiet:?}");
        // An older page the reply did not touch is not this reply's app.
        assert!(web_apps(&[], "Done.", Some(&d.join("game")), u64::MAX - 1..u64::MAX).is_empty());
        // Start serves the page's folder: a page outside the stream's folder must get no card.
        std::fs::create_dir_all(d.join("stream")).unwrap();
        assert!(web_apps(&[], &linked, Some(&d.join("stream")), 0..0).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }
}
