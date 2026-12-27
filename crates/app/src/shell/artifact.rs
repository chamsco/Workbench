//! What a reply made, as cards under it, in the bunnies' look (Charles, 27 Dec: "show me what an
//! artifact card would look like, preview of an image generated"): a picture large enough to judge,
//! with its other versions beside it; a page or app; a document's or a table's first lines; new
//! source files as one short list. What counts as made is a file that was not there before the
//! reply, so reading or editing a file brings no card. The other looks keep activity.rs `previews_el`.

use super::appcard::{Source, WebApp};
use super::ledger::Part;
use super::links::Link;
use super::pagekit::{action, paper, sheet};
use super::*;
use backspace_core::chat::Act;
use gpui_kit::prelude::FluentBuilder;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const WIDE: f32 = 480.0;
/// The tallest a picture is drawn in the chat.
const TALL: f32 = 340.0;
const THUMB: f32 = 58.0;

/// What a card says of a file, read once per version of it.
#[derive(Clone, Default)]
struct Facts {
    at: Option<SystemTime>,
    bytes: u64,
    size: Option<(u32, u32)>,
    /// The first lines of a text file, and how many it has.
    head: Vec<String>,
    lines: usize,
}

fn facts(p: &Path) -> Facts {
    thread_local!(static SEEN: RefCell<HashMap<PathBuf, Facts>> = RefCell::default());
    let Ok(m) = std::fs::metadata(p) else { return Facts::default() };
    let at = m.modified().ok();
    if let Some(f) = SEEN.with_borrow(|s| s.get(p).filter(|f| f.at == at && f.bytes == m.len()).cloned()) {
        return f;
    }
    let mut f = Facts { at, bytes: m.len(), ..Default::default() };
    if super::imageview::is_image(p) {
        f.size = image::image_dimensions(p).ok();
    } else if m.len() < 512 * 1024 {
        if let Ok(t) = std::fs::read_to_string(p) {
            f.lines = t.lines().count();
            f.head = t.lines().take(14).map(|l| l.chars().take(160).collect()).collect();
        }
    }
    SEEN.with_borrow_mut(|s| s.insert(p.to_path_buf(), f.clone()));
    f
}

fn weight(b: u64) -> String {
    match b {
        0..1000 => format!("{b} B"),
        1000..1_000_000 => format!("{} KB", b / 1000),
        _ => format!("{:.1} MB", b as f64 / 1e6),
    }
}

fn file_name(p: &Path) -> String {
    p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().to_string())
}

fn is_doc(p: &Path) -> bool {
    p.extension().is_some_and(|e| ["md", "txt", "pdf", "docx", "csv", "tsv", "xlsx", "pptx"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

fn is_page(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm"))
}

/// Pictures a reply or a command it ran names: a tool that draws says where it put the file only there.
fn named_pictures(text: &str) -> impl Iterator<Item = &str> {
    text.split(|ch: char| ch.is_whitespace() || matches!(ch, '(' | ')' | '[' | ']' | '<' | '>' | '"' | '\'' | '`'))
        .map(|t| t.trim_end_matches(['.', ',', ';', ':']))
        .filter(|t| !t.contains("://") && super::imageview::is_image(Path::new(t)))
}

#[derive(Default, PartialEq, Debug)]
struct Made {
    pics: Vec<PathBuf>,
    /// The first of those the last call made: the one its card opens on.
    fresh: usize,
    docs: Vec<PathBuf>,
    code: Vec<PathBuf>,
}

/// The files that came to be during the reply, by what card they get. Read from the calls
/// themselves: the ledger folds calls in a row into one line and drops their files.
fn made(acts: &[Act], text: &str, dir: Option<&Path>, during: &std::ops::Range<u64>) -> Made {
    let new = |p: &Path| {
        let Ok(m) = std::fs::metadata(p) else { return false };
        let at = m.created().or_else(|_| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok());
        m.is_file() && at.is_some_and(|t| during.contains(&(t.as_millis() as u64)))
    };
    let mut out = Made::default();
    let add = |f: &str, out: &mut Made| {
        let p = PathBuf::from(f);
        let p = if p.is_absolute() { p } else { dir.map_or(p.clone(), |d| d.join(&p)) };
        let list = if super::imageview::is_image(&p) { &mut out.pics } else if is_doc(&p) { &mut out.docs } else { &mut out.code };
        if !is_page(&p) && !list.contains(&p) && new(&p) {
            list.push(p);
        }
    };
    for a in acts.iter().filter(|a| a.name != "Thinking") {
        let had = out.pics.len();
        match super::ledger::sort_of(&a.name) {
            "edit" | "read" => {
                if let Some(f) = a.path.as_deref() {
                    add(f, &mut out);
                }
            }
            "run" | "tool" => named_pictures(&a.output).for_each(|f| add(f, &mut out)),
            _ => {}
        }
        if out.pics.len() > had {
            out.fresh = had;
        }
    }
    named_pictures(text).for_each(|f| add(f, &mut out));
    let old = out.pics.len().saturating_sub(6);
    out.pics.drain(..old);
    out.fresh = out.fresh.saturating_sub(old);
    out
}

/// A tool that draws a picture is at work.
fn drawing(acts: &[Act]) -> bool {
    acts.last().is_some_and(|a| a.end.is_none() && super::ledger::sort_of(&a.name) == "tool" && ["image", "picture", "draw"].iter().any(|w| a.name.to_lowercase().contains(w)))
}

fn card(id: impl Into<ElementId>, pal: &'static Palette) -> Stateful<Div> {
    sheet(pal).id(id).flex_none().w_full().max_w(px(WIDE)).overflow_hidden().flex().flex_col()
}

/// A card's last row: what it is called, a quiet line of facts, and what to do with it.
fn foot(name: String, says: String, acts: Vec<AnyElement>, pal: &'static Palette) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .pl(px(13.))
        .pr(px(9.))
        .py(px(9.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().truncate().text_size(px(13.)).line_height(px(18.)).font_weight(FontWeight::MEDIUM).text_color(c(pal.fg)).child(name))
                .child(div().truncate().text_size(px(12.)).line_height(px(16.)).text_color(c(pal.fg3)).child(says)),
        )
        .children(acts)
}

impl Cauldron {
    /// The cards under reply `i`.
    #[inline(never)]
    pub(super) fn artifacts_el(&self, i: usize, parts: &[Part], text: &str, during: std::ops::Range<u64>, pal: &'static Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let dir = self.thread.as_ref().and_then(|t| t.project.clone()).map(PathBuf::from);
        let apps = super::appcard::web_apps(parts, text, dir.as_deref(), during.clone());
        let acts = self.thread.as_ref().and_then(|t| t.messages.get(i)).map_or(&[][..], |m| &m.acts[..]);
        let mut m = made(acts, text, dir.as_deref(), &during);
        let busy = drawing(acts) && self.busy();
        if apps.is_empty() && m == Made::default() && !busy {
            return None;
        }
        // The newest picture taken of a page is that page's own preview.
        let shot = if apps.is_empty() { None } else { m.pics.pop() };
        let mut col = div().id(("previews", i)).flex_none().w_full().flex().flex_col().gap(px(8.));
        for (k, app) in apps.into_iter().enumerate() {
            col = col.child(self.app_card(i * 10 + k, app, if k == 0 { shot.clone() } else { None }, pal, cx));
        }
        if busy {
            col = col.child(self.drawing_card(i, pal, cx));
        }
        if !m.pics.is_empty() {
            col = col.child(self.picture_card(i, m.pics, m.fresh, pal, cx));
        }
        for (k, p) in m.docs.into_iter().take(2).enumerate() {
            col = col.child(self.paper_card(i * 10 + k, p, pal, cx));
        }
        if !m.code.is_empty() {
            col = col.child(self.code_card(i, m.code, dir.as_deref(), pal, cx));
        }
        Some(col.into_any_element())
    }

    /// The place a picture will take, while it is being drawn.
    fn drawing_card(&self, i: usize, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        const N: usize = 16;
        let now = backspace_core::chat::now_ms();
        let still = cx.reduce_motion();
        let mut grid = div().h(px(200.)).flex().flex_col().p(px(10.)).gap(px(4.));
        for y in 0..7 {
            let mut row = div().flex_1().flex().gap(px(4.));
            for x in 0..N {
                // A light passes over the squares, corner to corner.
                let t = if still { 0.3 } else { ((now % 2400) as f32 / 2400.0 * 1.6 - 0.3 - (x + y) as f32 / (N + 7) as f32).abs() };
                row = row.child(div().flex_1().rounded(px(3.)).bg(ca(pal.fg, 0.03 + 0.12 * (1.0 - t * 4.0).max(0.0))));
            }
            grid = grid.child(row);
        }
        card(("art-drawing", i), pal).aria_label("Drawing a picture").child(grid).child(foot("Drawing the picture".into(), "It shows here when it is ready".into(), Vec::new(), pal)).test_support().into_any_element()
    }

    /// A picture it made, with the other versions under it.
    #[inline(never)]
    fn picture_card(&self, i: usize, pics: Vec<PathBuf>, fresh: usize, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let at = self.crew.shown.get(&pics[0]).copied().unwrap_or(fresh).min(pics.len() - 1);
        let (p, first) = (pics[at].clone(), pics[0].clone());
        let f = facts(&p);
        let (w, h) = f.size.map_or((3.0, 2.0), |(w, h)| (w.max(1) as f32, h.max(1) as f32));
        // A tall picture stands in the middle of the card's width, whole.
        let tall = (WIDE * h / w).min(TALL);
        let mut says: Vec<String> = f.size.map(|(w, h)| format!("{w} × {h}")).into_iter().collect();
        says.push(weight(f.bytes));
        if pics.len() > 1 {
            says.insert(0, format!("{} of {}", at + 1, pics.len()));
        }
        let (show, edit, bg, find) = (p.clone(), p.clone(), p.clone(), p.clone());
        let name = file_name(&p);
        let acts = vec![
            action(("art-change", i), "pencil", "Change it", false, pal).on_click(cx.listener(move |this, _, window, cx| this.art_change(edit.clone(), window, cx))).test_support().into_any_element(),
            super::crew::round(("art-bg", i), "wallpaper", "Use it as your background", pal).on_click(cx.listener(move |this, _, _, cx| this.set_stream_bg(Some(bg.clone()), cx))).test_support().into_any_element(),
            super::crew::round(("art-find", i), "folder-open", "Show it in its folder", pal).on_click(cx.listener(move |_, _, _, cx| cx.reveal_path(&find))).test_support().into_any_element(),
        ];
        let mut col = card(("art-picture", i), pal).child(
            div()
                .id(("pic-preview", i * 10))
                .w_full()
                .h(px(tall))
                .bg(ca(pal.fg, 0.03))
                .cursor_pointer()
                .aria_label(format!("Open {name}"))
                .child(img(p).size_full().rounded_t(px(13.)).object_fit(ObjectFit::Contain))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.image_view = Some(show.clone());
                    cx.notify();
                }))
                .test_support(),
        );
        if pics.len() > 1 {
            let mut row = div().flex().gap(px(6.)).px(px(10.)).pt(px(10.));
            for (k, q) in pics.iter().enumerate() {
                let key = first.clone();
                row = row.child(
                    div()
                        .id(("art-version", i * 10 + k))
                        .size(px(THUMB))
                        .flex_none()
                        .p(px(2.))
                        .rounded(px(10.))
                        .border_1()
                        .border_color(if k == at { c(pal.fg) } else { ca(pal.fg, 0.) })
                        .cursor_pointer()
                        .when(k != at, |d| d.opacity(0.6).hover(|d| d.opacity(1.)))
                        .aria_label(format!("Version {}, {}", k + 1, file_name(q)))
                        .aria_selected(k == at)
                        .child(img(q.clone()).size_full().rounded(px(7.)).object_fit(ObjectFit::Cover))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.crew.shown.insert(key.clone(), k);
                            cx.notify();
                        }))
                        .test_support(),
                );
            }
            col = col.child(row);
        }
        col.child(foot(name, says.join(" · "), acts, pal)).test_support().into_any_element()
    }

    /// "Change it": the file goes with the next message, and the box is ready for the words.
    fn art_change(&mut self, p: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if !self.reply_files.contains(&p) {
            self.reply_files.push(p);
        }
        if let Some((st, _)) = &self.composer {
            st.clone().update(cx, |s, cx| s.focus(window, cx));
        }
        cx.notify();
    }

    /// A page or an app: a window with what it looks like, its state, and Start or Open and Stop.
    #[inline(never)]
    pub(super) fn site_card(&self, id: usize, app: WebApp, shot: Option<PathBuf>, running: bool, sub: String, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let fg3 = c(pal.fg3);
        let (src, open) = (app.source.clone(), app.source.clone());
        let mut acts: Vec<AnyElement> = Vec::new();
        match (&app.source, running) {
            (Source::Running(u), false) => {
                let url = u.clone();
                acts.push(action(("app-restart", id), "refresh-cw", "Restart", true, pal).on_click(cx.listener(move |this, _, _, cx| this.restart_app(&url, cx))).test_support().into_any_element());
            }
            (Source::Folder { .. }, false) => acts.push(action(("app-start", id), "play", "Start", true, pal).on_click(cx.listener(move |this, _, _, cx| this.play_app(open.clone(), cx))).test_support().into_any_element()),
            (s, true) => {
                if let Source::Folder { dir, .. } = s {
                    let dir = dir.clone();
                    acts.push(action(("app-stop", id), "square", "Stop", false, pal).on_click(cx.listener(move |this, _, _, cx| this.stop_app(&dir, cx))).test_support().into_any_element());
                }
                acts.push(action(("app-open", id), "globe", "Open", true, pal).on_click(cx.listener(move |this, _, _, cx| this.play_app(open.clone(), cx))).test_support().into_any_element());
            }
        }
        let bar = div()
            .h(px(28.))
            .flex_none()
            .rounded_t(px(13.))
            .flex()
            .items_center()
            .gap(px(5.))
            .px(px(11.))
            .bg(ca(pal.fg, 0.045))
            .children((0..3).map(|_| div().size(px(7.)).rounded_full().bg(ca(pal.fg, 0.16))))
            .child(div().ml(px(8.)).flex_1().min_w_0().h(px(18.)).px(px(9.)).flex().items_center().gap(px(6.)).rounded_full().bg(ca(pal.fg, 0.05)).text_size(px(11.)).text_color(fg3).child(div().size(px(6.)).flex_none().rounded_full().bg(if running { c(Rgb::hex(super::crewside::GREEN)) } else { ca(pal.fg, 0.25) })).child(div().min_w_0().truncate().child(sub)));
        let face = match shot {
            Some(p) => div().h(px(200.)).child(img(p).size_full().object_fit(ObjectFit::Cover)),
            None => div().h(px(110.)).flex().items_center().justify_center().px(px(20.)).child(super::pagekit::pixel(19.).min_w_0().truncate().text_color(c(pal.fg)).child(app.name.to_uppercase())),
        };
        card(("app-card", id), pal)
            .child(bar)
            .child(face.id(("app-shot", id)).cursor_pointer().overflow_hidden().aria_label(format!("Preview of {}", app.name)).on_click(cx.listener(move |this, _, _, cx| this.play_app(src.clone(), cx))).test_support())
            .child(foot(app.name.clone(), if running { "Running".into() } else { "Not running".into() }, acts, pal).border_t_1().border_color(ca(pal.fg, 0.06)))
            .test_support()
            .into_any_element()
    }

    /// A document's first lines on a sheet of paper, or a table's first rows.
    #[inline(never)]
    fn paper_card(&self, id: usize, p: PathBuf, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let f = facts(&p);
        let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let table = matches!(ext.as_str(), "csv" | "tsv") && !f.head.is_empty();
        let (open, out) = (p.clone(), p.clone());
        // Only what the app can show opens in it.
        let reads = !f.head.is_empty();
        let mut acts = vec![super::crew::round(("art-doc-out", id), "external-link", "Open in its own app", pal).on_click(cx.listener(move |this, _, _, cx| this.open_link(Link::File(out.clone()), false, cx))).test_support().into_any_element()];
        if reads {
            acts.push(action(("art-doc-open", id), "", "Read", false, pal).on_click(cx.listener(move |this, _, _, cx| this.open_link(Link::File(open.clone()), true, cx))).test_support().into_any_element());
        }
        let col = card(("art-doc", id), pal);
        if table {
            let cut = if ext == "tsv" { '\t' } else { ',' };
            // ponytail: a quoted comma splits a cell here; the file itself is untouched.
            let rows: Vec<Vec<String>> = f.head.iter().take(5).map(|l| l.split(cut).take(5).map(|x| x.trim_matches('"').to_string()).collect()).collect();
            let n = rows.iter().map(Vec::len).max().unwrap_or(1);
            let mut grid = div().flex().flex_col().text_size(px(12.));
            for (y, r) in rows.iter().enumerate() {
                let mut line = div().h(px(28.)).px(px(13.)).flex().items_center().gap(px(12.)).when(y > 0, |d| d.border_t_1().border_color(ca(pal.fg, 0.05))).when(y == 0, |d| d.rounded_t(px(13.)).bg(ca(pal.fg, 0.045)));
                for x in 0..n {
                    line = line.child(div().flex_1().min_w_0().truncate().font_features(tnum()).text_color(c(if y == 0 { pal.fg3 } else { pal.fg2 })).child(r.get(x).cloned().unwrap_or_default()));
                }
                grid = grid.child(line);
            }
            let says = format!("Table · {} rows", f.lines.saturating_sub(1));
            return col.child(grid).child(foot(file_name(&p), says, acts, pal).border_t_1().border_color(ca(pal.fg, 0.06))).test_support().into_any_element();
        }
        let title = f.head.iter().find_map(|l| l.strip_prefix("# ")).map(str::to_string);
        let says = format!("{} · {}", if title.is_some() { file_name(&p) } else { ext.to_uppercase() }, if reads { format!("{} lines", f.lines) } else { weight(f.bytes) });
        if reads {
            let (bg, ink) = paper(pal);
            let mut page = div().absolute().left(px(34.)).right(px(34.)).top(px(18.)).h(px(190.)).px(px(22.)).pt(px(18.)).rounded(px(8.)).bg(bg).text_color(ink.opacity(0.72)).text_size(px(11.)).line_height(px(16.)).flex().flex_col().gap(px(3.));
            for l in f.head.iter().filter(|l| !l.trim().is_empty() && !l.starts_with("```")).take(9) {
                let t = l.trim_start_matches('#').trim_start().replace("**", "");
                let row = div().flex_none().truncate();
                page = page.child(if l.starts_with("# ") {
                    row.text_size(px(15.)).line_height(px(22.)).font_weight(FontWeight::SEMIBOLD).text_color(ink).child(t)
                } else if l.starts_with('#') {
                    row.mt(px(3.)).font_weight(FontWeight::SEMIBOLD).text_color(ink).child(t)
                } else if let Some(b) = t.strip_prefix("- ") {
                    row.child(format!("•  {b}"))
                } else {
                    row.child(t)
                });
            }
            let show = p.clone();
            let desk = div().id(("art-page", id)).relative().h(px(138.)).overflow_hidden().bg(ca(pal.fg, 0.035)).cursor_pointer().aria_label(format!("Read {}", file_name(&p))).child(page).on_click(cx.listener(move |this, _, _, cx| this.open_link(Link::File(show.clone()), true, cx)));
            return col.child(desk.test_support()).child(foot(title.unwrap_or_else(|| file_name(&p)), says, acts, pal).border_t_1().border_color(ca(pal.fg, 0.06))).test_support().into_any_element();
        }
        col.child(foot(file_name(&p), says, acts, pal)).test_support().into_any_element()
    }

    /// New source files: one card for all of them, each a line that opens it.
    #[inline(never)]
    fn code_card(&self, i: usize, files: Vec<PathBuf>, dir: Option<&Path>, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        const ROWS: usize = 4;
        let n = files.len();
        let key = files[0].clone();
        let all = self.crew.shown.contains_key(&key);
        let mut col = card(("art-code", i), pal).child(div().h(px(32.)).px(px(13.)).flex().items_center().text_size(px(12.)).text_color(c(pal.fg3)).child(if n == 1 { "1 new file".to_string() } else { format!("{n} new files") }));
        for (k, p) in files.iter().take(if all || n == ROWS + 1 { usize::MAX } else { ROWS }).enumerate() {
            let f = facts(p);
            let path = p.strip_prefix(dir.unwrap_or(Path::new(""))).unwrap_or(p).parent().map(|d| d.display().to_string()).filter(|d| !d.is_empty() && p.is_absolute()).unwrap_or_default();
            let open = p.clone();
            col = col.child(
                div()
                    .id(("art-file", i * 100 + k))
                    .h(px(34.))
                    .px(px(13.))
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .border_t_1()
                    .border_color(ca(pal.fg, 0.05))
                    .cursor_pointer()
                    .hover(|d| d.bg(ca(pal.fg, 0.05)))
                    .text_size(px(13.))
                    .aria_label(format!("Open {}", file_name(p)))
                    .child(glyph("file-code", 14., c(pal.fg3)))
                    .child(div().flex_none().text_color(c(pal.fg)).child(file_name(p)))
                    .child(div().flex_1().min_w_0().truncate().text_size(px(12.)).text_color(c(pal.fg3)).child(path))
                    .child(div().flex_none().text_size(px(12.)).font_features(tnum()).text_color(c(pal.fg3)).child(format!("{} lines", f.lines)))
                    .on_click(cx.listener(move |this, _, _, cx| this.open_link(Link::File(open.clone()), true, cx)))
                    .test_support(),
            );
        }
        if !all && n > ROWS + 1 {
            col = col.child(
                div()
                    .id(("art-more", i))
                    .h(px(32.))
                    .px(px(13.))
                    .flex()
                    .items_center()
                    .border_t_1()
                    .border_color(ca(pal.fg, 0.05))
                    .cursor_pointer()
                    .hover(|d| d.bg(ca(pal.fg, 0.05)))
                    .text_size(px(12.5))
                    .text_color(c(pal.fg2))
                    .child(format!("Show {} more", n - ROWS))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.crew.shown.insert(key.clone(), 0);
                        cx.notify();
                    }))
                    .test_support(),
            );
        }
        col.test_support().into_any_element()
    }
}
