//! The New thread screen, as the new-look board's frame 1: the machine above a box centred in
//! the card, and in the box the editor, files, effort and Start. Start creates the thread in
//! core, attaches the files, sends the text and opens it. On a connected machine Start sends the
//! text as a task to that machine's harness (`/v1/task`); it does not open a local thread.
//!
//! Sizes are measured from design/legacy-ui/cauldron-new-look.html (2096c8f) at 1200x720.

use super::thread::mix;
use super::*;
use backspace_core::chat::{Route, RouteKind, Scope};
use backspace_core::prefs::MachineCfg;
use backspace_core::remote::{Link, Remote};
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::prelude::FluentBuilder;
use std::path::PathBuf;


#[derive(Default)]
pub(crate) struct Start {
    pub(crate) input: Option<(Entity<TextareaState>, Subscription)>,
    /// Who answers a new thread here: prefs' default route, else Claude Code if installed.
    /// Resolved when core opens; tests set it so nothing reaches a real model.
    pub(crate) route: Option<Route>,
    pub(crate) machines: Vec<MachineCfg>,
    /// 0 is this machine; i is `machines[i - 1]`.
    pub(crate) machine: usize,
    pub(crate) remote: Option<Arc<Remote>>,
    remote_watch: Option<Task<()>>,
    pub(crate) menu: bool,
    /// The + menu (files, commands, connectors, plan) and whether the pointer is over the box and tray.
    pub(crate) plus_menu: bool,
    tray_hover: bool,
    slide: super::motion::Slide,
    pub(crate) files: Vec<PathBuf>,
    /// The folder the new stream works in (`Scope::project`); None is No folder.
    pub(crate) folder: Option<String>,
    pub(crate) folder_menu: bool,
    pub(crate) error: Option<String>,
    /// What a connected machine answered, e.g. "Sent to Studio as T-7".
    pub(crate) note: Option<String>,
    pub(crate) sending: bool,
    /// Familiar on (S1): Start hands the goal to a familiar in the chosen folder instead of
    /// opening a stream.
    pub(crate) familiar: bool,
    /// The New familiar form (captain.rs), and the familiars on disk for the sidebar.
    pub(crate) captain: Option<super::captain::Captain>,
    pub(crate) captains: Vec<backspace_core::agents::Agent>,
    /// Every coding CLI and its logins (`accounts::status_all`), for the route menu and Settings.
    pub(crate) providers: Vec<backspace_core::accounts::CliStatus>,
    pub(crate) providers_loading: bool,
    /// The open route menu, and whose route it sets.
    pub(crate) route_menu: Option<super::subs::PickFor>,
    /// Where the box's bottom and the screen's bottom were last drawn with the picker shut (y,
    /// window px): how far the stacked card can drop before it would leave the window.
    pub(crate) fit: std::rc::Rc<std::cell::Cell<(f32, f32)>>,
    /// The model picker (board Picker A): the CLI its rail shows, the model its detail panel
    /// describes ("cli:model"), its search, and whether the list is grouped by provider.
    pub(crate) pick_cli: Option<String>,
    pub(crate) pick_focus: Option<String>,
    pub(crate) pick_query: String,
    pub(crate) pick_search: Option<(Entity<InputState>, Subscription)>,
    pub(crate) pick_flat: bool,
    /// Picker v2 (Charles, 21 Nov 00:43Z): the list's scroll (the rail jumps to a CLI's section),
    /// how it sorts (0 provider, 1 price, 2 name), the Reasoning and Free filters, and which
    /// model families are dropped down to their versions ("cli:family").
    pub(crate) pick_scroll: ScrollHandle,
    pub(crate) pick_sort: u8,
    pub(crate) pick_reason: bool,
    pub(crate) pick_free: bool,
    pub(crate) pick_open: std::collections::HashSet<String>,
    /// The front card's bounds as last laid out, and whether the pointer was near it on the last
    /// move: the dotted edge follows the pointer only while it is close (`dot_edge`).
    glow: std::rc::Rc<std::cell::Cell<(Option<Bounds<Pixels>>, bool)>>,
    /// The same for an open stream's shell around its chat box.
    pub(crate) reply_glow: std::rc::Rc<std::cell::Cell<(Option<Bounds<Pixels>>, bool)>>,
    /// The open stream's "Looking at" menu is open.
    pub(crate) reply_folder_menu: bool,
    /// Open streams whose folder was picked by hand in the header: no more auto-picking.
    pub(crate) reply_forced: std::collections::HashSet<String>,
    /// The folder was picked by hand (Cauldron workspace included): no more auto-picking it.
    pub(crate) folder_forced: bool,
    /// The dropped card shows the effort slider rather than the model picker.
    pub(crate) effort_open: bool,
    pub(crate) glide: super::effort::Glide,
    pub(crate) effort_track: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    /// The model picker footer's compact slider, its own bounds.
    pub(crate) pick_effort_track: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    /// The drawer under the panel: its height glides both ways on one curve.
    drawer: std::rc::Rc<std::cell::Cell<Drawer>>,
}

/// The drawer's motion: the height it glides to, from where, since when, and what it shows
/// (kept while it folds, so the content goes down with it). 1 picker, 2 effort, 3 unfold tray.
#[derive(Clone, Copy, Default)]
pub(crate) struct Drawer {
    target: f32,
    from: f32,
    at: Option<std::time::Instant>,
    view: u8,
}

/// The drawer's open and fold take the same time (Charles, 9 Dec).
const DRAWER_MS: f32 = 260.0;

/// The model picker's height in the drawer.
const PICK_H: f32 = 300.0;

impl Drawer {
    fn k(&self) -> f32 {
        // Tests click through frames faster than wall time moves: they see where it lands.
        if cfg!(test) {
            return 1.0;
        }
        let dur = DRAWER_MS * super::motion::slow() / 1000.0;
        self.at.map_or(1.0, |at| if dur <= 0.0 { 1.0 } else { (at.elapsed().as_secs_f32() / dur).min(1.0) })
    }
    fn height(&self) -> f32 {
        self.from + (self.target - self.from) * cauldron_chrome::tokens::motion::ease(self.k())
    }
}

/// The route a new thread gets: the default chat model, else Claude Code if it is installed.
pub(super) fn default_route(p: &Prefs) -> Option<Route> {
    p.default_route.clone().or_else(|| backspace_core::harnesses::which("claude").map(|_| Route { kind: RouteKind::Cli, provider: "claude".into(), model: None }))
}

/// The body's inner line: the accent at 70% over the line while the editor has focus.
pub(super) fn body_line(pal: &Palette, focused: bool) -> Hsla {
    if focused {
        mix(pal.line, pal.accent, 0.7)
    } else {
        c(pal.line)
    }
}

pub(super) const PLACEHOLDER: &str = "Describe a task, a bug or an idea…";
/// Plan mode's placeholders: nothing is edited until the plan is approved.
pub(super) const PLAN_PLACEHOLDER: &str = "Describe what to plan. Nothing is edited until you approve the plan.";
pub(super) const REPLY_PLACEHOLDER: &str = "Reply, @ for files, / for commands";
pub(super) const REPLY_PLAN_PLACEHOLDER: &str = "Ask for a plan. Nothing is edited until you approve it.";
/// The shell's width, the new stream's and an open stream's alike (Charles, 9 Dec: 880 was "way
/// too wide").
pub(super) const BOX_W: f32 = 680.0;

pub(super) fn mime(name: &str) -> &'static str {
    match name.rsplit('.').next().map(str::to_ascii_lowercase).as_deref() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("pdf") => "application/pdf",
        Some("txt" | "md" | "rs" | "ts" | "js" | "py" | "json" | "toml" | "csv") => "text/plain",
        _ => "application/octet-stream",
    }
}

/// An attachment's icon and tint by kind (option 1 chips): documents, images, sheets, folders.
fn file_kind(p: &std::path::Path, pal: &'static Palette) -> (&'static str, gpui_kit::Hsla) {
    if p.is_dir() {
        return ("folder", c(pal.warn));
    }
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" => ("image", c(pal.accent)),
        "pdf" | "doc" | "docx" | "md" | "txt" | "rtf" => ("file-text", c(pal.bad)),
        "csv" | "xls" | "xlsx" | "tsv" | "numbers" => ("sheet", c(pal.ok)),
        _ => ("file", c(pal.fg2)),
    }
}

impl Cauldron {
    /// Back to the New thread screen with an empty box.
    pub(super) fn new_thread(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.usage_page = false;
        self.section_page = false;
        self.open = None;
        self.thread = None;
        self.selected = None;
        self.familiar = None;
        self.start.familiar = false;
        self.start.captain = None;
        self.crew.hire = false;
        self.crew.form = None;
        // In the Crew look a new chat finds its own folder, unless its caller names one.
        if self.crew.on {
            self.crew.auto = true;
            self.crew.guess = Default::default();
            self.start.folder = None;
            self.start.folder_forced = false;
        }
        self.coordinator = None;
        self.agents.clear();
        self.idle.clear();
        self.active = 0;
        self.start.error = None;
        self.start.note = None;
        if let Some((st, _)) = &self.start.input {
            st.update(cx, |s, cx| s.set_value("", window, cx));
            let f = st.read(cx).focus_handle(cx);
            window.focus(&f, cx);
        }
        cx.notify();
    }

    pub(super) fn ensure_start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.start.input.is_some() {
            return;
        }
        let st = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 10).submit_on_enter(true).placeholder(PLACEHOLDER));
        let sub = cx.subscribe_in(&st, window, |this, _, ev: &InputEvent, window, cx| match ev {
            InputEvent::PressEnter { shift: false, .. } => this.start_thread(window, cx),
            InputEvent::Focus | InputEvent::Blur => cx.notify(),
            _ => {}
        });
        self.start.input = Some((st, sub));
    }

    /// The folder a new stream works in: the one picked by hand, else the recent folder the ask
    /// names (`auto_folder`). None is a fresh folder in the Cauldron workspace.
    pub(super) fn start_folder(&self, text: &str) -> Option<String> {
        // A connected machine is sent only the text, so nothing is picked for it here.
        // Nor in the Crew look, where the bunny picked is the folder.
        if self.crew.on || self.start.folder_forced || self.start.folder.is_some() || self.start.machine > 0 {
            return self.start.folder.clone();
        }
        auto_folder(text, &Prefs::load().projects)
    }

    /// Why Start cannot run now, if it cannot.
    fn start_blocked(&self) -> Option<String> {
        if self.start.sending {
            return Some("Sending".into());
        }
        if self.start.machine > 0 {
            let name = self.start.machines.get(self.start.machine - 1).map_or("", |m| m.name.as_str());
            return match self.start.remote.as_ref().map(|r| r.link()) {
                Some(Link::Online) => None,
                Some(Link::Offline { error }) => Some(format!("Can't reach {name}: {error}")),
                _ => Some(format!("Connecting to {name}")),
            };
        }
        match (&self.threads, &self.core) {
            (Threads::Error(e), _) => Some(format!("Can't open your threads: {e}")),
            (_, None) => Some("Opening your threads".into()),
            _ if self.start.route.is_none() => Some("Connect a subscription to start a thread.".into()),
            _ => None,
        }
    }

    /// Start: a new thread here (create, attach, send, open), or a task on the chosen machine.
    pub(super) fn start_thread(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A familiar needs a folder, not core's chats or a route: it runs its own harness.
        if self.start.familiar {
            if self.start.sending {
                return;
            }
            let Some((st, _)) = &self.start.input else { return };
            let st = st.clone();
            let text = st.read(cx).value().trim().to_string();
            self.start.note = None;
            let Some(folder) = self.start_folder(&text) else {
                self.start.error = Some("A familiar works in a folder: pick one first.".into());
                cx.notify();
                return;
            };
            if text.is_empty() {
                return;
            }
            self.start.error = None;
            st.update(cx, |s, cx| s.set_value("", window, cx));
            self.start_familiar(text, folder, cx);
            cx.notify();
            return;
        }
        if self.start_blocked().is_some() {
            return;
        }
        let Some((st, _)) = &self.start.input else { return };
        let st = st.clone();
        let text = st.read(cx).value().trim().to_string();
        if text.is_empty() && self.start.files.is_empty() {
            return;
        }
        self.start.error = None;
        self.start.note = None;
        if self.start.machine > 0 {
            let (Some(r), Some(m)) = (self.start.remote.clone(), self.start.machines.get(self.start.machine - 1)) else { return };
            let name = m.name.clone();
            self.start.sending = true;
            cx.spawn_in(window, async move |this: WeakEntity<Self>, cx: &mut AsyncWindowContext| {
                // post_wait blocks its thread; keep it off the window's.
                let res = cx.background_executor().spawn(async move { r.post_wait("/v1/task", serde_json::json!({ "text": text })) }).await;
                let _ = this.update_in(cx, |c, window, cx| {
                    c.start.sending = false;
                    match res {
                        Ok(v) => {
                            let key = v["key"].as_str().unwrap_or("a task").to_string();
                            c.start.note = Some(format!("Sent to {name} as {key}"));
                            st.update(cx, |s, cx| s.set_value("", window, cx));
                        }
                        Err(e) => c.start.error = Some(e.to_string()),
                    }
                    cx.notify();
                });
            })
            .detach();
            cx.notify();
            return;
        }
        let (Some((_, chats)), Some(route)) = (self.core.as_ref(), self.start.route.clone()) else { return };
        let chats = chats.clone();
        // Read every file first, so a bad one leaves no empty thread behind.
        let mut files = Vec::new();
        for p in &self.start.files {
            let name = p.file_name().map_or_else(|| "file".into(), |n| n.to_string_lossy().to_string());
            match std::fs::read(p) {
                Ok(b) => files.push((name, b)),
                Err(e) => {
                    self.start.error = Some(format!("Couldn't read {name}: {e}"));
                    cx.notify();
                    return;
                }
            }
        }
        // The folder picked by hand, else the recent one the ask names; with neither, the stream
        // gets its own project folder in the Cauldron workspace.
        let (scope, made) = if self.crew.on {
            self.crew_scope(&text)
        } else {
            let picked = self.start_folder(&text);
            let made = picked.is_none();
            (Scope { project: picked.or_else(|| Some(Prefs::new_stream_folder(&text).display().to_string())), ..Scope::default() }, made)
        };
        let project = scope.project.clone();
        let t = chats.create_in(route, scope);
        let sent = (|| {
            use base64::Engine;
            let atts = files.iter().map(|(name, b)| chats.attach(&t.id, name, mime(name), &base64::engine::general_purpose::STANDARD.encode(b))).collect::<anyhow::Result<Vec<_>>>()?;
            chats.send(&t.id, &text, atts, None, self.mode_ctx())
        })();
        if let Err(e) = sent {
            let _ = chats.delete(&t.id);
            // The folder made for it, still empty, goes too.
            if made {
                if let Some(p) = &project {
                    let _ = std::fs::remove_dir(p);
                }
            }
            self.start.error = Some(e.to_string());
            self.refresh();
            cx.notify();
            return;
        }
        self.start.files.clear();
        st.update(cx, |s, cx| s.set_value("", window, cx));
        self.open_thread(t.id);
        cx.notify();
    }

    /// Picks the machine Start goes to; a connected one is reached over its harness API.
    pub(super) fn pick_machine(&mut self, i: usize, cx: &mut Context<Self>) {
        self.start.menu = false;
        self.start.machine = i;
        self.start.error = None;
        self.start.note = None;
        self.start.remote = None;
        self.start.remote_watch = None;
        if i == 0 {
            cx.notify();
            return;
        }
        let (Some(m), Some((rt, _))) = (self.start.machines.get(i - 1).cloned(), self.core.as_ref()) else {
            cx.notify();
            return;
        };
        let (tx, rx) = async_channel::bounded(1);
        self.start.remote = Some(Remote::connect(m.name, m.url, m.token, rt.handle().clone(), tx));
        // Tests render explicitly: a wake from the tokio thread would trip the test scheduler.
        if cfg!(test) {
            return;
        }
        self.start.remote_watch = Some(cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            while rx.recv().await.is_ok() {
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        }));
        cx.notify();
    }

    fn pick_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: true, prompt: Some("Attach".into()) });
        cx.spawn_in(window, async move |this: WeakEntity<Self>, cx: &mut AsyncWindowContext| {
            if let Ok(Ok(Some(ps))) = paths.await {
                let _ = this.update(cx, |c, cx| {
                    c.start.files.extend(ps);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Asks for a folder, remembers it in the recent list and starts the stream there.
    pub(super) fn pick_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some("Work in this folder".into()) });
        cx.spawn_in(window, async move |this: WeakEntity<Self>, cx: &mut AsyncWindowContext| {
            if let Ok(Ok(Some(ps))) = paths.await {
                if let Some(p) = ps.into_iter().next() {
                    let dir = p.display().to_string();
                    let _ = this.update(cx, |c, cx| {
                        let mut prefs = Prefs::load();
                        prefs.touch_project(&dir);
                        prefs.save();
                        c.start.folder = Some(dir);
                        c.start.folder_forced = true;
                        c.start.folder_menu = false;
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    pub(super) fn new_thread_view(&self, pal: &'static Palette, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let (fg, fg2, fg3) = (c(pal.fg), c(pal.fg2), c(pal.fg3));
        let blocked = self.start_blocked();
        let input = self.start.input.as_ref().expect("made in render").0.clone();
        let focused = input.read(cx).focus_handle(cx).is_focused(window);

        // A dropdown-looking control as on the board (`.dd`): 26px, radius 6, the label, then a chevron.
        let dd = |id: &'static str| {
            div()
                .id(id)
                .h(px(26.))
                .flex()
                .items_center()
                .gap(px(4.))
                .px(px(8.))
                .rounded(px(radius::TAG))
                .text_size(px(12.))
                .text_color(fg2)
                .cursor_pointer()
                .hover(|d| d.bg(c(pal.hover)).text_color(fg))
        };
        let effort = Prefs::load().cli_effort;
        let effort_label = match effort.as_deref() {
            None => "Effort: Auto".to_string(),
            Some(e) => {
                let mut ch = e.chars();
                ch.next().map_or_else(|| "Effort: Auto".into(), |f| format!("Effort: {}{}", f.to_uppercase(), ch.as_str()))
            }
        };
        let ready = blocked.is_none() && !input.read(cx).value().trim().is_empty();
        let start_btn = div()
            .id("start")
            .shadow(super::lift(super::Lift::Button, pal))
            .size(px(28.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(radius::CONTROL))
            .when(ready, |d| d.primary_face(pal))
            .when(!ready, |d| d.button_face(pal))
            .when(ready && self.crew.on, super::crew::send_face)
            .pressed()
            .aria_label("Start")
            .when_some(blocked.clone(), |d, why| d.aria_description(why).opacity(0.45))
            .when(blocked.is_none(), |d| d.cursor_pointer())
            .child(glyph("arrow-up", 14., if ready { c(Rgb::hex(0x111111)) } else { fg2 }))
            .on_click(cx.listener(|this, _, window, cx| this.start_thread(window, cx)))
            .test_support();
        // Empty box: a voice button where Send was. With text: voice sits left of Send.
        let has_text = !input.read(cx).value().trim().is_empty();
        let voice = div()
            .id("nt-voice")
            .shadow(super::lift(super::Lift::Button, pal))
            .size(px(28.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(radius::CONTROL))
            .cursor_pointer()
            .bg(if has_text { ca(pal.fg, 0.08) } else { c(pal.accent) })
            .when(self.crew.on, |d| if has_text { d.rounded_full() } else { super::crew::send_face(d) })
            .hover(|d| d.opacity(0.85))
            .aria_label("Voice")
            .aria_description("Dictate the task")
            .child(glyph("mic", 15., if has_text { fg2 } else { c(pal.on_accent) }))
            .on_click(cx.listener(|this, _, _, cx| {
                this.start.error = None;
                this.start.note = Some("Voice input is not connected in this build yet.".into());
                cx.notify();
            }))
            .test_support();
        // The card (Charles, 9 Dec, after a reference shot): a header with the mode's status and
        // where it runs, the editor in large type, then one bar with +, the mode, the model and
        // effort, and on the right Ask first, voice and Send.
        let effort_dd = dd("nt-effort")
            .relative()
            .h(px(28.))
            .px(px(4.))
            .text_size(px(13.))
            .text_color(fg3)
            .aria_label(effort_label.clone())
            .aria_expanded(self.start.route_menu == Some(super::subs::PickFor::New) && self.start.effort_open)
            .map(|d| {
                let word = effort_label.trim_start_matches("Effort: ");
                if self.crew.on { d.pr(px(9.)).font_family(super::crew::PIXEL).text_size(px(12.)).child(word.to_uppercase()) } else { d.child(word.to_string()).child(glyph("chevron-down", 13., fg3)) }
            })
            // The chip drops the card out with the effort slider in it (Charles, 9 Dec); from the
            // model picker it switches the card over, and on the slider it folds it.
            .on_click(cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                let open = this.start.route_menu == Some(super::subs::PickFor::New);
                if open && this.start.effort_open {
                    this.start.route_menu = None;
                } else {
                    this.start.route_menu = Some(super::subs::PickFor::New);
                    this.start.effort_open = true;
                }
                cx.notify();
            }))
            .test_support();
        let narrow = self.crew.on && self.thread_box.get().0 < 520.0;
        let add_menu = |d: gpui::Stateful<Div>, cx: &mut Context<Self>| {
            d.aria_label("Add")
                .aria_expanded(self.start.plus_menu)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.start.plus_menu = !this.start.plus_menu;
                    this.start.menu = false;
                    this.start.folder_menu = false;
                    cx.notify();
                }))
                .when(self.start.plus_menu, |d| d.child(deferred(div().absolute().top(px(32.)).left_0().child(self.plus_menu(pal, cx))).with_priority(2)))
        };
        let tools = if self.crew.on {
            let add = add_menu(super::crew::add_face(div().id("add-file").relative()), cx).test_support().into_any_element();
            let action = if has_text { start_btn.into_any_element() } else { voice.into_any_element() };
            div().id("nt-bar").child(self.crew_new_row(add, effort_dd.into_any_element(), action, narrow, pal, cx)).test_support()
        } else {
            div()
            .id("nt-bar")
            .flex()
            .items_center()
            .gap(px(6.))
            .child(add_menu(dd("add-file").relative().w(px(28.)).h(px(28.)).justify_center().px_0().child(glyph("plus", 17., fg2)), cx).test_support())
            .child(self.mode_pill("nt-mode", pal, cx))
            .child(div().flex().items_center().min_w_0().flex_shrink(1.).child(self.route_chip("nt-model", super::subs::PickFor::New, self.start.route.as_ref(), pal, cx)).child(effort_dd))
            .child(div().flex_1())
            .child(self.trust_chip("nt-trust", pal, cx))
            .child(voice)
            .when(has_text, |d| d.child(start_btn))
            .test_support()
        };

        // The shell's header (Tuff UI's ShellHeader): a grid mark and "Looking at" the workspace.
        // With nothing picked by hand it follows the ask (`auto_folder`); a click forces one.
        let typed = input.read(cx).value().to_string();
        let shown = self.start_folder(&typed);
        let auto = !self.start.folder_forced && self.start.folder.is_none();
        let folder_name = shown.as_deref().map_or_else(|| "Cauldron workspace".to_string(), |p| p.rsplit(['/', '\\']).find(|s| !s.is_empty()).unwrap_or(p).to_string());
        let folder_name = match (self.crew.on && self.crew.auto, shown.is_some()) {
            (true, false) => "Auto folder".to_string(),
            (true, true) => format!("{folder_name} \u{b7} auto"),
            _ => folder_name,
        };
        let folder = div()
            .id("nt-folder")
            .relative()
            .h(px(26.))
            .min_w_0()
            .flex_shrink(1.)
            .flex()
            .items_center()
            .gap(px(5.))
            .px(px(6.))
            .ml(px(-6.))
            .rounded(px(radius::CONTROL))
            .text_size(px(13.))
            .cursor_pointer()
            .hover(|d| d.bg(c(pal.hover)))
            .aria_label(folder_name.clone())
            .aria_description(if auto { "Picked from what you type; click to choose" } else { "Chosen by hand" })
            .aria_expanded(self.start.folder_menu)
            .map(|d| if self.crew.on { d.h(px(24.)).ml_0().px(px(8.)).text_size(px(12.)).child(glyph("folder", 13., fg3)) } else { d.child(div().flex_none().text_color(fg3).child("Looking at")) })
            .child(div().min_w_0().truncate().text_color(if self.crew.on { fg2 } else { fg }).child(folder_name))
            .child(glyph("chevron-down", 12., fg3))
            .on_click(cx.listener(|this, _, _, cx| {
                this.start.folder_menu = !this.start.folder_menu;
                this.start.menu = false;
                this.start.plus_menu = false;
                cx.notify();
            }))
            .when(self.start.folder_menu, |d| d.child(deferred(div().absolute().top(px(30.)).left_0().child(self.folder_menu(None, pal, cx))).with_priority(2)))
            .test_support();
        // In the Crew look where it runs is a line under the box, not a header; a new project's folder
        // is asked in the box itself.
        let mut folder = Some(folder);
        let place = self.crew.on.then(|| {
            div()
                .id("crew-place")
                .mt(px(9.))
                .mx(px(4.))
                .flex()
                .items_center()
                // Your picture is under it: it stands on a strip of the card.
                .when(self.stream_bg.is_some(), |d| d.py(px(2.)).px(px(4.)).rounded_full().bg(ca(pal.panel, 0.75)))
                .child(self.machine_chip(pal, cx))
                .children(folder.take().filter(|_| !self.crew_hiring()))
                .child(div().flex_1())
                .when(!narrow, |d| d.child(div().flex_none().pr(px(8.)).text_size(px(12.)).text_color(ca(pal.fg3, 0.75)).child("Enter sends \u{b7} Shift Enter for a new line")))
                .test_support()
        });
        let head = div()
            .id("nt-head")
            .h(px(38.))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.))
            .pl(px(12.))
            .pr(px(4.))
            .child(grid_mark(fg2))
            .children(folder)
            .when(auto && shown.is_some(), |d| d.child(div().flex_none().text_size(px(11.)).text_color(fg3).child("auto")))
            .child(div().flex_1())
            .child(self.machine_chip(pal, cx))
            .test_support();

        // The panel set into the shell (Tuff UI's Panel): the editor in large type, then the bar.
        let panel_edge = if focused { body_line(pal, true) } else if self.plan { c(pal.accent) } else { gpui::transparent_black() };
        let words = |d: gpui::Stateful<Div>| {
            let input = input.clone();
            // The editor is one line until it grows: a click on the empty panel under it still puts
            // the caret in it.
            d.id("nt-input").flex_1().text_color(c(pal.fg)).cursor_text().on_click(move |_, window, cx| {
                let f = input.read(cx).focus_handle(cx);
                window.focus(&f, cx);
            })
        };
        let signed_out = if self.crew.on { self.signed_out(pal, cx) } else { None };
        let nt_box = if self.crew.on {
            div()
                .id("nt-box")
                .flex()
                .flex_col()
                .min_h(px(112.))
                .px(px(14.))
                .pt(px(13.))
                .pb(px(12.))
                .children(self.crew_folders(pal, cx))
                // The editor pads itself by 10px; pulled back, its words line up with the controls.
                .child(words(div().id("nt-input")).mx(px(-10.)).mt(px(-6.)).child(Textarea::new(&input).appearance(false).text_size(px(15.)).line_height(px(23.))).test_support())
                .child(tools)
                .test_support()
        } else {
            div()
            .id("nt-box")
            .flex()
            .flex_col()
            .min_h(px(150.))
            .rounded(px(PANEL_R))
            .border_1()
            .border_color(panel_edge)
            .bg(super::well_fill(self.painting, pal, super::backdrop::GLASS_COMPOSER))
            .shadow(super::lift(super::Lift::Well, pal))
            .child(
                words(div().id("nt-input"))
                    .pt(px(10.))
                    .px(px(4.))
                    .child(Textarea::new(&input).appearance(false).text_size(px(17.)).line_height(px(26.)))
                    .test_support(),
            )
            .child(div().pl(px(8.)).pr(px(8.)).pb(px(8.)).pt(px(4.)).child(tools))
            .test_support()
        };
        // What the box says under it: why Start waits, a refusal, or a machine's answer.
        let line = |id: &'static str, text: String, col: Hsla| div().id(id).mt(px(10.)).px(px(6.)).text_size(px(12.)).line_height(px(17.)).text_color(col).aria_label(text.clone()).child(text).test_support();
        // The bunny, plain, above the box in place of a question (Charles, 10 Dec); the
        // question stays as what it says to a screen reader. Chat or Canvas is the stream
        // header's switch once the stream runs.
        let crew = self.crew.on;
        let vh = f32::from(window.viewport_size().height);
        // The column's width: the card's, which the last frame measured (`fit` keeps only heights).
        let col_w = BOX_W.min(self.thread_box.get().0 - 48.0).max(260.0);
        let heading_text = if self.start.familiar { "What should a mission take on?" } else { "What should Cauldron work on?" };
        let heading = div()
            .id("nt-heading")
            .pb(px(20.))
            .flex()
            .justify_center()
            .aria_label(heading_text)
            // Quiet, not white (Charles, 10 Dec: "lighter, it's glaring").
            .map(|d| if self.crew.on { d.pb(px(0.)).child(self.crew_lineup(col_w, vh, has_text, pal, cx)) } else { d.child(self.plain_mark(64., pal.fg).opacity(0.22)) })
            .test_support();
        let tray_open = self.start.route_menu == Some(super::subs::PickFor::New);
        let stacked = super::subs::tray_stacked();
        // The shell (Tuff UI's Shell, Charles 9 Dec): the house button's face and lift on the
        // outer frame, so it stands up like a control; the header and the panel sit inside it.
        let glass = |d: gpui::Stateful<Div>| d.button_face(pal).shadow(super::lift(super::Lift::Button, pal)).rounded(px(CARD_R)).px(px(6.)).pb(px(6.));
        let glow = self.start.glow.clone();
        // The dotted edge that follows the pointer, drawn over the card; it records the card's
        // bounds so the screen's mouse-move only repaints while the pointer is near it.
        let dots = move || {
            let g = glow.clone();
            let ink = pal.fg;
            canvas(move |b, _, _| {
                g.set((Some(b), g.get().1));
                b
            }, move |b, _, window, _| dot_edge(window, b, window.mouse_position(), ink))
            .absolute()
            .inset_0()
        };
        let nt_stack = div().id("nt-stack").flex().relative().on_hover(cx.listener(|this, h: &bool, _, cx| {
            if this.start.tray_hover != *h {
                this.start.tray_hover = *h;
                cx.notify();
            }
        }))
        // A click anywhere outside the box folds the tray (the chip is inside, so it toggles it).
        .when_live(tray_open, |d| {
            d.on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.start.route_menu = None;
                cx.notify();
            }))
        });
        let effort_view = tray_open && self.start.effort_open;
        let view = if !tray_open { 0 } else if effort_view { 2 } else if stacked { 1 } else { 3 };
        let card_h = match view {
            2 => super::effort::EFFORT_H,
            3 => super::subs::TRAY_OPEN_H,
            _ => PICK_H,
        };
        // The picker and the slider open inside the shell (Charles, 9 Dec: "expand the surface,
        // not a second card"): a drawer under the panel grows the shell downward and folds back
        // up on the same curve and time. Switching views only glides to the new height.
        let mut m = self.start.drawer.get();
        let want = if tray_open { card_h } else { 0.0 };
        if want != m.target {
            m.from = m.height();
            m.target = want;
            m.at = Some(std::time::Instant::now());
        }
        if tray_open {
            m.view = view;
        }
        self.start.drawer.set(m);
        let h = m.height();
        let moving = m.k() < 1.0;
        let drawer = (h > 0.5).then(|| {
            let route = self.start.route.clone();
            let body = match m.view {
                2 => self.effort_panel(pal, cx),
                3 => self.route_tray(pal, cx),
                // The stream's picker (Charles, 9 Dec: "use the model picker we have designed"):
                // tabs of CLIs, search, the list by CLI with families, Reasoning and Access.
                _ => self.picker_body(super::subs::PickFor::New, route.as_ref(), true, pal, cx).into_any_element(),
            };
            let target_h = match m.view {
                2 => super::effort::EFFORT_H,
                3 => super::subs::TRAY_OPEN_H,
                _ => PICK_H,
            };
            div()
                .id("nt-card")
                .h(px(h))
                .flex_none()
                .overflow_hidden()
                .text_size(px(12.5))
                // The content keeps its full height and is uncovered as the drawer grows.
                .child(div().h(px(target_h)).flex().flex_col().child(body))
                .test_support()
                .into_any_element()
        });
        let fit = self.start.fit.clone();
        // The Crew's box is the one its chats have, standing free: one flat card with a line round it.
        let front = if crew {
            div().id("nt-front").relative().flex().flex_col().rounded(px(15.)).bg(c(if pal.panel.0 < 0x80 { pal.card } else { pal.panel })).border_1().border_color(if self.plan { c(pal.accent) } else { ca(pal.fg, if focused { 0.15 } else { 0.09 }) })
        } else {
            glass(div().id("nt-front").relative().flex().flex_col()).child(dots()).child(head)
        };
        let front = front
            .children(signed_out)
            .when_some(self.files_tray(pal, cx), |d, t| d.child(t))
            .child(nt_box)
            .children(drawer)
            .when(h <= 0.5, |d| d.child(canvas(move |b, _, _| fit.set((f32::from(b.bottom()), fit.get().1)), |_, _, _, _| {}).absolute().inset_0()))
            .when(moving, |d| d.child(canvas(|_, _, _| {}, |_, _, window, _| window.request_animation_frame()).absolute().size_0()))
            .test_support();
        // The drawer opens downward: the stack gives back its growth as a negative margin, so the
        // centred box stays where it was (Charles, 23 Nov: "don't move, expand downward"); in a
        // short window the box rises only as far as the shell needs to stay in view.
        let (box_bottom, screen_bottom) = self.start.fit.get();
        let over = if screen_bottom > 0.0 { (box_bottom + h + 8.0 - screen_bottom).max(0.0) } else { 0.0 };
        // The column is centred, so growing it by 2px lifts the box by 1.
        let give = (h - 2.0 * over).max(0.0);
        let nt_stack = nt_stack.flex_col().child(front).mb(px(-give)).test_support().into_any_element();
        let mut wrap = div().w_full().max_w(px(BOX_W)).flex().flex_col().child(heading).child(nt_stack);
        let mut under = div().flex().flex_col().when(tray_open, |d| d.invisible()).children(place);
        if let Some(e) = &self.start.error {
            under = under.child(line("start-error", e.clone(), c(pal.bad)));
        } else if let Some(n) = &self.start.note {
            under = under.child(line("start-note", n.clone(), c(pal.ok)));
        } else if self.start.familiar {
            // S1: say plainly what a familiar does on this machine before it does it.
            // The probe runs once per process and is cached.
            let backend = backspace_core::sandbox::Backend::probe();
            let warn = if shown.is_none() {
                "A familiar works in a folder: pick one below.".to_string()
            } else if backend.isolates() {
                format!("A familiar's agents and Verify run in the {} sandbox: they write only to their worktree. It never merges.", backend.label())
            } else {
                "No sandbox runs on this machine: a familiar's agents and the plan's test commands would run in this folder unconfined. It never merges.".to_string()
            };
            under = under.child(line("start-familiar-warn", warn, c(pal.warn)));
        } else if let Some(why) = blocked.filter(|w| w != "Sending") {
            let bad = why.starts_with("Can't");
            under = under.child(line("start-why", why, if bad { c(pal.bad) } else { fg3 }));
        }
        // The board's usage badges under the box; nothing while core has no usage.
        if let Some(b) = self.usage_badges(pal).filter(|_| !crew) {
            under = under.child(b.px(px(2.)));
        }
        wrap = wrap.child(under);

        let screen = div()
            .id("new-thread-screen")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .px(px(24.))
            .pb(px(40.))
            // Repaint the dotted edge while the pointer is near the card, and once as it leaves.
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                let (b, was) = this.start.glow.get();
                let near = b.is_some_and(|b| near_card(b, e.position));
                if near || was {
                    this.start.glow.set((b, near));
                    cx.notify();
                }
            }))
            .child(wrap)
            .when(!tray_open, |d| {
                let fit = self.start.fit.clone();
                d.child(canvas(move |b, _, _| fit.set((fit.get().0, f32::from(b.bottom()))), |_, _, _, _| {}).absolute().inset_0())
            })
            .test_support();
        screen.into_any_element()
    }

    /// The mode pill (Ask / Plan / Act) with its menu, on the new stream's card and on an open
    /// stream's box alike: it sets the same `ask` / `plan`.
    pub(super) fn mode_pill(&self, id: &'static str, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let (fg, fg2, fg3) = (c(pal.fg), c(pal.fg2), c(pal.fg3));
        let mode = if self.plan { 1 } else if self.ask { 0 } else { 2 };
        div()
            .id(id)
            .relative()
            .h(px(28.))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .pl(px(9.))
            .pr(px(7.))
            .rounded(px(radius::CONTROL + 2.))
            .border_1()
            .border_color(c(pal.line_strong))
            .bg(ca(pal.fg, 0.04))
            .text_size(px(13.))
            .text_color(fg)
            .cursor_pointer()
            .hover(|d| d.bg(ca(pal.fg, 0.08)))
            .aria_label(MODES[mode].0)
            .aria_description(MODES[mode].1)
            .aria_expanded(self.chip_menu == Some(id))
            .child(glyph(MODES[mode].2, 14., fg2))
            .child(MODES[mode].0)
            .child(glyph("chevron-down", 13., fg3))
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.start.plus_menu = false;
                this.start.folder_menu = false;
                this.start.menu = false;
                this.toggle_chip_menu(id, cx);
            }))
            .when(self.chip_menu == Some(id), |d| d.child(deferred(div().absolute().bottom(px(34.)).left_0().child(self.mode_menu(mode, pal, cx))).with_priority(3)))
            .test_support()
            .into_any_element()
    }

    /// The trust chip (the board's "Ask first"): what the coding CLIs may do without asking.
    /// A click steps to the next of the three and saves it.
    #[inline(never)]
    pub(super) fn trust_chip(&self, id: &'static str, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let label = super::thread::trust_label(&Prefs::load());
        div()
            .id(id)
            .relative()
            .h(px(24.))
            .flex()
            .items_center()
            .gap(px(5.))
            .px(px(8.))
            .rounded(px(radius::CONTROL))
            .text_size(px(12.))
            .text_color(c(pal.fg2))
            .cursor_pointer()
            .hover(|d| d.bg(c(pal.hover)))
            .aria_label(label)
            .child(glyph("shield", 13., c(pal.fg3)))
            .child(label)
            .child(glyph("chevron-down", 12., c(pal.fg3)))
            .aria_expanded(self.chip_menu == Some(id))
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_chip_menu(id, cx)))
            .children(self.chip_menu_el(id, pal, cx))
            .test_support()
            .into_any_element()
    }

    /// Plan mode on or off, with both editors' placeholders saying what it means.
    pub(super) fn set_plan(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.plan = on;
        if let Some((st, _)) = &self.start.input {
            st.update(cx, |s, cx| s.set_placeholder(if on { PLAN_PLACEHOLDER } else { PLACEHOLDER }, window, cx));
        }
        if let Some((st, _)) = &self.composer {
            st.update(cx, |s, cx| s.set_placeholder(if on { REPLY_PLAN_PLACEHOLDER } else { REPLY_PLACEHOLDER }, window, cx));
        }
        cx.notify();
    }

    /// The folder menu: No folder, then the recent project folders from prefs.
    /// `stream`: the open stream's header uses the same menu, and a pick points that stream at
    /// the folder (`set_project`) instead of the new stream's card.
    pub(super) fn folder_menu(&self, stream: Option<(String, Option<String>)>, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let (fg, fg2, fg3) = (c(pal.fg), c(pal.fg2), c(pal.fg3));
        let mut menu = div()
            .id("folder-menu")
            .w(px(240.))
            .p(px(4.))
            .rounded(px(radius::PANEL))
            .bg(c(pal.raised))
            .border_1()
            .border_color(c(pal.line))
            .shadow(vec![drop(tokens::shadow::MENU)])
            .text_size(px(12.5))
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.start.folder_menu = false;
                this.start.reply_folder_menu = false;
                cx.notify();
            }));
        let items = std::iter::once(None).chain(Prefs::load().projects.into_iter().map(Some));
        for (i, p) in items.enumerate() {
            let on = stream.as_ref().map_or(self.start.folder == p, |(_, now)| *now == p);
            let sid = stream.as_ref().map(|(id, _)| id.clone());
            let name = p.as_deref().map_or_else(|| "Cauldron workspace".to_string(), |p| p.rsplit(['/', '\\']).find(|s| !s.is_empty()).unwrap_or(p).to_string());
            menu = menu.child(
                div()
                    .id(("folder-item", i))
                    .h(px(30.))
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .px(px(9.))
                    .rounded(px(radius::CONTROL))
                    .cursor_pointer()
                    .text_color(if on { fg } else { fg2 })
                    .when(on, |d| d.bg(c(pal.hover)))
                    .hover(|d| d.bg(c(pal.hover)))
                    .aria_label(name.clone())
                    .aria_selected(on)
                    .child(glyph(if p.is_some() { "folder" } else { "x" }, 13., fg3))
                    .child(div().flex_1().min_w_0().truncate().child(name))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.start.folder_menu = false;
                        this.start.reply_folder_menu = false;
                        match &sid {
                            Some(id) => {
                                this.start.reply_forced.insert(id.clone());
                                this.point_stream_at(id, p.clone());
                            }
                            None => {
                                this.start.folder = p.clone();
                                this.start.folder_forced = true;
                            }
                        }
                        cx.notify();
                    }))
                    .test_support(),
            );
        }
        let stream_menu = stream.is_some();
        menu = menu.child(div().h(px(1.)).my(px(4.)).bg(c(pal.line))).child(
            div()
                .id("folder-choose")
                .h(px(30.))
                .flex()
                .items_center()
                .gap(px(9.))
                .px(px(9.))
                .rounded(px(radius::CONTROL))
                .cursor_pointer()
                .text_color(fg2)
                .hover(|d| d.bg(c(pal.hover)))
                .aria_label("Choose folder")
                .child(glyph("plus", 13., fg3))
                .child("Choose folder…")
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    if stream_menu {
                        this.start.reply_folder_menu = false;
                        this.pick_stream_folder(window, cx);
                    } else {
                        this.pick_folder(window, cx);
                    }
                }))
                .test_support(),
        );
        menu.test_support().into_any_element()
    }

    /// Where it runs, in the box's first line: this machine or a connected one.
    fn machine_chip(&self, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let (fg2, fg3) = (c(pal.fg2), c(pal.fg3));
        let name = if self.start.machine == 0 { "This machine".to_string() } else { self.start.machines.get(self.start.machine - 1).map_or_else(|| "This machine".into(), |m| m.name.clone()) };
        div()
            .id("machine")
            .relative()
            .h(px(24.))
            .flex()
            .items_center()
            .gap(px(5.))
            .px(px(8.))
            .rounded(px(radius::TAG))
            .text_size(px(12.))
            .text_color(fg2)
            .cursor_pointer()
            .hover(|d| d.bg(c(pal.hover)))
            .aria_label(name.clone())
            .aria_expanded(self.start.menu)
            .child(glyph(if self.start.machine == 0 { "laptop" } else { "monitor" }, 13., fg3))
            .child(name)
            .child(glyph("chevron-down", 12., fg3))
            .on_click(cx.listener(|this, _, _, cx| {
                this.start.menu = !this.start.menu;
                this.start.folder_menu = false;
                this.start.plus_menu = false;
                this.start.slide.reset();
                cx.notify();
            }))
            .when(self.start.menu, |d| d.child(deferred(div().absolute().top(px(28.)).right_0().child(self.machine_menu(pal, cx))).with_priority(2)))
            .test_support()
            .into_any_element()
    }

    /// The + menu: add files, commands, connectors, and Plan.
    fn plus_menu(&self, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let (fg, fg2, fg3) = (c(pal.fg), c(pal.fg2), c(pal.fg3));
        let mut menu = div()
            .id("plus-menu")
            .w(px(230.))
            .p(px(4.))
            .rounded(px(radius::PANEL))
            .bg(c(pal.raised))
            .border_1()
            .border_color(c(pal.line))
            .shadow(vec![drop(tokens::shadow::MENU)])
            .text_size(px(12.5))
            .occlude()
            .aria_label("Add")
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.start.plus_menu = false;
                cx.notify();
            }));
        let item = |id: &'static str, icon: &'static str, label: &'static str, on: bool, live: bool| {
            div()
                .id(id)
                .h(px(30.))
                .flex()
                .items_center()
                .gap(px(9.))
                .px(px(9.))
                .rounded(px(radius::CONTROL))
                .text_color(if on { fg } else if live { fg2 } else { fg3 })
                .when(live, |d| d.cursor_pointer().hover(|d| d.bg(c(pal.hover))))
                .when(on, |d| d.bg(c(pal.hover)))
                .aria_label(label)
                .aria_selected(on)
                .when(!live, |d| d.aria_description("Not available yet"))
                .child(glyph(icon, 13., fg3))
                .child(div().flex_1().child(label))
                .when(!live, |d| d.child(div().text_size(px(11.)).text_color(fg3).child("Soon")))
                .test_support()
        };
        menu = menu
            .child(item("plus-files", "paperclip", "Add files", false, true).on_click(cx.listener(|this, _, window, cx| {
                cx.stop_propagation();
                this.start.plus_menu = false;
                this.pick_files(window, cx);
            })))
            .child(item("plus-commands", "terminal", "Commands", false, false))
            .child(item("plus-connectors", "plug", "Connectors", false, false))
            .child(item("plus-plan", "clipboard-list", "Plan", self.plan, true).on_click(cx.listener(|this, _, window, cx| {
                cx.stop_propagation();
                this.start.plus_menu = false;
                this.ask = false;
                this.set_plan(!this.plan, window, cx);
            })));
        menu.test_support().into_any_element()
    }

    fn machine_menu(&self, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let (fg, fg2, fg3) = (c(pal.fg), c(pal.fg2), c(pal.fg3));
        let mut menu = div()
            .id("machine-menu")
            .w(px(230.))
            .p(px(4.))
            .rounded(px(radius::CONTROL))
            .bg(c(pal.raised))
            .border_1()
            .border_color(c(pal.line))
            .shadow(vec![drop(tokens::shadow::MENU)])
            .relative()
            .text_size(px(12.))
            .aria_label("Machine")
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.start.menu = false;
                cx.notify();
            }))
            .test_support()
            .child(self.start.slide.measure(None))
            .children(self.start.slide.highlight(c(pal.inset), radius::INNER));
        let os = if cfg!(target_os = "macos") { "macOS" } else if cfg!(windows) { "Windows" } else { "Linux" };
        let names = std::iter::once(("This machine".to_string(), os.to_string())).chain(self.start.machines.iter().map(|m| (m.name.clone(), m.url.clone())));
        for (i, (n, key)) in names.enumerate() {
            let on = i == self.start.machine;
            menu = menu.child(
                div()
                    .id(("machine-item", i))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(8.))
                    .py(px(6.))
                    .relative()
                    .rounded(px(radius::INNER))
                    .cursor_pointer()
                    .text_color(if on { fg } else { fg2 })
                    .when(on, |d| d.bg(c(pal.inset)))
                    .child(self.start.slide.measure(Some(i)))
                    .on_hover(cx.listener(move |this, h: &bool, _, cx| {
                        if this.start.slide.hover(i, *h) {
                            cx.notify();
                        }
                    }))
                    .aria_label(n.clone())
                    .aria_selected(on)
                    .child(glyph(if i == 0 { "laptop" } else { "monitor" }, 13., fg3))
                    .child(div().flex_1().min_w_0().truncate().child(n))
                    .child(div().flex_none().text_size(px(11.)).font_family(MONO).text_color(c(pal.fg4)).child(key))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.pick_machine(i, cx)
                    }))
                    .test_support()
                    .with_animation(("in", i), super::motion::staggered(i), |d, t| d.opacity(t)),
            );
        }
        let n = self.start.machines.len() + 1;
        // ponytail: core has no cloud sandbox yet; the row is there, marked, and does nothing.
        menu = menu.child(
            div()
                .id("machine-cloud")
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(8.))
                .py(px(6.))
                .opacity(0.5)
                .text_color(fg2)
                .aria_label("Cloud sandbox")
                .aria_description("Not available yet")
                .child(glyph("cloud", 13., fg3))
                .child(div().flex_1().child("Cloud sandbox"))
                .child(div().text_size(px(11.)).text_color(c(pal.fg4)).child("not yet"))
                .test_support()
                .with_animation("in-cloud", super::motion::staggered(n), |d, t| d.opacity(t)),
        );
        menu = menu.child(div().mx(px(2.)).my(px(4.)).h(px(1.)).bg(c(pal.line)));
        menu = menu.child(
            div()
                .id("machine-add")
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(8.))
                .py(px(6.))
                .rounded(px(radius::CONTROL))
                .cursor_pointer()
                .hover(|d| d.bg(c(pal.hover)))
                .text_color(fg2)
                .aria_label("Add a machine")
                .child(glyph("plus", 13., fg3))
                .child("Add a machine")
                // Machines live in Settings (page 3).
                .on_click(cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.start.menu = false;
                    this.settings = Some(4);
                    this.sidebar_open = true;
                    cx.notify();
                }))
                .test_support()
                .with_animation("in-add", super::motion::staggered(n + 1), |d, t| d.opacity(t)),
        );
        super::motion::pop_in(div(), menu, "menu-in", 0.).into_any_element()
    }
}

/// The recent folder an ask is about (Charles, 9 Dec: "it auto finds the right workspace, but
/// you can click and force one"): the one whose name's words (split on - _ . and space, 3+
/// letters) appear most in the ask, the more recent on a tie. None when no name is mentioned.
pub(super) fn auto_folder(ask: &str, recent: &[String]) -> Option<String> {
    let words = |s: &str| s.to_lowercase().split(|ch: char| !ch.is_alphanumeric()).filter(|w| w.len() >= 3).map(str::to_string).collect::<Vec<_>>();
    let said = words(ask);
    if said.is_empty() {
        return None;
    }
    let mut best: Option<(usize, &String)> = None;
    for p in recent {
        let name = p.rsplit(['/', '\\']).find(|s| !s.is_empty()).unwrap_or(p);
        let hits = words(name).iter().filter(|w| said.contains(w)).count();
        if hits > 0 && best.is_none_or(|(b, _)| hits > b) {
            best = Some((hits, p));
        }
    }
    best.map(|(_, p)| p.clone())
}

/// The new-stream card's corner radius (the reference card is rounder than the shell's 10).
pub(super) const CARD_R: f32 = 22.0;

/// The panel's radius inside the shell (Tuff: rounded-2xl in a 22px shell with 6px padding).
pub(super) const PANEL_R: f32 = 16.0;

/// The card's mode, as the pill and its menu name them: label, what it means, icon. The order
/// matches `self.ask` / `self.plan`: 0 Ask, 1 Plan, 2 Act.
const MODES: [(&str, &str, &str); 3] = [
    ("Ask", "Answers only: no edits, no commands", "message-circle-question-mark"),
    ("Plan", "Proposes a plan first and edits nothing", "clipboard-list"),
    ("Act", "Can edit files and run commands", "zap"),
];

/// How far from the card the pointer still lights its edge (px).
const GLOW_R: f32 = 110.0;

/// The card's fill: a step deeper than the raised surface, so it reads as a dark slab.
fn card_fill(pal: &Palette) -> Hsla {
    let r = c(pal.raised);
    gpui::hsla(r.h, r.s, if r.l < 0.5 { (r.l * 0.5).max(0.03) } else { r.l }, 1.0)
}

/// Whether `p` is close enough to the card `b` for its edge to light.
pub(super) fn near_card(b: Bounds<Pixels>, p: Point<Pixels>) -> bool {
    let (x, y) = (f32::from(p.x), f32::from(p.y));
    let (l, t, r, bt) = (f32::from(b.left()), f32::from(b.top()), f32::from(b.right()), f32::from(b.bottom()));
    x > l - GLOW_R && x < r + GLOW_R && y > t - GLOW_R && y < bt + GLOW_R
}

/// The header's mark: a 3x3 grid of filled squares, as in the reference.
pub(super) fn grid_mark(col: Hsla) -> impl IntoElement {
    let cell = || div().size(px(3.5)).rounded(px(0.5)).bg(col);
    let row = move || div().flex().gap(px(1.5)).child(cell()).child(cell()).child(cell());
    div().flex_none().flex().flex_col().gap(px(1.5)).child(row()).child(row()).child(row())
}

/// A stable 0..1 value per grid cell, so the dots twinkle in a fixed pattern, not at random.
fn cell_noise(i: i32, j: i32) -> f32 {
    let mut h = (i as u32).wrapping_mul(0x9E37_79B1) ^ (j as u32).wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h & 0xffff) as f32 / 65535.0
}

/// The dither (Charles, 9 Dec, after a reference shot): near the pointer the shell's border turns
/// into a run of dots, with a field of finer dots across the shell's frame, fading with distance.
/// Signed distance of a rounded rectangle; dots sit on a 4px grid so they read as a pattern.
pub(super) fn dot_edge(window: &mut Window, b: Bounds<Pixels>, m: Point<Pixels>, ink: Rgb) {
    let (l, t) = (f32::from(b.left()), f32::from(b.top()));
    let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
    let (mx, my) = (f32::from(m.x) - l, f32::from(m.y) - t);
    if !(mx > -GLOW_R && mx < w + GLOW_R && my > -GLOW_R && my < h + GLOW_R) {
        return;
    }
    let (hw, hh, r) = (w / 2.0, h / 2.0, CARD_R);
    let sdf = |x: f32, y: f32| {
        let qx = (x - hw).abs() - (hw - r);
        let qy = (y - hh).abs() - (hh - r);
        (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r
    };
    let fade = |x: f32, y: f32| (1.0 - ((x - mx).powi(2) + (y - my).powi(2)).sqrt() / GLOW_R).max(0.0).powf(1.5);
    let dot = |window: &mut Window, x: f32, y: f32, s: f32, a: f32| window.paint_quad(fill(Bounds::new(point(px(l + x - s / 2.0), px(t + y - s / 2.0)), size(px(s), px(s))), ca(ink, a.min(1.0))));
    // The edge: dots every 4px along the border itself (half a px in), straight runs and arcs.
    let (sw, sh) = (w - 2.0 * r, h - 2.0 * r);
    let arc = std::f32::consts::FRAC_PI_2 * r;
    let total = 2.0 * (sw + sh) + 4.0 * arc;
    let at = |mut u: f32| -> (f32, f32) {
        let k = r - 0.5;
        let corner = |cx0: f32, cy0: f32, a0: f32, u: f32| {
            let a = a0 + u / arc * std::f32::consts::FRAC_PI_2;
            (cx0 + k * a.cos(), cy0 + k * a.sin())
        };
        let pi = std::f32::consts::PI;
        if u < sw { return (r + u, 0.5) }
        u -= sw;
        if u < arc { return corner(w - r, r, -pi / 2.0, u) }
        u -= arc;
        if u < sh { return (w - 0.5, r + u) }
        u -= sh;
        if u < arc { return corner(w - r, h - r, 0.0, u) }
        u -= arc;
        if u < sw { return (w - r - u, h - 0.5) }
        u -= sw;
        if u < arc { return corner(r, h - r, pi / 2.0, u) }
        u -= arc;
        if u < sh { return (0.5, h - r - u) }
        u -= sh;
        corner(r, r, pi, u)
    };
    let mut u = 0.0;
    while u < total {
        let (x, y) = at(u);
        let a = fade(x, y);
        if a > 0.02 {
            dot(window, x, y, 1.6, 1.1 * a);
        }
        u += 4.0;
    }
    // The field: a 4px grid of finer dots across the shell, a fixed sparkle per cell so it reads
    // as data rather than a blur. Drawn under the header and the panel, so it shows only in the
    // shell's frame around the panel (Charles, 9 Dec: "inside the shell, not the box").
    let step = 4.0;
    let (i0, i1) = (((mx - GLOW_R) / step).floor().max(0.0) as i32, ((mx + GLOW_R) / step).ceil().min(w / step) as i32);
    let (j0, j1) = (((my - GLOW_R) / step).floor().max(0.0) as i32, ((my + GLOW_R) / step).ceil().min(h / step) as i32);
    for j in j0..=j1 {
        for i in i0..=i1 {
            let (x, y) = (i as f32 * step + 2.5, j as f32 * step + 2.5);
            let e = -sdf(x, y);
            if e < 3.0 || cell_noise(j, i) < 0.25 {
                continue;
            }
            let a = 0.7 * fade(x, y) * (0.3 + 0.7 * cell_noise(i, j));
            if a > 0.03 {
                dot(window, x, y, 1.2, a);
            }
        }
    }
}

impl Cauldron {
    /// The mode menu over the pill: Ask, Plan and Act with what each may do, a check on the
    /// current one. Picking sets the same `ask` / `plan` the stream's composer uses.
    fn mode_menu(&self, now: usize, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let (fg, fg3) = (c(pal.fg), c(pal.fg3));
        let mut menu = div()
            .id("nt-mode-menu")
            .w(px(260.))
            .p(px(4.))
            .flex()
            .flex_col()
            .rounded(px(radius::PANEL + 4.))
            .border_1()
            .border_color(c(pal.line_strong))
            .bg(card_fill(pal))
            .shadow(super::lift(super::Lift::Card, pal))
            .occlude()
            .aria_label("Mode")
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.chip_menu = None;
                cx.notify();
            }));
        for (k, (label, what, icon)) in MODES.iter().enumerate() {
            let on = k == now;
            menu = menu.child(
                div()
                    .id(("mode-opt", k))
                    .h(px(34.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .rounded(px(radius::CONTROL))
                    .cursor_pointer()
                    .hover(|d| d.bg(c(pal.hover)))
                    .aria_label(*label)
                    .aria_selected(on)
                    .aria_description(*what)
                    .child(glyph(icon, 15., if on { fg } else { fg3 }))
                    .child(div().flex_1().text_size(px(13.)).text_color(fg).child(*label))
                    .when(on, |d| d.child(glyph("check", 14., fg)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.chip_menu = None;
                            this.ask = k == 0;
                            this.set_plan(k == 1, window, cx);
                        }),
                    )
                    .test_support(),
            );
        }
        menu.test_support().into_any_element()
    }
}

fn ctx_now(plan: bool) -> backspace_core::chat::Ctx {
    super::thread::ctx(plan)
}

/// The attach ring (Charles, 21 Nov: "a circle getting filled up and green, and then it goes
/// away"): an arc that fills over `t` in 0..0.7, turns green with a check by 0.85, then fades.
/// Red instead when the file can no longer be read.
pub(super) fn attach_ring(t: f32, ok: bool, pal: &Palette) -> String {
    let hex = |r: super::tokens::Rgb| format!("#{:02x}{:02x}{:02x}", r.0, r.1, r.2);
    let (track, accent, done) = (hex(pal.line_strong.0), hex(pal.accent), if ok { hex(pal.ok) } else { hex(pal.bad) });
    let fill = (t / 0.7).clamp(0.0, 1.0);
    let circ = 2.0 * std::f32::consts::PI * 6.0;
    let (col, mark) = if fill < 1.0 {
        (accent, String::new())
    } else if ok {
        (done.clone(), format!(r#"<path d="M5 8.2l2 2 4-4.2" fill="none" stroke="{done}" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>"#))
    } else {
        (done.clone(), format!(r#"<path d="M6 6l4 4M10 6l-4 4" fill="none" stroke="{done}" stroke-width="1.8" stroke-linecap="round"/>"#))
    };
    let fade = if t > 0.85 { ((1.0 - t) / 0.15).clamp(0.0, 1.0) } else { 1.0 };
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" opacity="{fade:.2}"><circle cx="8" cy="8" r="6" fill="none" stroke="{track}" stroke-width="2"/><circle cx="8" cy="8" r="6" fill="none" stroke="{col}" stroke-width="2" stroke-linecap="round" stroke-dasharray="{:.2} {circ:.2}" transform="rotate(-90 8 8)"/>{mark}</svg>"#,
        circ * fill
    )
}

impl Cauldron {
    /// Attachments, option 1 (Charles, 21 Nov): a tray of chips on top of the box, inside its
    /// frame. A new chip shows the attach ring in place of its icon, then the icon.
    #[inline(never)]
    pub(super) fn files_tray(&self, pal: &'static Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.start.files.is_empty() {
            return None;
        }
        let fg3 = c(pal.fg3);
        let mut row = div().id("nt-files").flex().gap(px(6.)).px(px(4.)).pt(px(3.)).pb(px(6.)).overflow_x_scroll();
        for (i, p) in self.start.files.iter().enumerate() {
            let name = p.file_name().map_or_else(String::new, |n| n.to_string_lossy().to_string());
            let (icon, tint) = file_kind(p, pal);
            let ok = p.exists();
            // Keyed by the path, so a new attachment animates and the rest stay settled.
            let key = {
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                p.hash(&mut h);
                h.finish() as usize
            };
            let slot = div().id(("file-ring", key)).size(px(16.)).flex_none().flex().items_center().justify_center().with_animation(("file-ring-a", key), super::motion::anim(1100.), move |d, t| {
                if t < 1.0 {
                    d.child(img(Arc::new(Image::from_bytes(ImageFormat::Svg, attach_ring(t, ok, pal).into_bytes()))).size(px(16.)))
                } else if ok {
                    d.child(glyph(icon, 14., tint))
                } else {
                    d.child(glyph("circle-alert", 14., c(pal.bad)))
                }
            });
            row = row.child(
                div()
                    .id(("file", i))
                    .flex_none()
                    .h(px(30.))
                    .flex()
                    .items_center()
                    .gap(px(7.))
                    .pl(px(9.))
                    .pr(px(4.))
                    .rounded(px(radius::INNER + 2.))
                    .bg(c(pal.raised))
                    .border_1()
                    .border_color(c(pal.line))
                    .shadow(vec![drop(tokens::shadow::TIP)])
                    .text_size(px(12.5))
                    .text_color(c(pal.fg))
                    .aria_label(name.clone())
                    .when(!ok, |d| d.aria_description("Can't read this file"))
                    .child(slot)
                    .child(div().max_w(px(180.)).truncate().child(name))
                    .child(
                        div()
                            .id(("file-x", i))
                            .size(px(20.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(radius::TAG))
                            .cursor_pointer()
                            .hover(|d| d.bg(c(pal.hover)))
                            .aria_label("Remove")
                            .child(glyph("x", 12., fg3))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.start.files.remove(i);
                                cx.notify();
                            }))
                            .test_support(),
                    )
                    .test_support(),
            );
        }
        Some(row.test_support().into_any_element())
    }
}

#[cfg(test)]
mod tests {

    /// The attach ring fills in the accent, turns green with a check, then fades; red with an x
    /// when the file is gone. `CAULDRON_RING_DUMP=<dir>` writes the frames as SVG for the PR.
    #[::core::prelude::v1::test]
    fn the_attach_ring_fills_turns_green_and_fades() {
        let pal = &cauldron_chrome::tokens::DARK;
        let hex = |r: cauldron_chrome::tokens::Rgb| format!("#{:02x}{:02x}{:02x}", r.0, r.1, r.2);
        let half = super::attach_ring(0.35, true, pal);
        assert!(half.contains(&hex(pal.accent)) && !half.contains("M5 8.2"), "filling in the accent: {half}");
        let done = super::attach_ring(0.8, true, pal);
        assert!(done.contains(&hex(pal.ok)) && done.contains("M5 8.2"), "green with a check");
        assert!(super::attach_ring(0.99, true, pal).contains("opacity=\"0.07\""), "fading out");
        assert!(super::attach_ring(0.8, false, pal).contains(&hex(pal.bad)), "red when unreadable");
        if let Some(dir) = std::env::var_os("CAULDRON_RING_DUMP") {
            for (k, t) in [0.0, 0.2, 0.45, 0.7, 0.8, 0.95].into_iter().enumerate() {
                std::fs::write(std::path::Path::new(&dir).join(format!("ring-{k}.svg")), super::attach_ring(t, true, pal)).unwrap();
            }
        }
    }
    /// The workspace follows the ask: the recent folder it names, the more recent on a tie, and
    /// none when it names none (then the stream gets a fresh folder).
    #[::core::prelude::v1::test]
    fn the_workspace_follows_the_folder_the_ask_names() {
        let recent = ["/home/me/code/landing-page".to_string(), "/home/me/code/router".to_string(), "C:\\work\\Landing".to_string()];
        assert_eq!(super::auto_folder("Fix the hero on the landing page", &recent).as_deref(), Some("/home/me/code/landing-page"), "two words beat one");
        assert_eq!(super::auto_folder("landing copy tweak", &recent).as_deref(), Some("/home/me/code/landing-page"), "a tie goes to the more recent");
        assert_eq!(super::auto_folder("Router weights are off", &recent).as_deref(), Some("/home/me/code/router"), "case is ignored");
        assert_eq!(super::auto_folder("write a haiku", &recent), None);
    }

    use super::super::thread::tests::open;
    use super::super::Cauldron;
    use super::body_line;
    use backspace_core::chat::{Route, RouteKind};
    use backspace_core::prefs::{MachineCfg, Prefs};
    use cauldron_chrome::tokens::DARK;
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::{AppContext, TestAppContext, Window};

    fn missing() -> Option<Route> {
        Some(Route { kind: RouteKind::Cli, provider: "cauldron-test-missing-cli".into(), model: None })
    }

    fn rect(window: &Window, id: impl Into<gpui_kit::ElementId>) -> (f32, f32, f32, f32) {
        let b = window.find(id).bounds();
        (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height))
    }

    /// With no thread open the card is the New thread screen, as the new-look board's frame 1:
    /// the machine above a 780px box centred in the card, the box's controls inside it, and
    /// nothing else (no brand, no Code/Design tabs, no cards).
    #[gpui_kit::test]
    fn the_new_thread_screen_is_the_boards_centred_box(cx: &mut TestAppContext) {
        let _prefs = super::super::thread::tests::prefs_guard();
        let (handle, _chats) = open(cx);
        handle.update(cx, |c, _, _| c.start.route = missing()).unwrap();
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            for gone in ["nt-brand", "kinds", "nt-cards", "add-machine"] {
                assert!(window.try_find(gone).is_none(), "{gone} is not on the board");
            }
            let (bx, by, bw, bh) = rect(window, "nt-box");
            let (cx0, cy0, cw, ch) = rect(window, "new-thread-screen");
            assert_eq!(rect(window, "nt-stack").2, super::BOX_W.min(cw - 48.0), "the card's width, or the screen's inside less its padding");
            assert!(bh >= 79.0, "at least the board's box with one line: {bh}");
            assert!(((bx + bw / 2.0) - (cx0 + cw / 2.0)).abs() <= 1.0, "centred across the card");
            assert!(((by + bh / 2.0) - (cy0 + ch / 2.0)).abs() <= 60.0, "about the middle of the card");
            // The shell (Charles, 9 Dec): "Looking at" the folder and the machine in its header,
            // above the panel; +, the mode, the model and Ask first in the panel's bar.
            let (fx, fy, _, _) = rect(window, "nt-folder");
            let (mx, my, mw, _) = rect(window, "machine");
            let (_, iy, _, ih) = rect(window, "nt-input");
            let (tx, ty, tw, _) = rect(window, "nt-trust");
            let (rx, ry, rw, _) = rect(window, "nt-model");
            let (ox, oy, _, _) = rect(window, "nt-mode");
            assert!(fx < mx && fy + 26.0 <= by && my + 24.0 <= by, "folder then machine, in the header above the panel");
            assert!(ty >= iy + ih && ry >= iy + ih && oy >= iy + ih && ty < by + bh, "mode, model and Ask first in the bar under the editor");
            assert!(ox < rx && rx + rw <= tx, "the mode, the model, then Ask first");
            assert!(tx + tw <= bx + bw && rx + rw <= bx + bw && mx + mw <= bx + bw, "inside the box's width");
            let (hx, hy, hw, hh) = rect(window, "nt-heading");
            assert!(hy + hh <= by && ((hx + hw / 2.0) - (bx + bw / 2.0)).abs() <= 1.0, "the heading centred above the box");
            for (id, label) in [("add-file", "Add"), ("nt-mode", "Act"), ("nt-trust", "Ask first"), ("nt-effort", "Effort: Auto"), ("nt-folder", "Cauldron workspace"), ("machine", "This machine"), ("nt-voice", "Voice")] {
                assert_eq!(window.find(id).label(), Some(label), "{id}");
            }
            for gone in ["nt-plan", "nt-familiar", "nt-worktree", "nt-github", "start"] {
                assert!(window.try_find(gone).is_none(), "{gone} is not on an empty box");
            }
            assert!(window.try_find("start-why").is_none(), "nothing in the way");
        })
        .unwrap();
    }

    /// With nothing typed the tray ends in the voice button; with text, Send joins it on the right
    /// of the voice button.
    #[gpui_kit::test]
    fn voice_alone_when_empty_and_send_beside_it_when_there_is_text(cx: &mut TestAppContext) {
        let _prefs = super::super::thread::tests::prefs_guard();
        let (handle, _chats) = open(cx);
        handle.update(cx, |c, _, _| c.start.route = missing()).unwrap();
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("nt-voice").is_some() && window.try_find("start").is_none());
        })
        .unwrap();
        handle
            .update(cx, |c, window, cx| {
                if let Some((st, _)) = &c.start.input {
                    st.update(cx, |s, cx| s.set_value("fix the login bug", window, cx));
                }
            })
            .unwrap();
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            let (vx, _, vw, _) = rect(window, "nt-voice");
            let (sx, _, _, _) = rect(window, "start");
            assert!(vx + vw <= sx, "voice sits left of Send");
        })
        .unwrap();
    }

    /// The new-stream box (Tight tiles): the trust chip cycles and saves, the mode pill sets Ask and
    /// back to Act, the Plan toggle takes the
    /// accent, the folder menu offers No folder and the recent folders, and Start makes a stream in
    /// that folder whose first message is a plan. The run menu ends with Cloud sandbox (marked as
    /// not there yet) and Add a machine, which opens Settings on Machines.
    #[gpui_kit::test]
    fn the_box_has_trust_plan_folder_and_the_run_menu(cx: &mut TestAppContext) {
        let _prefs = super::super::thread::tests::prefs_guard();
        let (handle, chats) = open(cx);
        let dir = std::env::temp_dir().join(format!("cauldron-tt4-alpha-{}", std::process::id())).to_string_lossy().to_string();
        let mut p = Prefs::load();
        p.projects = vec![dir.clone()];
        p.save();
        handle.update(cx, |c, _, _| c.start.route = missing()).unwrap();
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(window.find("nt-trust").label(), Some("Ask first"));
            window.click("nt-trust", cx);
            window.render_frame(cx);
            assert_eq!(window.find(("trust-opt", 0usize)).selected(), Some(true), "the menu lists the three, Ask first checked");
            window.click(("trust-opt", 1usize), cx);
            window.render_frame(cx);
            assert_eq!(window.find("nt-trust").label(), Some("Approve routine"));
            assert_eq!(Prefs::load().cli_permission, "auto", "saved");
            window.click("nt-trust", cx);
            window.render_frame(cx);
            window.click(("trust-opt", 0usize), cx);
            window.render_frame(cx);
            assert_eq!(window.find("nt-trust").label(), Some("Ask first"), "and back");
            // The mode pill sets the same Ask / Plan the stream's composer uses.
            window.click("nt-mode", cx);
            window.render_frame(cx);
            assert_eq!(window.find(("mode-opt", 2usize)).selected(), Some(true), "Act checked");
            window.click(("mode-opt", 0usize), cx);
            window.render_frame(cx);
            assert_eq!(window.find("nt-mode").label(), Some("Ask"));
            window.click("nt-mode", cx);
            window.render_frame(cx);
            window.click(("mode-opt", 2usize), cx);
            window.render_frame(cx);
            window.click("add-file", cx);
            window.render_frame(cx);
            window.click("plus-plan", cx);
            window.render_frame(cx);
            assert!(window.try_find("plus-menu").is_none(), "the menu closes");
            window.click("nt-folder", cx);
            window.render_frame(cx);
            assert_eq!(window.find(("folder-item", 0usize)).label(), Some("Cauldron workspace"));
            let name = std::path::Path::new(&dir).file_name().unwrap().to_string_lossy().to_string();
            assert_eq!(window.find(("folder-item", 1usize)).label(), Some(name.as_str()));
            window.click(("folder-item", 1usize), cx);
            window.render_frame(cx);
            assert_eq!(window.find("nt-folder").label(), Some(name.as_str()));
            assert!(window.try_find("folder-menu").is_none(), "the menu closes");
            window.click("nt-input", cx);
            window.input("Plan the migration", cx);
            window.click("start", cx);
        })
        .unwrap();
        cx.run_until_parked();
        let id = handle.update(cx, |c, _, _| c.open.clone()).unwrap().expect("opened");
        let t = chats.peek(&id).unwrap();
        assert_eq!(t.project.as_deref(), Some(dir.as_str()), "the stream works in the chosen folder");
        assert!(t.messages[0].plan, "and its first message is a plan");
        cx.update_window(handle.into(), |_, window, cx| {
            window.click("new-thread", cx);
            window.render_frame(cx);
            window.click("machine", cx);
            window.render_frame(cx);
            assert_eq!(window.find(("machine-item", 0usize)).label(), Some("This machine"));
            assert_eq!(window.find("machine-cloud").label(), Some("Cloud sandbox"));
            window.click("machine-add", cx);
            window.render_frame(cx);
            assert!(window.try_find("settings-body").is_some(), "Add a machine opens Settings");
        })
        .unwrap();
        assert_eq!(handle.update(cx, |c, _, _| c.settings).unwrap(), Some(4), "on Machines");
    }

    /// Start makes the thread in core, attaches the file, sends the text and opens it; New thread
    /// brings the empty box back with the editor focused.
    #[gpui_kit::test]
    fn start_creates_sends_and_opens_the_thread(cx: &mut TestAppContext) {
        let (handle, chats) = open(cx);
        let f = std::env::temp_dir().join(format!("cauldron-ui5-{}.txt", std::process::id()));
        std::fs::write(&f, "notes").unwrap();
        handle
            .update(cx, |c, _, _| {
                c.start.route = missing();
                c.start.files.push(f.clone());
            })
            .unwrap();
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(window.find(("file", 0usize)).label().unwrap().starts_with("cauldron-ui5-"));
            window.click("nt-input", cx);
            window.input("Fix the build", cx);
            window.click("start", cx);
        })
        .unwrap();
        cx.run_until_parked();
        let list = chats.list();
        assert_eq!(list.len(), 3, "one thread more");
        let id = handle.update(cx, |c, _, _| c.open.clone()).unwrap().expect("opened");
        let t = chats.peek(&id).unwrap();
        assert_eq!(t.messages[0].text, "Fix the build");
        assert_eq!(t.messages[0].attachments.len(), 1);
        assert_eq!(t.route.provider, "cauldron-test-missing-cli");
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("nt-box").is_none(), "the thread replaced the screen");
            assert!(window.try_find(("tab", 0usize)).is_some(), "the stream view replaced it, titled in its tab");
            window.click("new-thread", cx);
            window.render_frame(cx);
            assert!(window.try_find("nt-box").is_some(), "New thread brings it back");
            assert!(window.try_find(("file", 0usize)).is_none(), "files went with the thread");
        })
        .unwrap();
    }

    /// A file that cannot be read stops Start before core makes anything: no empty thread is left.
    #[gpui_kit::test]
    fn an_unreadable_file_leaves_no_thread_behind(cx: &mut TestAppContext) {
        let (handle, chats) = open(cx);
        handle
            .update(cx, |c, _, _| {
                c.start.route = missing();
                c.start.files.push(std::env::temp_dir().join("cauldron-ui5-not-there.txt"));
            })
            .unwrap();
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.click("nt-input", cx);
            window.input("Read this", cx);
            window.click("start", cx);
            window.render_frame(cx);
            assert!(window.find("start-error").label().unwrap().starts_with("Couldn't read cauldron-ui5-not-there.txt"));
        })
        .unwrap();
        assert_eq!(chats.list().len(), 2);
    }

    /// Without a subscription, Start says why and does nothing.
    #[gpui_kit::test]
    fn start_waits_for_a_subscription(cx: &mut TestAppContext) {
        let (handle, chats) = open(cx);
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(window.find("start-why").label(), Some("Connect a subscription to start a thread."));
            window.click("nt-input", cx);
            window.input("Anything", cx);
            window.click("start", cx);
        })
        .unwrap();
        cx.run_until_parked();
        assert_eq!(chats.list().len(), 2, "nothing started");
    }

    /// Loading and error: Start waits and says why.
    #[gpui_kit::test]
    fn start_waits_while_core_opens_and_says_when_it_failed(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        for (threads, why) in [(super::super::Threads::Loading, "Opening your threads"), (super::super::Threads::Error("disk full".into()), "Can't open your threads: disk full")] {
            cx.update(|cx| cx.set_reduce_motion(true));
            let handle = cx.add_window(|_, _| Cauldron { threads, ..Cauldron::new() });
            cx.simulate_window_resize(handle.into(), gpui_kit::size(gpui_kit::px(1240.), gpui_kit::px(702.)));
            cx.update_window(handle.into(), |_, window, cx| {
                window.render_frame(cx);
                assert_eq!(window.find("start-why").label(), Some(why));
            })
            .unwrap();
        }
    }

    /// The editor's focus shows on the body's line, as the wireframe's focus-within ring.
    #[test]
    fn the_body_line_turns_accent_with_focus() {
        assert_ne!(body_line(&DARK, true), body_line(&DARK, false));
        assert_eq!(body_line(&DARK, true), super::super::thread::mix(DARK.line, DARK.accent, 0.7));
    }

    /// A harness on another machine, answering like `backspace-cli serve`: state at once the
    /// first time and then holding the long poll, and `/v1/task` with a key.
    fn fake_machine() -> String {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                std::thread::spawn(move || {
                    let mut s = s;
                    let mut buf = [0u8; 8192];
                    let n = s.read(&mut buf).unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]).to_string();
                    let body = if req.starts_with("GET /v1/state?since=0") {
                        serde_json::json!({ "version": 1, "state": backspace_core::project::ProjectState::empty("demo") }).to_string()
                    } else if req.starts_with("GET /v1/state") {
                        std::thread::sleep(std::time::Duration::from_secs(30));
                        return;
                    } else if req.starts_with("POST /v1/task") && req.contains("Run the evals") {
                        r#"{"key":"T-7"}"#.to_string()
                    } else {
                        r#"{"error":"unexpected"}"#.to_string()
                    };
                    let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                });
            }
        });
        url
    }

    fn wait(cx: &mut TestAppContext, mut done: impl FnMut(&mut TestAppContext) -> bool) {
        for _ in 0..500 {
            if done(cx) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
            cx.run_until_parked();
        }
        panic!("timed out");
    }

    /// The machine button lists this machine and the connected ones. A reachable machine takes the
    /// text as a task and says so; an unreachable one says why and Start waits.
    #[gpui_kit::test]
    fn start_on_a_connected_machine_sends_a_task(cx: &mut TestAppContext) {
        let (handle, chats) = open(cx);
        let url = fake_machine();
        handle
            .update(cx, |c, _, _| {
                c.start.route = missing();
                c.start.machines = vec![MachineCfg { name: "Studio".into(), url, token: "t".into() }, MachineCfg { name: "Attic".into(), url: "http://127.0.0.1:1".into(), token: "t".into() }];
            })
            .unwrap();
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.click("machine", cx);
            window.render_frame(cx);
            assert_eq!(window.find(("machine-item", 0usize)).label(), Some("This machine"));
            assert_eq!(window.find(("machine-item", 2usize)).label(), Some("Attic"));
            let (mx, _, mw, _) = rect(window, "machine-menu");
            let (bx, _, bw, _) = rect(window, "nt-box");
            assert!(mx >= bx && mx + mw <= bx + bw, "the menu sits inside the box's width, under its button");
            window.click(("machine-item", 1usize), cx);
        })
        .unwrap();
        let online = |cx: &mut TestAppContext| handle.update(cx, |c, _, _| { c.start.remote.as_ref().is_some_and(|r| matches!(r.link(), backspace_core::remote::Link::Online)) }).unwrap();
        wait(cx, online);
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(window.find("machine").label(), Some("Studio"));
            window.click("nt-input", cx);
            window.input("Run the evals", cx);
            window.click("start", cx);
        })
        .unwrap();
        wait(cx, |cx| handle.update(cx, |c, _, _| c.start.note.is_some() || c.start.error.is_some()).unwrap());
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(window.find("start-note").label(), Some("Sent to Studio as T-7"));
        })
        .unwrap();
        assert_eq!(chats.list().len(), 2, "no local thread for a task on another machine");

        cx.update_window(handle.into(), |_, window, cx| {
            window.click("machine", cx);
            window.render_frame(cx);
            window.click(("machine-item", 2usize), cx);
        })
        .unwrap();
        wait(cx, |cx| handle.update(cx, |c, _, _| c.start.remote.as_ref().is_some_and(|r| matches!(r.link(), backspace_core::remote::Link::Offline { .. }))).unwrap());
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(window.find("start-why").label().unwrap().starts_with("Can't reach Attic"), "{:?}", window.find("start-why").label());
        })
        .unwrap();
    }

    /// Model tray A (Charles, 20 Nov): the model chip unfolds the tray under the box with who
    /// answers, the model and the effort side by side. Picking who answers keeps it open, picking a
    /// model folds it, and the box above never moves.
    #[gpui_kit::test]
    fn the_model_chip_unfolds_the_whole_picker_under_the_box(cx: &mut TestAppContext) {
        use backspace_core::accounts::{CliStatus, LoginStatus};
        use backspace_core::harnesses::Auth;
        let _prefs = super::super::thread::tests::prefs_guard();
        // After `open`, which points the prefs at the test file.
        let (handle, _chats) = open(cx);
        let mut p = Prefs::load();
        p.model_tray = Some("unfold".into());
        p.save();
        let cli = |provider: &str, name: &str, auth: Auth| CliStatus {
            provider: provider.into(),
            name: name.into(),
            installed: true,
            version: None,
            install: String::new(),
            logins: vec![LoginStatus { id: None, name: "This machine".into(), signed_in: auth, detail: None }],
            active: 0,
            models: Vec::new(),
            model_info: Vec::new(),
        };
        handle
            .update(cx, |c, _, _| {
                c.start.providers = vec![cli("claude", "Claude Code", Auth::Authenticated), cli("codex", "Codex", Auth::Authenticated)];
                c.start.providers_loading = true;
                c.start.route = Some(Route { kind: RouteKind::Cli, provider: "claude".into(), model: None });
            })
            .unwrap();
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("route-tray").is_none(), "folded until the chip is clicked");
            let before = rect(window, "nt-box");
            let folded = rect(window, "nt-front");
            window.click("nt-model", cx);
            window.render_frame(cx);
            let tray = rect(window, "route-tray");
            // The box keeps its place, rising only as far as the shell needs to stay in the window.
            let screen = rect(window, "new-thread-screen");
            let need = (folded.1 + folded.3 + super::super::subs::TRAY_OPEN_H + 8.0 - (screen.1 + screen.3)).max(0.0);
            let now = rect(window, "nt-box");
            assert!(now.0 == before.0 && now.1 <= before.1 && before.1 - now.1 <= need + 1.0, "the box keeps its place: {now:?} from {before:?}, needs {need}");
            assert_eq!(window.find("nt-model").expanded(), Some(true));
            let boxr = rect(window, "nt-box");
            assert!((tray.1 - (boxr.1 + boxr.3)).abs() <= 1.0 && (tray.3 - super::super::subs::TRAY_OPEN_H).abs() <= 1.0, "unfolds under the box: {tray:?}");
            let (who, model) = (rect(window, "tray-who"), rect(window, "tray-model"));
            assert!(who.0 + who.2 <= model.0 && (who.1 - model.1).abs() <= 1.0, "who answers left of the model");
            for id in ["tray-effort", "route-manage"] {
                assert!(window.try_find(id).is_some(), "{id}");
            }
            assert_eq!(window.find(("tray-effort-opt", 0usize)).label(), Some("Auto"));
            assert_eq!(window.find(("route-cli", 0usize)).selected(), Some(true), "the current CLI is selected");
            window.click(("route-cli", 1usize), cx);
            window.render_frame(cx);
            assert!(window.try_find("route-tray").is_some(), "picking who answers keeps the tray open for its model");
            assert_eq!(window.find(("route-cli", 1usize)).selected(), Some(true));
            window.click(("route-model", 0usize), cx);
            window.render_frame(cx);
            // The drawer folds on the same curve it opened with, so the tray goes down with it.
            assert_eq!(window.find("nt-model").expanded(), Some(false), "picking a model folds the tray");
            window.click("nt-model", cx);
            window.render_frame(cx);
            window.click("nt-model", cx);
            window.render_frame(cx);
            assert_eq!(window.find("nt-model").expanded(), Some(false), "the chip folds it again");
        })
        .unwrap();
        assert_eq!(handle.update(cx, |c, _, _| c.start.route.as_ref().map(|r| r.provider.clone())).unwrap().as_deref(), Some("codex"));
        // Back to the default for the rest of the suite.
        let mut p = Prefs::load();
        p.model_tray = None;
        p.save();
    }

    /// The stacked picker (Settings > Appearance > Model picker): folded, nothing under the panel;
    /// open, the shell itself grows a drawer under the panel holding picker v2 (Charles, 9 Dec:
    /// "expand the surface, not a second card"), and the box stays where it was (Charles, 23 Nov).
    #[gpui_kit::test]
    fn the_stacked_picker_grows_the_shell_under_the_box(cx: &mut TestAppContext) {
        let _prefs = super::super::thread::tests::prefs_guard();
        let (handle, _chats) = open(cx);
        let mut p = Prefs::load();
        p.model_tray = Some("stacked".into());
        p.save();
        handle.update(cx, |c, _, _| c.start.providers_loading = true).unwrap();
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            let boxr = rect(window, "nt-box");
            let folded = rect(window, "nt-front");
            assert!(window.try_find("nt-card").is_none(), "nothing under the panel while folded");
            window.click("nt-model", cx);
            window.render_frame(cx);
            let moved = rect(window, "nt-box");
            let card = rect(window, "nt-card");
            let shell = rect(window, "nt-front");
            let screen = rect(window, "new-thread-screen");
            // The box rises only as far as the shell needs to end inside the window (8px margin).
            let need = (folded.1 + folded.3 + super::PICK_H + 8.0 - (screen.1 + screen.3)).max(0.0);
            assert!(moved.0 == boxr.0 && moved.1 <= boxr.1 && boxr.1 - moved.1 <= need + 1.0, "the box (nearly) stays put: {moved:?} from {boxr:?}, needs {need}");
            assert!((card.1 - (moved.1 + moved.3)).abs() <= 1.0, "right under the panel: {card:?}");
            assert!(card.0 >= shell.0 && card.0 + card.2 <= shell.0 + shell.2 && card.1 + card.3 <= shell.1 + shell.3, "inside the shell: {card:?} {shell:?}");
            assert!(card.1 + card.3 <= screen.1 + screen.3, "in the window: {card:?} {screen:?}");
            for id in ["pick-rail", "pick-list", "route-manage"] {
                assert!(window.try_find(id).is_some(), "the stream's picker: {id}");
            }
            assert!(window.try_find(("pick-trust", 0usize)).is_some(), "Access under the list");
        })
        .unwrap();
        let mut p = Prefs::load();
        p.model_tray = None;
        p.save();
    }

    /// The effort chip drops the slider out under the box (Charles, 9 Dec); a level under the
    /// track saves that effort, the model chip switches the card to the picker, and the effort
    /// chip on the slider folds it.
    #[gpui_kit::test]
    fn the_effort_chip_drops_the_slider_and_a_level_saves(cx: &mut TestAppContext) {
        let _prefs = super::super::thread::tests::prefs_guard();
        let (handle, _chats) = open(cx);
        // The model chip opens the stacked picker (the default); another test may have left the
        // shared prefs on "unfold".
        let mut p = Prefs::load();
        p.model_tray = None;
        p.save();
        handle.update(cx, |c, _, _| c.start.providers_loading = true).unwrap();
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.click("nt-effort", cx);
            window.render_frame(cx);
            assert_eq!(window.find(("effort-opt", 0usize)).selected(), Some(true), "Auto to start");
            window.click(("effort-opt", 3usize), cx);
            window.render_frame(cx);
            assert_eq!(Prefs::load().cli_effort.as_deref(), Some("high"), "saved");
            assert_eq!(window.find("nt-effort").label(), Some("Effort: High"));
            // The prefs file is shared by the suite: put the effort back now.
            let mut p = Prefs::load();
            p.cli_effort = None;
            p.save();
            window.click("nt-model", cx);
            window.render_frame(cx);
            assert!(window.try_find("effort-panel").is_none() && window.try_find("pick-list").is_some(), "the model chip switches to the picker");
            window.click("nt-effort", cx);
            window.render_frame(cx);
            window.click("nt-effort", cx);
            window.render_frame(cx);
            assert_eq!(window.find("nt-effort").expanded(), Some(false), "folding");
        })
        .unwrap();
    }

    /// Picker v2 in a stream: a tray on top of the chat box with the star and CLI rail, a family
    /// drops down to its versions, and picking a version sets the stream's model.
    #[gpui_kit::test]
    fn the_stream_picker_rides_on_the_chat_box_and_families_drop_down(cx: &mut TestAppContext) {
        use backspace_core::accounts::{CliStatus, LoginStatus};
        use backspace_core::harnesses::{Auth, ModelInfo};
        let _prefs = super::super::thread::tests::prefs_guard();
        let (handle, chats) = open(cx);
        let route = Route { kind: RouteKind::Cli, provider: "opencode".into(), model: None };
        let id = chats.create(route).id;
        let q = |id: &str, n: &str| ModelInfo { id: id.into(), name: Some(n.into()), family: Some("qwen".into()), input: Some(0.0), output: Some(0.0), ..Default::default() };
        let info = vec![q("opencode/qwen3.6-plus", "Qwen 3.6 Plus"), q("opencode/qwen3.5", "Qwen 3.5")];
        handle
            .update(cx, |c, _, _| {
                c.start.providers = vec![CliStatus {
                    provider: "opencode".into(),
                    name: "OpenCode".into(),
                    installed: true,
                    version: None,
                    install: String::new(),
                    logins: vec![LoginStatus { id: None, name: "This machine".into(), signed_in: Auth::Authenticated, detail: None }],
                    active: 0,
                    models: info.iter().map(|m| m.id.clone()).collect(),
                    model_info: info.clone(),
                }];
                c.start.providers_loading = true;
                c.open_thread(id.clone());
            })
            .unwrap();
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.click("route", cx);
            window.render_frame(cx);
            let (tray, boxr) = (rect(window, "pick-tray"), rect(window, "composer"));
            // Board round 4, Picker B (Charles, 21 Nov 03:54Z): as wide as the chat box, and short.
            assert!((tray.0 - boxr.0).abs() <= 2.0 && (tray.2 - boxr.2).abs() <= 2.0, "as wide as the chat box: {tray:?} {boxr:?}");
            assert!(tray.3 <= super::super::picker::TRAY_B_H + 8.0, "short: {tray:?}");
            assert!(tray.1 + tray.3 <= boxr.1 + 1.0, "on top of it");
            // Charles, 23 Nov: a strip of the transcript showed between the tray and the box.
            assert!((tray.1 + tray.3 - boxr.1).abs() <= 1.0, "flush on the box, no gap: {tray:?} {boxr:?}");
            assert!(window.try_find(("pick-rail-fav", 0usize)).is_some(), "the star heads the rail");
            assert!(window.try_find(("route-model", 1usize)).is_none(), "the Qwen family is folded");
        })
        .unwrap();
        // The short tray shows a few rows: bring the family up first.
        handle.update(cx, |c, _, _| c.start.pick_scroll.scroll_to_top_of_item(2)).unwrap();
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.click(("pick-family", 2usize), cx);
            window.render_frame(cx);
        })
        .unwrap();
        handle.update(cx, |c, _, _| c.start.pick_scroll.scroll_to_top_of_item(4)).unwrap();
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.click(("route-model", 2usize), cx);
            window.render_frame(cx);
        })
        .unwrap();
        assert_eq!(chats.thread(&id).unwrap().route.model.as_deref(), Some("opencode/qwen3.5"), "a version picks the stream's model");
    }
}
