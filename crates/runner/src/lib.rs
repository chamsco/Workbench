//! One turn on any model or agent, as one stream of events.
//!
//! Backspace talks to many things that answer: coding CLIs on your own
//! subscription (Claude Code, Codex, Cursor, OpenCode, Grok), a model in
//! Ollama, any OpenAI-compatible API (OpenRouter, LM Studio, vLLM, xAI,
//! Meta's Muse API…), and remote agents that speak A2A. This crate hides the
//! differences: build a [`Request`], call [`run`], and get [`Event`]s (text,
//! tool calls, the session to resume, cost) as they happen.
//!
//! It knows nothing about chats, threads, prefs or a UI, so another app can
//! use it as is (MIT). Finding the CLIs on a machine is the caller's job:
//! pass the binary in [`Target::Cli`].

use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

pub mod a2a;
mod opencode;

/// Windows `CREATE_NO_WINDOW`: a console program started by the app (a GUI
/// program with no console) gets no window of its own. Without it every git,
/// CLI or shell call flashes a terminal window on screen.
#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// `std::process::Command::new` that never opens a console window on Windows.
pub fn cmd(program: impl AsRef<std::ffi::OsStr>) -> std::process::Command {
    #[allow(unused_mut)]
    let mut c = std::process::Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

/// `tokio::process::Command::new` that never opens a console window on Windows.
pub fn tokio_cmd(program: impl AsRef<std::ffi::OsStr>) -> tokio::process::Command {
    #[allow(unused_mut)]
    let mut c = tokio::process::Command::new(program);
    #[cfg(windows)]
    c.creation_flags(CREATE_NO_WINDOW);
    c
}

/// Who answers.
#[derive(Clone, Debug)]
pub enum Target {
    /// A coding CLI, run headless: `provider` is claude, codex, cursor,
    /// opencode, grok or gemini; `bin` is the executable to start.
    Cli { provider: String, bin: PathBuf },
    /// Ollama's own API at `url` (e.g. http://localhost:11434).
    Ollama { url: String },
    /// Any OpenAI-compatible Chat Completions API (`base` ends before
    /// `/chat/completions`).
    OpenAi { base: String, key: String },
    /// A remote agent speaking A2A (JSON-RPC `message/send`) at `url`.
    A2a { url: String, token: Option<String> },
}

/// A file that came with a message.
#[derive(Clone, Debug)]
pub struct File {
    pub name: String,
    pub mime: String,
    pub path: PathBuf,
}

/// One message of the conversation so far. The last one is what to answer.
#[derive(Clone, Debug)]
pub struct Turn {
    pub user: bool,
    pub text: String,
    /// For an answer from someone else than the target (another CLI, an
    /// agent): their name, shown in transcripts.
    pub who: Option<String>,
    pub files: Vec<File>,
}

impl Turn {
    pub fn user(text: impl Into<String>) -> Self {
        Self { user: true, text: text.into(), who: None, files: vec![] }
    }
}

#[derive(Clone, Debug)]
pub struct Request {
    pub target: Target,
    pub model: Option<String>,
    /// Extra instructions (a brief, memory notes).
    pub system: Option<String>,
    pub history: Vec<Turn>,
    /// A session to resume (Claude Code's session id, an A2A context id).
    /// With one, only the last turn is sent.
    pub session: Option<String>,
    /// Where a CLI runs.
    pub cwd: PathBuf,
    /// Whether a CLI may edit files and run commands in `cwd`.
    pub edit: bool,
    /// Extra environment for a CLI (PATH included, if you need it).
    pub env: Vec<(String, String)>,
    /// Variables the CLI is not given, whether they come from `env` or from this process.
    pub env_remove: Vec<String>,
    /// An MCP config for CLIs that take one (`{"mcpServers": {...}}`).
    pub mcp: Option<Value>,
    /// Tool name prefixes the CLI may call without asking ("mcp__backspace").
    pub mcp_allow: Vec<String>,
    /// More folders a CLI may read and edit.
    pub add_dirs: Vec<PathBuf>,
    /// With `edit`, what a CLI may do without asking: "edits" (the
    /// default: edit files, run the allowed tools), "auto" (the CLI's own
    /// reviewer decides) or "full" (anything; no sandbox). Without it,
    /// "plan" puts Claude Code in its plan mode.
    pub permission: Option<String>,
    /// Tools the CLI may not use, by Claude Code's names (a bot's rules):
    /// Claude drops them; Codex, which can't, is kept read-only when Edit is one.
    pub deny: Vec<String>,
    /// Only the MCP servers in `mcp`, none from the CLI's own config (a bot
    /// held to rules: those servers could do what the rules take away).
    /// Claude Code only: Codex's plugins can't be switched off for one run.
    pub own_mcp_only: bool,
    /// Reasoning effort for CLIs that take one: low, medium, high, xhigh,
    /// max (ultra means each CLI's top).
    pub effort: Option<String>,
    /// A stronger model the CLI may consult (Claude Code's `--advisor`).
    pub advisor: Option<String>,
    /// Extra subagents for CLIs that take them (Claude Code's `--agents`).
    pub agents: Option<Value>,
    /// A command line the CLI runs inside (Backspace's sandbox, M6): the
    /// CLI and its arguments follow it. Empty: the CLI runs as it is.
    pub wrap: Vec<String>,
    /// With `edit` and the default permission: ask before running a command (`Event::Ask`) instead of
    /// running it. Someone must answer (`approve::answer`), or the turn waits. Claude Code only.
    pub ask: bool,
    /// With `ask`: rules already allowed (`Event::Ask`'s), which the CLI does not ask about again.
    pub allowed: Vec<String>,
}

impl Request {
    pub fn new(target: Target, history: Vec<Turn>) -> Self {
        Self {
            target,
            model: None,
            system: None,
            history,
            session: None,
            cwd: std::env::temp_dir(),
            edit: false,
            env: vec![],
            env_remove: vec![],
            mcp: None,
            mcp_allow: vec![],
            add_dirs: vec![],
            permission: None,
            deny: vec![],
            own_mcp_only: false,
            effort: None,
            advisor: None,
            agents: None,
            wrap: vec![],
            ask: false,
            allowed: vec![],
        }
    }
}

/// What happens during a turn, in order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Event {
    /// More of the answer.
    Text { text: String },
    /// The model's reasoning, as far as the target shows it.
    Thinking { text: String },
    /// A new paragraph starts (after a tool call): add a blank line if the
    /// answer so far doesn't end with one.
    Break,
    /// The whole answer so far (CLIs that print plain text).
    Replace { text: String },
    /// The final answer as the target reported it; use it if nothing streamed.
    Final { text: String },
    Model { model: String },
    /// The session to pass back next turn to resume.
    Session { id: String },
    /// Nothing is arriving, and why (a provider throttling, a retry scheduled). Empty clears it.
    Wait { text: String },
    Cost { usd: f64 },
    Usage { input: u64, output: u64 },
    /// How much of the plan's windows is used, as the CLI just reported it.
    Limits { windows: Vec<LimitWindow> },
    /// The CLI waits for a yes or no before it does this (`approve::answer`). `rules` names what a
    /// yes for good would cover, in the CLI's own terms; empty when it offers none.
    Ask { id: String, name: String, input: String, rules: Vec<String> },
    /// That question was answered or taken back.
    AskEnd { id: String },
    ToolStart { id: String, name: String, input: String },
    ToolEnd { id: String, output: String, error: bool },
}

/// One quota window of a subscription: `kind` is "five_hour" or "seven_day", `used` a percentage
/// (it can pass 100), `resets_at` unix seconds.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LimitWindow {
    pub kind: String,
    pub used: f64,
    pub resets_at: u64,
}

pub mod approve;
pub use opencode::shutdown as shutdown_opencode;

pub type Sink<'a> = &'a mut (dyn FnMut(Event) + Send);

/// Run one turn. Dropping the future stops it (a CLI is killed).
pub async fn run(http: &reqwest::Client, req: &Request, on: Sink<'_>) -> Result<()> {
    match &req.target {
        Target::Cli { provider, bin } => run_cli(req, provider, bin, on).await,
        Target::Ollama { url } => run_ollama(http, req, url.trim_end_matches('/'), on).await,
        Target::OpenAi { base, key } => run_openai(http, req, base, key, on).await,
        Target::A2a { url, token } => a2a::run(http, req, url, token.as_deref(), on).await,
    }
}

/// Run one turn and return the answer's text (for background jobs).
pub async fn ask(http: &reqwest::Client, req: &Request) -> Result<String> {
    let mut text = String::new();
    let mut fin = String::new();
    run(http, req, &mut |e| match e {
        Event::Text { text: t } => text.push_str(&t),
        Event::Break if !text.is_empty() && !text.ends_with("\n\n") => text.push_str("\n\n"),
        Event::Replace { text: t } => text = t,
        Event::Final { text: t } => fin = t,
        _ => {}
    })
    .await?;
    Ok(if text.trim().is_empty() { fin } else { text })
}

// ------------------------------------------------------------ helpers

/// Strip ANSI escapes and carriage returns from CLI output.
pub fn plain(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\u{1b}' {
            if it.peek() == Some(&'[') {
                it.next();
                for d in it.by_ref() {
                    if d.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        if c != '\r' {
            out.push(c);
        }
    }
    out
}

/// A tool call's input as JSON text, cut to `max` bytes, with the short fields that name what it
/// works on (the file, the command) first. serde_json sorts keys, so a write's `content` came
/// before its `file_path` and a long file lost its path to the cut.
pub fn tool_input(v: &Value, max: usize) -> String {
    const FIRST: [&str; 6] = ["file_path", "filePath", "path", "notebook_path", "command", "url"];
    let Some(o) = v.as_object() else { return truncate(&v.to_string(), max).to_string() };
    let mut parts: Vec<String> = Vec::with_capacity(o.len());
    for k in FIRST.iter().filter(|k| o.contains_key(**k)) {
        parts.push(format!("{}:{}", Value::from(*k), o[*k]));
    }
    for (k, x) in o.iter().filter(|(k, _)| !FIRST.contains(&k.as_str())) {
        parts.push(format!("{}:{}", Value::from(k.as_str()), x));
    }
    truncate(&format!("{{{}}}", parts.join(",")), max).to_string()
}

pub fn truncate(s: &str, max: usize) -> &str {
    if s.len() <= max {
        return s;
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

fn attached(t: &Turn) -> String {
    t.files.iter().map(|f| format!("\n\n[Attached: {} at {}]", f.name, f.path.display())).collect()
}

/// The conversation as one prompt, for targets that can't resume a session.
pub fn transcript(hist: &[Turn]) -> String {
    let mut p = String::new();
    if hist.len() > 1 {
        p.push_str("Conversation so far:\n\n");
        for m in &hist[..hist.len() - 1] {
            let who = match (m.user, &m.who) {
                (true, _) => "User".to_string(),
                (false, Some(w)) => format!("Assistant ({w})"),
                _ => "Assistant".to_string(),
            };
            let text: String = m.text.chars().take(4000).collect();
            p.push_str(&format!("{who}: {text}\n\n"));
        }
        p.push_str("Reply to the user's last message:\n\n");
    }
    if let Some(m) = hist.last() {
        p.push_str(&m.text);
        p.push_str(&attached(m));
    }
    p
}

/// What to send: the last turn alone with a session, the transcript without.
fn prompt(req: &Request) -> String {
    match (&req.session, req.history.last()) {
        (Some(_), Some(m)) => format!("{}{}", m.text, attached(m)),
        _ => transcript(&req.history),
    }
}

fn with_system(req: &Request, p: String) -> String {
    match &req.system {
        Some(s) => format!("{s}\n\n---\n\n{p}"),
        None => p,
    }
}

fn b64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

fn images(t: &Turn) -> Vec<(String, String)> {
    t.files
        .iter()
        .filter(|f| f.mime.starts_with("image/"))
        .filter_map(|f| Some((f.mime.clone(), b64(&std::fs::read(&f.path).ok()?))))
        .collect()
}

/// The turn's text with its text files inlined (for HTTP targets).
fn text_with_files(t: &Turn) -> String {
    let mut s = t.text.clone();
    for f in t.files.iter().filter(|f| !f.mime.starts_with("image/")) {
        if let Ok(body) = std::fs::read_to_string(&f.path) {
            let body: String = body.chars().take(60_000).collect();
            s.push_str(&format!("\n\n--- {} ---\n{body}", f.name));
        }
    }
    s
}

fn tool_text(v: &Value) -> String {
    let s = match v {
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("\n"),
        Value::Null => String::new(),
        other => other.to_string(),
    };
    truncate(&s, 4000).to_string()
}

// ------------------------------------------------------------ CLIs

/// Kills a process and its children when dropped (Windows; elsewhere
/// `kill_on_drop` reaches the CLI itself, which is enough).
struct KillTree(Option<u32>);

impl Drop for KillTree {
    fn drop(&mut self) {
        #[cfg(windows)]
        if let Some(pid) = self.0 {
            let _ = cmd("taskkill")
                .args(["/T", "/F", "/PID", &pid.to_string()])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
}

/// `{"mcpServers": ...}` as OpenCode's inline config: a local server is its
/// command and arguments in one list, a remote one its URL.
fn opencode_config(mcp: &Value) -> Option<Value> {
    let mut out = serde_json::Map::new();
    for (name, srv) in mcp["mcpServers"].as_object()? {
        let entry = if let Some(cmd) = srv["command"].as_str() {
            let mut argv = vec![Value::from(cmd)];
            argv.extend(srv["args"].as_array().cloned().unwrap_or_default());
            json!({"type": "local", "command": argv, "environment": srv.get("env").cloned().unwrap_or(json!({})), "enabled": true})
        } else if let Some(url) = srv["url"].as_str() {
            json!({"type": "remote", "url": url, "headers": srv.get("headers").cloned().unwrap_or(json!({})), "enabled": true})
        } else {
            continue;
        };
        out.insert(name.clone(), entry);
    }
    (!out.is_empty()).then(|| json!({"mcp": out}))
}

/// A JSON value as a TOML inline value (for Codex's `-c key=value`). JSON
/// strings are valid TOML basic strings.
fn toml_inline(v: &Value) -> String {
    match v {
        Value::Object(m) => format!(
            "{{{}}}",
            m.iter().map(|(k, v)| format!("{}={}", serde_json::to_string(k).unwrap_or_default(), toml_inline(v))).collect::<Vec<_>>().join(",")
        ),
        Value::Array(a) => format!("[{}]", a.iter().map(toml_inline).collect::<Vec<_>>().join(",")),
        other => other.to_string(),
    }
}

/// The command line, environment and stdin text of one CLI turn. Nothing is started here, so a test
/// can read exactly what a CLI would be given.
fn build_cli(req: &Request, provider: &str, bin: &PathBuf) -> Result<(tokio::process::Command, Option<String>)> {
    // In Backspace's sandbox (M6) the sandbox's command comes first and runs the CLI.
    let mut cmd = match req.wrap.split_first() {
        Some((first, rest)) => {
            let mut c = tokio_cmd(first);
            c.args(rest).arg(bin);
            c
        }
        None => tokio_cmd(bin),
    };
    cmd.current_dir(&req.cwd)
        .env("NO_COLOR", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    // Started from inside another Claude Code session (a terminal running
    // it), the CLI would inherit that session's identity: drop it so each
    // run gets its own session to resume.
    for k in ["CLAUDECODE", "CLAUDE_CODE_SESSION_ID", "CLAUDE_CODE_REMOTE_SESSION_ID", "CLAUDE_CODE_CHILD_SESSION", "CLAUDE_PID"] {
        cmd.env_remove(k);
    }
    for (k, v) in &req.env {
        cmd.env(k, v);
    }
    for k in &req.env_remove {
        cmd.env_remove(k);
    }
    let model = req.model.clone().filter(|m| !m.is_empty());
    let stdin_text: Option<String>;
    match provider {
        "claude" => {
            cmd.args(["-p", "--output-format", "stream-json", "--verbose", "--include-partial-messages"]);
            if let Some(s) = &req.session {
                cmd.args(["--resume", s]);
            }
            if let Some(m) = &model {
                cmd.args(["--model", m]);
            }
            if let Some(s) = &req.system {
                cmd.args(["--append-system-prompt", s]);
            }
            if let Some(cfg) = &req.mcp {
                cmd.args(["--mcp-config", &cfg.to_string()]);
            }
            if req.own_mcp_only {
                cmd.arg("--strict-mcp-config");
            }
            for d in &req.add_dirs {
                cmd.args(["--add-dir", &d.display().to_string()]);
            }
            if let Some(e) = &req.effort {
                // Claude Code tops out at max.
                cmd.args(["--effort", match e.as_str() { "ultra" => "max", "minimal" => "low", e => e }]);
            }
            if let Some(a) = &req.advisor {
                cmd.args(["--advisor", a]);
            }
            if let Some(a) = &req.agents {
                cmd.args(["--agents", &a.to_string()]);
            }
            // A denied tool is gone even when the allow list names it (checked with Claude Code 2.x).
            let mut deny = req.deny.clone();
            if asks(req) {
                cmd.args(["--input-format", "stream-json", "--permission-prompt-tool", "stdio"]);
                // Its questions to the user come as ```ask blocks, not through this pipe.
                deny.push("AskUserQuestion".into());
                if !req.allowed.is_empty() {
                    cmd.args(["--settings", &serde_json::json!({ "permissions": { "allow": req.allowed } }).to_string()]);
                }
            }
            if !deny.is_empty() {
                cmd.args(["--disallowedTools", &deny.join(",")]);
            }
            let allow: String = req.mcp_allow.iter().map(|p| format!(",{p}")).collect();
            if req.edit {
                let mode = match req.permission.as_deref() {
                    Some("auto") => "auto",
                    Some("full") => "bypassPermissions",
                    _ => "acceptEdits",
                };
                cmd.args(["--permission-mode", mode, "--allowedTools", &format!("{}Edit,Write,Read,Glob,Grep,WebFetch{allow}", if asks(req) { "" } else { "Bash," })]);
            } else {
                if req.permission.as_deref() == Some("plan") {
                    cmd.args(["--permission-mode", "plan"]);
                }
                if !allow.is_empty() {
                    cmd.args(["--allowedTools", allow.trim_start_matches(',')]);
                }
            }
            stdin_text = Some(if asks(req) {
                format!("{}\n", serde_json::json!({ "type": "user", "message": { "role": "user", "content": prompt(req) } }))
            } else {
                prompt(req)
            });
        }
        "codex" => {
            // `--full-auto` is gone from recent Codex; the sandbox says it.
            cmd.args(["exec", "--json", "--skip-git-repo-check"]);
            // Codex can't drop single tools; a bot that may not edit runs read-only.
            let edit = req.edit && !req.deny.iter().any(|t| t == "Edit");
            match (edit, req.permission.as_deref()) {
                (true, Some("auto")) => cmd.arg("--approve-for-me"),
                (true, Some("full")) => cmd.arg("--dangerously-bypass-approvals-and-sandbox"),
                (true, _) => cmd.args(["-s", "workspace-write"]),
                (false, _) => cmd.args(["-s", "read-only"]),
            };
            if let Some(m) = &model {
                // `--model` is the spelling the documentation gives; `-m` is the same argument. It is an
                // option of `codex exec`, so it is set ahead of `resume` below.
                cmd.args(["--model", m]);
            }
            if let Some(e) = &req.effort {
                // Codex tops out at xhigh.
                let e = if e == "max" || e == "ultra" { "xhigh" } else { e.as_str() };
                cmd.args(["-c", &format!("model_reasoning_effort=\"{e}\"")]);
            }
            if let Some(cfg) = &req.mcp {
                for (name, srv) in cfg["mcpServers"].as_object().into_iter().flatten() {
                    // Codex tells a URL server by its `url`; it has no `type` key.
                    let mut srv = srv.clone();
                    if let Some(o) = srv.as_object_mut() {
                        o.remove("type");
                    }
                    cmd.args(["-c", &format!("mcp_servers.{name}={}", toml_inline(&srv))]);
                }
            }
            if let Some(s) = &req.session {
                cmd.args(["resume", s, "-"]);
                stdin_text = Some(prompt(req));
            } else {
                cmd.arg("-");
                stdin_text = Some(with_system(req, transcript(&req.history)));
            }
        }
        "cursor" => {
            cmd.args(["-p", "--output-format", "text"]);
            if req.edit {
                cmd.arg("--force");
            }
            if let Some(m) = &model {
                cmd.args(["--model", m]);
            }
            cmd.arg(with_system(req, transcript(&req.history)));
            stdin_text = None;
        }
        "opencode" => {
            cmd.arg("run");
            // OpenCode reads inline config from this variable: the same MCP
            // servers the other CLIs get, so its bot has its hands and memory too.
            if let Some(cfg) = req.mcp.as_ref().and_then(opencode_config) {
                cmd.env("OPENCODE_CONFIG_CONTENT", cfg.to_string());
            }
            if let Some(m) = &model {
                cmd.args(["-m", m]);
            }
            cmd.arg(with_system(req, transcript(&req.history)));
            stdin_text = None;
        }
        "grok" => {
            if let Some(m) = &model {
                cmd.args(["-m", m]);
            }
            cmd.args(["-p", &with_system(req, transcript(&req.history))]);
            stdin_text = None;
        }
        "gemini" => {
            // Gemini CLI's headless mode: one JSON object per line (init, message deltas,
            // tool_use/tool_result, result). It is not resumed by id: the history goes in
            // the prompt, as for Cursor.
            cmd.args(["--output-format", "stream-json"]);
            if let Some(m) = &model {
                cmd.args(["-m", m]);
            }
            match (req.edit, req.permission.as_deref()) {
                (true, Some("full")) => cmd.arg("--yolo"),
                (true, _) => cmd.args(["--approval-mode", "auto_edit"]),
                (false, _) => cmd.args(["--approval-mode", "default"]),
            };
            for d in &req.add_dirs {
                cmd.args(["--include-directories", &d.display().to_string()]);
            }
            cmd.args(["-p", &with_system(req, transcript(&req.history))]);
            stdin_text = None;
        }
        other => bail!("{other} has no one-shot mode to chat with; use it from a project"),
    }
    Ok((cmd, stdin_text))
}

/// Whether this run asks before a command.
fn asks(req: &Request) -> bool {
    req.ask && req.edit && !matches!(req.permission.as_deref(), Some("auto" | "full" | "plan"))
}

async fn run_cli(req: &Request, provider: &str, bin: &PathBuf, on: Sink<'_>) -> Result<()> {
    // OpenCode runs through its own server: real sessions and live tokens.
    if provider == "opencode" {
        return opencode::run(req, bin, on).await;
    }
    let (mut cmd, stdin_text) = build_cli(req, provider, bin)?;
    let mut child = cmd.spawn().with_context(|| format!("starting {}", bin.display()))?;
    // Dropping the turn kills the CLI; on Windows its `.cmd` shim's node
    // child would survive that, so the whole tree goes.
    let mut tree = KillTree(child.id());
    // Kept open while the CLI may ask something; closing it lets the CLI end.
    let mut pipe = None;
    if let (Some(mut w), Some(text)) = (child.stdin.take(), stdin_text) {
        w.write_all(text.as_bytes()).await?;
        if provider == "claude" && asks(req) {
            w.flush().await?;
            pipe = Some(w);
        } else {
            w.shutdown().await?;
        }
    }
    let mut err = child.stderr.take().unwrap();
    let err_task = tokio::spawn(async move {
        let mut s = String::new();
        let _ = err.read_to_string(&mut s).await;
        s
    });
    let mut stdout = child.stdout.take().unwrap();
    // CLIs repeat the session id on many lines: pass on each one once.
    let mut session: Option<String> = None;
    let on = &mut |e: Event| {
        if let Event::Session { id } = &e {
            if session.as_deref() == Some(id.as_str()) {
                return;
            }
            session = Some(id.clone());
        }
        on(e)
    };
    let mut got_partial = false;
    let mut raw = String::new();
    let mut fail: Option<String> = None;
    // Cursor and Grok print plain text, often without a newline until the end: read what has
    // arrived instead of waiting for a whole line, so their text streams (it came all at once).
    let plain_out = !matches!(provider, "claude" | "codex" | "gemini");
    if plain_out {
        let mut bytes: Vec<u8> = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            let n = stdout.read(&mut buf).await?;
            if n == 0 {
                break;
            }
            bytes.extend_from_slice(&buf[..n]);
            on(Event::Replace { text: plain(String::from_utf8_lossy(&bytes).as_ref()).trim().to_string() });
        }
    }
    let mut lines = BufReader::new(stdout).lines();
    let (tx, mut answers) = tokio::sync::mpsc::unbounded_channel();
    let mut open = approve::Open::new(tx);
    loop {
        let line = tokio::select! {
            l = lines.next_line() => match l? { Some(l) => l, None => break },
            Some((id, a)) = answers.recv() => {
                if let (Some(w), Some(l)) = (pipe.as_mut(), open.reply(&id, a)) {
                    w.write_all(l.as_bytes()).await?;
                    w.flush().await?;
                }
                on(Event::AskEnd { id });
                continue;
            }
        };
        if pipe.is_some() {
            let v: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
            match v["type"].as_str() {
                Some("control_request") => {
                    if let Some(e) = open.ask(&v) {
                        on(e);
                    }
                    continue;
                }
                Some("control_cancel_request") => {
                    let id = v["request_id"].as_str().unwrap_or_default();
                    if open.cancel(id) {
                        on(Event::AskEnd { id: id.into() });
                    }
                    continue;
                }
                Some("result") => pipe = None,
                _ => {}
            }
        }
        match provider {
            "claude" => claude_line(&line, &mut got_partial, &mut fail, on),
            "codex" => {
                if serde_json::from_str::<Value>(&line).is_err() {
                    raw.push_str(&line);
                    raw.push('\n');
                    continue;
                }
                codex_line(&line, &mut fail, on);
            }
            "gemini" if serde_json::from_str::<Value>(&line).is_ok() => gemini_line(&line, &mut fail, on),
            _ => {
                raw.push_str(&line);
                raw.push('\n');
                on(Event::Replace { text: plain(&raw).trim().to_string() });
            }
        }
    }
    let status = child.wait().await?;
    tree.0 = None;
    let stderr = err_task.await.unwrap_or_default();
    if let Some(f) = fail {
        bail!(f);
    }
    if !status.success() {
        let msg = plain(stderr.trim());
        let tail: Vec<&str> = msg.lines().rev().take(6).collect();
        let msg = tail.into_iter().rev().collect::<Vec<_>>().join("\n");
        let name = bin.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| provider.into());
        bail!(
            "{name} exited with {}{}",
            status.code().map_or("a signal".into(), |c| format!("code {c}")),
            if msg.is_empty() { String::new() } else { format!(": {msg}") }
        );
    }
    Ok(())
}

/// One line of `gemini --output-format stream-json`.
fn gemini_line(line: &str, fail: &mut Option<String>, on: Sink<'_>) {
    let Ok(v) = serde_json::from_str::<Value>(line) else { return };
    match v["type"].as_str() {
        Some("init") => {
            if let Some(s) = v["session_id"].as_str() {
                on(Event::Session { id: s.into() });
            }
            if let Some(m) = v["model"].as_str() {
                on(Event::Model { model: m.into() });
            }
        }
        Some("message") if v["role"].as_str() == Some("assistant") => {
            let t = v["content"].as_str().unwrap_or_default();
            if v["delta"].as_bool() == Some(true) {
                on(Event::Text { text: t.into() });
            } else {
                on(Event::Final { text: t.into() });
            }
        }
        Some("tool_use") => {
            let id = v["tool_id"].as_str().unwrap_or_default().to_string();
            on(Event::Break);
            on(Event::ToolStart { id, name: v["tool_name"].as_str().unwrap_or("tool").into(), input: v["parameters"].to_string() });
        }
        Some("tool_result") => {
            let id = v["tool_id"].as_str().unwrap_or_default().to_string();
            let output = v["output"].as_str().map(str::to_string).unwrap_or_else(|| v["error"]["message"].as_str().unwrap_or_default().to_string());
            on(Event::ToolEnd { id, output, error: v["status"].as_str() == Some("error") });
        }
        Some("error") => {
            *fail = Some(v["message"].as_str().unwrap_or("Gemini reported an error").to_string());
        }
        Some("result") => {
            if v["status"].as_str() == Some("error") {
                *fail = Some(v["error"]["message"].as_str().unwrap_or("Gemini reported an error").to_string());
            }
            let s = &v["stats"];
            if let (Some(i), Some(o)) = (s["input_tokens"].as_u64(), s["output_tokens"].as_u64()) {
                on(Event::Usage { input: i, output: o });
            }
        }
        _ => {}
    }
}

/// Claude Code's `api_retry` line as one status: "API overloaded (529). Retry 2 of 10 in 4s".
fn api_retry(v: &Value) -> String {
    let status = v["error_status"].as_u64();
    let why = match (v["error"].as_str().filter(|e| !e.is_empty()), status) {
        (_, Some(529)) => "The API is overloaded".to_string(),
        (_, Some(429)) => "Rate limited".to_string(),
        (Some(e), Some(s)) => format!("{} ({s})", e.replace('_', " ")),
        (Some(e), None) => e.replace('_', " "),
        (None, Some(s)) => format!("The API answered {s}"),
        (None, None) => "The API is not answering".to_string(),
    };
    let n = v["attempt"].as_u64().unwrap_or(1);
    let of = v["max_retries"].as_u64().map_or_else(String::new, |m| format!(" of {m}"));
    let wait = v["retry_delay_ms"].as_u64().map_or_else(String::new, |ms| format!(" in {}s", (ms + 999) / 1000));
    format!("{why}. Retry {n}{of}{wait}")
}

/// One line of `claude -p --output-format stream-json`.
fn claude_line(line: &str, got_partial: &mut bool, fail: &mut Option<String>, on: Sink<'_>) {
    let Ok(v) = serde_json::from_str::<Value>(line) else { return };
    match v["type"].as_str() {
        // Claude Code retries a failing API call on its own and says so here; without this the
        // turn looks frozen. One status line, replaced by each attempt and cleared by the next text.
        Some("system") if v["subtype"] == "api_retry" => on(Event::Wait { text: api_retry(&v) }),
        // Only a subscription's turns say this; an API key's have no windows.
        Some("rate_limit_event") => {
            let all = &v["rate_limit_info"]["unifiedWindows"];
            let windows: Vec<LimitWindow> = ["five_hour", "seven_day"]
                .iter()
                .filter_map(|k| Some(LimitWindow { kind: (*k).into(), used: all[*k]["utilization"].as_f64()? * 100.0, resets_at: all[*k]["resetsAt"].as_u64()? }))
                .collect();
            if !windows.is_empty() {
                on(Event::Limits { windows });
            }
        }
        Some("system") => {
            if let Some(s) = v["session_id"].as_str() {
                on(Event::Session { id: s.into() });
            }
            if let Some(m) = v["model"].as_str() {
                on(Event::Model { model: m.into() });
            }
        }
        Some("stream_event") => {
            let e = &v["event"];
            if e["type"] == "content_block_delta" && e["delta"]["type"] == "text_delta" {
                *got_partial = true;
                on(Event::Text { text: e["delta"]["text"].as_str().unwrap_or("").into() });
            } else if e["type"] == "content_block_delta" && e["delta"]["type"] == "thinking_delta" {
                on(Event::Thinking { text: e["delta"]["thinking"].as_str().unwrap_or("").into() });
            } else if e["type"] == "message_start" {
                // A new assistant turn after a tool call.
                on(Event::Break);
            }
        }
        Some("assistant") => {
            for b in v["message"]["content"].as_array().into_iter().flatten() {
                match b["type"].as_str() {
                    Some("text") if !*got_partial => on(Event::Text { text: b["text"].as_str().unwrap_or("").into() }),
                    Some("tool_use") => on(Event::ToolStart {
                        id: b["id"].as_str().unwrap_or("").into(),
                        name: b["name"].as_str().unwrap_or("tool").into(),
                        input: tool_input(&b["input"], 2000),
                    }),
                    _ => {}
                }
            }
        }
        Some("user") => {
            for b in v["message"]["content"].as_array().into_iter().flatten() {
                if b["type"] == "tool_result" {
                    on(Event::ToolEnd {
                        id: b["tool_use_id"].as_str().unwrap_or("").into(),
                        output: tool_text(&b["content"]),
                        error: b["is_error"].as_bool().unwrap_or(false),
                    });
                }
            }
        }
        Some("result") => {
            if let Some(s) = v["session_id"].as_str() {
                on(Event::Session { id: s.into() });
            }
            if let Some(c) = v["total_cost_usd"].as_f64() {
                on(Event::Cost { usd: c });
            }
            let u = &v["usage"];
            if u.is_object() {
                let input = u["input_tokens"].as_u64().unwrap_or(0)
                    + u["cache_read_input_tokens"].as_u64().unwrap_or(0)
                    + u["cache_creation_input_tokens"].as_u64().unwrap_or(0);
                on(Event::Usage { input, output: u["output_tokens"].as_u64().unwrap_or(0) });
            }
            let result = v["result"].as_str().unwrap_or("").to_string();
            if v["is_error"].as_bool().unwrap_or(false) {
                *fail = Some(if result.is_empty() { "Claude reported an error".into() } else { result });
            } else {
                on(Event::Final { text: result });
            }
        }
        _ => {}
    }
}

/// One line of `codex exec --json`.
fn codex_line(line: &str, fail: &mut Option<String>, on: Sink<'_>) {
    let Ok(v) = serde_json::from_str::<Value>(line) else { return };
    let item = &v["item"];
    let kind = item["type"].as_str().or(item["item_type"].as_str()).unwrap_or("");
    let id = item["id"].as_str().unwrap_or("").to_string();
    match v["type"].as_str() {
        Some("thread.started") => {
            if let Some(t) = v["thread_id"].as_str() {
                on(Event::Session { id: t.into() });
            }
        }
        Some("item.started") if !matches!(kind, "agent_message" | "assistant_message" | "reasoning") => {
            let input = item["command"].as_str().map(String::from).unwrap_or_else(|| {
                let t = item["tool"].as_str().unwrap_or("");
                format!("{t} {}", item["arguments"]).trim().to_string()
            });
            on(Event::ToolStart { id, name: kind.into(), input: truncate(&input, 2000).into() });
        }
        Some("item.completed") => match kind {
            "agent_message" | "assistant_message" => {
                if let Some(t) = item["text"].as_str() {
                    // Each message is one paragraph of the reply.
                    on(Event::Break);
                    on(Event::Text { text: t.into() });
                }
            }
            "reasoning" => {
                if let Some(t) = item["text"].as_str().filter(|t| !t.is_empty()) {
                    on(Event::Thinking { text: format!("{t}\n\n") });
                }
            }
            _ => {
                let out = item["aggregated_output"].as_str().map(String::from).unwrap_or_else(|| tool_text(&item["result"]));
                let error = item["status"] == "failed" || item["exit_code"].as_i64().is_some_and(|c| c != 0);
                on(Event::ToolEnd { id, output: truncate(&out, 4000).into(), error });
            }
        },
        Some("turn.completed") => {
            let u = &v["usage"];
            on(Event::Usage {
                input: u["input_tokens"].as_u64().unwrap_or(0),
                output: u["output_tokens"].as_u64().unwrap_or(0),
            });
        }
        Some("error") => *fail = v["message"].as_str().map(str::to_string),
        Some("turn.failed") => *fail = v["error"]["message"].as_str().map(str::to_string),
        _ => {}
    }
}

// ------------------------------------------------------------ HTTP

/// Lines from a streamed HTTP body (NDJSON or SSE).
pub struct Lines {
    resp: reqwest::Response,
    buf: Vec<u8>,
    done: bool,
}

impl Lines {
    pub fn new(resp: reqwest::Response) -> Self {
        Self { resp, buf: Vec::new(), done: false }
    }

    pub async fn next(&mut self) -> Result<Option<String>> {
        loop {
            if let Some(i) = self.buf.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = self.buf.drain(..=i).collect();
                return Ok(Some(String::from_utf8_lossy(&line).trim_end().to_string()));
            }
            if self.done {
                if self.buf.is_empty() {
                    return Ok(None);
                }
                let line = String::from_utf8_lossy(&self.buf).trim_end().to_string();
                self.buf.clear();
                return Ok(Some(line));
            }
            match tokio::time::timeout(Duration::from_secs(300), self.resp.chunk()).await {
                Ok(Ok(Some(c))) => self.buf.extend_from_slice(&c),
                Ok(Ok(None)) => self.done = true,
                Ok(Err(e)) => return Err(e.into()),
                Err(_) => bail!("no data for 5 minutes"),
            }
        }
    }
}

async fn run_ollama(http: &reqwest::Client, req: &Request, url: &str, on: Sink<'_>) -> Result<()> {
    let model = req.model.clone().filter(|m| !m.is_empty()).ok_or_else(|| anyhow!("pick an Ollama model for this chat"))?;
    let messages: Vec<Value> = req
        .system
        .as_ref()
        .map(|s| json!({ "role": "system", "content": s }))
        .into_iter()
        .chain(req.history.iter().map(|m| {
            let mut v = json!({ "role": if m.user { "user" } else { "assistant" }, "content": text_with_files(m) });
            let imgs: Vec<String> = images(m).into_iter().map(|(_, b)| b).collect();
            if !imgs.is_empty() {
                v["images"] = json!(imgs);
            }
            v
        }))
        .collect();
    let resp = http
        .post(format!("{url}/api/chat"))
        .json(&json!({ "model": model, "messages": messages, "stream": true }))
        .send()
        .await
        .map_err(|e| if e.is_connect() { anyhow!("Ollama is not running at {url}. Start it with `ollama serve`.") } else { anyhow!(e) })?;
    let status = resp.status();
    if !status.is_success() {
        let t = resp.text().await.unwrap_or_default();
        bail!("Ollama {status}: {}", truncate(&t, 300));
    }
    on(Event::Model { model: model.clone() });
    let mut lines = Lines::new(resp);
    while let Some(line) = lines.next().await? {
        let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
        if let Some(e) = v["error"].as_str() {
            bail!("Ollama: {e}");
        }
        on(Event::Text { text: v["message"]["content"].as_str().unwrap_or("").into() });
        if v["done"].as_bool() == Some(true) {
            if let (Some(i), Some(o)) = (v["prompt_eval_count"].as_u64(), v["eval_count"].as_u64()) {
                on(Event::Usage { input: i, output: o });
            }
            break;
        }
    }
    Ok(())
}

/// The conversation in Chat Completions shape (images as data URLs).
pub fn openai_messages(system: Option<&str>, hist: &[Turn]) -> Vec<Value> {
    system
        .map(|s| json!({ "role": "system", "content": s }))
        .into_iter()
        .chain(hist.iter().map(|m| {
            let role = if m.user { "user" } else { "assistant" };
            let imgs = images(m);
            let text = text_with_files(m);
            if imgs.is_empty() {
                json!({ "role": role, "content": text })
            } else {
                let mut parts = vec![json!({"type": "text", "text": text})];
                for (mime, b) in imgs {
                    parts.push(json!({"type": "image_url", "image_url": {"url": format!("data:{mime};base64,{b}")}}));
                }
                json!({ "role": role, "content": parts })
            }
        }))
        .collect()
}

async fn run_openai(http: &reqwest::Client, req: &Request, base: &str, key: &str, on: Sink<'_>) -> Result<()> {
    let model = req.model.clone().filter(|m| !m.is_empty()).ok_or_else(|| anyhow!("pick a model for this chat"))?;
    let mut rb = http.post(format!("{}/chat/completions", base.trim_end_matches('/'))).json(&json!({
        "model": model,
        "messages": openai_messages(req.system.as_deref(), &req.history),
        "stream": true,
        "stream_options": {"include_usage": true},
    }));
    if !key.is_empty() {
        rb = rb.bearer_auth(key);
    }
    let resp = rb.send().await.context("request failed")?;
    let status = resp.status();
    if !status.is_success() {
        let t = resp.text().await.unwrap_or_default();
        bail!("{status}: {}", truncate(&t, 400));
    }
    on(Event::Model { model: model.clone() });
    let mut lines = Lines::new(resp);
    while let Some(line) = lines.next().await? {
        let Some(data) = line.strip_prefix("data:") else { continue };
        let data = data.trim();
        if data == "[DONE]" {
            break;
        }
        let Ok(v) = serde_json::from_str::<Value>(data) else { continue };
        if let Some(e) = v["error"]["message"].as_str() {
            bail!("{e}");
        }
        if let Some(t) = v["choices"][0]["delta"]["content"].as_str() {
            on(Event::Text { text: t.into() });
        }
        let u = &v["usage"];
        if u.is_object() {
            on(Event::Usage { input: u["prompt_tokens"].as_u64().unwrap_or(0), output: u["completion_tokens"].as_u64().unwrap_or(0) });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn collect(lines: &[&str], f: fn(&str, &mut Vec<Event>)) -> Vec<Event> {
        let mut out = vec![];
        for l in lines {
            f(l, &mut out);
        }
        out
    }

    #[test]
    fn a_long_write_keeps_its_path_through_the_cut() {
        let v = json!({ "content": "x".repeat(5000), "file_path": "/w/index.html" });
        let s = tool_input(&v, 2000);
        assert!(s.starts_with(r#"{"file_path":"/w/index.html","content":"xx"#), "{}", &s[..60]);
        assert_eq!(s.len(), 2000);
        assert_eq!(tool_input(&json!({ "command": "ls" }), 2000), r#"{"command":"ls"}"#);
    }

    #[test]
    fn claude_stream_with_a_tool_call() {
        let lines = [
            r#"{"type":"system","subtype":"init","session_id":"s1","model":"claude-x"}"#,
            r#"{"type":"stream_event","event":{"type":"message_start"}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"Looking."}}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Looking."},{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}}]}}"#,
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":[{"type":"text","text":"a.txt"}]}]}}"#,
            r#"{"type":"stream_event","event":{"type":"message_start"}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"One file."}}}"#,
            r#"{"type":"result","session_id":"s1","total_cost_usd":0.01,"is_error":false,"result":"One file.","usage":{"input_tokens":10,"cache_read_input_tokens":5,"output_tokens":7}}"#,
        ];
        let (mut got, mut fail, mut ev) = (false, None, vec![]);
        for l in lines {
            claude_line(l, &mut got, &mut fail, &mut |e| ev.push(e));
        }
        assert!(ev.contains(&Event::Session { id: "s1".into() }));
        assert!(ev.contains(&Event::ToolStart { id: "t1".into(), name: "Bash".into(), input: r#"{"command":"ls"}"#.into() }));
        assert!(ev.contains(&Event::ToolEnd { id: "t1".into(), output: "a.txt".into(), error: false }));
        assert!(ev.contains(&Event::Usage { input: 15, output: 7 }));
        assert!(ev.contains(&Event::Cost { usd: 0.01 }));
        let text: String = ev.iter().filter_map(|e| if let Event::Text { text } = e { Some(text.as_str()) } else { None }).collect();
        assert_eq!(text, "Looking.One file.", "partial deltas only, the full assistant text is not repeated");
    }

    /// Catches: Claude Code's API retries falling into the generic `system` arm and vanishing, so
    /// a throttled turn looks frozen with no reason given.
    #[test]
    fn a_claude_api_retry_is_a_wait_not_silence() {
        let (mut got, mut fail, mut ev) = (false, None, vec![]);
        let line = r#"{"type":"system","subtype":"api_retry","attempt":2,"max_retries":10,"retry_delay_ms":3500,"error_status":529,"error":"overloaded_error"}"#;
        claude_line(line, &mut got, &mut fail, &mut |e| ev.push(e));
        match ev.as_slice() {
            [Event::Wait { text }] => assert!(text.contains("2 of 10") && text.contains("4s"), "{text}"),
            other => panic!("expected one Wait, got {other:?}"),
        }
        assert!(fail.is_none(), "a retry is not a failure");
    }

    #[test]
    fn opencode_gets_the_backspace_server_as_inline_config() {
        let mcp = json!({"mcpServers": {"backspace": {"command": "/bin/backspace", "args": ["mcp"], "env": {"BACKSPACE_HANDS": "{}"}}, "x": {"url": "https://x.test/mcp"}}});
        let c = opencode_config(&mcp).unwrap();
        assert_eq!(c["mcp"]["backspace"]["type"], "local");
        assert_eq!(c["mcp"]["backspace"]["command"], json!(["/bin/backspace", "mcp"]));
        assert_eq!(c["mcp"]["backspace"]["environment"]["BACKSPACE_HANDS"], "{}");
        assert_eq!(c["mcp"]["x"]["type"], "remote");
        assert!(opencode_config(&json!({"mcpServers": {}})).is_none());
    }

    #[test]
    fn claude_thinking_deltas_are_kept_apart_from_the_answer() {
        let lines = [
            r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"The user wants "}}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"a digest."}}}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"Done."}}}"#,
        ];
        let (mut got, mut fail, mut ev) = (false, None, vec![]);
        for l in lines {
            claude_line(l, &mut got, &mut fail, &mut |e| ev.push(e));
        }
        let think: String = ev.iter().filter_map(|e| if let Event::Thinking { text } = e { Some(text.as_str()) } else { None }).collect();
        assert_eq!(think, "The user wants a digest.");
        assert!(ev.contains(&Event::Text { text: "Done.".into() }));
    }

    #[test]
    fn codex_stream() {
        let lines = [
            r#"{"type":"thread.started","thread_id":"th1"}"#,
            r#"{"type":"item.started","item":{"id":"i1","type":"command_execution","command":"cargo test"}}"#,
            r#"{"type":"item.completed","item":{"id":"i1","type":"command_execution","command":"cargo test","aggregated_output":"ok","exit_code":0,"status":"completed"}}"#,
            r#"{"type":"item.completed","item":{"id":"i2","type":"agent_message","text":"Tests pass."}}"#,
            r#"{"type":"turn.completed","usage":{"input_tokens":100,"output_tokens":20}}"#,
        ];
        let ev = collect(&lines, |l, out| codex_line(l, &mut None, &mut |e| out.push(e)));
        assert_eq!(ev[0], Event::Session { id: "th1".into() });
        assert_eq!(ev[1], Event::ToolStart { id: "i1".into(), name: "command_execution".into(), input: "cargo test".into() });
        assert_eq!(ev[2], Event::ToolEnd { id: "i1".into(), output: "ok".into(), error: false });
        assert_eq!(ev[4], Event::Text { text: "Tests pass.".into() });
        assert_eq!(ev[5], Event::Usage { input: 100, output: 20 });
    }

    // What a CLI would be started with. Nothing is run: these show what is passed, not how the real
    // CLI reads it.
    fn args_of(req: &Request, provider: &str) -> Vec<String> {
        let (cmd, _) = build_cli(req, provider, &PathBuf::from("/bin/true")).unwrap();
        cmd.as_std().get_args().map(|a| a.to_string_lossy().into_owned()).collect()
    }

    fn cli_request(provider: &str, model: Option<&str>, session: Option<&str>) -> Request {
        let mut r = Request::new(Target::Cli { provider: provider.into(), bin: "/bin/true".into() }, vec![Turn::user("hi")]);
        r.edit = true;
        r.model = model.map(String::from);
        r.session = session.map(String::from);
        r
    }

    fn pairs(args: &[String], flag: &str) -> Vec<String> {
        args.windows(2).filter(|w| w[0] == flag).map(|w| w[1].clone()).collect()
    }

    /// M6: a CLI executor is started inside the sandbox: the sandbox's command
    /// line comes first and the CLI, with all its own arguments, after it.
    #[test]
    fn a_wrapped_cli_runs_inside_the_sandbox_command() {
        let mut r = cli_request("claude", Some("pin-1"), None);
        r.wrap = vec!["/usr/bin/bwrap".into(), "--ro-bind".into(), "/".into(), "/".into(), "--".into()];
        let (cmd, _) = build_cli(&r, "claude", &PathBuf::from("/opt/claude")).unwrap();
        assert_eq!(cmd.as_std().get_program().to_string_lossy(), "/usr/bin/bwrap");
        let args: Vec<String> = cmd.as_std().get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        assert_eq!(&args[..5], ["--ro-bind", "/", "/", "--", "/opt/claude"], "{args:?}");
        assert_eq!(pairs(&args, "--model"), ["pin-1"], "the CLI keeps its own arguments: {args:?}");
        let plain = cli_request("claude", Some("pin-1"), None);
        let (cmd, _) = build_cli(&plain, "claude", &PathBuf::from("/opt/claude")).unwrap();
        assert_eq!(cmd.as_std().get_program().to_string_lossy(), "/opt/claude", "unwrapped by default");
    }

    #[test]
    fn codex_is_given_its_model_by_the_long_flag() {
        // `--model` is the documented spelling; `-m` is the same clap argument (codex-rs shared_options.rs)
        // but is not what the documentation names, so the approved model is passed the documented way.
        let args = args_of(&cli_request("codex", Some("codex-pin-1"), None), "codex");
        assert_eq!(pairs(&args, "--model"), ["codex-pin-1"], "{args:?}");
        assert!(!args.iter().any(|a| a == "-m"), "{args:?}");
    }

    #[test]
    fn a_resumed_codex_turn_names_the_model_ahead_of_the_subcommand() {
        let args = args_of(&cli_request("codex", Some("codex-pin-1"), Some("sess-1")), "codex");
        let model = args.iter().position(|a| a == "--model").unwrap_or(usize::MAX);
        let resume = args.iter().position(|a| a == "resume").expect("a resume");
        assert!(model < resume, "the model is an exec option, set before `resume`: {args:?}");
        assert_eq!(&args[resume..], ["resume", "sess-1", "-"], "{args:?}");
    }

    #[test]
    fn codex_names_its_model_once_and_config_overrides_never_name_one() {
        let mut r = cli_request("codex", Some("codex-pin-1"), None);
        r.effort = Some("high".into());
        r.mcp = Some(json!({"mcpServers": {"backspace": {"command": "x", "args": ["mcp"], "env": {"A": "b"}}}}));
        let args = args_of(&r, "codex");
        assert_eq!(pairs(&args, "--model").len() + pairs(&args, "-m").len(), 1, "{args:?}");
        let keys: Vec<String> = pairs(&args, "-c").iter().map(|kv| kv.split('=').next().unwrap_or("").to_string()).collect();
        assert!(!keys.iter().any(|k| k == "model" || k == "model_provider" || k == "profile"), "{keys:?}");
        assert!(keys.iter().all(|k| k == "model_reasoning_effort" || k.starts_with("mcp_servers.")), "{keys:?}");
        assert!(!args.iter().any(|a| a == "-p" || a == "--profile" || a == "--oss"), "{args:?}");
    }

    #[test]
    fn claude_code_is_given_its_model_by_the_long_flag_and_no_model_means_no_flag() {
        let args = args_of(&cli_request("claude", Some("claude-pin-1"), None), "claude");
        assert_eq!(pairs(&args, "--model"), ["claude-pin-1"], "{args:?}");
        for p in ["claude", "codex"] {
            let args = args_of(&cli_request(p, None, None), p);
            assert!(!args.iter().any(|a| a == "--model" || a == "-m"), "{p}: {args:?}");
        }
    }

    #[test]
    fn gemini_runs_headless_with_stream_json_and_its_lines_become_events() {
        let mut r = cli_request("gemini", Some("gemini-pin-1"), None);
        r.edit = true;
        let args = args_of(&r, "gemini");
        assert_eq!(pairs(&args, "--output-format"), ["stream-json"], "{args:?}");
        assert_eq!(pairs(&args, "-m"), ["gemini-pin-1"], "{args:?}");
        assert_eq!(pairs(&args, "--approval-mode"), ["auto_edit"], "an editing run may edit, nothing more: {args:?}");
        assert_eq!(pairs(&args, "-p").len(), 1, "{args:?}");
        r.permission = Some("full".into());
        assert!(args_of(&r, "gemini").iter().any(|a| a == "--yolo"));

        let mut got = Vec::new();
        let mut fail = None;
        for l in [
            r#"{"type":"init","session_id":"s1","model":"gemini-x"}"#,
            r#"{"type":"message","role":"user","content":"hi"}"#,
            r#"{"type":"message","role":"assistant","content":"Hel","delta":true}"#,
            r#"{"type":"tool_use","tool_name":"read_file","tool_id":"t1","parameters":{"path":"a"}}"#,
            r#"{"type":"tool_result","tool_id":"t1","status":"success","output":"ok"}"#,
            r#"{"type":"message","role":"assistant","content":"lo","delta":true}"#,
            r#"{"type":"result","status":"success","stats":{"input_tokens":5,"output_tokens":2}}"#,
        ] {
            gemini_line(l, &mut fail, &mut |e| got.push(e));
        }
        assert!(fail.is_none());
        let text: String = got.iter().filter_map(|e| if let Event::Text { text } = e { Some(text.as_str()) } else { None }).collect();
        assert_eq!(text, "Hello", "the user's own line is not echoed back");
        assert!(got.iter().any(|e| matches!(e, Event::Session { id } if id == "s1")));
        assert!(got.iter().any(|e| matches!(e, Event::ToolEnd { id, error: false, .. } if id == "t1")));
        assert!(got.iter().any(|e| matches!(e, Event::Usage { input: 5, output: 2 })));
        gemini_line(r#"{"type":"result","status":"error","error":{"message":"quota"}}"#, &mut fail, &mut |_| {});
        assert_eq!(fail.as_deref(), Some("quota"));
    }

    #[test]
    fn a_variable_listed_for_removal_is_not_given_to_the_cli() {
        let mut r = cli_request("claude", None, None);
        r.env = vec![("KEEP".into(), "1".into()), ("DROP".into(), "2".into())];
        r.env_remove = vec!["DROP".into(), "FROM_THE_PROCESS".into()];
        let (cmd, _) = build_cli(&r, "claude", &PathBuf::from("/bin/true")).unwrap();
        let envs: std::collections::HashMap<_, _> = cmd.as_std().get_envs().map(|(k, v)| (k.to_string_lossy().into_owned(), v.map(|v| v.to_string_lossy().into_owned()))).collect();
        assert_eq!(envs.get("KEEP"), Some(&Some("1".to_string())));
        assert_eq!(envs.get("DROP"), Some(&None), "removed even though `env` set it");
        assert_eq!(envs.get("FROM_THE_PROCESS"), Some(&None), "and one the process has is cleared for the child");
    }

    #[test]
    fn transcripts_and_base64() {
        let h = vec![Turn::user("hi"), Turn { user: false, text: "hello".into(), who: Some("codex".into()), files: vec![] }, Turn::user("again")];
        let t = transcript(&h);
        assert!(t.contains("User: hi") && t.contains("Assistant (codex): hello") && t.ends_with("again"));
        assert_eq!(b64(b"Man"), "TWFu");
        assert_eq!(b64(b"Ma"), "TWE=");
        assert_eq!(plain("\u{1b}[31mred\u{1b}[0m\r"), "red");
    }
}
