//! One project = one main agent you talk to, plus a tree of agents working
//! tickets under it.
//!
//! Flow: the main agent grills you, turns the goal into tickets (you approve
//! the plan), then dispatches them. Each ticket agent works on its own git
//! branch in its own worktree, starts cheap, and climbs the model/effort
//! ladder only on evidence of failure. A ticket's `check` must pass before
//! anyone reviews it; accepted work is merged into the parent's branch.
//! Deliverables from the top `human_review_depth` levels come to you; deeper
//! ones go to the agent that planned them. Agents file out-of-scope findings
//! as tickets, which a cheap triage agent classifies.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use futures::future::{join_all, BoxFuture, FutureExt};
use serde_json::{json, Value};
use tokio::sync::{mpsc, oneshot, watch, Semaphore};

use crate::config::{Config, Isolation};
use crate::decision::TaskType;
use crate::intake;
use crate::effort::Effort;
use crate::phase::GateBy;
use crate::git;
use crate::project::*;
use crate::provider::{self, Block, Message, Role, Stop, ToolDef};
use crate::router::{truncate, AgentRole, Decision, Router};
use crate::gateway::{BudgetLine, Gateway, Role as GateRole};
use crate::skills::{Skills, ADAPTER};
use crate::ticket::{Ticket, TicketState};
use crate::tools::{file_tools, Workspace};

const LOG_CAP: usize = 4000;

enum Verdict {
    Approved,
    Rejected(String),
}

struct Inner {
    cfg: Config,
    http: reqwest::Client,
    router: Router,
    /// The project's policy, fixed when it opened (gateway.rs). Every model
    /// call, skill load and CLI hand-off asks it first.
    gateway: Gateway,
    /// What every in-flight model call may still cost at most, per budget scope.
    reservations: Arc<crate::gateway::Reservations>,
    /// Undoes a change to the policy files made while an agent was acting.
    guard: Arc<crate::policy_guard::PolicyGuard>,
    /// Where agents' commands run (M6, sandbox.rs).
    sandbox: crate::sandbox::Sandbox,
    /// Who supervises the agents' panes: native, or herdr behind its adapter
    /// (M6, herdr.rs). Its states are signals, never gates.
    supervisor: Box<dyn crate::herdr::Supervisor>,
    /// What the user should know about the policy, as found when the project opened.
    notices: Vec<crate::gateway::PolicyNotice>,
    /// Every model call and task outcome so far, for the §3.4 metrics.
    ledger: Mutex<crate::metrics::Ledger>,
    root: PathBuf,
    /// Branch checked out in the root workspace; the main agent's branch.
    base_branch: String,
    agents_md: Option<String>,
    memory: Option<String>,
    skills: Skills,
    state: Mutex<ProjectState>,
    /// Held from snapshot to rename, so saves land in the order they were taken:
    /// without it a slower, older snapshot could overwrite a newer one.
    saving: Mutex<()>,
    /// Side effects that must not repeat after a crash (receipts.rs). None if
    /// the database can't be opened: the project then runs as before.
    receipts: Option<crate::receipts::Receipts>,
    /// How the state changed, numbered, for clients that follow it (changes.rs).
    /// None if the database can't be opened: clients then reload the state.
    journal: Option<crate::changes::Journal>,
    verdicts: Mutex<HashMap<usize, oneshot::Sender<Verdict>>>,
    /// Sets of visual options waiting on the user's pick, by set id.
    option_picks: Mutex<HashMap<String, oneshot::Sender<String>>>,
    /// Per ticket key: flips to true once the ticket settles.
    done: Mutex<HashMap<String, watch::Receiver<bool>>>,
    /// Finished conversations, kept so a reviewer can reopen them.
    parked: Mutex<HashMap<AgentId, Conversation>>,
    limiter: Semaphore,
    /// Worktrees share one ref store; git runs one command sequence at a time.
    git: tokio::sync::Mutex<()>,
    /// Read positions on the message board, per agent.
    cursors: Mutex<crate::board::Cursors>,
    /// The board's local bridge: (url, token), for CLI agents.
    bridge: Mutex<Option<(String, String)>>,
    changed: async_channel::Sender<()>,
    /// Bumped on every change; remote followers long-poll on it.
    version: watch::Sender<u64>,
    /// The main agent's checkout: the run worktree (`backspace/run`) when
    /// isolated, else the project folder.
    run_dir: PathBuf,
    /// Running workers and triage agents, so Stop can end them.
    tasks: Mutex<HashMap<AgentId, tokio::task::AbortHandle>>,
    /// Wakes the main loop to drop the turn it is in (Stop).
    stop_main: tokio::sync::Notify,
    /// The coding CLI the planner runs on ("claude", "codex"), when it is
    /// not on an API model.
    planner: Option<String>,
    /// What a CLI planner asked for through the bridge during its turn; run
    /// once the turn ends (approvals and dispatches outlast a tool call).
    planner_queue: Mutex<Vec<PlanAction>>,
    /// The main loop's inbox, so code can tell the lead something (Rampart's
    /// tests were sealed) without a person typing it.
    wake_main: Mutex<Option<mpsc::UnboundedSender<String>>>,
    /// Per-machine choices: CLI permissions and effort, tracing.
    over: Overrides,
    /// One trace per agent run, a span per tool call.
    recs: Mutex<HashMap<AgentId, crate::trace::Recorder>>,
}

/// A CLI planner's request, run after its turn.
enum PlanAction {
    /// Wait for the user's verdict on this batch of proposed tickets.
    Approve(Vec<String>),
    /// work_tickets with these keys (None: every ready ticket).
    Dispatch(Option<Vec<String>>),
}

/// Per-machine choices that win over the project's config file.
#[derive(Default, Clone, Debug)]
pub struct Overrides {
    /// Model id every worker runs on (e.g. "claude-code" to hand each
    /// ticket to Claude Code). None: the router decides.
    pub worker: Option<String>,
    /// Memory notes (global and this project's) for every agent's brief.
    pub memory: Option<String>,
    /// Model id the planner runs on. A CLI one ("claude-code", "codex")
    /// runs the planner in that CLI; with no API key the worker's CLI (or
    /// the first signed-in one) is used, so a subscription is enough.
    pub planner: Option<String>,
    /// What CLI agents may do without asking: "edits" (default), "auto"
    /// (the CLI's own reviewer decides) or "full".
    pub permission: Option<String>,
    /// Effort for CLI agents: low, medium, high, xhigh, max.
    pub effort: Option<String>,
    /// Where traces go besides this machine.
    pub tracing: Option<crate::trace::Export>,
    /// Models the router may not give a worker.
    pub exclude: Vec<String>,
}

pub struct Harness {
    inner: Arc<Inner>,
    to_main: mpsc::UnboundedSender<String>,
    changed: async_channel::Receiver<()>,
    rt: tokio::runtime::Runtime,
}

fn new_record(
    id: AgentId,
    kind: AgentKind,
    parent: Option<AgentId>,
    depth: usize,
    key: String,
    title: String,
) -> AgentRecord {
    AgentRecord {
        id,
        role: if kind == AgentKind::Main {
            AgentRole::Main
        } else {
            AgentRole::Sub
        },
        kind,
        parent,
        depth,
        key,
        title,
        brief: String::new(),
        depends_on: vec![],
        status: AgentStatus::Queued,
        decision: None,
        log: vec![],
        cost_usd: 0.0,
        input_tokens: 0,
        output_tokens: 0,
        deliverable: None,
        budget_usd: None,
        ticket: None,
        branch: None,
        worktree: None,
        escalations: vec![],
        traces: vec![],
        advisor_calls: 0,
        ses: None,
        notes: vec![],
    }
}

/// Which coding CLI the planner runs on, if not an API model. An explicit
/// pick wins; with no API model usable, the workers' CLI or the first
/// signed-in one of Claude Code and Codex stands in, so a subscription is
/// enough to start a project.
fn pick_planner(cfg: &mut Config, over: &Overrides) -> Option<String> {
    // A pinned API model with no key (the default pins Sonnet) would fail every
    // turn: drop it and let the router or a CLI take the lead.
    if cfg.router.pin_main.as_ref().is_some_and(|p| cfg.cli_of(p).is_none() && !cfg.usable_models().iter().any(|m| &m.id == p)) {
        cfg.router.pin_main = None;
    }
    let pin = over.planner.clone().filter(|p| !p.is_empty()).or_else(|| cfg.router.pin_main.clone());
    let cli = |cfg: &Config, m: &str| cfg.cli_usable(m).then(|| cfg.cli_of(m).and_then(|p| p.cli.clone())).flatten();
    match pin {
        Some(p) if cfg.cli_of(&p).is_some() => cli(cfg, &p),
        Some(p) => {
            if cfg.model(&p).is_some() {
                cfg.router.pin_main = Some(p);
            }
            None
        }
        None if cfg.usable_models().is_empty() => {
            let mut options: Vec<String> = cfg.router.pin_sub.clone().into_iter().collect();
            options.extend(["claude-code".to_string(), "codex".to_string()]);
            options.iter().find_map(|m| cli(cfg, m))
        }
        None => None,
    }
}

/// Point the config at the tiny local model the user chose for small jobs
/// (Settings → Local models; `prefs.subagent_model` is `runtime:model`).
/// The runtime's default port says where it listens, so this needs no probe
/// and no network: if the model is not actually running, the scout simply
/// fails and the router's own pick is used next time.
pub fn local_subagent(cfg: &mut Config, prefs: &crate::prefs::Prefs) {
    // The jobs the user ticked decide whether this model is used at all; with
    // none ticked there is nothing to point the config at.
    let jobs = local_jobs(prefs);
    let Some(spec) = prefs.subagent_model.clone().filter(|_| !jobs.is_empty()) else {
        return;
    };
    // "<runtime id>:<model id>"; the model id itself may hold colons
    // ("ollama:qwen3:1.7b").
    let Some((runtime, model)) = spec.split_once(':').filter(|(r, m)| !r.is_empty() && !m.is_empty()) else {
        return;
    };
    if !cfg.models.iter().any(|m| m.id == spec) {
        let Some(base_url) = runtime_base(prefs, runtime) else {
            return;
        };
        cfg.providers.insert(
            runtime.to_string(),
            crate::config::ProviderConfig { kind: crate::config::ProviderKind::Openai, base_url, api_key_env: String::new(), cli: None },
        );
        cfg.models.push(crate::config::ModelSpec {
            id: spec.clone(),
            provider: runtime.to_string(),
            model: Some(model.to_string()),
            tier: 0,
            description: "A small model on this machine, for reading, classifying, summarising and extracting.".into(),
            input_usd_per_mtok: 0.0,
            output_usd_per_mtok: 0.0,
            max_output_tokens: 4096,
            efforts: vec![],
            class: None,
        });
    }
    // `advisor.scout_model` is the one place scouts take a model from, so it
    // follows the tick only when scouts are actually among the local jobs.
    // Triage and workers are routed by `Router::route_for` instead.
    if jobs.contains_key("scouts") {
        cfg.advisor.scout_model = Some(spec);
    }
}

/// Where a local runtime ("ollama", "lmstudio"...) or a named router serves
/// its OpenAI API, from its default port: no probe.
pub fn runtime_base(prefs: &crate::prefs::Prefs, runtime: &str) -> Option<String> {
    Some(match runtime {
        "ollama" => format!("{}/v1", prefs.ollama_url.trim_end_matches('/')),
        "lmstudio" => "http://127.0.0.1:1234/v1".to_string(),
        "llamacpp" => "http://127.0.0.1:8080/v1".to_string(),
        "mlx" => "http://127.0.0.1:8081/v1".to_string(),
        // The model server: a model on the network or a connected machine, and
        // Brainpowr Engine's downloaded models behind it.
        "backspace" | "brainpowr" => prefs.model_serve.local_url(),
        other => prefs.routers.iter().find(|r| r.id == other || r.name.eq_ignore_ascii_case(other))?.base_url.trim_end_matches('/').to_string(),
    })
}

/// Which small delegated jobs run on the tiny local model, from prefs.
///
/// `prefs.local_tasks` says which; scouts are the default the moment a model
/// is chosen, because they are read-only lookups that a small model can do
/// well and a big model would otherwise pay for.
pub fn local_jobs(prefs: &crate::prefs::Prefs) -> std::collections::BTreeMap<String, String> {
    let mut out = std::collections::BTreeMap::new();
    let Some(model) = prefs.subagent_model.clone().filter(|m| !m.trim().is_empty()) else {
        return out;
    };
    let tasks = if prefs.local_tasks.is_empty() {
        vec!["scouts".to_string()]
    } else {
        prefs.local_tasks.clone()
    };
    for t in tasks {
        let key = match t.trim().to_lowercase().as_str() {
            "scouts" | "scout" => "scouts",
            "triage" => "triage",
            "workers" | "worker" => "workers",
            _ => continue,
        };
        out.insert(key.to_string(), model.clone());
    }
    out
}

/// A saved project, reopened: what was mid-flight can't be picked up (its
/// process is gone), so it is marked interrupted and left ready to dispatch
/// again; its branch keeps the work so far. Plans awaiting approval stay
/// pending and can still be approved.
fn restore(mut old: ProjectState, fresh: ProjectState, config_source: Option<PathBuf>) -> ProjectState {
    let mut fresh_main = fresh.agents.into_iter().next().unwrap();
    for a in &mut old.agents {
        if a.status.is_active() {
            if a.id == MAIN {
                a.status = AgentStatus::Idle;
            } else {
                // Its branch, worktree and CLI session are all still on disk;
                // what is gone is the process. Saying `failed` would hide that
                // (the audit's P0-2), so it is `interrupted` and re-dispatching
                // the ticket resumes into the same session.
                a.status = AgentStatus::Interrupted;
                let where_ = a
                    .worktree
                    .as_ref()
                    .map(|w| format!(" Its worktree is {}", w.display()))
                    .unwrap_or_default();
                a.log.push(LogEntry { kind: LogKind::System, text: format!(
                    "interrupted: Backspace closed while this ran.{where_}{} Re-dispatch the ticket to carry on in the same session, or leave it to fail and start over.",
                    if a.ses.is_some() { " Its CLI session was saved." } else { "" }
                ) });
            }
        }
    }
    let mut pending_plan = Vec::new();
    for ap in &mut old.approvals {
        if ap.state == ApprovalState::Pending {
            if ap.kind == ApprovalKind::Plan {
                pending_plan.extend(ap.tickets.iter().cloned());
            } else {
                ap.state = ApprovalState::Rejected { feedback: "interrupted by a restart".into() };
            }
        }
    }
    for t in &mut old.tickets {
        if matches!(t.state, TicketState::Queued | TicketState::InProgress | TicketState::InReview) {
            // Queued, not failed: nothing about the work failed, the process
            // went away. Its agent comes back `interrupted`, and the ticket is
            // ready to carry on (audit P0-2).
            t.state = TicketState::Queued;
            t.notes.push("cut off by a restart; the agent that had it can carry on".into());
        }
    }
    // The main agent keeps its history; the new notes (git, planner) go after it.
    let main = &mut old.agents[MAIN];
    fresh_main.log.retain(|e| e.kind == LogKind::System);
    main.log.push(LogEntry { kind: LogKind::System, text: format!("reopened: {} tickets, {} waiting on your approval", old.tickets.len(), pending_plan.len()) });
    main.log.extend(fresh_main.log);
    main.worktree = fresh_main.worktree;
    main.branch = fresh_main.branch;
    old.workspace = fresh.workspace;
    old.config_source = config_source;
    old
}

impl Harness {
    /// Open (or create) a project rooted at `workspace`. Owns its own tokio
    /// runtime so any UI toolkit can drive it through plain sync calls.
    pub fn open(workspace: PathBuf) -> Result<Harness> {
        Self::open_with(workspace, Overrides::default())
    }

    /// Open with settings from the desktop app layered over the config file.
    pub fn open_with(workspace: PathBuf, over: Overrides) -> Result<Harness> {
        std::fs::create_dir_all(&workspace)?;
        let root = dunce::canonicalize(&workspace)?;
        let (mut cfg, config_source) = Config::load(&root)?;
        // The policy this project runs under is the one it adopted (gateway.rs);
        // a file that loosens it is ignored, with a warning.
        let (policy, mut notices) = crate::gateway::resolve_policy(&root, &cfg.policy)?;
        cfg.policy = policy;
        notices.extend(cfg.policy.notices());
        let router_model = (cfg.router.backend == crate::config::RouterBackend::Jev && !cfg.router.jev_model.trim().is_empty()).then(|| cfg.router.jev_model.clone());
        notices.extend(cfg.policy.model_notices(router_model.as_deref(), &cfg.unpinned_cli_entries(), &cfg.alias_cli_pins()));
        if let Some(w) = over.worker.clone().filter(|w| !w.is_empty()) {
            if cfg.model(&w).is_some() {
                cfg.router.pin_sub = Some(w);
            }
        }
        cfg.router.exclude_sub.extend(over.exclude.iter().cloned());
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()?;

        let planner = pick_planner(&mut cfg, &over);
        // A tiny model on this machine, if the user picked one: it becomes the
        // model scouts and other small delegated jobs run on (model_server.rs).
        // No probing here — the string says which runtime and which model, and
        // the runtime's default port is enough to point a provider at it.
        let models_before: Vec<String> = cfg.models.iter().map(|m| m.id.clone()).collect();
        local_subagent(&mut cfg, &crate::prefs::Prefs::load());
        // A model the user turned on in Settings is theirs to run workers on,
        // so it joins a non-empty execution list. An empty list is their word
        // that nothing runs, and a toggle does not overrule it.
        for m in cfg.models.iter().filter(|m| !models_before.contains(&m.id)) {
            match &mut cfg.policy.execution_models {
                Some(list) if !list.is_empty() => {
                    list.push(m.id.clone());
                    notices.push(crate::gateway::PolicyNotice {
                        level: crate::gateway::NoticeLevel::Note,
                        text: format!("the local model `{}` you turned on in Settings was added to execution_models for this session", m.id),
                    });
                }
                Some(_) => notices.push(crate::gateway::PolicyNotice {
                    level: crate::gateway::NoticeLevel::Warning,
                    text: format!("the local model `{}` is turned on in Settings, but execution_models is empty, so it will not run", m.id),
                }),
                None => {}
            }
        }
        let skills = Skills::load(&root);
        // Only skills the project or the user added are worth a warning: the
        // shipped ones are known, and a short list that leaves them out is
        // the usual way to say "only these".
        let added: Vec<String> = skills.found(&root).into_iter().filter(|f| f.origin != "built-in").map(|f| f.name).collect();
        notices.extend(cfg.policy.skill_notices(&added));
        // Auto (the router picks per ticket): the effort slider caps where workers start.
        if over.worker.as_deref().is_none_or(|w| w.is_empty()) {
            if let Some(e) = over.effort.as_ref().and_then(|e| serde_json::from_value::<Effort>(json!(e)).ok()) {
                cfg.escalation.start_max_effort = e;
            }
        }

        let (git_notes, base_branch, run_dir) = if cfg.orchestrator.isolation == Isolation::Worktree {
            let (dir, notes) = rt
                .block_on(git::ensure_run(&root))
                .context("setting up git for worktree isolation (set isolation = \"shared\" to skip)")?;
            (notes, git::RUN_BRANCH.to_string(), dir)
        } else {
            (vec![], String::new(), root.clone())
        };

        let http = reqwest::Client::builder().build()?;
        let name = root
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "project".into());
        let mut main = new_record(
            MAIN,
            AgentKind::Main,
            None,
            0,
            "main".into(),
            "Main agent".into(),
        );
        main.status = AgentStatus::Idle;
        main.branch = (!base_branch.is_empty()).then(|| base_branch.clone());
        main.worktree = Some(run_dir.clone());
        if let Some(cli) = &planner {
            main.log.push(LogEntry { kind: LogKind::System, text: format!("the planner runs on {cli}, on your own plan") });
        }
        for n in git_notes {
            main.log.push(LogEntry { kind: LogKind::System, text: n });
        }
        // Where the agents' commands run, and who supervises their panes (M6).
        let sandbox = crate::sandbox::Sandbox::new(&cfg.sandbox);
        let supervisor = crate::herdr::select(&cfg.herdr);
        main.log.push(LogEntry { kind: LogKind::System, text: sandbox.describe() });
        main.log.push(LogEntry { kind: LogKind::System, text: format!("supervisor: {}", supervisor.0.name()) });
        if let Some(n) = &supervisor.1 {
            main.log.push(LogEntry { kind: LogKind::System, text: n.clone() });
        }
        for n in &notices {
            let text = match n.level {
                crate::gateway::NoticeLevel::Warning => format!("policy warning: {}", n.text),
                crate::gateway::NoticeLevel::Note => format!("policy: {}", n.text),
            };
            main.log.push(LogEntry { kind: LogKind::System, text });
        }
        let fresh = ProjectState {
            name,
            workspace: root.clone(),
            agents: vec![main],
            approvals: vec![],
            tickets: vec![],
            total_cost_usd: 0.0,
            router_cost_usd: 0.0,
            router_unknown_cost_usd: 0.0,
            config_source: config_source.clone(),
            board: vec![],
            planner_session: None,
            canvas_ops: vec![],
            options: vec![],
            artifacts: vec![],
            phase: Default::default(),
            intake: Default::default(),
            planning: Default::default(),
            rampart: Default::default(),
        };
        // A project opened before carries on: tickets, approvals, spend and
        // the board come back; what was running is marked interrupted.
        // A file that is there but can't be read is moved aside, not silently
        // replaced by the fresh state on the first save: the tickets in it are
        // the user's, and a newer build may read it again.
        let state_path = root.join(".backspace/state.json");
        let old = match std::fs::read_to_string(&state_path) {
            Ok(t) => match serde_json::from_str::<ProjectState>(&t) {
                Ok(old) => Some(old),
                Err(e) => {
                    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                    let aside = state_path.with_file_name(format!("state.unreadable-{secs}.json"));
                    let _ = std::fs::rename(&state_path, &aside);
                    notices.push(crate::gateway::PolicyNotice {
                        level: crate::gateway::NoticeLevel::Warning,
                        text: format!("the saved project state could not be read ({e}); it was kept as {} and the project starts empty", aside.display()),
                    });
                    None
                }
            },
            Err(_) => None,
        };
        let state = old
            .filter(|old| !old.agents.is_empty())
            .map(|old| restore(old, fresh.clone(), config_source))
            .unwrap_or(fresh);

        let (changed_tx, changed_rx) = async_channel::bounded(1);
        let prefs_at_open = crate::prefs::Prefs::load();
        let journal_initial = serde_json::to_value(&state).ok();
        let inner = Arc::new_cyclic(|me: &std::sync::Weak<Inner>| Inner {
            // A routing call is held against the project's budget while it is in flight.
            router: Router::new(http.clone(), cfg.clone()).with_local(local_jobs(&prefs_at_open)).with_meter({
                let me = me.clone();
                move |usd, tokens| {
                    let inner = me.upgrade().ok_or_else(|| crate::gateway::Refusal::Budget { label: "project".into(), detail: "the project is closed".into() })?;
                    inner.reservations.reserve_fixed("the router", usd, tokens, || {
                        let s = inner.state.lock().unwrap();
                        project_line(&inner, &s).into_iter().collect()
                    })
                }
            })
            // What the call really cost goes on the books in the step that gives its hold back.
            .with_recorder({
                let me = me.clone();
                move |usd| {
                    if let Some(inner) = me.upgrade() {
                        inner.update(|s| {
                            s.router_cost_usd += usd;
                            s.total_cost_usd += usd;
                        });
                        inner.ledger.lock().unwrap().record_decision(usd);
                    }
                }
            })
            // A request that was sent and failed with no report of its cost is counted at the amount
            // held for it, as spend, marked as unknown; the same step gives the hold back.
            .with_unknown_cost_recorder({
                let me = me.clone();
                move |usd| {
                    if let Some(inner) = me.upgrade() {
                        inner.update(|s| {
                            s.router_cost_usd += usd;
                            s.total_cost_usd += usd;
                            s.router_unknown_cost_usd += usd;
                        });
                        inner.ledger.lock().unwrap().record_decision(usd);
                    }
                }
            }),
            gateway: Gateway::new(cfg.policy.clone()),
            reservations: Arc::default(),
            guard: crate::policy_guard::PolicyGuard::new(vec![
                (root.join("backspace.toml"), "backspace.toml"),
                (crate::gateway::lock_path(&root), "the policy lock"),
            ]),
            notices,
            sandbox,
            supervisor: supervisor.0,
            ledger: Mutex::new(Default::default()),
            agents_md: std::fs::read_to_string(root.join("AGENTS.md")).ok(),
            memory: over.memory.clone(),
            skills,
            limiter: Semaphore::new(cfg.orchestrator.max_parallel_calls),
            state: Mutex::new(state),
            saving: Mutex::new(()),
            receipts: crate::receipts::Receipts::open(&root.join(".backspace/receipts.db")).ok(),
            journal: journal_initial.and_then(|v| crate::changes::Journal::open(&root.join(".backspace/changes.db"), &v).ok()),
            verdicts: Mutex::new(HashMap::new()),
            option_picks: Mutex::new(HashMap::new()),
            done: Mutex::new(HashMap::new()),
            parked: Mutex::new(HashMap::new()),
            git: tokio::sync::Mutex::new(()),
            cursors: Mutex::new(Default::default()),
            bridge: Mutex::new(None),
            changed: changed_tx,
            version: watch::channel(1).0,
            base_branch,
            root,
            cfg,
            http,
            run_dir,
            tasks: Mutex::new(HashMap::new()),
            stop_main: tokio::sync::Notify::new(),
            planner,
            planner_queue: Mutex::new(vec![]),
            wake_main: Mutex::new(None),
            over,
            recs: Mutex::new(HashMap::new()),
        });
        inner.save();

        // The board's bridge for agents in CLIs. Failing to bind only
        // costs them messaging.
        if let Ok(l) = std::net::TcpListener::bind("127.0.0.1:0") {
            let token = crate::remote::new_token();
            if let Ok(addr) = l.local_addr() {
                *inner.bridge.lock().unwrap() = Some((format!("http://{addr}"), token.clone()));
                let _ = l.set_nonblocking(true);
                let i = inner.clone();
                rt.spawn(async move {
                    if let Ok(l) = tokio::net::TcpListener::from_std(l) {
                        while let Ok((s, _)) = l.accept().await {
                            let (i, t) = (i.clone(), token.clone());
                            tokio::spawn(async move {
                                let _ = bridge_handle(s, i, &t).await;
                            });
                        }
                    }
                });
            }
        }

        // Commands a crash cut off: say so, the same way an interrupted agent is.
        if let Some(r) = &inner.receipts {
            for c in r.in_flight().unwrap_or_default() {
                inner.log(MAIN, LogKind::System, format!("a `{}` was cut off by a restart: {}", c.kind, c.key));
            }
        }

        // Record what changed, a moment after it settles, so a burst of
        // updates is one numbered change. Holds the project weakly: the
        // task ends with it.
        if inner.journal.is_some() {
            let (weak, mut rx) = (Arc::downgrade(&inner), inner.version.subscribe());
            rt.spawn(async move {
                while rx.changed().await.is_ok() {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    let Some(inner) = weak.upgrade() else { return };
                    let Ok(v) = serde_json::to_value(&*inner.state.lock().unwrap()) else { continue };
                    let _ = tokio::task::spawn_blocking(move || {
                        if let Some(j) = &inner.journal {
                            if let Err(e) = j.record(&v) {
                                eprintln!("change journal: {e:#}");
                            }
                        }
                    })
                    .await;
                }
            });
        }

        let (to_main, inbox) = mpsc::unbounded_channel();
        *inner.wake_main.lock().unwrap() = Some(to_main.clone());
        rt.spawn(main_loop(inner.clone(), inbox));
        Ok(Harness {
            inner,
            to_main,
            changed: changed_rx,
            rt,
        })
    }

    /// The message board's local bridge (url, token), if it started.
    pub fn bridge(&self) -> Option<(String, String)> {
        self.inner.bridge.lock().unwrap().clone()
    }

    /// Post on the agents' message board as the human ("you").
    pub fn post_message(&self, to: &str, text: &str) -> Result<()> {
        self.inner.post_board("you", to, text, None)
    }

    /// As the human, answering a specific message (so it lands in that
    /// conversation rather than starting a new one).
    pub fn post_message_to(&self, to: &str, text: &str, reply_to: Option<usize>) -> Result<()> {
        self.inner.post_board("you", to, text, reply_to)
    }

    /// Talk to the main agent. The first message is the project goal.
    pub fn send(&self, text: impl Into<String>) {
        let text = text.into();
        self.inner.record_request(crate::request::EntryKind::Message, &text, None);
        let _ = self.to_main.send(text);
    }

    /// Hand the main agent a goal on the long path, skipping intake's
    /// classification: a familiar (familiar.rs) always plans, gets your yes
    /// on the spec, seals tests, builds, then verifies and ships.
    pub fn start_long(&self, goal: impl Into<String>) {
        self.inner.update(|s| s.intake = crate::intake::IntakeState { path: Some(TaskType::Long), pending: None, spec_key: None });
        self.inner.save();
        self.send(goal);
    }

    pub fn approve(&self, approval: usize) {
        self.resolve(approval, Verdict::Approved);
    }

    pub fn reject(&self, approval: usize, feedback: impl Into<String>) {
        self.resolve(approval, Verdict::Rejected(feedback.into()));
    }

    /// The user's answer on a set of visual options. `variant` None (or "")
    /// means they dismissed it. Any waiting `show_options` call is released.
    pub fn pick_option(&self, id: &str, variant: Option<&str>) {
        let variant = variant.filter(|v| !v.is_empty());
        self.inner.record_pick(id, variant);
        if let Err(e) = self.inner.update(|s| crate::options::pick(s, id, variant)) {
            eprintln!("pick_option: {e}");
        }
        if let Some(tx) = self.inner.option_picks.lock().unwrap().remove(id) {
            let _ = tx.send(variant.unwrap_or("").to_string());
        }
    }

    /// File a ticket as the human. It is triaged, then the main agent can
    /// schedule it with work_tickets.
    pub fn file_ticket(&self, title: &str, description: &str) -> Result<String> {
        let input = json!({"title": title, "what_to_build": description});
        let inner = self.inner.clone();
        self.rt
            .block_on(async move { file_ticket(&inner, MAIN, MAIN, &input) })
    }

    /// The policy this project is running under, after the lock and the
    /// local-model additions have been applied.
    pub fn policy(&self) -> crate::gateway::PolicyConfig {
        self.inner.cfg.policy.clone()
    }

    /// What the user should know about the policy, as found when the project opened.
    pub fn policy_notices(&self) -> Vec<crate::gateway::PolicyNotice> {
        self.inner.notices.clone()
    }

    /// The PLAN §3.4 metrics for this run so far.
    pub fn metrics(&self) -> crate::metrics::RunMetrics {
        self.inner.ledger.lock().unwrap().metrics()
    }

    /// Who supervises the agents' panes ("native", or "herdr 0.9.5") and
    /// what it reports about each: signals for a person to look at, never
    /// gates (M6, PLAN §9.2).
    pub fn supervisor_signals(&self) -> (String, Vec<(String, crate::herdr::Signal)>) {
        let name = self.inner.supervisor.name();
        let signals = self.rt.block_on(self.inner.supervisor.signals()).unwrap_or_default();
        (name, signals)
    }

    pub fn snapshot(&self) -> ProjectState {
        let mut s = self.inner.state.lock().unwrap().clone();
        // The spec gate writes the phase from Code chat, in its own file.
        s.phase = crate::phase::PhaseState::load(&self.inner.root);
        s
    }

    /// Record an artifact as the main agent, the same thing the `produce` tool
    /// does for a worker. The shell's own affordances (a screenshot the user
    /// dropped in, say) go through here.
    pub fn produce(&self, mut a: crate::artifact::Artifact) -> Result<crate::artifact::Artifact> {
        if a.by.trim().is_empty() {
            a.by = MAIN.to_string();
        }
        let inner = self.inner.clone();
        inner.update(|s| crate::artifact::add(s, a))
    }

    /// The artifacts in the project, newest last.
    pub fn artifacts(&self) -> Vec<crate::artifact::Artifact> {
        self.inner.state.lock().unwrap().artifacts.clone()
    }

    /// Fires (coalesced) whenever state changes. Runtime-agnostic.
    pub fn changes(&self) -> async_channel::Receiver<()> {
        self.changed.clone()
    }

    pub fn block_on<F: std::future::Future>(&self, f: F) -> F::Output {
        self.rt.block_on(f)
    }

    /// The main agent's compiled notes, taken for the Librarian: the list is
    /// empty afterwards. `keep` puts back the ones it could not file.
    pub fn take_notes(&self) -> Vec<FieldNote> {
        let n = self.inner.update(|s| std::mem::take(&mut s.agents[MAIN].notes));
        self.inner.save();
        n
    }

    pub fn return_notes(&self, notes: Vec<FieldNote>) {
        self.inner.update(|s| {
            for n in notes {
                add_note(&mut s.agents[MAIN].notes, n);
            }
        });
        self.inner.save();
    }

    /// The project's root (the primary worktree).
    pub fn root(&self) -> &Path {
        &self.inner.root
    }

    pub fn list_files(&self, agent: usize) -> Vec<crate::files::FileEntry> {
        let root = {
            let s = self.inner.state.lock().unwrap();
            s.agents
                .get(agent)
                .and_then(|a| a.worktree.clone())
                .unwrap_or_else(|| s.workspace.clone())
        };
        crate::files::scan(&root)
    }

    pub fn read_file(&self, path: &str) -> Result<String> {
        crate::files::read_within(&self.inner.root, path)
    }

    /// An image inside the project as a data: URL, for showing a screenshot
    /// an agent wrote (the Options canvas).
    pub fn read_image(&self, path: &str) -> Result<String> {
        crate::files::read_image_within(&self.inner.root, path)
    }

    /// Share this harness over HTTP (see `remote`). Stops when the handle
    /// is aborted or the harness is dropped.
    pub fn serve(&self, addr: &str, token: &str) -> Result<tokio::task::AbortHandle> {
        let api: Arc<dyn crate::remote::Api> = Arc::new(Served {
            inner: self.inner.clone(),
            to_main: self.to_main.clone(),
        });
        // Bind first so a busy port is reported, not swallowed by the task.
        let probe = self.rt.block_on(tokio::net::TcpListener::bind(addr));
        drop(probe.with_context(|| format!("binding {addr}"))?);
        let task = self.rt.spawn(crate::remote::serve(
            api,
            addr.to_string(),
            token.to_string(),
        ));
        Ok(task.abort_handle())
    }

    fn resolve(&self, approval: usize, verdict: Verdict) {
        resolve(&self.inner, &self.to_main, approval, verdict);
    }

    /// Start another task in parallel; returns its ticket key.
    pub fn start_task(&self, text: &str) -> Result<String> {
        start_task(&self.inner, self.rt.handle(), text)
    }

    /// Stop an agent and everything under it (the main agent: the whole
    /// project). Its process is killed; its ticket is left failed, so it can
    /// be dispatched again, and its branch keeps what it did.
    pub fn stop(&self, agent: Option<AgentId>) {
        stop(&self.inner, agent);
    }

    /// Carry on with an agent that a restart cut off (its status is
    /// `interrupted`). Returns what it did, so the caller can say so.
    ///
    /// Nothing is re-run from scratch: the worktree, the branch and — for a
    /// CLI worker — the CLI's own session are all still there, and a CLI turn
    /// resumes into that session. An agent that is still working, or one that
    /// genuinely failed, is refused: this is not a retry button.
    pub fn resume(&self, agent: AgentId) -> Result<String> {
        resume(&self.inner, self.rt.handle(), agent)
    }
}

fn resolve(inner: &Arc<Inner>, to_main: &mpsc::UnboundedSender<String>, approval: usize, verdict: Verdict) {
    // A rejection's feedback is the person correcting the work: it joins
    // their request, word for word.
    if let Verdict::Rejected(f) = &verdict {
        let about = inner.state.lock().unwrap().approvals.get(approval).map(|a| {
            let what = if a.kind == ApprovalKind::Plan { "the plan" } else { "the delivery" };
            if a.tickets.is_empty() { what.to_string() } else { format!("{what} for {}", a.tickets.join(", ")) }
        });
        inner.record_request(crate::request::EntryKind::Rejection, f, about.as_deref());
    }
    if let Some(tx) = inner.verdicts.lock().unwrap().remove(&approval) {
        let _ = tx.send(verdict);
        return;
    }
    // A plan proposed before a restart: nobody is waiting on it any
    // more, so settle it here and tell the main agent.
    let plan = inner.state.lock().unwrap().approvals.get(approval).cloned()
        .filter(|a| a.kind == ApprovalKind::Plan && a.state == ApprovalState::Pending);
    let Some(ap) = plan else { return };
    let keys = ap.tickets.join(", ");
    let msg = match &verdict {
        Verdict::Approved => {
            for k in &ap.tickets {
                inner.ticket(k, |t| t.state = TicketState::ReadyForAgent);
            }
            format!("The user approved the plan you proposed before Backspace restarted ({keys}). Dispatch it with work_tickets.")
        }
        Verdict::Rejected(f) => {
            inner.update(|s| s.tickets.retain(|t| !ap.tickets.contains(&t.key)));
            format!("The user rejected the plan you proposed before Backspace restarted ({keys}); those tickets were discarded. Feedback: {f}\nRevise it and call create_tickets again.")
        }
    };
    inner.update(|s| {
        s.approvals[approval].state = match verdict {
            Verdict::Approved => ApprovalState::Approved,
            Verdict::Rejected(feedback) => ApprovalState::Rejected { feedback },
        }
    });
    inner.save();
    let _ = to_main.send(msg);
}

fn stop(inner: &Arc<Inner>, agent: Option<AgentId>) {
    let ids: Vec<AgentId> = {
        let s = inner.state.lock().unwrap();
        s.agents
            .iter()
            .filter(|a| agent.is_none_or(|id| s.ancestry(a.id).contains(&id)))
            .filter(|a| !a.status.is_terminal() && a.status != AgentStatus::Idle)
            .map(|a| a.id)
            .collect()
    };
    // Only a turn in progress: a stored wake-up would cut the next one short.
    if agent.is_none_or(|id| id == MAIN) {
        if ids.contains(&MAIN) {
            inner.stop_main.notify_one();
        } else if end_restricted_path(inner) {
            // Nothing is running, but a research or one-shot task can still be
            // open (a one-shot whose worker failed leaves the main agent idle
            // with its path held). Stop is how it is given up.
            inner.log(MAIN, LogKind::System, "stopped by you");
        }
    }
    for id in ids.into_iter().filter(|&id| id != MAIN) {
        // Mark the agent and its ticket failed before the task is aborted: the
        // abort wakes whoever dispatched it at once, and a lead that dispatches
        // again must find the ticket already failed (and so retryable).
        let key = inner.state.lock().unwrap().agents[id].ticket.clone();
        inner.set_status(id, AgentStatus::Failed);
        if let Some(k) = &key {
            inner.ticket(k, |t| {
                t.state = TicketState::Failed;
                t.notes.push("stopped by the user".into());
            });
        }
        if let Some(h) = inner.tasks.lock().unwrap().remove(&id) {
            h.abort();
        }
        // Its approval, if it was waiting on one, goes too.
        let open: Vec<usize> = inner.state.lock().unwrap().approvals.iter()
            .filter(|a| a.agent == id && a.state == ApprovalState::Pending).map(|a| a.id).collect();
        for ap in open {
            inner.verdicts.lock().unwrap().remove(&ap);
            inner.update(|s| s.approvals[ap].state = ApprovalState::Rejected { feedback: "stopped".into() });
        }
        inner.log(id, LogKind::System, "stopped by you");
        inner.trace_finish(id, Some("stopped".into()));
    }
    inner.save();
}

struct Served {
    inner: Arc<Inner>,
    to_main: mpsc::UnboundedSender<String>,
}

impl crate::remote::Api for Served {
    fn version(&self) -> watch::Receiver<u64> {
        self.inner.version.subscribe()
    }
    fn snapshot(&self) -> ProjectState {
        self.inner.state.lock().unwrap().clone()
    }
    fn send(&self, text: String) {
        self.inner.record_request(crate::request::EntryKind::Message, &text, None);
        let _ = self.to_main.send(text);
    }
    fn resolve(&self, id: usize, feedback: Option<String>) {
        let verdict = match feedback {
            None => Verdict::Approved,
            Some(f) => Verdict::Rejected(f),
        };
        resolve(&self.inner, &self.to_main, id, verdict);
    }
    fn stop(&self, agent: Option<usize>) {
        stop(&self.inner, agent);
    }
    fn resume(&self, agent: usize) -> Result<String> {
        resume(&self.inner, &tokio::runtime::Handle::current(), agent)
    }
    fn start_task(&self, text: &str) -> Result<String> {
        // `serve` answers on the harness's runtime.
        start_task(&self.inner, &tokio::runtime::Handle::current(), text)
    }
    fn file_ticket(&self, title: &str, body: &str) -> Result<String> {
        file_ticket(
            &self.inner,
            MAIN,
            MAIN,
            &json!({"title": title, "what_to_build": body}),
        )
    }
    fn list_files(&self, agent: usize) -> Vec<crate::files::FileEntry> {
        let root = {
            let s = self.inner.state.lock().unwrap();
            s.agents
                .get(agent)
                .and_then(|a| a.worktree.clone())
                .unwrap_or_else(|| s.workspace.clone())
        };
        crate::files::scan(&root)
    }
    fn read_file(&self, path: &str) -> Result<String> {
        crate::files::read_within(&self.inner.root, path)
    }
    fn post_message(&self, to: &str, text: &str, reply_to: Option<usize>) -> Result<()> {
        self.inner.post_board("you", to, text, reply_to)
    }
    fn pick_option(&self, id: &str, variant: Option<String>) {
        let variant = variant.filter(|v| !v.is_empty());
        self.inner.record_pick(id, variant.as_deref());
        if let Err(e) = self.inner.update(|s| crate::options::pick(s, id, variant.as_deref())) {
            eprintln!("pick_option: {e}");
        }
        if let Some(tx) = self.inner.option_picks.lock().unwrap().remove(id) {
            let _ = tx.send(variant.unwrap_or_default());
        }
    }
    fn read_image(&self, path: &str) -> Result<String> {
        crate::files::read_image_within(&self.inner.root, path)
    }
}

impl Inner {
    /// Add the person's own words to the project's request log (request.rs).
    /// A log that cannot be written is reported, never fatal.
    fn record_request(&self, kind: crate::request::EntryKind, text: &str, about: Option<&str>) {
        if let Err(e) = crate::request::append(&self.root, kind, text, about) {
            eprintln!("request log: {e:#}");
        }
    }

    /// A pick on a set of options is a decision the person made.
    fn record_pick(&self, id: &str, variant: Option<&str>) {
        let Some(v) = variant else { return };
        let (title, label) = {
            let s = self.state.lock().unwrap();
            let set = s.options.iter().find(|o| o.id == id);
            let label = set.and_then(|o| o.variants.iter().find(|x| x.id == v)).map(|x| x.label.clone());
            (set.map(|o| o.title.clone()), label)
        };
        let text = match label {
            Some(l) => format!("{v} ({l})"),
            None => v.to_string(),
        };
        self.record_request(crate::request::EntryKind::Pick, &text, title.as_deref());
    }

    fn update<R>(&self, f: impl FnOnce(&mut ProjectState) -> R) -> R {
        let r = f(&mut self.state.lock().unwrap());
        self.touch();
        r
    }

    fn touch(&self) {
        let _ = self.changed.try_send(());
        self.version.send_modify(|v| *v += 1);
    }

    fn agent<R>(&self, id: AgentId, f: impl FnOnce(&mut AgentRecord) -> R) -> R {
        self.update(|s| f(&mut s.agents[id]))
    }

    fn ticket<R>(&self, key: &str, f: impl FnOnce(&mut Ticket) -> R) -> Option<R> {
        let (r, t) = self.update(|s| {
            let t = s.ticket_mut(key)?;
            let r = f(t);
            Some((r, t.clone()))
        })?;
        t.write(&self.root);
        Some(r)
    }

    fn log(&self, id: AgentId, kind: LogKind, text: impl Into<String>) {
        let text = text.into();
        let text = if text.len() > LOG_CAP {
            format!("{}…", truncate(&text, LOG_CAP))
        } else {
            text
        };
        self.agent(id, |a| a.log.push(LogEntry { kind, text }));
    }

    /// `leave_note`: something an agent learned that may be worth keeping.
    /// It stays with the agent and goes up to its parent when its work is
    /// accepted; nothing reaches memory before the Librarian (stages.rs).
    fn leave_note(&self, me: &str, text: &str) -> Result<String> {
        let text = text.trim().replace(['\n', '\r'], " ");
        if text.is_empty() {
            bail!("a note needs some text");
        }
        if text.chars().count() > 400 {
            bail!("keep a note to one line (under 400 characters)");
        }
        if crate::memory::looks_secret(&text) {
            bail!("that looks like a secret; notes never keep credentials");
        }
        let id = self.state.lock().unwrap().agents.iter().find(|a| a.key == me).map(|a| a.id).ok_or_else(|| anyhow!("no agent `{me}`"))?;
        let added = self.agent(id, |a| add_note(&mut a.notes, FieldNote { text, from: me.to_string() }));
        self.save();
        Ok(if added { "Noted. It goes up with your work when it is accepted.".into() } else { "You already noted that.".into() })
    }

    /// An agent's work was accepted: its notes join its parent's, minus the
    /// ones the parent already has. That is the compiling step: by the time
    /// they reach the main agent, each claim is there once.
    fn notes_up(&self, id: AgentId) {
        self.update(|s| {
            let Some(parent) = s.agents[id].parent else { return };
            let notes = std::mem::take(&mut s.agents[id].notes);
            for n in notes {
                add_note(&mut s.agents[parent].notes, n);
            }
        });
    }

    fn set_status(&self, id: AgentId, status: AgentStatus) {
        self.agent(id, |a| a.status = status);
        self.save();
    }

    /// What reopening the project starts from (`restore`). Written whole or
    /// not at all, so a crash mid-save keeps the previous state.
    fn save(&self) {
        let _order = self.saving.lock().unwrap();
        let snap = self.state.lock().unwrap().clone();
        let dir = snap.workspace.join(".backspace");
        if std::fs::create_dir_all(&dir).is_ok() {
            if let Ok(json) = serde_json::to_string_pretty(&snap) {
                let _ = crate::files::write_atomic(&dir.join("state.json"), json.as_bytes());
            }
        }
    }

    /// An agent opens or closes a canvas; the shell applies it.
    fn canvas(&self, by: &str, op: &str, input: &Value) -> Result<String> {
        let kind = input["kind"].as_str().unwrap_or("");
        if !["browser", "files", "agent", "diagram", "docs", "board"].contains(&kind) {
            bail!("unknown canvas kind `{kind}`");
        }
        let url = input["url"].as_str().filter(|u| !u.is_empty()).map(String::from);
        if kind == "browser" && op == "open" && !url.as_deref().is_some_and(|u| u.starts_with("http://") || u.starts_with("https://")) {
            bail!("a browser canvas needs an http(s) url");
        }
        let agent = Some(input["agent"].as_str().filter(|a| !a.is_empty()).unwrap_or(by).to_string());
        self.update(|s| {
            let id = s.canvas_ops.len() as u64 + 1;
            s.canvas_ops.push(CanvasOp { id, op: op.into(), kind: kind.into(), agent, url, option: None, by: by.into() });
        });
        Ok(format!("{op}ed a {kind} canvas in the user's window"))
    }

    /// Start an agent's trace (one per worker run, one per message to main).
    fn trace_start(&self, id: AgentId, name: &str, input: &str) {
        let (project, key, model) = {
            let s = self.state.lock().unwrap();
            let a = &s.agents[id];
            (s.name.clone(), a.key.clone(), a.decision.as_ref().map(|d| d.model.clone()))
        };
        let mut attrs = std::collections::BTreeMap::new();
        attrs.insert("backspace.project".into(), json!(project));
        attrs.insert("backspace.agent".into(), json!(key));
        if let Some(m) = model {
            attrs.insert("gen_ai.request.model".into(), json!(m));
        }
        let rec = crate::trace::Recorder::start(&format!("project:{project}"), &key, name, attrs, input);
        self.recs.lock().unwrap().insert(id, rec);
    }

    fn trace_event(&self, id: AgentId, e: &backspace_runner::Event) {
        if let Some(r) = self.recs.lock().unwrap().get_mut(&id) {
            r.on(e);
        }
    }

    /// Close an agent's trace: kept in `<data>/traces`, sent on if Settings
    /// → Tracing says so, and listed on the agent.
    fn trace_finish(&self, id: AgentId, error: Option<String>) {
        let Some(rec) = self.recs.lock().unwrap().remove(&id) else { return };
        let t = rec.finish(error);
        let data = crate::prefs::Prefs::data_dir();
        if crate::trace::save(&data, &t).is_ok() {
            self.agent(id, |a| a.traces.push(t.trace_id.clone()));
        }
        if let Some(cfg) = self.over.tracing.clone().filter(|c| !c.endpoint.is_empty()) {
            let http = self.http.clone();
            tokio::spawn(async move {
                let _ = crate::trace::export(&http, &cfg, &t).await;
            });
        }
    }

    /// Post on the board and note it in both agents' logs. `reply_to` names an
    /// earlier message, so a back-and-forth stays one conversation.
    fn post_board(&self, from: &str, to: &str, text: &str, reply_to: Option<usize>) -> Result<()> {
        let (m, ids) = {
            let mut s = self.state.lock().unwrap();
            let m = crate::board::reply(&mut s, from, to, text, reply_to)?;
            let ids: Vec<(AgentId, bool)> = s
                .agents
                .iter()
                .filter(|a| {
                    a.key == from
                        || a.key == to
                        || (to == "all" && a.key != from)
                        // A reply to someone else's conversation: the parent's
                        // sender is in it too, so they see the answer.
                        || reply_to.is_some_and(|id| {
                            s.board.iter().any(|p| p.id == id && p.from == a.key)
                        })
                })
                .map(|a| (a.id, a.key == from))
                .collect();
            (m, ids)
        };
        for (id, sender) in ids {
            let line = if sender {
                format!("→ {}: {}", m.to, m.text)
            } else {
                format!("← {}: {}", m.from, m.text)
            };
            self.log(id, LogKind::System, line);
        }
        self.touch();
        Ok(())
    }

    fn isolated(&self) -> bool {
        self.cfg.orchestrator.isolation == Isolation::Worktree
    }

    fn can_spawn(&self, depth: usize) -> bool {
        depth < self.cfg.orchestrator.max_depth
    }

    /// An agent's directory, its commands run in the sandbox (M6): writes
    /// only there, Backspace's folder and credentials hidden, the policy and
    /// the sealed tests read-only.
    fn workspace(&self, dir: &Path) -> Workspace {
        let mut profile = crate::sandbox::Profile::agent(&self.root, dir, &self.cfg.sandbox);
        self.lock_sealed(&mut profile, dir);
        self.jailed(dir, profile)
    }

    /// Rampart's own shell: its baseline checkout read-only, no network.
    fn rampart_workspace(&self, dir: &Path) -> Workspace {
        let mut profile = crate::sandbox::Profile::rampart(&self.root, dir, &self.cfg.sandbox);
        profile.read_only.push(dir.to_path_buf());
        self.jailed(dir, profile)
    }

    /// Where a submitted suite is vetted on the baseline: the checkout
    /// writable (tests may build), still no network.
    fn vetting_workspace(&self, dir: &Path) -> Workspace {
        self.jailed(dir, crate::sandbox::Profile::rampart(&self.root, dir, &self.cfg.sandbox))
    }

    fn jailed(&self, dir: &Path, profile: crate::sandbox::Profile) -> Workspace {
        let jail = crate::sandbox::Jail { sandbox: self.sandbox.clone(), profile };
        Workspace::new(dir.to_path_buf(), Duration::from_secs(self.cfg.orchestrator.bash_timeout_secs)).jailed(Arc::new(jail))
    }

    /// Sealed tests are read-only inside the sandbox too.
    fn lock_sealed(&self, profile: &mut crate::sandbox::Profile, dir: &Path) {
        if let Some(seal) = &self.state.lock().unwrap().rampart.seal {
            profile.read_only.extend(seal.files.iter().map(|f| dir.join(&f.path)));
        }
    }

    /// Rampart gets a shell only where the sandbox isolates it (M5 decision 2).
    fn rampart_shell(&self) -> bool {
        self.sandbox.mode != crate::sandbox::SandboxMode::Off && self.sandbox.backend.isolates() && self.sandbox.backend.blocks_network()
    }

    /// Where an agent's work lives, and the branch it is on.
    fn home(&self, id: AgentId) -> (PathBuf, String) {
        let s = self.state.lock().unwrap();
        let a = &s.agents[id];
        (
            a.worktree.clone().unwrap_or_else(|| self.root.clone()),
            a.branch.clone().unwrap_or_else(|| self.base_branch.clone()),
        )
    }

    fn system_prompt(&self, kind: AgentKind, depth: usize, decision: &Decision) -> String {
        let remaining = self
            .cfg
            .orchestrator
            .max_subagents
            .saturating_sub(self.state.lock().unwrap().subagent_count());
        let wf = &self.cfg.workflow;
        let mut s = match kind {
            AgentKind::Main => format!(
                include_str!("prompts/main.md"),
                remaining = remaining,
                grill = if wf.grill {
                    "Before planning, grill the user following the `grilling` skill: rounds of numbered questions, each with your recommended answer, so they can reply \"go\" to accept all. Stop as soon as the frontier is empty; do not re-ask what the goal already answers."
                } else {
                    "Do not interview the user; make reasonable decisions and state them in PLAN.md."
                },
                plan = if wf.plan_approval && !self.cfg.orchestrator.auto_approve {
                    "create_tickets blocks until the user approves the batch; if they reject it, revise and call it again."
                } else {
                    "Tickets are ready as soon as you create them."
                },
            ),
            AgentKind::Worker => include_str!("prompts/worker.md").to_string(),
            AgentKind::Triage => include_str!("prompts/triage.md").to_string(),
            AgentKind::Scout => SCOUT_PROMPT.to_string(),
            AgentKind::Rampart => crate::rampart::PROMPT.to_string(),
        };
        if matches!(kind, AgentKind::Main | AgentKind::Worker) {
            s.push_str(&self.team_notes());
        }
        if kind == AgentKind::Worker && self.can_spawn(depth) {
            s.push_str("\n\n");
            s.push_str(&format!(
                include_str!("prompts/manager.md"),
                remaining = remaining,
                depth = depth,
                max_depth = self.cfg.orchestrator.max_depth
            ));
        }
        s.push_str(&format!(
            "\n\nYou are running on {} at {} effort.\n\n# Skills\n\nLoad any of these with the `skill` tool when it fits the task.\n{}\n\n{ADAPTER}",
            decision.model,
            decision.effort,
            self.skills.index_where(|n| self.gateway.skill_allowed(n))
        ));
        let injected = match kind {
            AgentKind::Main => &wf.main_skills,
            AgentKind::Worker => &wf.worker_skills,
            AgentKind::Triage => &wf.triage_skills,
            AgentKind::Scout => &wf.triage_skills,
            AgentKind::Rampart => &wf.triage_skills,
        };
        for name in injected {
            if name == "grilling" && !wf.grill {
                continue;
            }
            if !self.gateway.skill_allowed(name) {
                continue;
            }
            if let Some(body) = self.skills.read(name, None) {
                s.push_str(&format!("\n\n# Skill: {name}\n\n{body}"));
            }
        }
        if let Some(m) = &self.memory {
            s.push_str("\n\n");
            s.push_str(m);
        }
        if let Some(md) = &self.agents_md {
            s.push_str("\n\n# Project instructions (AGENTS.md)\n\n");
            s.push_str(md);
        }
        s
    }

    /// How the lead and workers use the advisor and scouts, appended to
    /// their brief. The same text goes to agents in CLIs (cli_team_notes).
    fn team_notes(&self) -> String {
        let mut s = String::new();
        if let Some(a) = &self.cfg.advisor.model {
            s.push_str(&format!("\n\n# Your advisor\n\nA stronger model ({a}) is on call through the `advisor` tool; it reads this whole conversation. Consult it at three moments and stay on your own otherwise:\n- before a plan locks (before create_tickets, or before a large change): does it miss auth invariants, schema contracts or edge cases?\n- when the same check or error fails twice: is this the root cause, or a rabbit hole?\n- before you call it done (submit_deliverable): did the full diff break anything or skip a pre-flight rule?\nNever for routine steps."));
        }
        s.push_str(&format!("\n\n# Scouts\n\nFor looking things up (which files matter, how an API works, what the docs say), send scouts with the `scout` tool: up to {} small fast read-only agents in parallel, each returning a short summary. It is cheaper than reading a lot yourself.", self.cfg.advisor.scouts.max(1)));
        s
    }

    /// Workers start at most at the configured caps; escalation lifts them.
    fn cap_start(&self, d: &mut Decision) {
        let esc = &self.cfg.escalation;
        let before = format!("{} @ {}", d.model, d.effort);
        if d.effort > esc.start_max_effort {
            d.effort = esc.start_max_effort;
        }
        let tier = self.cfg.model(&d.model).map(|m| m.tier).unwrap_or(0);
        if tier > esc.start_max_tier && !d.source.contains("pinned") {
            let usable = self.cfg.usable_models();
            if let Some(m) = usable
                .iter()
                .filter(|m| m.tier <= esc.start_max_tier)
                .max_by(|a, b| {
                    a.tier
                        .cmp(&b.tier)
                        .then(b.output_usd_per_mtok.total_cmp(&a.output_usd_per_mtok))
                })
            {
                d.model = m.id.clone();
            }
        }
        let after = format!("{} @ {}", d.model, d.effort);
        if before != after {
            let note =
                format!("router asked for {before}; starting at {after}, escalating on evidence");
            d.note = Some(match d.note.take() {
                Some(n) => format!("{n}\n{note}"),
                None => note,
            });
        }
    }
}

// ------------------------------------------------------------------ agents

enum TurnEnd {
    Replied,
    Delivered(Deliverable),
}

struct Conversation {
    id: AgentId,
    kind: AgentKind,
    ticket: Option<String>,
    can_spawn: bool,
    /// The intake path this agent is on (research, one-shot), which limits its
    /// tools in code (`intake::allows`). None: not restricted.
    path: Option<TaskType>,
    ws: Workspace,
    initial: Decision,
    decision: Decision,
    system: String,
    messages: Vec<Message>,
    tools: Vec<ToolDef>,
    budget_warned_at: Option<usize>,
    turns_total: usize,
    recent_calls: Vec<String>,
}

/// The tools the main agent is offered on a restricted path: the full list
/// (plus the two the paths add) cut down to what `intake::allows` names. The
/// same function gates the calls, so what is offered and what runs agree.
fn tools_for_path(path: TaskType) -> Vec<ToolDef> {
    let mut tools = tools_for(AgentKind::Main, true);
    tools.extend([intake::list_tool(), intake::submit_report_tool()]);
    tools.retain(|t| intake::allows(path, t.name));
    tools
}

/// The brief on a restricted path: its own, not the planner's.
fn path_system(path: TaskType, d: &Decision) -> String {
    let body = match path {
        TaskType::Research => intake::RESEARCH_PROMPT,
        TaskType::OneShot => intake::ONE_SHOT_PROMPT,
        TaskType::Long => unreachable!("the long path uses the planner's brief"),
    };
    format!("{body}\nYou are running on {} at {} effort.", d.model, d.effort)
}

fn tools_for(kind: AgentKind, can_spawn: bool) -> Vec<ToolDef> {
    let mut tools: Vec<ToolDef> = file_tools();
    if kind == AgentKind::Triage {
        tools.retain(|t| t.name == "read" || t.name == "bash");
        tools.push(skill_tool());
        tools.push(triage_tool());
        return tools;
    }
    if kind == AgentKind::Scout {
        tools.retain(|t| t.name == "read" || t.name == "bash");
        return tools;
    }
    if kind == AgentKind::Rampart {
        // Read its baseline checkout and submit a suite: nothing else (§7.1).
        tools.retain(|t| t.name == "read");
        tools.push(intake::list_tool());
        tools.push(submit_ramparts_tool());
        return tools;
    }
    tools.push(skill_tool());
    if can_spawn {
        tools.extend([create_tickets_tool(), work_tickets_tool(), revise_tool()]);
    }
    tools.push(scout_tool());
    tools.extend(canvas_tools());
    tools.push(show_options_tool());
    tools.push(produce_tool());
    tools.push(file_ticket_tool());
    tools.extend(board_tools());
    tools.extend(colony_tools());
    tools.push(deliver_tool());
    tools
}

/// The tools that give an agent a machine of its own (crates/colony).
///
/// Driven through visor-core's JSON CLI (docs/COLONY.md). Only offered when
/// visor-core can be found, so an agent is never handed a tool that cannot
/// work on this machine.
pub(crate) fn colony_tools() -> Vec<ToolDef> {
    if backspace_colony::VisorCli::discover().is_err() {
        return Vec::new();
    }
    backspace_colony::to_tools()
        .into_iter()
        .filter_map(|t| {
            Some(ToolDef {
                name: crate::provider::leak(t["name"].as_str()?),
                description: crate::provider::leak(t["description"].as_str()?),
                schema: t["schema"].clone(),
            })
        })
        .collect()
}

pub(crate) fn scout_tool() -> ToolDef {
    ToolDef {
        name: "scout",
        description: "Send fast read-only scouts (a small model) to look things up in parallel: which files matter, how something works, what the docs or specs say. Each task gets its own scout and comes back as a short summary.",
        schema: json!({"type": "object", "properties": {"tasks": {"type": "array", "items": {"type": "string"}, "description": "one question per scout, specific enough to answer alone"}}, "required": ["tasks"]}),
    }
}

/// Opening and closing canvases in the user's window: a browser on the dev
/// server you started, your worktree's files, someone's session.
pub(crate) fn canvas_tools() -> Vec<ToolDef> {
    let props = json!({
        "kind": {"type": "string", "enum": ["browser", "files", "agent", "diagram", "docs", "board"], "description": "browser: a web page (give url); files: a worktree; agent: an agent's session; diagram: the review; docs: PLAN.md; board: team chat"},
        "url": {"type": "string", "description": "for browser, e.g. http://localhost:3000"},
        "agent": {"type": "string", "description": "for files and agent: whose (an agent key); default yourself"}
    });
    vec![
        ToolDef {
            name: "open_canvas",
            description: "Open a canvas in the user's window so they can watch something: your dev server in a browser, your files, a session. Use it when seeing it helps the user; not for routine steps.",
            schema: json!({"type": "object", "properties": props, "required": ["kind"]}),
        },
        ToolDef {
            name: "close_canvas",
            description: "Close a canvas you opened (same kind and url or agent) when it is no longer useful.",
            schema: json!({"type": "object", "properties": props, "required": ["kind"]}),
        },
    ]
}

/// Recording a thing the answer is about (artifact.rs): the diff just written,
/// a screenshot, a table, a document. It is addressable afterwards, so the
/// user's shell draws it under the session instead of the agent transcribing it.
pub(crate) fn produce_tool() -> ToolDef {
    ToolDef {
        name: "produce",
        description: "Record something you produced so the user sees it as a thing, not as text in your reply. Use it for a diff you wrote (`kind: \"diff\"`, `body` or `path`, plus `stat`), a screenshot (`image`, a `path` in the project or a `data` URL), a document (`document`, `body` or `path`), a table (`table`, `columns` and `rows`), or — after show_options — the set you are waiting on (`options`, the set's id). One call per artifact. It is shown under your session and referred to by its id; it does not replace telling the user what you did." ,
        schema: json!({"type": "object", "properties": {
            "kind": {"type": "string", "enum": ["diff", "image", "options", "trace", "document", "table"], "description": "what this is"},
            "title": {"type": "string", "description": "what the user reads, e.g. \"t-3: rate limit the login route\""},
            "ticket": {"type": "string", "description": "the ticket key this belongs to, if any"},
            "path": {"type": "string", "description": "a file in the project, for image and document"},
            "body": {"type": "string", "description": "inline text: a diff, a document, a trace excerpt"},
            "data": {"type": "string", "description": "a data: URL, for image"},
            "stat": {"type": "string", "description": "for diff: git diff --stat, one line per file"},
            "columns": {"type": "array", "items": {"type": "string"}, "description": "for table: the header"},
            "rows": {"type": "array", "items": {"type": "array", "items": {"type": "string"}}, "description": "for table: the cells, one array per row"},
            "options": {"type": "string", "description": "for options: the id show_options gave you"}
        }, "required": ["kind"]}),
    }
}


/// Showing the user visual options to choose between (options.rs). The tool
/// opens a canvas and waits: the user's pick is its result.
pub(crate) fn show_options_tool() -> ToolDef {
    ToolDef {
        name: "show_options",
        description: "Ask the user to choose between a few options and wait for the answer: a multiple-choice question (text-only variants), or visual variants — designs, layouts, a before/after — each with `image` (a screenshot you wrote in the project) or `url` (a live page) the user can open full size. Give each variant a label and a one-line note on what it costs or gives up; mark the one you recommend with `recommended: true` (at most one). The title is the question. Their pick comes back as this tool's result (empty if they dismissed it). Use it for a decision that changes the goal or blocks your work; not for routine steps.",
        schema: json!({"type": "object", "properties": {
            "title": {"type": "string", "description": "The question, e.g. \"How should onboarding handle old chats?\""},
            "note": {"type": "string", "description": "One or two lines on the set as a whole"},
            "variants": {"type": "array", "minItems": 2, "maxItems": 6, "items": {
                "type": "object",
                "properties": {
                    "id": {"type": "string", "description": "short id, e.g. \"now\", \"a\", \"b\""},
                    "label": {"type": "string", "description": "what the user reads under the thumbnail"},
                    "note": {"type": "string", "description": "one line on what this variant does"},
                    "image": {"type": "string", "description": "a screenshot file in the project"},
                    "url": {"type": "string", "description": "or a live page to show"},
                    "recommended": {"type": "boolean", "description": "true on the one variant you recommend"}
                },
                "required": ["label"]
            }}
        }, "required": ["title", "variants"]}),
    }
}

/// One Colony tool call: the agent's machine of its own (crates/colony).
///
/// The registry lives in the data dir, so every project and every restart sees
/// the same workspaces. This is synchronous on purpose: visor-core is a local
/// process, and a create/exec is the agent waiting for its own computer.
fn colony_tool(name: &str, input: &Value) -> Result<String> {
    let exe = backspace_colony::VisorCli::discover()
        .map_err(|e| anyhow!("no visor-core on this machine: {e:#}"))?;
    // shortcut: always WSL, the fast provider; honour `provider` from the
    // caller. Hyper-V needs an elevated host, which a tool call cannot ask for.
    let provider = match input["provider"].as_str() {
        Some("hyperv") => backspace_colony::ProviderKind::Hyperv,
        _ => backspace_colony::ProviderKind::Wsl,
    };
    let dir = crate::prefs::Prefs::data_dir().join("colony");
    let mut colony = backspace_colony::Colony::with_backend(&dir, provider, exe)?;
    match name {
        "colony_list" => {
            let ws = colony.list()?;
            Ok(serde_json::to_string_pretty(&ws)?)
        }
        "colony_status" => {
            let ws = colony.status(input["name"].as_str().unwrap_or(""))?;
            Ok(serde_json::to_string_pretty(&ws)?)
        }
        "colony_create" => {
            let spec = backspace_colony::CreateSpec {
                name: input["name"].as_str().unwrap_or("").to_string(),
                provider,
                os: input["os"].as_str().unwrap_or("ubuntu-24.04").to_string(),
                cpus: input["cpus"].as_u64().unwrap_or(2) as u32,
                memory_mib: input["memory_mib"].as_u64().unwrap_or(4096) as u32,
                disk_gib: input["disk_gib"].as_u64().unwrap_or(20) as u32,
                ssh_key_path: input["ssh_key_path"].as_str().map(String::from),
                packages: input["packages"]
                    .as_array()
                    .map(|a| a.iter().filter_map(|p| p.as_str().map(String::from)).collect())
                    .unwrap_or_default(),
                task: input["task"].as_str().map(String::from),
            };
            let ws = colony.create(&spec)?;
            Ok(format!(
                "created workspace `{}` ({}, {})\n{}",
                ws.name,
                ws.provider,
                ws.os,
                backspace_colony::chat_prompt(&ws)
            ))
        }
        "colony_destroy" => {
            colony.delete(input["name"].as_str().unwrap_or(""))?;
            Ok("destroyed".into())
        }
        "colony_exec" => {
            let ws = input["name"].as_str().unwrap_or("");
            let argv: Vec<String> = input["command"]
                .as_array()
                .map(|a| a.iter().filter_map(|c| c.as_str().map(String::from)).collect())
                .unwrap_or_default();
            if argv.is_empty() {
                bail!("`command` must be argv, e.g. [\"bash\", \"-lc\", \"uname -a\"]");
            }
            let out = colony.exec(ws, &argv)?;
            Ok(format!(
                "exit {}\n--- stdout ---\n{}--- stderr ---\n{}",
                out.code,
                truncate(&out.stdout, 20_000),
                truncate(&out.stderr, 8_000)
            ))
        }
        other => bail!("unknown colony tool {other}"),
    }
}

fn board_tools() -> Vec<ToolDef> {
    vec![
        ToolDef {
            name: "list_agents",
            description: "The agents on this project: key, title, status, and the model or CLI running them.",
            schema: json!({"type": "object", "properties": {}}),
        },
        ToolDef {
            name: "send_message",
            description: "Message another agent by key, `main` (the lead) or `all`, whichever model or CLI runs it. Coordinate interfaces, shared files, or ask whoever owns something. Give `reply_to` the id of the message you are answering (`read_messages` shows it) to keep a back-and-forth in one conversation. Replies arrive in your next turn.",
            schema: json!({"type": "object", "properties": {
                "to": {"type": "string"},
                "text": {"type": "string"},
                "reply_to": {"type": "integer", "description": "id of the message this answers (the `#n` in read_messages)"}
            }, "required": ["to", "text"]}),
        },
        ToolDef {
            name: "dm",
            description: "A direct, one-to-one message to one agent — the same as send_message with a `to`, but never a broadcast. Use it when the exchange is between the two of you.",
            schema: json!({"type": "object", "properties": {"to": {"type": "string"}, "text": {"type": "string"}, "reply_to": {"type": "integer"}}, "required": ["to", "text"]}),
        },
        ToolDef {
            name: "read_conversation",
            description: "Everything you and one other agent have said to each other, oldest first. Use it before answering instead of guessing what was already agreed.",
            schema: json!({"type": "object", "properties": {"with": {"type": "string", "description": "the other agent's key"}}, "required": ["with"]}),
        },
        ToolDef {
            name: "read_messages",
            description: "New messages to you or to everyone, each with its id. They also arrive on their own at the start of a turn.",
            schema: json!({"type": "object", "properties": {}}),
        },
        note_tool(),
    ]
}

pub(crate) fn note_tool() -> ToolDef {
    ToolDef {
        name: "leave_note",
        description: "Note one thing you learned that later sessions should know: a decision, a constraint, a fact about this codebase that cost you time to find. One line, no secrets, not things that are obvious from the code. It goes up to whoever assigned your work when it is accepted; the Librarian decides what is kept.",
        schema: json!({"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}),
    }
}

/// Add a note unless the list already says the same thing.
fn add_note(list: &mut Vec<FieldNote>, n: FieldNote) -> bool {
    if list.iter().any(|x| crate::memory::similar(&x.text, &n.text)) {
        return false;
    }
    list.push(n);
    true
}

async fn main_loop(inner: Arc<Inner>, mut inbox: mpsc::UnboundedReceiver<String>) {
    let mut convo: Option<Conversation> = load_main(&inner);
    while let Some(text) = inbox.recv().await {
        inner.ledger.lock().unwrap().human_typed(text.chars().count());
        inner.log(MAIN, LogKind::User, text.clone());
        inner.set_status(MAIN, AgentStatus::Running);
        inner.trace_start(MAIN, "turn · main", &text);
        let turn = async {
            // Intake (intake.rs): before any planning, classify the task and
            // ask when unsure. Off unless `[intake] enabled`.
            let mut text = text;
            let mut known = None;
            if inner.cfg.intake.enabled && inner.state.lock().unwrap().intake.path.is_none() {
                match intake_step(&inner, &text) {
                    Intake::Asked => return Ok(TurnEnd::Replied),
                    Intake::Go { text: t, path, triage } => {
                        text = t;
                        known = triage;
                        if path != TaskType::Long {
                            // Research and one-shot start clean: the planner's
                            // conversation, tools and CLI session are not theirs.
                            convo = None;
                            inner.update(|s| s.planner_session = None);
                        }
                    }
                }
            }
            let path = inner.state.lock().unwrap().intake.path;
            // The planning stage (M4): the message after a spec was put to the
            // user is their answer, read in code before the planner sees it.
            if path == Some(TaskType::Long) {
                let (cmds, spec) = {
                    let p = &inner.state.lock().unwrap().planning;
                    (p.awaiting_commands, p.awaiting_yes)
                };
                let suite = inner.state.lock().unwrap().rampart.awaiting_yes;
                if cmds {
                    text = commands_answer(&inner, &text);
                } else if spec {
                    text = spec_answer(&inner, &text);
                } else if suite {
                    text = suite_answer(&inner, &text).await;
                }
            }
            if let (Some(p @ (TaskType::Research | TaskType::OneShot)), true) = (path, inner.planner.is_some()) {
                // Neither restricted path can be kept to its rules in a coding
                // CLI: it has its own file and shell tools, and nothing in code
                // gates them (that is M6's sandbox). Whether the path came from
                // the classifier, from the user's answer or from saved state, it
                // does not run: no launch, no spend, nothing created, nothing
                // left half-started, and it is not turned into a long task.
                inner.update(|s| s.intake = Default::default());
                inner.save();
                bail!("{}", intake::cli_refusal(p));
            }
            if let Some(cli) = inner.planner.clone() {
                return plan_on_cli(&inner, &cli, text).await.map(|_| TurnEnd::Replied);
            }
            // A conversation kept from a task on another path is not this task's
            // (Stop can end a research or one-shot task while the main agent is
            // idle, leaving its conversation behind in memory).
            let want = path.filter(|p| *p != TaskType::Long);
            if convo.as_ref().is_some_and(|c| c.path != want) {
                convo = None;
            }
            if convo.is_none() {
                let d = inner.router.route_with(AgentRole::Main, &text, "", known).await?;
                announce_route(&inner, MAIN, &d);
                inner.agent(MAIN, |a| a.brief = text.clone());
                convo = Some(main_convo(&inner, d, vec![], path));
            }
            let c = convo.as_mut().unwrap();
            match c.messages.last_mut() {
                // After a Stop the last message can be yours, unanswered.
                Some(m) if m.role == Role::User => m.content.push(Block::Text { text }),
                _ => c.messages.push(Message::user_text(text)),
            }
            drive(&inner, c).await
        };
        // Stop drops the turn where it is (and any agents it was waiting on
        // are stopped by `stop`).
        let next;
        let res = tokio::select! {
            r = turn => Some(r),
            _ = inner.stop_main.notified() => None,
        };
        match res {
            Some(Ok(TurnEnd::Delivered(d))) => {
                inner.agent(MAIN, |a| a.deliverable = Some(d));
                // A research or one-shot task is over: its next message is a new
                // task. Released before the status changes, so whoever sees the
                // task delivered also sees its path gone.
                if end_restricted_path(&inner) {
                    convo = None;
                }
                next = AgentStatus::Approved;
                inner.trace_finish(MAIN, None);
            }
            Some(Ok(TurnEnd::Replied)) => {
                next = AgentStatus::Idle;
                inner.trace_finish(MAIN, None);
            }
            Some(Err(e)) => {
                inner.log(MAIN, LogKind::Error, format!("{e:#}"));
                next = AgentStatus::Idle;
                inner.trace_finish(MAIN, Some(format!("{e:#}")));
            }
            None => {
                if let Some(c) = convo.as_mut() {
                    close_open_calls(c);
                }
                inner.planner_queue.lock().unwrap().clear();
                inner.log(MAIN, LogKind::System, "stopped by you");
                // Stop is how a research or one-shot task is given up: the next
                // message is asked about afresh. (A long task keeps its conversation.)
                if end_restricted_path(&inner) {
                    convo = None;
                }
                next = AgentStatus::Idle;
                inner.trace_finish(MAIN, Some("stopped".into()));
            }
        }
        // Saved before the status changes: whoever sees the lead idle (and may
        // Stop it, which deletes a restricted task's saved conversation) must
        // not have this save land after them.
        if let Some(c) = &convo {
            save_main(&inner, c);
        }
        inner.set_status(MAIN, next);
        emit_metrics(&inner);
    }
}

enum Intake {
    /// The user was asked which kind of task this is; nothing else runs.
    Asked,
    Go { text: String, path: TaskType, triage: Option<crate::decision::Triage> },
}

/// One message through intake (intake.rs): the first message of a task is
/// classified, and an unsure one (or the reply to the question) is handled
/// here, with no model call. What comes back is either "I asked" or the path
/// the task goes down, saved with the project.
fn intake_step(inner: &Arc<Inner>, text: &str) -> Intake {
    let pending = inner.state.lock().unwrap().intake.pending.clone();
    // A planner in a coding CLI can only run the long path, so that is all the
    // question offers (the others are refused before the CLI starts).
    let paths = intake::Paths::for_planner(inner.planner.is_some());
    let next = match &pending {
        Some(p) => intake::answer_in(p, text, inner.cfg.intake.max_asks, paths),
        None => intake::first_in(text, inner.router.classify(text), paths),
    };
    match next {
        intake::Next::Ask(p, question) => {
            inner.update(|s| s.intake.pending = Some(p));
            inner.log(MAIN, LogKind::Assistant, question);
            inner.save();
            Intake::Asked
        }
        intake::Next::Go { text, path, triage, note } => {
            inner.update(|s| s.intake = intake::IntakeState { path: Some(path), pending: None, spec_key: None });
            let why = match (&note, triage) {
                (Some(n), _) => format!(" ({n})"),
                (None, Some(crate::decision::Triage::Confident { p, .. })) => format!(" ({:.0}% sure)", p * 100.0),
                _ => String::new(),
            };
            inner.log(MAIN, LogKind::System, format!("intake: {} path{why}", intake::label(path)));
            inner.save();
            Intake::Go { text, path, triage }
        }
    }
}

/// A research or one-shot task ends (delivered, or stopped): clear its path
/// and its saved conversation so the next message is a new task. True when it
/// was one. The long path is left alone.
fn end_restricted_path(inner: &Inner) -> bool {
    let ended = matches!(inner.state.lock().unwrap().intake.path, Some(TaskType::Research | TaskType::OneShot));
    if ended {
        inner.update(|s| s.intake = Default::default());
        let _ = std::fs::remove_file(inner.root.join(".backspace/main.json"));
        inner.save();
    }
    ended
}

/// Append the §3.4 metrics so far to `.backspace/metrics.jsonl`, one line per
/// call, written when a main-agent turn ends and when a ticket settles.
fn emit_metrics(inner: &Inner) {
    let line = match serde_json::to_string(&inner.ledger.lock().unwrap().metrics()) {
        Ok(l) => l,
        Err(_) => return,
    };
    let dir = inner.root.join(".backspace");
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("metrics.jsonl")) {
        use std::io::Write;
        let _ = writeln!(f, "{line}");
    }
}

/// The main agent's conversation, on an API model.
///
/// `path` is the intake path the task is on. Research and one-shot get their
/// own brief and a tool list cut down by `intake::allows`; the long path (and
/// no path, with intake off) is the planner as it always was.
fn main_convo(inner: &Inner, d: Decision, messages: Vec<Message>, path: Option<TaskType>) -> Conversation {
    let restricted = path.filter(|p| *p != TaskType::Long);
    Conversation {
        id: MAIN,
        kind: AgentKind::Main,
        ticket: None,
        can_spawn: true,
        path: restricted,
        ws: inner.workspace(&inner.run_dir),
        initial: d.clone(),
        system: match (restricted, path) {
            (Some(p), _) => path_system(p, &d),
            // The long path plans first (M4): the brief says how.
            (None, Some(TaskType::Long)) => format!("{}\n\n{}", inner.system_prompt(AgentKind::Main, 0, &d), crate::planning::PROMPT),
            (None, _) => inner.system_prompt(AgentKind::Main, 0, &d),
        },
        decision: d,
        messages,
        tools: match (restricted, path) {
            (Some(p), _) => tools_for_path(p),
            (None, Some(TaskType::Long)) => {
                let mut t = tools_for(AgentKind::Main, true);
                t.push(crate::planning::submit_spec_tool());
                t
            }
            (None, _) => tools_for(AgentKind::Main, true),
        },
        budget_warned_at: None,
        turns_total: 0,
        recent_calls: vec![],
    }
}

/// A turn cut off mid tool call leaves calls without results, which the
/// model's API rejects next time: answer them as stopped.
fn close_open_calls(c: &mut Conversation) {
    let Some(last) = c.messages.last() else { return };
    if last.role != Role::Assistant {
        return;
    }
    let blocks: Vec<Block> = last
        .content
        .iter()
        .filter_map(|b| match b {
            Block::ToolUse { id, .. } => Some(Block::ToolResult { tool_use_id: id.clone(), content: "stopped by the user".into(), is_error: true }),
            _ => None,
        })
        .collect();
    if !blocks.is_empty() {
        c.messages.push(Message { role: Role::User, content: blocks });
    }
}

/// The main agent's conversation survives a restart.
fn save_main(inner: &Inner, c: &Conversation) {
    let v = json!({"decision": c.decision, "messages": c.messages});
    let _ = std::fs::write(inner.root.join(".backspace/main.json"), v.to_string());
}

fn load_main(inner: &Inner) -> Option<Conversation> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(inner.root.join(".backspace/main.json")).ok()?).ok()?;
    let d: Decision = serde_json::from_value(v["decision"].clone()).ok()?;
    let messages: Vec<Message> = serde_json::from_value(v["messages"].clone()).ok()?;
    let path = inner.state.lock().unwrap().intake.path;
    let mut c = main_convo(inner, d, messages, path);
    close_open_calls(&mut c);
    Some(c)
}

/// One message to a planner that lives in a coding CLI. It plans with
/// Backspace's tools over MCP; approvals and dispatches outlast a tool call,
/// so they are queued and run after its turn, and what came of them is its
/// next prompt (on the same session) until it answers without asking for
/// anything.
async fn plan_on_cli(inner: &Arc<Inner>, cli: &str, text: String) -> Result<()> {
    // The planner CLI is a model choice like any other: its id is the config entry that runs it.
    let model = planner_entry(inner, cli).unwrap_or(cli);
    inner.gateway.check_model(GateRole::Orchestration, model)?;
    let pin = cli_model(inner, MAIN, GateRole::Orchestration, model)?;
    let bin = crate::harnesses::which(crate::harnesses::bin_for(cli))
        .ok_or_else(|| anyhow!("`{cli}` is not installed on this machine"))?;
    let mut prompt = text;
    loop {
        let session = inner.state.lock().unwrap().planner_session.clone();
        let system = session.is_none().then(|| planner_system(inner));
        let admitted = admit_cli(inner, MAIN, model).await?;
        let (_, sid) = run_cli_turn(inner, MAIN, GateRole::Orchestration, pin.as_deref(), cli, &bin, &inner.run_dir.clone(), &prompt, session.as_deref(), system.as_deref(), &crate::gateway::Authorization::Reserved(&admitted)).await?;
        drop(admitted);
        if sid.is_some() {
            inner.update(|s| s.planner_session = sid);
            inner.save();
        }
        let actions = std::mem::take(&mut *inner.planner_queue.lock().unwrap());
        if actions.is_empty() {
            return Ok(());
        }
        let mut out = Vec::new();
        for a in actions {
            out.push(match a {
                PlanAction::Approve(keys) => approve_plan(inner, MAIN, keys).await,
                PlanAction::Dispatch(keys) => work_tickets(inner, MAIN, &json!({ "keys": keys }))
                    .await
                    .unwrap_or_else(|e| format!("work_tickets failed: {e:#}")),
            });
        }
        prompt = out.join("\n\n");
        inner.log(MAIN, LogKind::ToolResult, prompt.clone());
    }
}

/// The advisor and scouts as a CLI agent has them (Claude Code: `--advisor`
/// and the `scout` subagent).
fn cli_team_notes(inner: &Inner) -> String {
    let a = &inner.cfg.advisor;
    if a.cli.is_none() && a.cli_scouts.is_none() {
        return String::new();
    }
    "\n\n# Advisor and scouts\n\nIf you have an advisor tool, consult it at three moments only: before a plan locks, when the same check or error fails twice, and before you call the work done. For discovery (which files matter, what the docs say), send the `scout` subagent, several in parallel, rather than reading a lot yourself.".to_string()
}

/// The planner's brief in a CLI: the API planner's, plus how its tools work there.
fn planner_system(inner: &Inner) -> String {
    let d = Decision {
        model: "cli".into(),
        effort: inner.cfg.router.main_min_effort,
        source: "pinned".into(),
        confidence: 1.0,
        router_cost_usd: 0.0,
        cost_settled: false,
        note: None,
        triage: None,
    };
    let mut s = format!(
        "{}{}\n\n# Your tools here\n\nYou run inside a coding CLI. Backspace's planning tools are MCP tools named `create_tickets` and `work_tickets` (server `backspace`). Both return at once: after calling either, end your turn with a one-line note. The user's verdict on a plan, or each ticket's result, comes back as your next message. Do not build the tickets yourself; agents do that on their own branches, and their accepted work is merged into this checkout (branch `{}`), where you can read and verify it.",
        inner.system_prompt(AgentKind::Main, 0, &d),
        cli_team_notes(inner),
        inner.base_branch
    );
    // The long path plans first (M4); in a CLI the tool is the MCP `submit_spec`.
    if inner.state.lock().unwrap().intake.path == Some(TaskType::Long) {
        s.push_str(&format!("\n\n{}\n\nHere `submit_spec` is an MCP tool on the same server; like the others it returns at once.", crate::planning::PROMPT));
    }
    s
}

fn announce_route(inner: &Inner, id: AgentId, d: &Decision) {
    let mut msg = format!("routed by {} → {} @ {}", d.source, d.model, d.effort);
    if d.confidence > 0.0 {
        msg.push_str(&format!(" ({:.0}% confident)", d.confidence * 100.0));
    }
    if let Some(n) = &d.note {
        msg.push_str(&format!("\n{n}"));
    }
    inner.log(id, LogKind::System, msg);
    inner.update(|s| {
        // A Jev call's cost was already added when its hold was given back.
        if !d.cost_settled {
            s.router_cost_usd += d.router_cost_usd;
            s.total_cost_usd += d.router_cost_usd;
        }
        s.agents[id].decision = Some(d.clone());
    });
    // A settled call's cost reached the ledger with the books, in the same step.
    if !d.cost_settled {
        inner.ledger.lock().unwrap().record_decision(d.router_cost_usd);
    }
}

/// One rung up: more effort while the model has headroom below `high`, then
/// the cheapest stronger model, then more effort. Workers only.
fn escalate(inner: &Inner, c: &mut Conversation, reason: &str) -> bool {
    if c.kind != AgentKind::Worker {
        return false;
    }
    // Sealed-test failures climb by §7.4 alone: cheap retries until a
    // trigger, then one frontier call (rampart.rs).
    if reason == crate::rampart::SEALED_FAILED {
        return sealed_escalate(inner, c);
    }
    // Under a seal the rest of the ladder stays on cheap rungs: the frontier
    // is reached only through §7.4.
    let sealed = {
        let s = inner.state.lock().unwrap();
        s.rampart.seal.is_some() && c.ticket.as_ref().is_some_and(|k| s.rampart.tickets.contains(k))
    };
    let steps = inner.state.lock().unwrap().agents[c.id].escalations.len();
    if steps >= inner.cfg.escalation.max_steps {
        inner.log(
            c.id,
            LogKind::System,
            format!("{reason}; escalation limit ({steps}) reached"),
        );
        return false;
    }
    let Some(spec) = inner.cfg.model(&c.decision.model) else {
        return false;
    };
    let next_effort = Effort::from_index(c.decision.effort.index() + 1);
    let effort_moves = |upto: Effort| {
        c.decision.effort < upto
            && next_effort.clamp_to(&spec.efforts).is_some()
            && next_effort.clamp_to(&spec.efforts) != c.decision.effort.clamp_to(&spec.efforts)
    };
    let role = GateRole::of(c.kind, c.can_spawn);
    let stronger = inner
        .cfg
        .usable_models()
        .into_iter()
        .filter(|m| m.tier > spec.tier && !inner.cfg.router.exclude_sub.contains(&m.id))
        .filter(|m| !sealed || crate::ladder::class_of(m) < crate::ladder::ModelClass::Frontier)
        .filter(|m| inner.gateway.check_model(role, &m.id).is_ok())
        .min_by(|a, b| {
            a.tier
                .cmp(&b.tier)
                .then(a.output_usd_per_mtok.total_cmp(&b.output_usd_per_mtok))
        })
        .map(|m| m.id.clone());

    let old = format!("{} @ {}", c.decision.model, c.decision.effort);
    if effort_moves(Effort::High) {
        c.decision.effort = next_effort;
    } else if let Some(m) = stronger {
        c.decision.model = m;
        c.decision.effort = c.decision.effort.max(Effort::Medium);
    } else if effort_moves(Effort::Max) {
        c.decision.effort = next_effort;
    } else {
        inner.log(
            c.id,
            LogKind::System,
            format!("{reason}; already at the top of the ladder"),
        );
        return false;
    }
    let line = format!(
        "{old} → {} @ {} ({reason})",
        c.decision.model, c.decision.effort
    );
    inner.log(c.id, LogKind::System, format!("escalated: {line}"));
    let d = c.decision.clone();
    inner.agent(c.id, |a| {
        a.escalations.push(line);
        a.decision = Some(d);
    });
    if let Some(k) = &c.ticket {
        inner.ledger.lock().unwrap().task_escalated(k);
    }
    true
}

/// Drive an agent until it delivers, nudging it if it stops early.
async fn finish(inner: &Arc<Inner>, c: &mut Conversation) -> Result<Deliverable> {
    let tool = match c.kind {
        AgentKind::Triage => "triage_ticket",
        AgentKind::Rampart => "submit_ramparts",
        _ => "submit_deliverable",
    };
    for _nudge in 0..2 {
        match drive(inner, c).await? {
            TurnEnd::Delivered(d) => return Ok(d),
            TurnEnd::Replied => {
                let nudge = format!(
                    "You ended your turn without calling {tool}. Finish, then call {tool}."
                );
                inner.log(c.id, LogKind::System, nudge.clone());
                c.messages.push(Message::user_text(nudge));
            }
        }
    }
    bail!("agent stopped without calling {tool}")
}

/// A worker on a coding CLI: run it headless in the ticket's worktree, then
/// submit what it changed through the same commit / check / review / merge
/// path as any worker. Feedback (a failed check, a rejection, a merge
/// conflict) goes back to the CLI as the next prompt, resuming its session
/// where the CLI can.
///
/// `session` is the CLI's own session to answer in; None means "answer as the
/// agent record says", which is how a restart carries a worker on.
async fn finish_cli(
    inner: &Arc<Inner>,
    c: &mut Conversation,
    cli: &str,
    dir: &Path,
    brief: &str,
    session: Option<String>,
) -> Result<Deliverable> {
    let role = GateRole::of(c.kind, c.can_spawn);
    inner.gateway.check_model(role, &c.decision.model)?;
    let pin = cli_model(inner, c.id, role, &c.decision.model)?;
    let bin = crate::harnesses::which(crate::harnesses::bin_for(cli))
        .ok_or_else(|| anyhow!("`{cli}` is not installed on this machine"))?;
    inner.log(
        c.id,
        LogKind::System,
        format!(
            "handing this ticket to {cli} ({}) in {}",
            bin.display(),
            dir.display()
        ),
    );
    let me = inner.state.lock().unwrap().agents[c.id].key.clone();
    let exe = std::env::var("BACKSPACE_EXE")
        .ok()
        .or_else(|| {
            std::env::current_exe()
                .ok()
                .map(|p| p.display().to_string())
        })
        .unwrap_or_else(|| "backspace".into());
    let mut prompt = format!(
        "{brief}{}\n\n# How to work\n\nYou are one worker in a team; this directory is your own git worktree for this ticket. Make the change, run the project's tests or checks if it has any, and fix what fails. Do not commit or push: Backspace commits your work and sends it for review. When you are done, reply with a short summary of what you changed (its first line is the one-line summary), then end your reply with this record block, filled in, so the tickets that depend on yours know exactly what you did:\n\n```delivery\n{{\"checks_run\": [{{\"command\": \"cargo test\", \"result\": \"12 passed\", \"exit_status\": 0}}], \"assumptions\": [\"what you decided where the request or spec did not say\"], \"open_questions\": [\"what someone else should decide\"]}}\n```\n\nUse [] for a list with nothing in it.\n\n# Talking to the team\n\nOther agents work on other tickets at the same time, some on other models or CLIs. Your key is `{me}`. From your shell:\n- `{exe} msg agents` lists them\n- `{exe} msg send <key|main|all> \"text\"` messages one (or everyone)\n- `{exe} msg read` shows messages for you\nCheck messages before you finish, and tell others about interfaces or shared files you change.",
        cli_team_notes(inner)
    );
    // A reopened project: this worker already had a CLI session, so answer in
    // it (its own summary of what it had done is in the transcript the CLI
    // keeps). Starting a fresh one would redo work that is already on disk.
    let mut session: Option<String> =
        session.or_else(|| inner.state.lock().unwrap().agents[c.id].ses.clone());
    if session.is_some() {
        inner.log(
            c.id,
            LogKind::System,
            format!("resuming {cli}'s own session for this ticket"),
        );
    }
    for round in 0..4 {
        let admitted = admit_cli(inner, c.id, &c.decision.model).await?;
        let (summary, sid) =
            run_cli_turn(inner, c.id, role, pin.as_deref(), cli, &bin, dir, &prompt, session.as_deref(), None, &crate::gateway::Authorization::Reserved(&admitted)).await?;
        drop(admitted);
        session = sid.or(session);
        // Keep it in the agent's record as well: this is what survives a
        // restart, so a re-dispatched worker resumes instead of starting over.
        if let Some(sid) = session.clone() {
            inner.agent(c.id, |a| a.ses = Some(sid));
        }
        let (summary, record) = split_cli_delivery(&summary);
        let summary = if summary.trim().is_empty() {
            format!("{cli} finished without a summary")
        } else {
            summary
        };
        let mut input = record.filter(|r| r.is_object()).unwrap_or_else(|| json!({}));
        input["summary"] = json!(summary);
        match submit_as(inner, c, &input, Source::Cli).await? {
            ToolOutcome::Delivered(d, note) => {
                inner.log(c.id, LogKind::System, note);
                return Ok(d);
            }
            ToolOutcome::Failure(msg, reason) if reason == crate::rampart::SEALED_FAILED && cli_limit_reached(inner, c) => {
                inner.log(c.id, LogKind::System, format!("round {}: {}", round + 1, truncate(&msg, 400)));
                let why = handed_off(inner, c).unwrap_or_else(|| "the sealed tests still fail".into());
                bail!("{why}");
            }
            ToolOutcome::Failure(msg, _) | ToolOutcome::Text(msg) => {
                inner.log(
                    c.id,
                    LogKind::System,
                    format!("round {}: {}", round + 1, truncate(&msg, 400)),
                );
                prompt = msg;
                if session.is_none() {
                    prompt = format!("{brief}\n\n# Feedback on your last attempt\n\n{prompt}");
                }
            }
        }
    }
    bail!("{cli} did not get the ticket accepted in 4 rounds")
}

/// The config entry the planner runs as when it lives in the coding CLI `cli`: the one the person
/// picked (the settings override, then `pin_main`), then the worker pin and the stock entries
/// `pick_planner` falls back to, then the first entry on that CLI. The policy checks this entry, so
/// it has to be the one that runs and not merely the first that shares the CLI.
fn planner_entry<'a>(inner: &'a Inner, cli: &str) -> Option<&'a str> {
    let on_cli = |id: &str| inner.cfg.model(id).filter(|m| inner.cfg.cli_of(&m.id).and_then(|p| p.cli.as_deref()) == Some(cli)).map(|m| m.id.as_str());
    let picked = [inner.over.planner.as_deref(), inner.cfg.router.pin_main.as_deref(), inner.cfg.router.pin_sub.as_deref(), Some("claude-code"), Some("codex")];
    picked.into_iter().flatten().filter(|p| !p.is_empty()).find_map(on_cli).or_else(|| inner.cfg.models.iter().find_map(|m| on_cli(&m.id)))
}

/// What model a coding-CLI turn runs, decided before it starts. Under an enforced policy the entry
/// either pins a model, which is checked against the role's list and put on the command line
/// (`--model` for both, which the CLIs document as winning over their environment and settings), or pins
/// none, in which case the CLI runs whatever its own configuration selects and the turn is refused
/// unless `unpinned_cli_models` names the entry. Without an enforced policy nothing is pinned and the
/// CLI picks, as it always did, unless a list the person wrote says otherwise.
fn cli_model(inner: &Inner, id: AgentId, role: GateRole, entry: &str) -> Result<Option<String>> {
    let pin = if inner.gateway.enforced() { inner.cfg.cli_pin(entry) } else { None };
    inner.gateway.check_cli_model(entry, pin.is_some())?;
    match &pin {
        Some(m) => inner.gateway.check_model(role, m)?,
        None if inner.gateway.enforced() => inner.log(
            id,
            LogKind::System,
            format!("policy: `{entry}` pins no model, so its CLI runs the model its own configuration selects (accepted by [policy] unpinned_cli_models)"),
        ),
        None => {}
    }
    Ok(pin)
}

/// Whether the project's model lists allow a model that Backspace hands to a
/// coding CLI as its advisor or scout; if not, say so in the agent's log.
fn cli_helper_allowed(inner: &Inner, id: AgentId, what: &str, model: &str, role: GateRole) -> bool {
    match inner.gateway.check_model(role, model) {
        Ok(()) => true,
        Err(e) => {
            inner.log(id, LogKind::System, format!("Claude Code's {what} on `{model}` is left off: {e}"));
            false
        }
    }
}

/// Let a turn in a coding CLI start (see `Reservations::admit_cli`). A turn
/// that is refused only because another is still running on the same token
/// budget waits for it to end and asks again; any other refusal ends the worker.
async fn admit_cli(inner: &Arc<Inner>, id: AgentId, model: &str) -> Result<crate::gateway::Reservation> {
    let spec = inner.cfg.model(model).ok_or_else(|| anyhow!("routed to unknown model {model}"))?;
    let mut told = false;
    loop {
        // Subscribed before asking, so a release between the two is not missed.
        let released = inner.reservations.released().notified();
        tokio::pin!(released);
        released.as_mut().enable();
        match inner.reservations.admit_cli(spec, || scoped_lines(inner, id)) {
            Ok(r) => return Ok(r),
            Err(e) if e.is_held() => {
                if !told {
                    inner.log(id, LogKind::System, format!("waiting for a running turn on the same budget to end: {e}"));
                    told = true;
                }
                tokio::select! {
                    _ = &mut released => {}
                    _ = tokio::time::sleep(Duration::from_secs(5)) => {}
                }
            }
            Err(e) => return Err(e.into()),
        }
    }
}

/// A CLI that prints nothing for this long is stuck: it is stopped.
// ponytail: one fixed limit; make it a setting if long silent builds need more.
const CLI_STALL: Duration = Duration::from_secs(10 * 60);

/// The account registry, read fresh each turn: another project (or the
/// Settings panel) may have changed it in between.
fn accounts_now() -> crate::accounts::Accounts {
    crate::accounts::Accounts::load(&crate::accounts::Accounts::path())
}

fn save_accounts(a: &crate::accounts::Accounts) {
    let _ = a.save(&crate::accounts::Accounts::path());
}

/// The profile environment for the account a CLI should run as, or nothing
/// when there are no accounts for it (the machine's own login is used).
fn account_env(cli: &str) -> Vec<(String, String)> {
    let a = accounts_now();
    let Some(acc) = a.best_for(cli, crate::chat::now_ms()) else {
        return Vec::new();
    };
    a.env_for(&acc.id)
}

/// One headless run of a CLI through `backspace-runner`. Its text, tool
/// calls and results go to the agent's log and trace as they happen.
/// Returns its final message and the session to resume, if it has one.
#[allow(clippy::too_many_arguments)]
async fn run_cli_turn(
    inner: &Arc<Inner>,
    id: AgentId,
    role: GateRole,
    pin: Option<&str>,
    cli: &str,
    bin: &Path,
    dir: &Path,
    prompt: &str,
    session: Option<&str>,
    system: Option<&str>,
    authorization: &crate::gateway::Authorization<'_>,
) -> Result<(String, Option<String>)> {
    use backspace_runner::{Event, Request, Target, Turn};
    // What this turn may report before it is stopped. A CLI states its usage
    // as it goes (Codex) or once at the end (Claude Code), so this is a stop
    // on the turn, not a bound on what it spends before saying so.
    let ceiling = match authorization {
        crate::gateway::Authorization::Reserved(r) => r.token_ceiling(),
        crate::gateway::Authorization::Unmetered(_) => None,
    };
    let over = Arc::new(tokio::sync::Notify::new());
    let me = inner.state.lock().unwrap().agents[id].key.clone();
    let tokens_before = {
        let s = inner.state.lock().unwrap();
        (s.agents[id].input_tokens, s.agents[id].output_tokens)
    };
    let exe = std::env::var("BACKSPACE_EXE")
        .ok()
        .map(PathBuf::from)
        .or_else(|| std::env::current_exe().ok());
    let bridge = inner.bridge.lock().unwrap().clone();
    let mut req = Request::new(
        Target::Cli { provider: cli.into(), bin: bin.to_path_buf() },
        vec![Turn::user(prompt)],
    );
    req.cwd = dir.to_path_buf();
    req.edit = true;
    // The model checked against the policy is the one on the command line.
    req.model = pin.map(String::from);
    req.session = session.map(String::from);
    req.system = system.map(String::from);
    req.permission = inner.over.permission.clone();
    req.effort = inner.over.effort.clone();
    // Several logins for this CLI: run as the healthiest one (accounts.rs).
    let acc = account_env(cli);
    if cli == "claude" {
        // Orchestrator, advisor, scouts, in Claude Code's own terms. Backspace
        // names the models of the advisor and the scouts, so the project's model
        // lists apply to them: the advisor at the role of the agent that consults
        // it, scouts as execution work. One the lists do not name is left off.
        req.advisor = inner.cfg.advisor.cli.clone().filter(|m| cli_helper_allowed(inner, id, "advisor", m, role));
        if let Some(m) = inner.cfg.advisor.cli_scouts.as_ref().filter(|m| cli_helper_allowed(inner, id, "scout", m, GateRole::Execution)) {
            req.agents = Some(json!({"scout": {
                "description": "Fast read-only scout: finds the files that matter, reads code, docs and specs, and returns a short summary. Use it for discovery instead of reading a lot yourself; send several in parallel.",
                "prompt": SCOUT_PROMPT,
                "model": m,
                "tools": ["Read", "Grep", "Glob", "WebFetch"],
            }}));
        }
    }
    req.env.push(("PATH".into(), crate::harnesses::path_env().to_string_lossy().into_owned()));
    req.env.extend(acc.iter().cloned());
    // The CLI runs in the sandbox (M6): its own login and network, but writes
    // only to its worktree, and Backspace's folder, the policy and its lock
    // are out of reach. Under mode "required" with no sandbox, it does not run.
    {
        let mut profile = crate::sandbox::Profile::cli(&inner.root, dir, bin, &inner.cfg.sandbox);
        inner.lock_sealed(&mut profile, dir);
        req.wrap = inner.sandbox.wrap(&profile, &[])?.argv;
        req.env.push((crate::sandbox::ENV_LEVEL.into(), inner.sandbox.label().into()));
    }
    if cli == "claude" && inner.gateway.enforced() && (pin.is_some() || req.agents.is_some()) {
        // Backspace has named the models: `--model` for the agent, the definition for the scout. A subagent
        // with no model of its own takes this variable's before the main model, and before Claude Code
        // v2.1.251 it beat a definition's model too. So that nothing but the approved model decides, it is
        // not handed on. `ANTHROPIC_MODEL` is left: `--model` is documented to take precedence over it.
        const SUBAGENT_MODEL: &str = "CLAUDE_CODE_SUBAGENT_MODEL";
        if std::env::var_os(SUBAGENT_MODEL).is_some() || req.env.iter().any(|(k, _)| k == SUBAGENT_MODEL) {
            inner.log(id, LogKind::System, format!("policy: {SUBAGENT_MODEL} is not passed to Claude Code, so a subagent runs on the model it was given or the approved one"));
        }
        req.env_remove.push(SUBAGENT_MODEL.into());
    }
    if let Some((url, token)) = &bridge {
        // The board, for `backspace msg` and the MCP server.
        let vars = [(crate::board::ENV_URL, url.as_str()), (crate::board::ENV_TOKEN, token.as_str()), (crate::board::ENV_AGENT, me.as_str())];
        req.env.extend(vars.iter().map(|(k, v)| (k.to_string(), v.to_string())));
        if let Some(exe) = &exe {
            let env: serde_json::Map<String, Value> = vars.iter().map(|(k, v)| (k.to_string(), json!(v))).collect();
            req.mcp = Some(json!({"mcpServers": {"backspace": {"command": exe.display().to_string(), "args": ["mcp"], "env": env}}}));
            req.mcp_allow = vec!["mcp__backspace".into()];
        }
    }
    inner.set_status(id, AgentStatus::Running);

    let last = Arc::new(Mutex::new(std::time::Instant::now()));
    // What the turn said: the text since the last tool call, the last
    // paragraph logged, the CLI's own final answer, its session.
    #[derive(Default)]
    struct Said {
        buf: String,
        last: String,
        final_text: Option<String>,
        sid: Option<String>,
    }
    impl Said {
        fn flush(&mut self, inner: &Inner, id: AgentId) {
            let t = self.buf.trim().to_string();
            if !t.is_empty() {
                inner.log(id, LogKind::Assistant, t.clone());
                self.last = t;
            }
            self.buf.clear();
        }
    }
    let mut st = Said::default();
    let res = {
        let (inner2, last2, over2) = (inner.clone(), last.clone(), over.clone());
        let st = &mut st;
        let mut sink = |e: Event| {
            *last2.lock().unwrap() = std::time::Instant::now();
            inner2.trace_event(id, &e);
            match &e {
                Event::Text { text } => st.buf.push_str(text),
                Event::Replace { text } => st.buf = text.clone(),
                Event::Final { text } => st.final_text = Some(text.clone()),
                Event::Session { id } => st.sid = Some(id.clone()),
                Event::Break => st.flush(&inner2, id),
                Event::ToolStart { name, input, .. } => {
                    st.flush(&inner2, id);
                    let v: Value = serde_json::from_str(input).unwrap_or(Value::Null);
                    let what = ["command", "file_path", "path", "pattern"]
                        .iter()
                        .find_map(|k| v[*k].as_str())
                        .map(String::from)
                        .unwrap_or_else(|| if v.is_null() { input.clone() } else { String::new() });
                    inner2.log(id, LogKind::ToolCall, format!("{name} {}", truncate(&what, 200)));
                }
                Event::ToolEnd { output, error, .. } => {
                    if !output.trim().is_empty() {
                        inner2.log(id, if *error { LogKind::Error } else { LogKind::ToolResult }, truncate(output, 800));
                    }
                }
                Event::Wait { .. } | Event::Ask { .. } | Event::AskEnd { .. } => {}
                Event::Limits { windows } => crate::limits::note(cli, current_account(cli).as_deref(), windows),
                Event::Usage { input, output } => {
                    // Tokens of earlier turns stay counted: this turn's own
                    // figure (the largest it has reported) comes on top.
                    inner2.agent(id, |a| {
                        a.input_tokens = a.input_tokens.max(tokens_before.0 + *input);
                        a.output_tokens = a.output_tokens.max(tokens_before.1 + *output);
                    });
                    if ceiling.is_some_and(|left| input + output > left) {
                        over2.notify_one();
                    }
                }
                Event::Cost { usd } => inner2.log(id, LogKind::System, format!("{cli} turn done (≈${usd:.3} at API prices; billed to your {cli} plan)")),
                Event::Model { .. } | Event::Thinking { .. } => {}
            }
        };
        // The policy files are the host's, not the CLI's: put back what it
        // changed while it ran (see policy_guard).
        let acting = inner.guard.begin();
        let run = crate::provider::run_target(&inner.http, &req, &mut sink, authorization);
        tokio::pin!(run);
        let out = loop {
            tokio::select! {
                r = &mut run => break r,
                _ = over.notified() => {
                    let left = ceiling.unwrap_or(0);
                    break Err(anyhow::Error::new(crate::gateway::Refusal::Budget {
                        label: "task".into(),
                        detail: format!("{cli} reported more than the {left} tokens this task had left, so the turn was stopped"),
                    }));
                }
                _ = tokio::time::sleep(Duration::from_secs(20)) => {
                    if last.lock().unwrap().elapsed() > CLI_STALL {
                        break Err(anyhow!("{cli} printed nothing for {} minutes; stopped it", CLI_STALL.as_secs() / 60));
                    }
                }
            }
        };
        for note in acting.end() {
            inner.log(id, LogKind::System, note);
        }
        out
    };
    st.flush(inner, id);
    // A CLI turn is one call of its model's class. It is billed to a plan, so
    // it adds no dollars here; its own model calls are not visible to us.
    {
        let (model, after) = {
            let s = inner.state.lock().unwrap();
            let a = &s.agents[id];
            (a.decision.as_ref().map(|d| d.model.clone()), (a.input_tokens, a.output_tokens))
        };
        let class = model.as_deref().and_then(|m| inner.cfg.model(m)).map_or(crate::ladder::ModelClass::Frontier, crate::ladder::class_of);
        inner.ledger.lock().unwrap().record_call(crate::metrics::CallRecord {
            model: model.unwrap_or_else(|| cli.to_string()),
            class,
            input_tokens: after.0.saturating_sub(tokens_before.0),
            output_tokens: after.1.saturating_sub(tokens_before.1),
            usd: 0.0,
        });
    }
    // Health follows the CLI's own word. A confirmed usage limit cools the
    // account down so the next turn picks another one; a plain rate limit or a
    // crash only marks it warning (see accounts.rs), so one 429 does not
    // move a whole fleet.
    if let Some(account) = current_account(cli) {
        let now = crate::chat::now_ms();
        let mut all = accounts_now();
        match &res {
            Ok(()) => all.note_ok(&account, now),
            Err(e) => {
                let text = format!("{e:#}");
                if crate::accounts::looks_like_usage_limit(&text) {
                    inner.log(id, LogKind::System, format!("{cli}: usage limit hit on this account; it is parked and the next turn uses another login"));
                    all.note_limit(&account, now, 0, truncate(&text, 300).to_string());
                } else {
                    all.note_fail(&account, now);
                }
            }
        }
        save_accounts(&all);
    }
    res.map_err(|e| anyhow!("{cli}: {}", truncate(&format!("{e:#}"), 600)))?;
    Ok((st.final_text.filter(|t| !t.trim().is_empty()).unwrap_or(st.last), st.sid))
}

/// The id of the account `account_env` chose for this CLI, if any.
fn current_account(cli: &str) -> Option<String> {
    let a = accounts_now();
    a.best_for(cli, crate::chat::now_ms()).map(|x| x.id.clone())
}


/// Carry on with a ticket a restart cut off. See `Harness::resume`.
///
/// This re-enters the ordinary worker path (`run_worker_with`), so the result
/// goes through the same commit → check → review → merge as any other ticket.
/// What it does *not* do is start over: the worktree and branch are already on
/// disk and a CLI worker answers in its saved session.
fn resume(inner: &Arc<Inner>, rt: &tokio::runtime::Handle, id: AgentId) -> Result<String> {
    let (key, session, was_triage) = {
        let mut s = inner.state.lock().unwrap();
        let a = s.agents.get_mut(id).context("no such agent")?;
        if a.id == MAIN {
            bail!("the main agent is not resumed: send it a message instead");
        }
        match a.status {
            AgentStatus::Interrupted => {}
            AgentStatus::Idle if a.log.iter().any(|l| l.text.starts_with("interrupted:")) => {}
            other => bail!(
                "`{}` is {other:?}; only an agent a restart cut off can carry on. Its ticket can be dispatched again.",
                a.key
            ),
        }
        let key = a.ticket.clone().context("this agent has no ticket to resume")?;
        // Claimed under the same lock that checked it: a second resume (a
        // double click, the planner and the user at once) finds it running
        // and is refused, instead of starting a second process on the same
        // session and worktree.
        a.status = AgentStatus::Running;
        (key, a.ses.clone(), a.kind == AgentKind::Triage)
    };
    inner.save();
    // The ticket goes back to in-progress; a triage agent re-classifies the
    // ticket it already has a record for.
    if was_triage {
        inner.ticket(&key, |t| t.state = TicketState::NeedsTriage);
    } else {
        inner.ticket(&key, |t| t.state = TicketState::InProgress);
    }
    // Tickets blocked by this one wait for it, as for a first dispatch.
    let (tx, rx) = watch::channel(false);
    inner.done.lock().unwrap().insert(key.clone(), rx);
    let (i2, k2) = (inner.clone(), key.clone());
    let h = rt.spawn(async move {
        let res = if was_triage {
            run_triage_again(i2.clone(), id).await
        } else {
            run_worker_with(i2.clone(), id, session, true).await
        };
        settle(&i2, id, &k2, &res);
        i2.tasks.lock().unwrap().remove(&id);
        let _ = tx.send(true);
        let line = report_line(&i2, id, res);
        i2.log(MAIN, LogKind::System, line);
        i2.touch();
    });
    // So Stop can end it, like any dispatched worker.
    inner.tasks.lock().unwrap().insert(id, h.abort_handle());
    Ok(format!(
        "`{key}` is carrying on in the background; its result comes to you."
    ))
}

/// A triage agent that a restart cut off, re-classifying the ticket it was
/// already given (so it keeps the ticket's key and its place in the tree).
async fn run_triage_again(inner: Arc<Inner>, id: AgentId) -> Result<Deliverable> {
    let key = inner.state.lock().unwrap().agents[id]
        .ticket
        .clone()
        .context("triage agent without a ticket")?;
    let (brief, owner) = {
        let s = inner.state.lock().unwrap();
        let t = s.ticket(&key).context("ticket vanished")?;
        (t.brief(), t.owner)
    };
    let mut d = inner
        .router
        .route_for(AgentRole::Sub, "triage", &format!("Triage this ticket:\n{brief}"), "")
        .await?;
    inner.cap_start(&mut d);
    d.effort = d.effort.min(Effort::Low);
    let (dir, _) = inner.home(owner);
    let first = format!("# Ticket to triage (carrying on from a restart)\n\n{brief}");
    inner.set_status(id, AgentStatus::Running);
    let mut c = Conversation {
        id,
        kind: AgentKind::Triage,
        path: None,
        ticket: Some(key),
        can_spawn: false,
        ws: inner.workspace(&dir),
        initial: d.clone(),
        system: inner.system_prompt(AgentKind::Triage, 0, &d),
        decision: d,
        messages: vec![Message::user_text(first)],
        tools: tools_for(AgentKind::Triage, false),
        budget_warned_at: None,
        turns_total: 0,
        recent_calls: vec![],
    };
    finish(&inner, &mut c).await
}

/// Every budget this agent's next call must fit under, each with the key that
/// says which in-flight calls count against it: the policy's per-task limit
/// (this agent's own spend), any ticket budget on it or an agent above it
/// (spent by its whole subtree), and the project's. Tokens are the provider's
/// own count, cache reads and writes at face value.
fn scoped_lines(inner: &Inner, id: AgentId) -> Vec<crate::gateway::ScopedLine> {
    use crate::gateway::ScopedLine;
    let s = inner.state.lock().unwrap();
    let a = &s.agents[id];
    let mut lines: Vec<ScopedLine> = inner
        .gateway
        .task_budget(a.cost_usd, a.input_tokens + a.output_tokens)
        .into_iter()
        .map(|line| ScopedLine { key: format!("task:{id}"), line })
        .collect();
    for up in s.ancestry(id) {
        if let Some(limit) = s.agents[up].budget_usd {
            lines.push(ScopedLine {
                key: format!("agent:{up}"),
                line: BudgetLine {
                    label: format!("agent `{}`", s.agents[up].key),
                    limit_usd: Some(limit),
                    limit_tokens: None,
                    spent_usd: s.subtree_cost(up),
                    spent_tokens: 0,
                },
            });
        }
    }
    lines.extend(project_line(inner, &s));
    lines
}

/// The project's own budget, if it has one: dollars (router calls included)
/// and tokens (the agents' own spend, as the providers count it).
fn project_line(inner: &Inner, s: &ProjectState) -> Option<crate::gateway::ScopedLine> {
    let o = &inner.cfg.orchestrator;
    (o.max_project_usd.is_some() || o.max_project_tokens.is_some()).then(|| crate::gateway::ScopedLine {
        key: "project".into(),
        line: BudgetLine {
            label: "project".into(),
            limit_usd: o.max_project_usd,
            limit_tokens: o.max_project_tokens,
            spent_usd: s.total_cost_usd,
            spent_tokens: s.agents.iter().map(|a| a.input_tokens + a.output_tokens).sum(),
        },
    })
}

fn over_budget(inner: &Inner, id: AgentId) -> Option<String> {
    let s = inner.state.lock().unwrap();
    if let Some(max) = inner.cfg.orchestrator.max_project_tokens {
        let used: u64 = s.agents.iter().map(|a| a.input_tokens + a.output_tokens).sum();
        if used >= max {
            return Some(format!("project token budget of {max} spent"));
        }
    }
    if let Some(max) = inner.cfg.orchestrator.max_project_usd {
        if s.total_cost_usd >= max {
            return Some(format!("project budget ${max:.2} spent"));
        }
    }
    s.ancestry(id).into_iter().find_map(|a| {
        let budget = s.agents[a].budget_usd?;
        let spent = s.subtree_cost(a);
        (spent >= budget).then(|| {
            format!(
                "budget of `{}` spent (${spent:.2} of ${budget:.2})",
                s.agents[a].key
            )
        })
    })
}

/// Run the model/tool loop until the agent replies without tools or gets a
/// deliverable accepted.
async fn drive(inner: &Arc<Inner>, c: &mut Conversation) -> Result<TurnEnd> {
    let mut turn = 0usize;
    loop {
        let budget = c.decision.effort.max_turns();
        if turn == budget {
            if escalate(inner, c, "turn budget exhausted") {
                turn = 0;
                continue;
            }
            let msg = "Turn budget for your effort level is exhausted. Wrap up now: submit what you have (or reply) and state what is left undone.";
            inner.log(c.id, LogKind::System, msg);
            c.messages.push(Message::user_text(msg));
        }
        if turn > budget + 3 {
            bail!("exceeded turn budget ({budget})");
        }
        if let Some(reason) = over_budget(inner, c.id) {
            match c.budget_warned_at {
                None => {
                    let msg = format!("{reason}. Stop starting new work: submit what you have now and list what is left undone.");
                    inner.log(c.id, LogKind::System, msg.clone());
                    c.messages.push(Message::user_text(msg));
                    c.budget_warned_at = Some(c.turns_total);
                }
                Some(t) if c.turns_total > t + 2 => bail!("{reason}"),
                Some(_) => {}
            }
        }
        turn += 1;
        c.turns_total += 1;

        // Messages from other agents join this turn's input.
        let news = {
            let s = inner.state.lock().unwrap();
            let me = s.agents[c.id].key.clone();
            inner.cursors.lock().unwrap().drain(&s, &me)
        };
        if !news.is_empty() {
            let refs: Vec<&crate::board::BoardMsg> = news.iter().collect();
            let note = format!(
                "Messages from other agents:\n{}",
                crate::board::format(&refs)
            );
            match c.messages.last_mut() {
                Some(m) if m.role == Role::User => m.content.push(Block::Text { text: note }),
                _ => c.messages.push(Message::user_text(note)),
            }
        }

        let role = GateRole::of(c.kind, c.can_spawn);
        inner.gateway.check_model(role, &c.decision.model)?;
        let mut spec = inner
            .cfg
            .model(&c.decision.model)
            .ok_or_else(|| anyhow!("routed to unknown model {}", c.decision.model))?
            .clone();
        let provider_cfg = inner.cfg.providers[&spec.provider].clone();
        // The advisor: Anthropic only, and only for an executor it can rank
        // above (an Opus advisor can't advise Fable). Scouts work without one.
        let mut advisor = inner.cfg.advisor.model.clone().filter(|a| {
            let id = inner.cfg.models.iter().find(|m| m.wire_model() == a).map_or(a.as_str(), |m| m.id.as_str());
            inner.gateway.check_model(role, id).is_ok()
                && provider_cfg.kind == crate::config::ProviderKind::Anthropic
                && c.kind != AgentKind::Scout
                && !spec.wire_model().contains("fable")
                && a != spec.wire_model()
        });
        let _permit = inner.limiter.acquire().await?;
        // Pre-call budget, taken only now that the call can go out: its worst
        // case (the request as it will be sent, bounded in bytes, and the
        // whole output it may ask for) is held against every budget it
        // belongs to until it finishes, so concurrent agents cannot all spend
        // the same dollar. Refused before anything is sent.
        let bound = {
            let p = provider::prepare(&provider::Request {
                provider: &provider_cfg,
                model: &spec,
                effort: c.decision.effort,
                system: &c.system,
                messages: &c.messages,
                tools: &c.tools,
                advisor: advisor.as_deref(),
            })?;
            crate::gateway::input_bound(p.bytes.len(), p.messages, p.tools)
        };
        let reservation = inner.reservations.reserve(
            &inner.gateway,
            role,
            &spec,
            bound,
            provider::input_price_factor(provider_cfg.kind),
            || scoped_lines(inner, c.id),
        )?;
        spec.max_output_tokens = reservation.grant.max_output_tokens;
        // The advisor reads the transcript and answers up to its own cap; the
        // provider does not enforce that cap, so this is an assumed bound.
        // It is offered only if its worst case fits beside the call's.
        let advisor_hold = match advisor.clone() {
            Some(a) => {
                let adv = inner.cfg.models.iter().find(|m| m.wire_model() == a);
                let cap = inner.cfg.advisor.max_output_tokens;
                let (pin, pout) = adv.map_or((None, None), |m| (Some(m.input_usd_per_mtok), Some(m.output_usd_per_mtok)));
                let usd = match (pin, pout) {
                    (Some(i), Some(o)) => Some((bound as f64 * i * provider::input_price_factor(provider_cfg.kind) + cap as f64 * o) / 1e6),
                    // A model not in the config has no price to reserve.
                    _ => None,
                };
                let lines = scoped_lines(inner, c.id);
                let priced_limit = lines.iter().any(|l| l.line.limit_usd.is_some());
                match usd {
                    None if priced_limit => Err(format!("the advisor `{a}` has no price in the config, so its cost cannot be held against a dollar limit")),
                    usd => inner
                        .reservations
                        .reserve_fixed("the advisor", usd.unwrap_or(0.0), bound + cap, || scoped_lines(inner, c.id))
                        .map_err(|r| r.to_string()),
                }
                .map(Some)
            }
            None => Ok(None),
        };
        let advisor_hold = match advisor_hold {
            Ok(h) => h,
            Err(why) => {
                inner.log(c.id, LogKind::System, format!("left the advisor off this call: {why}"));
                advisor = None;
                None
            }
        };
        let completion = provider::complete(
            &inner.http,
            provider::Request {
                provider: &provider_cfg,
                model: &spec,
                effort: c.decision.effort,
                system: &c.system,
                messages: &c.messages,
                tools: &c.tools,
                advisor: advisor.as_deref(),
            },
            &crate::gateway::Authorization::Reserved(&reservation),
        )
        .await?;

        let mut cost = spec.cost(completion.input_tokens, completion.output_tokens);
        // Tokens as the provider counted them: what a token budget is made of.
        let (raw_in, raw_out) = (completion.raw_input_tokens, completion.output_tokens);
        let mut records = vec![crate::metrics::CallRecord {
            model: spec.id.clone(),
            class: crate::ladder::class_of(&spec),
            input_tokens: raw_in,
            output_tokens: raw_out,
            usd: cost,
        }];
        let (ai, ao) = completion.advisor_tokens;
        if ai + ao > 0 {
            let adv = advisor.as_deref().and_then(|a| inner.cfg.models.iter().find(|m| m.wire_model() == a));
            if let Some(m) = adv {
                cost += m.cost(ai, ao);
            }
            // The advisor is a stronger model reading the whole transcript: its
            // own call, on its own class (frontier if the config does not say).
            records.push(crate::metrics::CallRecord {
                model: adv.map_or_else(|| advisor.clone().unwrap_or_default(), |m| m.id.clone()),
                class: adv.map_or(crate::ladder::ModelClass::Frontier, crate::ladder::class_of),
                input_tokens: ai,
                output_tokens: ao,
                usd: adv.map_or(0.0, |m| m.cost(ai, ao)),
            });
            inner.log(c.id, LogKind::System, format!("consulted the advisor ({}): {}k tokens read", advisor.as_deref().unwrap_or("advisor"), ai / 1000));
            inner.agent(c.id, |a| a.advisor_calls += 1);
        }
        // What this call cost against what was held for it. The hold covers the
        // executor's call and, if one was made, the advisor's.
        let tokens_used = raw_in + raw_out + ai + ao;
        let held_usd = reservation.reserved_usd() + advisor_hold.as_ref().map_or(0.0, |h| h.reserved_usd());
        let held_tokens = reservation.reserved_tokens() + advisor_hold.as_ref().map_or(0, |h| h.reserved_tokens());
        if cost > held_usd + 1e-9 || tokens_used > held_tokens {
            inner.log(
                c.id,
                LogKind::System,
                format!(
                    "overshoot: the call to `{}` cost ${cost:.4} and used {tokens_used} tokens against a reservation of ${held_usd:.4} and {held_tokens} tokens; the provider billed past the limits that were sent. It is counted in full, and the next call is checked against it.",
                    spec.id
                ),
            );
        }
        inner.update(|s| {
            let a = &mut s.agents[c.id];
            a.cost_usd += cost;
            a.input_tokens += raw_in + ai;
            a.output_tokens += raw_out + ao;
            s.total_cost_usd += cost;
        });
        // Only now is the hold let go: its place is taken by the spend above.
        drop(advisor_hold);
        drop(reservation);
        {
            let mut ledger = inner.ledger.lock().unwrap();
            for r in records {
                ledger.record_call(r);
            }
        }
        {
            let (i, o, usd) = {
                let s = inner.state.lock().unwrap();
                let a = &s.agents[c.id];
                (a.input_tokens, a.output_tokens, a.cost_usd)
            };
            inner.trace_event(c.id, &backspace_runner::Event::Model { model: spec.id.clone() });
            inner.trace_event(c.id, &backspace_runner::Event::Usage { input: i, output: o });
            inner.trace_event(c.id, &backspace_runner::Event::Cost { usd });
        }
        drop(_permit);

        let text = completion.text();
        if !text.trim().is_empty() {
            inner.log(c.id, LogKind::Assistant, text.clone());
            if c.id == MAIN {
                inner.ledger.lock().unwrap().human_read(text.chars().count());
            }
        }
        c.messages.push(Message {
            role: Role::Assistant,
            content: completion.content.clone(),
        });

        match completion.stop {
            // The advisor paused the turn; send it again to carry on.
            Stop::Pause => continue,
            Stop::Refusal => bail!("model refused the request"),
            Stop::ToolUse => {}
            Stop::MaxTokens if !has_tool_use(&completion.content) => {
                c.messages.push(Message::user_text(
                    "Your reply hit the output limit. Continue, in smaller steps.",
                ));
                continue;
            }
            Stop::EndTurn | Stop::MaxTokens => {
                if !has_tool_use(&completion.content) {
                    return Ok(TurnEnd::Replied);
                }
            }
        }

        let calls: Vec<(String, String, Value)> = completion
            .content
            .iter()
            .filter_map(|b| match b {
                Block::ToolUse { id, name, input } => {
                    Some((id.clone(), name.clone(), input.clone()))
                }
                _ => None,
            })
            .collect();

        // The shell is not sandboxed, so whatever the tools did to the policy
        // files is undone once the batch ends (see policy_guard).
        let acting = inner.guard.begin();
        let results = {
            let cref = &*c;
            join_all(calls.iter().map(|(call_id, name, input)| {
                inner.log(
                    cref.id,
                    LogKind::ToolCall,
                    format!("{name} {}", truncate(&input.to_string(), 400)),
                );
                inner.trace_event(cref.id, &backspace_runner::Event::ToolStart {
                    id: call_id.clone(),
                    name: name.clone(),
                    input: truncate(&input.to_string(), 4000).to_string(),
                });
                run_tool(inner, cref, name, input)
            }))
            .await
        };
        for note in acting.end() {
            inner.log(c.id, LogKind::System, note);
        }

        let mut blocks = Vec::new();
        let mut delivered = None;
        let mut failures = Vec::new();
        for ((call_id, _, _), res) in calls.iter().zip(results) {
            let (content, is_error) = match res {
                Ok(ToolOutcome::Text(t)) => (t, false),
                Ok(ToolOutcome::Failure(t, reason)) => {
                    failures.push(reason);
                    (t, false)
                }
                Ok(ToolOutcome::Delivered(d, note)) => {
                    delivered = Some(d);
                    (note, false)
                }
                Err(e) => (format!("error: {e:#}"), true),
            };
            inner.log(
                c.id,
                if is_error {
                    LogKind::Error
                } else {
                    LogKind::ToolResult
                },
                content.clone(),
            );
            inner.trace_event(c.id, &backspace_runner::Event::ToolEnd {
                id: call_id.clone(),
                output: truncate(&content, 4000).to_string(),
                error: is_error,
            });
            blocks.push(Block::ToolResult {
                tool_use_id: call_id.clone(),
                content,
                is_error,
            });
        }
        c.messages.push(Message {
            role: Role::User,
            content: blocks,
        });
        if let Some(d) = delivered {
            return Ok(TurnEnd::Delivered(d));
        }

        // Loop detection: the same call N times in a row is a stuck agent.
        for (_, name, input) in &calls {
            c.recent_calls.push(format!("{name}{input}"));
        }
        let n = inner.cfg.escalation.loop_repeats.max(2);
        if c.recent_calls.len() >= n {
            let tail = &c.recent_calls[c.recent_calls.len() - n..];
            if tail.iter().all(|x| x == &tail[0]) {
                c.recent_calls.clear();
                failures.push("repeated the same tool call".into());
                c.messages.push(Message::user_text(format!(
                    "You have made the same call {n} times in a row. Step back: re-read the last results and try a different approach."
                )));
            }
        }
        if c.recent_calls.len() > 32 {
            c.recent_calls.drain(..16);
        }
        if let Some(reason) = failures.first() {
            if escalate(inner, c, reason) {
                turn = 0;
            }
        }
        if failures.iter().any(|r| r == crate::rampart::SEALED_FAILED) {
            if let Some(why) = handed_off(inner, c) {
                bail!("{why}");
            }
        }
    }
}

fn has_tool_use(content: &[Block]) -> bool {
    content.iter().any(|b| matches!(b, Block::ToolUse { .. }))
}

enum ToolOutcome {
    Text(String),
    /// A tool result that is also evidence the agent is struggling.
    Failure(String, String),
    Delivered(Deliverable, String),
}

async fn run_tool(
    inner: &Arc<Inner>,
    c: &Conversation,
    name: &str,
    input: &Value,
) -> Result<ToolOutcome> {
    let text = ToolOutcome::Text;
    // Rampart reads its baseline checkout and submits a suite. Anything else
    // is refused here, whatever it was offered or told (PLAN §7.1).
    if c.kind == AgentKind::Rampart && !crate::rampart::tools(inner.rampart_shell()).contains(&name) {
        bail!("tool `{name}` is not available to you");
    }
    // A sealed test is hash-locked: no agent's file tools may change it.
    if matches!(name, "write" | "edit") {
        if let (Some(seal), Some(path)) = (inner.state.lock().unwrap().rampart.seal.clone(), input["path"].as_str()) {
            let rel = Path::new(path).strip_prefix(&c.ws.root).map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|_| path.to_string());
            if crate::rampart::is_sealed(&seal, &rel) {
                bail!("`{rel}` is a sealed test: Rampart wrote it and it is hash-locked, so it cannot be changed. Make the code pass it as it is.");
            }
        }
    }
    // A task's path limits what it may do, in code, whatever the model was told.
    if let Some(p) = c.path {
        if !intake::allows(p, name) {
            bail!("{}", intake::refusal(p, name));
        }
    }
    match name {
        "skill" => {
            let n = input["name"].as_str().context("missing `name`")?;
            inner.gateway.check_skill(GateRole::of(c.kind, c.can_spawn), n)?;
            inner
                .skills
                .read(n, input["file"].as_str())
                .map(text)
                .ok_or_else(|| anyhow!("no skill or file named {n}"))
        }
        "create_tickets" if c.can_spawn => create_tickets(inner, c.id, input).await.map(text),
        "submit_spec" if c.id == MAIN => submit_spec(inner, input).await.map(text),
        "work_tickets" if c.can_spawn => work_tickets(inner, c.id, input).await.map(text),
        "revise_ticket" if c.can_spawn => revise(inner, c.id, input).await.map(text),
        "file_ticket" if c.kind != AgentKind::Triage => {
            let owner = inner.state.lock().unwrap().agents[c.id]
                .parent
                .unwrap_or(MAIN);
            file_ticket(inner, c.id, owner, input).map(text)
        }
        "triage_ticket" if c.kind == AgentKind::Triage => triage(inner, c, input),
        "submit_deliverable" if !matches!(c.kind, AgentKind::Triage | AgentKind::Rampart) => submit(inner, c, input).await,
        "list_agents" => Ok(text(crate::board::agents_line(
            &inner.state.lock().unwrap(),
        ))),
        "send_message" | "dm" => {
            let me = inner.state.lock().unwrap().agents[c.id].key.clone();
            inner.post_board(
                &me,
                input["to"].as_str().unwrap_or(""),
                input["text"].as_str().unwrap_or(""),
                input["reply_to"].as_u64().map(|n| n as usize),
            )?;
            Ok(text("sent".into()))
        }
        "read_conversation" => {
            let s = inner.state.lock().unwrap();
            let me = s.agents[c.id].key.clone();
            let with = input["with"].as_str().unwrap_or("");
            let msgs = crate::board::between(&s, &me, with);
            Ok(text(if msgs.is_empty() {
                format!("No conversation with `{with}` yet.")
            } else {
                crate::board::format(&msgs)
            }))
        }
        "read_messages" => {
            let s = inner.state.lock().unwrap();
            let me = s.agents[c.id].key.clone();
            Ok(text(inner.cursors.lock().unwrap().take(&s, &me)))
        }
        "leave_note" => {
            let me = inner.state.lock().unwrap().agents[c.id].key.clone();
            inner.leave_note(&me, input["text"].as_str().unwrap_or("")).map(text)
        }
        "scout" if c.kind != AgentKind::Scout => scouts(inner, c, input).await.map(text),
        "open_canvas" | "close_canvas" => {
            let me = inner.state.lock().unwrap().agents[c.id].key.clone();
            inner.canvas(&me, if name == "open_canvas" { "open" } else { "close" }, input).map(text)
        }
        "show_options" => {
            let me = inner.state.lock().unwrap().agents[c.id].key.clone();
            show_options(inner, &me, input).await.map(text)
        }
        "produce" => {
            let me = inner.state.lock().unwrap().agents[c.id].key.clone();
            produce(inner, &me, input).map(text)
        }
        // A machine of its own (crates/colony): a WSL2 distro or a Hyper-V VM,
        // created on demand and destroyed when the task is done.
        "colony_create" | "colony_exec" | "colony_list" | "colony_status" | "colony_destroy" => {
            colony_tool(name, input).map(text)
        }
        "list" if c.path.is_some() || c.kind == AgentKind::Rampart => c.ws.run(name, input).await.map(text),
        "submit_ramparts" if c.kind == AgentKind::Rampart => submit_ramparts(inner, c, input).await,
        "submit_report" if c.path == Some(TaskType::Research) => submit_report(inner, input),
        "read" | "bash" => c.ws.run(name, input).await.map(text),
        "write" | "edit" if c.kind != AgentKind::Triage => c.ws.run(name, input).await.map(text),
        other => bail!("tool `{other}` is not available to you"),
    }
}

/// `show_options`: record the set, open its canvas, then wait for the user's
/// pick. Shared by in-process agents and the CLI bridge, so both get the same
/// result string. An empty pick means the user dismissed the set.
/// `produce`: record an artifact on the project, then say where it went. It
/// needs no wait — unlike `show_options`, nothing here asks the user anything.
fn produce(inner: &Arc<Inner>, me: &str, input: &Value) -> Result<String> {
    let mut a: crate::artifact::Artifact = serde_json::from_value(input.clone())
        .map_err(|e| anyhow::anyhow!("could not read the artifact: {e}"))?;
    a.by = me.to_string();
    let a = inner.update(|s| crate::artifact::add(s, a))?;
    Ok(format!(
        "Recorded `{}`: {} ({}). It is under your session, and the user can open it there.",
        a.id,
        a.title,
        a.summary()
    ))
}

async fn show_options(inner: &Arc<Inner>, me: &str, input: &Value) -> Result<String> {
    let variants: Vec<crate::options::Variant> = serde_json::from_value(input["variants"].clone())
        .map_err(|e| anyhow!("variants: {e}"))?;
    let set = inner.update(|s| {
        crate::options::add(
            s,
            me,
            input["title"].as_str().unwrap_or(""),
            input["note"].as_str().unwrap_or(""),
            variants,
        )
    })?;
    inner.update(|s| {
        let id = s.canvas_ops.len() as u64 + 1;
        s.canvas_ops.push(CanvasOp {
            id,
            op: "open".into(),
            kind: "options".into(),
            agent: Some(me.to_string()),
            url: None,
            option: Some(set.id.clone()),
            by: me.to_string(),
        });
    });
    let (tx, rx) = oneshot::channel();
    inner.option_picks.lock().unwrap().insert(set.id.clone(), tx);
    let picked = rx.await.unwrap_or_default();
    if picked.is_empty() {
        return Ok("The user closed the options without choosing. Ask what should change, or show a new set.".into());
    }
    let label = set
        .variants
        .iter()
        .find(|v| v.id == picked)
        .map(|v| v.label.clone())
        .unwrap_or_else(|| picked.clone());
    Ok(format!("The user chose \"{label}\" ({picked})."))
}

// ----------------------------------------------------------------- review

async fn await_verdict(inner: &Arc<Inner>, approval: Approval) -> Verdict {
    let (tx, rx) = oneshot::channel();
    let agent = approval.agent;
    // What the user is shown to decide on counts as read.
    let shown = approval.deliverable.summary.chars().count()
        + approval.deliverable.diff_stat.as_deref().map_or(0, |d| d.chars().count());
    inner.ledger.lock().unwrap().human_read(shown);
    let id = inner.update(|s| {
        let id = s.approvals.len();
        s.approvals.push(Approval { id, ..approval });
        id
    });
    inner.verdicts.lock().unwrap().insert(id, tx);
    inner.set_status(agent, AgentStatus::AwaitingApproval);
    let verdict = rx
        .await
        .unwrap_or(Verdict::Rejected("approval channel closed".into()));
    if let Verdict::Rejected(feedback) = &verdict {
        inner.ledger.lock().unwrap().human_typed(feedback.chars().count());
    }
    inner.update(|s| {
        s.approvals[id].state = match &verdict {
            Verdict::Approved => ApprovalState::Approved,
            Verdict::Rejected(f) => ApprovalState::Rejected {
                feedback: f.clone(),
            },
        }
    });
    inner.set_status(agent, AgentStatus::Running);
    verdict
}

/// Research is done: file the report and end the task. Nothing was planned,
/// branched or merged, and nothing waits for approval: a report changes nothing.
fn submit_report(inner: &Arc<Inner>, input: &Value) -> Result<ToolOutcome> {
    let report = intake::Report::from_json(input)?;
    let rel = file_report(inner, &report)?;
    Ok(ToolOutcome::Delivered(
        Deliverable { summary: report.title.clone(), files: vec![rel.clone()], ..Default::default() },
        format!("Report filed at {rel}. No ticket, branch or PR was made."),
    ))
}

/// Write the report under `.backspace/reports/` and record it as a document,
/// so the user's shell shows it under the session.
fn file_report(inner: &Arc<Inner>, report: &intake::Report) -> Result<String> {
    let rel = report.write(&inner.root)?;
    inner.update(|s| {
        crate::artifact::add(
            s,
            crate::artifact::Artifact { by: "main".into(), kind: "document".into(), title: report.title.clone(), path: Some(rel.clone()), ..Default::default() },
        )
    })?;
    inner.log(MAIN, LogKind::System, format!("report filed at {rel}"));
    Ok(rel)
}

/// Where a delivery came from: the `submit_deliverable` tool, or a coding
/// CLI's final message (which may or may not end with a record block).
#[derive(Clone, Copy, PartialEq)]
enum Source {
    Tool,
    Cli,
}

async fn submit(inner: &Arc<Inner>, c: &Conversation, input: &Value) -> Result<ToolOutcome> {
    submit_as(inner, c, input, Source::Tool).await
}

/// The structured part of a delivery: checks_run, assumptions and
/// open_questions. None when the input has none of the three; an error when
/// it has some but not all, or one is malformed. Each may be an empty list.
pub(crate) fn delivery_record(input: &Value) -> Result<Option<(Vec<crate::project::CheckRun>, Vec<String>, Vec<String>)>> {
    const KEYS: [&str; 3] = ["checks_run", "assumptions", "open_questions"];
    if KEYS.iter().all(|k| input.get(*k).is_none_or(|v| v.is_null())) {
        return Ok(None);
    }
    let missing: Vec<&str> = KEYS.iter().copied().filter(|k| !input[*k].is_array()).collect();
    if !missing.is_empty() {
        bail!("{} must be a list (use [] when there is nothing to say)", missing.join(", "));
    }
    let strings = |k: &str| -> Result<Vec<String>> {
        input[k]
            .as_array()
            .expect("checked above")
            .iter()
            .map(|v| v.as_str().map(String::from).with_context(|| format!("every item of {k} must be a string")))
            .collect()
    };
    let mut checks = Vec::new();
    for v in input["checks_run"].as_array().expect("checked above") {
        let command = v["command"].as_str().filter(|c| !c.trim().is_empty()).context("every item of checks_run needs a `command`")?;
        let result = v["result"].as_str().context("every item of checks_run needs a `result`")?;
        let exit_status = match &v["exit_status"] {
            Value::Null => None,
            x => Some(x.as_i64().context("`exit_status` must be a whole number")? as i32),
        };
        checks.push(crate::project::CheckRun { command: command.to_string(), result: result.to_string(), exit_status });
    }
    Ok(Some((checks, strings("assumptions")?, strings("open_questions")?)))
}

/// A coding CLI's final message, split into its prose and the record block it
/// was asked to end with (a ```delivery fenced JSON object). The last such
/// block wins; without one, the whole message is the summary.
pub(crate) fn split_cli_delivery(message: &str) -> (String, Option<Value>) {
    let Some(start) = message.rfind("```delivery") else { return (message.to_string(), None) };
    let body_at = start + "```delivery".len();
    let Some(len) = message[body_at..].find("```") else { return (message.to_string(), None) };
    let Ok(v) = serde_json::from_str::<Value>(message[body_at..body_at + len].trim()) else {
        return (message.to_string(), None);
    };
    let mut prose = message[..start].to_string();
    prose.push_str(&message[body_at + len + 3..]);
    (prose.trim().to_string(), Some(v))
}

async fn submit_as(inner: &Arc<Inner>, c: &Conversation, input: &Value, source: Source) -> Result<ToolOutcome> {
    // A worker hands back a record, not only prose: what it ran, what it
    // assumed and what it could not settle. Through the tool it is required;
    // a CLI that did not give one is recorded as "not reported".
    let record = match delivery_record(input) {
        Ok(r) => r,
        Err(e) if source == Source::Tool => {
            return Ok(ToolOutcome::Failure(format!("Nothing was submitted: {e:#}."), "malformed delivery record".into()));
        }
        Err(_) => None,
    };
    if record.is_none() && source == Source::Tool && c.kind == AgentKind::Worker {
        return Ok(ToolOutcome::Failure(
            "Nothing was submitted: a delivery needs its record as well as the summary. Add `checks_run` (each {command, result, exit_status}), `assumptions` and `open_questions`, using [] where there is nothing to say, then call submit_deliverable again.".into(),
            "delivery without a record".into(),
        ));
    }
    let mut deliverable = Deliverable {
        summary: input["summary"]
            .as_str()
            .context("missing summary")?
            .to_string(),
        files: input["files"]
            .as_array()
            .or_else(|| input["files_changed"].as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|f| f.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default(),
        diff_stat: None,
        changes: vec![],
        check_passed: None,
        ..Default::default()
    };
    if let Some((checks, assumptions, questions)) = record {
        deliverable.checks_run = checks;
        deliverable.assumptions = assumptions;
        deliverable.open_questions = questions;
        deliverable.reported = true;
    }
    let (depth, parent) = {
        let s = inner.state.lock().unwrap();
        (s.agents[c.id].depth, s.agents[c.id].parent)
    };
    let ticket = c
        .ticket
        .as_ref()
        .and_then(|k| inner.state.lock().unwrap().ticket(k).cloned());
    let isolated_worker = inner.isolated() && c.kind == AgentKind::Worker;

    // 1. Snapshot the work on the agent's branch.
    if isolated_worker {
        let (dir, branch) = inner.home(c.id);
        let (_, parent_branch) = inner.home(parent.unwrap_or(MAIN));
        let _g = inner.git.lock().await;
        let first = deliverable.summary.lines().next().unwrap_or("").to_string();
        let msg = format!(
            "{}: {}",
            c.ticket.as_deref().unwrap_or("work"),
            truncate(&first, 60)
        );
        git::commit_all(&dir, &msg).await?;
        deliverable.diff_stat = git::diff_stat(&dir, &parent_branch, &branch)
            .await
            .ok()
            .filter(|d| !d.is_empty());
        deliverable.changes = git::numstat(&dir, &parent_branch, &branch)
            .await
            .unwrap_or_default();
    }

    // 1b. Rampart's sealed tests (PLAN §7): hash-verified, run, flake-checked,
    // then the change is mutated to score them. Failing is §7.4 evidence.
    if c.kind == AgentKind::Worker {
        let seal = {
            let s = inner.state.lock().unwrap();
            s.rampart.seal.clone().filter(|_| c.ticket.as_ref().is_some_and(|k| s.rampart.tickets.contains(k)))
        };
        if let Some(seal) = seal {
            if let Some(out) = sealed_gate(inner, c, &seal, &mut deliverable).await? {
                return Ok(out);
            }
        }
    }

    // 2. The ticket's check gates review. Failing it is escalation evidence.
    if let Some(check) = ticket.as_ref().and_then(|t| t.check.clone()) {
        let (code, out) = c.ws.sh(&check).await?;
        if code != 0 {
            let before = inner.state.lock().unwrap().agents[c.id].log.iter().filter(|e| e.text.contains("CHECK FAILED")).count();
            let advise = if before >= 1 && inner.cfg.advisor.model.is_some() {
                "\nThis check has now failed twice: consult the advisor before your next attempt. Are you fixing the root cause, or going round in circles?"
            } else {
                ""
            };
            return Ok(ToolOutcome::Failure(
                format!(
                    "CHECK FAILED: `{check}` exited {code}. Nothing was sent for review.\n{}\nFix it, then call submit_deliverable again.{advise}",
                    truncate(&out, 3000)
                ),
                "check failed".into(),
            ));
        }
        deliverable.check_passed = Some(check);
    }
    // The project's policy is a person's to change. A delivery that edits the
    // file is held for one, whoever would otherwise have approved it: merged
    // into the run branch and then into the workspace, it would be the next
    // session's policy.
    let edits_policy = deliverable.changes.iter().any(|f| f.path == "backspace.toml");
    if edits_policy {
        deliverable.summary = format!("Changes project policy (backspace.toml): {}", deliverable.summary);
        inner.log(c.id, LogKind::System, "this delivery edits backspace.toml, so it waits for a person even where deliveries are approved automatically");
    }
    inner.agent(c.id, |a| a.deliverable = Some(deliverable.clone()));

    // 3. Review: the agent's manager for deep work, otherwise the human.
    let manager_reviews =
        c.kind == AgentKind::Worker && depth > inner.cfg.orchestrator.human_review_depth && !edits_policy;
    if !manager_reviews && (!inner.cfg.orchestrator.auto_approve || edits_policy) {
        if let Some(k) = &c.ticket {
            inner.ticket(k, |t| t.state = TicketState::InReview);
        }
        let approval = Approval {
            id: 0,
            kind: ApprovalKind::Deliverable,
            agent: c.id,
            deliverable: deliverable.clone(),
            tickets: c.ticket.iter().cloned().collect(),
            state: ApprovalState::Pending,
        };
        if let Verdict::Rejected(feedback) = await_verdict(inner, approval).await {
            if let Some(k) = &c.ticket {
                inner.ticket(k, |t| {
                    t.state = TicketState::InProgress;
                    t.notes.push(format!("rejected by the user: {feedback}"));
                });
            }
            return Ok(ToolOutcome::Failure(
                format!("REJECTED by the user. Feedback: {feedback}\nAddress it, then call submit_deliverable again."),
                "rejected by the user".into(),
            ));
        }
    }

    // 4. Land it on the parent's branch.
    if isolated_worker {
        let (_, branch) = inner.home(c.id);
        let (into, parent_branch) = inner.home(parent.unwrap_or(MAIN));
        let _g = inner.git.lock().await;
        let msg = format!(
            "backspace: merge {}",
            c.ticket.as_deref().unwrap_or(&branch)
        );
        // The receipt names the branch's tip: a revised delivery has a new tip
        // and merges again; the same tip, after a crash, does not merge twice.
        let tip = git::head(&inner.home(c.id).0).await.unwrap_or_default();
        let receipt = format!("merge:{branch}@{tip}->{parent_branch}");
        let begun = match (&inner.receipts, tip.is_empty()) {
            (Some(r), false) => r.begin(&receipt, "merge").ok(),
            _ => None,
        };
        match begun {
            Some(crate::receipts::Begin::Done(_)) => {
                inner.log(c.id, LogKind::System, format!("`{branch}` at {tip} was already merged into `{parent_branch}` before a restart; not merged again"));
            }
            _ => {
                if let Some(crate::receipts::Begin::CutOff { attempts }) = begun {
                    inner.log(c.id, LogKind::System, format!("the merge into `{parent_branch}` was cut off by a restart (attempt {attempts}); git decides what is left to do"));
                }
                match git::merge(&into, &branch, &msg).await? {
                    git::Merge::Conflict(files) => {
                        if let Some(r) = &inner.receipts {
                            let _ = r.abandon(&receipt);
                        }
                        return Ok(ToolOutcome::Text(format!(
                            "Accepted, but merging into `{parent_branch}` conflicts in:\n{files}\nIn your worktree run `git merge {parent_branch}`, resolve the conflicts, commit, and call submit_deliverable again."
                        )));
                    }
                    git::Merge::Merged => {
                        if let Some(r) = &inner.receipts {
                            let _ = r.done(&receipt, "merged");
                        }
                    }
                }
            }
        }
    }

    let note = if manager_reviews {
        "Merged and sent to your manager for review. If they request changes, you will be reopened."
    } else if inner.cfg.orchestrator.auto_approve && !edits_policy {
        "Auto-approved."
    } else {
        "Approved by the user."
    };
    Ok(ToolOutcome::Delivered(deliverable, note.into()))
}

// ---------------------------------------------------------------- tickets

async fn create_tickets(inner: &Arc<Inner>, caller: AgentId, input: &Value) -> Result<String> {
    let (keys, needs_approval) = create_batch(inner, caller, input, true)?;
    if !needs_approval {
        return Ok(format!("Created {}. Dispatch them with work_tickets.", keys.join(", ")));
    }
    Ok(approve_plan(inner, caller, keys).await)
}

/// Add a batch of tickets (proposed when the plan needs your approval).
/// Returns their keys and whether it does. `planned`: the planner made it,
/// so it answers to gate 2; a task you started yourself does not.
fn create_batch(inner: &Inner, caller: AgentId, input: &Value, planned: bool) -> Result<(Vec<String>, bool)> {
    // The task's path decides what may be planned (intake.rs): research plans
    // nothing; a one-shot files exactly one validated ticket. A CLI planner
    // never has either path (main_loop refuses it before the CLI runs), so the
    // bridge's `/v1/plan/*` reaching this under one is defence in depth.
    let path = if caller == MAIN { inner.state.lock().unwrap().intake.path } else { None };
    let spec = match path {
        Some(TaskType::Research) => bail!("{}", intake::refusal(TaskType::Research, "create_tickets")),
        Some(TaskType::OneShot) => {
            // The slot is held by the one-shot's ticket for as long as there is
            // one. A ticket that was dropped (gone, or wontfix) no longer holds
            // it; a failed one still does, and is retried rather than replaced.
            let held = {
                let s = inner.state.lock().unwrap();
                s.intake.spec_key.clone().and_then(|k| s.ticket(&k).map(|t| (k, t.state)))
            };
            match held {
                Some((k, TicketState::Failed)) => bail!("this one-shot already has its ticket (`{k}`), which failed: call work_tickets to try it again"),
                Some((k, st)) if st != TicketState::Wontfix => bail!("this one-shot already has its ticket (`{k}`): call work_tickets"),
                _ => {}
            }
            Some(intake::OneShotSpec::from_tickets(input)?)
        }
        _ => None,
    };
    let one_shot = spec.is_some();
    let specs = input["tickets"]
        .as_array()
        .context("`tickets` must be an array")?;
    if specs.is_empty() {
        bail!("no tickets given");
    }
    // A one-shot's lightweight spec stands in for the plan, so there is no plan gate.
    let needs_approval =
        caller == MAIN && inner.cfg.workflow.plan_approval && !inner.cfg.orchestrator.auto_approve && !one_shot;
    let state = if needs_approval {
        TicketState::Proposed
    } else {
        TicketState::ReadyForAgent
    };

    let batch: Vec<Ticket> = inner.update(|s| -> Result<Vec<Ticket>> {
        let mut batch: Vec<Ticket> = Vec::new();
        for (i, spec) in specs.iter().enumerate() {
            let t = Ticket::from_json(spec, s.tickets.len() + i + 1, caller, state)?;
            if s.ticket(&t.key).is_some()
                || s.agents.iter().any(|a| a.key == t.key)
                || batch.iter().any(|b| b.key == t.key)
            {
                bail!("duplicate ticket key `{}`", t.key);
            }
            // Sibling-only, listed-before edges keep the wait graph acyclic.
            for b in &t.blocked_by {
                let known = batch.iter().any(|x| &x.key == b)
                    || s.ticket(b).is_some_and(|x| x.owner == caller);
                if !known {
                    bail!(
                        "ticket `{}` is blocked by `{b}`, which is not one of your earlier tickets",
                        t.key
                    );
                }
            }
            batch.push(t);
        }
        if caller == MAIN && planned && path == Some(TaskType::Long) {
            // The long path's planning stage (M4): no ticket before the
            // checklist passed and the user said yes to that exact spec.
            if let Some(why) = crate::planning::ticket_refusal(&s.planning, &inner.root) {
                bail!("{why}");
            }
        }
        if caller == MAIN && planned && path == Some(TaskType::Long) {
            // These are built against spec.md, so Rampart's seal holds them.
            s.rampart.tickets.extend(batch.iter().map(|t| t.key.clone()));
        }
        if caller == MAIN && planned && !one_shot {
            // Earlier tickets count toward coverage only where they said what they cover.
            let earlier = s.tickets.iter().filter(|t| t.owner == MAIN && !t.covers.is_empty() && t.state != TicketState::Wontfix);
            plan_gate(&inner.root, earlier.chain(batch.iter()))?;
        }
        s.tickets.extend(batch.iter().cloned());
        Ok(batch)
    })?;
    if caller == MAIN && planned && !needs_approval && !one_shot {
        plan_passed(&inner.root, GateBy::Rules);
    }
    for t in &batch {
        t.write(&inner.root);
    }
    if let Some(spec) = spec {
        let rel = spec.write(&inner.root).with_context(|| format!("filed ticket `{}` but could not write its handoff file", spec.key))?;
        inner.update(|s| s.intake.spec_key = Some(spec.key.clone()));
        inner.save();
        inner.log(MAIN, LogKind::System, format!("one-shot spec handed off at {rel}"));
    }
    Ok((batch.iter().map(|t| t.key.clone()).collect(), needs_approval))
}

/// May agent `me` call these models? Its role decides the list (an agent
/// that may create tickets is orchestration); an unknown agent is refused.
fn policy_model(inner: &Inner, body: &Value) -> Result<String> {
    let me = body["me"].as_str().unwrap_or("");
    let role = {
        let s = inner.state.lock().unwrap();
        let a = s.agents.iter().find(|a| a.key == me).ok_or_else(|| anyhow!("no agent `{me}` in this project"))?;
        GateRole::of(a.kind, a.kind == AgentKind::Main)
    };
    let models: Vec<&str> = body["models"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    if models.is_empty() {
        bail!("no models named");
    }
    for m in &models {
        inner.gateway.check_model(role, m).map_err(|r| anyhow!("the project's model policy does not allow `{m}`: {r}"))?;
    }
    Ok(format!("allowed: {}", models.join(", ")))
}

/// `submit_spec`: the long path's planning stage (planning.rs). The typed
/// checklist is judged by rules; once every other item is met the baseline is
/// captured in the planner's workspace; a full pass writes spec.md and asks
/// the user for a yes. Every answer is recorded on the phase (by rules: a
/// pass here does not open the gate, the user's yes does).
async fn submit_spec(inner: &Arc<Inner>, input: &Value) -> Result<String> {
    use crate::planning;
    if inner.state.lock().unwrap().intake.path != Some(TaskType::Long) {
        bail!("submit_spec is the long path's planning stage, and this task is not on the long path");
    }
    let plan = planning::PlanSpec::from_json(input)?;
    let mut checklist = planning::check(&plan, None);
    let mut baseline = None;
    if checklist.ready_to_capture()
        && !matches!(plan.baseline, None | Some(planning::BaselineSpec::Research))
    {
        // No command runs before the user approved that exact list.
        let cmds = planning::commands(&plan);
        let hash = planning::commands_sha256(&plan);
        let approved = inner.state.lock().unwrap().planning.commands_approved_sha256.clone();
        if !cmds.is_empty() && approved.as_deref() != Some(hash.as_str()) {
            inner.update(|s| {
                s.planning = planning::PlanningState {
                    awaiting_commands: true,
                    commands_sha256: Some(hash.clone()),
                    commands_approved_sha256: approved.clone(),
                    ..Default::default()
                }
            });
            inner.save();
            inner.log(MAIN, LogKind::Assistant, planning::commands_ask(&plan));
            return Ok(format!(
                "Every other checklist item is met, but the baseline commands have not run: the user has been asked to approve these {} command(s) first. End your turn now; after their yes, call submit_spec again with the same plan. A changed command needs a new approval.",
                cmds.len()
            ));
        }
        let b = planning::capture(&plan, &inner.workspace(&inner.run_dir), &inner.root).await;
        let path = inner.root.join(planning::BASELINE);
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(&path, serde_json::to_string_pretty(&b)?)?;
        checklist = planning::check(&plan, Some(&b));
        baseline = Some(b);
    }
    let at = crate::chat::now_ms();
    let mut phase = crate::phase::PhaseState::load(&inner.root);
    if !checklist.passed() {
        let gaps = checklist.gaps();
        inner.update(|s| s.planning = planning::PlanningState { commands_approved_sha256: s.planning.commands_approved_sha256.clone(), ..Default::default() });
        inner.save();
        phase.record_checklist(false, at, planning::SPEC, &gaps.join("; "));
        let _ = phase.save(&inner.root);
        inner.log(MAIN, LogKind::System, format!("planning: checklist refused ({} of 7 met)", 7 - gaps.len()));
        bail!(
            "The checklist refused this plan:\n{}\nAsk the user what only they can answer, fix the rest, and call submit_spec again.",
            gaps.iter().map(|g| format!("- {g}")).collect::<Vec<_>>().join("\n")
        );
    }
    let baseline = baseline.expect("a passed checklist has a captured baseline");
    let md = planning::render(&plan, &baseline, &checklist);
    let path = inner.root.join(planning::SPEC);
    let tmp = path.with_extension("md.tmp");
    std::fs::write(&tmp, &md)?;
    std::fs::rename(&tmp, &path)?;
    // The typed plan, for Verify to judge the finished run against.
    std::fs::write(inner.root.join(crate::deliver::PLAN_JSON), serde_json::to_string_pretty(&plan)?)?;
    let hash = planning::sha256_hex(md.as_bytes());
    inner.update(|s| {
        s.planning = planning::PlanningState {
            spec_sha256: Some(hash.clone()),
            passed: true,
            awaiting_yes: true,
            commands_sha256: s.planning.commands_sha256.clone(),
            commands_approved_sha256: s.planning.commands_approved_sha256.clone(),
            ..Default::default()
        }
    });
    inner.save();
    phase.record_checklist(true, at, planning::SPEC, &format!("every item met; sha256 {hash}"));
    let _ = phase.save(&inner.root);
    inner.log(
        MAIN,
        LogKind::Assistant,
        format!(
            "{} is ready: the checklist passed (7 of 7) and the {} baseline is captured.\n\n{}\n\nReply **yes** to approve this spec, or tell me what to change.",
            planning::SPEC,
            baseline.kind,
            checklist.items.iter().map(|c| format!("- {}: {}", c.item.label(), c.note)).collect::<Vec<_>>().join("\n")
        ),
    );
    Ok(format!(
        "The checklist passed and {} is written (sha256 {hash}). The user has been asked for a yes: end your turn now. create_tickets is refused until they say yes.",
        planning::SPEC
    ))
}

/// The user's answer to the baseline commands put to them: a plain yes
/// approves that exact list; nothing runs until the planner submits again.
fn commands_answer(inner: &Inner, text: &str) -> String {
    let mut st = inner.state.lock().unwrap().planning.clone();
    let (pass_on, note) = crate::planning::answer_commands(&mut st, text);
    inner.update(|s| s.planning = st);
    inner.save();
    inner.log(MAIN, LogKind::System, note);
    pass_on
}

/// The user's answer to a spec put to them: a plain yes approves that exact
/// file (its hash), and opens the phase gate as a person's decision.
fn spec_answer(inner: &Inner, text: &str) -> String {
    let mut st = inner.state.lock().unwrap().planning.clone();
    let (pass_on, note) = crate::planning::answer(&mut st, &inner.root, text);
    let approved = st.approved_sha256.is_some();
    inner.update(|s| s.planning = st);
    inner.save();
    if approved {
        let mut phase = crate::phase::PhaseState::load(&inner.root);
        phase.record_checklist_yes(crate::chat::now_ms(), crate::planning::SPEC);
        let _ = phase.save(&inner.root);
    }
    inner.log(MAIN, LogKind::System, note);
    pass_on
}

/// Gate 2, when the project has a SPEC.md (Plan mode wrote one): no tickets
/// before the spec gate passed, and the plan must cover every acceptance line
/// by rules alone (spec::coverage). A refusal is recorded and named back to
/// the planner; without a SPEC.md (Fast) there is no gate.
fn plan_gate<'a>(root: &Path, tickets: impl Iterator<Item = &'a Ticket>) -> Result<()> {
    let Ok(spec) = std::fs::read_to_string(root.join(crate::spec::FILE)) else { return Ok(()) };
    let mut phase = crate::phase::PhaseState::load(root);
    if phase.phase == crate::phase::Phase::Specify {
        bail!("{} hasn't passed its gate yet; finish the spec in Plan mode before making tickets", crate::spec::FILE);
    }
    let tickets: Vec<(&str, &[String])> = tickets.map(|t| (t.key.as_str(), t.covers.as_slice())).collect();
    let gaps = crate::spec::coverage(&spec, &tickets);
    if gaps.is_empty() {
        return Ok(());
    }
    if phase.phase == crate::phase::Phase::Plan {
        phase.record(false, GateBy::Rules, crate::chat::now_ms(), PLAN_ARTIFACT, &gaps.join("; "));
        let _ = phase.save(root);
    }
    bail!(
        "The plan doesn't cover {} (gate 2 refused it):\n{}\nGive each ticket `covers` with the acceptance lines it delivers (A1 is the first) and call create_tickets again.",
        crate::spec::FILE,
        gaps.iter().map(|g| format!("- {g}")).collect::<Vec<_>>().join("\n")
    )
}

const PLAN_ARTIFACT: &str = ".backspace/tickets";

/// The plan was accepted: by the rules alone, or by you on top of them.
fn plan_passed(root: &Path, by: GateBy) {
    if !root.join(crate::spec::FILE).exists() {
        return;
    }
    let mut phase = crate::phase::PhaseState::load(root);
    if phase.phase == crate::phase::Phase::Plan {
        phase.record(true, by, crate::chat::now_ms(), PLAN_ARTIFACT, "every acceptance line has a ticket");
        let _ = phase.save(root);
    }
}

/// Ask for your verdict on proposed tickets; on a no they are discarded.
async fn approve_plan(inner: &Arc<Inner>, caller: AgentId, keys: Vec<String>) -> String {
    let batch: Vec<Ticket> = {
        let s = inner.state.lock().unwrap();
        keys.iter().filter_map(|k| s.ticket(k).cloned()).collect()
    };
    let summary = batch
        .iter()
        .map(|t| {
            let blocked = if t.blocked_by.is_empty() {
                String::new()
            } else {
                format!(" (after {})", t.blocked_by.join(", "))
            };
            let criteria: Vec<String> = t.acceptance.iter().map(|a| format!("  - {a}")).collect();
            format!(
                "{}. {}: {}{blocked}\n{}",
                t.num,
                t.key,
                t.title,
                criteria.join("\n")
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let approval = Approval {
        id: 0,
        kind: ApprovalKind::Plan,
        agent: caller,
        deliverable: Deliverable {
            summary,
            files: vec![],
            diff_stat: None,
            changes: vec![],
            check_passed: None,
            ..Default::default()
        },
        tickets: keys.clone(),
        state: ApprovalState::Pending,
    };
    match await_verdict(inner, approval).await {
        Verdict::Approved => {
            for k in &keys {
                inner.ticket(k, |t| t.state = TicketState::ReadyForAgent);
            }
            if caller == MAIN {
                plan_passed(&inner.root, GateBy::Human);
            }
            format!(
                "Plan APPROVED by the user: {}. Dispatch with work_tickets.",
                keys.join(", ")
            )
        }
        Verdict::Rejected(feedback) => {
            inner.update(|s| s.tickets.retain(|t| !keys.contains(&t.key)));
            for t in &batch {
                let _ = std::fs::remove_file(
                    inner
                        .root
                        .join(format!(".backspace/tickets/{:02}-{}.md", t.num, t.key)),
                );
            }
            format!(
                "Plan REJECTED by the user; those tickets were discarded. Feedback: {feedback}\nRevise the plan and call create_tickets again."
            )
        }
    }
}

async fn work_tickets(inner: &Arc<Inner>, caller: AgentId, input: &Value) -> Result<String> {
    // The long path (PLAN §6): no worker before Rampart's tests are sealed.
    // The first dispatch starts Rampart, with the approved spec and nothing else.
    // Only the long task's own tickets wait: a task started alongside does not.
    let held = {
        let s = inner.state.lock().unwrap();
        let wanted: Vec<String> = match input["keys"].as_array() {
            Some(a) => a.iter().filter_map(|k| k.as_str().map(String::from)).collect(),
            None => s.tickets.iter().filter(|t| t.owner == caller && matches!(t.state, TicketState::ReadyForAgent | TicketState::Failed)).map(|t| t.key.clone()).collect(),
        };
        caller == MAIN && s.intake.path == Some(TaskType::Long) && wanted.iter().any(|k| s.rampart.tickets.contains(k))
    };
    if held {
        let why = crate::rampart::work_refusal(&inner.state.lock().unwrap().rampart);
        if let Some(why) = why {
            start_rampart(inner, None);
            bail!("{why}");
        }
    }
    let requested: Option<Vec<String>> = input["keys"].as_array().map(|a| {
        a.iter()
            .filter_map(|k| k.as_str().map(String::from))
            .collect()
    });

    let ids: Vec<(AgentId, String)> = inner.update(|s| -> Result<Vec<(AgentId, String)>> {
        let keys: Vec<String> = match &requested {
            Some(k) => k.clone(),
            None => {
                let mut keys: Vec<String> = s
                    .tickets
                    .iter()
                    .filter(|t| t.owner == caller && t.state == TicketState::ReadyForAgent)
                    .map(|t| t.key.clone())
                    .collect();
                // A one-shot's failed ticket is the task's own: "dispatch what
                // is ready" tries it again, as create_tickets' refusal says.
                if caller == MAIN && s.intake.path == Some(TaskType::OneShot) {
                    if let Some(k) = s.intake.spec_key.clone() {
                        if s.ticket(&k).is_some_and(|t| t.owner == caller && t.state == TicketState::Failed) && !keys.contains(&k) {
                            keys.push(k);
                        }
                    }
                }
                keys
            }
        };
        if keys.is_empty() {
            bail!("no tickets ready for agents; create_tickets first");
        }
        for k in &keys {
            let t = s.ticket(k).ok_or_else(|| anyhow!("no ticket `{k}`"))?;
            if t.owner != caller {
                bail!("ticket `{k}` is not yours to dispatch");
            }
            if !matches!(t.state, TicketState::ReadyForAgent | TicketState::Failed) {
                bail!("ticket `{k}` is {}, not ready-for-agent", t.state.label());
            }
            for b in &t.blocked_by {
                let bt = s.ticket(b).ok_or_else(|| anyhow!("no ticket `{b}`"))?;
                if !bt.state.is_settled() && !keys.contains(b) {
                    bail!("ticket `{k}` is blocked by `{b}` ({}); dispatch them together", bt.state.label());
                }
            }
        }
        let remaining = inner.cfg.orchestrator.max_subagents.saturating_sub(s.subagent_count());
        if keys.len() > remaining {
            bail!("agent cap reached: {} tickets, {remaining} agents left. Merge tickets or do small ones yourself.", keys.len());
        }
        let depth = s.agents[caller].depth + 1;
        let mut out = Vec::new();
        for k in keys {
            let id = s.agents.len();
            let t = s.ticket_mut(&k).unwrap();
            t.assignee = Some(id);
            t.state = TicketState::Queued;
            let mut rec = new_record(id, AgentKind::Worker, Some(caller), depth, format!("{k}#{id}"), t.title.clone());
            rec.ticket = Some(k.clone());
            rec.budget_usd = t.budget_usd;
            rec.brief = t.what_to_build.clone();
            s.agents.push(rec);
            out.push((id, k));
        }
        Ok(out)
    })?;
    for (_, k) in &ids {
        let t = inner.state.lock().unwrap().ticket(k).cloned();
        if let Some(t) = t {
            t.write(&inner.root);
        }
    }
    inner.save();

    let mut handles = Vec::new();
    for (id, key) in &ids {
        let (tx, rx) = watch::channel(false);
        inner.done.lock().unwrap().insert(key.clone(), rx);
        let (inner2, id, key) = (inner.clone(), *id, key.clone());
        let h = tokio::spawn(async move {
            let res = run_worker(inner2.clone(), id).await;
            settle(&inner2, id, &key, &res);
            inner2.tasks.lock().unwrap().remove(&id);
            let _ = tx.send(true);
            res
        });
        inner.tasks.lock().unwrap().insert(id, h.abort_handle());
        handles.push(h);
    }

    let mut report = Vec::new();
    for ((id, _), h) in ids.iter().zip(handles) {
        let res = h
            .await
            .map_err(|e| if e.is_cancelled() { anyhow!("stopped by the user") } else { anyhow!("crashed: {e}") })
            .and_then(|r| r);
        report.push(report_line(inner, *id, res));
    }
    // Tickets filed and triaged while these ran.
    let fresh: Vec<String> = inner
        .state
        .lock()
        .unwrap()
        .tickets
        .iter()
        .filter(|t| {
            t.owner == caller
                && matches!(
                    t.state,
                    TicketState::ReadyForAgent
                        | TicketState::ReadyForHuman
                        | TicketState::NeedsInfo
                        | TicketState::NeedsTriage
                )
        })
        .map(|t| format!("- `{}` {} [{}]", t.key, t.title, t.state.label()))
        .collect();
    if !fresh.is_empty() {
        report.push(format!(
            "## Open tickets you own\n{}\nDispatch the ready-for-agent ones with work_tickets if they belong in scope.",
            fresh.join("\n")
        ));
    }
    Ok(report.join("\n\n"))
}

/// Mark a finished worker and its ticket, and log the routing outcome.
fn settle(inner: &Inner, id: AgentId, key: &str, res: &Result<Deliverable>) {
    inner.trace_finish(id, res.as_ref().err().map(|e| format!("{e:#}")));
    match res {
        Ok(_) => {
            inner.notes_up(id);
            inner.set_status(id, AgentStatus::Approved)
        }
        Err(e) => {
            inner.log(id, LogKind::Error, format!("{e:#}"));
            inner.set_status(id, AgentStatus::Failed);
        }
    }
    inner.ticket(key, |t| {
        t.state = if res.is_ok() {
            TicketState::Done
        } else {
            TicketState::Failed
        }
    });

    // Outcome log: the raw material for learning which routes actually work.
    let line = {
        let s = inner.state.lock().unwrap();
        let a = &s.agents[id];
        json!({
            "ticket": key,
            "title": a.title,
            "brief_chars": a.brief.len(),
            "final": a.decision.as_ref().map(|d| json!({"model": d.model, "effort": d.effort})),
            "escalations": a.escalations,
            "cost_usd": a.cost_usd,
            "outcome": if res.is_ok() { "done" } else { "failed" },
        })
    };
    let path = inner.root.join(".backspace/outcomes.jsonl");
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        use std::io::Write;
        let _ = writeln!(f, "{line}");
    }
    inner.ledger.lock().unwrap().task_finished(key, res.is_ok());
    emit_metrics(inner);
}

/// Explicit BoxFuture return type breaks the drive → work_tickets →
/// One worker: pick a model, get its own branch and worktree, build the
/// ticket, submit it (commit → check → review → merge). `session` is a coding
/// CLI session to answer in, which is how a worker a restart cut off carries
/// on in the same conversation instead of starting cold.
///
/// Everything below `blockers` is shared with `resume`, so a resumed ticket
/// goes through the same check, review and merge as a fresh one.
fn run_worker(inner: Arc<Inner>, id: AgentId) -> BoxFuture<'static, Result<Deliverable>> {
    run_worker_with(inner, id, None, false)
}

fn run_worker_with(
    inner: Arc<Inner>,
    id: AgentId,
    session: Option<String>,
    interrupted: bool,
) -> BoxFuture<'static, Result<Deliverable>> {
    async move {
        // A worker a restart cut off keeps the worktree it already has: only
        // the process went away, so re-adding the worktree would either fail
        // or (worse) wipe what it built. `resume` already marked it running.
        if interrupted {
            inner.log(
                id,
                LogKind::System,
                "carrying on from a restart: this worktree already holds what you did",
            );
        }
        let key = inner.state.lock().unwrap().agents[id]
            .ticket
            .clone()
            .context("worker without ticket")?;
        let blockers = inner
            .state
            .lock()
            .unwrap()
            .ticket(&key)
            .context("ticket vanished")?
            .blocked_by
            .clone();
        for b in &blockers {
            let rx = inner.done.lock().unwrap().get(b).cloned();
            if let Some(mut rx) = rx {
                let _ = rx.wait_for(|done| *done).await;
            }
        }

        // The worker starts from files, not from summaries of summaries: the
        // person's own words (request.rs), the agreed spec, the tickets above
        // it and its blockers' delivery records, written into its directory.
        let (brief, context, depth, parent, mut handoff) = {
            let s = inner.state.lock().unwrap();
            let me = &s.agents[id];
            let t = s.ticket(&key).context("ticket vanished")?;
            let deps: Vec<(String, String)> = t
                .blocked_by
                .iter()
                .filter_map(|b| s.ticket(b))
                .map(|bt| {
                    let del = bt.assignee.and_then(|a| s.agents[a].deliverable.clone());
                    let md = match (bt.state, del) {
                        (TicketState::Done, Some(d)) => format!(
                            "# `{}`: {}\n\nStatus: done and merged into your base, from branch `{}`; its changes are already in your directory, and `git log -p` shows them.\n\n{}",
                            bt.key,
                            bt.title,
                            git::branch_name(&bt.key),
                            d.record()
                        ),
                        _ => format!(
                            "# `{}`: {}\n\nFAILED: none of it is in your base. Work around it or report the gap.\n",
                            bt.key, bt.title
                        ),
                    };
                    (bt.key.clone(), md)
                })
                .collect();
            // This ticket first, then the tickets of the agents above it.
            let tickets: Vec<(String, String)> = s
                .ancestry(id)
                .into_iter()
                .filter_map(|a| s.agents[a].ticket.clone())
                .filter_map(|k| s.ticket(&k).map(|t| (k, t.markdown())))
                .collect();
            let spec = std::fs::read_to_string(inner.root.join(crate::spec::FILE)).ok().or_else(|| {
                (s.intake.spec_key.as_deref() == Some(key.as_str()))
                    .then(|| std::fs::read_to_string(inner.root.join(crate::request::handoff_dir(&key)).join("spec.md")).ok())
                    .flatten()
            });
            let handoff = crate::request::Handoff {
                key: key.clone(),
                request: crate::request::load(&inner.root),
                spec,
                tickets,
                deps,
            };
            let rel = crate::request::handoff_dir(&key);
            let later = handoff.request.len().saturating_sub(1);
            let mut ctx = format!(
                "\n# Your handoff: read these before you start\n\nIn your directory, under `{rel}/`:\n- `request.md`: the person's own words, verbatim: the original request and {later} later message(s) or decision(s). It says what they want.\n"
            );
            if handoff.spec.is_some() {
                ctx.push_str("- `spec.md`: the agreed contract for this work. It says what was agreed to build.\n");
            }
            ctx.push_str(&format!("- `ticket-{key}.md`: your ticket"));
            if handoff.tickets.len() > 1 {
                ctx.push_str(", and `ticket-<key>.md` for each ticket above yours");
            }
            ctx.push('\n');
            if !handoff.deps.is_empty() {
                ctx.push_str("- `deps/<key>.md`: the delivery record of each ticket that blocked yours (below as well)\n");
            }
            ctx.push_str("\nThe request and the spec are not the same thing: one is what the person wants, the other what was agreed. Where they disagree, ask `main` instead of choosing.\n");
            match crate::request::original(&handoff.request) {
                Some(o) => {
                    let fence = "`".repeat(crate::request::longest_backtick_run(&o.text).max(2) + 1);
                    ctx.push_str(&format!("\n# The original request, verbatim\n\n{fence}text\n{}\n{fence}\n", o.text));
                }
                None => ctx.push_str("\n# The original request\n\nNone recorded: work from your ticket.\n"),
            }
            // The tickets above this one, whole: why it exists, without
            // anyone's summary of it.
            let above: Vec<String> = s
                .ancestry(id)
                .into_iter()
                .skip(1)
                .rev()
                .filter_map(|a| s.agents[a].ticket.clone())
                .filter_map(|k| s.ticket(&k))
                .map(|t| format!("- `{}` ({}): {}", t.key, t.title, t.what_to_build))
                .collect();
            if !above.is_empty() {
                ctx.push_str(&format!("\n# The tickets above yours, top first\n\n{}\n", above.join("\n")));
            }
            if !handoff.deps.is_empty() {
                ctx.push_str("\n# Tickets that blocked this one\n\n");
                ctx.push_str(&handoff.deps.iter().map(|(_, md)| md.replacen("# ", "## ", 1)).collect::<Vec<_>>().join("\n"));
            }
            if let Some(seal) = s.rampart.seal.as_ref().filter(|_| s.rampart.tickets.contains(&key)) {
                ctx.push_str("\n# Sealed tests\n\nRampart, an independent test writer, wrote these from the spec. They are in your directory and hash-locked: your delivery must pass every one of them as it is, and changing, skipping or deleting one gets it refused.\n");
                for f in &seal.files {
                    ctx.push_str(&format!("- `{}` ({}): `{}`\n", f.path, f.criteria.join(", "), f.command));
                }
            }
            if let Some(b) = me.budget_usd {
                ctx.push_str(&format!(
                    "\n\nYour budget, including anything you delegate: ${b:.2}."
                ));
            }
            (t.brief(), ctx, me.depth, me.parent.unwrap_or(MAIN), handoff)
        };

        inner.set_status(id, AgentStatus::Running);
        inner.ticket(&key, |t| t.state = TicketState::InProgress);
        let mut decision = inner
            .router
            .route_for(AgentRole::Sub, "workers", &brief, &context)
            .await?;
        inner.cap_start(&mut decision);
        announce_route(&inner, id, &decision);
        inner.trace_start(id, &format!("worker · {key}"), &brief);

        // Own branch, own worktree, forked from the parent's current work.
        let dir = if inner.isolated() {
            let (_, parent_branch) = inner.home(parent);
            let path = git::worktree_path(&inner.root, &key);
            let branch = git::branch_name(&key);
            // A resumed worker keeps its worktree; a fresh one gets one forked
            // from the parent's current work.
            if !(interrupted && path.is_dir()) {
                {
                    let _g = inner.git.lock().await;
                    git::add_worktree(&inner.root, &path, &branch, &parent_branch).await?;
                }
            }
            let (p, b) = (path.clone(), branch.clone());
            inner.agent(id, |a| {
                a.worktree = Some(p);
                a.branch = Some(b);
            });
            inner.log(
                id,
                LogKind::System,
                format!("working on branch `{branch}` from `{parent_branch}`"),
            );
            path
        } else {
            inner.root.clone()
        };

        // Fresh at every start, so a resumed worker sees what the person
        // said since.
        handoff.request = crate::request::load(&inner.root);
        handoff.write(&dir).with_context(|| format!("could not write `{key}`'s handoff files"))?;
        let first = format!("{brief}\n{context}");
        inner.ledger.lock().unwrap().task_started(&key);
        inner.log(id, LogKind::User, first.clone());
        let cli = inner
            .cfg
            .cli_of(&decision.model)
            .and_then(|p| p.cli.clone());
        let can_spawn = inner.can_spawn(depth);
        let mut c = Conversation {
            id,
            kind: AgentKind::Worker,
            path: None,
            ticket: Some(key),
            can_spawn,
            ws: inner.workspace(&dir),
            initial: decision.clone(),
            system: inner.system_prompt(AgentKind::Worker, depth, &decision),
            decision,
            messages: vec![Message::user_text(first.clone())],
            tools: tools_for(AgentKind::Worker, can_spawn),
            budget_warned_at: None,
            turns_total: 0,
            recent_calls: vec![],
        };
        let res = match &cli {
            Some(cli) => finish_cli(&inner, &mut c, cli, &dir, &first, session).await,
            None => finish(&inner, &mut c).await,
        };
        if c.initial.model != c.decision.model || c.initial.effort != c.decision.effort {
            inner.log(
                id,
                LogKind::System,
                format!(
                    "finished at {} @ {} (started {} @ {})",
                    c.decision.model, c.decision.effort, c.initial.model, c.initial.effort
                ),
            );
        }
        inner.parked.lock().unwrap().insert(id, c);
        res
    }
    .boxed()
}

const SCOUT_PROMPT: &str = "You are a scout: a fast, read-only helper. Answer the one question you are given by reading files and running read-only shell commands (ls, grep, cat, git log). Never change anything. Reply with a short, concrete summary: file paths with line numbers, names, the facts asked for. Under 200 words.";

/// Scouts: one small, fast, read-only agent per task, in parallel, each in
/// the asker's checkout. Returns their summaries.
async fn scouts(inner: &Arc<Inner>, c: &Conversation, input: &Value) -> Result<String> {
    let tasks: Vec<String> = input["tasks"]
        .as_array()
        .context("`tasks` must be a list")?
        .iter()
        .filter_map(|t| t.as_str().map(String::from))
        .take(inner.cfg.advisor.scouts.max(1))
        .collect();
    if tasks.is_empty() {
        bail!("give at least one task");
    }
    let model = inner
        .cfg
        .advisor
        .scout_model
        .clone()
        .filter(|m| inner.cfg.usable_models().iter().any(|u| &u.id == m))
        .or_else(|| inner.cfg.usable_models().into_iter().min_by_key(|m| m.tier).map(|m| m.id.clone()))
        .ok_or_else(|| anyhow!("no API model for scouts; read the files yourself"))?;
    // The smallest complete answer: if what scouts actually got is the tiny
    // local model, say so, so the log shows where the small jobs ran.
    let local = crate::prefs::Prefs::load()
        .subagent_model
        .filter(|m| m == &model)
        .map(|m| format!(" (a small model on this machine: {m})"))
        .unwrap_or_default();
    if !local.is_empty() {
        inner.log(c.id, LogKind::System, format!("scouts run on{local}"));
    }    let d = Decision { model, effort: Effort::Low, source: "scout".into(), confidence: 1.0, router_cost_usd: 0.0, cost_settled: false, note: None, triage: None };
    let (depth, dir) = {
        let s = inner.state.lock().unwrap();
        (s.agents[c.id].depth + 1, c.ws.root.clone())
    };
    let runs = tasks.iter().enumerate().map(|(i, task)| {
        let (inner, d, dir, task) = (inner.clone(), d.clone(), dir.clone(), task.clone());
        let parent = c.id;
        async move {
            let id = inner.update(|s| {
                let id = s.agents.len();
                let mut rec = new_record(id, AgentKind::Scout, Some(parent), depth, format!("scout-{id}"), truncate(&task, 60).to_string());
                rec.brief = task.clone();
                rec.decision = Some(d.clone());
                s.agents.push(rec);
                id
            });
            inner.log(id, LogKind::User, task.clone());
            inner.trace_start(id, &format!("scout · {}", truncate(&task, 40)), &task);
            let mut sc = Conversation {
                id,
                kind: AgentKind::Scout,
                path: None,
                ticket: None,
                can_spawn: false,
                ws: inner.workspace(&dir),
                initial: d.clone(),
                system: inner.system_prompt(AgentKind::Scout, depth, &d),
                decision: d,
                messages: vec![Message::user_text(task.clone())],
                tools: tools_for(AgentKind::Scout, false),
                budget_warned_at: None,
                turns_total: 0,
                recent_calls: vec![],
            };
            inner.set_status(id, AgentStatus::Running);
            let res = drive(&inner, &mut sc).await;
            let answer = sc.messages.iter().rev().find(|m| m.role == Role::Assistant).map(|m| {
                m.content.iter().filter_map(|b| if let Block::Text { text } = b { Some(text.as_str()) } else { None }).collect::<Vec<_>>().join("\n")
            }).unwrap_or_default();
            inner.set_status(id, if res.is_ok() { AgentStatus::Approved } else { AgentStatus::Failed });
            inner.trace_finish(id, res.as_ref().err().map(|e| format!("{e:#}")));
            let body = match res {
                Ok(_) if !answer.trim().is_empty() => answer,
                Ok(_) => "(no answer)".into(),
                Err(e) => format!("(failed: {e:#})"),
            };
            format!("## Scout {}: {task}\n{body}", i + 1)
        }
    });
    Ok(join_all(runs).await.join("\n\n"))
}

/// Another task, in parallel with whatever runs: a ticket of its own, on its
/// own branch and worktree, built by an agent that may plan sub-tickets;
/// reviewed and merged like any ticket. The main agent hears how it went.
fn start_task(inner: &Arc<Inner>, rt: &tokio::runtime::Handle, text: &str) -> Result<String> {
    let text = text.trim();
    if text.is_empty() {
        bail!("say what the task is");
    }
    // The project's own folder must still be there and reachable: ticket files
    // and a worktree are written under it, and a folder that has gone is not
    // recreated by a task started against it.
    if !inner.root.is_dir() {
        bail!("the project folder is not accessible ({}), so no task was started", inner.root.display());
    }
    // A research task makes no tickets or branches, and a one-shot has exactly
    // one ticket, its own: a task started alongside would break either.
    let open = inner.state.lock().unwrap().intake.path;
    if let Some(p @ (TaskType::Research | TaskType::OneShot)) = open {
        bail!("{}", intake::start_refusal(p));
    }
    let slug: String = text
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|w| !w.is_empty())
        .take(4)
        .collect::<Vec<_>>()
        .join("-");
    let key = {
        let s = inner.state.lock().unwrap();
        let base = if slug.is_empty() { "task".to_string() } else { slug };
        (1..).map(|n| if n == 1 { base.clone() } else { format!("{base}-{n}") })
            .find(|k| s.ticket(k).is_none() && !s.agents.iter().any(|a| &a.key == k))
            .unwrap()
    };
    let title: String = text.lines().next().unwrap_or(text).chars().take(70).collect();
    let input = json!({"tickets": [{"key": key, "title": title, "what_to_build": text,
        "acceptance": ["It does what the task asks", "Existing tests and checks still pass"]}]});
    create_batch(inner, MAIN, &input, false)?;
    // You asked for it: no plan approval; the work itself still comes to review.
    inner.ticket(&key, |t| t.state = TicketState::ReadyForAgent);
    inner.log(MAIN, LogKind::System, format!("started `{key}` in parallel: {title}"));
    let (i2, k2) = (inner.clone(), key.clone());
    rt.spawn(async move {
        let report = work_tickets(&i2, MAIN, &json!({ "keys": [k2] }))
            .await
            .unwrap_or_else(|e| format!("`{k2}` could not start: {e:#}"));
        i2.log(MAIN, LogKind::System, report);
    });
    Ok(key)
}

fn report_line(inner: &Inner, id: AgentId, res: Result<Deliverable>) -> String {
    let (key, title, depth, escalations, spent) = {
        let s = inner.state.lock().unwrap();
        let a = &s.agents[id];
        (
            a.ticket.clone().unwrap_or_else(|| a.key.clone()),
            a.title.clone(),
            a.depth,
            a.escalations.len(),
            s.subtree_cost(id),
        )
    };
    let esc = if escalations > 0 {
        format!(", escalated {escalations}x")
    } else {
        String::new()
    };
    let body = |d: &Deliverable| {
        format!(
            "{}\nFiles: {}\n{}",
            d.summary,
            d.files.join(", "),
            d.diff_stat.clone().unwrap_or_default()
        )
    };
    match res {
        Ok(d) if depth > inner.cfg.orchestrator.human_review_depth => format!(
            "## `{key}` {title}: MERGED, FOR YOUR REVIEW (${spent:.3}{esc})\n{}\nVerify it in your worktree (read the files, run the checks). If it falls short, call revise_ticket with specific feedback.",
            body(&d)
        ),
        Ok(d) => format!("## `{key}` {title}: APPROVED by the user and merged (${spent:.3}{esc})\n{}", body(&d)),
        Err(e) => format!("## `{key}` {title}: FAILED (${spent:.3}{esc})\n{e:#}"),
    }
}

/// Reopen one of the caller's tickets with feedback, one rung up the ladder.
async fn revise(inner: &Arc<Inner>, caller: AgentId, input: &Value) -> Result<String> {
    let key = input["key"].as_str().context("missing `key`")?.to_string();
    let feedback = input["feedback"].as_str().context("missing `feedback`")?;
    let id = {
        let s = inner.state.lock().unwrap();
        let t = s.ticket(&key).ok_or_else(|| anyhow!("no ticket `{key}`"))?;
        if t.owner != caller {
            bail!("`{key}` is not one of your tickets");
        }
        t.assignee
            .ok_or_else(|| anyhow!("`{key}` was never worked"))?
    };
    let mut c = inner
        .parked
        .lock()
        .unwrap()
        .remove(&id)
        .ok_or_else(|| anyhow!("`{key}` is still running or cannot be reopened"))?;

    let msg = format!("Your reviewer requested changes: {feedback}\nAddress this, then call submit_deliverable again.");
    inner.log(id, LogKind::User, msg.clone());
    c.messages.push(Message::user_text(msg));
    c.budget_warned_at = None;
    inner.ticket(&key, |t| {
        t.state = TicketState::InProgress;
        t.notes.push(format!("revision requested: {feedback}"));
    });
    inner.set_status(id, AgentStatus::Running);
    escalate(inner, &mut c, "reviewer requested changes");

    let res = finish(inner, &mut c).await;
    inner.parked.lock().unwrap().insert(id, c);
    settle(inner, id, &key, &res);
    Ok(report_line(inner, id, res))
}

/// Record a ticket that needs triage and start a triage agent for it.
fn file_ticket(
    inner: &Arc<Inner>,
    filer: AgentId,
    owner: AgentId,
    input: &Value,
) -> Result<String> {
    let title = input["title"].as_str().context("missing `title`")?;
    let slug: String = title
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|p| !p.is_empty())
        .take(4)
        .collect::<Vec<_>>()
        .join("-");
    let mut v = input.clone();
    let t = inner.update(|s| -> Result<Ticket> {
        let num = s.tickets.len() + 1;
        v["key"] = json!(format!(
            "{}-{num}",
            if slug.is_empty() { "ticket" } else { &slug }
        ));
        let mut t = Ticket::from_json(&v, num, owner, TicketState::NeedsTriage)?;
        t.notes.push(format!("filed by {}", s.agents[filer].title));
        s.tickets.push(t.clone());
        Ok(t)
    })?;
    t.write(&inner.root);
    tokio::spawn(run_triage(inner.clone(), t.key.clone()));
    Ok(format!(
        "Filed as `{}`. A triage agent will classify it; whoever owns it decides whether to schedule it.",
        t.key
    ))
}

fn run_triage(inner: Arc<Inner>, key: String) -> BoxFuture<'static, ()> {
    async move {
        let Some((id, brief, others, owner)) = ({
            let mut s = inner.state.lock().unwrap();
            s.ticket(&key).cloned().map(|t| {
                let others: Vec<String> = s
                    .tickets
                    .iter()
                    .filter(|o| o.key != key)
                    .map(|o| {
                        format!(
                            "- `{}` {} [{}]: {}",
                            o.key,
                            o.title,
                            o.state.label(),
                            truncate(&o.what_to_build, 200)
                        )
                    })
                    .collect();
                let id = s.agents.len();
                let depth = s.agents[t.owner].depth + 1;
                let mut rec = new_record(
                    id,
                    AgentKind::Triage,
                    Some(t.owner),
                    depth,
                    format!("triage-{key}"),
                    format!("Triage: {}", t.title),
                );
                rec.ticket = Some(key.clone());
                s.agents.push(rec);
                (id, t.markdown(), others.join("\n"), t.owner)
            })
        }) else {
            return;
        };
        inner.touch();

        let res: Result<Deliverable> = async {
            let mut d = inner
                .router
                .route_for(
                    AgentRole::Sub,
                    "triage",
                    &format!("Triage this ticket:\n{brief}"),
                    "",
                )
                .await?;
            inner.cap_start(&mut d);
            d.effort = d.effort.min(Effort::Low);
            announce_route(&inner, id, &d);
            let (dir, _) = inner.home(owner);
            let first =
                format!(
                "# Ticket to triage\n\n{brief}\n\n# Existing tickets (check for duplicates)\n\n{}",
                if others.is_empty() { "none".to_string() } else { others }
            );
            inner.log(id, LogKind::User, first.clone());
            inner.set_status(id, AgentStatus::Running);
            let mut c = Conversation {
                id,
                kind: AgentKind::Triage,
                path: None,
                ticket: Some(key.clone()),
                can_spawn: false,
                ws: inner.workspace(&dir),
                initial: d.clone(),
                system: inner.system_prompt(AgentKind::Triage, 0, &d),
                decision: d,
                messages: vec![Message::user_text(first)],
                tools: tools_for(AgentKind::Triage, false),
                budget_warned_at: None,
                turns_total: 0,
                recent_calls: vec![],
            };
            finish(&inner, &mut c).await
        }
        .await;
        match res {
            Ok(_) => inner.set_status(id, AgentStatus::Approved),
            Err(e) => {
                inner.log(id, LogKind::Error, format!("{e:#}"));
                inner.set_status(id, AgentStatus::Failed);
                inner.ticket(&key, |t| t.notes.push(format!("triage failed: {e:#}")));
            }
        }
    }
    .boxed()
}

fn triage(inner: &Arc<Inner>, c: &Conversation, input: &Value) -> Result<ToolOutcome> {
    use crate::ticket::Category;
    let key = c.ticket.clone().context("no ticket to triage")?;
    let state_s = input["state"].as_str().context("missing `state`")?;
    let state = TicketState::parse(state_s).ok_or_else(|| anyhow!("unknown state `{state_s}`"))?;
    let notes = input["notes"].as_str().unwrap_or("").to_string();
    let list = |k: &str| -> Option<Vec<String>> {
        input[k].as_array().map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect()
        })
    };
    inner
        .ticket(&key, |t| {
            t.state = state;
            if let Some(cat) = input["category"].as_str() {
                t.category = match cat {
                    "bug" => Category::Bug,
                    "enhancement" => Category::Enhancement,
                    _ => Category::Task,
                };
            }
            if let Some(w) = input["what_to_build"].as_str() {
                t.what_to_build = w.to_string();
            }
            if let Some(a) = list("acceptance") {
                t.acceptance = a;
            }
            if let Some(o) = list("out_of_scope") {
                t.out_of_scope = o;
            }
            if let Some(ch) = input["check"].as_str().filter(|x| !x.trim().is_empty()) {
                t.check = Some(ch.to_string());
            }
            if !notes.is_empty() {
                t.notes.push(format!("triage: {notes}"));
            }
        })
        .context("ticket vanished")?;
    let d = Deliverable {
        summary: format!("{key} → {}", state.label()),
        files: vec![],
        diff_stat: None,
        changes: vec![],
        check_passed: None,
        ..Default::default()
    };
    Ok(ToolOutcome::Delivered(d, "Triage recorded.".into()))
}

// ------------------------------------------------------------------ tools

// ------------------------------------------------------- Builder and Rampart

/// What Rampart may call, enforced in `run_tool` (PLAN §7.1).

fn submit_ramparts_tool() -> ToolDef {
    ToolDef {
        name: "submit_ramparts",
        description: "Submit your test suite. Each test is a file (path relative to the project root, and its full content), the shell command that runs it (exit 0 = pass), and the acceptance criteria it checks (\"A1\", …). Every criterion needs a test. Backspace runs each test several times on the baseline: each must fail every time. A refused suite comes back with what was wrong; an accepted one is sealed and hash-locked.",
        schema: json!({"type": "object", "properties": {
            "tests": {"type": "array", "items": {"type": "object", "properties": {
                "path": {"type": "string"},
                "content": {"type": "string"},
                "command": {"type": "string"},
                "criteria": {"type": "array", "items": {"type": "string"}}
            }, "required": ["path", "content", "command", "criteria"]}}
        }, "required": ["tests"]}),
    }
}

/// Tell the lead something from code (the next turn of the main loop).
fn wake(inner: &Inner, text: impl Into<String>) {
    if let Some(tx) = inner.wake_main.lock().unwrap().as_ref() {
        let _ = tx.send(text.into());
    }
}

/// spec.md's goal, for the failure digest.
fn spec_goal(root: &Path) -> String {
    let spec = std::fs::read_to_string(root.join(crate::planning::SPEC)).unwrap_or_default();
    spec.split("## Goal").nth(1).and_then(|g| g.split("\n## ").next()).map(|g| g.trim().to_string()).unwrap_or_default()
}

/// Keep a decision on a cheap rung (below the frontier) when an allowed
/// model there exists: Rampart starts cheap (PLAN §7.1).
fn cheap_rung(inner: &Inner, d: &mut Decision, role: GateRole) {
    use crate::ladder::{class_of, ModelClass};
    let Some(spec) = inner.cfg.model(&d.model) else { return };
    if class_of(spec) < ModelClass::Frontier {
        return;
    }
    let allowed = inner.cfg.usable_models();
    let allowed: Vec<&crate::config::ModelSpec> = allowed.into_iter().filter(|m| class_of(m) < ModelClass::Frontier && inner.gateway.check_model(role, &m.id).is_ok()).collect();
    // Another model than the lead's where one is allowed (M5 decision 1).
    let lead = inner.state.lock().unwrap().agents[0].decision.as_ref().map(|d| d.model.clone()).unwrap_or_default();
    let cheap = crate::rampart::pick_cheap(&allowed, &lead);
    let note = match cheap {
        Some(m) => {
            let n = format!("{} is a frontier model; Rampart starts on a cheap rung: {}", d.model, m.id);
            d.model = m.id.clone();
            n
        }
        None => format!("no model below the frontier is allowed, so Rampart runs on {}", d.model),
    };
    d.note = Some(match d.note.take() {
        Some(n) => format!("{n}\n{note}"),
        None => note,
    });
}

/// The cheapest frontier model this role may use, for the one §7.4 call.
fn frontier_model(inner: &Inner, role: GateRole) -> Option<String> {
    use crate::ladder::{class_of, ModelClass};
    inner
        .cfg
        .usable_models()
        .into_iter()
        .filter(|m| class_of(m) == ModelClass::Frontier && inner.gateway.check_model(role, &m.id).is_ok())
        .min_by(|a, b| a.output_usd_per_mtok.total_cmp(&b.output_usd_per_mtok).then(a.input_usd_per_mtok.total_cmp(&b.input_usd_per_mtok)).then_with(|| a.id.cmp(&b.id)))
        .map(|m| m.id.clone())
}

/// Start Rampart unless it is at work already, its suite waits on the user,
/// or the suite is sealed. `feedback` is the user's answer to a suite they
/// did not approve.
fn start_rampart(inner: &Arc<Inner>, feedback: Option<String>) {
    let id = {
        let mut s = inner.state.lock().unwrap();
        if s.rampart.seal.is_some() || s.rampart.awaiting_yes {
            return;
        }
        if let Some(a) = s.rampart.agent {
            if matches!(s.agents[a].status, AgentStatus::Running | AgentStatus::Queued) {
                return;
            }
        }
        let id = s.agents.len();
        let mut rec = new_record(id, AgentKind::Rampart, Some(MAIN), 1, format!("rampart-{id}"), "Rampart: sealed tests".into());
        rec.status = AgentStatus::Queued;
        s.agents.push(rec);
        s.rampart.agent = Some(id);
        id
    };
    inner.save();
    inner.touch();
    inner.log(MAIN, LogKind::System, "Rampart started: it writes the sealed tests from the approved spec; workers wait for the seal");
    let i = inner.clone();
    let h = tokio::spawn(async move {
        match run_rampart(&i, id, feedback).await {
            Ok(_) => i.set_status(id, AgentStatus::Approved),
            Err(e) => {
                i.log(id, LogKind::Error, format!("{e:#}"));
                i.set_status(id, AgentStatus::Failed);
                i.log(MAIN, LogKind::System, format!("Rampart stopped without a sealed suite ({e:#}); the next work_tickets starts it again"));
            }
        }
        i.tasks.lock().unwrap().remove(&id);
    });
    inner.tasks.lock().unwrap().insert(id, h.abort_handle());
}

/// Rampart's checkout of the baseline: the lead's branch as committed, in a
/// detached worktree (or a copy when the project is not isolated).
async fn rampart_tree(inner: &Inner) -> Result<(PathBuf, String)> {
    let tree = inner.root.join(crate::rampart::TREE);
    if inner.isolated() {
        let _g = inner.git.lock().await;
        let head = git::head(&inner.run_dir).await?;
        git::add_detached(&inner.root, &tree, &head).await?;
        Ok((tree, head))
    } else {
        crate::rampart::copy_tree(&inner.run_dir, &tree)?;
        Ok((tree, "copy".into()))
    }
}

async fn run_rampart(inner: &Arc<Inner>, id: AgentId, feedback: Option<String>) -> Result<Deliverable> {
    let brief = {
        let s = inner.state.lock().unwrap();
        crate::rampart::brief(&s.planning, &inner.root)
    }?;
    let (tree, base) = rampart_tree(inner).await?;
    inner.update(|s| s.rampart.base = Some(base));
    let mut d = inner.router.route_for(AgentRole::Sub, "rampart", &brief.spec, "").await?;
    inner.cap_start(&mut d);
    cheap_rung(inner, &mut d, GateRole::Orchestration);
    announce_route(inner, id, &d);
    let t = tree.clone();
    inner.agent(id, |a| a.worktree = Some(t));
    let mut first = brief.message();
    if let Some(f) = feedback {
        first.push_str(&format!("\n\n# The user did not approve your last suite\n\nTheir words:\n{f}"));
    }
    inner.log(id, LogKind::User, first.clone());
    inner.set_status(id, AgentStatus::Running);
    inner.trace_start(id, "rampart", &brief.spec);
    let mut c = Conversation {
        id,
        kind: AgentKind::Rampart,
        path: None,
        ticket: None,
        can_spawn: false,
        ws: inner.rampart_workspace(&tree),
        initial: d.clone(),
        system: inner.system_prompt(AgentKind::Rampart, 1, &d),
        decision: d,
        messages: vec![Message::user_text(first)],
        tools: {
            let mut t = tools_for(AgentKind::Rampart, false);
            if inner.rampart_shell() {
                t.extend(crate::tools::file_tools().into_iter().filter(|t| t.name == "bash"));
            }
            t
        },
        budget_warned_at: None,
        turns_total: 0,
        recent_calls: vec![],
    };
    let r = finish(inner, &mut c).await;
    inner.trace_finish(id, r.as_ref().err().map(|e| format!("{e:#}")));
    r
}

fn bullets(lines: &[String]) -> String {
    lines.iter().map(|l| format!("- {l}")).collect::<Vec<_>>().join("\n")
}

/// Rampart's suite: shape and traceability first, then every test on the
/// baseline `runs` times. A good suite is put to the user (the first
/// `spot_checks`) or sealed at once.
async fn submit_ramparts(inner: &Arc<Inner>, c: &Conversation, input: &Value) -> Result<ToolOutcome> {
    let suite = match crate::rampart::Suite::from_json(input) {
        Ok(s) => s,
        Err(e) => return Ok(ToolOutcome::Failure(format!("Nothing was submitted: {e:#}."), "malformed suite".into())),
    };
    let brief = {
        let s = inner.state.lock().unwrap();
        crate::rampart::brief(&s.planning, &inner.root)
    }?;
    let gaps = crate::rampart::shape_gaps(&suite, &brief.spec);
    if !gaps.is_empty() {
        return Ok(ToolOutcome::Failure(
            format!("The suite was refused before anything ran:\n{}\nFix it and call submit_ramparts again.", bullets(&gaps)),
            "suite refused".into(),
        ));
    }
    let runs = inner.cfg.rampart.runs.max(1);
    let vetting = crate::rampart::vet(&suite, &inner.vetting_workspace(&c.ws.root), runs).await?;
    if !vetting.passed() {
        return Ok(ToolOutcome::Failure(
            format!("The suite was refused after {runs} runs of each test on the baseline:\n{}\nFix these tests and call submit_ramparts again.", bullets(&vetting.gaps())),
            "ramparts refused".into(),
        ));
    }
    let (base, ask_user) = {
        let s = inner.state.lock().unwrap();
        (s.rampart.base.clone().unwrap_or_default(), crate::rampart::needs_spot_check(&s.rampart, &inner.cfg.rampart))
    };
    let pending = crate::rampart::Pending { suite, vetting, model: c.decision.model.clone(), base };
    let d = Deliverable {
        summary: format!("{} test(s), each failing on the baseline in all {runs} runs", pending.suite.tests.len()),
        files: pending.suite.tests.iter().map(|t| t.path.clone()).collect(),
        ..Default::default()
    };
    if ask_user {
        let ask = crate::rampart::ask(&pending);
        // The ask is in the log before the flag goes up, so whoever sees `awaiting_yes` also sees
        // what is being asked (the test that waits on the flag raced the log otherwise).
        inner.log(MAIN, LogKind::Assistant, ask);
        inner.update(|s| {
            s.rampart.pending = Some(pending);
            s.rampart.awaiting_yes = true;
        });
        inner.save();
        return Ok(ToolOutcome::Delivered(d, "Accepted. The user is asked to spot-check the suite; it is sealed on their yes.".into()));
    }
    let seal = seal_now(inner, pending, false).await?;
    wake(
        inner,
        format!("(Backspace: Rampart's {} tests are sealed and in your branch. Call work_tickets.)", seal.files.len()),
    );
    Ok(ToolOutcome::Delivered(d, "Accepted and sealed.".into()))
}

/// Seal a vetted suite: seal.json and copies under .backspace, the files on
/// the lead's branch (so every worker forks with them).
async fn seal_now(inner: &Arc<Inner>, p: crate::rampart::Pending, human: bool) -> Result<crate::rampart::Seal> {
    let spec_sha = inner.state.lock().unwrap().planning.approved_sha256.clone().unwrap_or_default();
    let seal = crate::rampart::seal(&p.suite, &p.vetting, &spec_sha, &p.base, &p.model, human)?;
    crate::rampart::write(&inner.root, &p.suite, &seal)?;
    crate::rampart::place(&inner.run_dir, &inner.root, &seal)?;
    if inner.isolated() {
        let _g = inner.git.lock().await;
        let paths: Vec<String> = seal.files.iter().map(|f| f.path.clone()).collect();
        git::commit_paths(&inner.run_dir, &paths, "rampart: sealed tests").await?;
    }
    inner.update(|s| {
        s.rampart.seal = Some(seal.clone());
        s.rampart.pending = None;
        s.rampart.awaiting_yes = false;
    });
    inner.save();
    inner.log(
        MAIN,
        LogKind::System,
        format!(
            "Rampart's tests are sealed (suite sha256 {}): {}",
            seal.suite_sha256,
            seal.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>().join(", ")
        ),
    );
    Ok(seal)
}

/// The user's answer to a suite put to them: a plain yes seals it; anything
/// else sends Rampart back to write it again, with their words.
async fn suite_answer(inner: &Arc<Inner>, text: &str) -> String {
    let mut st = inner.state.lock().unwrap().rampart.clone();
    let pending = st.pending.clone();
    let (pass_on, note, ok) = crate::rampart::answer(&mut st, text);
    inner.update(|s| s.rampart = st);
    inner.save();
    inner.log(MAIN, LogKind::System, note);
    if !ok {
        start_rampart(inner, Some(text.to_string()));
        return format!("{text}\n\n(Backspace: the user did not approve Rampart's tests, so Rampart is writing them again. Workers wait for the seal.)");
    }
    if let Some(p) = pending {
        if let Err(e) = seal_now(inner, p, true).await {
            inner.log(MAIN, LogKind::Error, format!("sealing failed: {e:#}"));
            return format!("{text}\n\n(Backspace: sealing Rampart's tests failed: {e:#})");
        }
    }
    pass_on
}

/// Builder's delivery against the seal: the sealed files must match their
/// hashes, then every sealed test must pass `runs` times. On a pass the
/// changed lines are mutated for the rampart score; on a failure the attempt
/// is recorded for §7.4.
async fn sealed_gate(inner: &Arc<Inner>, c: &Conversation, seal: &crate::rampart::Seal, d: &mut Deliverable) -> Result<Option<ToolOutcome>> {
    let cfg = inner.cfg.rampart.clone();
    let runs = cfg.runs.max(1);
    // Every sealed file is verified; the tests run are the ones for the
    // criteria this ticket covers (all of them when it names none).
    let covers = c.ticket.as_ref().and_then(|k| inner.state.lock().unwrap().ticket(k).map(|t| t.covers.clone())).unwrap_or_default();
    let full = seal;
    let scoped = crate::rampart::scoped(seal, &covers);
    let seal = &scoped;
    let tampered = crate::rampart::verify(&c.ws.root, full);
    let mut failed: Vec<(String, i32, String)> = Vec::new();
    if !tampered.is_empty() {
        failed = tampered.iter().map(|t| ("sealed files".to_string(), -1, t.clone())).collect();
    } else {
        for run in 0..runs {
            for f in &seal.files {
                let (code, out) = c.ws.sh(&f.command).await.unwrap_or_else(|e| (-1, format!("{e:#}")));
                if code != 0 {
                    let out = if run > 0 { format!("flaky: it passed before and failed on run {}\n{out}", run + 1) } else { out };
                    failed.push((f.command.clone(), code, out));
                }
            }
            if !failed.is_empty() {
                break;
            }
        }
    }
    if failed.is_empty() {
        let scope = if seal.files.len() == full.files.len() { String::new() } else { format!(" (the ones for {}, the criteria this ticket covers)", covers.join(", ")) };
        inner.log(c.id, LogKind::System, format!("sealed tests passed: {} test(s){scope}, {runs} run(s) each", seal.files.len()));
        let tree = inner.root.join(crate::rampart::TREE);
        let files: Vec<String> = if d.changes.is_empty() { d.files.clone() } else { d.changes.iter().map(|f| f.path.clone()).collect() };
        let changed: Vec<(String, Vec<usize>)> = files
            .into_iter()
            .filter(|f| !crate::rampart::is_sealed(full, f))
            .filter_map(|f| {
                let lines = crate::rampart::diff_lines(&tree.join(&f), &c.ws.root.join(&f));
                (!lines.is_empty()).then_some((f, lines))
            })
            .collect();
        match crate::rampart::mutation_score(&c.ws, seal, &changed, cfg.max_mutants).await {
            Ok(m) => {
                let mut line = format!("rampart score: the sealed tests caught {} of {} mutants of the changed lines", m.killed, m.total);
                if !m.survived.is_empty() {
                    line.push_str(&format!("; survived: {}", m.survived.join("; ")));
                }
                inner.log(c.id, LogKind::System, line);
                d.mutation = Some(m);
            }
            Err(e) => inner.log(c.id, LogKind::System, format!("mutation testing did not run: {e:#}")),
        }
        return Ok(None);
    }

    let key = c.ticket.clone().unwrap_or_default();
    let spent_now = inner.state.lock().unwrap().agents[c.id].cost_usd;
    let frontier_usd = frontier_model(inner, GateRole::of(c.kind, c.can_spawn)).and_then(|m| inner.cfg.model(&m).cloned()).map(|m| {
        let chars = serde_json::to_string(&c.messages).map(|s| s.len()).unwrap_or(0) + c.system.len();
        m.cost(crate::gateway::estimate_tokens(chars), m.max_output_tokens as u64)
    });
    let (next, n) = inner.update(|s| {
        let l = s.rampart.limits.entry(key.clone()).or_default();
        let before: f64 = l.attempts.iter().map(|a| a.cost_usd).sum();
        let a = crate::rampart::attempt(&failed, (spent_now - before).max(0.0));
        let next = l.record(a, &cfg, frontier_usd);
        (next, l.attempts.len())
    });
    inner.save();
    let body = failed.iter().map(|(cmd, code, out)| format!("$ {cmd}  (exit {code})\n{}", truncate(out, 1500))).collect::<Vec<_>>().join("\n\n");
    let head = if tampered.is_empty() {
        format!("SEALED TESTS FAILED (attempt {n}). Nothing was sent for review.")
    } else {
        "SEALED TESTS CHANGED: the delivery was refused. Rampart's sealed tests are hash-locked: restore them exactly as they were on the branch you started from, and make the code pass them as they are.".to_string()
    };
    let what_next = match &next {
        crate::rampart::Next::Retry => "Fix the code (the tests are sealed and cannot change), then call submit_deliverable again.".to_string(),
        crate::rampart::Next::Escalate(t) => format!("Limit reached: {}.", t.describe()),
        crate::rampart::Next::HandOff => "That was the frontier attempt: the ticket goes to a person.".to_string(),
    };
    inner.log(c.id, LogKind::System, format!("{head} {what_next}"));
    Ok(Some(ToolOutcome::Failure(format!("{head}\n{body}\n\n{what_next}"), crate::rampart::SEALED_FAILED.into())))
}

/// §7.4: after a trigger, ONE frontier call with the failure digest. Nothing
/// above it: a second trigger hands the ticket to a person.
fn sealed_escalate(inner: &Inner, c: &mut Conversation) -> bool {
    let Some(key) = c.ticket.clone() else { return false };
    let (lim, seal) = {
        let s = inner.state.lock().unwrap();
        (s.rampart.limits.get(&key).cloned().unwrap_or_default(), s.rampart.seal.clone())
    };
    let (Some(trigger), Some(seal)) = (lim.trigger.clone(), seal) else { return false };
    if lim.escalated_to.is_some() || lim.handed_off {
        return false;
    }
    let Some(m) = frontier_model(inner, GateRole::of(c.kind, c.can_spawn)) else {
        inner.update(|s| {
            if let Some(l) = s.rampart.limits.get_mut(&key) {
                l.handed_off = true;
            }
        });
        inner.log(c.id, LogKind::System, format!("{}; no frontier model is allowed here, so the ticket goes to a person", trigger.describe()));
        return false;
    };
    let lim = inner.update(|s| {
        let l = s.rampart.limits.entry(key.clone()).or_default();
        l.mark_escalated(&m);
        l.clone()
    });
    inner.save();
    let digest = crate::rampart::digest(&spec_goal(&inner.root), &seal, &lim);
    let old = format!("{} @ {}", c.decision.model, c.decision.effort);
    c.decision.model = m.clone();
    c.messages.push(Message::user_text(format!(
        "ESCALATED ONCE to {m}: {}. This is the only frontier attempt on this ticket; if the sealed tests still fail, it goes to a person with this digest.\n\n{digest}",
        trigger.describe()
    )));
    let line = format!("{old} → {m} @ {} (§7.4: {})", c.decision.effort, trigger.describe());
    inner.log(c.id, LogKind::System, format!("escalated: {line}"));
    let d = c.decision.clone();
    inner.agent(c.id, |a| {
        a.escalations.push(line);
        a.decision = Some(d);
    });
    inner.ledger.lock().unwrap().task_escalated(&key);
    true
}

/// When the ticket was handed to a person (§7.4), the message for them.
fn handed_off(inner: &Inner, c: &Conversation) -> Option<String> {
    let key = c.ticket.clone()?;
    let (lim, seal) = {
        let s = inner.state.lock().unwrap();
        (s.rampart.limits.get(&key).cloned()?, s.rampart.seal.clone()?)
    };
    if !lim.handed_off {
        return None;
    }
    let digest = crate::rampart::digest(&spec_goal(&inner.root), &seal, &lim);
    let msg = format!(
        "Handed to you: `{key}` still fails Rampart's sealed tests after {} attempt(s){}. No more frontier calls are made for it.\n\n{digest}",
        lim.attempts.len(),
        lim.escalated_to.as_ref().map(|m| format!(", the last on {m}")).unwrap_or_default()
    );
    inner.log(MAIN, LogKind::Assistant, msg.clone());
    Some(msg)
}

/// A coding-CLI worker cannot be moved to a frontier model mid-session, so
/// for it a §7.4 trigger goes straight to a person.
fn cli_limit_reached(inner: &Inner, c: &Conversation) -> bool {
    let Some(key) = c.ticket.clone() else { return false };
    let hit = inner.update(|s| match s.rampart.limits.get_mut(&key) {
        Some(l) if l.trigger.is_some() => {
            l.handed_off = true;
            true
        }
        _ => false,
    });
    inner.save();
    hit
}

fn skill_tool() -> ToolDef {
    ToolDef {
        name: "skill",
        description: "Load a skill (a markdown playbook) by name, or one of its extra files.",
        schema: json!({"type": "object", "properties": {
            "name": {"type": "string"},
            "file": {"type": "string", "description": "optional extra file, e.g. AGENT-BRIEF.md"}
        }, "required": ["name"]}),
    }
}

pub(crate) fn create_tickets_tool() -> ToolDef {
    ToolDef {
        name: "create_tickets",
        description: "Turn a plan into tickets: tracer-bullet vertical slices (see the to-tickets skill). Each becomes one agent's work in its own git worktree. Does not start work; use work_tickets.",
        schema: json!({"type": "object", "properties": {
            "tickets": {"type": "array", "items": {"type": "object", "properties": {
                "key": {"type": "string", "description": "short unique id, letters/digits/-, e.g. `todo-api`; names the git branch"},
                "title": {"type": "string"},
                "category": {"type": "string", "enum": ["task", "enhancement", "bug"]},
                "what_to_build": {"type": "string", "description": "end-to-end behaviour this ticket makes work, from the user's perspective"},
                "acceptance": {"type": "array", "items": {"type": "string"}, "description": "specific, independently testable criteria"},
                "check": {"type": "string", "description": "shell command that must exit 0 before review, e.g. `cargo test todo_api`. Strongly recommended."},
                "out_of_scope": {"type": "array", "items": {"type": "string"}},
                "blocked_by": {"type": "array", "items": {"type": "string"}, "description": "keys of your earlier tickets that must be done first"},
                "covers": {"type": "array", "items": {"type": "string"}, "description": "when the project has a SPEC.md: the acceptance lines this ticket delivers, numbered from the top of its Acceptance section (A1, A2, …). Every line needs a ticket and every ticket needs a line, or the plan is refused."},
                "budget_usd": {"type": "number"}
            }, "required": ["key", "title", "what_to_build", "acceptance"]}}
        }, "required": ["tickets"]}),
    }
}

pub(crate) fn work_tickets_tool() -> ToolDef {
    ToolDef {
        name: "work_tickets",
        description: "Dispatch agents for your ready-for-agent tickets (all of them if `keys` is omitted). They run in parallel, respecting blocked_by, each routed to its own model and starting cheap. Blocks until every one is done or failed; accepted work is merged into your branch.",
        schema: json!({"type": "object", "properties": {
            "keys": {"type": "array", "items": {"type": "string"}}
        }}),
    }
}

fn revise_tool() -> ToolDef {
    ToolDef {
        name: "revise_ticket",
        description: "Send one of your finished tickets back with feedback. Reopens that agent's conversation one rung up the model/effort ladder and blocks until it resubmits.",
        schema: json!({"type": "object", "properties": {
            "key": {"type": "string"},
            "feedback": {"type": "string", "description": "what is wrong and what done looks like"}
        }, "required": ["key", "feedback"]}),
    }
}

fn file_ticket_tool() -> ToolDef {
    ToolDef {
        name: "file_ticket",
        description: "Report a bug or follow-up you found that is outside your ticket's scope, instead of fixing it. A triage agent classifies it; your manager decides whether to schedule it. Returns immediately.",
        schema: json!({"type": "object", "properties": {
            "title": {"type": "string"},
            "category": {"type": "string", "enum": ["bug", "enhancement", "task"]},
            "what_to_build": {"type": "string", "description": "what is wrong or missing, how you noticed, how to reproduce"}
        }, "required": ["title", "what_to_build"]}),
    }
}

fn triage_tool() -> ToolDef {
    ToolDef {
        name: "triage_ticket",
        description: "Record your triage decision for the ticket you were given. Ends your task.",
        schema: json!({"type": "object", "properties": {
            "state": {"type": "string", "enum": ["ready_for_agent", "ready_for_human", "needs_info", "wontfix"]},
            "category": {"type": "string", "enum": ["bug", "enhancement", "task"]},
            "notes": {"type": "string", "description": "what you verified and why this state"},
            "what_to_build": {"type": "string", "description": "rewritten as an agent brief, if moving to ready_for_agent"},
            "acceptance": {"type": "array", "items": {"type": "string"}},
            "check": {"type": "string"},
            "out_of_scope": {"type": "array", "items": {"type": "string"}}
        }, "required": ["state", "notes"]}),
    }
}

fn deliver_tool() -> ToolDef {
    ToolDef {
        name: "submit_deliverable",
        description: "Submit your finished work. Your ticket's check runs first; then it goes to review (the user, or your manager deep in the tree). Blocks until accepted or returned with feedback. A ticket worker must give checks_run, assumptions and open_questions (each may be []): tickets that depend on yours get this record and your diff, not your prose alone.",
        schema: json!({"type": "object", "properties": {
            "summary": {"type": "string", "description": "what was built, how it connects to the rest, how you verified it, what is left"},
            "files": {"type": "array", "items": {"type": "string"}},
            "checks_run": {"type": "array", "description": "every command you ran to verify the work, as it happened", "items": {"type": "object", "properties": {
                "command": {"type": "string"},
                "result": {"type": "string", "description": "what it showed, e.g. \"12 passed\" or \"2 failed: test_x, test_y\""},
                "exit_status": {"type": ["integer", "null"]}
            }, "required": ["command", "result", "exit_status"]}},
            "assumptions": {"type": "array", "items": {"type": "string"}, "description": "what you decided where the request, spec or ticket did not say"},
            "open_questions": {"type": "array", "items": {"type": "string"}, "description": "what you could not settle and someone should decide"}
        }, "required": ["summary"]}),
    }
}

// ---------------------------------------------------------------- board bridge

async fn bridge_handle(
    mut stream: tokio::net::TcpStream,
    inner: Arc<Inner>,
    token: &str,
) -> Result<()> {
    use crate::remote::{read_request, respond, same};
    let req = read_request(&mut stream).await?;
    let ok = req
        .auth
        .as_deref()
        .and_then(|a| a.strip_prefix("Bearer "))
        .is_some_and(|t| same(t, token));
    if !ok {
        return respond(&mut stream, 401, &json!({"error": "bad token"})).await;
    }
    let body: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
    // Visual options hold the caller open until the user picks: the bridge is
    // local, so a long wait is fine, and the CLI gets the choice as its result.
    if req.path == "/v1/options" {
        let me = body["me"].as_str().unwrap_or("?").to_string();
        return match show_options(&inner, &me, &body).await {
            Ok(t) => respond(&mut stream, 200, &json!({"text": t})).await,
            Err(e) => respond(&mut stream, 400, &json!({"error": e.to_string()})).await,
        };
    }
    let res: Result<Value> = match req.path.as_str() {
        "/v1/board/post" => inner
            .post_board(
                body["from"].as_str().unwrap_or("?"),
                body["to"].as_str().unwrap_or(""),
                body["text"].as_str().unwrap_or(""),
                body["reply_to"].as_u64().map(|n| n as usize),
            )
            .map(|_| json!({"ok": true})),
        "/v1/board/conversation" => {
            let s = inner.state.lock().unwrap();
            let me = body["me"].as_str().unwrap_or("");
            let with = body["with"].as_str().unwrap_or("");
            let msgs = crate::board::between(&s, me, with);
            Ok(json!({"text": crate::board::format(&msgs), "messages": msgs.len()}))
        }
        "/v1/board/read" => {
            let s = inner.state.lock().unwrap();
            let me = body["me"].as_str().unwrap_or("");
            Ok(json!({"text": inner.cursors.lock().unwrap().take(&s, me)}))
        }
        "/v1/note" => inner
            .leave_note(body["me"].as_str().unwrap_or("?"), body["text"].as_str().unwrap_or(""))
            .map(|t| json!({"text": t})),
        "/v1/board/agents" => {
            Ok(json!({"text": crate::board::agents_line(&inner.state.lock().unwrap())}))
        }
        "/v1/canvas" => inner.canvas(
            body["me"].as_str().unwrap_or("?"),
            if body["op"] == "close" { "close" } else { "open" },
            &body,
        ).map(|t| json!({"text": t})),
        // A planner in a CLI: tickets are made now (so mistakes come back at
        // once); approval and dispatch run after its turn (plan_on_cli).
        p if p.starts_with("/v1/plan/") && (body["me"] != "main" || inner.planner.is_none()) => {
            Err(anyhow!("only the main agent plans"))
        }
        "/v1/plan/create" => create_batch(&inner, MAIN, &body, true).map(|(keys, needs)| {
            let keys_s = keys.join(", ");
            if needs {
                inner.planner_queue.lock().unwrap().push(PlanAction::Approve(keys));
                json!({"text": format!("Proposed {keys_s} for the user's approval. End your turn now; their verdict comes back as your next message.")})
            } else {
                json!({"text": format!("Created {keys_s}. Call work_tickets to dispatch them.")})
            }
        }),
        "/v1/plan/spec" => submit_spec(&inner, &body).await.map(|t| json!({"text": t})),
        // `browser_task`'s decision model (hands/decide.rs), asked by an
        // agent's `backspace mcp` before it runs: the project's lists, at the
        // agent's role.
        "/v1/policy/model" => policy_model(&inner, &body).map(|t| json!({"text": t})),
        "/v1/plan/dispatch" if inner.state.lock().unwrap().intake.path == Some(TaskType::Research) => {
            Err(anyhow!("{}", intake::refusal(TaskType::Research, "work_tickets")))
        }
        "/v1/plan/dispatch" => {
            let keys = body["keys"].as_array().map(|a| a.iter().filter_map(|k| k.as_str().map(String::from)).collect());
            inner.planner_queue.lock().unwrap().push(PlanAction::Dispatch(keys));
            Ok(json!({"text": "Queued. End your turn now: the agents start then, and each ticket's result comes back as your next message."}))
        }
        _ => return respond(&mut stream, 404, &json!({"error": "not found"})).await,
    };
    match res {
        Ok(v) => respond(&mut stream, 200, &v).await,
        Err(e) => respond(&mut stream, 400, &json!({"error": e.to_string()})).await,
    }
}

#[cfg(test)]
mod delivery_record_tests {
    use super::*;

    #[test]
    fn a_cli_reply_splits_into_prose_and_its_record() {
        let msg = "Added the parser.\nTests pass.\n\n```delivery\n{\"checks_run\": [{\"command\": \"cargo test\", \"result\": \"3 passed\", \"exit_status\": 0}], \"assumptions\": [\"UTF-8 only\"], \"open_questions\": []}\n```\n";
        let (prose, rec) = split_cli_delivery(msg);
        assert_eq!(prose, "Added the parser.\nTests pass.");
        let (checks, assumptions, questions) = delivery_record(&rec.unwrap()).unwrap().unwrap();
        assert_eq!(checks[0].command, "cargo test");
        assert_eq!(checks[0].exit_status, Some(0));
        assert_eq!(assumptions, vec!["UTF-8 only".to_string()]);
        assert!(questions.is_empty());
    }

    #[test]
    fn a_cli_reply_without_a_record_is_all_prose() {
        let (prose, rec) = split_cli_delivery("Done.\n```delivery\nnot json\n```");
        assert_eq!(prose, "Done.\n```delivery\nnot json\n```");
        assert!(rec.is_none());
        assert_eq!(split_cli_delivery("Done.").1, None);
    }

    #[test]
    fn a_partial_or_malformed_record_is_refused() {
        assert!(delivery_record(&json!({"summary": "x"})).unwrap().is_none());
        let e = delivery_record(&json!({"assumptions": []})).unwrap_err().to_string();
        assert!(e.contains("checks_run") && e.contains("open_questions"), "{e}");
        assert!(delivery_record(&json!({"checks_run": [{"result": "ok"}], "assumptions": [], "open_questions": []})).is_err());
        assert!(delivery_record(&json!({"checks_run": [], "assumptions": [3], "open_questions": []})).is_err());
        let ok = delivery_record(&json!({"checks_run": [{"command": "make", "result": "ok", "exit_status": null}], "assumptions": [], "open_questions": []})).unwrap().unwrap();
        assert_eq!(ok.0[0].exit_status, None);
    }
}
