//! The thread view (UI4): the open thread's transcript, the composer that sends to core, and the
//! stage bar's usage. Rows open here from the sidebar; core's change channel keeps it current.
//!
//! Left out until core has them per thread (docs/cauldron/UI3-CORE-MAP.md): ask cards, the stage
//! stepper, teammates' messages and avatars.

use super::*;
use backspace_core::chat::{Ctx, Msg, Role, Status, Thread};
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui::{linear_color_stop, linear_gradient};
use gpui_kit::prelude::FluentBuilder;

/// One transcript entry as drawn.
#[derive(Debug, PartialEq)]
pub(super) struct Line {
    pub id: String,
    pub mine: bool,
    pub text: String,
    pub status: Status,
    pub error: Option<String>,
    /// Who answered and at what cost, under a reply.
    pub meta: Option<String>,
    /// The model that wrote a reply, drawn above it: as the backend reported it, else the route's.
    pub model: Option<String>,
    /// The reply as text and steps, when it recorded any steps (board A); else empty.
    pub parts: Vec<super::ledger::Part>,
    /// When it was sent (ms), for the wait timer.
    pub at: u64,
    /// Why nothing is arriving, when the target says (OpenCode retrying a throttled provider).
    pub wait: Option<String>,
}

/// A failed reply, read for people: `reason` in words, the exit code, a hint for causes we know,
/// and the CLI's own lines for Show output.
pub(super) struct Failure {
    pub reason: String,
    pub code: Option<String>,
    pub hint: Option<String>,
    pub output: Vec<String>,
}

/// Core writes a CLI failure as "<cli> exited with code N:" and then the CLI's own output.
pub(super) fn failure(e: &str) -> Failure {
    let mut ls: Vec<&str> = e.lines().map(str::trim_end).collect();
    let mut code = None;
    if let Some(first) = ls.first().copied() {
        if let Some(rest) = first.split("exited with code ").nth(1) {
            let n: String = rest.chars().take_while(|ch| ch.is_ascii_digit() || *ch == '-').collect();
            code = (!n.is_empty()).then(|| format!("exit {n}"));
            // Core may carry the CLI's first line on the same line, after the colon.
            let tail = rest[n.len()..].trim_start_matches(':').trim();
            if tail.is_empty() {
                ls.remove(0);
            } else {
                ls[0] = tail;
            }
        }
    }
    let output = collapse_repeats(ls.iter().filter(|l| !l.trim().is_empty()).map(|l| l.to_string()).collect());
    // The last line that reads as an error, without its "Error:" prefix.
    let said = output.iter().rev().find(|l| !l.trim_start().starts_with('>')).map(|l| l.trim().trim_start_matches("Error:").trim().to_string());
    let low = e.to_lowercase();
    let (reason, hint) = if low.contains("route not found") || (low.contains("not found") && low.contains("404")) {
        ("The model's provider answered 404, route not found".to_string(), Some("This CLI's model points at a provider with no chat route. Pick another model, or fix the provider in the CLI's own config.".to_string()))
    } else if low.contains("not installed") || low.contains("no such file") || low.contains("cannot find the file") {
        (said.clone().unwrap_or_else(|| "The CLI could not start".into()), Some("Install it, or pick another CLI with Change model.".to_string()))
    } else if low.contains("unauthorized") || low.contains("401") || low.contains("not logged in") || low.contains("sign in") {
        (said.clone().unwrap_or_else(|| "Not signed in".into()), Some("Sign in to this CLI in Settings, then Retry.".to_string()))
    } else if low.contains("rate limit") || low.contains("429") || low.contains("quota") {
        (said.clone().unwrap_or_else(|| "Rate limited".into()), Some("The subscription hit its limit. Retry later, or pick another CLI or account.".to_string()))
    } else {
        (said.clone().unwrap_or_else(|| e.lines().next().unwrap_or("The reply failed").to_string()), None)
    };
    // When the output is only the reason itself, there is nothing more to show.
    let output = if output.len() == 1 && said.as_deref() == Some(output[0].trim().trim_start_matches("Error:").trim()) && code.is_none() { Vec::new() } else { output };
    Failure { reason, code, hint, output }
}

/// Lines in a row that say the same thing but for their numbers ("Retrying in 2s (attempt 1)",
/// "... (attempt 2)") as one: the last of them, counted (Charles, 23 Nov: retries came out one
/// line each).
fn collapse_repeats(lines: Vec<String>) -> Vec<String> {
    let shape = |l: &str| l.chars().filter(|ch| !ch.is_ascii_digit()).collect::<String>();
    let mut out: Vec<(String, String, usize)> = Vec::new();
    for l in lines {
        let sh = shape(&l);
        match out.last_mut() {
            Some((last, s, n)) if *s == sh => {
                *last = l;
                *n += 1;
            }
            _ => out.push((l, sh, 1)),
        }
    }
    out.into_iter().map(|(l, _, n)| if n > 1 { format!("{l}  (×{n})") } else { l }).collect()
}

pub(super) fn lines(t: &Thread) -> Vec<Line> {
    t.messages.iter().map(|m| Line { id: m.id.clone(), mine: m.role == Role::User, text: if m.role == Role::User { super::plan::strip(&m.text) } else { super::ledger::directives_out(&m.text).into_owned() }, status: m.status, error: m.error.clone(), meta: meta(m), model: model(m, t), parts: reply_parts(m), at: m.at, wait: m.wait.clone() }).collect()
}

fn model(m: &Msg, t: &Thread) -> Option<String> {
    if m.role == Role::User {
        return None;
    }
    let r = m.via.as_ref().unwrap_or(&t.route);
    m.model.clone().or_else(|| r.model.clone()).or_else(|| Some(r.provider.clone())).filter(|s| !s.is_empty())
}

/// A reply's text and steps, when it recorded steps. In flight is `Sending` or `Streaming`, unless
/// the app closed under it.
fn reply_parts(m: &Msg) -> Vec<super::ledger::Part> {
    if m.role == Role::User || m.acts.is_empty() {
        return Vec::new();
    }
    super::ledger::parts(m, matches!(m.status, Status::Sending | Status::Streaming) && !m.interrupted)
}

fn meta(m: &Msg) -> Option<String> {
    if m.role == Role::User {
        return None;
    }
    let mut p = Vec::new();
    if let Some(n) = &m.author_name {
        p.push(n.clone());
    }
    if let Some(c) = m.cost_usd {
        p.push(format!("${c:.2}"));
    }
    (!p.is_empty()).then(|| p.join(" · "))
}

/// What the thread has cost so far, from the replies that reported a cost.
pub(super) fn cost(t: &Thread) -> f64 {
    // fold from +0.0: an empty f64 sum is -0.0, which prints as "$-0.00".
    t.messages.iter().filter_map(|m| m.cost_usd).fold(0.0, |a, b| a + b)
}

/// How a reply was made, from its trace: one plain line per kind of tool call, in the order each
/// kind first happened ("Read 12 files", "Made 3 edits"). Core does not time the thinking, so
/// "Thought" carries no duration.
pub(super) fn steps(t: &backspace_core::trace::Trace, thought: bool) -> Vec<String> {
    #[derive(PartialEq)]
    enum K {
        Read,
        Edit,
        Run,
        Web,
        Code,
        Agent,
        Plan,
        Other(String),
    }
    // (kind, calls, failed, distinct files)
    let mut ks: Vec<(K, usize, usize, std::collections::BTreeSet<String>)> = Vec::new();
    for sp in t.spans.iter().filter(|s| s.kind == "tool") {
        let k = match sp.name.as_str() {
            "Read" => K::Read,
            "Edit" | "MultiEdit" | "Write" | "NotebookEdit" => K::Edit,
            "Bash" | "PowerShell" => K::Run,
            "WebSearch" | "WebFetch" => K::Web,
            "Grep" | "Glob" | "LS" => K::Code,
            "Task" | "Agent" => K::Agent,
            "TodoWrite" => K::Plan,
            n => K::Other(n.to_string()),
        };
        let i = match ks.iter().position(|e| e.0 == k) {
            Some(i) => i,
            None => {
                ks.push((k, 0, 0, Default::default()));
                ks.len() - 1
            }
        };
        let e = &mut ks[i];
        e.1 += 1;
        e.2 += usize::from(sp.error.is_some());
        let file = serde_json::from_str::<serde_json::Value>(&sp.input).ok().and_then(|v| v.get("file_path").or_else(|| v.get("path")).and_then(|p| p.as_str()).map(str::to_string));
        e.3.insert(file.unwrap_or_else(|| format!("#{}", e.1)));
    }
    let n = |k: usize, one: &str, many: &str| format!("{k} {}", if k == 1 { one } else { many });
    let mut out: Vec<String> = thought.then(|| "Thought".to_string()).into_iter().collect();
    for (k, calls, failed, files) in ks {
        let line = match k {
            K::Read => format!("Read {}", n(files.len(), "file", "files")),
            K::Edit => format!("Made {}", n(calls, "edit", "edits")),
            K::Run => format!("Ran {}", n(calls, "command", "commands")),
            K::Web => "Searched the web".into(),
            K::Code => "Searched the code".into(),
            K::Agent => format!("Ran {}", n(calls, "subagent", "subagents")),
            K::Plan => "Updated the plan".into(),
            // MCP tools arrive as mcp__server__tool: say "Used linear: get_issue".
            K::Other(name) => match name.strip_prefix("mcp__").and_then(|r| r.split_once("__")) {
                Some((server, tool)) => format!("Used {server}: {tool}"),
                None => format!("Used {name}"),
            },
        };
        out.push(if failed > 0 { format!("{line}, {failed} failed") } else { line });
    }
    out
}

/// What a reply that is not finished says in place of its text.
fn pending(s: Status) -> Option<&'static str> {
    match s {
        Status::Stopped => Some("Stopped"),
        s => live(s),
    }
}

/// The first `n` characters of `s`.
fn head(s: &str, n: usize) -> &str {
    s.char_indices().nth(n).map_or(s, |(i, _)| &s[..i])
}

/// How much of a live paragraph of `total` characters to show at `now` (ms), from where it was
/// (`shown`, when last drawn at `last`). Providers send bursts (OpenCode: half a minute of
/// nothing, then a paragraph in under a second; Claude a sentence at a time), so the text comes
/// out at a reading pace instead (Charles, 23 Nov: "word by word ... so I can understand"): never
/// slower than 50 characters a second, gaining on a backlog over about a second and a half, but no
/// faster than 260 a second (a few words a frame) unless the backlog is past 4000 characters, a
/// pasted file, which would take too long to type out. Only the drawing is paced; core has the
/// whole text at once.
fn pace(shown: f32, last: u64, total: usize, now: u64) -> f32 {
    let dt = now.saturating_sub(last).min(200) as f32;
    let behind = (total as f32 - shown).max(0.0);
    let speed = if behind > 4000.0 { behind / 1500.0 } else { (behind / 1500.0).clamp(0.05, 0.26) };
    (shown + dt * speed).min(total as f32)
}

/// A live paragraph's drawing state: where the pace has got to (`n` characters, last drawn at
/// `last` ms), how much is shown, and the chunks shown in the last `FADE_MS`, each as (characters
/// shown before it, when it came).
#[derive(Debug, Default, Clone)]
pub(super) struct Paced {
    pub n: f32,
    pub last: u64,
    pub shown: usize,
    pub marks: Vec<(usize, u64)>,
}

/// How long a chunk of words takes to fade in (260 before 9 Dec; a little slower, as the boxes are).
const FADE_MS: u64 = 340;
/// A lone word waits this long for a second before it shows alone.
const LONE_WORD_MS: u64 = 320;

/// Where the shown text of `s` ends next, in characters, given `from` shown and the pace allowing
/// `to`: words come out two at a time (Charles, 27 Nov: "2 words by 2 words ... with a fading
/// animation"), more when the pace is far ahead, one when `flush` (the text stopped growing, or a
/// word has waited long enough). Never mid-word.
fn chunk_end(s: &str, from: usize, to: usize, flush: bool) -> usize {
    let cs: Vec<char> = s.chars().collect();
    let to = to.min(cs.len());
    if to <= from {
        return from;
    }
    // Word ends past `from`: a letter followed by a space, or the end of the text.
    let ends: Vec<usize> = (from + 1..=to).filter(|&k| (k == cs.len() || cs[k].is_whitespace()) && !cs[k - 1].is_whitespace()).collect();
    match ends.len() {
        0 => from,
        1 if !flush => from,
        _ => *ends.last().unwrap_or(&from),
    }
}

/// A reply on its way: what its status line says.
fn live(s: Status) -> Option<&'static str> {
    match s {
        // Thinking until the first word or step arrives (Charles, 23 Nov: it looked frozen).
        Status::Sending => Some("Thinking"),
        Status::Streaming => Some("Writing"),
        _ => None,
    }
}

/// A 6px dot in a 16px slot, then the label: the same slot and 8px gap as the step lines, so the
/// label starts where their text does. It stays under the text while the reply streams. No agent
/// bust: figures belong to the Agents page (Charles, 13 Nov).
fn status_line(i: usize, label: String, writing: bool, since: Option<u64>, now: u64, still: bool, pal: &'static Palette) -> impl IntoElement {
    let (grey, ink) = (pal.fg3, pal.fg);
    div()
        .id(("live", i))
        .flex()
        .items_center()
        .gap(px(8.))
        .h(px(24.))
        .text_size(px(13.))
        .text_color(c(grey))
        .aria_label(label.clone())
        // A Thinking Orb (activity.rs): orbits while it thinks, a ribbon once it writes.
        .child(div().id(("live-slot", i)).size(px(16.)).flex_none().child(super::orbs::orb(if writing { super::orbs::Orb::Composing } else { super::orbs::Orb::Working }, 16., now, still, super::activity::dark(pal))).test_support())
        // The silver pulse: the same sweep as a running step, so every live line moves alike.
        .child(div().id(("live-text", i)).min_w_0().truncate().child(super::ledger::shimmer(&label, now, c(grey), c(ink), still)).test_support())
        // How long it has waited, as the step lines count theirs.
        .when_some(since, |d, t0| d.child(div().ml_auto().flex_none().font_family(MONO).font_features(tnum()).text_size(px(11.5)).child(super::ledger::dur(super::ledger::now_ms().saturating_sub(t0)))))
        .test_support()
}

/// The settings a send carries: the saved prefs, and Plan mode when it is on.
/// Your bubble (Charles, 9 Dec: stronger, "a bubble effect"): a fuller face, and a shadow
/// offset to the bottom right that fades out softly below.
fn bubble<E: Styled>(d: E, pal: &Palette) -> E {
    let dark = pal.panel.0 < 0x80;
    let sh = |x: f32, y: f32, blur: f32, a: f32| gpui::BoxShadow { color: gpui::hsla(0., 0., 0., if dark { a } else { a * 0.35 }), offset: gpui::point(px(x), px(y)), blur_radius: px(blur), spread_radius: px(0.), inset: false };
    let (top, bottom) = if dark { (0x343434, 0x2a2a2a) } else { (0xffffff, 0xf0f0f0) };
    // Option B's offset, softened (Charles, 9 Dec: "less opacity", a bigger, softer fall-off).
    let shadow = vec![sh(6., 7., 8., 0.55), sh(8., 16., 22., 0.38), sh(6., 30., 48., 0.28)];
    d.bg(linear_gradient(180., linear_color_stop(c(Rgb::hex(top)), 0.), linear_color_stop(c(Rgb::hex(bottom)), 1.)))
        .border_1()
        .border_color(ca(pal.fg, 0.12))
        .shadow(shadow)
}

/// An open stream's box and transcript column: wider than the New stream card, using the room an
/// open stream has on both sides (Charles, 9 Dec: "a little bit taller and wider").
pub(super) const REPLY_W: f32 = 800.0;

/// How far right of a bubble its shadow still shows (`bubble`'s widest layer: 6px over, 48 blur).
const BUBBLE_SHADOW: f32 = 32.0;

pub(super) fn ctx(plan: bool) -> Ctx {
    Ctx { prefs: Prefs::load(), memory: None, agents: Some(agents()), plan, ask: false }
}

impl Cauldron {
    /// The reply box's Effort chip opens its menu (chipmenu.rs). Out of `thread_view` so its
    /// frame stays small.
    #[inline(never)]
    fn effort_chip(&self, d: Stateful<Div>, pal: &'static Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        d.relative()
            .aria_description("Reasoning effort: how hard the model thinks before it acts")
            .aria_expanded(self.chip_menu == Some("effort"))
            .cursor_pointer()
            .hover(|d| d.text_color(c(pal.fg)))
            .on_click(cx.listener(|this, _, _, cx| this.toggle_chip_menu("effort", cx)))
            .children(self.chip_menu_el("effort", pal, cx))
    }

    /// The editor binds Up, Down, Tab and Escape to its own actions, so the slash list takes
    /// those actions first.
    #[inline(never)]
    fn slash_keys(&self, composer: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        use gpui_kit::base::input::{Escape, IndentInline, MoveDown, MoveUp};
        let key = |k: &'static str| move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            if this.slash_key(k, window, cx) {
                cx.stop_propagation();
            }
        };
        let (up, down, tab, esc) = (key("up"), key("down"), key("tab"), key("escape"));
        composer
            .capture_action(cx.listener(move |this, _: &MoveUp, window, cx| up(this, window, cx)))
            .capture_action(cx.listener(move |this, _: &MoveDown, window, cx| down(this, window, cx)))
            .capture_action(cx.listener(move |this, _: &IndentInline, window, cx| tab(this, window, cx)))
            .capture_action(cx.listener(move |this, _: &Escape, window, cx| esc(this, window, cx)))
    }

    /// + in the reply box: pick files to send with the next message.
    fn pick_reply_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(gpui::PathPromptOptions { files: true, directories: false, multiple: true, prompt: Some("Attach".into()) });
        cx.spawn_in(window, async move |this: WeakEntity<Self>, cx: &mut AsyncWindowContext| {
            if let Ok(Ok(Some(ps))) = paths.await {
                let _ = this.update(cx, |c, cx| {
                    c.reply_files.extend(ps);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// The files waiting to go with the next reply, each with an x.
    #[inline(never)]
    fn reply_files_el(&self, pal: &'static Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.reply_files.is_empty() {
            return None;
        }
        let mut row = div().id("reply-files").flex().flex_wrap().gap(px(6.));
        for (i, p) in self.reply_files.iter().enumerate() {
            let name = p.file_name().map_or_else(|| "file".into(), |n| n.to_string_lossy().to_string());
            row = row.child(
                div()
                    .id(("reply-file", i))
                    .h(px(26.))
                    .pl(px(8.))
                    .pr(px(4.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .rounded(px(radius::CONTROL))
                    .border_1()
                    .border_color(c(pal.line))
                    .bg(c(pal.inset))
                    .text_size(px(12.))
                    .text_color(c(pal.fg2))
                    .aria_label(name.clone())
                    .child(glyph("paperclip", 12., c(pal.fg3)))
                    .child(name)
                    .child(
                        div()
                            .id(("reply-file-x", i))
                            .size(px(18.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(radius::TAG))
                            .cursor_pointer()
                            .hover(|d| d.bg(c(pal.hover)))
                            .aria_label("Remove")
                            .child(glyph("x", 11., c(pal.fg3)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if i < this.reply_files.len() {
                                    this.reply_files.remove(i);
                                }
                                cx.notify();
                            })),
                    )
                    .test_support(),
            );
        }
        Some(row.test_support().into_any_element())
    }

    /// What a send carries from the composer's mode (Ask · Plan · Act).
    pub(super) fn mode_ctx(&self) -> Ctx {
        let mut c = ctx(self.plan);
        c.ask = self.ask && !self.plan;
        c
    }
}

/// The user's agents (familiars and their crews), opened once.
pub(super) fn agents() -> Arc<backspace_core::agents::Agents> {
    static A: std::sync::OnceLock<Arc<backspace_core::agents::Agents>> = std::sync::OnceLock::new();
    A.get_or_init(|| Arc::new(backspace_core::agents::Agents::open(Prefs::data_dir().join("agents")))).clone()
}

/// What the coding CLIs may do without asking (the `cli_permission` pref), as the board's trust
/// chip names it: "edits" is Ask first, "auto" Approve routine, "full" Full access.
pub(super) const TRUST: [(&str, &str); 3] = [("edits", "Ask first"), ("auto", "Approve routine"), ("full", "Full access")];

pub(super) fn trust_label(p: &Prefs) -> &'static str {
    TRUST.iter().find(|(k, _)| *k == p.cli_permission).map_or("Ask first", |(_, l)| l)
}

/// The open-in split button's targets; its left half repeats the last one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum OpenIn {
    Folder,
    Editor,
}

impl OpenIn {
    pub(super) const ALL: [OpenIn; 2] = [OpenIn::Folder, OpenIn::Editor];
    pub(super) fn label(self) -> &'static str {
        match self {
            OpenIn::Folder => if cfg!(target_os = "macos") { "Show in Finder" } else { "Show in Explorer" },
            OpenIn::Editor => "Open in VS Code",
        }
    }
}

impl Cauldron {
    /// A new stream that starts with this one up to and including reply `msg`, opened at once.
    pub(super) fn branch_reply(&mut self, thread: &str, msg: &str, cx: &mut Context<Self>) {
        let Some((_, chats)) = self.core.as_ref() else { return };
        match chats.branch(thread, msg) {
            Ok(b) => {
                self.refresh();
                self.open_thread(b.id);
            }
            Err(e) => self.send_error = Some(e.to_string()),
        }
        cx.notify();
    }

    /// The stream's navigator (ChatGPT's, Charles 22 Nov 23:17Z): one dash per turn, evenly
    /// spaced, on the thread's left and centred on it, `MAP_GAP` from the card's edge and from the
    /// messages. At rest the dashes are faint and the turn being read is lit and longer. Under the
    /// pointer it sits on a halo of the card's colour and the dashes widen; the dash under the
    /// pointer shows its prompt and the start of the reply in a card beside it, and a click scrolls
    /// to that turn.
    #[inline(never)]
    fn stream_map(&self, turns: &[Turn], top_pad: f32, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let open = self.map_hover;
        let sh = &self.transcript_scroll;
        let vb = sh.bounds();
        let view_h = f32::from(vb.size.height);
        let view_top = -f32::from(sh.offset().y);
        // Where each turn starts in the whole stream; a turn not laid out yet reads as its
        // neighbour's place, which only matters for the lit dash.
        let starts: Vec<f32> = turns.iter().map(|t| sh.bounds_for_item(t.row).map_or(f32::MAX, |b| f32::from(b.origin.y - vb.origin.y))).collect();
        let now = current_turn(&starts, view_top, view_h);
        let step = map_step(turns.len(), view_h - 48.);
        let rail = step * turns.len() as f32;
        let pad = if open { 8. } else { 6. };
        let w = if open { MAP_OPEN_W } else { MAP_W };
        let mut col = div().relative().w(px(w)).h(px(rail));
        for (k, turn) in turns.iter().enumerate() {
            let row = turn.row;
            let lit = k == now;
            let picked = open && self.map_pick == Some(k);
            let long = match (lit || picked, open) {
                (true, true) => w,
                (true, false) => w,
                (false, true) => w - 6.,
                (false, false) => w - 4.,
            };
            let ink = if lit || picked { c(pal.fg) } else { ca(pal.fg4, if open { 0.8 } else { 0.55 }) };
            col = col.child(
                div()
                    .id(("tick", k))
                    .absolute()
                    .top(px(step * k as f32))
                    .h(px(step))
                    .left_0()
                    .w(px(w))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .aria_label(format!("Turn {}", k + 1))
                    .aria_selected(lit)
                    .on_hover(cx.listener(move |this, h: &bool, _, cx| {
                        if *h {
                            this.map_pick = Some(k);
                        } else if this.map_pick == Some(k) {
                            this.map_pick = None;
                        }
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let at = start_of(this, row);
                        this.transcript_scroll.set_offset(point(px(0.), px(-(at - 8.).max(0.))));
                        // The jump lands after this frame is built: build every message.
                        *this.transcript_fit.borrow_mut() = None;
                        cx.notify();
                    }))
                    .child(div().h(px(2.)).w(px(long)).rounded(px(1.)).bg(ink))
                    .test_support(),
            );
        }
        let bg = super::backdrop::card_bg(false, pal);
        let top = top_pad + (view_h - rail) / 2. - pad;
        let mut el = div()
            .id("ticks")
            .absolute()
            .left(px(MAP_GAP - pad))
            .top(px(top))
            .p(px(pad))
            .rounded(px(10.))
            .aria_label("Turns in this stream")
            .when_live(open, |d| {
                d.bg(bg.opacity(0.86)).shadow(vec![BoxShadow { color: bg.opacity(0.9), offset: point(px(0.), px(0.)), blur_radius: px(22.), spread_radius: px(10.), inset: false }, BoxShadow { color: hsla(0., 0., 0., 0.12), offset: point(px(0.), px(6.)), blur_radius: px(18.), spread_radius: px(-6.), inset: false }])
            })
            .on_hover(cx.listener(|this, h: &bool, _, cx| {
                if this.map_hover != *h {
                    this.map_hover = *h;
                    if !*h {
                        this.map_pick = None;
                    }
                    cx.notify();
                }
            }))
            .child(col);
        // The card for the dash under the pointer: its prompt, then how the reply starts.
        if let Some(t) = self.map_pick.filter(|_| open).and_then(|k| turns.get(k).map(|t| (k, t))) {
            let (k, t) = t;
            let title = if t.prompt.is_empty() { "Start of the stream".to_string() } else { t.prompt.clone() };
            let mut card = div()
                .id("map-card")
                .absolute()
                .left(px(w + pad * 2. + 6.))
                .top(px(pad + step * k as f32 + step / 2. - 22.))
                .w(px(340.))
                .px(px(14.))
                .py(px(10.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .rounded(px(12.))
                .bg(super::well_fill(self.painting, pal, 1.0))
                .border_1()
                .border_color(c(pal.line))
                .shadow(super::lift(super::Lift::Well, pal))
                .child(div().text_size(px(13.)).line_height(px(18.)).font_weight(FontWeight::SEMIBOLD).text_color(c(pal.fg)).truncate().child(title));
            if !t.reply.is_empty() {
                card = card.child(div().text_size(px(12.5)).line_height(px(18.)).max_h(px(36.)).overflow_hidden().text_color(c(pal.fg3)).child(t.reply.clone()));
            }
            el = el.child(card.test_support());
        }
        el.test_support().into_any_element()
    }
}

/// Where transcript row `row` starts in the whole stream, from last frame's layout.
fn start_of(this: &Cauldron, row: usize) -> f32 {
    let sh = &this.transcript_scroll;
    let vb = sh.bounds();
    sh.bounds_for_item(row).map_or(0., |b| f32::from(b.origin.y - vb.origin.y))
}

/// The navigator's width at rest and under the pointer, and the space on each side of it at rest.
pub(super) const MAP_W: f32 = 12.;
const MAP_OPEN_W: f32 = 20.;
pub(super) const MAP_GAP: f32 = 10.;

/// One turn of a stream for the navigator: the row its prompt is on, the prompt's first line and
/// the first line of what came back.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Turn {
    pub row: usize,
    pub prompt: String,
    pub reply: String,
}

/// The stream's turns: each of your messages starts one, and the replies after it belong to it.
/// Replies before your first message make a turn of their own with no prompt.
pub(super) fn turns(rows: &[(bool, &str)]) -> Vec<Turn> {
    let mut out: Vec<Turn> = Vec::new();
    for (i, (mine, text)) in rows.iter().enumerate() {
        if *mine || out.is_empty() {
            out.push(Turn { row: i, prompt: if *mine { gist(text) } else { String::new() }, reply: String::new() });
            if *mine {
                continue;
            }
        }
        let t = out.last_mut().expect("pushed above");
        if t.reply.is_empty() {
            t.reply = gist(text);
        }
    }
    out
}

/// A message's first line that says something, without its Markdown marks, at most 160 chars.
fn gist(text: &str) -> String {
    let line = text
        .lines()
        .map(|l| l.trim().trim_start_matches(['#', '>', '-', '*', '+', ' ']).trim())
        .find(|l| !l.is_empty() && !l.starts_with("```"))
        .unwrap_or("");
    let plain: String = line.replace("**", "").replace('`', "");
    if plain.chars().count() > 160 {
        format!("{}…", plain.chars().take(159).collect::<String>())
    } else {
        plain
    }
}

/// The turn being read: the last one that starts above a line a third of the way down the view.
/// `starts` are in stream order; one not laid out is `f32::MAX`.
pub(super) fn current_turn(starts: &[f32], view_top: f32, view_h: f32) -> usize {
    let line = view_top + view_h / 3.;
    starts.iter().rposition(|s| *s <= line).unwrap_or(0)
}

/// The space between dashes: 10px, closer when that would not fit `room`, never under 4px.
pub(super) fn map_step(n: usize, room: f32) -> f32 {
    if n == 0 {
        return 10.;
    }
    (room / n as f32).clamp(4., 10.)
}

/// The branch checked out in `dir`, from `.git/HEAD`; None outside a repo or on a detached HEAD.
pub(super) fn branch(dir: &str) -> Option<String> {
    let head = std::fs::read_to_string(std::path::Path::new(dir).join(".git").join("HEAD")).ok()?;
    head.trim().strip_prefix("ref: refs/heads/").map(str::to_string)
}

/// Efforts the chip cycles through; None is Auto, the CLI's own default.
pub(super) const EFFORTS: [Option<&str>; 5] = [None, Some("low"), Some("medium"), Some("high"), Some("max")];

/// `a` mixed toward `b` by `t`, as CSS `color-mix(in srgb, b t, a)`.
/// An overlay `a` mixes its alpha toward `b`'s full opacity too.
pub(super) fn mix(a: impl Into<Rgba>, b: Rgb, t: f32) -> Hsla {
    let Rgba(a, al) = a.into();
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    c(Rgba(Rgb(m(a.0, b.0), m(a.1, b.1), m(a.2, b.2)), al + (1.0 - al) * t))
}

/// Each finished reply's steps, read from its trace once (render never touches the disk).
/// Adds step lines for replies not yet in `map`. A saved trace never changes, so each one is
/// read once per thread load, not on every core poke.
fn fill_steps(chats: &Chats, t: Option<&Thread>, map: &mut std::collections::HashMap<String, Vec<String>>) {
    for m in t.into_iter().flat_map(|t| t.messages.iter()).filter(|m| m.role != Role::User) {
        if map.contains_key(&m.id) {
            continue;
        }
        if let Some(tr) = m.trace.as_ref().and_then(|id| chats.trace(id)) {
            map.insert(m.id.clone(), steps(&tr, !m.thinking.is_empty()));
        }
    }
}

impl Cauldron {
    /// Opens a thread in the main card. Reading it through core marks it read.
    pub(super) fn open_thread(&mut self, id: String) {
        self.usage_page = false;
        self.section_page = false;
        let Some((_, chats)) = &self.core else { return };
        self.thread = chats.thread(&id);
        self.steps.clear();
        self.term_cache.clear();
        fill_steps(chats, self.thread.as_ref(), &mut self.steps);
        self.term_blocks = super::terminal::blocks(chats, self.thread.as_ref(), &mut self.term_cache);
        self.term_scroll.scroll_to_bottom();
        self.familiar = None;
        self.coordinator = Some(self.thread.as_ref().map_or_else(|| "Thread".into(), |t| t.title.clone().into()));
        self.agents.clear();
        self.idle.clear();
        self.active = 0;
        self.selected = Some(id.clone());
        if self.open.as_deref() != Some(id.as_str()) {
            self.diff_since = None;
            self.restore_ask = false;
        }
        // A stream opens the way it was left: its chat or its canvas (Charles, 24 Nov).
        if self.open.as_deref() != Some(id.as_str()) {
            let canvas = self.thread.as_ref().is_some_and(|t| t.view.as_deref() == Some("canvas") && super::boardview::is_coordinator(t));
            self.board.canvas = canvas;
            self.board.cfit = None;
            self.board.tray = false;
            self.board.lineage = None;
            self.board.swap = None;
        }
        self.open = Some(id);
        self.open_since = Some(std::time::Instant::now());
        self.send_error = None;
        self.threads = Threads::Ready(chats.list());
        self.sync_sides();
        self.board_follow();
        self.dock_refresh();
    }

    /// Re-reads the list and the open thread from core.
    pub(super) fn refresh(&mut self) {
        if let Some((_, chats)) = &self.core {
            self.threads = Threads::Ready(chats.list());
            if let Some(id) = &self.open {
                self.thread = chats.peek(id);
                fill_steps(chats, self.thread.as_ref(), &mut self.steps);
                self.term_blocks = super::terminal::blocks(chats, self.thread.as_ref(), &mut self.term_cache);
            }
        }
        self.sync_sides();
        self.board_follow();
        self.dock_refresh();
    }

    /// Keeps the view current: core pokes `changes` whenever a thread changes.
    pub(super) fn watch(&mut self, changes: async_channel::Receiver<()>, cx: &mut Context<Self>) {
        self.watch = Some(cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            while changes.recv().await.is_ok() {
                if this
                    .update(cx, |c, cx| {
                        c.refresh();
                        c.drain_queues();
                        c.news_tick(cx);
                        c.auto_panel(cx);
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));
    }

    /// Every second, off the UI thread: start the sub-agents streams asked for (`delegate`)
    /// and deliver letters between streams, then start whatever waits for a free stream. Every
    /// 30 s, run the familiars' automations that are due.
    pub(super) fn pump(&mut self, cx: &mut Context<Self>) {
        let Some((_, chats)) = self.core.as_ref() else { return };
        let chats = chats.clone();
        let mut tick = 0u32;
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| loop {
            cx.background_executor().timer(std::time::Duration::from_secs(1)).await;
            if this.update(cx, |_, _| ()).is_err() {
                break;
            }
            let c = chats.clone();
            // Automations (automations.rs) are checked every 30 s while the app is open.
            tick = tick.wrapping_add(1);
            let due = tick % 30 == 0;
            let ran = cx
                .background_executor()
                .spawn(async move {
                    c.pump(ctx(false));
                    if due {
                        // A snoozed stream whose time is up comes back needing you.
                        c.wake_snoozed(backspace_core::chat::now_ms());
                        // An agent's finished sessions get a name from what was said in them.
                        c.name_sessions(backspace_core::chat::now_ms(), ctx(false));
                        backspace_core::automations::tick(&c, &agents(), || ctx(false))
                    } else {
                        0
                    }
                })
                .await;
            if ran > 0 {
                let _ = this.update(cx, |c, cx| {
                    c.load_automations();
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub(super) fn busy(&self) -> bool {
        match (&self.core, &self.open) {
            (Some((_, chats)), Some(id)) => chats.is_busy(id),
            _ => false,
        }
    }

    /// Sends the composer's text to the open thread; a refusal shows under the composer.
    pub(super) fn send_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // What you send lands in the newest session: show that one.
        self.session_pick = None;
        let (Some(id), Some((st, _))) = (self.open.clone(), self.composer.as_ref()) else { return };
        let st = st.clone();
        let mut text = st.read(cx).value().trim().to_string();
        if text.is_empty() && self.reply_files.is_empty() {
            return;
        }
        // A slash command runs here; some send a prompt in its place.
        if let Some(out) = self.run_slash(&text.clone(), window, cx) {
            match out {
                Some(t) => text = t,
                None => {
                    st.update(cx, |s, cx| s.set_value("", window, cx));
                    self.refresh();
                    cx.notify();
                    return;
                }
            }
        }
        // A new stream with no folder goes where its first ask points, as the new stream's card
        // does. Never after its first turn (that would drop the CLI's session) or a pick by hand.
        if let Some(dir) = self.thread.as_ref().filter(|t| t.id == id && self.auto_folder_open(t)).and_then(|_| super::newthread::auto_folder(&text, &Prefs::load().projects)) {
            self.point_stream_at(&id, Some(dir));
        }
        // While the stream works, the message queues on top of the box (queue.rs) instead of
        // being refused; it goes when the turn ends, or at once with Send now.
        if self.busy() {
            let files = std::mem::take(&mut self.reply_files);
            self.queued.entry(id).or_default().push(super::queue::Queued { text, files, reply_to: self.crew.quote.take().map(|q| q.id) });
            self.send_error = None;
            st.update(cx, |s, cx| s.set_value("", window, cx));
            cx.notify();
            return;
        }
        // The files added with + go along (read first, so a bad one sends nothing).
        let answers = self.crew.quote.as_ref().map(|q| q.id.clone());
        let sent = self.send_with_files(&id, &text, &self.reply_files, answers);
        // Sending again after a Stop lets the stream's queue go on after this turn.
        if sent.is_ok() {
            self.queue_paused.remove(&id);
        }
        match sent {
            Ok(()) => {
                self.send_error = None;
                self.crew.quote = None;
                self.reply_files.clear();
                st.update(cx, |s, cx| s.set_value("", window, cx));
            }
            Err(e) => self.send_error = Some(e.to_string()),
        }
        self.refresh();
        cx.notify();
    }

    /// Whether an open stream's folder still follows what is typed: no folder, no turn yet, and
    /// none picked by hand in its header.
    pub(super) fn auto_folder_open(&self, t: &Thread) -> bool {
        t.project.is_none() && t.messages.is_empty() && !self.start.reply_forced.contains(&t.id)
    }

    /// Points a stream at a folder from its shell's "Looking at" menu, or the folder its first
    /// ask named. The CLI's session starts fresh there (`Chats::set_project`).
    pub(super) fn point_stream_at(&mut self, id: &str, project: Option<String>) {
        if let Some(dir) = &project {
            let mut prefs = Prefs::load();
            prefs.touch_project(dir);
            prefs.save();
        }
        let res = self.core.as_ref().map(|(_, chats)| chats.set_project(id, project.clone()));
        match res {
            Some(Err(e)) => self.send_error = Some(format!("Couldn't set the folder: {e}")),
            _ => {
                if let Some(t) = self.thread.as_mut().filter(|t| t.id == id) {
                    t.project = project;
                }
            }
        }
    }

    /// The shell around an open stream's box (Tuff UI's Shell, as on the new stream's card,
    /// Charles 9 Dec): the house button's face and lift, a header "Looking at" the stream's folder
    /// with where it runs on the right, and the dither in the frame near the pointer. Its own
    /// frame keeps `thread_view`'s stack small (debug tests overflowed).
    #[inline(never)]
    fn reply_shell(&self, t: &Thread, composer: Stateful<Div>, ctx_bar: Option<impl IntoElement>, short: bool, pal: &'static Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        if self.crew.on {
            return self.crew_shell(t, composer, pal, cx);
        }
        let (fg, fg2, fg3) = (c(pal.fg), c(pal.fg2), c(pal.fg3));
        let input = self.composer.as_ref().expect("made in render").0.clone();
        let typed = input.read(cx).value().to_string();
        let auto = self.auto_folder_open(t).then(|| super::newthread::auto_folder(&typed, &Prefs::load().projects)).flatten();
        let shown = t.project.clone().or_else(|| auto.clone());
        let folder_name = shown.as_deref().map_or_else(|| "Cauldron workspace".to_string(), |p| p.rsplit(['/', '\\']).find(|s| !s.is_empty()).unwrap_or(p).to_string());
        // Once a stream has started its folder is fixed (Charles, 9 Dec): its CLI session lives there.
        let locked = !t.messages.is_empty();
        let menu_open = self.start.reply_folder_menu && !locked;
        let folder = div()
            .id("reply-folder")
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
            .when(!locked, |d| d.cursor_pointer().hover(|d| d.bg(c(pal.hover))))
            .aria_label(folder_name.clone())
            .aria_description(if locked { "Fixed once the stream has started" } else if auto.is_some() { "Picked from what you type; click to choose" } else { "Click to choose the folder" })
            .aria_expanded(menu_open)
            .child(div().flex_none().text_color(fg3).child("Looking at"))
            .child(div().min_w_0().truncate().text_color(fg).child(folder_name))
            .when(!locked, |d| {
                d.child(glyph("chevron-down", 12., fg3)).on_click(cx.listener(|this, _, _, cx| {
                    this.start.reply_folder_menu = !this.start.reply_folder_menu;
                    cx.notify();
                }))
            })
            .when(menu_open, |d| d.child(deferred(div().absolute().bottom(px(30.)).left_0().child(self.folder_menu(Some((t.id.clone(), t.project.clone())), pal, cx))).with_priority(3)))
            .test_support();
        let head = (!short).then(|| {
            div()
                .id("reply-head")
                .h(px(36.))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(10.))
                .pl(px(12.))
                .pr(px(10.))
                .child(super::newthread::grid_mark(fg2))
                .child(folder)
                .when(auto.is_some(), |d| d.child(div().flex_none().text_size(px(11.)).text_color(fg3).child("auto")))
                .child(div().flex_1())
                .children(ctx_bar)
                .test_support()
        });
        let glow = self.start.reply_glow.clone();
        let ink = pal.fg;
        let dots = canvas(
            move |b, _, _| {
                glow.set((Some(b), glow.get().1));
                b
            },
            move |b, _, window, _| super::newthread::dot_edge(window, b, window.mouse_position(), ink),
        )
        .absolute()
        .inset_0();
        div()
            .id("composer")
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .w_full()
            .max_w(px(REPLY_W))
            .mx_auto()
            .button_face(pal)
            .shadow(super::lift(super::Lift::Button, pal))
            .rounded(px(super::newthread::CARD_R))
            .px(px(6.))
            .pb(px(6.))
            .when(short, |d| d.pt(px(6.)))
            .aria_label("Message the coordinator")
            // Repaint the dither while the pointer is near the shell, and once as it leaves.
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| {
                let (b, was) = this.start.reply_glow.get();
                let near = b.is_some_and(|b| super::newthread::near_card(b, e.position));
                if near || was {
                    this.start.reply_glow.set((b, near));
                    cx.notify();
                }
            }))
            .on_hover(cx.listener(|this, h: &bool, _, cx| {
                if !*h {
                    let (b, _) = this.start.reply_glow.get();
                    this.start.reply_glow.set((b, false));
                    cx.notify();
                }
            }))
            .child(dots)
            // Queued messages sit on top, inside the shell (Charles, 10 Dec: "a notch on top ...
            // connected to the chat box").
            .children(self.queue_el(t, pal, cx))
            .children(head)
            .child(composer.test_support())
    }

    /// The composer's input, made once with the window it lives in.
    pub(super) fn ensure_composer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.composer.is_some() {
            return;
        }
        let st = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 8).submit_on_enter(true).placeholder(super::newthread::REPLY_PLACEHOLDER));
        let sub = cx.subscribe_in(&st, window, |this, _, ev: &InputEvent, window, cx| match ev {
            InputEvent::PressEnter { shift: false, .. } => {
                if !this.slash_enter(window, cx) {
                    this.send_composer(window, cx);
                }
            }
            InputEvent::Change => {
                this.slash_closed = false;
                this.slash_sel = 0;
                cx.notify();
            }
            _ => {}
        });
        self.composer = Some((st, sub));
    }

    /// The main card's content: the open thread, a 1:1, or what stands in for them.
    pub(super) fn card_body(&self, pal: &'static Palette, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let fg3 = c(pal.fg3);
        let centred = |id: &'static str, title: String, body: &'static str| {
            div()
                .id(id)
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(4.))
                .aria_label(title.clone())
                .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(c(pal.fg2)).child(title))
                .child(div().text_size(px(12.)).text_color(fg3).child(body))
                .test_support()
                .into_any_element()
        };
        if self.active > 0 {
            let name = self.agents.get(self.active - 1).map_or_else(String::new, |a| a.name.to_string());
            // ponytail: agent tabs are the debug fixture until core lists a thread's agents (THREAD-STATE.md).
            return centred("one-to-one", format!("1:1 with {name}"), "Agent 1:1 transcripts come with core's per-thread agents.");
        }
        match (&self.open, &self.thread) {
            // A coordinator stream has Chat | Board (Charles, 22 Nov); a side stream has the chat only.
            (Some(_), Some(t)) if super::boardview::is_coordinator(t) => self.coordinator_body(t, pal, cx),
            (Some(_), Some(t)) => self.thread_view(t, pal, cx),
            (Some(_), None) => centred("thread-gone", "This thread is no longer here".into(), "It was deleted, or its file could not be read."),
            (None, _) if self.crew.form.is_some() => self.crew_form_view(pal, cx),
            (None, _) if self.start.captain.is_some() => self.captain_view(pal, cx),
            (None, _) if self.first_run() => self.welcome(pal, cx),
            (None, _) => self.new_thread_view(pal, window, cx),
        }
    }

    /// A failed reply (design system: status is a glyph plus a word; Charles, 21 Nov: the raw red
    /// CLI text was hard to read). The cause in one sentence, a hint when the cause is known, the
    /// fix first (Change model opens this stream's model picker), Retry, and the CLI's own output
    /// folded under Show output.
    #[allow(clippy::too_many_arguments)]
    fn failure_card(&self, i: usize, msg_id: &str, e: &str, last: bool, thread_id: &str, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let f = failure(e);
        let (fg, fg2, fg3, bad) = (c(pal.fg), c(pal.fg2), c(pal.fg3), c(pal.bad));
        let shown = self.err_open.contains(msg_id);
        let mut card = div()
            .id(("msg-error", i))
            .max_w(px(560.))
            .flex()
            .flex_col()
            .rounded(px(radius::PANEL))
            .border_1()
            .border_color(c(pal.line_strong))
            .bg(super::well_fill(false, pal, 1.0))
            .shadow(super::lift(super::Lift::Well, pal))
            .overflow_hidden()
            .aria_label(e.to_string())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .px(px(12.))
                    .pt(px(9.))
                    .pb(px(if f.hint.is_some() { 4. } else { 9. }))
                    .text_size(px(13.))
                    .child(glyph("x", 14., bad))
                    .child(div().flex_none().font_weight(FontWeight::MEDIUM).text_color(bad).child("Failed"))
                    .child(div().id(("msg-error-reason", i)).flex_1().min_w_0().text_color(fg).child(f.reason.clone()).test_support())
                    .when_some(f.code.clone(), |d, code| d.child(div().flex_none().font_family(crate::ui::SANS_MONO).text_size(px(11.5)).text_color(fg3).child(code))),
            )
            .when_some(f.hint, |d, h| d.child(div().pl(px(34.)).pr(px(12.)).pb(px(10.)).text_size(px(12.5)).line_height(px(18.)).text_color(fg2).child(h)));
        let btn = |id: (&'static str, usize), label: &'static str, primary: bool| {
            div()
                .id(id)
                .h(px(26.))
                .px(px(10.))
                .flex()
                .items_center()
                .rounded(px(radius::INNER))
                .text_size(px(12.5))
                .cursor_pointer()
                .shadow(super::lift(super::Lift::Button, pal))
                .aria_label(label)
                .when(primary, |d| d.bg(c(pal.accent)).text_color(c(pal.on_accent)).hover(|d| d.bg(c(pal.accent_hover))))
                .when(!primary, |d| d.border_1().border_color(c(pal.line_strong)).text_color(fg).hover(|d| d.bg(c(pal.hover))))
                .child(label)
        };
        let mut row = div().flex().items_center().gap(px(6.)).pl(px(34.)).pr(px(12.)).pb(px(10.));
        if last {
            let tid = thread_id.to_string();
            row = row
                .child(
                    btn(("change-model", i), "Change model", true)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.start.route_menu = Some(super::subs::PickFor::Thread(tid.clone()));
                            cx.notify();
                        }))
                        .test_support(),
                )
                .child(
                    btn(("retry", i), "Retry", false)
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let (Some(id), Some((_, chats))) = (this.open.clone(), this.core.as_ref()) {
                                // A retry of a Plan reply stays a plan in core; nothing to add here.
                                if let Err(e) = chats.retry(&id, ctx(false)) {
                                    this.send_error = Some(e.to_string());
                                }
                            }
                            this.refresh();
                            cx.notify();
                        }))
                        .test_support(),
                );
        }
        if !f.output.is_empty() {
            let mid = msg_id.to_string();
            row = row.child(
                div()
                    .id(("show-output", i))
                    .h(px(26.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .rounded(px(radius::INNER))
                    .text_size(px(12.5))
                    .text_color(fg3)
                    .cursor_pointer()
                    .hover(|d| d.bg(c(pal.hover)).text_color(fg2))
                    .aria_label(if shown { "Hide output" } else { "Show output" })
                    .child(glyph(if shown { "chevron-down" } else { "chevron-right" }, 12., fg3))
                    .child(if shown { "Hide output" } else { "Show output" })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.err_open.remove(&mid) {
                            this.err_open.insert(mid.clone());
                        }
                        cx.notify();
                    }))
                    .test_support(),
            );
        }
        card = card.child(row);
        if shown {
            card = card.child(
                div()
                    .id(("error-output", i))
                    .border_t_1()
                    .border_color(c(pal.line))
                    .px(px(12.))
                    .py(px(8.))
                    .font_family(crate::ui::SANS_MONO)
                    .text_size(px(11.5))
                    .line_height(px(17.))
                    .text_color(fg3)
                    .children(f.output.iter().map(|l| div().child(l.clone())))
                    .test_support(),
            );
        }
        card.test_support().into_any_element()
    }

    pub(super) fn thread_view(&self, t: &Thread, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let (fg, fg2, fg3) = (c(pal.fg), c(pal.fg2), c(pal.fg3));
        // The transcript fades in over the second half of the carry after a thread opens.
        let now = std::time::Instant::now();
        let now_ms = super::ledger::now_ms();
        let open_k = self.open_since.map_or(1.0, |t0| cauldron_chrome::motion::fade_in(crate::motion::run(now, t0, cauldron_chrome::motion::time::CARRY)));
        let bubble_k = self.bubble_since.map_or(1.0, |t0| crate::motion::run(now, t0, cauldron_chrome::motion::time::CARRY));
        let mut msgs = div()
            .id("transcript")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.transcript_scroll)
            .flex()
            .flex_col()
            .gap(px(12.))
            .opacity(open_k)
            // A new press starts a new selection; letting go shows the bar for what got selected.
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                if this.sel.take().is_some() {
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, ev: &MouseUpEvent, window, cx| this.note_selection(ev.position, window, cx)));
        let ls = self.session_slice(t, lines(t));
        // Keep the newest message in view when a thread opens or grows, in a short pane too.
        let seen = Some((t.id.clone(), ls.len()));
        // While a reply grows, keep following it, unless the reader scrolled up.
        let at_bottom = -self.transcript_scroll.offset().y >= self.transcript_scroll.max_offset().y - px(40.);
        let growing = ls.last().is_some_and(|l| live(l.status).is_some());
        // A picture or a card adds more at once than the slack above: it counts as at the bottom when
        // it was there before the growth, up to a moment after the reply ends, when its cards land.
        let max = self.transcript_scroll.max_offset().y;
        let (was, live_at) = self.crew.tail.get();
        let live_at = if growing { Some(std::time::Instant::now()) } else { live_at.filter(|t| t.elapsed().as_millis() < 1500) };
        self.crew.tail.set((max, live_at));
        let pushed = self.crew.on && live_at.is_some() && max > was && -self.transcript_scroll.offset().y >= was - px(40.);
        if *self.transcript_seen.borrow() != seen || (growing && at_bottom) || pushed {
            self.transcript_scroll.scroll_to_bottom();
            *self.transcript_seen.borrow_mut() = seen;
        }
        // In a narrow or short pane the view tightens and drops what is secondary, so nothing
        // overlaps: less padding under 360px, no cost line under 260px, no composer chips under 160px (Send stays).
        let (bw, bh) = self.thread_box.get();
        let narrow = bw > 0.0 && bw < 360.0;
        // The Crew's big bunny, where the newest reply can leave it room.
        let bunny = self.crew.on && bw >= 480.0 && !(bh > 0.0 && bh < 440.0);
        let beside = (bw - 36.0).min(REPLY_W) - super::crew::BUNNY - 22.0;
        let short = bh > 0.0 && bh < 260.0;
        let tiny = bh > 0.0 && bh < 160.0;
        // The newest of the user's bubbles rises into place (a rise and fade, not a carry from
        // the composer box).
        let fresh_mine = ls.iter().rposition(|l| l.mine);
        if ls.is_empty() && self.crew.on {
            let (coat, name) = self.bunny_now().map_or((0, "Chief".to_string()), |k| (k.coat, k.name));
            msgs = msgs.child(super::pagekit::blank(super::pagekit::Blank { id: "thread-empty", coat, face: super::crew::Face::Curious, title: &format!("{name} is listening"), body: "Say what you want done below. It keeps this chat, its folder and what it learns here." }, None, pal));
        } else if ls.is_empty() {
            msgs = msgs.child(
                div()
                    .id("thread-empty")
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .pt(px(8.))
                    .aria_label("No messages yet")
                    .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(fg2).child("No messages yet"))
                    .child(div().text_size(px(12.)).text_color(fg3).child("Say what you want done below."))
                    .test_support(),
            );
        }
        let last = ls.len().saturating_sub(1);
        // This stream's side streams, each linked under the reply it branched off (Charles, 22 Nov).
        let sides: Vec<(u64, String, String)> = match (&self.threads, t.side_of.is_none()) {
            (Threads::Ready(v), true) => {
                let mut x: Vec<_> = v.iter().filter(|s| s.side_of.as_deref() == Some(t.id.as_str())).map(|s| (s.created, s.id.clone(), s.title.clone())).collect();
                x.sort();
                x
            }
            _ => Vec::new(),
        };
        let next_at: Vec<u64> = ls.iter().skip(1).map(|l| l.at).chain(std::iter::once(u64::MAX)).collect();
        // The scroll ticks' targets: one per response, by its row in the transcript.
        let map_turns = turns(&ls.iter().map(|l| (l.mine, l.text.as_str())).collect::<Vec<_>>());
        // Only the messages near the view are built: one further is drawn as an empty box of the
        // height it had last frame, so a scroll step in a long stream lays out a screenful, not
        // every message (26 ms at 240 messages before). The boxes are trusted only when last
        // frame drew this stream at this width with these messages and steps; otherwise every
        // message is built once, which measures them again.
        let n = ls.len();
        let vb = self.transcript_scroll.bounds();
        let fit = (t.id.clone(), f32::from(vb.size.width).round() as i32, n, self.steps.values().map(Vec::len).sum::<usize>());
        let measured = vb.size.height > px(0.) && self.transcript_fit.borrow().as_ref() == Some(&fit);
        *self.transcript_fit.borrow_mut() = Some(fit);
        let off = self.transcript_scroll.offset().y;
        let (lo, hi) = (vb.top() - off - vb.size.height, vb.bottom() - off + vb.size.height);
        for (i, l) in ls.into_iter().enumerate() {
            if measured && i + 1 < n && live(l.status).is_none() {
                if let Some(b) = self.transcript_scroll.bounds_for_item(i).filter(|b| b.bottom() < lo || b.top() > hi) {
                    msgs = msgs.child(div().id(("msg", i)).flex_none().w_full().h(b.size.height));
                    continue;
                }
            }
            let streaming = l.status == Status::Streaming && !cx.reduce_motion();
            let mut shown = if l.text.is_empty() { pending(l.status).unwrap_or("").to_string() } else { l.text.clone() };
            // The live paragraph, paced (see `pace`), with a caret at its end. It keeps its pace
            // after the reply ends or a step starts under it, until the drawing has caught up:
            // otherwise the rest would land all at once.
            let last_text = l.parts.iter().rposition(|p| matches!(p, super::ledger::Part::Text(_)));
            let candidate = if l.mine || cx.reduce_motion() {
                None
            } else if l.parts.is_empty() {
                (!l.text.is_empty()).then(|| (format!("{}:", l.id), l.text.clone()))
            } else {
                last_text.and_then(|j| match &l.parts[j] {
                    super::ledger::Part::Text(t) => Some((format!("{}:{j}", l.id), t.clone())),
                    _ => None,
                })
            };
            let growing = streaming && (l.parts.is_empty() || last_text == Some(l.parts.len() - 1));
            let tail = candidate.filter(|(key, text)| growing || self.paced.borrow().get(key).is_some_and(|p| p.shown < text.chars().count() || !p.marks.is_empty()));
            let mut fade_tail: Option<super::md::Tail> = None;
            let paced: Option<String> = tail.map(|(key, text)| {
                let total = text.chars().count();
                let mut map = self.paced.borrow_mut();
                // First seen: a short start is typed out from the top; a long one (a stream
                // opened mid-reply) is not replayed.
                let p = map.entry(key).or_insert_with(|| {
                    let start = if total < 600 { 0 } else { total };
                    Paced { n: start as f32, last: now_ms, shown: start, marks: Vec::new() }
                });
                p.n = pace(p.n, p.last, total, now_ms);
                p.last = now_ms;
                let since = p.marks.last().map_or(u64::MAX, |m| now_ms.saturating_sub(m.1));
                let next = chunk_end(&text, p.shown, p.n as usize, !growing || since > LONE_WORD_MS);
                if next > p.shown {
                    p.marks.push((p.shown, now_ms));
                    p.shown = next;
                }
                p.marks.retain(|m| now_ms.saturating_sub(m.1) < FADE_MS);
                if p.shown < total || !p.marks.is_empty() {
                    self.pace_behind.set(true);
                }
                let mut fade = [(0u32, 1.0f32); 6];
                for (slot, m) in fade.iter_mut().zip(p.marks.iter().rev().take(6)) {
                    let k = (now_ms.saturating_sub(m.1) as f32 / FADE_MS as f32).clamp(0.0, 1.0);
                    *slot = ((p.shown - m.0) as u32, k * (2.0 - k));
                }
                fade_tail = Some(super::md::Tail { now: now_ms, caret: c(pal.accent), fade });
                head(&text, p.shown).to_string()
            });
            if let (Some(p), true) = (&paced, l.parts.is_empty()) {
                shown = p.clone();
            }
            if let (true, Some(from)) = (l.mine && self.crew.on, t.messages.iter().find(|m| m.id == l.id).and_then(|m| m.author.as_deref()).and_then(|a| a.strip_prefix("tile:"))) {
                msgs = msgs.child(self.letter_el(i, from, &l, narrow, pal, cx).when(i == 0, |d| d.mt_auto()).test_support());
                continue;
            }
            if l.mine && self.crew.on {
                let k = if fresh_mine == Some(i) { bubble_k } else { 1.0 };
                let quoted = t.messages.iter().find(|m| m.id == l.id).and_then(|m| m.reply_to.as_ref()).and_then(|r| t.messages.iter().find(|m| &m.id == r)).map(|m| gist(&m.text));
                let words = div()
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .text_color(fg)
                    .child(super::seltext::SelText::new(SharedString::from(format!("sel-you-{}", l.id)), shown, Vec::new(), ca(pal.accent, 0.28)));
                msgs = msgs.child(
                    div()
                        .id(("msg", i))
                        .self_end()
                        // A short chat stands on the box, beside the bunny.
                        .when(i == 0, |d| d.mt_auto())
                        .relative()
                        .top(px(8. * (1. - k)))
                        .opacity(k)
                        .max_w(relative(if narrow { 0.92 } else { 0.7 }))
                        .mr(px(13.))
                        .aria_label(l.text.clone())
                        .child(super::crew::bubble(div(), true, pal).when_some(quoted, |d, q| d.child(div().flex().items_center().gap(px(6.)).pb(px(3.)).text_size(px(12.)).text_color(fg3).child(glyph("corner-up-left", 11., fg3)).child(div().min_w_0().truncate().child(q)))).child(words))
                        .child(div().absolute().right(px(-13.)).bottom(px(4.)).rounded_full().border_2().border_color(c(pal.panel)).child(self.crew_you(24.)))
                        .test_support(),
                );
                continue;
            }
            if l.mine {
                let k = if fresh_mine == Some(i) { bubble_k } else { 1.0 };
                msgs = msgs.child(
                    div()
                        .id(("msg", i))
                        .self_end()
                        .relative()
                        .top(px(8. * (1. - k)))
                        .opacity(k)
                        .max_w(relative(if narrow { 0.9 } else { 0.72 }))
                        .px(px(12.))
                        .py(px(8.))
                        // Design system: your words are a quiet fill, in the reading size.
                        .rounded(px(12.))
                        .map(|d| bubble(d, pal))
                        .text_size(px(14.))
                        .line_height(px(22.))
                        .text_color(fg)
                        .aria_label(l.text.clone())
                        // Your own words can be selected and copied too (Charles, 10 Dec), like a reply's.
                        .child(super::seltext::SelText::new(SharedString::from(format!("sel-you-{}", l.id)), shown, Vec::new(), ca(pal.accent, 0.28)))
                        .test_support(),
                );
                continue;
            }
            // ponytail: replies draw as plain text; markdown rendering is a later pass.
            // The full column, the composer's width (Charles, 21 Nov: "using the entire space").
            // The model above the reply (Tuff UI), with its maker's mark.
            let crew = self.crew.on;
            let who = self.reply_who(t.agent.as_deref(), pal).filter(|_| !crew);
            // In the Crew look the words are the bunny's own, in a bubble.
            let talk = |el: AnyElement| if crew { super::crew::bubble(div(), false, pal).self_start().max_w(relative(if narrow { 0.96 } else if bunny && i == last { 1. } else { 0.8 })).child(el).into_any_element() } else { el };
            let model_el = l.model.clone().filter(|_| !crew).map(|md| {
                let mark = super::logos::maker_mark(&md).or_else(|| super::logos::house_maker(&t.route.provider)).and_then(|n| super::logos::image(n, &pal.fg3.to_hex()));
                div()
                    .id(("reply-model", i))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .h(px(18.))
                    .text_size(px(11.5))
                    .text_color(fg3)
                    .aria_label(format!("Model: {md}"))
                    .when_some(mark, |d, m| d.child(img(m).size(px(12.)).flex_none()))
                    .child(md)
                    .test_support()
            });
            let mut say = div()
                .id(("msg", i))
                .group(SharedString::from(format!("say{i}")))
                // Room for the big bunny beside the newest reply.
                .when(crew && i == 0, |d| d.mt_auto())
                // A minimum lets the column squeeze it down to that, so it must not shrink.
                .when(bunny && i == last, |d| d.flex_none().min_h(px(super::crew::ledge())).max_w(px(beside)))
                .flex()
                .flex_col()
                .gap(px(6.))
                .when(who.is_some() || model_el.is_some(), |d| d.child(div().flex().items_center().gap(px(8.)).children(who).children(model_el)))
                .aria_label(if l.text.is_empty() { shown.clone() } else { l.text.clone() })
                .when_some(self.steps.get(&l.id).filter(|s| !s.is_empty() && l.parts.is_empty()), |d, st| {
                    let mut col = div().id(("steps", i)).flex().flex_col().gap(px(2.)).aria_label(st.join(", "));
                    for (j, s) in st.iter().enumerate() {
                        col = col.child(div().flex().items_center().gap(px(8.)).h(px(20.)).text_size(px(12.5)).text_color(fg3).child(div().size(px(16.)).flex_none().flex().items_center().justify_center().child(glyph("check", 13., fg3))).child(div().id(format!("step-text-{i}-{j}")).child(s.clone()).test_support()));
                    }
                    d.child(col.test_support())
                })
                .when_live(l.parts.is_empty() && (!l.text.is_empty() || live(l.status).is_none()), |d| {
                    if l.text.is_empty() {
                        d.child(div().text_size(px(14.)).line_height(px(22.)).text_color(fg3).child(shown.clone()))
                    } else {
                        d.child(talk(self.md_el(&shown, &l.id, fade_tail, l.at, pal, cx)))
                    }
                })
                .when_some(live(l.status).filter(|_| l.parts.is_empty()), |d, label| {
                    let label = l.wait.clone().unwrap_or_else(|| label.to_string());
                    d.child(status_line(i, label, l.status == Status::Streaming && l.wait.is_none(), (l.status == Status::Sending).then_some(l.at), now_ms, cx.reduce_motion(), pal))
                });
            // Between steps nothing else moves (the model is reading what a tool gave back), so a
            // live reply whose last part is a finished step says it is thinking; a retry the CLI
            // waits on says that instead, in the same one line, updated in place.
            // Thinking / Acting (activity.rs): the steps and the asides between them fold into a
            // line each run of them; only the answer, and what carries a card, comes out in full.
            let arranged = super::activity::arrange(&l.parts);
            let last_is_group = matches!(arranged.last(), Some(super::activity::Shown::Group(_)));
            let running = live(l.status).is_some();
            // A retry the CLI waits on, with the answer already under way, still says so below it.
            let tail_line = (!l.parts.is_empty() && running && !last_is_group && l.wait.is_some()).then(|| l.wait.clone().unwrap_or_default());
            let n_shown = arranged.len();
            for (g, sh) in arranged.into_iter().enumerate() {
                say = match sh {
                    super::activity::Shown::Text(j) => {
                        let t = match &l.parts[j] {
                            super::ledger::Part::Text(t) => t,
                            _ => continue,
                        };
                        let live_tail = paced.as_ref().filter(|_| Some(j) == last_text);
                        say.child(div().id(("part", i * 1000 + j)).when(crew, |d| d.flex().flex_col()).child(talk(self.md_el(live_tail.unwrap_or(t), &format!("{}:{j}", l.id), live_tail.and(fade_tail), l.at, pal, cx))))
                    }
                    super::activity::Shown::Group(ix) => {
                        let ps: Vec<&super::ledger::Part> = ix.iter().map(|&j| &l.parts[j]).collect();
                        say.child(self.activity_el(&ps, running && g + 1 == n_shown, l.wait.as_deref(), now_ms, pal, cx))
                    }
                };
            }
            // Previews: an app it has running (as soon as it runs), the pictures it made.
            if let Some(pv) = self.previews_el(i, &l.parts, &l.text, l.at..next_at.get(i).copied().unwrap_or(u64::MAX), pal, cx) {
                say = say.child(pv);
            }
            // Link previews under a finished reply, once its text has all been drawn.
            if live(l.status).is_none() && paced.is_none() && !l.text.is_empty() {
                if let Some(cards) = self.unfurl_cards(i, &l.text, pal, cx) {
                    say = say.child(cards);
                }
            }
            if let Some(label) = tail_line {
                say = say.child(status_line(i, label, false, None, now_ms, cx.reduce_motion(), pal));
            }
            if let Some(e) = &l.error {
                say = say.child(if self.crew.on { self.stop_line(i, &l.id, e, i == last, pal, cx) } else { self.failure_card(i, &l.id, e, i == last, &t.id, pal, cx) });
            }
            // The reply's foot: Copy (its whole Markdown, Charles 22 Nov), then who wrote it and the cost.
            let whole = l.text.clone();
            let done = live(l.status).is_none() && !whole.trim().is_empty();
            if done || l.meta.is_some() {
                let copied = self.copied.as_deref() == Some(l.id.as_str());
                let lid = l.id.clone();
                let foot_key = format!("foot:{}", l.id);
                let foot_menu = self.block_menu.as_deref() == Some(foot_key.as_str());
                let (fk, fid, tid) = (foot_key.clone(), l.id.clone(), t.id.clone());
                say = say.child(
                    div()
                        .relative()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .text_size(px(12.))
                        .text_color(fg3)
                        .font_features(tnum())
                        // Quiet until the pointer is on the reply.
                        .when(crew && !foot_menu, |d| d.h(px(18.)).mt(px(-4.)).when(i != last, |d| d.mb(px(-8.))).opacity(0.).group_hover(SharedString::from(format!("say{i}")), |s| s.opacity(1.)))
                        .when(done, |d| {
                            d.child(
                                div()
                                    .id(("reply-copy", i))
                                    .h(px(24.))
                                    .px(px(6.))
                                    .ml(px(-6.))
                                    .flex()
                                    .items_center()
                                    .gap(px(5.))
                                    .rounded(px(radius::TAG))
                                    .cursor_pointer()
                                    .hover(|d| d.bg(c(pal.hover)).text_color(fg))
                                    .aria_label("Copy the reply as Markdown")
                                    .child(glyph(if copied { "check" } else { "copy" }, 13., if copied { c(pal.ok) } else { fg3 }))
                                    .child(if copied { "Copied" } else { "Copy" })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(whole.clone()));
                                        this.copied = Some(lid.clone());
                                        cx.notify();
                                    }))
                                    .test_support(),
                            )
                        })
                        // A reply that is a node links to it on the Canvas's Lineage (Charles, 22 Nov; 10 Dec).
                        .when(self.board.b.nodes.iter().any(|n| n.id == l.id), |d| {
                            let nid = l.id.clone();
                            d.child(
                                div()
                                    .id(("reply-board", i))
                                    .h(px(24.))
                                    .px(px(6.))
                                    .flex()
                                    .items_center()
                                    .gap(px(5.))
                                    .rounded(px(radius::TAG))
                                    .cursor_pointer()
                                    .text_color(c(pal.accent))
                                    .hover(|d| d.bg(c(pal.hover)))
                                    .aria_label("Open on the canvas")
                                    .child(glyph("layout-dashboard", 13., c(pal.accent)))
                                    .child("On the canvas")
                                    .on_click(cx.listener(move |this, _, _, cx| this.board_show_node(&nid, cx)))
                                    .test_support(),
                            )
                        })
                        .when_some(l.meta.clone(), |d, m| d.child(div().flex().items_center().gap(px(6.)).child(glyph("terminal", 13., fg3)).child(m)))
                        // More (Charles, 22 Nov): what can be done with the whole reply. Branch now; room for more.
                        .when(done, |d| {
                            d.child(
                                div()
                                    .id(("reply-more", i))
                                    .size(px(24.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(radius::TAG))
                                    .cursor_pointer()
                                    .bg(if foot_menu { c(pal.hover) } else { gpui::transparent_black() })
                                    .hover(|d| d.bg(c(pal.hover)).text_color(fg))
                                    .aria_label("More")
                                    .child(glyph("ellipsis", 14., fg3))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.block_menu = if this.block_menu.as_deref() == Some(fk.as_str()) { None } else { Some(fk.clone()) };
                                        cx.notify();
                                    }))
                                    .test_support(),
                            )
                        })
                        .when(foot_menu, |d| {
                            d.child(
                                div()
                                    .id(("reply-menu", i))
                                    .absolute()
                                    .left(px(0.))
                                    .bottom(px(28.))
                                    .w(px(220.))
                                    .p(px(4.))
                                    .flex()
                                    .flex_col()
                                    .rounded(px(radius::CONTROL))
                                    .bg(c(pal.panel))
                                    .border_1()
                                    .border_color(c(pal.line))
                                    .shadow(super::lift(super::Lift::Card, pal))
                                    .occlude()
                                    .child(
                                        div()
                                            .id(("reply-branch", i))
                                            .h(px(28.))
                                            .px(px(8.))
                                            .flex()
                                            .items_center()
                                            .gap(px(8.))
                                            .rounded(px(radius::TAG))
                                            .text_size(px(12.5))
                                            .text_color(fg)
                                            .cursor_pointer()
                                            .hover(|d| d.bg(c(pal.hover)))
                                            .aria_label("Branch into a new stream")
                                            .child(glyph("git-branch", 13., c(pal.fg2)))
                                            .child("Branch into a new stream")
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.block_menu = None;
                                                this.branch_reply(&tid, &fid, cx);
                                            }))
                                            .test_support(),
                                    ),
                            )
                        }),
                );
            }
            for (k, (_, sid, title)) in sides.iter().enumerate().filter(|(_, (at, _, _))| *at >= l.at && *at < next_at[i]) {
                let sid = sid.clone();
                say = say.child(
                    div()
                        .id(("side-link", k))
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .h(px(22.))
                        .text_size(px(12.5))
                        .text_color(fg3)
                        .cursor_pointer()
                        .aria_label(format!("Side stream: {title}"))
                        .child(glyph("corner-down-right", 12., fg3))
                        .child("Side stream")
                        .child(div().min_w_0().truncate().text_color(c(pal.accent)).child(title.clone()))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if this.crew.on {
                                return this.dock_open(Some(sid.clone()), None, window, cx);
                            }
                            this.selected = Some(sid.clone());
                            this.open_thread(sid.clone());
                            cx.notify();
                        }))
                        .test_support(),
                );
            }
            msgs = msgs.child(say.test_support());
        }

        let composer = self.composer_box(t, narrow, tiny, pal, cx);

        // The stage bar: usage on the left. Tokens per thread are not in core, so cost only.
        let spent = cost(t);
        // A pill like the account badges beside it (Charles, 10 Dec), under the box.
        let usage = div()
            .id("usage")
            .h(px(22.))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .px(px(8.))
            .rounded(px(radius::CONTROL))
            .border_1()
            .border_color(c(pal.line))
            .text_size(px(11.))
            .text_color(fg3)
            .font_features(tnum())
            .aria_label(format!("This stream has cost ${spent:.2}"))
            .child("This stream")
            .child(div().font_weight(FontWeight::SEMIBOLD).text_color(fg2).child(format!("${spent:.2}")))
            .test_support();

        // Where it runs (the board's `.ctx`), now on the right of the shell's header: the branch,
        // the machine, and a side stream's Send back.
        let ctx_bar = (!short).then(|| {
            let item = |id: &'static str, icon: &'static str, text: String| div().id(id).flex().flex_none().items_center().gap(px(5.)).aria_label(text.clone()).child(glyph(icon, 13., fg3)).child(text).test_support();
            let mut bar = div().id("ctx-bar").flex().flex_none().items_center().gap(px(12.)).text_size(px(11.5)).text_color(fg3);
            if let Some(b) = t.project.as_deref().and_then(branch) {
                bar = bar.child(item("ctx-branch", "git-branch", b));
            }
            bar = bar.child(item("ctx-machine", "laptop", "This machine".into()));
            // No Worktree chip: it did nothing (Charles, 21 Nov), and moving an open stream to a new
            // folder would lose the CLI's session, which it finds by folder.
            // A side thread hands its work back to its stream, which judges it as its next turn.
            if t.side_of.is_some() {
                let sid = t.id.clone();
                bar = bar.child(
                    div()
                        .id("send-back")
                        .h(px(22.))
                        .px(px(8.))
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .rounded(px(radius::TAG))
                        .text_color(fg2)
                        .cursor_pointer()
                        .hover(|d| d.bg(c(pal.hover)))
                        .aria_label("Send the last reply back to the stream")
                        .child(glyph("corner-up-left", 12., fg2))
                        .child("Send back to the stream")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some((_, chats)) = this.core.as_ref() {
                                if let Err(e) = chats.send_back(&sid, this.mode_ctx()) {
                                    this.send_error = Some(e.to_string());
                                }
                            }
                            this.refresh();
                            cx.notify();
                        }))
                        .test_support(),
                );
            }
            bar.test_support()
        });
        // The shell around the box (Tuff UI's Shell, as on the new stream's card, Charles 9 Dec):
        // the house button's face and lift, a header "Looking at" the stream's folder, and the
        // dither in the frame near the pointer. A very short pane keeps the bare box.
        let composer = if tiny { composer } else { self.reply_shell(t, composer, ctx_bar, short, pal, cx) };
        let composer = self.reply_trays(t, composer, pal, cx);

        // The stream's map on the thread's left (the board's `.mm`): every message at its place in
        // the whole stream, scaled to the rail (replies long, yours short). It follows the scroll; a
        // click or a drag on it scrolls there (Charles, 22 Nov).
        let (pad_x, pad_y) = (if narrow { 10. } else { 18. }, if short { 8. } else { 14. });
        let ticks = (map_turns.len() > 1).then(|| self.stream_map(&map_turns, pad_y, pal, cx));
        // Room on the left for the resting map, the same space on both its sides.
        let lead = (MAP_GAP * 2. + MAP_W - pad_x).max(0.);
        // The transcript reads in a centred column as wide as the box (Charles, 9 Dec); the room on
        // its left is the map's, for scrolling fast.
        let side = if bw > 0.0 { ((bw - 2. * pad_x - REPLY_W) / 2.).max(0.) } else { 0. };
        // The bubbles' shadow falls to the right (`bubble`): the list keeps room for it there, else
        // a pane too narrow for the side margin cut it off hard (Charles, 9 Dec).
        let msgs = msgs.pl(px(if ticks.is_some() { lead.max(side) } else { side })).pr(px(side.max(BUBBLE_SHADOW))).on_scroll_wheel(cx.listener(|_, _, _, cx| cx.notify()));
        div()
            .id("thread")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(if short { 6. } else { 10. }))
            .px(px(pad_x))
            .py(px(pad_y))
            // The Crew's box stands on the card's bottom edge.
            .when(self.crew.on, |d| d.pt(px(4.)).pb(px(0.)))
            .child(msgs.test_support())
            .children(ticks)
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    // A real fade: the transcript dissolves into the card above the box. Not over a
                    // picture (the Harbour or the user's), where a band of the card's colour would cover it.
                    // Nor with no card (the default since 10 Dec): the card's colour is not the frost behind,
                    // so the fade showed as a hard band across the whole width.
                    .when_live(!self.painting && self.stream_bg.is_none() && !self.shell_flat, |d| {
                        let bg = super::backdrop::card_bg(false, pal);
                        d.child(div().id("composer-fade").absolute().left_0().right_0().top(px(-40.)).h(px(40.)).bg(linear_gradient(180., linear_color_stop(bg.opacity(0.), 0.), linear_color_stop(bg, 1.))).test_support())
                    })
                    // The plan sits on the box, over where it runs (Charles, 22 Nov).
                    .when(!self.crew.on, |d| d.children(self.ask_el(t, pal, cx)).children(self.done_el(t, pal, cx)).children(self.plan_el(t, pal, cx)))
                    // The bunnies' look says it all in one slip on the box (slips.rs).
                    .when(self.crew.on, |d| d.children(self.box_top(t, pal, cx)))
                    .when(!self.asks_in_box(t), |d| d.child(composer.test_support()))
                    .when(bunny && !short, |d| {
                        d.child(div().absolute().right(px(side + 14.)).bottom(relative(1.)).child(self.crew_bunny(t, at_bottom, cx)))
                    }),
            )
            // Under the box and as wide as it (Charles, 10 Dec: it sat at the card's far left).
            .when_live(!short && !self.crew.on, |d| d.child(div().id("usage-row").w_full().max_w(px(REPLY_W)).mx_auto().px(px(8.)).mt(px(-2.)).flex().items_center().justify_between().gap(px(8.)).child(usage).children(self.usage_badges(pal).map(|b| b.pt(px(0.)))).test_support()))
            .into_any_element()
    }
}

impl Cauldron {
    /// The model picker and the slash list, rising from the top of the chat box (chat view and
    /// Canvas alike).
    pub(super) fn reply_trays(&self, t: &Thread, composer: Stateful<Div>, pal: &'static Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        // The model picker (Charles, 21 Nov: "a top rail on top ... on the chat box"): a tray as
        // wide as the box, rising from its top edge.
        let mut composer = composer;
        if self.start.route_menu == Some(super::subs::PickFor::Thread(t.id.clone())) {
            // Square on top under the tray, so the two read as one card.
            composer = composer.rounded_t(px(0.));
            let tray = self.model_picker(super::subs::PickFor::Thread(t.id.clone()), Some(&t.route), pal, cx);
            composer = composer.relative().child(
                deferred(
                    div()
                        .id("pick-tray")
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom(relative(1.))
                        .child(tray)
                        .test_support()
                        .with_animation("pick-rise", super::motion::anim(200.), |d, t| d.opacity(t)),
                )
                .with_priority(3),
            );
        }
        // The slash list rises over the box like the model picker (slash.rs).
        if let Some(list) = self.slash_el(pal, cx) {
            composer = composer.relative().child(deferred(div().id("slash-tray").absolute().left_0().right_0().bottom(relative(1.)).pb(px(6.)).child(list).test_support()).with_priority(3));
        }

        composer
    }

    /// The stream's chat box: the editor, its chips and Send or Stop. The chat view sets it under
    /// the transcript; the Canvas floats it over the bottom (canvasview.rs).
    #[inline(never)]
    pub(super) fn composer_box(&self, t: &Thread, narrow: bool, tiny: bool, pal: &'static Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        let fg2 = c(pal.fg2);
        let busy = self.busy();
        // ponytail: reads the prefs file on each render so a change in Settings shows; cache it in
        // the shell if renders get frequent.
        let effort = Prefs::load().cli_effort;
        // The reasoning effort (Charles asked what "Auto" was): say so on the chip.
        let effort_label = effort.clone().map_or_else(
            || "Effort: Auto".to_string(),
            |e| {
                let mut c = e.chars();
                c.next().map_or_else(|| "Effort: Auto".into(), |f| format!("Effort: {}{}", f.to_uppercase(), c.as_str()))
            },
        );
        // The Send and Stop glyphs cross-fade when a reply starts or stops. Only the current one
        // takes a click, so the one fading out cannot send or stop anything.
        let k = self.action_since.map_or(1.0, |t0| crate::motion::run(std::time::Instant::now(), t0, cauldron_chrome::motion::time::SWAP));
        let ink = c(Rgb::hex(0x111111));
        let layer = |name: &'static str, size: f32, a: f32| {
            div().absolute().inset_0().flex().items_center().justify_center().opacity(a).child(glyph(name, size, ink))
        };
        let ((now_name, now_size), (was_name, was_size)) = if busy { (("square", 13.), ("arrow-up", 16.)) } else { (("arrow-up", 16.), ("square", 13.)) };
        let mut action = div()
            .id(if busy { "stop" } else { "send" })
            .shadow(super::lift(super::Lift::Button, pal))
            .relative()
            .aria_label(if busy { "Stop" } else { "Send" })
            .child(layer(now_name, now_size, k));
        if k < 1.0 {
            action = action.child(layer(was_name, was_size, 1.0 - k));
        }
        let action = if busy {
            action.on_click(cx.listener(|this, _, _, cx| {
                this.stop_open();
                this.refresh();
                cx.notify();
            }))
        } else {
            action.on_click(cx.listener(|this, _, window, cx| this.send_composer(window, cx)))
        };
        let action = action
            .ml_auto()
            .size(px(28.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(radius::CONTROL))
            .primary_face(pal)
            .when(self.crew.on, super::crew::send_face)
            .pressed()
            .cursor_pointer()
            .test_support();
        let input = self.composer.as_ref().expect("made in render").0.clone();
        let chip_btn = |id: &'static str, label: String| {
            div()
                .id(id)
                .flex()
                .items_center()
                .gap(px(5.))
                .px(px(8.))
                .py(px(3.))
                .rounded(px(radius::CONTROL))
                .border_1()
                .border_color(c(pal.line))
                .bg(c(pal.inset))
                .text_size(px(11.5))
                .line_height(px(16.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(fg2)
                .aria_label(label.clone())
                .child(label)
        };
        let effort_chip = if self.crew.on {
            let word = effort_label.trim_start_matches("Effort: ").to_uppercase();
            self.effort_chip(div().id("effort").pr(px(8.)).font_family(super::crew::PIXEL).text_size(px(12.)).text_color(c(pal.fg3)).aria_label(effort_label).child(word), pal, cx)
        } else {
            self.effort_chip(chip_btn("effort", effort_label), pal, cx)
        };
        let editor = div()
            .id("composer-input")
            // The multi-line editor pads itself by Size::Medium's 10/8px and ignores style
            // padding; pull it back so the text lines up with the chips under it.
            .mx(px(-10.))
            .when_live(!tiny, |d| d.mt(px(-8.)).flex_1())
            .when_live(tiny, |d| d.my(px(-8.)).flex_1().min_w_0())
            .text_size(px(14.))
            .when(self.crew.on, |d| d.text_color(c(pal.fg)))
            .child(Textarea::new(&input).appearance(false))
            .test_support();
        // The panel set into the shell (Tuff UI's Panel), as on the new stream's card. In a very
        // short pane it stands alone.
        let mut composer = div()
            .id(if tiny { "composer" } else { "composer-panel" })
            .flex_none()
            .flex()
            .rounded(px(if tiny { radius::SHELL } else { super::newthread::PANEL_R }))
            .border_1()
            .border_color(if tiny { c(pal.line) } else if self.plan { c(pal.accent) } else { gpui::transparent_black() })
            .bg(super::well_fill(self.painting, pal, super::backdrop::GLASS_COMPOSER))
            // Set into the card like the frame: controls stand out, containers sit in (Charles,
            // 27 Nov, board direction B). The transcript fades out above it ("composer-fade").
            .shadow(super::lift(super::Lift::Well, pal))
            .aria_label("Message the coordinator");
        if self.crew.on && !tiny {
            let row = div()
                .flex()
                .items_center()
                .gap(px(7.))
                .child(
                    super::crew::add_face(div().id("reply-add"))
                        .aria_label("Add files")
                        .on_click(cx.listener(|this, _, window, cx| this.pick_reply_files(window, cx)))
                        .test_support(),
                )
                .child(
                    div()
                        .h(px(28.))
                        .min_w_0()
                        .flex_shrink(1.)
                        .flex()
                        .items_center()
                        .rounded_full()
                        .bg(ca(pal.fg, 0.05))
                        .border_1()
                        .border_color(ca(pal.fg, 0.07))
                        .child(self.route_chip("route", super::subs::PickFor::Thread(t.id.clone()), Some(&t.route), pal, cx))
                        .child(effort_chip.flex_none().test_support()),
                )
                .when_live(!narrow, |d| d.child(self.mode_pill("mode", pal, cx)))
                .child(div().flex_1())
                .when_live(!narrow, |d| d.child(self.trust_chip("trust", pal, cx)))
                .child(action);
            let words = div().flex().flex_col().flex_1().when_some(self.reply_files_el(pal, cx), |d, f| d.child(f)).child(editor);
            let mut b = self.slash_keys(self.crew_box(div().id("crew-words").flex().flex_col().flex_1().child(words), row, self.plan, pal), cx);
            if let Some(e) = &self.send_error {
                b = b.child(div().id("send-error").text_size(px(12.)).text_color(c(pal.bad)).aria_label(e.clone()).child(e.clone()).test_support());
            }
            return b;
        }
        composer = if tiny {
            // A very short pane: one row, the editor and Send, no chips.
            composer.items_center().gap(px(6.)).pl(px(12.)).pr(px(6.)).py(px(6.)).child(editor).child(action)
        } else {
            composer.flex_col().gap(px(8.)).px(px(12.)).pt(px(12.)).pb(px(8.)).min_h(px(118.)).when_some(self.reply_files_el(pal, cx), |d, f| d.child(f)).child(editor).child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    // In a narrow pane the trust and Plan chips give way first, so Send stays in view.
                    .child(
                        div()
                            .id("reply-add")
                            .size(px(24.))
                            .flex_none()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(radius::TAG))
                            .cursor_pointer()
                            .hover(|d| d.bg(c(pal.hover)))
                            .aria_label("Add files")
                            .child(glyph("plus", 15., fg2))
                            .on_click(cx.listener(|this, _, window, cx| this.pick_reply_files(window, cx)))
                            .test_support(),
                    )
                    // The new stream's bar (Charles, 9 Dec: "the same design"): +, the mode pill,
                    // the model and effort, then Ask first and Send on the right.
                    .when_live(!narrow, |d| d.child(self.mode_pill("mode", pal, cx)))
                    .child(div().flex().items_center().gap(px(4.)).min_w_0().flex_shrink(1.).child(self.route_chip("route", super::subs::PickFor::Thread(t.id.clone()), Some(&t.route), pal, cx)).child(effort_chip.flex_none().test_support()))
                    .child(div().flex_1())
                    .when_live(!narrow, |d| d.child(self.trust_chip("trust", pal, cx)))
                    .child(action),
            )
        };
        composer = self.slash_keys(composer, cx);
        if let Some(e) = &self.send_error {
            composer = composer.child(div().id("send-error").text_size(px(12.)).text_color(c(pal.bad)).aria_label(e.clone()).child(e.clone()).test_support());
        }

        composer
    }
}

#[cfg(test)]
pub(super) mod tests {

    #[test]
    fn a_cli_failure_reads_as_a_reason_a_code_and_its_output() {
        let f = super::failure("opencode.exe exited with code 1: > build · Qwen/Qwen3.6-35B-A3B-FP8\n\nError: Not Found: route not found");
        assert_eq!(f.reason, "The model's provider answered 404, route not found");
        assert_eq!(f.code.as_deref(), Some("exit 1"));
        assert!(f.hint.is_some());
        assert_eq!(f.output, vec!["> build · Qwen/Qwen3.6-35B-A3B-FP8", "Error: Not Found: route not found"]);
        let g = super::failure("claude is not installed");
        assert_eq!(g.reason, "claude is not installed");
        assert!(g.output.is_empty(), "nothing more to show than the reason");
        // Catches: a CLI's retry lines (the same words, a new attempt number) listed one by one.
        let r = super::failure("opencode exited with code 1:\nRetrying in 2s (attempt 1)\nRetrying in 4s (attempt 2)\nRetrying in 8s (attempt 3)\nError: overloaded");
        assert_eq!(r.output.len(), 2, "{:?}", r.output);
        assert!(r.output[0].contains("attempt 3") && r.output[0].contains('3'), "the newest retry stands for them all: {:?}", r.output);
    }
    use super::super::{Cauldron, Threads};
    use super::lines;
    use backspace_core::chat::{Chats, Status};
    use backspace_core::prefs::Prefs;
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::{px, size, AppContext, TestAppContext};
    use std::path::PathBuf;
    use std::sync::Arc;

    fn msg(id: &str, role: &str, text: &str, extra: serde_json::Value) -> serde_json::Value {
        let mut m = serde_json::json!({ "id": id, "role": role, "text": text, "at": 1, "status": "done" });
        m.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        m
    }

    /// A data folder with two threads: t1 answered once, t2 empty. Neither route can reach a
    /// model: the CLI they name is not installed, so a send fails fast and touches no network.
    fn data() -> PathBuf {
        let d = std::env::temp_dir().join(format!("cauldron-ui4-{}-{:?}", std::process::id(), std::thread::current().id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("threads")).unwrap();
        let route = serde_json::json!({ "kind": "cli", "provider": "cauldron-test-missing-cli", "model": null });
        let t1 = serde_json::json!({
            "id": "t1", "title": "Get M3 through review", "created": 1, "updated": 3, "route": route,
            "project": "C:\\code\\Cauldron",
            "messages": [
                msg("m1", "user", "Run the tests", serde_json::json!({})),
                msg("m2", "assistant", "All 591 pass.", serde_json::json!({ "model": "opus", "cost_usd": 0.42, "thinking": "Check the suite.", "trace": "00ff00ff" })),
            ]
        });
        let t2 = serde_json::json!({ "id": "t2", "title": "Empty one", "created": 1, "updated": 2, "route": route, "messages": [] });
        std::fs::create_dir_all(d.join("traces")).unwrap();
        let tool = |name: &str, input: &str| serde_json::json!({ "span_id": "s", "name": name, "kind": "tool", "start": 1, "input": input });
        let trace = serde_json::json!({ "trace_id": "00ff00ff", "thread": "t1", "message": "m2", "spans": [
            { "span_id": "r", "name": "reply", "kind": "reply", "start": 1 },
            tool("Read", r#"{"file_path":"a.rs"}"#), tool("Bash", r#"{"command":"cargo test"}"#),
        ]});
        std::fs::write(d.join("traces").join("00ff00ff.json"), trace.to_string()).unwrap();
        for t in [t1, t2] {
            std::fs::write(d.join("threads").join(format!("{}.json", t["id"].as_str().unwrap())), t.to_string()).unwrap();
        }
        d
    }

    /// ⌘N on macOS, Ctrl+N elsewhere, starts a New stream from anywhere in the window: from an
    /// open stream with the composer focused, and with nothing focused at all.
    #[gpui_kit::test]
    fn the_new_stream_shortcut_works_from_anywhere(cx: &mut TestAppContext) {
        let (handle, _chats) = open(cx);
        cx.update(super::super::bind_keys);
        let key = if cfg!(target_os = "macos") { "cmd-n" } else { "ctrl-n" };
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.click(("thread", 0usize), cx);
            window.click("composer-input", cx);
            assert!(window.try_find("nt-box").is_none(), "a stream is open");
            window.press(key, cx);
            window.render_frame(cx);
            assert!(window.try_find("nt-box").is_some(), "the shortcut from the composer opens New stream");
            window.click(("thread", 0usize), cx);
            window.blur(cx);
            window.press(key, cx);
            window.render_frame(cx);
            assert!(window.try_find("nt-box").is_some(), "and with nothing focused");
        })
        .unwrap();
    }

    /// Each of your messages starts a turn and the replies after it belong to it; replies before
    /// your first message make one turn without a prompt.
    /// Words come out two at a time: one new word after what is shown waits for a second while
    /// the text grows, and comes out alone once it stops growing (Capy, PR 94).
    #[::core::prelude::v1::test]
    fn a_lone_new_word_waits_for_a_second() {
        assert_eq!(super::chunk_end("Hello world", 5, 11, false), 5);
        assert_eq!(super::chunk_end("Hello world", 5, 11, true), 11);
        assert_eq!(super::chunk_end("Hello big world", 5, 15, false), 15);
    }

    #[::core::prelude::v1::test]
    fn turns_group_replies_under_the_prompt_that_asked_for_them() {
        let t = super::turns(&[(false, "Hi, I'm here."), (true, "Fix the **build**"), (false, "## Done\nIt builds."), (false, "More"), (true, "And tests?"), (false, "Yes")]);
        assert_eq!(t.iter().map(|t| t.row).collect::<Vec<_>>(), vec![0, 1, 4]);
        assert_eq!(t[0].prompt, "");
        assert_eq!(t[0].reply, "Hi, I'm here.");
        assert_eq!(t[1].prompt, "Fix the build");
        assert_eq!(t[1].reply, "Done", "the first reply's first line, not the later ones");
        assert_eq!(t[2].reply, "Yes");
    }

    /// The lit dash is the turn being read: the last that starts above a line a third down the view.
    #[::core::prelude::v1::test]
    fn the_lit_turn_is_the_one_at_the_top_of_the_view() {
        let starts = [0., 400., 900., f32::MAX];
        assert_eq!(super::current_turn(&starts, 0., 600.), 0);
        assert_eq!(super::current_turn(&starts, 300., 600.), 1, "400 is above the line at 300+200");
        assert_eq!(super::current_turn(&starts, 1500., 600.), 2, "a turn not laid out never lights");
    }

    /// Dashes keep 10px between them, and tighten only when the rail would not fit.
    #[::core::prelude::v1::test]
    fn the_navigator_tightens_only_when_it_must() {
        assert_eq!(super::map_step(8, 500.), 10.);
        assert_eq!(super::map_step(100, 500.), 5.);
        assert_eq!(super::map_step(1000, 500.), 4., "never denser than 4px");
    }

    /// The stream view (Tight tiles): the context bar over the composer names where it runs, the
    /// composer has the trust chip and the Plan toggle, and a send in Plan mode reaches core as a
    /// plan. One response draws no ticks. Without a git folder there is no branch.
    #[gpui_kit::test]
    fn the_stream_view_has_the_boards_composer_and_sends_plans(cx: &mut TestAppContext) {
        let (handle, chats) = open(cx);
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.click(("thread", 0usize), cx);
            window.render_frame(cx);
            assert_eq!(window.find("ctx-machine").label(), Some("This machine"));
            assert!(window.try_find("ctx-branch").is_none(), "no .git in the test folder, no branch");
            // The shell (Charles, 9 Dec): where it runs sits in its header, over the panel.
            let r = |id: &'static str| super::super::tests::rect(window, id);
            let (bar, shell, panel) = (r("ctx-bar"), r("composer"), r("composer-panel"));
            assert!(bar.y >= shell.y && bar.bottom() <= panel.y, "the context bar sits in the shell's header, over the panel");
            assert!(panel.x > shell.x && panel.right() < shell.right() && panel.bottom() < shell.bottom(), "the panel is set inside the shell");
            // A started stream's folder is fixed: its header opens no folder menu.
            window.click("reply-folder", cx);
            window.render_frame(cx);
            assert!(window.try_find("folder-menu").is_none(), "no folder menu on a started stream");
            assert!(window.try_find("ticks").is_none(), "one response: no ticks");
            // The mode pill, as on the new stream's card: Plan picked from its menu.
            window.click("mode", cx);
            window.render_frame(cx);
            window.click(("mode-opt", 1usize), cx);
            window.render_frame(cx);
            assert_eq!(window.find("mode").label(), Some("Plan"));
            window.click(("thread", 1usize), cx);
            window.click("composer-input", cx);
            window.input("What would you change?", cx);
            window.press("enter", cx);
        })
        .unwrap();
        cx.run_until_parked();
        let t = chats.peek("t2").unwrap();
        assert_eq!(t.messages[0].text, "What would you change?");
        assert!(t.messages[0].plan, "sent as a plan");
    }

    /// The shell's "Looking at" on an open stream: a stream with no folder takes the recent folder
    /// its ask names when it sends; one that has a folder keeps it.
    #[gpui_kit::test]
    fn a_folderless_stream_goes_where_its_ask_points(cx: &mut TestAppContext) {
        let _prefs = prefs_guard();
        let mut p = Prefs::load();
        let saved = p.projects.clone();
        p.projects = vec!["/home/me/code/router".into()];
        p.save();
        let (handle, chats) = open(cx);
        for (row, id) in [(0usize, "t1"), (1, "t2")] {
            cx.update_window(handle.into(), |_, window, cx| {
                window.render_frame(cx);
                window.click(("thread", row), cx);
                window.click("composer-input", cx);
                window.input("Router weights are off", cx);
                window.press("enter", cx);
            })
            .unwrap();
            cx.run_until_parked();
            assert!(!chats.peek(id).unwrap().messages.is_empty(), "{id} sent");
        }
        // A stream with turns keeps having no folder: moving it would drop the CLI's session.
        chats.set_project("t2", None).unwrap();
        handle.update(cx, |c, _, _| c.refresh()).unwrap();
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.click("composer-input", cx);
            window.input("Router again", cx);
            window.press("enter", cx);
        })
        .unwrap();
        cx.run_until_parked();
        assert_eq!(chats.peek("t2").unwrap().project, None, "a stream with turns stays where it is");
        chats.set_project("t2", Some("/home/me/code/router".into())).unwrap();
        let mut p = Prefs::load();
        p.projects = saved;
        p.save();
        assert_eq!(chats.peek("t2").unwrap().project.as_deref(), Some("/home/me/code/router"), "no folder: the one the ask names");
        assert_eq!(chats.peek("t1").unwrap().project.as_deref(), Some("C:\\code\\Cauldron"), "a stream's own folder stays");
    }

    /// One temp prefs file for the whole test process, set once and never unset: env vars are
    /// process-wide and tests run in parallel, so no test can render or save against the user's
    /// real prefs.
    fn prefs() -> &'static PathBuf {
        static P: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
        P.get_or_init(|| {
            let p = std::env::temp_dir().join(format!("cauldron-ui4-prefs-{}.json", std::process::id()));
            let _ = std::fs::remove_file(&p);
            std::env::set_var("BACKSPACE_PREFS", &p);
            p
        })
    }

    /// Held by tests that change a saved preference another test reads (prefs live in one file
    /// for the whole test binary), so a reader never sees a value mid-cycle.
    pub(in crate::shell) fn prefs_guard() -> std::sync::MutexGuard<'static, ()> {
        static GUARD: std::sync::Mutex<()> = std::sync::Mutex::new(());
        GUARD.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(in crate::shell) fn open(cx: &mut TestAppContext) -> (gpui_kit::WindowHandle<Cauldron>, Arc<Chats>) {
        open_data(cx, data())
    }

    /// `data()` with t1's reply replaced by `reply`.
    pub(in crate::shell) fn data_replying(reply: &str) -> PathBuf {
        let d = data();
        let f = d.join("threads").join("t1.json");
        let mut t: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
        t["messages"][1]["text"] = reply.into();
        std::fs::write(&f, t.to_string()).unwrap();
        d
    }

    pub(in crate::shell) fn open_data(cx: &mut TestAppContext, d: PathBuf) -> (gpui_kit::WindowHandle<Cauldron>, Arc<Chats>) {
        cx.update(gpui_kit::init);
        prefs();
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
        // No change channel: a wake from core's tokio thread into the test scheduler makes the run
        // non-deterministic (and panics). Tests call `refresh` where the app would be poked.
        let (tx, _) = async_channel::bounded(1);
        let chats = Chats::open(d, rt.handle().clone(), tx);
        let ch = chats.clone();
        cx.update(|cx| cx.set_reduce_motion(true));
        let handle = cx.add_window(move |_, _| Cauldron { threads: Threads::Ready(ch.list()), core: Some((rt, ch)), accounts_file: Some(super::super::tests::no_accounts()), ..Cauldron::new() });
        cx.simulate_window_resize(handle.into(), size(px(1240.), px(702.)));
        (handle, chats)
    }

    fn span(name: &str, input: &str, error: bool) -> backspace_core::trace::Span {
        backspace_core::trace::Span { name: name.into(), kind: "tool".into(), input: input.into(), error: error.then(|| "failed".into()), ..Default::default() }
    }

    /// A reply's tool calls read as a few plain lines, in the order they first happened: files
    /// counted once, failures said, unknown tools named.
    #[test]
    fn steps_group_a_replys_tool_calls() {
        let root = backspace_core::trace::Span { name: "reply".into(), kind: "reply".into(), ..Default::default() };
        let t = backspace_core::trace::Trace {
            spans: vec![
                root,
                span("Read", r#"{"file_path":"a.rs"}"#, false),
                span("Bash", r#"{"command":"cargo test"}"#, false),
                span("Read", r#"{"file_path":"b.rs"}"#, false),
                span("Read", r#"{"file_path":"a.rs"}"#, false),
                span("Edit", r#"{"file_path":"a.rs"}"#, false),
                span("Write", r#"{"file_path":"c.rs"}"#, false),
                span("Edit", r#"{"file_path":"a.rs"}"#, false),
                span("Bash", r#"{"command":"cargo build"}"#, true),
                span("WebSearch", r#"{"query":"gpui"}"#, false),
                span("Grep", r#"{"pattern":"x"}"#, false),
                span("mcp__linear__get_issue", "{}", false),
            ],
            ..Default::default()
        };
        assert_eq!(super::steps(&t, true), ["Thought", "Read 2 files", "Ran 2 commands, 1 failed", "Made 3 edits", "Searched the web", "Searched the code", "Used linear: get_issue"]);
        let one = backspace_core::trace::Trace { spans: vec![t.spans[0].clone(), span("Read", r#"{"file_path":"a.rs"}"#, false), span("Bash", "{}", false)], ..Default::default() };
        assert_eq!(super::steps(&one, false), ["Read 1 file", "Ran 1 command"]);
        assert!(super::steps(&backspace_core::trace::Trace::default(), false).is_empty());
    }

    #[test]
    fn lines_carry_who_answered_and_the_cost() {
        let t: backspace_core::chat::Thread = serde_json::from_value(serde_json::json!({
            "id": "x", "title": "x", "created": 1, "updated": 1,
            "route": { "kind": "cli", "provider": "claude", "model": null },
            "messages": [
                msg("a", "user", "hi", serde_json::json!({})),
                msg("b", "assistant", "", serde_json::json!({ "status": "error", "error": "usage limit", "author_name": "Builder", "model": "opus", "cost_usd": 0.4 })),
            ]
        }))
        .unwrap();
        let l = lines(&t);
        assert!(l[0].mine && l[0].meta.is_none());
        assert_eq!(l[1].status, Status::Error);
        assert_eq!(l[1].meta.as_deref(), Some("Builder · $0.40"));
        assert_eq!((l[0].model.as_deref(), l[1].model.as_deref()), (None, Some("opus")));
        assert_eq!(super::cost(&t), 0.4);
        let empty = backspace_core::chat::Thread { messages: Vec::new(), ..t };
        assert_eq!(format!("{:.2}", super::cost(&empty)), "0.00", "no minus zero");
    }

    /// At the smallest pane (200 wide, 120 tall under its 32px header) the thread still reads: its
    /// parts stay inside the pane, the transcript ends above the composer, Send stays in view, and
    /// the cost line and the composer's chips make way when there is no room for them.
    #[gpui_kit::test]
    fn the_thread_fits_the_smallest_pane(cx: &mut TestAppContext) {
        use cauldron_chrome::panes::{Line, Shape};
        let (handle, _chats) = open(cx);
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.click(("thread", 0usize), cx);
        })
        .unwrap();
        let rect = |w: &gpui_kit::Window, id: (&'static str, usize)| super::super::tests::rect(w, id);
        let rect1 = |w: &gpui_kit::Window, id: &'static str| super::super::tests::rect(w, id);
        let inside = |p: cauldron_chrome::layout::Rect, r: cauldron_chrome::layout::Rect| r.x >= p.x - 0.5 && r.right() <= p.right() + 0.5 && r.y >= p.y - 0.5 && r.bottom() <= p.bottom() + 0.5;
        for (shape, line, to_x) in [(Shape::Cols, Line::V, true), (Shape::Rows, Line::H, false)] {
            handle.update(cx, |c, _, _| {
                c.panes.shape = shape;
                c.panes.drag(line, cauldron_chrome::layout::Rect::new(0.0, 0.0, 10_000.0, 10_000.0), 0.0);
            })
            .unwrap();
            cx.update_window(handle.into(), |_, window, cx| {
                window.render_frame(cx);
                window.render_frame(cx);
                let pane = rect(window, ("pane", 0usize));
                if to_x {
                    assert_eq!(pane.w, 200.0, "{shape:?}: the thread pane at its narrowest");
                } else {
                    assert_eq!(pane.h, 120.0, "{shape:?}: the thread pane at its shortest");
                }
                let composer = rect1(window, "composer");
                assert!(inside(pane, composer), "{shape:?}: composer {composer:?} inside {pane:?}");
                assert!(inside(pane, rect1(window, "send")), "{shape:?}: Send in view");
                let tr = rect1(window, "transcript");
                assert!(tr.bottom() <= composer.y + 0.5, "{shape:?}: the transcript ends above the composer");
                for i in 0..4usize {
                    if let Some(m) = window.try_find(("msg", i)) {
                        let b = m.bounds();
                        assert!(f32::from(b.origin.x + b.size.width) <= pane.right() + 0.5, "{shape:?}: message {i} wraps inside the pane");
                    }
                }
                if !to_x {
                    assert!(window.try_find("usage").is_none(), "no room for the cost line");
                }
            })
            .unwrap();
        }
    }

    /// Clicking a row opens its thread: the title on the pinned tab and above the transcript,
    /// each message, who answered at what cost, and the composer. An empty thread says so.
    #[gpui_kit::test]
    fn a_row_opens_its_thread(cx: &mut TestAppContext) {
        let (handle, _chats) = open(cx);
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert!(window.try_find("nt-box").is_some(), "no thread open: the New thread screen");
            window.click(("thread", 0usize), cx);
            // A coordinator: Chat | Canvas in the window's top row, the stream's tab in a row of
            // its own under it (Charles, 10 Dec: "It should be like a row under").
            assert_eq!(window.find(("tab", 0usize)).label(), Some("Get M3 through review"));
            let (tab, head, sw) = (super::super::tests::rect(window, ("tab", 0usize)), super::super::tests::rect(window, "card-head"), super::super::tests::rect(window, "view-switch"));
            assert!(tab.x >= head.x && tab.y >= head.y && tab.bottom() <= head.bottom(), "the title tab sits in the stream's header row");
            assert!(tab.y >= sw.bottom(), "the tabs' row is under the switch, never beside or under it");
            // The stream's status mark sits inside its tab, left of the title (Charles, 21 Nov).
            let mk = super::super::tests::rect(window, ("tab-mark", 0usize));
            assert!(mk.x >= tab.x && mk.right() <= tab.right() && mk.y >= tab.y && mk.bottom() <= tab.bottom(), "the mark is inside the tab");
            assert_eq!(window.find(("msg", 0usize)).label(), Some("Run the tests"));
            assert_eq!(window.find(("msg", 1usize)).label(), Some("All 591 pass."));
            assert_eq!(window.find(("steps", 1usize)).label(), Some("Thought, Read 1 file, Ran 1 command"), "how the reply was made, from its trace");
            assert!(window.find(("msg", 0usize)).bounds().origin.x > window.find(("msg", 1usize)).bounds().origin.x, "your message sits right");
            assert_eq!(window.find("usage").label(), Some("This stream has cost $0.42"));
            assert_eq!(window.find("composer").label(), Some("Message the coordinator"));
            assert_eq!(window.find("send").label(), Some("Send"));
            window.click(("thread", 1usize), cx);
            assert_eq!(window.find("thread-empty").label(), Some("No messages yet"));
        })
        .unwrap();
    }

    /// A reply still on its way shows a dot and what it is doing, in the step lines' grey with its
    /// label lined up on the step text, under any text so far; a finished reply has none. No agent
    /// bust: figures belong to the Agents page (Charles, 13 Nov).
    #[gpui_kit::test]
    fn a_running_reply_shows_a_status_line(cx: &mut TestAppContext) {
        let (handle, _chats) = open(cx);
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.click(("thread", 0usize), cx);
        })
        .unwrap();
        for (status, label, text) in [(Status::Streaming, "Writing", ""), (Status::Sending, "Thinking", ""), (Status::Streaming, "Writing", "Half a sen")] {
            handle
                .update(cx, |c, _, _| {
                    let t = c.thread.as_mut().unwrap();
                    t.messages.truncate(2);
                    let mut m = t.messages[1].clone();
                    m.id = "m3".into();
                    m.text = text.into();
                    m.status = status;
                    t.messages.push(m);
                })
                .unwrap();
            cx.update_window(handle.into(), |_, window, cx| {
                window.render_frame(cx);
                assert_eq!(window.find(("live", 2usize)).label(), Some(label));
                assert!(window.try_find(("bust", 2usize)).is_none(), "no agent bust");
                let slot = window.find(("live-slot", 2usize)).bounds();
                assert_eq!((slot.size.width, slot.size.height), (px(16.), px(16.)), "a 16px square slot");
                let tx = window.find(("live-text", 2usize)).bounds().origin.x;
                let step = window.find("step-text-1-0").bounds().origin.x;
                assert_eq!(tx, step, "the label lines up with the step text");
                assert!(window.try_find(("live", 1usize)).is_none(), "a finished reply has no status line");
                if !text.is_empty() {
                    assert_eq!(window.find(("msg", 2usize)).label(), Some(text), "the text shows above the status line while it streams");
                }
            })
            .unwrap();
        }
    }

    /// Typing and Enter send to core; the message appears at once, and the reply's failure
    /// (the CLI is not installed) shows inline with Retry.
    #[gpui_kit::test]
    fn the_composer_sends_through_core(cx: &mut TestAppContext) {
        let (handle, chats) = open(cx);
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.click(("thread", 1usize), cx);
            window.click("composer-input", cx);
            window.input("Ship", cx);
            window.press("shift-enter", cx);
            window.input("it", cx);
        })
        .unwrap();
        cx.run_until_parked();
        assert!(chats.peek("t2").unwrap().messages.is_empty(), "Shift+Enter adds a line, it does not send");
        cx.update_window(handle.into(), |_, window, cx| window.press("enter", cx)).unwrap();
        cx.run_until_parked();
        assert_eq!(chats.peek("t2").unwrap().messages[0].text, "Ship
it");
        let failed = |cx: &mut TestAppContext| {
            for _ in 0..200 {
                let t = chats.peek("t2").unwrap();
                if t.messages.last().is_some_and(|m| m.status == Status::Error) && !chats.is_busy("t2") {
                    handle.update(cx, |c, _, _| c.refresh()).unwrap();
                    return t.messages.last().unwrap().id.clone();
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
                cx.run_until_parked();
            }
            panic!("the reply never failed");
        };
        let first = failed(cx);
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            assert_eq!(window.find(("msg", 0usize)).label(), Some("Ship
it"));
            let err = window.find(("msg-error", 1usize)).label().unwrap_or_default().to_string();
            assert!(err.contains("not installed"), "{err}");
            window.click(("retry", 1usize), cx);
        })
        .unwrap();
        let second = failed(cx);
        assert_ne!(first, second, "Retry replaced the failed reply with a new attempt");
        assert_eq!(chats.peek("t2").unwrap().messages.len(), 2);
    }

    /// The effort chip opens its menu; picking Low saves it to prefs (the temp file in tests).
    #[gpui_kit::test]
    fn the_effort_menu_picks_and_saves(cx: &mut TestAppContext) {
        let (handle, _chats) = open(cx);
        cx.update_window(handle.into(), |_, window, cx| {
            window.render_frame(cx);
            window.click(("thread", 0usize), cx);
            assert_eq!(window.find("effort").label(), Some("Effort: Auto"));
            window.click("effort", cx);
            window.render_frame(cx);
            assert_eq!(window.find(("effort-opt", 0usize)).selected(), Some(true), "the menu shows each option, Auto checked");
            window.click(("effort-opt", 1usize), cx);
            window.render_frame(cx);
            assert_eq!(window.find("effort").label(), Some("Effort: Low"));
        })
        .unwrap();
        assert_eq!(Prefs::load().cli_effort.as_deref(), Some("low"));
        let saved = std::fs::read_to_string(prefs()).unwrap();
        assert!(saved.contains("low"), "{saved}");
    }
}
