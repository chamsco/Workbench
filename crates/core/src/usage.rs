//! Usage stats from other tools' session logs (docs/ROADMAP-OBSERVABILITY.md).
//!
//! Read-only readers for Claude Code (`~/.claude/projects/**/*.jsonl`) and
//! Codex (`~/.codex/sessions/**/*.jsonl`) that fold each log into one
//! [`Session`] and the whole window into a [`Summary`]. Only counts, timings
//! and tool names are kept: never prompts, tool input or tool output.
//! What a log doesn't record stays `None` and is shown as "not logged".
//! `tool_usage_summary` folds the same readers into per-tool counts for the
//! last 24 hours and 7 days; what no log holds (limits, resets, cost) is
//! never estimated: docs/cauldron/USAGE-DATA.md.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

const DAY_MS: u64 = 86_400_000;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Tokens {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
}

impl Tokens {
    pub fn total(&self) -> u64 {
        self.input + self.output + self.cache_read + self.cache_write
    }
    pub fn add(&mut self, o: &Tokens) {
        self.input += o.input;
        self.output += o.output;
        self.cache_read += o.cache_read;
        self.cache_write += o.cache_write;
    }
}

/// What tokens cost in dollars at the maker's API prices (an estimate: a subscription bills none
/// of it). `other` is a cost a tool logged whole, not split by kind of token.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
pub struct Cost {
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    pub cache_write: f64,
    pub other: f64,
    /// What reading from the cache saved against sending the same tokens as new input.
    pub saved: f64,
}

impl Cost {
    pub fn total(&self) -> f64 {
        self.input + self.output + self.cache_read + self.cache_write + self.other
    }
    pub fn add(&mut self, o: &Cost) {
        self.input += o.input;
        self.output += o.output;
        self.cache_read += o.cache_read;
        self.cache_write += o.cache_write;
        self.other += o.other;
        self.saved += o.saved;
    }
}

/// Dollars per million tokens: input, output, cache read, cache write. Copied from models.dev
/// (MIT) on 27 Dec 2026; a model it does not have has no cost, never a guessed one.
fn price(model: &str) -> Option<[f64; 4]> {
    static P: std::sync::OnceLock<HashMap<String, [f64; 4]>> = std::sync::OnceLock::new();
    let p = P.get_or_init(|| serde_json::from_str(include_str!("prices.json")).unwrap_or_default());
    let m = model.split('[').next().unwrap_or(model).trim();
    p.get(m).copied().or_else(|| {
        // A dated release ("claude-opus-5-6-20261221") costs what its name does.
        let (name, date) = m.rsplit_once('-')?;
        (date.len() == 8 && date.bytes().all(|b| b.is_ascii_digit())).then(|| p.get(name).copied())?
    })
}

/// `long` of the cache writes are kept an hour, which costs twice the input price.
fn cost_of(model: &str, t: &Tokens, long: u64) -> Option<Cost> {
    let [input, output, read, write] = price(model)?;
    let m = |n: u64, p: f64| n as f64 * p / 1e6;
    let long = long.min(t.cache_write);
    Some(Cost {
        input: m(t.input, input),
        output: m(t.output, output),
        cache_read: m(t.cache_read, read),
        cache_write: m(t.cache_write - long, write) + m(long, input * 2.0),
        other: 0.0,
        saved: m(t.cache_read, input - read),
    })
}

/// A session's tokens in one hour on one model.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Slice {
    /// Unix ms divided by an hour.
    pub hour: u64,
    pub model: String,
    pub tokens: Tokens,
    /// `None` when some of it ran on a model with no known price.
    pub cost: Option<Cost>,
}

/// One finished tool call, for the waterfall (name and timing only).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Call {
    pub name: String,
    /// Unix ms.
    pub start: u64,
    pub dur_s: f64,
    pub ok: bool,
}

const MAX_CALLS: usize = 400;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Session {
    /// First 8 characters of the log's session id.
    pub id: String,
    /// "claude-code" or "codex".
    pub tool: String,
    /// Last folder of the working directory.
    pub project: String,
    pub subagent: bool,
    pub start: u64,
    pub end: u64,
    /// Typed or sent by a person or app (not tool results, notifications, meta).
    pub prompts: u32,
    pub tool_calls: u32,
    pub errors: u32,
    pub tokens: Tokens,
    /// Tokens per model; synthetic messages are left out.
    pub models: BTreeMap<String, Tokens>,
    pub calls_by_tool: BTreeMap<String, u32>,
    pub failed_by_tool: BTreeMap<String, u32>,
    /// The first calls of the session, oldest first, for the waterfall.
    pub calls: Vec<Call>,
    /// Seconds from tool call to tool result, per tool.
    pub latency_s: BTreeMap<String, Vec<f64>>,
    /// Model-call errors such as `usage_limit_reached` (not tool errors).
    pub api_errors: BTreeMap<String, u32>,
    /// Prompts and tool calls per hour: unix ms divided by an hour, for the activity tracker.
    #[serde(default)]
    pub hours: BTreeMap<u64, u32>,
    /// The same tokens as `models`, by hour, with what they cost.
    #[serde(default)]
    pub slices: Vec<Slice>,
    /// The plan's windows as this session's log reported them (Codex writes them, Claude does not).
    #[serde(default)]
    pub limits: Vec<crate::limits::Reading>,
}

impl Session {
    /// Counts one prompt or tool call at `t_ms`.
    pub fn bump(&mut self, t_ms: u64) {
        *self.hours.entry(t_ms / 3_600_000).or_default() += 1;
    }

    fn spend(&mut self, t_ms: u64, model: &str, t: &Tokens, cost: Option<Cost>) {
        self.tokens.add(t);
        self.models.entry(model.to_string()).or_default().add(t);
        let hour = t_ms / 3_600_000;
        match self.slices.iter_mut().rev().find(|s| s.hour == hour && s.model == model) {
            Some(s) => {
                s.tokens.add(t);
                s.cost = s.cost.zip(cost).map(|(mut a, b)| {
                    a.add(&b);
                    a
                });
            }
            None => self.slices.push(Slice { hour, model: model.to_string(), tokens: t.clone(), cost }),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Summary {
    pub since: u64,
    pub until: u64,
    pub sessions: Vec<Session>,
    pub tool_calls: u32,
    pub errors: u32,
    pub prompts: u32,
    pub tokens: Tokens,
    /// `None` when no call finished (shown as "not logged").
    pub p95_latency_s: Option<f64>,
}

/// Unix ms from `2026-10-25T00:38:55.123Z` (UTC, optional fraction).
pub fn parse_ms(s: &str) -> Option<u64> {
    let b = s.as_bytes();
    if b.len() < 19 || b[4] != b'-' || b[10] != b'T' {
        return None;
    }
    let n = |a: usize, z: usize| s.get(a..z)?.parse::<i64>().ok();
    let (y, m, d) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    let (h, mi, sec) = (n(11, 13)?, n(14, 16)?, n(17, 19)?);
    let frac = s.get(19..).and_then(|r| r.strip_prefix('.')).map_or(0, |r| {
        let digits: String = r.chars().take_while(|c| c.is_ascii_digit()).take(3).collect();
        format!("{digits:0<3}").parse::<i64>().unwrap_or(0)
    });
    // Days since 1970-01-01 (civil-from-days inverse).
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let ms = ((days * 24 + h) * 60 + mi) * 60 + sec;
    u64::try_from(ms * 1000 + frac).ok()
}

/// A log's lines, one at a time: a month of them would not fit in memory at once.
fn jsonl(path: &Path) -> impl Iterator<Item = Value> {
    use std::io::BufRead;
    std::fs::File::open(path).ok().into_iter().flat_map(|f| std::io::BufReader::new(f).split(b'\n').map_while(|l| l.ok())).filter_map(|l| serde_json::from_slice(&l).ok())
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else if p.extension().is_some_and(|x| x == "jsonl") {
            out.push(p);
        }
    }
}

fn project_of(cwd: &str) -> String {
    cwd.rsplit(['/', '\\']).find(|s| !s.is_empty()).unwrap_or("").to_string()
}

fn short(id: &str) -> String {
    id.chars().take(8).collect()
}

/// Ids already counted, shared across files: resumed and compacted sessions
/// and subagent files re-copy history.
#[derive(Default)]
pub struct Seen {
    messages: HashSet<String>,
    calls: HashSet<String>,
}

/// One Claude Code log. Streamed content blocks share a `message.id`, so
/// tokens are counted once per id; a call counts once per `tool_use.id`.
pub fn read_claude(path: &Path, since: u64, seen: &mut Seen) -> Option<Session> {
    let subagent = path.components().any(|c| c.as_os_str() == "subagents");
    let stem = path.file_stem()?.to_string_lossy().replace("agent-", "");
    let mut s = Session { id: short(&stem), tool: "claude-code".into(), subagent, ..Default::default() };
    let mut pending: HashMap<String, (String, u64)> = HashMap::new();
    for o in jsonl(path) {
        let Some(t) = o["timestamp"].as_str().and_then(parse_ms) else { continue };
        if t < since {
            continue;
        }
        if s.start == 0 || t < s.start {
            s.start = t;
        }
        s.end = s.end.max(t);
        if s.project.is_empty() {
            s.project = o["cwd"].as_str().map(project_of).unwrap_or_default();
        }
        match o["type"].as_str() {
            Some("assistant") => {
                let m = &o["message"];
                if let Some(e) = o["apiError"].as_str() {
                    *s.api_errors.entry(e.chars().take(40).collect()).or_default() += 1;
                }
                let model = m["model"].as_str().unwrap_or("");
                if model.is_empty() || model == "<synthetic>" {
                    continue;
                }
                if let Some(id) = m["id"].as_str() {
                    if seen.messages.insert(id.to_string()) {
                        let u = &m["usage"];
                        let g = |k: &str| u[k].as_u64().unwrap_or(0);
                        let tk = Tokens {
                            input: g("input_tokens"),
                            output: g("output_tokens"),
                            cache_read: g("cache_read_input_tokens"),
                            cache_write: g("cache_creation_input_tokens"),
                        };
                        let long = u["cache_creation"]["ephemeral_1h_input_tokens"].as_u64().unwrap_or(0);
                        s.spend(t, model, &tk, cost_of(model, &tk, long));
                    }
                }
                for b in m["content"].as_array().into_iter().flatten() {
                    let ty = b["type"].as_str().unwrap_or("");
                    if let (Some(id), true) = (b["tool_use_id"].as_str(), ty.ends_with("_result")) {
                        // Server-side tools (advisor, web search) answer in the assistant turn.
                        finish(&mut s, &mut pending, id, t, b["content"]["type"].as_str().is_some_and(|x| x.contains("error")));
                    } else if ty == "tool_use" || ty == "server_tool_use" {
                        let Some(id) = b["id"].as_str() else { continue };
                        if seen.calls.insert(id.to_string()) {
                            let name = b["name"].as_str().unwrap_or("unknown").to_string();
                            s.tool_calls += 1;
                            s.bump(t);
                            *s.calls_by_tool.entry(name.clone()).or_default() += 1;
                            pending.insert(id.to_string(), (name, t));
                        }
                    }
                }
            }
            Some("user") => {
                let c = &o["message"]["content"];
                let mut has_result = false;
                for b in c.as_array().into_iter().flatten() {
                    if b["type"] == "tool_result" {
                        has_result = true;
                        if let Some(id) = b["tool_use_id"].as_str() {
                            finish(&mut s, &mut pending, id, t, b["is_error"] == true);
                        }
                    }
                }
                let typed = match c {
                    Value::String(x) => !x.trim().is_empty(),
                    Value::Array(a) => a.iter().any(|b| b["type"] == "text"),
                    _ => false,
                };
                let skip = has_result
                    || o["isMeta"] == true
                    || o["isCompactSummary"] == true
                    || o["isSidechain"] == true
                    || o["turnOrigin"] == "task_notification";
                if typed && !skip {
                    s.prompts += 1;
                    s.bump(t);
                }
            }
            _ => {}
        }
    }
    (s.start != 0).then_some(s)
}

fn finish(s: &mut Session, pending: &mut HashMap<String, (String, u64)>, id: &str, t: u64, failed: bool) {
    let Some((name, t0)) = pending.remove(id) else { return };
    record(s, name, t0, t.saturating_sub(t0), !failed);
}

fn record(s: &mut Session, name: String, start: u64, dur_ms: u64, ok: bool) {
    if !ok {
        s.errors += 1;
        *s.failed_by_tool.entry(name.clone()).or_default() += 1;
    }
    if s.calls.len() < MAX_CALLS {
        s.calls.push(Call { name: name.clone(), start, dur_s: dur_ms as f64 / 1000.0, ok });
    }
    s.latency_s.entry(name).or_default().push(dur_ms as f64 / 1000.0);
}

/// One Codex rollout. Tokens come from per-response `token_usage_record`s;
/// the `thread_token_usage` field is cumulative and is never summed.
pub fn read_codex(path: &Path, since: u64) -> Option<Session> {
    let stem = path.file_stem()?.to_string_lossy().to_string();
    let mut s = Session { id: short(&stem), tool: "codex".into(), ..Default::default() };
    let mut model = String::from("unknown");
    let mut recorded = false;
    let (mut counted, mut last_total) = (Vec::new(), Value::Null);
    let mut pending: HashMap<String, (String, u64)> = HashMap::new();
    for o in jsonl(path) {
        let p = &o["payload"];
        if o["type"] == "session_meta" {
            if let Some(c) = p["cwd"].as_str() {
                s.project = project_of(c);
            }
            if let Some(i) = p["id"].as_str() {
                s.id = short(i);
            }
        }
        let Some(t) = o["timestamp"].as_str().and_then(parse_ms) else { continue };
        if t < since {
            continue;
        }
        if s.start == 0 || t < s.start {
            s.start = t;
        }
        s.end = s.end.max(t);
        let pty = p["type"].as_str().unwrap_or("");
        match (o["type"].as_str().unwrap_or(""), pty) {
            ("turn_context", _) => {
                if let Some(m) = p["model"].as_str() {
                    model = m.to_string();
                }
            }
            ("token_usage_record", _) => {
                let u = &p["usage"];
                let g = |k: &str| u[k].as_u64().unwrap_or(0);
                let cached = g("cached_input_tokens");
                let tk = Tokens {
                    input: g("input_tokens").saturating_sub(cached),
                    output: g("output_tokens"),
                    cache_read: cached,
                    cache_write: g("cache_write_input_tokens"),
                };
                recorded = true;
                let m = p["model"].as_str().unwrap_or(&model).to_string();
                s.spend(t, &m, &tk, cost_of(&m, &tk, 0));
            }
            ("event_msg", "token_count") => {
                // Older rollouts have only this. It repeats when just the limits moved, with the
                // running total unchanged.
                let (u, total) = (&p["info"]["last_token_usage"], &p["info"]["total_token_usage"]["total_tokens"]);
                if u.is_object() && *total != last_total {
                    last_total = total.clone();
                    let g = |k: &str| u[k].as_u64().unwrap_or(0);
                    let cached = g("cached_input_tokens");
                    counted.push((t, model.clone(), Tokens { input: g("input_tokens").saturating_sub(cached), output: g("output_tokens"), cache_read: cached, cache_write: 0 }));
                }
                s.limits.extend(crate::limits::from_codex(t, &p["rate_limits"]));
            }
            ("response_item", "message") if p["role"] == "user" => {
                let text: String = p["content"].as_array().into_iter().flatten().filter_map(|c| c["text"].as_str()).collect();
                // Developer/system context starts with a tag; a prompt doesn't.
                if !text.trim().is_empty() && !text.trim_start().starts_with('<') {
                    s.prompts += 1;
                    s.bump(t);
                }
            }
            ("response_item", "function_call" | "custom_tool_call" | "local_shell_call") => {
                let id = p["call_id"].as_str().or(p["id"].as_str()).unwrap_or("").to_string();
                let name = p["name"].as_str().unwrap_or(pty).to_string();
                s.tool_calls += 1;
                s.bump(t);
                *s.calls_by_tool.entry(name.clone()).or_default() += 1;
                pending.insert(id, (name, t));
            }
            ("response_item", "function_call_output" | "custom_tool_call_output") => {
                if let Some(id) = p["call_id"].as_str() {
                    let out = p["output"].to_string();
                    let failed = out.contains("\"success\":false") || out.contains("\"exit_code\":1");
                    finish(&mut s, &mut pending, id, t, failed);
                }
            }
            _ => {}
        }
    }
    if !recorded {
        for (t, m, tk) in counted {
            s.spend(t, &m, &tk, cost_of(&m, &tk, 0));
        }
    }
    (s.start != 0).then_some(s)
}

/// OpenCode keeps sessions in SQLite (`message` and `part` rows of JSON). Opened
/// read-only, and only the session, message and part tables are queried; the
/// credential tables in the same file are never touched.
pub fn read_opencode(db: &Path, since: u64) -> Vec<Session> {
    let Ok(c) = rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY) else { return vec![] };
    let mut by: BTreeMap<String, Session> = BTreeMap::new();
    let mut dirs: HashMap<String, (String, bool)> = HashMap::new();
    if let Ok(mut q) = c.prepare("SELECT id, directory, parent_id FROM session") {
        let rows = q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, Option<String>>(2)?)));
        for (id, dir, parent) in rows.into_iter().flatten().flatten() {
            dirs.insert(id, (project_of(&dir.unwrap_or_default()), parent.is_some()));
        }
    }
    let sess = |id: &str, t: u64, by: &mut BTreeMap<String, Session>| {
        let (project, subagent) = dirs.get(id).cloned().unwrap_or_default();
        let s = by.entry(id.to_string()).or_insert_with(|| Session { id: short(id.trim_start_matches("ses_")), tool: "opencode".into(), project, subagent, ..Default::default() });
        if s.start == 0 || t < s.start {
            s.start = t;
        }
        s.end = s.end.max(t);
        id.to_string()
    };
    if let Ok(mut q) = c.prepare("SELECT session_id, time_created, data FROM message WHERE time_created >= ?1") {
        let rows = q.query_map([since as i64], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?)));
        for (sid, t, data) in rows.into_iter().flatten().flatten() {
            let Ok(o) = serde_json::from_str::<Value>(&data) else { continue };
            let key = sess(&sid, t as u64, &mut by);
            let s = by.get_mut(&key).unwrap();
            if o["role"] == "user" {
                s.prompts += 1;
                s.bump(t as u64);
            } else if o["role"] == "assistant" {
                let k = &o["tokens"];
                let g = |v: &Value| v.as_u64().unwrap_or(0);
                let tk = Tokens { input: g(&k["input"]), output: g(&k["output"]) + g(&k["reasoning"]), cache_read: g(&k["cache"]["read"]), cache_write: g(&k["cache"]["write"]) };
                // OpenCode logs what each reply cost.
                let cost = o["cost"].as_f64().map(|c| Cost { other: c, ..Default::default() });
                s.spend(t as u64, o["modelID"].as_str().unwrap_or("unknown"), &tk, cost);
            }
        }
    }
    if let Ok(mut q) = c.prepare("SELECT session_id, time_created, data FROM part WHERE time_created >= ?1 AND data LIKE '%\"type\":\"tool\"%'") {
        let rows = q.query_map([since as i64], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?)));
        for (sid, t, data) in rows.into_iter().flatten().flatten() {
            let Ok(o) = serde_json::from_str::<Value>(&data) else { continue };
            if o["type"] != "tool" {
                continue;
            }
            let key = sess(&sid, t as u64, &mut by);
            let s = by.get_mut(&key).unwrap();
            let name = o["tool"].as_str().unwrap_or("unknown").to_string();
            s.tool_calls += 1;
            s.bump(t as u64);
            *s.calls_by_tool.entry(name.clone()).or_default() += 1;
            let failed = o["state"]["status"] == "error";
            match (o["state"]["time"]["start"].as_u64(), o["state"]["time"]["end"].as_u64()) {
                (Some(a), Some(b)) => record(s, name, a, b.saturating_sub(a), !failed),
                _ if failed => {
                    s.errors += 1;
                    *s.failed_by_tool.entry(name).or_default() += 1;
                }
                _ => {}
            }
        }
    }
    by.into_values().collect()
}

/// Reads every log under `home` modified inside the window.
/// `exclude` drops sessions whose id starts with it (a session that is still running).
pub fn summarize(home: &Path, now_ms: u64, days: u32, exclude: &str, skip: &[String]) -> Summary {
    scan(home, &[], now_ms, days, exclude, skip)
}

/// The same, with the logs of the logins added in Cauldron, which each keep a profile folder.
pub fn scan(home: &Path, accounts: &[crate::accounts::Account], now_ms: u64, days: u32, exclude: &str, skip: &[String]) -> Summary {
    let since = now_ms.saturating_sub(days as u64 * DAY_MS);
    let fresh = |p: &PathBuf| {
        std::fs::metadata(p).and_then(|m| m.modified()).ok().is_some_and(|m| {
            let ms = m.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
            ms + DAY_MS >= since
        })
    };
    let own = |provider: &str| accounts.iter().filter(|a| a.provider.eq_ignore_ascii_case(provider)).filter_map(|a| Some((a.id.clone(), PathBuf::from(a.profile_dir.as_deref().filter(|d| !d.trim().is_empty())?)))).collect::<Vec<_>>();
    let logs = |dir: PathBuf| {
        let mut files = Vec::new();
        walk(&dir, &mut files);
        files.sort();
        files.retain(&fresh);
        files
    };
    let mut seen = Seen::default();
    let mut sessions = Vec::new();
    for dir in std::iter::once(home.join(".claude")).chain(own("claude").into_iter().map(|a| a.1)) {
        sessions.extend(logs(dir.join("projects")).iter().filter_map(|p| read_claude(p, since, &mut seen)));
    }
    for (login, dir) in std::iter::once((String::new(), home.join(".codex"))).chain(own("codex")) {
        sessions.extend(logs(dir.join("sessions")).iter().filter_map(|p| read_codex(p, since)).map(|mut s| {
            s.limits.iter_mut().for_each(|r| r.login = login.clone());
            s
        }));
    }
    for db in std::iter::once(home.join(".local/share")).chain(own("opencode").into_iter().map(|a| a.1)) {
        sessions.extend(read_opencode(&db.join("opencode/opencode.db"), since));
    }
    sessions.retain(|s| !skip.contains(&s.tool));
    if !exclude.is_empty() {
        sessions.retain(|s| !s.id.starts_with(exclude));
    }
    sessions.sort_by_key(|s| std::cmp::Reverse(s.tokens.total()));
    let mut sum = Summary { since, until: now_ms, ..Default::default() };
    let mut lat: Vec<f64> = Vec::new();
    for s in &sessions {
        sum.tool_calls += s.tool_calls;
        sum.errors += s.errors;
        sum.prompts += s.prompts;
        sum.tokens.add(&s.tokens);
        lat.extend(s.latency_s.values().flatten());
    }
    lat.sort_by(|a, b| a.total_cmp(b));
    sum.p95_latency_s = (!lat.is_empty()).then(|| lat[((lat.len() - 1) as f64 * 0.95) as usize]);
    sum.sessions = sessions;
    sum
}

/// Suggested CLAUDE.md / AGENTS.md lines, from what the window shows. Each line
/// carries the numbers behind it so the owner can judge it; nothing is written.
pub fn propose(sum: &Summary) -> Vec<String> {
    let mut out = Vec::new();
    let mut failed: BTreeMap<&str, u32> = BTreeMap::new();
    let mut calls: BTreeMap<&str, u32> = BTreeMap::new();
    for s in &sum.sessions {
        for (k, v) in &s.failed_by_tool {
            *failed.entry(k).or_default() += v;
        }
        for (k, v) in &s.calls_by_tool {
            *calls.entry(k).or_default() += v;
        }
    }
    let mut worst: Vec<_> = failed.iter().filter(|(k, v)| **v >= 3 && calls[*k] > 0).collect();
    worst.sort_by_key(|(_, v)| std::cmp::Reverse(**v));
    for (k, v) in worst.into_iter().take(3) {
        out.push(format!("- `{k}` failed {v} of {} calls. Check its input before calling and prefer a smaller step.", calls[k]));
    }
    let long = sum.sessions.iter().filter(|s| !s.subagent && s.tool_calls >= 150).count();
    let limits: u32 = sum.sessions.iter().flat_map(|s| s.api_errors.values()).sum();
    if long > 0 || limits > 0 {
        out.push(format!("- After ~150 tool calls or a usage-limit stop, write a handoff file and continue in a fresh session ({long} long session{}, {limits} limit stop{} this window).", if long == 1 { "" } else { "s" }, if limits == 1 { "" } else { "s" }));
    }
    let total = sum.tokens.total().max(1);
    let sub: u64 = sum.sessions.iter().filter(|s| s.subagent).map(|s| s.tokens.total()).sum();
    if sub * 5 >= total {
        out.push(format!("- Subagents used {}% of tokens. Give each a narrow brief and ask for a short summary back.", sub * 100 / total));
    }
    if sum.tokens.cache_read * 10 >= total * 9 {
        out.push(format!("- {}% of tokens are cache re-reads: each turn re-sends the whole context, so shorter sessions cost less.", sum.tokens.cache_read * 100 / total));
    }
    if out.is_empty() {
        out.push("- Nothing in this window stands out. No change proposed.".into());
    }
    out
}

/// A tool whose logs live on this device, and whether Backspace can read them yet.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Source {
    pub id: &'static str,
    pub name: &'static str,
    /// Its data folder exists on this device.
    pub found: bool,
    /// A reader exists (otherwise it's listed so you can see what's missing).
    pub supported: bool,
    pub note: &'static str,
}

/// Every agent tool Backspace knows a log location for.
pub fn sources(home: &Path) -> Vec<Source> {
    let has = |rel: &str| home.join(rel).exists();
    vec![
        Source { id: "claude-code", name: "Claude Code", found: has(".claude/projects"), supported: true, note: "JSONL sessions" },
        Source { id: "codex", name: "Codex", found: has(".codex/sessions"), supported: true, note: "JSONL rollouts" },
        Source { id: "opencode", name: "OpenCode", found: has(".local/share/opencode/opencode.db"), supported: true, note: "SQLite database, opened read-only" },
        Source { id: "cursor", name: "Cursor", found: has(".cursor/ai-tracking"), supported: false, note: "SQLite tracking data; needs a SQLite reader" },
        Source { id: "gemini", name: "Gemini CLI", found: has(".gemini/tmp"), supported: false, note: "chat JSON; reader not written yet" },
    ]
}

/// What one tool's own logs record over a window: counts and tokens, nothing
/// a log does not hold. There is no limit, percentage, reset time or cost here
/// because no local log carries one (docs/cauldron/USAGE-DATA.md).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct ToolWindow {
    /// Sessions with a record in the window; a subagent's file is not a session of its own.
    pub sessions: u32,
    pub prompts: u32,
    pub tool_calls: u32,
    /// Subagents' tokens included: they spend the same quota.
    pub tokens: Tokens,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ToolUsage {
    /// "claude-code", "codex" or "opencode".
    pub tool: String,
    /// The last 24 hours up to `as_of` (a rolling window, not the calendar day).
    pub today: ToolWindow,
    /// The last 7 days up to `as_of`.
    pub week: ToolWindow,
    /// The folder or database the numbers were read from.
    pub source_path: String,
    /// Unix ms the windows end at (the `now_ms` given).
    pub as_of: u64,
}

/// Prompts plus tool calls per hour for the last `days` days across every tool, oldest hour
/// first; `days * 24` entries ending at the hour of `now_ms`. Reads the logs; call it off the UI thread.
pub fn activity(home: &Path, now_ms: u64, days: u32) -> Vec<u32> {
    let sum = summarize(home, now_ms, days, "", &[]);
    let end = now_ms / 3_600_000;
    let n = days as u64 * 24;
    let first = (end + 1).saturating_sub(n);
    let mut out = vec![0u32; n as usize];
    for s in &sum.sessions {
        for (h, c) in &s.hours {
            if *h >= first && *h <= end {
                out[(*h - first) as usize] += c;
            }
        }
    }
    out
}

/// Per-tool counts for the last 24 hours and 7 days, read from the logs under
/// `home` (`sources`' locations). A tool whose log location is missing is left
/// out: "No data yet". One whose location exists but holds nothing in a window
/// reports zeros, which is true. Reads each log twice (once per window), so it
/// costs about what `summarize` costs; call it off the UI thread.
pub fn tool_usage_summary(home: &Path, now_ms: u64) -> Vec<ToolUsage> {
    let day = summarize(home, now_ms, 1, "", &[]);
    let week = summarize(home, now_ms, 7, "", &[]);
    let window = |sum: &Summary, tool: &str| {
        let mut w = ToolWindow::default();
        for s in sum.sessions.iter().filter(|s| s.tool == tool) {
            w.sessions += u32::from(!s.subagent);
            w.prompts += s.prompts;
            w.tool_calls += s.tool_calls;
            w.tokens.add(&s.tokens);
        }
        w
    };
    sources(home)
        .into_iter()
        .filter(|s| s.supported && s.found)
        .map(|s| ToolUsage {
            tool: s.id.to_string(),
            today: window(&day, s.id),
            week: window(&week, s.id),
            source_path: log_path(home, s.id).to_string_lossy().into_owned(),
            as_of: now_ms,
        })
        .collect()
}

/// Where a supported tool's logs live under `home` (the paths `sources` checks).
fn log_path(home: &Path, id: &str) -> PathBuf {
    match id {
        "claude-code" => home.join(".claude").join("projects"),
        "codex" => home.join(".codex").join("sessions"),
        _ => home.join(".local/share/opencode/opencode.db"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str, body: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("bs-usage-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join(format!("{name}.jsonl"));
        std::fs::write(&p, body).unwrap();
        p
    }

    #[test]
    fn sources_report_what_exists() {
        let d = std::env::temp_dir().join(format!("bs-src-{}", std::process::id()));
        std::fs::create_dir_all(d.join(".codex/sessions")).unwrap();
        let v = sources(&d);
        assert!(v.iter().find(|s| s.id == "codex").unwrap().found);
        assert!(!v.iter().find(|s| s.id == "claude-code").unwrap().found);
        assert!(v.iter().filter(|s| s.supported).count() == 3);
    }

    #[test]
    fn bump_counts_by_epoch_hour_and_activity_lays_them_out() {
        let mut s = Session::default();
        s.bump(5 * 3_600_000 + 10);
        s.bump(5 * 3_600_000 + 999);
        s.bump(3 * 3_600_000);
        assert_eq!(s.hours.get(&5), Some(&2));
        assert_eq!(s.hours.get(&3), Some(&1));
        // An empty home has no logs: the right length, all zero.
        let d = std::env::temp_dir().join(format!("bs-act-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let a = activity(&d, 10 * 86_400_000, 2);
        assert_eq!((a.len(), a.iter().sum::<u32>()), (48, 0));
    }

    #[test]
    fn parses_iso_times() {
        assert_eq!(parse_ms("1970-01-01T00:00:01.5Z"), Some(1500));
        assert_eq!(parse_ms("2026-10-25T00:38:55.000Z"), Some(1_792_888_735_000));
        assert_eq!(parse_ms("nope"), None);
    }

    #[test]
    fn claude_counts_once_per_message_and_call() {
        // Two streamed blocks of one message repeat the same usage and tool_use.
        let a = r#"{"type":"assistant","timestamp":"2026-10-25T00:00:01Z","cwd":"C:\\x\\proj","message":{"id":"m1","model":"claude-opus-5-5","usage":{"input_tokens":10,"output_tokens":5,"cache_read_input_tokens":100,"cache_creation_input_tokens":7},"content":[{"type":"tool_use","id":"t1","name":"Bash","input":{}}]}}"#;
        let r = r#"{"type":"user","timestamp":"2026-10-25T00:00:03Z","message":{"content":[{"type":"tool_result","tool_use_id":"t1","is_error":true,"content":"secret"}]}}"#;
        let p = r#"{"type":"user","timestamp":"2026-10-25T00:00:04Z","message":{"content":"hello"}}"#;
        let n = r#"{"type":"user","timestamp":"2026-10-25T00:00:05Z","turnOrigin":"task_notification","message":{"content":"x"}}"#;
        let syn = r#"{"type":"assistant","timestamp":"2026-10-25T00:00:06Z","message":{"id":"m2","model":"<synthetic>","usage":{"input_tokens":99},"content":[]}}"#;
        let path = tmp("c1", &[a, a, r, p, n, syn].join("\n"));
        let mut seen = Seen::default();
        let s = read_claude(&path, 0, &mut seen).unwrap();
        assert_eq!((s.tool_calls, s.errors, s.prompts), (1, 1, 1));
        assert_eq!(s.tokens, Tokens { input: 10, output: 5, cache_read: 100, cache_write: 7 });
        assert_eq!(s.project, "proj");
        assert_eq!(s.latency_s["Bash"], vec![2.0]);
        // A second file re-copying the same history adds nothing.
        let again = read_claude(&tmp("c2", a), 0, &mut seen).unwrap();
        assert_eq!((again.tokens.total(), again.tool_calls), (0, 0));
    }

    #[test]
    fn opencode_reads_tokens_and_tools() {
        let dir = std::env::temp_dir().join(format!("bs-oc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("opencode.db");
        let _ = std::fs::remove_file(&db);
        let c = rusqlite::Connection::open(&db).unwrap();
        c.execute_batch(
            "CREATE TABLE session(id TEXT, directory TEXT, parent_id TEXT);
             CREATE TABLE message(id TEXT, session_id TEXT, time_created INT, data TEXT);
             CREATE TABLE part(id TEXT, session_id TEXT, time_created INT, data TEXT);
             INSERT INTO session VALUES('ses_abcdef123','C:/w/app',NULL);
             INSERT INTO message VALUES('m1','ses_abcdef123',1000,'{\"role\":\"user\"}');
             INSERT INTO message VALUES('m2','ses_abcdef123',2000,'{\"role\":\"assistant\",\"modelID\":\"m-x\",\"tokens\":{\"input\":10,\"output\":4,\"reasoning\":1,\"cache\":{\"read\":50,\"write\":3}}}');
             INSERT INTO part VALUES('p1','ses_abcdef123',2500,'{\"type\":\"tool\",\"tool\":\"bash\",\"state\":{\"status\":\"error\",\"time\":{\"start\":2500,\"end\":4500}}}');
             INSERT INTO part VALUES('p2','ses_abcdef123',2600,'{\"type\":\"text\"}');",
        )
        .unwrap();
        drop(c);
        let v = read_opencode(&db, 0);
        assert_eq!(v.len(), 1);
        let s = &v[0];
        assert_eq!((s.id.as_str(), s.project.as_str(), s.prompts, s.tool_calls, s.errors), ("abcdef12", "app", 1, 1, 1));
        assert_eq!(s.tokens, Tokens { input: 10, output: 5, cache_read: 50, cache_write: 3 });
        assert_eq!(s.latency_s["bash"], vec![2.0]);
    }

    #[test]
    fn propose_cites_numbers() {
        let mut s = Session { tool_calls: 200, ..Default::default() };
        s.calls_by_tool.insert("Bash".into(), 50);
        s.failed_by_tool.insert("Bash".into(), 5);
        s.tokens.cache_read = 95;
        s.tokens.input = 5;
        let sum = Summary { sessions: vec![s.clone()], tokens: s.tokens.clone(), ..Default::default() };
        let p = propose(&sum).join("
");
        assert!(p.contains("`Bash` failed 5 of 50"));
        assert!(p.contains("1 long session"));
        assert!(p.contains("95% of tokens"));
        assert!(propose(&Summary::default())[0].contains("Nothing"));
    }

    #[test]
    fn window_uses_record_time() {
        let old = r#"{"type":"user","timestamp":"2026-10-01T00:00:00Z","message":{"content":"old"}}"#;
        let path = tmp("c3", old);
        assert!(read_claude(&path, parse_ms("2026-10-18T00:00:00Z").unwrap(), &mut Seen::default()).is_none());
    }

    #[test]
    fn codex_sums_records_not_cumulative() {
        let meta = r#"{"type":"session_meta","timestamp":"2026-10-24T18:50:00Z","payload":{"id":"abcdef12-0000","cwd":"/w/space"}}"#;
        let ctx = r#"{"type":"turn_context","timestamp":"2026-10-24T18:50:01Z","payload":{"model":"gpt-x"}}"#;
        let dev = r#"{"type":"response_item","timestamp":"2026-10-24T18:50:02Z","payload":{"type":"message","role":"user","content":[{"text":"<env>"}]}}"#;
        let usr = r#"{"type":"response_item","timestamp":"2026-10-24T18:50:03Z","payload":{"type":"message","role":"user","content":[{"text":"do it"}]}}"#;
        let tok = r#"{"type":"token_usage_record","timestamp":"2026-10-24T18:50:04Z","payload":{"usage":{"input_tokens":100,"cached_input_tokens":40,"output_tokens":9},"thread_token_usage":{"total_tokens":999999}}}"#;
        let s = read_codex(&tmp("x1", &[meta, ctx, dev, usr, tok, tok].join("\n")), 0).unwrap();
        assert_eq!(s.id, "abcdef12");
        assert_eq!(s.prompts, 1);
        assert_eq!(s.tokens, Tokens { input: 120, output: 18, cache_read: 80, cache_write: 0 });
        assert_eq!(s.models["gpt-x"].total(), 218);
        assert_eq!(s.tool_calls, 0);
    }

    /// `cargo test -p backspace-core --lib real_logs -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_logs() {
        let home = PathBuf::from(std::env::var("USERPROFILE").or(std::env::var("HOME")).unwrap());
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
        let s = summarize(&home, now, 7, &std::env::var("EXCLUDE").unwrap_or_default(), &[]);
        println!("sessions={} calls={} errors={} prompts={} tokens={} p95={:?}", s.sessions.len(), s.tool_calls, s.errors, s.prompts, s.tokens.total(), s.p95_latency_s);
    }
}
