# Handoff: Backspace (ohMyHarness → Workbench), v0

**Session, 1 Jan 2027: the low poly bunnies are paper toys.** Charles, with four references (other
makers' low poly papercraft cats): make the low poly set closer to those, as the new look of the app.
Built on `claude/cat-crew`. `tools/crew/model/low.js` is redrawn: a wide flat-chinned head with cut
cheeks on a tiny body, paper grain, worn folds and stitches, heavy-lidded eyes with a pupil shape per
coat. The characters are ours, not copies: snow carries a small cauldron, ink is a moth, clay a mended
flowerpot, latte a parcel, rose a wind-up doll, moss a toadstool, storm a raincoat and headphones, plum
a fortune teller. Same eight coats, eight moods and file names, so the app only changes in `SCARF`
(crew.rs). It replaces the old Low poly set, so anyone on it gets the new one; Soft and Pixel stay.
Shots: `docs/screenshots/paper-crew/`.
Round 2 (Charles: "different eyes", "other accessories, one with glasses"): each coat has its own eye
kind (`eyes` in `COATS`, drawn by `STYLE`): heavy lid, huge black, beads, half shut, glossy hearts,
rings, sharp slant, pale almond. New: round glasses (latte), square white glasses (moss), a monocle
(plum), a plaster (clay), ear rings (ink, storm).

**Session, 9 Dec 2026: panels as tabs, no rail.** Charles: the right-hand plugin rail is gone; a panel
comes from a + or when an agent opens one. `chrome` layout has no `rail` rect (TOOLS_W stays 146).
The support card's header is a tab strip with a + (`panel_add`, menu = `SUPPORT_MENU`, all nine
entries incl. Terminal) and a hide button. While the card is folded the + sits in the stream header's
tools (`panel-add`). Auto-open (autopanel.rs) is untouched. The tab row has no strip, fill or hairline: tabs are 28 tall, 6px down, on the same line as the stream tabs and window buttons; the open tab is a soft pill. Support card default 470 → 520 (room for three tabs); the golden test pins 470 via `layout_framed_at`. Tests use `tests::open_panel`. Shots:
docs/screenshots/panel-tabs/.

**Session, 9 Dec 2026: the new-stream card.** Charles sent reference shots: a Tuff UI Shell with a
header ("Looking at Workspace") around a panel holding the editor and a bar (+, a mode pill, the
model), and a dither that lights up in the shell's frame near the cursor. `shell/newthread.rs`: the
shell has the house button's face and lift (`button_face`, `Lift::Button`), radius 22, 6px padding;
the panel inside is a well (radius 16). The header says "Looking at {folder}": with nothing picked
by hand it is the recent folder the ask names (`auto_folder`, marked "auto"), else Cauldron
workspace; a click opens the folder menu and forces one (`folder_forced`). The bar: +, the mode pill
(Ask / Plan / Act, the same `ask`/`plan` the stream composer uses), the model and effort, Ask first,
voice and Send. The card is 520 wide (was 600). The fused tray under the box is gone, so the stacked
picker's card only exists while open. `dot_edge` paints dots on the shell's border and a field
across the shell within 110px of the pointer, under the header and panel, so it shows only in the
frame. Round 3 (Charles: "way wider", "the selector should be full with detail, the higher you go
the more animated"): the card is 880 wide and a little taller; a click anywhere in the panel focuses
the editor. The effort chip drops the card out with `shell/effort.rs`, the archive Tauri shell's
slider ported to GPUI: a track of shimmering pixels up to a brain knob that glides between levels,
denser, brighter and faster per level, a breathing halo from High, and at Max a violet galaxy (rays,
sparkles, a burst as it lands). The model chip switches the same card to the picker. Levels are the
five the CLIs take (Auto, Low, Medium, High, Max). Round 4: the picker and the slider open in a
drawer inside the shell under the panel (no second card; `STACK_TUCK`/`STACK_GAP` are gone); the
slider's knob is a house button the track's height, Max fills the whole track, the pixels are black
and white below Max (Max stays violet), and everything it draws is clipped to the track. Round 5:
the drawer shows the stream's picker (`picker_body`, wide: CLI tabs, search, list by CLI, Reasoning
and Access); the old columns tray (`picker_columns`, `COLS_H`, `STACK_OPEN_H`) is gone. The drawer's
height glides both ways on one 260 ms curve (`Drawer` in newthread.rs, manual so it can fold too).
Round 6: the picker footer's Reasoning row is the same slider, compact (`effort_track_el` in
effort.rs, shared with the drawer's effort panel; its own bounds cell `pick_effort_track`), so the
stream tray, the drawer and Settings' side picker all get it. Access stays a segmented control.
Shots: `docs/screenshots/new-thread-card/`.

**Session, 9 Dec 2026 (round 2): the side panel opens by itself for the stream on screen.**
Charles picked "Auto-open, focused stream only" (the Open Vetta comparison advised that only the
stream on screen may open the panel). `shell/autopanel.rs`: when the open stream's running reply
finishes an edit, the support card opens on Changes; when a command it ran prints a localhost
address, the card opens that page in the Browser (the page wins over the diff). A background stream
never moves the screen; steps already there when you open a stream are history; if you shut the
card a reply opened, that reply leaves it shut; a card already open on another tab stays put and
the panel only joins its tabs. Hooked on core's change notice (`watch`), not on every render. Not
done: the Open Vetta report's panel registry in place of `enum Panel`; Terminal is the dock, not a
support panel, so a command does not open it. Shots: `docs/screenshots/auto-panel/` (the fake
`claude` now commits a file and edits it so Changes has a diff).

**Session, 9 Dec 2026: stream boxes move like Tuff UI's coding agent, bouncier and a little slower.**
Charles: study tuffui.com/components/coding-agent (shell, action boxes that update in place,
streaming, the work panel that opens beside the chat) and adapt it, keeping the house button
language, "with bouncier animation ... and maybe a little bit slower". Most of Tuff was already
ported (Surface, the button face, tool and shell blocks, the paced word fade); what was missing was
the motion and the auto-opening work panel. This session did the motion; the work panel is next.

- **Spring** (`shell/motion.rs`): `BOUNCE` (k 280, c 18.4, damping ratio 0.55: peaks ~220ms,
  overshoots ~10%, settles ~0.5s) and a softer `FOLD` (ratio 0.6), through GPUI's own
  `sampled_easing`, so reduced motion and `CAULDRON_MOTION_SLOW` still apply. This breaks the
  design system's 200ms, no-bounce rule for the stream on purpose (Charles's ask); menus,
  tooltips and panes keep the old curve. Tuff's exact timings are not public (docs list none, the
  registry blocks fetching), so these are ours, not copied.
- **Boxes** (`ledger.rs`): a step rises 10px into place on the spring (`arrive`); when it ends, its
  Done/Failed chip drops in where Running was (`land`) and the box's edge lights and fades
  (`glow`, red for a failure); a box or a Thinking/Acting group opened by a click unfolds
  (`unfold`, `fold_at` on the shell). Only steps started, ended or opened in the last 2s play, so
  an old stream or a message scrolled back into view is drawn at rest.
- **Status line** (`activity.rs`): while a reply works, each new step's words swap in from below.
- Word fade 260 → 340ms. One test: the spring overshoots a little and lands later than Tuff's 200ms.
- Shots: `docs/screenshots/stream-motion/` (a fake `claude` on `BACKSPACE_CLI_PATH` that streams
  Read, Grep, Bash and WebFetch with sleeps, recorded with ffmpeg x11grab under Xvfb).
- **One surface per running step** (Charles, 10:41 Paris: "the same line, just open up like a
  surface, and inside we have the elements"): the live card is the header and its arguments,
  output or reasoning unfold inside the same box under a hairline, not as a second card under it
  (`tool_args`, `shell_body`, shared with the finished cards). `tool_block`/`shell_block` now take
  `open: bool`; they are only drawn for finished steps.
- **Step boxes wear the button's face** (Charles, 10:57 Paris: "the same effect" as the buttons):
  `surface::block` and the live card use `button_face` and `Lift::Button` instead of the well
  (Direction B's "containers in" no longer holds for the stream's boxes). Links that use the block
  change with it.

**Session, 26 Nov 2026: ADE parity audit, state stress test, one copy per channel.** Charles:
bring the app up to other ADEs' standard, write a parity doc and a plan, stress-test every feature
for implicit states and failure loops, and never run two copies of the live app (nightly beside
live is fine). Docs: `docs/cauldron/parity/` (PARITY.md, STATES.md, PLAN.md, shots/).

- **One copy per channel, every OS.** `instance.rs` locks `instance.lock` in the data folder (the
  OS drops it on a crash); a second start leaves `instance.wake` and exits, and the running copy
  comes forward (`background::come_forward_on_ask`). Windows keeps the old named mutex for live so
  a new build still sees an old one running. `channel_stamp.rs` holds the channel ("live" unless a
  workflow writes "nightly"); nightly gets its own data folder and window title, so the two never
  share files (data folder, `prefs.json` under `~/.config/backspace-nightly`, login entry). macOS and Linux had no lock before, so a copy built before this change is not seen by the new one there.
- **Stopped turn ending late** no longer frees the new turn's hold (`Chats::release`).
- **Goals** pause and say why when a turn fails or is stopped; `/goal resume` posts a turn, so it
  no longer re-pauses at once.
- **OpenCode servers** are killed on quit (they outlived the app on every OS).
- Open rows (lost letters on restart, automation re-fire when booking fails, board send error,
  retry popping notes) are in STATES.md.

**Session, 22 Nov 2026: README for the current app.** Charles: update the README to the app as it
is now, with screenshots on the plain (ASCII dither) background. The README now describes Cauldron
0.2 (streams, Board, crews and automations, Flow, terminal, updates), points the downloads at
`mac-latest` and `windows-latest`, and refreshes the agent section (repo map with every crate,
AGENTS.md, Xvfb screenshots). New shots are in `docs/assets/cauldron/`, taken at 1440x900 with
`backdrop: "plain"` and fixture data; the old `docs/assets/app-*.png` stay for the docs that use them.

- **Stream map moved to the left** (Charles 22:55Z). It sits left of the thread, centred on the
  transcript, 10px from the card edge and from the messages. At rest it is an 8px rail where only
  the messages in view are lit; hovering opens it (36px, the view window, a card-coloured halo; GPUI
  has no backdrop blur, so the halo stands in for one). Fixed on the way: item bounds were offset by
  the scroll twice, so the lit marks and the window disagreed; and `map_marks` now holds messages
  past the scroll's extent.
- **Navigator redone like ChatGPT's** (Charles 23:17Z, with a screenshot). The map is now one dash per
  turn (a turn = your message and the replies after it), 10px apart, on the thread's left. The turn
  being read is lit; hovering widens it on the halo and the dash under the pointer shows its prompt
  and the start of its reply in a card; a click jumps there. Pure helpers `turns`, `current_turn` and
  `map_step` (tested). **⋯ under a finished reply** opens a menu with Branch into a new stream
  (`chats.branch`, opens it); more items can be added to it later. The scaled-map code is gone.

**Session, 21 Nov 2026 (round 2): meter bar, lifted frame, four pages.** Charles: "go with after", the content frame gets the same effect as buttons and chat boxes, Usage/Folders/Agents/Library match the destinations board. Done: `Lift::Frame` (long shadow, close lip, stronger edge and top light) on the main, support and split cards; the usage foot is now a meter bar (one slim bar per connected account, no percentage, since several subscriptions have no honest single number), opened by clicking it or by "Open Usage" in the hover card; `shell/pages.rs` holds the Folders (glass tiles, ghost Librarian proposal, New folder), Agents (roster, crew, composer, context panel), Library (Proposals with Accept/Undo, Notes, Graph, Librarian) and the Usage page's hour-by-hour activity tracker (core `usage::activity`, real prompts and tool calls from the CLIs' logs). Mockup parts are tagged: Librarian proposals/notes/graph, agent context/traces/routines, the Agents roster when no familiar exists. Debug env: `CAULDRON_FIXTURE_ACTIVITY=1` fills the heatmap. Not done: notify-at-80% toggle, rotated sheets in the folder art (GPUI has no transforms), real limit percentages (none in local logs). Screenshots: docs/screenshots/pages-r2/.

**Session, 21 Nov 2026: usage beside your name, the frame border back, room above the apps.**

- **Usage left the apps row.** It is a ring and percentage in the user row (`shell/usage.rs`),
  showing the lowest share left across subscriptions; amber under 20%. Hovering lists accounts
  connected in Cauldron (accounts.json) and logins detected on this machine (`start.providers`),
  each with what it has left; clicking opens the Usage page in the card. New stream, a stream, a
  familiar, an app or Settings leaves it. Board: `design/usage-foot/board.html` (direction A).
- **Frame border.** `metric::FRAME` = 6px at the window edges (was the 4px tile gap); the card's
  hairline uses `line_strong`. The golden test still measures the board's 4px via `layout_framed`.
- **Apps row** sits 16px under the sidebar's top row (`APPS_TOP`, was 6).

**Session, 20 Nov 2026: Windows fixes from Charles's v0.2.0 test.**

- **No more terminal windows.** Every child process the app starts (git, the coding CLIs, shells,
  docker, ssh, the colony and the sandbox's low-integrity launcher) is created with
  `CREATE_NO_WINDOW` on Windows. Use `backspace_runner::cmd` / `tokio_cmd`, never
  `Command::new`, for anything new.
- **Top-strip buttons work on Windows.** The strip is a drag area and was drawn after the buttons
  on it, so Windows' hit test made every click a window drag. It is now drawn first.
- **Version button = update check.** It asks the rolling release (`windows-latest` on Windows,
  `mac-latest` elsewhere). On Windows "Update and restart" downloads Cauldron.exe, renames the
  running exe to `Cauldron.old.exe`, moves the new one in, starts it and quits; the old file is
  deleted on the next start. Elsewhere it opens the release page.
- **Your name opens Settings; "N needs you" opens the first stream waiting on you.**
- **The sidebar's New button follows the app**: New stream, Open a folder, New familiar (also a +
  on the Familiars heading), Add a subscription; none for Automations and Library.
- **A stream picture themes the frame.** The frame and cards bake their frost from the picture
  (a GIF's first frame) and tint with its mean colour held to the theme's luminance.
- **Tabs A: the card grows a tab** (`shell/tabshape.rs`), radii from Charles's picture as multiples
  of the 6px stroke: tab top 17, concave foot 9, active pill 8, content well 24. GPUI rounds
  rectangles only, so the cut is three crops of the frame/card layers drawn on the root after the
  card. No tab when a familiar or the notch is showing.
- **Model tray A**: on New stream the model chip unfolds the tray under the box (220ms) into
  who answers | model, effort, manage. The box stays put (the stack's negative bottom margin
  matches the tray). An open stream still uses the popover menu.
- **Round 2 (Charles, 22:39Z)**: only the stream's own tab sits in the card's tab; agent tabs and +
  sit on the frame past the foot (`TAB_SEP`). Model picker gains "Stacked" (Settings > Appearance >
  Model picker, pref `model_tray`), Unfold stays the default: a solid card tucked 12px behind the box
  (no third card) drops out 6px below the box and holds the tray, with a drop shadow.
- **Round 3 (Charles, 23:08Z)**: on Windows the stream card rises into the top strip (main.y = 4;
  sidebar and support stay under the strip); the caption buttons sit on the frame right of the
  card's tab, which is a drag area; no "needs you" pill; split/terminal/folder tools sit inside the
  content well, left of the rail. Windows CI also builds `Cauldron-setup.exe` (per-user NSIS,
  `installer/windows/cauldron.nsi`) and publishes it with the exe.

**Session, 17 Nov 2026: Cauldron M6, the execution engine (sandbox and herdr).**

- **Agents' commands run in a sandbox.** That covers bash, checks, Rampart's vetting
  and the sealed and mutation runs. It is bubblewrap on Linux and Seatbelt on macOS
  (`crates/core/src/sandbox.rs`). Agents write only to their worktree, git's store
  and a private /tmp. `.backspace/`, Backspace's data and your SSH, cloud and CLI
  credentials are hidden. The policy, git hooks and config, and sealed tests are
  read-only. Secrets are taken out of the environment.
- **Coding-CLI workers run in it too** (runner `Request.wrap`). They keep only their
  own login.
- **Config.** `[sandbox] mode = "auto" | "required" | "off"`, `network`, `pass_env`,
  `hide`. **On Windows** commands run at low integrity with mandatory labels
  (`backspace-jail`, or `__backspace_jail` on any Backspace binary). The network
  stays on there, and agents cannot commit.
- **herdr.** It sits behind `herdr::Supervisor`, pinned to 0.9.5 and off by default.
  Any other version falls back to native. Its states are signals, never gates.
- **Rampart.** It prefers a model other than the lead's. In the sandbox it gets a
  read-only, offline shell.
- **Details:** `docs/cauldron/M6-NOTES.md`, `M6-REPORT.md`.

**Session, 17 Nov 2026: Verify, Ship and Learn (Platform PRD §4.4-4.6).**

- **Stages are now Plan, Execute, Verify, Ship, Learn.** `Phase::Test` is the Verify
  stage; `Commit` is renamed `Learn` (an old `"commit"` in phase.json or prefs still reads).
- **Verify** (`crates/core/src/deliver.rs`) judges the run against `plan.json` (now
  written next to spec.md): each acceptance command runs in the run worktree, every
  criterion needs a ticket, every ticket must be finished, sealed tests must match
  their hash, and no test may be deleted, skipped or lose asserts since the run
  started. Output: `.backspace/verify.json` + `VERIFY.md`, pinned to one commit.
- **Ship** delivers exactly that commit: `local` (run branch), `branch` (pushed as
  `cauldron/<slug>-<sha>`) or `pr` (via `gh`). Never merges. A later commit sends the
  work back to Verify; a missing `gh`/remote is an error, not a delivery. Record:
  `.backspace/delivery.json` + `DELIVERY.md`. Prefs `ship_target` picks the target.
- **Learn** runs right after Ship; if it fails the delivery stands and notes are kept.
- **CLI:** `backspace-cli <ws> "<goal>" [--ship local|branch|pr]` carries on through
  Verify, Ship and Learn once the agents finish; `status <ws>`; `deliver <ws>` retries
  from Execute without agents (exit 2 when nothing was delivered).
- **`crates/decision`**: decision.rs and ladder.rs, no Cauldron dependency;
  core re-exports them and adapts `ModelSpec` through `ladder::Rung`.

**Session, 16 Nov 2026: Cauldron M5, Builder and Rampart.**

- **On the long path, an independent Rampart writes the tests first.** The lead's
  first `work_tickets` starts it (`AgentKind::Rampart`). It sees only the approved
  spec.md and baseline.json, and may only `read`/`list` its baseline checkout
  (`.backspace/rampart/tree`) and call `submit_ramparts`.
- **Every test must fail on the baseline in all 3 runs**, and every criterion needs a
  test. The first 3 suites wait for your yes. Then they are sealed
  (`.backspace/rampart/seal.json`, hash per file) and committed to the lead's branch.
- **Workers are held to the seal.** A changed sealed file refuses the delivery. The
  tests for the ticket's `covers` run 3 times. A pass is mutated for a rampart score.
- **§7.4:** 3 failures, the same failure twice, the cheap budget, or a cheaper frontier
  leads to ONE frontier call with a digest, then you.
- **Code:** `crates/core/src/rampart.rs`. Details and limits: `docs/cauldron/M5-NOTES.md`.

**Session, 13 Nov 2026: Cauldron M4, the planning stage.**

- **A long task plans before it builds.** With intake on and a task on the long
  path, Main's tickets are refused until it calls `submit_spec` with a typed
  checklist (goal, criteria, a test per criterion, non-goals, constraints,
  dependencies, task type). Code checks it, captures the "before" baseline
  per task type, writes `.backspace/planning/spec.md` and asks you for a yes.
  The yes is bound to the file's SHA-256 (`crates/core/src/planning.rs`).
- **CLI planners** reach it through the MCP tool `submit_spec` (`/v1/plan/spec`).
- **Not done:** the decision-model scoring (`planning::score`) is unwired until
  the §10 eval; there is no UI button for the yes; `tests.md` waits for M5. Details:
  `docs/cauldron/M4-NOTES.md`.

**Session, 24 Oct 2026 — Plan, Execute, Ship, Commit, and the note chain.**

- **The stages were planned (docs/PLAN-PHASES-2026-10-17.md) and half built in
  core, with no face.** Now `Phase` has `Commit`, `Stage` (Plan, Execute, Ship,
  Commit) groups the phases for the app, and `phase.json` keeps spend per stage
  (work, and the decisions on top, from `router_cost_usd`). A strip under
  Home's composer (`ui/stages.js`) shows them, each stage's decision model
  (click to pick, or "Rules only", which is free) and what stops its gate.
- **Gates:** Plan is the spec and plan gates that already existed. Execute opens
  by rules once every ticket is finished (`stages::execute_gaps`). Ship is yours
  alone. Commit runs the Librarian. A stage's model is asked first and may only
  refuse (`PhaseState::veto`, recorded as a model gate); an unreachable model
  leaves the rules' answer standing and says so.
- **Notes chain up:** `leave_note` (in-process agents and, through the bridge,
  CLI workers) keeps a line on the agent (`AgentRecord.notes`). When a ticket's
  work is accepted its notes move to its parent, deduped, so the main agent holds
  the compiled list. At Commit the Librarian's model (or rules, with none) keeps
  or drops each one with a reason, keepers go through `memory::propose`, and one
  `drain` makes one memory commit with a receipt. The model can only drop what
  it names; `drain` still refuses secrets and what you said not to remember.
- **Not done:** the strip is on the ADE home only, not the IDE; Plan's and
  Execute's model reviews exist for Execute, Ship and Commit but Plan's model is
  not asked yet (its gates are the rules already there); no bake-off
  (`tools/decide-eval`) yet, so no model is recommended per stage.

**Session, 23 Oct 2026 — Orchestrator, executor, and harnesses that talk.**

- **Who runs a project is two choices now.** The ADE composer's model chip is
  the orchestrator (`prefs.planner`: plans, reviews, talks to you); a new
  executor chip beside it says who builds each ticket: one harness
  (`prefs.worker`) or the router, with the models it may not use
  (`prefs.worker_exclude` → `router.exclude_sub`, honoured by routing and by
  escalation). `Runs` in `ui/picker.js` draws both; Settings has them too.
- **Per-app settings.** Settings gets an Apps group: Chat (what was "Chat
  behavior") and Workbench (orchestrator, executor, harness tiles).
- **Harness tiles.** A canvas can hold any harness in its own chat thread
  (pane kind `harness`, with `thread`, `label`, `coordinator` on `PaneSpec`).
  The open tab's tiles are written to `<data>/relay/tiles.json`
  (`crates/core/src/relay.rs`). `@codex …` typed in a tile goes to the `codex`
  tile with the sender's last answer as context, and the answer is posted back
  without a turn; a harness can do the same itself through `backspace mcp`'s
  `list_tiles` / `message_tile` (or `backspace tile send` for CLIs without
  MCP), and then the answer comes back as its next turn. Right-click a tile's
  header to make it the tab's coordinator: its brief says to split the work
  and hand it out.
- **What cannot work:** nothing reaches a CLI mid-turn. Each turn is its own
  headless process, so a letter for a busy tile waits in `Chats::inbox` until
  the turn ends (`Fleet::schedule_relay` pumps every 700 ms). A chain of
  hand-offs stops at 6 (`relay::MAX_HOPS`). Terminal canvases are untouched:
  typing into a PTY running an interactive TUI has no way to know when it is
  ready or to read an answer back.
- **Fixed on the way:** a reply that failed at once could remove itself from
  `Chats::running` before it was added, leaving the thread busy for good; the
  handle is now added under the lock.

**Ran:** `cargo test -p backspace-core` (new tests for the relay, the queue,
the hop cap, `@tile` hand-off, a resumed session reading what it missed, and
router exclusions), `cargo check -p backspace-tauri`. The real `ui/` in
`tools/uiharness` with `tools/verify/harness-tiles.js` (two tiles, the
coordinator badge, the `@` chips, a waiting count, the header menu), the ADE
executor menu and Settings → Workbench. **Not run:** real CLIs talking to each
other — no signed-in CLI here.

**Session, 23 Oct 2026 — Brainpowr Engine.**

- **`crates/engine`** (package `brainpowr-engine`) is a new crate that knows
  nothing about Backspace. It is modeled on atomic-chat-core (MIT):
  - `backend.rs` installs a pinned llama.cpp `b11463` build. Asset names and
    sha256 are copied from Atomic's upstream-releases-baseline.json. It
    downloads, verifies, unpacks (zip-slip safe) and records the build in
    `installed.json`.
  - `gguf.rs` reads the header metadata.
  - `session.rs` runs one `llama-server` per model. It does lazy load, LRU
    eviction, pinning, the idle reaper and error classification.
- `model_engine.rs` lost its start/stop engines code. It now exposes
  `engine()`, `install_backend` (a job `engine:<variant>`), `restore` (loads
  pinned models) and `stop_all` (on app exit). It lists the runtime
  `brainpowr`, and `model_gateway::handle_llm` calls `engine().ensure(id)`
  before it forwards. Prefs: `engine` (Settings), `engine_variant`,
  `pinned_models`. The old `engines` pref was dropped.
- UI: Settings → Local models gets a Brainpowr Engine section (builds,
  memory settings) plus Load/Unload/Keep loaded per downloaded model. CLI:
  `backspace-cli engine [install [variant]]`.
- **Ran:** 11 engine tests, including a fake python `llama-server` for LRU,
  pinning and OOM. A gateway end to end with a fake server: the cold request
  loaded in 0.6s, the warm one took 19ms. UI checked in the uiharness with
  mocks. **Not run:** a real llama.cpp download (GitHub returns 403 here;
  a hash mismatch fails safely), real inference, macOS/Windows.
  `spec_gate` failed once and passed on rerun; it is unrelated and flaky.

**Session, 22 Oct 2026 — getting models and starting engines.**

- **`crates/core/src/model_engine.rs`** is the other half of Atomic Chat's
  core. It does two things. *Get* a model: `POST /api/pull` into Ollama, or
  download one GGUF from Hugging Face. The download goes to
  `<data>/models/<org>__<repo>/`, resumes from a `.part`, and finds the file
  by quant through the repo's tree API. *Run* it: `llama-server -m <file>`
  on a free port from 8090, `--alias` = the file name without `.gguf`.
  Running engines join `model_server::detect`, so the model server, Chat and
  small jobs see them with no extra wiring. Engines the user started are
  `prefs.engines` and come back at launch; `RunEvent::Exit` stops them all.
  `ollama serve` can be started too.
- Downloads and pulls are background jobs (`jobs()`, `cancel`). Settings →
  Local models → Get models shows five suggested small models (Pull into
  Ollama / Download GGUF), any Ollama name, any HF repo's GGUF files, and
  the downloaded files with Start / Stop / Delete. While a job runs, only
  the progress rows redraw.
- No engine binary is downloaded: if `llama-server` is missing the panel says
  how to install it (`brew install llama.cpp`, `winget install llama.cpp`,
  or the release page).

**Ran:** unit tests (repo tree filtering, quant pick, path containment, pull
progress). A one-off end-to-end test, since removed: a fake `llama-server`
on `BACKSPACE_CLI_PATH` was started, listed as a runtime, served through
`served()` and stopped, and a 3 MB download through `fetch` came out
byte-identical. UI screenshot with mocks, including the polling path.
**Not run:** real Hugging Face (blocked from this container), real Ollama
pull, real llama-server, Range resume against a real server, macOS.

**Session, 22 Oct 2026 — the model server.**

- **One URL for every model, like Atomic Chat's `:1337`.**
  `crates/core/src/model_gateway.rs` serves `http://127.0.0.1:7422/v1`
  (OpenAI-compatible: `/models`, `/chat/completions`, `/completions`,
  `/embeddings`, `/responses`). A request names a model; the server finds the
  runtime that has it (Ollama, LM Studio, llama.cpp, MLX, a server on the
  network, a connected machine), rewrites the id and streams the answer back.
  Other machines' models are listed as `<host>/<model>`. On by default,
  loopback only, keyless for tools on this machine; a request with an `Origin`
  (a browser page) needs the token.
- **The network.** `prefs.model_serve.allow_lan` binds `0.0.0.0`, wants the
  token, serves only this machine's own runtimes (no relaying, so two servers
  that list each other cannot loop) and answers a UDP broadcast on 7422.
  `discover()` sends that broadcast and sweeps the /24 for 11434, 1234, 1337
  and 8080. Servers you add are `prefs.lan_models`.
- **Through the connection.** The share link (remote.rs) and the phone link
  (companion.rs) serve the same routes under `/v1/llm` with their own tokens,
  so a connected machine (Settings → Machines) shows its models here and the
  phone can chat with the desk's models.
- **Where it shows.** Settings → Local models gains Serve and On the network
  (scan, add by address, remove). Chat lists a "Model server" router when it
  reaches anything beyond Ollama (`router:backspace`); small jobs can pick
  `backspace:<host>/<model>`. `backspace-cli serve-models [addr]` runs it with
  no app, for a GPU box with no screen.
- Fixed the Ollama hint that suggested the non-existent `lfm2.5:2.6b`.

**Ran:** `cargo test -p backspace-core` (142 pass, incl. a loopback streaming
test of the proxy); `cargo check -p backspace-tauri`; by hand, a fake
OpenAI server on :1234 behind two `serve-models` (one LAN with a token, one
loopback that adds the first as a network server): listing, streamed chat
through both hops, 401 for an `Origin` and for a LAN caller without the
token, and 404 when the LAN caller asks for a relayed model. Settings panel
screenshot in the uiharness with mocks. **Not run:** real Ollama/LM Studio,
two physical machines, macOS build, the share/phone `/v1/llm` routes end to
end (they call the same handler).

**Session, 22 Oct 2026 — Our own sea.**

- **The sharks are ours now.** stackedlol/ascii-sharks has no licence, so its
  hammerhead is gone and `crates/tauri-app/ui/ocean.js` draws the Sharks and
  Koi backdrops from scratch: each animal is a spine of points following its
  head (so turns travel down the body), its outline is laid along that spine
  and inked into a character grid. Sharks hunt three schools of small fish
  that scatter from them and leave a wake; koi meander and avoid each other.
  `Art.apply` starts it for a shark or koi backdrop and stops it otherwise.
  The ascii-sharks entry left THIRD_PARTY_NOTICES.md.

**Ran:** the real `ui/` in headless Chromium: Sharks white (dark), Sharks
black (light) and Koi animate at ~55-60 fps with no page errors; with
reduced motion the frame is still; switching to Plain removes the canvas.

**Session, 22 Oct 2026 — the phone app starts.**

- **SwiftUI, in `mobile/ios`.** Step 1 of `docs/companion.md`'s plan, against
  the companion API the desktop already serves. The project is XcodeGen
  (`project.yml`); the `.xcodeproj` is generated, not committed.
- **The frame from the mockups.** Menu, orb and machine across the top; a
  floating Chat / Tasks / Make bar; chats in a drawer from the left. Tasks are
  the open project's approvals (swipe right approves, left sends back) and its
  open tickets. Make is a prompt box, templates and earlier chats.
- **Pairing.** QR scan, a pasted `backspace://pair` link (also opens the app),
  or address and token by hand; `/v1/hello` is checked first and the pairing
  lives in the keychain. *Try a demo* runs on canned data (`DemoBackend`).
- **Not in v1:** push, live events (it polls), attachments, voice, several
  Macs, local models served to the phone.

**Ran:** nothing locally — no Xcode in the cloud container.
`.github/workflows/ios.yml` builds, runs the unit tests on a simulator and
uploads demo screenshots; that run is the compile.

**Session, 22 Oct 2026 — the first terminal is Brainpowr Code.**

- **A project's first terminal canvas opens Brainpowr Code** instead of a bare
  shell (`brainpowrPane()` in `extensions/code/code.js`, styles in the new
  `extensions/code/code.css`). It is drawn like a TUI: sessions and running
  tasks in a plum sidebar, a pink ASCII brain and a pixel wordmark in the
  middle, the slash commands, a prompt box and the model under it.
- **It is HTML, not a process in the PTY.** The terminal canvas is not an
  emulator (`TERM=dumb`), so a real full-screen TUI cannot draw there yet.
- **Sessions are the project's chat threads** (`chat_new` with
  `scope.project`), so they are the same threads the ADE lists. `/model` is the
  chat route picker; `/tasks` opens the tickets drawer; `/shell` turns the
  canvas into a plain shell and typing `brainpowr` there turns it back.
  "First" is the first terminal pane across the project's tabs, in order;
  every other terminal stays a shell.

**Ran:** the real `ui/` in `tools/uiharness` with mocked threads, tickets and a
two-terminal tab at 1440 and 1053: home screen, opening a session (markdown,
streaming spinner), the `/` list with arrows, `/help`, `/shell` and back, and
esc folding the sidebar; no console errors. **Not run:** a real CLI reply —
no Tauri here.

**Session, 29 Oct 2026: README split into For humans / For agents.**

- README rewritten in a calmer tone around the Brainwave vision (a desktop
  home for agents). The long material (the task loop, decision models,
  everything in the box, the code map and the full list of limits) moved
  word for word to `docs/HOW-IT-WORKS.md`.
- New stills (`app-home`, `app-ade`, `app-review`, `app-wall`) and
  `tour.gif` from `tools/doc-assets/tour-harness.js` on the UI harness.
- Home's empty-threads copy now says New thread is in the sidebar.

**Session, 29 Oct 2026 (round 5): work area on the theme; New thread under the apps.**

- `.work` uses the card's glass (`--win-bg` 62% + blur) instead of the
  opaque `--card-strong` slab.
- `#newThread` is a sidebar row (`.side-new`) under `#zones`, above the
  tree; the lead pill is gone and `#sideClose` stands alone in the row.

**Session, 29 Oct 2026 (round 4): rail only when folded; New tab page.**

- Pill rail (`#rail`) shows only when the sidebar is folded; open sidebar
  shows the `#zones` tile row (zones, divider, Plugins/Skills/Agents).
- `work.js`: open by default (`bs.work`), starts on a New tab page; opened
  tabs live in `bs.wopen`, each closable; Diffs is labelled Review.
- Evals: tools/uiharness/evals/ade-work.js (updated), work-newtab.js (new).

**Session, 29 Oct 2026 (round 3): the top rail goes; a vertical app rail on the left.**

- Charles: full-height sidebar back; apps as a vertical pill rail (`#rail`,
  its own grid column `--rail-w: 58px`, always shown, hidden in Settings) with
  Plugins/Skills/Agents (`#tbExt`) and the live items; the sidebar row has the
  New thread | toggle pill, back/forward, search, settings. `#topbar` removed;
  `#zones` stays hidden for code that reads it.
- ADE header: no folder button (`Code.head()` returns nothing in pair). IDE:
  `#win.no-session` hides the Canvases/Wall switch until a session runs.
- Sidebar gutter offsets by `--rail-w`.

**Session, 29 Oct 2026 (later): the ADE gets its work area (docs/SHELL-AUDIT.md, round 2).**

- `ui/work.js` (`Work`): a split beside the ADE chat in the card, tabs Files,
  Diffs (Uncommitted | History), Browser, Terminal, Images, Logs, all on real
  commands (`list_files`, `read_file`, `git_changes`, `git_diff`, `git_log`,
  `read_image`, `terminal_*`, `chat_list`/`chat_thread`/`trace_get`). Browser
  and Terminal borrow Code's panes (`Code.browserPane`, `Code.terminalPane`);
  `tracePane` was split so Logs reuses `Code.traceList`.
- In the ADE the panel button opens it and the terminal button opens its
  Terminal tab; RPanel only shows in the IDE. localStorage `bs.work`,
  `bs.wtab`, `bs.work-w`.
- **Ran:** uiharness `tools/uiharness/evals/ade-work.js` with mocked git,
  files, threads and traces. Not run against a real backend.

**Session, 29 Oct 2026: the shell gets a top rail; Chat leaves the nav (docs/SHELL-AUDIT.md).**

- `#topbar` (index.html, shell.css "the global rail"): leading pill New thread
  | sidebar toggle, back/forward, the app switcher (`#zones`, no Chat) centred
  with Plugins (Apps catalog), Skills (Settings › Agent skills) and Agents
  (Chat's agents view), then search, settings and the Windows/Linux buttons.
  The sidebar's top row and its app tiles are gone; the folded pill keeps only
  what is live. `newThread()` in app.js; Ctrl/⌘N and onboarding use it,
  Ctrl/⌘J flips ADE/IDE.
- Settings closes with `#setX`, a 44px round button at the card's top right.
- IDE tabs take six canvases: `MAX_PANES` in code.js and core::layout, 5 and 6
  presets appended (GPUI indexes PRESETS), picker drops "Empty canvas".
- **Ran:** `cargo test -p backspace-core --lib layout`, uiharness
  `tools/uiharness/evals/shell-rail.js`. Not run in a real window: macOS
  lights over the rail and the Linux resize border.

**Session, 25 Oct 2026: agents get browser and desktop use (docs/HANDS.md).**

- `crates/core/src/hands/`: the agents' own Chrome over DevTools (cdp.rs),
  Jev Ultrafast's DOM snapshot and guarded actions ported to Rust
  (browser.rs, snapshot.js vendored), the `browser_task` fast loop with Jev
  (TypeSafe, hosted) or an on-device model held to the page's ids by a JSON
  schema (decide.rs), and desktop screenshots/mouse/keyboard (desktop.rs).
  All as `backspace mcp` tools; `Agent::hands` (browser default, desktop
  opt-in) reaches the server as BACKSPACE_HANDS.
- Agent side panel: a Screen tab (last frame, steps, Take control, the two
  switches, Fast browser model). Commands `agent_hands`, `agent_hands_take`,
  `hands_prefs`, `set_hands_prefs`.
- **Ran:** `cargo test -p backspace-core --lib`, `cargo check -p
  backspace-tauri`, `vite build`; real Chromium under Xvfb driven over MCP
  (open, type, select, check, submit), `browser_task` on both deciders
  against a stand-in model server, desktop tools under Xvfb. No real small
  model or TypeSafe key was available. macOS input/screenshot code is
  compiled only by the Mac workflow.

**Session, 24 Oct 2026 (evening): Charles's Windows walkthrough (PR #31).**

- **Freeze:** opening Settings ran slow synchronous Tauri commands on the UI
  thread (`worktrees`, `colony_status`, `local_models`, `skills_catalog`);
  they, `set_harness` and `chat_activity` now use `blocking`. Keep any command
  that walks disk, spawns or hits the network `async`.
- **Frame:** sidebar open and Ask folded at launch; one 30% glass (`#glass`,
  holed over the card by `holeGlass`) under sidebar, chat column and gutter;
  window buttons inside the card header; a rail when the sidebar folds, with
  live threads/agents; update pill coloured by state.
- **Chat/ADE** sit on Code's card; composers start at one height. Agents'
  Local and Auto chips work. ADE Enter opens a CLI chat in the project; the
  Diagram canvas shows `.backspace/diagram.mmd` via Pele. Terminal dock in
  Code's header (`Code.setDock`).
- **Fixed:** React #300 on agent page → All bots; settings ignoring the asked
  section; resize reopening a folded sidebar; empty tab list crashing the grid.

**Session, 23 Oct 2026 — the frame, after Charles's target design.**

- **Three columns on a flat window.** The sidebar is the window itself; the
  page is a bordered card with its header; the page's chat is a column on the
  right with its composer at the foot. The full-width window bar (#24) and the
  footer are gone. `#win` grid: `--side-w | 1fr | --chat-on`.
- **The sidebar's row** holds the lights' gap (macOS), Back/Forward (a page
  history in `shell.js`, `walk()`), the sidebar toggle, search and settings.
  Under it the **app tiles** (`#zones`): Home, Chat, Code, Memory, pinned
  apps, and + for the Apps catalog. The **machine switcher** and updates sit
  at the foot (`.side-machine`, `#machines`, `#upd`).
- **The tree** (ThreadList.tsx) folds per folder (square while open, chevron
  while shut), hangs threads off a guide line and leads each with a check;
  Home shows it too.
- **Home is the landing page** (`dash.js`, `dash.css`, zone `home`, section
  `#dash`): today's date; Last 30 days (prompts you typed, sessions, active
  hours, busiest weekday, prompts per day by provider, you vs agents) from the
  new `chat_activity` command (`Chats::activity`, tested); Plan usage from
  Accounts; Recent threads; Projects. Weather/sports from the target were left
  out: no data source.
- **Ask is the right column** (`ai.js`): one thread, kept in localStorage
  (`bs.ask`), folded with the sparkle in the page header or ⌘I, width by
  dragging its edge (`bs.chatcol.w`). It steps aside in Chat, and floats over
  the page under 1000px. The header's middle line is its last prompt.
- **Code has no right column** (it has its own sessions). Its painting is
  clipped to the card (`clip-path` on `.win-art`, rounded 12px) and dimmed
  under 58% of the window colour.
- **Settings** fills the window's card. **Motion** moved there (Appearance);
  Phone was already there. The painting now shows only inside Code's card.

**Ran:** `cargo test -p backspace-core --lib` (139 passed), `cargo check -p
backspace-tauri`, `vite build`; `tools/uiharness` at 1486×921 with mocked
threads/activity/accounts on Home, Chat, Code, Memory, Apps, Settings, light
theme and 900px: no page errors beyond the stub's existing Agent skills one.
Before/after pictures: `docs/screenshots/pr-29/frame/`.

**Session, 23 Oct 2026 — UI cleanup on top of the window bar.**

- **One name for the code app: Code.** It was Code on the Apps page and
  Workbench in the trail, Settings and onboarding (which also called Chat
  "Agents"). `extensions/code/extension.json`, `shell.js`, `app.js`,
  `onboard.js`.
- **The trail says where you are.** The open app's button shows its name next
  to its icon (`.zones .zl`); the others stay icon-only.
- **Apps page copy.** Built-in Chat/Code say Turn off / Turn on (it toggles
  `prefs.uses`, nothing is removed); the empty states no longer point at a
  catalog or examples that are not there.
- **Sidebar toggle on the left** in Apps and Memory, where Chat and Code keep
  theirs.
- **The search key reads ⌘K on macOS**, Ctrl K elsewhere.
- **Code fixes.** Its sidebar with no project says "Open a project…" instead
  of Chat's "No chats yet"; the home's machine chip no longer inherits the
  footer's 26px `.mach` box (it read "Loca"); the grid's ResizeObserver no
  longer throws while there is no tab.

**Ran:** `tools/uiharness` at 1440×900 on Apps, Chat, Code (ADE and IDE),
Memory and Settings: no page errors. `vite build` clean.

**Session, 22 Oct 2026 — the window bar, the frame, and Ask.**

- **Two layers.** A full-width `.wbar` (`#wbar` in `index.html`) sits on top:
  the app trail (`#zones`) centred; search, settings and Ask on the right;
  caption buttons at the end on Windows/Linux, 84px clear on macOS for the
  lights. The sidebar card and the page sit in a second grid row under it.
- **Apps stay contained.** Nothing docks beside an app any more: the IDE chat
  dock from the previous session is gone (the split view you open yourself
  still works). `.tbar` holds only the app's own controls.
- **Ask (`ui/ai.js`).** The sparkle at the top right or ⌘I floats a chatbox
  over the bottom fifth of the window, the frame blurred behind it. Typing
  lists matching moves (apps, projects, chats) first; a sentence goes to the
  default model in a thread of its own (scoped to the open project in Code) and
  the reply streams above the box. "Open in Chat" continues it there.
- **No second loader.** The whirl face's "Looking for the models…" overlay and
  its 6s timer are gone (and `.looking`, `.win.booting`). The face shows its
  normal home until `host.scanned()` (the CLI scan has answered: a finished
  scan always lists the CLIs it knows), and offers "Connect a model" only when
  the scan found nothing.
- **The face mounts at boot** (`Chat.init`), because it also draws the
  sidebar tree Workbench uses: since launch lands on Apps, the IDE had no tree
  until Chat had been visited once.
- **Sidebar rows line up.** Thread rows in the tree lead with a 13px glyph and
  share the canvas rows' size, so titles start on one line.

**Ran:** `tools/uiharness` at 1366 (os-win/os-mac classes) and 720: Apps, Chat,
the IDE tree, Ask with a mocked reply. `tsc` and `vite build` clean.

**Session, 22 Oct 2026 — Apps first, a quieter bar, and the IDE's chat.**

- **Launch lands on Apps.** `S.mode` starts at `apps` every time (a folder on
  the command line still opens Code). Apps was already first in the switcher.
- **The app chip is gone.** `Frame.renderBar` and `#appbar` are removed; On/off
  lives in Settings → General only, New is each app's own control.
- **The view switch is centred.** Chat | Agents and ADE | IDE sit in the middle
  of the title bar in both zones; the sidebar copy (`#modesSide`) is gone.
  Below 1280px the IDE puts it back in the row so it never covers the tabs.
- **Sidebar top.** The pill over the card is search + sidebar toggle; New chat
  (with its project chevron) is the card's first row (`ThreadList.tsx`).
- **Footer.** No add-machine `+`, no "Idle" (the who-chip shows only while
  something works). `0 tok` is now a usage chip: Cloud's replies left, else a
  CLI login's own reported quota, else a cooldown, else project spend
  (`Shell` `usage()`); it opens the matching Settings section.
- **The IDE docks a chat.** With a project open, the IDE shows the project's
  chat face on the right (30%, 20–50% by dragging the gutter), scoped like the
  ADE. `#chatDock` in the title bar toggles it; a split you open takes that
  side instead. Per viewer, in `localStorage` (`bs.ideChat`).

**Ran:** the real `ui/` in `tools/uiharness` (headless Chromium, `--no-sandbox`
wrapper) at 1366 and 1053: boot on Apps, Chat with the new sidebar top and the
centred switch, the IDE with three canvases and the docked chat. `tsc` and
`vite build` clean. **Not run:** Rust (unchanged), the real Tauri window.
`tools/verify/shot.js` still calls the old global `useTabsFor` (now
`Code.loadTabs`).

**Session, 22 Oct 2026 — Code owns its engine.**

- **The workbench moved into the app.** Everything Code draws is now
  `crates/tauri-app/ui/extensions/code/code.js`: the per-project tab layout
  and its persistence, the tab strip (drag, rename, the new-tab presets), the
  canvas tree and grid, every pane (session, files, terminal, browser,
  diagram, docs, options, trace), the wall, the tickets drawer and the view
  menu. `app.js` went from 2,528 lines to about 1,085 and keeps the runtime —
  agents, approvals, projects, machines, prefs, settings, updates, the
  sidebar's rows.
- **The project title is the app's head.** `Frame.register` takes `head()` and
  `windowTitle()`; the shell asks the frame instead of building Code's folder
  button itself. `codeTitle()` is gone from `shell.js`. A `head()` that returns
  `null` (Chat) leaves the head empty.
- **The seams are explicit.** The ADE sidebar, Home and Chat call the code
  app's public object (`Code.tab()`, `Code.openView()`, `Code.renderGrid()`,
  `Code.setDrawer()`); the frame asks `Code.layout()` on a layout pass and
  `Code.afterData()` after a refresh. No app function is global any more.
- **One formatting note:** the engine's body sits at column 0 inside its IIFE
  — a 1,500-line re-indent would have buried the move in the diff. It can be
  formatted on its own later.

**Ran:** the real `ui/` in the T3 preview against the `__TAURI__` stub. Booted
to Chat, switched to Code, forced a project and a two-pane tab, then exercised
the tab strip (switch, unnamed layout icon), the New-tab presets (a 2×2 tab
appearing and switching), add-canvas (Browser added as a third pane), the
tickets drawer, the wall view and Chat ↔ Code switching; no console errors
beyond the stale one from before the reload, and the head/title read the
project (`Workbench`, `Workbench · Backspace`). **Not run:** Rust — no
toolchain here; the macOS workflow compiles and publishes `mac-latest`.

**Session, 22 Oct 2026 — the window becomes a frame.**

- **The window hosts apps.** `crates/tauri-app/ui/frame.js` reads
  `extensions/index.json`, gives each app a section in `#body`, loads its style
  before `home.css` (the cascade did not move) and then its script, and knows
  the app only by its manifest. Chat moved to `extensions/chat/`
  (`chat.js`, `chat.css`, `extension.json`); Code's edge is
  `extensions/code/code.js` (its engine is still `app.js`).
- **The title bar names the app.** A chip after the switcher holds the name, an
  On switch and New. On is `prefs.uses` (Settings → General keeps the same
  toggles); New is the app's action — a chat, a tab. Off apps stay in the
  switcher, dimmed; clicking one turns it on. The last app cannot be turned
  off, and going to an off app turns it on.
- **The shell stopped hardcoding the two.** `setMode` takes its ids from
  `Frame.ids()`/`Frame.onIds()`, `Shell.elFor` asks the app which section is its
  face (Code's ADE pair mode still uses the chat face), window classes come
  from `Frame.syncClasses`, and the first paint of a visible section is
  `Frame.paint` instead of a `Chat.render()` branch. `Workbench` no longer
  repeats over the project in Code's title.
- **Narrow bars.** The chip put the 1053px bar over budget; below 1180 the
  search button is its icon, below 1060 the chip drops its On/New words, below
  900 its name. `docs/extensions.md` has the manifest and the hooks.

**Ran:** the real `ui/` in the T3 preview against the `__TAURI__` stub at 1053
and 1366 in both themes — On/off (from the chip, a dimmed switcher icon, and
Settings), New (a tab's layout popover, a chat), Memory/Apps hiding the chip,
and the bar measured for overflow. **Not run:** Rust — no toolchain here, so
the macOS workflow is the compile.

**Session, 22 Oct 2026 — the update installs itself, and Chat sits on paper.**

- **Updating is no longer manual.** The pill still finds a newer commit on
  `mac-latest`; clicking it now calls `install_update` (new
  `crates/tauri-app/src/update_install.rs`). It downloads the release's own
  `Backspace-mac.app.zip` — the artefact a person gets — streams it into
  `$TMPDIR/backspace-update-<pid>`, unpacks it with `ditto -x -k`, checks that
  `CFBundleIdentifier` is `computer.backspace.app`, then writes `swap.sh` and
  quits into it. The script waits for this pid, moves the old bundle aside,
  copies the new one in, puts the old one back if that copy fails, strips
  quarantine, opens the app and deletes the temp folder. Every failure after
  the quit ends with a bundle reopened: there is no window left to show an
  error in.
- **It refuses where it cannot write.** The bundle's parent is probed with a
  real file before 25 MB is spent, so a build running from a mounted dmg says
  so instead of unpacking into nowhere.
- **Progress.** An `update:progress` event (`{stage, pct}`) drives the pill and
  Settings → Updates: Preparing, Downloading 42%, Unpacking, Installing,
  Restarting. The button reads "Install & Restart". There is no done state: on
  success the window is gone and a new one is what comes back.
- **The one-time install stands.** Only builds from `08b0371` on can replace
  themselves; an installed 0.1.0 still opens the release page. One manual
  install (v0.1.1 still carries the bridge build), then the pill does the rest.
- **Chat → Agents is paper.** The chat zone floated translucent over the
  backdrop painting, which washed the prose out at any real wallpaper. It now
  uses the sheet Apps and Memory use (`--paper`, 12px radius, a hairline, the
  composer as the only card), and the chat face's own theme
  (`crates/tauri-app/web/src/styles.css`, rebuilt into `ui/chat-web`) takes the
  app's paper/card/line/text tokens, so the pane, bubbles, menus, dialogs and
  code chrome match in light and dark. `npm run build` reproduces the committed
  bundle byte for byte — check that before hand-editing anything under
  `ui/chat-web`.

**Ran:** the macOS workflow on both branches (`39756652257` compiled the
installer, `39760466628` built and published `c30c3ff` as `mac-latest`),
`npm run build`, and the real `ui/` in a headless page against a stubbed
`__TAURI__`, measuring computed styles in both themes. **Not run:** nothing
local in Rust — no toolchain here, so the workflow is the only compile.

**Session, 21 Oct 2026 — the update check, and the branch caught up.**
Branch `nightly/feature/delegation`, now merged with `origin/main` (the Chat
face redesign, PR #6). The owner asked why updating from inside the app never
worked, and whether pushing a release was the fix.

- **Why it never worked.** `update.rs` asked
  `/repos/chamsco/ohMyHarness/releases/latest`. Two faults, either fatal: the
  repo is the pre-rename name, and `/releases/latest` ignores pre-releases —
  and the only release is the rolling `mac-latest` pre-release. The endpoint
  404'd, which the code read as "nothing newer", so every published build has
  said "Up to date v0.1.0". The tag is not a version either, so the
  dotted-version comparison could not have matched even with a 200.
- **What it does now.** The check asks
  `/repos/chamsco/Workbench/releases/tags/mac-latest` and compares *commits*.
  The workflow writes the commit it is building into
  `crates/core/src/build_stamp.rs` before building (`GITHUB_SHA`), the release
  carries its commit in `target_commitish`, and a different commit means main
  moved and a newer build is out. A hand build has no stamp and is never offered
  an update. `UpdateInfo` gained `build`; both shells' copy now says "build", not
  "version". The binary keeps a `#[used]` copy of the commit as well: a release
  build folds the seven bytes the check actually uses into machine instructions,
  so without it no one -- the workflow included -- can read a shipped app's
  commit back out of it.
- **Still manual.** "Download & Update" opens the release page; nothing replaces
  the app in place. There is no `tauri-plugin-updater`, and an unsigned,
  un-notarized bundle is a poor candidate for one. It is in the README's
  "What it doesn't do".
- **The one-time catch, done.** Every app published before this fix has the old
  check compiled into it, so none of them can see the fix: the old check reads
  `/releases/latest` and skips pre-releases, which is all this project
  published. `v0.1.1` is the bridge — one non-pre-release carrying the same
  build as `mac-latest` (`ba5c695`) — so an already-installed app is offered it.
  It stays the repository's "latest" release; rolling builds keep going to the
  `mac-latest` pre-release, which is what every fixed build asks for.
- **The merge.** `Agents.tsx`, `bridge.ts` and the committed bundle conflicted
  with main's new sidebar. Both sides had only added fields to `bridge.ts`; main
  had moved "New bot" out of the sidebar to the home page's KPI line, so the
  Delegate row now sits under "New chat". The bundle was regenerated with
  `npm run build`, not hand-merged. main changed no Rust files at all.

**Ran:** `npx tsc --noEmit`; `npm run build`; the update logic re-run against
the live release payload (`target_commitish` parses, the same commit is not
newer, a different one is). **Not run:** anything `cargo` — this machine has no
Rust toolchain, so the Rust above was written but never compiled. `test.yml`
runs `cargo test` on a pull request, and `macos.yml` has a new step that fails
the build if the app does not carry its commit; those are the first real checks.

**Session, 18 Oct 2026 — the phase audit, skills, and the Delegate sheet.**
Branch `nightly/feature/delegation`. The owner sent the Delegate mockup
(unassigned tasks on the left, bots with model, `$/min`, `Busy until` and a
queue on the right, drag to assign, an Auto switch) and asked three things:
how the decision model is wired per phase and where it breaks, whether skills
can be added/deleted, and a nightly branch where routing is visible and
overridable. Audit, decisions and limits: `docs/DELEGATION-2026-10-18.md`.

- **The audit's headline** (verified against the code, not the plan): routing
  is per *role*, never per phase; `route_for(role, job, task, context)` has no
  phase field (`router.rs:187`). `Phase::Test`/`Ship`/`Done` are unreachable;
  gates 3–5 have no code. Plan mode's spec prompt and read-only permission are
  set *after* the non-CLI early return (`chat.rs:1532` vs `1548-1557`), so with
  an API/local route no `SPEC.md` is written and gate 1 never runs. A failed
  check and a human rejection do **not** escalate, although
  `default-config.toml` says they do (`harness.rs:2438-2496`). `pin_main`
  discards Jev's model choice (`router.rs:287-299`). `may_plan()` is dead code.
- **Skills.** Built-ins are compiled in (`include_str!`, `skills.rs:11-34`) and
  can only be shadowed, never deleted or disabled. A user folder adds one; a
  `<project>/.backspace/skills` folder silently overrides a built-in for every
  role, and agents can write there. Details and the minimal safe change (a
  `disabled_skills` list plus add/delete/enable commands) are in the doc; none
  of it is built.
- **The Delegate sheet.** `crates/core/src/delegate.rs`: a `Board` of tasks in
  `<data>/delegation.json`, `auto_assign` (shortest queue, then cheaper minute,
  then older bot, with the reason recorded), and `snapshot` (each bot's queue
  priced at `(in·4k + out·1.2k)/1e6` a minute; a CLI is free). `from_tickets`
  imports the open project's unsettled tickets once each. Commands in
  `main.rs` (`delegate_state/add/update/delete/assign/auto/import`).
  `web/src/app/Delegate.tsx` draws the mockup: drag a card to a bot or back,
  chips with the assignment's note on hover, a select for keyboard/touch, Auto,
  and "From plan". Opened from Chat → Agents → Delegate.
- **Deliberately not done:** nothing dispatches (assigning does not spawn a
  worker); the price is an estimate; Auto is a two-line rule, not Jev. Wiring
  it to the router needs the phase field first.

**Ran:** `cargo test -p backspace-core` (the crate's suites, including 7 new
`delegate` unit tests); `cargo check -p backspace-tauri` with
`TAURI_CONFIG='{"app":{"macOSPrivateApi":false}}'` (the plain `cargo check`
trips tauri-build's private-API allowlist; the real build is through
`tauri build`); `tsc --noEmit`; a production `vite build` into
`ui/chat-web/`; and `tools/verify/delegate.js` in the uiharness — **22 checks,
no page errors**, screenshot `docs/assets/delegate.png`. Note for the next
session: on this machine esbuild hangs when its cwd is inside the workspace,
so the web bundle was built from a `/tmp` copy of `web/` and copied back.

Still open from this work: the four gaps above; a phase field through
`Router` and one `[router.phases]` table; decision spans + a memo; human
override at the spec gate (`record_spec` accepts only `Rules`); and making a
delegated task actually open a bot thread and send it.

---

**Session, 17 Oct 2026 — bots, projects and routines in Chat's Agents side.**
The owner sent Kuvo Code screenshots (bots with a name, face and job; a "Start
From" sheet; a bot page with "Start its job"; a bot that asks what its routine
should cover and then wakes itself). Design and decisions:
`docs/AGENTS-PROJECTS-ROUTINES-2026-10-17.md`. What landed:

- **Projects are a folder plus the bots assigned to it** (`crates/core/src/projects.rs`,
  `<data>/agent-projects.json`). Deliberately separate from Workbench projects:
  no tickets, branches or approvals. One project per canonical folder; a bot can
  be on several. Agents assigned to a project and talked to from it run in the
  project folder instead of their own workspace (`chat.rs` cwd choice) and read
  project memory.
- **Routines are part of a bot** (`Agent.personality`, `Agent.routines`), because
  a routine needs the bot's model, rules, memory, folder and computer. Own
  creation flow (`RoutineDialog`: what → when → where) reachable from the bot
  page, the advanced editor and Upcoming routines. `fleet.rs` fires due routines
  while the app is open: 30 s weak-ref tick, posts `Routine · <name>` into the
  bot's (project) thread via the same `chats.event` the webhook uses, then
  advances the wake; a busy bot stays due. Manual "Run now" posts without moving
  the wake.
- **New-bot sheet** (`bot-create.tsx`): Start From (7 templates) → Name & job →
  Look (colour + face) → Personality (9 chips) → Job → Model → Lives On (This
  Mac / a project), plus "add its first routine". `Agent.job` stores the
  one-liner, a blank line, then the long instructions; every subtitle shows the
  first line.
- **Bot page** (`BotHome`) for an empty agent thread: avatar, job, status,
  the Kuvo copy, "Start its job", routine cards with next wake / Run now / edit.
- **Sidebar/home** (`Agents.tsx`, `projects.tsx`): New bot, filter, **Bots** with
  Working… / Needs you / Wakes … / Watching status lines, **Chats** + Groups,
  **Projects**; home has bot cards, Upcoming routines, project cards. The "Bots"
  label is the way home (and from a project thread it lands on the project page).
- **Commands** (`main.rs`): `agent_projects`, `agent_project_save`,
  `agent_project_delete`, `agent_project_assign`, `routine_save`,
  `routine_delete`, `routine_run`, `routines_sync`. The bridge is in
  `web/src/bridge.ts` (`Project`, `Routine`, project page state, status and wake
  helpers).
- **The reference's question interaction is a message primitive now**: a bot can
  put fenced `ask` / `routine` JSON blocks in a reply and the chat face draws
  them as a question card (options, Skip, Answer) and a routine proposal (Add
  routine / Not now); `Agents::brief_in` teaches both conventions, "Start its
  job" invites the ask block, and `web/src/app/ask.tsx` is the renderer. Answer
  sends `Answer: …`, Skip sends `Skip this question.`, Add routine goes through
  the same `routine_save` as the sheet. Invalid JSON is one quiet line, never
  source.
- **A shell/Tailwind collision found and fixed**: `ui/style.css`'s shell-wide
  `.grid { height: 100% }` (Code's canvas container) is unlayered, so it beat
  Tailwind's `.grid` utility everywhere in the window; inside the chat face
  every grid inherited the full height (the ask card's checkbox drew 2px of
  border). The rule is now scoped to `#grid` — the only element that carries it
  (`app.js`/`home.js` set `#grid.className`) — and the uiharness asserts the
  checkbox is 16x16 so it cannot come back silently.

**Ran:** `cargo test -p backspace-core` green (113 lib + every integration
suite, including the new routine next-wake maths with a negative UTC offset,
routine save/booking, brief/personality/project text, and the projects store);
`cargo check -p backspace-tauri` green; `npx tsc --noEmit` green;
`npm run build` wrote `ui/chat-web`; the existing Code-surface verify
(`sidebar-and-canvas.js`) still runs clean after the CSS scoping. The uiharness
acceptance is `tools/verify/agents-projects.js` — **83 checks, four runs, all
green, no page errors** — covering the switch, sidebar statuses, home, new-bot
sheet, bot page + Start its job really sending, 3-step routine dialog, project
page + back, the ask card answering with the real payload, the routine proposal
adding with the real payload, and the checkbox regression. Screenshots in
`tools/verify/out/agents-{home,bot-page,new-bot,ask,project-page,routine}.png`.
**Not yet done:** nobody has clicked it in a real window. The chat face changed,
so a running app needs a restart; the Tauri shell assets (`style.css`) are plain
assets and need no build.

Still open from this work: routines only run while Backspace is open; a Chat
project's `machine` is stored and shown but only "this Mac" is settable; opening
a Chat project in Workbench (tickets, branches, approvals) is the natural next
step; the ask card takes choices only (no free-text "Other" field).

---

**Earlier session, 17 Oct 2026** (commits `cae2c37`, `dd9bbbb`, and the revert
that parked stacks). Three things, no new crate:

- **Ghost chats are one-off, and now behave like Whirl's incognito.** Two
  defects, both reproduced in the UI harness before the fix: turning the mode
  on left the sidebar up until the first message was sent, and leaving a ghost
  by anything other than its own toggle left the thread alive in the core
  (`chat_delete` was never called, measured as `deletesOnLeave: 0`). Now the
  sidebar collapses as the mode goes on, `goHome`/`openThread`/`setScope`
  destroy the ghost they leave behind, and `Chats::purge_ghosts` (new command
  `chat_purge_ghosts`) scrubs leftovers as the mode is entered, which is
  Whirl's `purgeIncognito` on enter. `tools/verify/ghost-flow.js` drives the
  whole flow through `window.WhirlChat` and the real composer.
- **Panes stack, parked.** The accordion was built and verified, then set
  aside on the owner's call: it lives on branch **`pane-stacks`**
  (`b25a509`), not on `main`. That commit makes a stack a column of cards, one
  open and the rest folded to a 30px header, adds `Node::activate`, lets a
  drop on the middle of a canvas stack, and raises a tab to eight canvases.
  `tools/verify/pane-stack.js` and `pane-stack-shot.js` are in that commit and
  are deleted here with it. To bring it back: `git cherry-pick b25a509`, but
  read the revert first, because `main` has moved since.
- **A comment-prune plan**, `docs/COMMENT-PRUNE-2026-10-17.md`, from a swarm
  in the pstack shape (13 auditors, 13 verifiers). 233 delete, 26 refactor,
  23 keep. Raw slices in `docs/comment-prune/`. The 15 Oct audit's fuller
  census (1718/57/333) is listed as the backlog, and the four places the two
  disagree are called out rather than merged. **Nothing was deleted.**
- **Team chat is no longer offered.** The canvas type and its renderer stay, so
  a tab that already holds one keeps working; it is gone from the "+" picker
  and from the empty-canvas chooser. Put the `board` entry back in `VIEWS`
  (`ui/app.js`) to offer it again.

**The chat face changed, so a running app must be restarted.** `web/` was
touched (the ghost fix), so `ui/chat-web` was rebuilt and is committed; the
Tauri shell (`app.js`, `chat.js`, `style.css`) is plain assets and needs no
build, but the running binary has to be restarted to pick them up.

What was verified this round, and what was not:

- **Ran:** `cargo test --workspace --exclude backspace` (166 passed, 0 failed)
  against the stack and ghost work, and `cargo check -p backspace` (the GPUI
  shell still compiles against the changed layout). The stacks themselves are
  now off `main`, so on this tree the layout covers the old leaf/split shapes
  only.
- **Ran:** `tools/verify/ghost-flow.js` in the uiharness, green, plus the
  older `ghost-real.js` for the collapse, and a boot check confirming `VIEWS`
  no longer offers Team chat.
- **Not done:** nobody has clicked either feature in a real window. The ghost
  work was checked against the real face bundle but not against a real core, so
  `chat_purge_ghosts` is only covered by its Rust test.

Still open, and worth doing next (in the order I would take them):

1. **The phase plan** (`docs/PLAN-PHASES-2026-10-17.md`): specification,
   execution, testing, deployment, plus a fifth that runs underneath all of
   them, the **Librarian** (the single writer to the memory repo: subagents
   propose, the main agent compiles, the Librarian decides, places, supersedes
   and commits once per batch). The plan also picks the decision model per
   decision kind: rules, then a local model (this machine has qwen3:1.7b,
   granite3.2:2b, gemma4), then Jev, then the strong model, with a bake-off in
   `tools/decide-eval/` before any gate depends on a model. That is the next
   build, and the plan lists what already exists for each piece.
2. **The two security items in the prune plan**, which are code and not
   comments: `companion.rs:87` accepts a URL-borne token the comment says must
   not be a credential, and `prefs.rs:218` lets `allow_lan: false` sit beside a
   LAN address. One typed `Listen` closes the second.
3. The generated comments in `crates/core/src/harness.rs`, where the numbered
   steps lost one of their number and the compiler note at 2792 is a fragment.
4. The three big refactors the audits name and no sweep will fix: `ToolDef`
   forcing `Box::leak`, the duplicated layout grammar in `ui/app.js`, and the
   two chat renderers behind `chat.js`'s `whirl` fork.
4. Everything already open from the 14 Oct block below.

---

**Previous session, 14 Oct 2026.** Everything in `docs/PLAN-NEW-FEATURES.md` is
shipped (see the table at the top of that file), plus two the plan did not
have. What changed:

- **New crate `crates/colony`** (`backspace-colony`, MIT): durable,
  chat-addressable workspaces — a WSL2 distro or Hyper-V VM named, created,
  used and destroyed by an agent through `colony_create` / `colony_exec` /
  `colony_list` / `colony_status` / `colony_destroy`. `Backend` trait with
  `VisorCli` (drives `capsule/`'s `visor-core` JSON CLI) and `FakeBackend`
  (25 tests, no VM). Docs: `docs/COLONY.md`; the landscape it borrows from:
  `docs/DURABLE-OBJECTS-2026-10.md`. `backspace-core` and `backspace-tauri`
  now depend on it; `cargo build --manifest-path capsule/core/Cargo.toml`
  builds the CLI it drives (that crate is its own workspace on purpose).
- **`crates/core/src/accounts.rs`**: several logins per CLI in their own
  profile dirs (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`, …), health, cooldown, and
  `Automatic` / `Manual` / `Off`. Wired into `run_cli_turn` (`account_env`,
  health notes, a confirmed usage limit parks the login). Settings →
  **Accounts**. Never switches on a plain rate limit.
- **`crates/core/src/model_server.rs`**: finds Ollama, LM Studio, llama.cpp,
  MLX and loopback OpenAI endpoints, ranks them, marks the tiny ones (≤ 4B or
  a name/size heuristic), and recommends what to delegate to. Settings →
  **Local models**; `backspace-cli models` prints the same. The chosen model
  becomes `advisor.scout_model` (`local_subagent` in `harness.rs`).
- **Board threads**: `BoardMsg.reply_to` / `.thread`, `board::reply`,
  `conversations`, `between`; the `dm` and `read_conversation` tools (API,
  MCP and `msg send --reply`); a **Conversation** canvas beside Team chat.
- **Settings redesign**: grouped left nav (Personal / Integrations / Coding /
  System) and an Appearance panel (accent per theme, background, foreground,
  UI and code fonts, translucency, contrast) over `Prefs::appearance` +
  `set_appearance` (validated and clamped Rust-side).
- **Carry on, for workers too (audit P0-2).** A restart marks an agent
  `interrupted` instead of `failed`, its ticket goes back to `queued`, and
  `Harness::resume` re-enters the ordinary worker path: same worktree, same
  branch, and a CLI worker answers in the session saved on
  `AgentRecord::ses`, so the result still goes through check → review → merge.
  Inbox → *Needs you* has **Carry on**; a failed or still-running agent is
  refused. `crates/core/tests/interrupted.rs` covers it (the fake claude is
  node-based, so the test runs on Windows too).
- **ponytail skill** vendored (`crates/core/skills/ponytail/`, MIT) and
  injected into workers by default.
- **Terminal canvas** (`portable-pty`; `terminal_open/read/write/signal/close`
  in `crates/tauri-app/src/main.rs`, `terminalPane` in `app.js`): a real shell
  in the open project's folder, chat-free, with a bounded PTY test that runs
  no window. Home's empty state starts the same project by task *or* by view.
- Tests: `crates/core/tests/features.rs` covers conversations, the local
  scout model and account failover end to end without a network or a VM.

Still open, and worth doing next (in the order I would take them):

1. **Local routing fails hard when the runtime is down.** A job ticked in
   Settings → Local models is chosen *first*; if Ollama is stopped the job
   fails instead of falling back, and `backspace-cli models` still says
   "nothing running: small jobs stay on the main model" while a model is
   configured. One cached liveness probe per runtime would close both.
2. **State growth (P1-5)**: `board` is never trimmed, `parked` keeps finished
   conversations forever, `agents` is fully serialized on every save, and every
   event ships the whole `ProjectState` over IPC.
3. **Panic surface (P1-6)**: pervasive `lock().unwrap()`, direct indexing
   (`s.agents[id]`), `project.rs`'s `ancestry` on a stale parent.
4. **Half-accounted CLI workers (P1-8)**: their spend never reaches
   `total_cost_usd`; Codex's thread id is not captured, so a resumed Codex
   worker starts cold even though a Claude one does not.
5. `prefs.json` permissions on Windows (P0-4, partly), a per-turn timeout for a
   hung CLI, moving worktree workers onto `backspace-runner`, and
   checkpoint→switch→resume for accounts (today a turn that dies on a limit is
   re-asked on the new login rather than resumed).

**This round changed the Tauri shell, so the running app must be rebuilt**
(`cargo build --release -p backspace-tauri`) to see the Settings redesign, the
Conversation and Terminal canvases, and the Accounts/Local models panels. The
`web/` chat face was not touched, so `ui/chat-web` does not need a rebuild.

What was verified this round, and what was not:

- **Ran:** `cargo test --workspace --exclude backspace` — 133 tests green,
  including `crates/colony` (25), `crates/core/tests/features.rs` (11, among
  them an end-to-end proof that a `scout` delegation reaches the chosen local
  model over HTTP), the e2e suite, and the bounded PTY test in
  `crates/tauri-app`. `cargo check -p backspace-tauri` is clean.
- **Ran:** `cargo run -q -p backspace-cli -- models` against this machine —
  it finds the four runtimes and reports that none is up.
- **Ran:** `backspace-tauri.exe` (debug, isolated `BACKSPACE_DATA`) — it
  launched, painted (12 WebView2 processes), survived 18 seconds, and wrote
  nothing to stderr. The **new UI was not clicked through**: the Settings
  panels, the Conversation canvas and the Terminal canvas need the owner's
  eyes in a real session. On this host ConPTY opened but produced no output,
  which the canvas reports rather than hides.

---

State as of 7 Oct 2026, commit `56ff91a` on `main`.

## 10 Nov 2026: Tauri retired, GPUI is the app

`crates/tauri-app` moved to `legacy/tauri-app` (not built). `crates/app` opens the new Cauldron shell (`shell.rs`, laid out by `crates/chrome`); `CAULDRON_LEGACY=1` opens the older coding workbench. Windows and macOS workflows build the GPUI app and have not run yet. Plan: `docs/cauldron/UI-PLAN.md`. Revert the "Retire the Tauri shell" commit to bring Tauri back.

**11 Nov 2026 update.**

- **Branches.** `claude/project-thread-gg3ogp` holds the plan, wireframe, docs and CI. The GPUI app itself is being built on Charles's Windows PC by a Remote Control session on `claude/project-thread-sa3a1p` (cut from gg3ogp; it merges gg3ogp in). Merge sa3a1p into gg3ogp only when Charles reviews.
- **Builds.** Every push to `claude/**` that touches `crates/**` rebuilds the `windows-preview` release (now the GPUI `Cauldron.exe`). The last Tauri Windows build is the `windows-tauri` release (commit e3d472a); its workflow runs only when `.github/workflows/windows-tauri.yml` changes, because GitHub cannot dispatch a workflow that is not on main yet. `mac-latest` still holds an older Tauri Mac build. The GPUI macOS build has never run: three manual dispatches were cancelled within 3 seconds with no steps; probable cause is the account's macOS minutes (billed at 10x), not confirmed. Use `[skip ci]` on docs-only commits.
- **Spec and decisions.** `design/cauldron-master-layout.html` (artifact W1yiVkytvdBLVdCNJJ9vt4, v22) is the spec; `crates/chrome` tests are measured from it (`tools/wireframe-golden/extract.js`). Round 22 and 23: the New thread box has 10px outer and 6px inner corners; tabs show one thread's agents only (coordinator pinned, tabs shrink 210 to 72px, then two arrows scroll); first install is the empty app, blurred and dimmed, with a four-step wizard in front (GPUI cannot blur content behind a card, so a pre-blurred picture is used). Onboarding drops Name workspace, Organization and Plan (no hosted account).
- **Core gap.** The wireframe's Needs you per thread, Hibernating, Archived, agent graph, teammates and "% left" quotas have no support in `crates/core` (see `docs/cauldron/UI3-CORE-MAP.md`, `THREAD-STATE.md`). Charles decided these come after UI5; until then the sidebar shows Running, Failed, Done and Unread only and never fakes the rest.
- **Working loop.** The cloud container cannot open a window and cannot download CI artifacts, so visual checks come from the PC session, which commits screenshots under `docs/screenshots/ui<N>/` for the cloud thread to read after a `git fetch`.
- **Milestone state.** UI0 and UI1 done and tested; UI3 (sidebar), UI4 (thread view), UI5 (New thread), UI6 (drawer) next, then first-run, UI2, UI7 to UI9. See `docs/cauldron/UI-PLAN.md`.

## Where things are

- **Repo:** `github.com/chamsco/Workbench`. It was renamed from `chamsco/ohMyHarness`, which was earlier `chamsco/backspace`. The old local clone's remote still says `ohMyHarness`. Pushes work through GitHub's redirect, but the `gh api` proxy rejects the redirect. Run this first:
  `git remote set-url origin https://github.com/chamsco/Workbench`
  It also needs `chamsco/Workbench` added to the session's repo scope.
- **Branch:** work and push on `main`. The owner has asked for a push after each milestone.
- **Commit trailer:** every agent commit ends with its own attribution and a session line — `Co-Authored-By: Claude …` + `Claude-Session: <date>` from a Claude session, `Co-Authored-By: Backspace Agent <agent@backspace.invalid>` + `Agent-Session: <date>` from any other. Attribute the agent that actually wrote the commit. No model IDs appear in commits.
- **Related repo:** `chamsco/AnarchyMessenger`. It was compared with this one and never modified.
- **Not in the repo:** `HARNESSES.md` (the owner's roadmap note) was attached in chat, not committed. Ask for it if needed.

## What it is

The owner calls it "a bring-your-agent space": an orchestrator plus harness. It has two shells over one Rust core.

| Path | What |
|---|---|
| `crates/runner` | `backspace-runner` (MIT). Runs one turn on a CLI (Claude Code, Codex…), Ollama, an OpenAI-compatible API or an A2A agent, and returns a stream of `Event`s. Meant to be shared with Anarchy. |
| `crates/core` | Everything else: chat (`chat.rs`), the Workbench coding harness (`harness.rs`, `fleet.rs`, tickets, worktrees), the memory repo (`memory*.rs`), tracing (`trace.rs`), the MCP server (`mcp.rs`), the board (`board.rs`), CLI discovery (`harnesses.rs`), cloud, apps, the phone link (`companion.rs`), prefs. |
| `crates/tauri-app` | **The main app.** Tauri 2 with vanilla JS in `ui/`. The chat face is React/Vite in `web/`, built to `ui/chat-web/`, and the build output is committed. |
| `crates/app` | GPUI shell. It has only the coding workbench and lags behind Tauri. |
| `crates/cli` | Headless shell: `scan`, `serve`, `cloud`. |
| `.github/workflows/macos.yml` | Builds a universal `.dmg` on macos-14 and publishes the `mac-latest` pre-release. |

The README is current. Read its "Layout", "Run" and "Known limits" sections first.

## Shipped this session

- **Workbench.** Code's "Agents" view was renamed to Workbench.
- **Memory is an Agent Memory Repo.** `<data>/memory` is a git repo of markdown with metadata on each bullet. Each change is one commit.
  - Dreaming (a daily tidy, run by the model) is **off by default**. Undo is a `git revert`.
  - Notes you rejected are kept in `memory-rejected.json`, and they never come back.
- **MCP server** moved out of `board.rs` into `mcp.rs`.
- **The runner crate.** Chat runs on it, which made `chat.rs` about 480 lines shorter.
  - Child CLIs get no parent Claude Code session variables (CLAUDECODE, CLAUDE_CODE_SESSION_ID…). This fixed a real bug where a reply resumed the wrong session.
- **Tracing.** Each reply is a trace, with a span per tool call, saved in `<data>/traces/`.
  - The waterfall is in `web/src/app/Trace.tsx`.
  - Export is OTLP/HTTP JSON, set in Settings → Tracing.
- **Carry on.** A reply cut off by quitting is marked `interrupted`.
  - Claude Code resumes on its own session. Other agents get the transcript plus the partial reply.
  - Progress is saved before and after each tool call.
- **Bring your agent.**
  - A2A agents (`RouteKind::A2a`, `prefs.remote_agents`).
  - Presets for xAI, Meta Muse and OpenAI.
  - A "Your first agent" step in setup.
  - Remote agents start with memory **off**, so your notes don't go to third parties.
- **Mac build (CI).** Pushed but **never seen to pass**.

- **Agents screen, Home memory, voice, Pele (PR #29).**
  - An agent thread has a right panel (`web/src/app/agent-side.tsx`) with Context, Traces and Settings tabs. Context is a treemap from the `chat_context` command (`Chats::context_map`); its token counts are estimates (4 chars a token).
  - Memory moved into Home as folder cards plus recent activity (`ui/dash.js`). The Memory tile is gone; a folder opens as Home › Folder.
  - Voice mode (`web/src/app/voice.tsx`) uses the webview's speech recognition and speechSynthesis. Never tried on a real mic; WebKitGTK has no recognition, so Linux falls back to typing.
  - Pele 1.9.0 renders Mermaid in chat and the agents organigram (`organigram.tsx`). It adds about 9.5 MB of lazy chunks in `ui/chat-web/`.

- **Brain mascot, agent panel v2, Brainwave docs (PR #29, 2026-10-24).**
  - Every agent's face is the owner's Brain Mascot (`orb.tsx`): lobes, folds, pill eyes, smile, cursor look, its own blink. Default colour pink `#ff7f95`.
  - Agent panel: name and brain on top, then Settings (model, instructions, personality, switches), a vertical context map, Traces and Routines. Voice starts from the mic next to Send.
  - The product plan, design system, research, architecture and to-do list are in `docs/brainwave/`. TODO.md is the working list.

## Open, in priority order

1. **Mac build.** Check the first `macOS app` Actions run and fix it until it's green. Likely failures:
   - Tauri CLI feature checks on the `tauri` dependency, which appears twice in `crates/tauri-app/Cargo.toml`;
   - icon generation;
   - `bundle.active` being overridden with `-c`.

   Then have the owner test on their Mac. Things to check:
   - whether CLIs installed under nvm are found when the app is opened from Finder;
   - the see-through window and overlaid title bar (`macOSPrivateApi`);
   - ad-hoc signing on Apple Silicon.
2. **Security: the phone link (`companion.rs`).** It listens on `0.0.0.0` with a long-lived token in the pairing code, over plain HTTP, and chats on it drive agents that run commands. This was flagged as "fix first" in HARNESSES.md. Possible fixes:
   - short-lived pairing plus a separate session token;
   - bind only when pairing is on;
   - consider TLS or Tailscale only.
3. **Workbench workers.** `harness.rs`/`fleet.rs` workers don't use `backspace-runner` yet, and they don't resume after a restart. Moving them onto the runner would give them traces and Carry on.
4. **treg.** It's untested because `treg.to` didn't resolve from the sandbox. Get its `llms.txt` from the owner and check that it accepts OTLP/HTTP JSON, or add an exporter.
5. **A2A gaps.** No `message/stream` streaming, no push notifications, no file parts. Only tested against a local Python agent.
6. **Agents the owner named that can't be connected yet.** OpenAI Dots and xAI Grok Bot are consumer apps with no API. WorkBuddy is **Tencent's**, not Alibaba's, and its open platform is for partners only. Setup says so. Revisit if APIs appear.
7. **Scope.** The owner likes the "orchestrator plus harness" direction. The previous session pushed back: the app now spans Workbench, Chat, Agents, Memory, Apps, Cloud and Phone. The case for bringing an agent here is memory, groups, traces and Carry on across agents, so lead with those. Consider dropping Cloud and ads, and freezing the GPUI shell.
8. **Stats / harness observability.** Plan in `docs/ROADMAP-OBSERVABILITY.md` (home Stats tab, Settings -> Tracing config, readers for every installed harness and device). First review in `docs/HARNESS-REVIEW-2026-10-25.md`.

## Build, test, run

```sh
cargo test                                   # runner + core: 49 lib + agents, bya, e2e, resume, runner http
cargo test -p backspace-runner
(cd crates/tauri-app/web && npm ci && npm run build)   # after editing web/, commit ui/chat-web
cargo run --release -p backspace-tauri       # Linux needs libwebkit2gtk-4.1-dev
cargo run -p backspace-runner --example ask -- claude "hi"
```

- **Sandbox tips.**
  - The sandbox runs out of disk. Delete `target/*/incremental` and old GPUI debug binaries when rustc segfaults or ld bus-errors.
  - The real app was driven under Xvfb with xdotool. WebKit typing lags, so wait before taking screenshots.
  - Kill processes by PID: `pkill -f "claude -p"` kills your own shell.
- **Tests that need no network or keys.**
  - Fake `claude` scripts go through `BACKSPACE_CLI_PATH` (see `crates/core/tests/resume.rs`).
  - Local TCP servers stand in for A2A and OpenAI (see `tests/bya.rs` and `crates/runner/tests/http.rs`).

## Working with the owner

- Be concise.
- Don't flatter.
- Stress-test their ideas and lead with what's wrong.
- They write fast and informally, so take the intent, not the literal words.
- They expect work committed and pushed, not just proposed.

## 2026-11-06 — relay chains capped at two hops
`relay::MAX_HOPS` is 2 (was 6). A tile passing work on appends the original request, verbatim, with who first asked (`Inbound.origin`), so the receiver never works from a summary of a summary. Tests: `the_second_hop_is_the_last`, `a_forwarded_letter_carries_the_first_senders_words`.

### 2026-10-23 — glass frame, Window setting
- Settings → Appearance → Window: Frosted (default; the painting runs behind the whole window at full strength and the sidebar, page and chat are blurred glass on it), See-through (the window is transparent and the desktop shows through; macOS vibrancy, Windows Mica or blur, Linux no blur so the panes are thicker), Solid (the opaque frame, painting only in Code's card).
- Stored as `appearance.window` ("" | frosted | clear | solid), read off `:root[data-window]` in shell.css. Replaces `appearance.translucent`, whose serde default of false made every install solid.
- tauri.windows/linux.conf.json now set `transparent: true` (macOS already did). The page paints itself opaque unless See-through is on. Not run on a real Windows/Linux/macOS window yet.

### 2026-10-23 — chat column on Home only
- The right chat column (Ask) shows only on Home; every other page's card takes the full width, 8px in, rounded. ⌘I only toggles it on Home.
- With no column, the Windows/Linux window buttons sit inside the card's header instead of over its top edge.

### 2026-10-23 — room for the window buttons
- Windows/Linux: wherever the page card would reach the top-right corner (every page but Home with its chat open, and Settings), the card starts 40px down and the min/max/close buttons sit in that strip, which drags the window (`.capstrip`).
- macOS: the traffic lights keep their 64px gap in the sidebar row; with the sidebar closed or in Settings, the card starts 40px down instead of padding its header.
