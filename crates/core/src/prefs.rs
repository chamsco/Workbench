//! UI preferences shared by both desktop shells: theme, the machines you
//! follow, whether this machine shares its harness, update checks, and the
//! tab/canvas layout. One JSON file, `~/.config/backspace/prefs.json`.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Prefs {
    /// "system", "light" or "dark".
    pub theme: String,
    pub machines: Vec<MachineCfg>,
    pub share: Share,
    pub check_updates: bool,
    /// Closing the window keeps Cauldron running in the notification area, so automations and
    /// replies carry on (Charles, 22 Nov: "always on, in the background"). Quit from the tray icon.
    pub keep_running: bool,
    /// Quit from the tray icon asks first, unless nothing is running (Charles, 10 Dec: tick
    /// "Don't ask when nothing is running" and a quit with no stream or app working goes straight).
    pub quit_skip_idle: bool,
    /// Cauldron starts when you sign in to the computer (autostart.rs).
    pub start_at_login: bool,
    pub tabs: Vec<TabSpec>,
    pub active_tab: usize,
    /// The same canvas layout, per project. `tabs` above stays the fallback for
    /// when no project is open, so an existing prefs file keeps working and a
    /// layout made in one project is never written into another's namespace.
    /// Keys are `Prefs::tab_key()`.
    pub tabs_by_project: BTreeMap<String, TabsFor>,
    /// False until the first-run setup is finished or skipped.
    pub onboarded: bool,
    /// Which zone of the rail was showing: "chat", "code", "memory",
    /// "apps" or "app:<id>".
    pub mode: String,
    /// Inside Code: "pair" (you and one CLI, turn by turn, in the project)
    /// or "agents" (the planner, tickets and workers).
    pub code_view: String,
    /// A second pane beside the zone: what it shows and its share of the width.
    pub split: Option<SplitCfg>,
    /// Installed apps shown in the rail, in order.
    pub pinned_apps: Vec<String>,
    /// Whether chats and agents get the memory notes.
    pub memory_on: bool,
    /// Whether messages you send are scored for notes to keep on their own.
    pub memory_auto: bool,
    /// Whether memory dreams (tidies itself with a model) about once a day.
    /// Off by default: it sends recent messages from every chat to one model.
    pub memory_dream: bool,
    /// Inside Chat: "chat" (one model) or "agents" (your named agents and groups).
    pub chat_view: String,
    /// The footer's "Motion": "full" or "reduced".
    pub motion: String,
    /// The Workbench body: "canvases" (tabs of split canvases) or "wall"
    /// (every agent's session tiled).
    pub wb_view: String,
    /// The phone companion's link (docs/companion.md).
    pub companion: CompanionCfg,
    /// What the user picked in setup: "chat", "code" or both. The switch
    /// between them only shows when both are on.
    pub uses: Vec<String>,
    /// Harness id -> on/off, only for ones the user has toggled; the rest
    /// follow the scan (on when installed and signed in).
    pub harnesses: BTreeMap<String, bool>,
    pub ollama_url: String,
    pub routers: Vec<RouterCfg>,
    pub cloud: CloudCfg,
    /// Project folders, most recent first.
    pub projects: Vec<String>,
    /// API keys entered in the app, by environment variable name
    /// (ANTHROPIC_API_KEY, OPENROUTER_API_KEY...). Apps opened from the Dock
    /// don't see your shell's variables; these are applied at startup.
    pub api_keys: BTreeMap<String, String>,
    /// Model id every coding worker runs on ("claude-code", "codex"...).
    /// None: the router decides per ticket.
    pub worker: Option<String>,
    /// When the router decides: models it may not give a worker.
    pub worker_exclude: Vec<String>,
    /// The decision model per stage ("plan", "execute", "verify", "ship",
    /// "learn"; the Learn one is the Librarian, and an older "commit" entry
    /// still counts for it). It may refuse a gate the rules passed, never open
    /// one. A stage with none runs on rules alone, which cost nothing.
    pub stage_models: BTreeMap<String, crate::chat::Route>,
    /// Where Ship delivers a verified run: "local" (the run branch, for you to
    /// merge), "branch" (pushed to origin) or "pr" (a pull request via gh).
    /// Ship never merges.
    pub ship_target: String,
    /// Model id the Workbench planner runs on; a CLI one ("claude-code",
    /// "codex") runs it on your subscription. None: an API model if a key
    /// is set, else the workers' CLI.
    pub planner: Option<String>,
    /// What coding CLIs may do without asking: "edits", "auto" or "full".
    pub cli_permission: String,
    /// Favourite models in the model picker, as "cli:model" ("opencode:opencode/qwen3.6-plus").
    pub fav_models: Vec<String>,
    /// Effort for coding CLIs: low, medium, high, xhigh, max. None: theirs.
    pub cli_effort: Option<String>,
    /// The window's backdrop: "harbour", "dawn", "night", "open-sea",
    /// "fog", "aurora" or "plain".
    pub backdrop: String,
    /// Cauldron: a picture or GIF the stream card shows instead of its glass. None: the glass.
    pub stream_bg: Option<String>,
    /// Cauldron: how dark the scrim over the stream picture is, "light", "medium" or "dark". None: dark.
    pub stream_dim: Option<String>,
    /// Cauldron: how frosted the frame and sidebar are, "light", "medium" or "heavy". None: heavy.
    pub frost: Option<String>,
    /// Cauldron: the sidebar a shade darker than the frame, on top of the fading hairline
    /// between them. False: the hairline alone.
    pub sidebar_shade: bool,
    /// Cauldron's theme for the app's main area: false (the default) is the rounded surface, the
    /// stream in one card under a row of utilities; true is flat, everything straight on the
    /// frame (Charles, 10 Dec: the surface is the default, flat a theme to pick).
    #[serde(default)]
    pub shell_flat: bool,
    /// Cauldron on Windows: "notch" puts the caption buttons in a notch in the top-right card;
    /// None (or anything else) is the slim top strip.
    pub window_style: Option<String>,
    /// Cauldron: how the New stream box shows its model picker. "stacked" is a card tucked behind
    /// the box that drops out below it; None (or anything else) unfolds the tray under the box.
    pub model_tray: Option<String>,
    /// Cauldron: the look. None or "crew" is the bunnies' sidebar (shell/crew.rs); "floating" turns the
    /// support area into separate floating cards, "floating-side" the sidebar too; anything else is
    /// the classic look.
    pub look: Option<String>,
    /// Cauldron: the looks this file's `look` was picked from. An older one moves to the bunnies once.
    pub look_v: u8,
    /// Cauldron: which drawings the bunnies use, "low", "soft" or "pixel". None: low.
    pub bunnies: Option<String>,
    /// Cauldron: the bunnies' look keeps your picture off the open chat.
    pub stream_bg_hidden: bool,
    /// Cauldron: Routines shows its board instead of its list.
    pub routines_board: bool,
    /// Cauldron: where the side chat docks ("left", "bottom" or "right") and its share of the card.
    pub dock_at: String,
    pub dock_part: Option<f32>,
    /// Cauldron: the sidebar's dragged width in px. None: the default 236.
    pub sidebar_w: Option<f32>,
    /// The support card's dragged width.
    pub support_w: Option<f32>,
    /// Cauldron: the Streams list shows its Done group open. Off by default, so the list is what
    /// needs you (Charles, 22 Nov).
    pub streams_show_done: bool,
    /// Cauldron: the frame and sidebar colour, `#rrggbb`. None: the theme's.
    pub sidebar_color: Option<String>,
    /// Cauldron: the stream and support cards' colour, `#rrggbb`. None: the theme's.
    pub main_color: Option<String>,
    /// Cauldron: saved themes, one per entry: `name|frame|main|backdrop|picture|dim` (`-` for none).
    pub themes: Vec<String>,
    /// Cauldron, plain background: the dither planes ("off" hides them; on by default).
    pub dither: Option<String>,
    /// The working stream's plane: "ripple", else the valley faded in at the bottom.
    pub dither_work: Option<String>,
    /// "moving" plays the planes' loop; else they are still.
    pub dither_motion: Option<String>,
    /// How Backspace tells you something needs you: "system" (the OS's
    /// notifications), "asks" (those, but not for work that just finished), "app" (inside the app only) or "off".
    pub notify: String,
    /// Where a new chat goes unless the user picks otherwise.
    pub default_route: Option<crate::chat::Route>,
    /// Where traces go besides this machine (Settings → Tracing).
    pub tracing: crate::trace::Export,
    /// Agents that live elsewhere and speak A2A, brought into Backspace.
    pub remote_agents: Vec<RemoteAgent>,
    /// Outside tools (MCP servers) bots can be given (a bot's Connected apps).
    pub connections: Vec<Connection>,
    /// Colours, fonts and contrast, layered over the theme (Settings → Appearance).
    pub appearance: Appearance,
    /// Small local jobs (reading, classifying, summarising) go here when a
    /// runner is up: the `model_server` id of a tiny model, e.g.
    /// "ollama:lfm2.5:latest". None: only the big agent's own model.
    pub subagent_model: Option<String>,
    /// What every side stream runs on (Settings > Agents > Side streams), on any CLI. None: its
    /// main's CLI one size down (`chat::side_route`).
    pub side_route: Option<crate::chat::Route>,
    /// The first version of `side_route`: a Claude Code model only. Read, never written.
    #[serde(skip_serializing)]
    pub side_model: Option<String>,
    /// Which small delegated jobs that model runs, from "scouts", "triage"
    /// and "workers". Empty: scouts, the moment a model is chosen (they are
    /// the read-only lookups that are safe to hand to a small model).
    pub local_tasks: Vec<String>,
    /// Agents' browser and desktop use (hands/mod.rs).
    pub hands: Hands,
    /// This machine's model server: one OpenAI-compatible URL for every model
    /// it can reach (model_gateway.rs).
    pub model_serve: ModelServeCfg,
    /// Model servers on the local network the user added (Settings → Local
    /// models → On the network), probed alongside this machine's own.
    pub lan_models: Vec<LanServer>,
    /// Downloaded models kept in memory and loaded at launch (model_engine.rs).
    pub pinned_models: Vec<String>,
    /// Brainpowr Engine: context, idle unload, models at once, GPU layers.
    pub engine: brainpowr_engine::Settings,
    /// Which installed llama.cpp build to run; None: the best for this machine.
    pub engine_variant: Option<String>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            theme: "system".into(),
            machines: vec![],
            share: Share::default(),
            check_updates: true,
            keep_running: true,
            quit_skip_idle: false,
            start_at_login: true,
            tabs: TabSpec::defaults(),
            active_tab: 0,
            tabs_by_project: BTreeMap::new(),
            onboarded: false,
            mode: "chat".into(),
            code_view: "agents".into(),
            split: None,
            pinned_apps: vec![],
            memory_on: true,
            memory_auto: true,
            memory_dream: false,
            chat_view: "chat".into(),
            motion: "full".into(),
            wb_view: "canvases".into(),
            planner: None,
            cli_permission: "edits".into(),
            fav_models: Vec::new(),
            cli_effort: None,
            backdrop: "harbour".into(),
            stream_bg: None,
            stream_dim: None,
            look_v: 0,
            bunnies: None,
            stream_bg_hidden: false,
            frost: None,
            sidebar_shade: false,
            shell_flat: false,
            window_style: None,
            model_tray: None,
            look: None,
            routines_board: false,
            dock_at: String::new(),
            dock_part: None,
            sidebar_w: None,
            support_w: None,
            streams_show_done: false,
            sidebar_color: None,
            main_color: None,
            themes: Vec::new(),
            dither: None,
            dither_work: None,
            dither_motion: None,
            notify: "system".into(),
            companion: CompanionCfg::default(),
            uses: vec!["chat".into(), "code".into()],
            harnesses: BTreeMap::new(),
            ollama_url: "http://localhost:11434".into(),
            routers: vec![],
            cloud: CloudCfg::default(),
            projects: vec![],
            default_route: None,
            tracing: Default::default(),
            remote_agents: vec![],
            connections: vec![],
            worker: None,
            worker_exclude: vec![],
            stage_models: BTreeMap::new(),
            ship_target: "local".into(),
            api_keys: BTreeMap::new(),
            appearance: Appearance::default(),
            subagent_model: None,
            side_route: None,
            side_model: None,
            local_tasks: vec![],
            hands: Hands::default(),
            model_serve: ModelServeCfg::default(),
            lan_models: vec![],
            pinned_models: vec![],
            engine: Default::default(),
            engine_variant: None,
        }
    }
}

/// Browser and desktop use (Settings → Agents → Browser). Which agents may
/// use them is each agent's own (`Agent::hands`); this is how.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Hands {
    /// What drives `browser_task`'s fast loop: "local" (a small model on
    /// this machine, `model`), "jev" (TypeSafe's hosted Jev, needs
    /// TYPESAFE_API_KEY) or "" (no fast loop: the agent's own model reads
    /// the page and acts step by step).
    pub decider: String,
    /// The local model, as `runtime:model` ("ollama:qwen3:4b"); empty:
    /// `subagent_model`. Also writes the text Jev types.
    pub model: String,
    /// Chrome, Edge or Brave to use; empty: found on its own.
    pub chrome: String,
    /// Run that browser without a window.
    pub headless: bool,
}

/// The Appearance panel: an accent, a background and a foreground on top of
/// the light/dark theme, the two font stacks, the window's material and contrast.
/// Every field empty means "whatever the theme already says".
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Appearance {
    /// Accent for the light theme, a hex colour ("#cf5a24").
    pub accent: String,
    /// Accent for the dark theme; empty falls back to `accent`.
    pub accent_dark: String,
    pub bg: String,
    pub fg: String,
    /// The home field's glyph colour. Empty: the theme's green.
    pub ascii: String,
    /// Empty: the bundled Inter. A name is used verbatim, then a system one.
    pub ui_font: String,
    /// Empty: the platform monospace stack.
    pub code_font: String,
    /// What the window is made of: "" or "frosted" (glass over the painting),
    /// "clear" (the desktop behind the window shows through), "solid".
    pub window: String,
    /// 0.6 (softest) .. 1.4 (sharpest). 1.0 is the theme as designed.
    pub contrast: f32,
}

impl Appearance {
    /// Contrast rounded into the range the panel offers, 1.0 when unset.
    pub fn contrast_or_default(&self) -> f32 {
        if self.contrast <= 0.0 {
            1.0
        } else {
            self.contrast.clamp(0.6, 1.4)
        }
    }

    /// The CSS custom properties this panel owns, as `(name, value)`.
    /// Returned rather than written here so the shells can apply them to
    /// whichever document holds the window.
    pub fn css(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        let var = |n: &str, v: &str| Some((n.to_string(), v.to_string()));
        if !self.accent.is_empty() {
            out.extend(var("--bs-accent", &self.accent));
        }
        if !self.bg.is_empty() {
            out.extend(var("--page-bg", &self.bg).into_iter().chain(var("--bs-chat-bg", &self.bg)));
        }
        if !self.fg.is_empty() {
            out.extend(
                var("--fg", &self.fg)
                    .into_iter()
                    .chain(var("--page-fg", &self.fg))
                    .chain(var("--foreground", &self.fg)),
            );
        }
        if !self.ascii.is_empty() {
            out.extend(var("--bs-ascii", &self.ascii));
        }
        if !self.ui_font.is_empty() {
            out.extend(var("--font-ui", &self.ui_font));
        }
        if !self.code_font.is_empty() {
            out.extend(var("--font-mono", &self.code_font));
        }
        out
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct CompanionCfg {
    pub enabled: bool,
    /// Listens on every interface so a phone on the same network can reach it.
    pub addr: String,
    pub token: String,
    /// Off (the default): the listener binds loopback, where only this machine
    /// can reach it. Turn it on when a phone has to connect over the network —
    /// the address then has to be a LAN one too. Two switches because the
    /// audit's point stands: plain HTTP with a token, chats that drive agents,
    /// and a bot webhook is not something to expose by accident.
    pub allow_lan: bool,
}

impl Default for CompanionCfg {
    fn default() -> Self {
        Self {
            enabled: false,
            addr: "127.0.0.1:7421".into(),
            token: crate::remote::new_token(),
            allow_lan: false,
        }
    }
}

impl CompanionCfg {
    /// The address to bind: loopback while `allow_lan` is off, whatever the
    /// user typed once it is on. An address the user set explicitly to a
    /// non-loopback one is honoured only with `allow_lan`, so upgrading from a
    /// prefs file that carried `0.0.0.0` cannot open the port by itself.
    pub fn bind_addr(&self) -> String {
        let addr = self.addr.trim();
        if self.allow_lan {
            return if addr.is_empty() { "0.0.0.0:7421".into() } else { addr.to_string() };
        }
        let port = addr.rsplit(':').next().filter(|p| !p.is_empty()).unwrap_or("7421");
        format!("127.0.0.1:{port}")
    }

    /// Is this address on this machine only?
    pub fn is_loopback(&self) -> bool {
        let a = self.bind_addr();
        a.starts_with("127.") || a.starts_with("localhost") || a.starts_with("[::1]")
    }
}

/// The model server (model_gateway.rs). On by default and loopback only, the
/// way Atomic Chat serves `localhost:1337`: tools on this machine get one
/// OpenAI-compatible URL for every model it can reach, keyless. Other machines
/// only once `allow_lan` is on, and then always with the token.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct ModelServeCfg {
    pub enabled: bool,
    pub addr: String,
    pub token: String,
    pub allow_lan: bool,
}

impl Default for ModelServeCfg {
    fn default() -> Self {
        Self {
            enabled: true,
            addr: "127.0.0.1:7422".into(),
            token: crate::remote::new_token(),
            allow_lan: false,
        }
    }
}

impl ModelServeCfg {
    /// Loopback while `allow_lan` is off, every interface once it is on; the
    /// port is the user's either way.
    pub fn bind_addr(&self) -> String {
        let port = self.port();
        if self.allow_lan {
            format!("0.0.0.0:{port}")
        } else {
            format!("127.0.0.1:{port}")
        }
    }

    pub fn port(&self) -> u16 {
        self.addr.trim().rsplit(':').next().and_then(|p| p.parse().ok()).unwrap_or(7422)
    }

    /// The URL tools on this machine use, OpenAI form.
    pub fn local_url(&self) -> String {
        format!("http://127.0.0.1:{}/v1", self.port())
    }
}

/// A model server on the local network: another machine's Ollama, LM Studio,
/// Atomic Chat or Backspace model server, by its OpenAI-compatible base URL.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct LanServer {
    pub name: String,
    /// `http://192.168.1.20:11434/v1`.
    pub base_url: String,
    /// Bearer token, when the server wants one (a Backspace server always does).
    pub token: String,
}

/// The second pane of the split view.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SplitCfg {
    /// "chat", "code", "memory" or "app:<id>".
    pub what: String,
    /// The main pane's share of the width, 0.2..0.8.
    pub ratio: f32,
}

/// Any OpenAI-compatible endpoint: OpenRouter, LM Studio, vLLM, LiteLLM,
/// a company gateway...
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct RouterCfg {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub api_key: String,
    /// Models the user picked to show; empty means all the endpoint lists.
    pub models: Vec<String>,
}

/// A remote agent over A2A: its card's name and description, and where
/// to send messages.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct RemoteAgent {
    pub id: String,
    pub name: String,
    pub description: String,
    /// The JSON-RPC endpoint from its card.
    pub url: String,
    /// Bearer token, if it wants one.
    pub token: String,
}

/// An MCP server bots can use: a command that runs one here, or its URL.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Connection {
    /// Its MCP server name: lowercase letters, digits and underscores.
    pub id: String,
    pub name: String,
    /// `npx -y @modelcontextprotocol/server-github`, or `https://mcp.example.com/mcp`.
    pub target: String,
}

impl Connection {
    /// Its entry in an `mcpServers` config.
    /// ponytail: the command splits on spaces; quoted arguments and env come when a server needs them.
    pub fn server(&self) -> serde_json::Value {
        let t = self.target.trim();
        if t.starts_with("http://") || t.starts_with("https://") {
            return serde_json::json!({"type": "http", "url": t});
        }
        let mut parts = t.split_whitespace();
        serde_json::json!({"command": parts.next().unwrap_or(""), "args": parts.collect::<Vec<_>>()})
    }
}

/// The Backspace Cloud account on this machine.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct CloudCfg {
    pub url: String,
    /// Account token from sign-up; empty = not signed up.
    pub token: String,
}

impl Default for CloudCfg {
    fn default() -> Self {
        Self {
            url: std::env::var("BACKSPACE_CLOUD_URL")
                .unwrap_or_else(|_| "http://127.0.0.1:7430".into()),
            token: String::new(),
        }
    }
}

/// A remote machine running the harness (`backspace-cli serve`, or a
/// desktop shell with sharing on).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct MachineCfg {
    pub name: String,
    pub url: String,
    pub token: String,
}

/// Serving this machine's harness to others.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Share {
    pub enabled: bool,
    pub addr: String,
    pub token: String,
}

impl Default for Share {
    fn default() -> Self {
        Self {
            enabled: false,
            addr: "127.0.0.1:7420".into(),
            token: crate::remote::new_token(),
        }
    }
}

/// One project's canvas layout: the tabs it had open and which was showing.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct TabsFor {
    pub tabs: Vec<TabSpec>,
    pub active: usize,
}

/// A title-bar tab: up to four canvases side by side (four = 2x2).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct TabSpec {    /// None: the tab shows its layout icon instead of a name.
    pub name: Option<String>,
    pub panes: Vec<PaneSpec>,
    /// How the panes are arranged; None (older prefs) means the default
    /// for their count.
    pub layout: Option<crate::layout::Node>,
}

impl Default for TabSpec {
    fn default() -> Self {
        Self {
            name: None,
            panes: vec![PaneSpec::default()],
            layout: None,
        }
    }
}

impl TabSpec {
    pub fn new(name: Option<String>, panes: Vec<PaneSpec>) -> Self {
        Self {
            name,
            panes,
            ..Self::default()
        }
    }

    /// The layout to draw: the saved one if it still matches the panes.
    pub fn tree(&self) -> crate::layout::Node {
        match &self.layout {
            Some(t) if t.valid_for(self.panes.len()) => t.clone(),
            _ => crate::layout::Node::default_for(self.panes.len()),
        }
    }

    pub fn defaults() -> Vec<TabSpec> {
        // One empty canvas to start. The IDE asks what you want to open here
        // rather than guessing a session: the chooser is the canvas's own face,
        // and it is a click either way.
        vec![TabSpec::new(None, vec![PaneSpec::of("empty")])]
    }
}

/// What a canvas shows. `kind`: "empty" (the picker), "agent", "files",
/// "browser", "diagram", "docs", "options" or "harness" (a coding harness in
/// its own chat thread, relay.rs).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct PaneSpec {
    pub kind: String,
    pub agent: usize,
    pub url: Option<String>,
    /// For "options": which set to show (an `options::OptionSet` id).
    pub option: Option<String>,
    /// For "harness": its chat thread, the name the other tiles call it by,
    /// and whether it coordinates the tab.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub coordinator: bool,
}

impl Default for PaneSpec {
    fn default() -> Self {
        Self::of("empty")
    }
}

impl PaneSpec {
    pub fn of(kind: &str) -> Self {
        Self {
            kind: kind.into(),
            agent: 0,
            url: None,
            option: None,
            thread: None,
            label: None,
            coordinator: false,
        }
    }
    pub fn agent(id: usize) -> Self {
        Self {
            agent: id,
            ..Self::of("agent")
        }
    }
    pub fn files(id: usize) -> Self {
        Self {
            agent: id,
            ..Self::of("files")
        }
    }
}

impl Prefs {
    /// The decision model a stage reads, with Learn's older "commit" key.
    pub fn stage_model(&self, stage: crate::phase::Stage) -> Option<crate::chat::Route> {
        self.stage_models.get(stage.key()).or_else(|| (stage == crate::phase::Stage::Learn).then(|| self.stage_models.get("commit")).flatten()).cloned()
    }

    /// `BACKSPACE_PREFS` overrides the location (tests, benches, profiles).
    pub fn path() -> Option<PathBuf> {
        if let Some(p) = std::env::var_os("BACKSPACE_PREFS") {
            return Some(PathBuf::from(p));
        }
        let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
        // Per channel, like the data folder: a nightly saving its prefs must not undo the live app's.
        let dir = match crate::instance::channel() {
            crate::instance::Channel::Live => "backspace",
            crate::instance::Channel::Nightly => "backspace-nightly",
        };
        Some(PathBuf::from(home).join(".config").join(dir).join("prefs.json"))
    }

    /// The side streams' route picked in Settings, reading the older Claude-only pick too (a
    /// `Prefs` built in code, not loaded, may still carry only that).
    pub fn side_pick(&self) -> Option<crate::chat::Route> {
        self.side_route.clone().or_else(|| {
            let m = self.side_model.as_deref().map(str::trim).filter(|m| !m.is_empty())?;
            Some(crate::chat::Route { kind: crate::chat::RouteKind::Cli, provider: "claude".into(), model: Some(m.to_string()) })
        })
    }

    pub fn load() -> Prefs {
        let mut p: Prefs = Self::path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        if p.tabs.is_empty() {
            p.tabs = TabSpec::defaults();
        }
        // The Claude-only side model of the first version becomes a route, kept on the next save.
        if p.side_route.is_none() {
            p.side_route = p.side_pick();
        }
        p.active_tab = p.active_tab.min(p.tabs.len() - 1);
        // A project's layout must never be empty either: an entry with no tabs
        // would render a tab bar with nothing in it.
        for t in p.tabs_by_project.values_mut() {
            if t.tabs.is_empty() {
                t.tabs = TabSpec::defaults();
            }
            t.active = t.active.min(t.tabs.len() - 1);
        }
        p
    }

    /// Where a project's canvas layout is filed. `workspace` is the open
    /// project's absolute path, or "" when none is open and the global `tabs`
    /// apply. Case is folded so a path typed with different case is one entry.
    pub fn tab_key(workspace: &str) -> String {
        let w = workspace.trim();
        if w.is_empty() {
            return String::new();
        }
        w.replace('\\', "/").trim_end_matches('/').to_lowercase()
    }

    /// The tabs to show for a workspace: its own, made from the global default
    /// the first time that project is opened.
    pub fn tabs_for(&self, workspace: &str) -> TabsFor {
        let key = Self::tab_key(workspace);
        if key.is_empty() {
            return TabsFor { tabs: self.tabs.clone(), active: self.active_tab };
        }
        self.tabs_by_project.get(&key).cloned().unwrap_or_else(|| TabsFor {
            tabs: TabSpec::defaults(),
            active: 0,
        })
    }

    /// File a workspace's tabs. An empty workspace writes the global layout, so
    /// the app still remembers where you were with no project open.
    pub fn set_tabs_for(&mut self, workspace: &str, tabs: Vec<TabSpec>, active: usize) {
        let key = Self::tab_key(workspace);
        if key.is_empty() {
            self.set_global_tabs(tabs, active);
            return;
        }
        let tabs = if tabs.is_empty() { TabSpec::defaults() } else { tabs };
        let active = active.min(tabs.len() - 1);
        self.tabs_by_project.insert(key, TabsFor { tabs, active });
    }

    fn set_global_tabs(&mut self, tabs: Vec<TabSpec>, active: usize) {
        if !tabs.is_empty() {
            self.tabs = tabs;
            self.active_tab = active.min(self.tabs.len() - 1);
        }
    }

    /// Holds API keys and tokens, so it is written readable by you only.
    pub fn save(&self) {
        if let Some(path) = Self::path() {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if let Ok(s) = serde_json::to_string_pretty(self) {
                let _ = std::fs::write(&path, s);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
                }
            }
        }
    }

    /// Put the saved API keys into this process's environment, where the
    /// harness config looks for them. A variable already set wins.
    pub fn apply_keys(&self) {
        for (k, v) in &self.api_keys {
            if !v.is_empty() && std::env::var_os(k).is_none_or(|x| x.is_empty()) {
                std::env::set_var(k, v);
            }
        }
    }

    /// Remember a project folder at the top of the recent list.
    pub fn touch_project(&mut self, path: &str) {
        self.projects.retain(|p| p != path);
        self.projects.insert(0, path.to_string());
        self.projects.truncate(12);
    }

    /// Where chats, attachments and the CLI scratch folder live.
    /// `BACKSPACE_DATA` overrides it.
    /// Where a stream works when nobody picked a folder (Charles, 21 Nov: never force a folder):
    /// `~/Cauldron` (`%USERPROFILE%\Cauldron`), made on first use. The librarian may file the
    /// stream into a real project later. `CAULDRON_WORKSPACE` overrides it.
    pub fn default_workspace() -> PathBuf {
        let dir = std::env::var_os("CAULDRON_WORKSPACE").map(PathBuf::from).unwrap_or_else(|| {
            std::env::var_os("USERPROFILE")
                .filter(|_| cfg!(windows))
                .or_else(|| std::env::var_os("HOME"))
                .map(PathBuf::from)
                .unwrap_or_else(std::env::temp_dir)
                .join("Cauldron")
        });
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    /// A new stream's own project folder in the default workspace, named from what it was asked
    /// (Charles, 21 Nov: real folders in the workspace, as DeepSeek Harness and WorkBuddy make,
    /// not everything in one). Made here, before the CLI starts in it.
    pub fn new_stream_folder(ask: &str) -> PathBuf {
        let root = Self::default_workspace();
        let name = folder_name(ask);
        let mut dir = root.join(&name);
        let mut n = 2;
        while dir.exists() {
            dir = root.join(format!("{name}-{n}"));
            n += 1;
        }
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    pub fn data_dir() -> PathBuf {
        if let Some(p) = std::env::var_os("BACKSPACE_DATA") {
            return PathBuf::from(p);
        }
        let home = std::env::var_os("HOME")
            .or_else(|| std::env::var_os("USERPROFILE"))
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        // Each channel keeps its own folder, so a nightly can run beside the live app (instance.rs).
        let ch = crate::instance::channel();
        if cfg!(target_os = "macos") {
            home.join("Library/Application Support").join(ch.data_folder(true))
        } else {
            home.join(".local/share").join(ch.data_folder(false))
        }
    }
}

/// A folder name from a stream's first message: its first words, lower case, joined by "-".
/// Letters of any script stay; what Windows refuses in a name goes, and so do its device names.
fn folder_name(ask: &str) -> String {
    let words: Vec<String> = ask
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .take(6)
        .map(str::to_lowercase)
        .collect();
    let mut name = String::new();
    for w in words {
        if name.chars().count() + w.chars().count() > 40 {
            break;
        }
        if !name.is_empty() {
            name.push('-');
        }
        name.push_str(&w);
    }
    let reserved = ["con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9"];
    if name.is_empty() || reserved.contains(&name.as_str()) {
        name = format!("stream-{}", if name.is_empty() { "new" } else { &name });
    }
    name
}

#[cfg(test)]
mod folder_name_tests {
    use super::folder_name;

    #[test]
    fn a_stream_folder_is_named_from_its_ask() {
        assert_eq!(folder_name("Make a pong game!"), "make-a-pong-game");
        assert_eq!(folder_name("say hello in chinese: 你好 世界"), "say-hello-in-chinese-你好-世界");
        assert_eq!(folder_name("fix C:\\Users\\x <bad>|name?"), "fix-c-users-x-bad-name");
        assert_eq!(folder_name("CON"), "stream-con");
        assert_eq!(folder_name("???"), "stream-new");
        assert!(folder_name(&"word ".repeat(30)).chars().count() <= 40);
    }
}
