//! A second chat docked in the card beside the open one (Charles, 27 Dec: "le sidechat / split chat,
//! left & bottom"): at the left, under it, or at the right, with a line between them to drag. It is
//! a chat like any other: a side question asked off the open one, or one of your chats brought next
//! to it. It shows the words and takes a reply; what needs the full card (its files, an approval)
//! is one press away with "swap", which trades the two places. The same place holds a tool instead,
//! picked when it opens (Charles, 27 Dec: "the option to choose what the side panel will be"), and
//! a chat dragged off the sidebar lands in it.

use super::crew::{art, Face};
use super::crewside::{said, Now, BLUE};
use super::pagekit::pixel;
use super::*;
use backspace_core::chat::{Role, Status, Thread};
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::prelude::FluentBuilder;

/// What the side panel holds when it is not a chat.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Tool {
    Panel(Panel),
    Terminal,
}

/// What it offers: the tool, its icon, its name and one line.
const TOOLS: [(Tool, &str, &str, &str); 5] = [
    (Tool::Terminal, "terminal", "Terminal", "What the agent ran, and yours"),
    (Tool::Panel(Panel::Changes), "diff", "Git changes", "What this chat changed"),
    (Tool::Panel(Panel::Browser), "globe", "Browser", "A page, or your dev server"),
    (Tool::Panel(Panel::Files), "files", "Files", "The folder it works in"),
    (Tool::Panel(Panel::Git), "git-branch", "Git", "Branch and commits"),
];

/// A chat dragged off the sidebar or the tabs.
#[derive(Clone)]
pub(crate) struct ChatDrag {
    id: String,
    title: String,
}

impl ChatDrag {
    pub(super) fn new(t: &ThreadInfo) -> Self {
        Self { id: t.id.clone(), title: t.title.clone() }
    }
}

/// What follows the pointer meanwhile: the bunny and the chat's name.
pub(crate) struct ChatChip(String, usize, &'static Palette);

impl Render for ChatChip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let pal = self.2;
        div()
            .h(px(32.))
            .max_w(px(260.))
            .pl(px(5.))
            .pr(px(13.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded_full()
            .bg(c(pal.raised))
            .border_1()
            .border_color(ca(pal.fg, 0.16))
            .shadow(lift(Lift::Card, pal))
            .font_family(SANS)
            .text_size(px(12.5))
            .text_color(c(pal.fg))
            .child(img(art(self.1, Face::Happy, true)).size(px(22.)).flex_none().rounded_full())
            .child(div().min_w_0().truncate().child(self.0.clone()))
    }
}

/// Starts such a drag: the card shows where the chat can go until it is let go.
pub(super) fn drag_chip(coat: usize, pal: &'static Palette, cx: &Context<Cauldron>) -> impl Fn(&ChatDrag, Point<Pixels>, &mut Window, &mut App) -> Entity<ChatChip> + use<> {
    let shell = cx.weak_entity();
    move |d, _, _, cx| {
        let id = d.id.clone();
        let _ = shell.update(cx, |this, cx| {
            this.peek_close();
            this.crew.drag = Some(id);
            cx.notify();
        });
        cx.new(|_| ChatChip(d.title.clone(), coat, pal))
    }
}

/// The line between the two, and the least each keeps.
const GAP: f32 = 9.0;
const LEAST_W: f32 = 270.0;
const LEAST_H: f32 = 170.0;
/// The newest messages it draws; the rest are in the chat itself.
const SHOWN: usize = 40;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) enum Place {
    #[default]
    Left,
    Bottom,
    Right,
}

const PLACES: [(Place, &str, &str, &str); 3] = [(Place::Left, "left", "panel-left", "Dock it left"), (Place::Bottom, "bottom", "panel-bottom", "Dock it below"), (Place::Right, "right", "panel-right", "Dock it right")];

#[derive(Default)]
pub(crate) struct Dock {
    pub(super) open: bool,
    /// The chat in it. None: it asks which one, or for a question.
    pub(super) id: Option<String>,
    thread: Option<Thread>,
    pub(super) tool: Option<Tool>,
    /// The Browser's address, asked for while no page is open.
    url: Option<(Entity<InputState>, Subscription)>,
    at: Place,
    /// Its share of the card.
    part: f32,
    drag: bool,
    /// The card's inside, as last drawn.
    area: std::cell::Cell<Option<Rect>>,
    input: Option<(Entity<TextareaState>, Subscription)>,
    scroll: ScrollHandle,
    seen: std::cell::Cell<(usize, usize)>,
    error: Option<String>,
}

/// The card's inside cut in two: the open chat's part, and the docked one's.
fn cut(area: Rect, at: Place, part: f32) -> (Rect, Rect) {
    let size = |all: f32, least: f32| (all * part).min(all - GAP - least).max(least.min((all - GAP) / 2.0)).round();
    match at {
        Place::Bottom => {
            let h = size(area.h, LEAST_H);
            (Rect::new(area.x, area.y, area.w, area.h - h - GAP), Rect::new(area.x, area.y + area.h - h, area.w, h))
        }
        _ => {
            let w = size(area.w, LEAST_W);
            let rest = area.w - w - GAP;
            if at == Place::Left {
                (Rect::new(area.x + w + GAP, area.y, rest, area.h), Rect::new(area.x, area.y, w, area.h))
            } else {
                (Rect::new(area.x, area.y, rest, area.h), Rect::new(area.x + rest + GAP, area.y, w, area.h))
            }
        }
    }
}

/// A window this low keeps the plan folded until it is asked for.
const LOW: f32 = 760.0;

impl Cauldron {
    fn dock_on(&self) -> bool {
        self.crew.on && self.crew.dock.open && self.open.is_some() && self.settings.is_none() && !self.paged() && self.familiar.is_none()
    }

    /// Where the open chat goes, and the docked one when there is one.
    pub(super) fn dock_cut(&self, area: Rect) -> (Rect, Option<Rect>) {
        self.crew.dock.area.set(Some(area));
        if !self.dock_on() {
            return (area, None);
        }
        let (main, dock) = cut(area, self.crew.dock.at, self.crew.dock.part);
        (main, Some(dock))
    }

    /// Opens chat `id` beside the open one, or the place to pick one.
    pub(super) fn dock_open(&mut self, id: Option<String>, at: Option<Place>, window: &mut Window, cx: &mut Context<Self>) {
        self.dock_show();
        let d = &mut self.crew.dock;
        d.id = id.filter(|i| self.open.as_ref() != Some(i));
        d.tool = None;
        if let Some(at) = at {
            self.dock_move(at);
        }
        self.dock_input(window, cx).read(cx).focus_handle(cx).focus(window, cx);
        self.dock_refresh();
        cx.notify();
    }

    /// Opens the side panel where it last was.
    fn dock_show(&mut self) {
        let d = &mut self.crew.dock;
        if d.part == 0.0 {
            let p = Prefs::load();
            d.at = PLACES.iter().find(|x| x.1 == p.dock_at).map_or(Place::Left, |x| x.0);
            d.part = p.dock_part.filter(|v| (0.1..0.9).contains(v)).unwrap_or(0.4);
        }
        (d.open, d.error) = (true, None);
    }

    /// Puts a tool in the side panel.
    pub(super) fn dock_tool(&mut self, tool: Tool) {
        self.dock_show();
        (self.crew.dock.id, self.crew.dock.thread, self.crew.dock.tool) = (None, None, Some(tool));
        if tool == Tool::Terminal {
            // The card under the chat would be a second one.
            self.terminal = false;
            self.term_scroll.scroll_to_bottom();
        }
    }

    pub(super) fn dock_shut(&mut self) {
        self.crew.dock.open = false;
        self.dock_refresh();
    }

    /// The icon of the side it opens on.
    pub(super) fn dock_icon(&self) -> &'static str {
        PLACES.iter().find(|p| p.0 == self.crew.dock.at).map_or("panel-left", |p| p.2)
    }

    /// The side panel shows the browser, so its page needs its native view.
    pub(super) fn dock_browses(&self) -> bool {
        self.dock_on() && self.crew.dock.tool == Some(Tool::Panel(Panel::Browser))
    }

    /// Before each render: what the side panel shows is loaded, and the bunnies that wait hop.
    pub(super) fn dock_ready(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.news_front(window.is_window_active());
        self.crew.low = f32::from(window.viewport_size().height) < LOW;
        if let Some((_, ch)) = &self.core {
            // Only this look has a place to answer from.
            ch.set_asks(self.crew.on);
        }
        if !cx.has_active_drag() {
            self.crew.drag = None;
        }
        let asks: Vec<String> = match &self.threads {
            Threads::Ready(v) if self.crew.on => v.iter().filter(|t| t.asking && !t.archived).map(|t| t.id.clone()).collect(),
            _ => Vec::new(),
        };
        if asks.is_empty() || !window.is_window_active() || cx.reduce_motion() {
            self.crew.hops = None;
        } else if self.crew.hops.is_none() {
            self.crew.hops = Some(cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| loop {
                cx.background_executor().timer(std::time::Duration::from_millis(super::quiz::BEAT)).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }));
        }
        // The open chat's questions stand in its box (slips.rs), ready to type an answer.
        if let Some(t) = self.thread.as_ref().filter(|t| self.crew.on && super::askcard::card_for(t).is_some()) {
            let (id, new) = (t.id.clone(), !self.crew.ask.quiz.contains_key(&t.id));
            self.quiz_ready(&id, window, cx);
            if new && !self.paged() && self.settings.is_none() {
                self.quiz_focus(&id, window, cx);
            }
        }
        if !self.dock_on() {
            return;
        }
        if let Some(id) = self.crew.dock.id.clone().filter(|i| asks.contains(i)) {
            self.quiz_ready(&id, window, cx);
        }
        match self.crew.dock.tool {
            Some(Tool::Panel(Panel::Browser)) if self.crew.dock.url.is_none() => {
                let st = cx.new(|cx| InputState::new(window, cx).placeholder("localhost:3000, or any address"));
                let sub = cx.subscribe_in(&st, window, |this, st, ev: &InputEvent, _, cx| {
                    let typed = st.read(cx).value().trim().to_string();
                    if let (InputEvent::PressEnter { .. }, false) = (ev, typed.is_empty()) {
                        let local = ["localhost", "127.", "192.168.", "0.0.0.0"].iter().any(|l| typed.starts_with(l));
                        let url = if typed.contains("://") { typed } else { format!("{}://{typed}", if local { "http" } else { "https" }) };
                        this.open_link(super::links::Link::Url(url), true, cx);
                    }
                });
                st.read(cx).focus_handle(cx).focus(window, cx);
                self.crew.dock.url = Some((st, sub));
            }
            Some(Tool::Panel(p)) => self.load_panel(p, cx),
            _ => {}
        }
    }

    fn dock_move(&mut self, at: Place) {
        self.crew.dock.at = at;
        self.dock_keep();
    }

    fn dock_keep(&self) {
        let mut p = Prefs::load();
        p.dock_at = PLACES.iter().find(|x| x.0 == self.crew.dock.at).map_or("left", |x| x.1).into();
        p.dock_part = Some(self.crew.dock.part);
        p.save();
    }

    fn dock_input(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<TextareaState> {
        if let Some((st, _)) = &self.crew.dock.input {
            return st.clone();
        }
        let st = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 5).submit_on_enter(true).placeholder("Write here"));
        let sub = cx.subscribe_in(&st, window, |this, _, ev: &InputEvent, window, cx| match ev {
            InputEvent::PressEnter { shift: false, .. } => this.dock_send(window, cx),
            InputEvent::Change => cx.notify(),
            _ => {}
        });
        self.crew.dock.input = Some((st.clone(), sub));
        st
    }

    /// Re-reads the docked chat. What it says while it shows is read.
    pub(super) fn dock_refresh(&mut self) {
        // The same chat cannot stand in both places.
        if self.crew.dock.id.is_some() && self.crew.dock.id == self.open {
            self.crew.dock.id = None;
        }
        if self.crew.dock.id.is_some() {
            self.crew.dock.tool = None;
        }
        let on = self.dock_on();
        let Some((_, chats)) = &self.core else { return };
        let d = &mut self.crew.dock;
        d.thread = d.id.as_ref().filter(|_| on).and_then(|id| chats.peek(id));
        if let Some(t) = &d.thread {
            if matches!(&self.threads, Threads::Ready(v) if v.iter().any(|i| i.id == t.id && i.unread)) {
                chats.mark_read(&t.id);
            }
        }
    }

    /// Sends what is written: to the docked chat, or as a side question off the open one.
    fn dock_send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some((_, chats)), Some((st, _)), Some(open)) = (self.core.as_ref(), self.crew.dock.input.as_ref(), self.open.clone()) else { return };
        let (chats, st) = (chats.clone(), st.clone());
        let q = st.read(cx).value().trim().to_string();
        if q.is_empty() {
            return;
        }
        let id = match &self.crew.dock.id {
            Some(id) => Ok(id.clone()),
            None => chats.side(&open, &q, self.side_ctx).map(|t| t.id),
        };
        match id.and_then(|id| chats.send(&id, &q, Vec::new(), None, self.mode_ctx()).map(|_| id)) {
            Ok(id) => {
                (self.crew.dock.id, self.crew.dock.error) = (Some(id), None);
                st.update(cx, |s, cx| s.set_value("", window, cx));
                self.refresh();
            }
            Err(e) => self.crew.dock.error = Some(e.to_string()),
        }
        cx.notify();
    }

    /// The two trade places.
    fn dock_swap(&mut self, cx: &mut Context<Self>) {
        let (Some(id), Some(was)) = (self.crew.dock.id.take(), self.open.clone()) else { return };
        self.open_thread(id);
        self.crew.dock.id = Some(was);
        self.dock_refresh();
        cx.notify();
    }

    /// While the line is held the pointer moves it. True when it was.
    pub(super) fn dock_drag(&mut self, ev: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        if !self.crew.dock.drag {
            return false;
        }
        if ev.pressed_button != Some(MouseButton::Left) {
            self.dock_drop();
        } else if let Some(a) = self.crew.dock.area.get() {
            let (x, y) = (f32::from(ev.position.x), f32::from(ev.position.y));
            let part = match self.crew.dock.at {
                Place::Left => (x - a.x) / a.w,
                Place::Right => (a.x + a.w - x) / a.w,
                Place::Bottom => (a.y + a.h - y) / a.h,
            };
            self.crew.dock.part = part.clamp(0.15, 0.8);
        }
        cx.notify();
        true
    }

    pub(super) fn dock_drop(&mut self) {
        if std::mem::take(&mut self.crew.dock.drag) {
            self.dock_keep();
        }
    }

    /// The card's inside with the docked chat in it. `main` and `dock` are in window coordinates.
    #[inline(never)]
    pub(super) fn dock_stage(&self, area: Rect, main: Rect, dock: Rect, inside: AnyElement, pal: &'static Palette, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let local = |r: Rect| Rect::new(r.x - area.x, r.y - area.y, r.w, r.h);
        let down = self.crew.dock.at == Place::Bottom;
        let line = match self.crew.dock.at {
            Place::Left => Rect::new(dock.right(), area.y, GAP, area.h),
            Place::Right => Rect::new(main.right(), area.y, GAP, area.h),
            Place::Bottom => Rect::new(area.x, main.bottom(), area.w, GAP),
        };
        let held = self.crew.dock.drag;
        let mark = ca(pal.fg, if held { 0.3 } else { 0.08 });
        let bar = abs(local(line))
            .id("dock-line")
            .group("dock-line")
            .flex()
            .items_center()
            .justify_center()
            .occlude()
            .when(down, |d| d.cursor_row_resize().child(div().w_full().h(px(1.)).bg(mark).group_hover("dock-line", |s| s.bg(ca(pal.fg, 0.3)))))
            .when(!down, |d| d.cursor_col_resize().child(div().h_full().w(px(1.)).bg(mark).group_hover("dock-line", |s| s.bg(ca(pal.fg, 0.3)))))
            .aria_label("Resize the side panel")
            .on_mouse_down(MouseButton::Left, cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                if ev.click_count >= 2 {
                    this.crew.dock.part = 0.4;
                    this.dock_keep();
                } else {
                    this.crew.dock.drag = true;
                }
                cx.stop_propagation();
                cx.notify();
            }));
        div()
            .relative()
            .size_full()
            .child(abs(local(main)).child(inside))
            .child(abs(local(dock)).id("dock").child(self.dock_chat(dock, pal, window, cx)).test_support())
            .child(bar.test_support())
            .into_any_element()
    }

    #[inline(never)]
    fn dock_chat(&self, r: Rect, pal: &'static Palette, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let (fg, fg2, fg3) = (c(pal.fg), c(pal.fg2), c(pal.fg3));
        let now = backspace_core::chat::now_ms();
        let d = &self.crew.dock;
        let bunnies = self.bunnies();
        let coat = |t: &ThreadInfo| bunnies.iter().find(|k| k.chats.iter().any(|x| x.id == t.id)).map_or(0, |k| k.coat);
        let info = match (&self.threads, &d.id) {
            (Threads::Ready(v), Some(id)) => v.iter().find(|t| &t.id == id),
            _ => None,
        };
        let busy = info.is_some_and(|t| t.busy);
        let tool = |id: &'static str, icon: &'static str, label: &'static str| super::crew::round(id, icon, label, pal);
        let mut head = div().h(px(40.)).flex_none().px(px(12.)).flex().items_center().gap(px(8.));
        head = match info {
            Some(t) => head
                .child(img(art(coat(t), if busy { Face::Work } else { Face::Calm }, true)).size(px(22.)).flex_none().rounded(px(6.)))
                .child(div().id("dock-title").flex_1().min_w_0().truncate().text_size(px(13.)).font_weight(FontWeight::MEDIUM).text_color(fg).aria_label(t.title.clone()).child(t.title.clone()).test_support())
                .child(tool("dock-swap", "arrow-left-right", "Trade places with the open chat").on_click(cx.listener(|this, _, _, cx| this.dock_swap(cx))).test_support())
                .child(tool("dock-pick", "chevrons-up-down", "Show something else").on_click(cx.listener(|this, _, _, cx| {
                    this.crew.dock.id = None;
                    this.dock_refresh();
                    cx.notify();
                })).test_support()),
            None => match TOOLS.iter().find(|t| Some(t.0) == d.tool) {
                Some((_, icon, name, _)) => head
                    .child(glyph(icon, 15., fg2))
                    .child(div().id("dock-title").flex_1().text_size(px(13.)).font_weight(FontWeight::MEDIUM).text_color(fg).aria_label(*name).child(*name).test_support())
                    .child(tool("dock-pick", "chevrons-up-down", "Show something else").on_click(cx.listener(|this, _, _, cx| {
                        this.crew.dock.tool = None;
                        cx.notify();
                    })).test_support()),
                None => head.child(pixel(13.).flex_1().text_color(fg2).child("SIDE PANEL")),
            },
        };
        for (i, (at, _, icon, label)) in PLACES.into_iter().enumerate() {
            if at != d.at {
                head = head.child(super::crew::round(("dock-at", i), icon, label, pal).on_click(cx.listener(move |this, _, _, cx| {
                    this.dock_move(at);
                    cx.notify();
                })).test_support());
            }
        }
        head = head.child(tool("dock-close", "x", "Close the side panel").on_click(cx.listener(|this, _, _, cx| {
            this.dock_shut();
            cx.notify();
        })).test_support());

        if let Some(t) = d.tool.filter(|_| info.is_none()) {
            let inside = match (t, &self.link, &d.url) {
                (Tool::Terminal, ..) => self.term_body(pal, "dock-term").into_any_element(),
                // No page yet: where to?
                (Tool::Panel(Panel::Browser), None, Some((st, _))) => div()
                    .size_full()
                    .px(px(14.))
                    .pt(px(4.))
                    .child(div().id("dock-url").h(px(36.)).px(px(13.)).flex().items_center().gap(px(9.)).rounded_full().border_1().border_color(ca(pal.fg, 0.1)).bg(ca(pal.fg, 0.04)).text_color(fg).child(glyph("globe", 14., fg3)).child(div().flex_1().min_w_0().child(Input::new(st).appearance(false).text_size(px(13.)).p_0())).test_support())
                    .child(div().mt(px(12.)).text_center().text_size(px(12.5)).line_height(px(18.)).text_color(fg3).child("When the agent starts a dev server, its page opens here."))
                    .into_any_element(),
                (Tool::Panel(p), ..) => self.support_body(p, pal, window, cx),
            };
            return div().size_full().flex().flex_col().overflow_hidden().child(head).child(div().flex_1().min_h_0().child(inside)).into_any_element();
        }

        let mut body = div().id("dock-body").flex_1().min_h_0().overflow_y_scroll().px(px(16.)).pb(px(8.)).flex().flex_col();
        match (&d.thread, info) {
            (Some(t), Some(info)) => {
                body = body.track_scroll(&d.scroll).gap(px(12.));
                let words = t.messages.last().map_or(0, |m| m.text.len());
                let end = -d.scroll.offset().y >= d.scroll.max_offset().y - px(40.);
                let was = d.seen.replace((t.messages.len(), words));
                if was.0 != t.messages.len() || (was.1 != words && end) {
                    d.scroll.scroll_to_bottom();
                }
                let skip = t.messages.len().saturating_sub(SHOWN);
                if skip > 0 {
                    body = body.child(div().text_center().text_size(px(12.)).text_color(fg3).child(format!("{skip} earlier messages are in the chat itself.")));
                }
                for m in &t.messages[skip..] {
                    if m.role == Role::User {
                        body = body.child(div().flex().justify_end().child(div().max_w(relative(0.86)).px(px(12.)).py(px(8.)).rounded(px(14.)).bg(ca(pal.fg, 0.08)).text_size(px(13.)).line_height(px(19.)).text_color(fg).child(super::plan::strip(&m.text))));
                        continue;
                    }
                    let steps = m.acts.len();
                    if steps > 0 {
                        body = body.child(div().text_size(px(12.)).text_color(fg3).child(if steps == 1 { "1 step".to_string() } else { format!("{steps} steps") }));
                    }
                    let text = super::ledger::directives_out(m.text.split("```ask").next().unwrap_or(""));
                    if !text.trim().is_empty() {
                        body = body.child(self.md_sized(&text, &format!("dock-{}", m.id), None, (13., 20.), pal, cx));
                    }
                    if m.status == Status::Error {
                        body = body.child(div().text_size(px(12.5)).line_height(px(18.)).text_color(c(pal.bad)).child(super::thread::failure(m.error.as_deref().unwrap_or("It stopped with an error.")).reason));
                        if t.messages.last().is_some_and(|l| l.id == m.id) {
                            let id = t.id.clone();
                            body = body.child(div().flex().child(super::pagekit::action("dock-retry", "refresh-cw", "Try again", false, pal).on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(Err(e)) = this.core.as_ref().map(|(_, ch)| ch.clone().retry(&id, this.mode_ctx())) {
                                    this.crew.dock.error = Some(e.to_string());
                                }
                                this.refresh();
                                cx.notify();
                            })).test_support()));
                        }
                    }
                }
                let state = Now::of(info, now);
                if let Some((a, more)) = self.core.as_ref().and_then(|(_, ch)| ch.asked(&info.id)) {
                    body = body.child(super::pagekit::sheet(pal).p(px(12.)).child(self.run_ask(&info.id, &a, more, pal, cx)));
                } else if busy {
                    body = body.child(div().id("dock-doing").flex().items_center().gap(px(8.)).text_size(px(12.5)).text_color(said(BLUE, pal)).child(div().size(px(7.)).rounded_full().bg(said(BLUE, pal))).child(div().min_w_0().truncate().child(self.crew.doing.get(&info.id).cloned().unwrap_or_else(|| "Working".into()))));
                }
                // Asked in plain words, the box below answers it.
                if state == Some(Now::Asks) && self.crew.ask.quiz.get(&info.id).is_some_and(|q| !q.plain) {
                    body = body.children(self.quiz_view(&info.id, pal, cx).map(|q| div().id("dock-quiz").p(px(13.)).rounded(px(15.)).border_1().border_color(ca(pal.fg, 0.1)).bg(ca(pal.fg, 0.03)).child(q).test_support()));
                }
                // Asked off the open chat, its answer can go back there.
                if t.side_of.is_some() && t.side_of == self.side_root && !busy && t.messages.last().is_some_and(|m| m.role != Role::User && m.status == Status::Done) {
                    let id = t.id.clone();
                    body = body.child(div().flex().child(super::pagekit::action("dock-back", "corner-up-left", "Give this answer to the open chat", false, pal).on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(Err(e)) = this.core.as_ref().map(|(_, ch)| ch.send_back(&id, this.mode_ctx())) {
                            this.crew.dock.error = Some(e.to_string());
                        }
                        cx.notify();
                    })).test_support()));
                }
            }
            _ => {
                let tall = r.h > 560.0;
                let mut col = div().w_full().max_w(px(440.)).mx_auto().flex().flex_col().pt(px(if tall { 18. } else { 2. }));
                if tall {
                    col = col.child(div().h(px(84.)).flex().justify_center().overflow_hidden().child(img(art(self.bunny_now().map_or(0, |k| k.coat), Face::Curious, false)).size(px(104.)))).child(div().h(px(1.)).bg(linear_gradient(90., linear_color_stop(ca(pal.fg, 0.02), 0.), linear_color_stop(ca(pal.fg, 0.24), 1.))));
                }
                let part = |s: &'static str| div().mt(px(14.)).mb(px(6.)).px(px(8.)).text_size(px(12.)).text_color(fg3).child(s);
                // Two to a row, or three where it is wide and low.
                let mut grid = div().mt(px(if tall { 14. } else { 0. })).flex().flex_wrap().gap(px(6.));
                let wide = r.w > 430.0;
                let cell = ((r.w - 32.0).min(440.0) - if wide { 12.0 } else { 6.0 }) / if wide { 3.0 } else { 2.0 } - 0.5;
                let card = |id: &'static str, i: usize, icon: &'static str, name: &'static str, line: &'static str, live: bool| {
                    div()
                        .id((id, i))
                        .w(px(cell))
                        .px(px(11.))
                        .py(px(10.))
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .rounded(px(13.))
                        .border_1()
                        .border_color(ca(pal.fg, 0.07))
                        .aria_label(format!("{name}. {line}"))
                        .when(live, |d| d.bg(ca(pal.fg, 0.03)).cursor_pointer().hover(|d| d.bg(ca(pal.fg, 0.08))))
                        .when(!live, |d| d.opacity(0.5))
                        .child(div().flex().items_center().gap(px(8.)).text_size(px(13.)).text_color(fg).child(glyph(icon, 14., fg2)).child(name))
                        .child(div().text_size(px(12.)).line_height(px(16.)).text_color(fg3).child(line))
                };
                for (i, (t, icon, name, line)) in TOOLS.into_iter().enumerate() {
                    grid = grid.child(card("dock-tool", i, icon, name, line, true).on_click(cx.listener(move |this, _, _, cx| {
                        this.dock_tool(t);
                        cx.notify();
                    })).test_support());
                }
                grid = grid.child(card("dock-later", 0, "smartphone", "Emulator", "Not built yet", false));
                col = col.child(grid).child(part("Or another chat"));
                let mut near: Vec<&ThreadInfo> = match &self.threads {
                    Threads::Ready(v) => v.iter().filter(|t| !t.archived && Some(&t.id) != self.open.as_ref()).collect(),
                    _ => Vec::new(),
                };
                near.sort_by_key(|t| (!t.busy, t.side_of.is_none() || t.side_of != self.side_root, std::cmp::Reverse(t.updated)));
                for (i, t) in near.into_iter().take(5).enumerate() {
                    let id = t.id.clone();
                    col = col.child(
                        div()
                            .id(("dock-near", i))
                            .h(px(34.))
                            .px(px(8.))
                            .flex()
                            .items_center()
                            .gap(px(9.))
                            .rounded(px(10.))
                            .cursor_pointer()
                            .hover(|d| d.bg(ca(pal.fg, 0.05)))
                            .text_size(px(12.5))
                            .aria_label(t.title.clone())
                            .child(img(art(coat(t), Face::Calm, true)).size(px(20.)).flex_none().rounded(px(6.)))
                            .child(div().flex_1().min_w_0().truncate().text_color(fg).child(t.title.clone()))
                            .child(div().flex_none().text_size(px(12.)).text_color(fg3).child(if t.busy { "Working".to_string() } else { super::crew::ago(t.updated, now) }))
                            .on_click(cx.listener(move |this, _, window, cx| this.dock_open(Some(id.clone()), None, window, cx)))
                            .test_support(),
                    );
                }
                col = col.child(part("Or ask a side question below. It knows the last reply, and the open chat keeps going."));
                body = body.child(col);
            }
        }
        // A chat that asks step by step is answered above; the box stays for anything else.
        let foot = d.input.as_ref().map(|(st, _)| {
            let ready = !st.read(cx).value().trim().is_empty();
            let stop = d.id.clone().filter(|_| busy);
            div()
                .flex_none()
                .px(px(10.))
                .pb(px(10.))
                .pt(px(4.))
                .children(d.error.clone().map(|e| div().id("dock-error").px(px(6.)).pb(px(6.)).text_size(px(12.)).text_color(c(pal.bad)).child(e)))
                .child(
                    div()
                        .id("dock-box")
                        .flex()
                        .items_end()
                        .gap(px(8.))
                        .pl(px(3.))
                        .pr(px(6.))
                        .py(px(6.))
                        .rounded(px(17.))
                        .border_1()
                        .border_color(ca(pal.fg, 0.1))
                        .bg(ca(pal.fg, 0.04))
                        .child(div().flex_1().min_w_0().py(px(3.)).text_size(px(13.)).text_color(fg).child(Textarea::new(st).appearance(false)))
                        .child(match stop {
                            Some(id) => super::crew::round("dock-stop", "square", "Stop it", pal).bg(ca(pal.fg, 0.1)).on_click(cx.listener(move |this, _, _, cx| {
                                if let Some((_, ch)) = &this.core {
                                    ch.stop(&id);
                                }
                                this.refresh();
                                cx.notify();
                            })).test_support(),
                            None => {
                                let (paper, ink) = super::pagekit::paper(pal);
                                div()
                                    .id("dock-send")
                                    .size(px(28.))
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    .bg(if ready { paper } else { ca(pal.fg, 0.07) })
                                    .when(ready, |d| d.cursor_pointer())
                                    .aria_label("Send")
                                    .child(glyph("arrow-up", 14., if ready { ink } else { fg3 }))
                                    .on_click(cx.listener(|this, _, window, cx| this.dock_send(window, cx)))
                                    .test_support()
                            }
                        }),
                )
        });
        div().size_full().flex().flex_col().overflow_hidden().child(head).child(body.test_support()).children(foot).into_any_element()
    }

    /// While a chat is dragged: where it can go in the card. Its centre takes the open one's place.
    #[inline(never)]
    pub(super) fn drag_zones(&self, pal: &'static Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let id = self.crew.drag.as_ref().filter(|_| cx.has_active_drag())?;
        let r = self.crew.dock.area.get()?;
        let beside = self.open.is_some() && !self.paged() && self.settings.is_none();
        // The open one is already here.
        if beside && self.open.as_ref() == Some(id) {
            return None;
        }
        let (w, h, g) = (r.w - 20.0, r.h - 20.0, 8.0);
        let (side, low) = ((w * 0.27).round(), (h * 0.32).round());
        let mid = w - 2.0 * (side + g);
        let mut zones = vec![(None, "message-square", if beside { "Open it here instead" } else { "Open it here" }, Rect::new(0., 0., w, h))];
        if beside {
            zones[0].3 = Rect::new(side + g, 0., mid, h - low - g);
            zones.push((Some(Place::Left), "panel-left", "Beside, left", Rect::new(0., 0., side, h)));
            zones.push((Some(Place::Right), "panel-right", "Beside, right", Rect::new(w - side, 0., side, h)));
            zones.push((Some(Place::Bottom), "panel-bottom", "Below", Rect::new(side + g, h - low, mid, low)));
        }
        let mut all = abs(Rect::new(r.x + 10.0, r.y + 10.0, w, h)).id("drag-zones").child(div().absolute().inset(px(-10.)).bg(ca(pal.panel, 0.9)));
        for (i, (at, icon, name, z)) in zones.into_iter().enumerate() {
            all = all.child(
                abs(z)
                    .id(("drag-zone", i))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(8.))
                    .rounded(px(16.))
                    .border_1()
                    .border_dashed()
                    .border_color(ca(pal.fg, 0.2))
                    .bg(ca(pal.fg, 0.025))
                    .text_size(px(13.))
                    .text_color(c(pal.fg2))
                    .aria_label(name)
                    .drag_over::<ChatDrag>(move |d, _, _, _| d.bg(super::thread::mix(pal.panel, pal.fg, 0.13)).border_color(ca(pal.fg, 0.6)).text_color(c(pal.fg)))
                    .child(glyph(icon, 20., c(pal.fg2)))
                    .child(name)
                    .on_drop(cx.listener(move |this, d: &ChatDrag, window, cx| {
                        this.crew.drag = None;
                        match at {
                            Some(at) => this.dock_open(Some(d.id.clone()), Some(at), window, cx),
                            None => {
                                (this.settings, this.section) = (None, 0);
                                this.open_thread(d.id.clone());
                            }
                        }
                        cx.notify();
                    }))
                    .test_support(),
            );
        }
        Some(deferred(all).with_priority(3).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn the_two_chats_share_the_card_and_neither_closes_up() {
        for area in [Rect::new(10., 20., 1100., 800.), Rect::new(0., 0., 420., 260.)] {
            for (at, ..) in PLACES {
                for part in [0.05, 0.4, 0.95] {
                    let (m, d) = cut(area, at, part);
                    let (all, a, b) = if at == Place::Bottom { (area.h, m.h, d.h) } else { (area.w, m.w, d.w) };
                    assert!((a + b + GAP - all).abs() < 0.01, "{at:?} {part}");
                    assert!(a >= 100.0 && b >= 100.0, "{at:?} {part}: {a} {b}");
                }
            }
        }
    }
}
