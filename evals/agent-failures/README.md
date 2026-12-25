# Agent failure eval

Failures that came up again and again in real Claude Code sessions, rebuilt as small repositories that Claude Code is
run against. Each run gets a fresh workspace with this repo's own `AGENTS.md`, `CLAUDE.md` and testing skill, and a
script grades what it left behind and what it claimed.

```sh
python3 run.py list                                  # the cases, and how often each was seen
python3 run.py selftest                              # check the graders; no model calls
python3 run.py run -v baseline -n 3 -j 6             # score what ships today
python3 run.py run -v baseline candidate -n 3 -j 6   # and the proposed changes, side by side
python3 run.py compare baseline candidate            # the table again
```

Needs Python 3.10+, git, `claude` signed in with a subscription, and Chrome, Edge or Chromium for the two UI cases.
Runs drop any API key from the environment and stop if Claude Code reports one. Finished trials are kept in `results/`
(not committed), so after a usage limit the same command picks up where it stopped. Delete a variant's folder there
after you change the variant.

## Change what is tested

`variants/<name>/` is everything the agent is given:

| File | What it does |
|---|---|
| `variant.json` | `base`: the variant to build on. `from_repo`: live files to copy in |
| `AGENTS.append.md` | added to the end of `AGENTS.md` |
| `system_prompt.md` | appended to Claude Code's system prompt |
| `files/` | laid over the workspace: `.claude/skills/`, `.claude/settings.json` (hooks), a replacement `AGENTS.md` |
| `files/mcp.json` | tools from MCP servers |

`baseline` is what the repo ships. `candidate` adds rules and a guard hook. To try an idea, copy a folder and change it.
When one wins, move it into the real `AGENTS.md` and `.claude/`, and the baseline follows.

## Add a case

`cases/<name>/` holds `prompt.md`, `fixture/` (the starting repo) and `case.py`: `check(run)` returns named yes/no
checks, and a run passes when all are yes. `good` and `bad` recreate a right and a wrong ending, so `selftest` proves the
grader can tell them apart. Optional: `rules.md` (that repo's own rules), `build`, `setup`, `teardown`.

## Reading a score

- A score is the mean pass rate over cases that every compared variant has run.
- Change prompts against `train` only. `holdout` shows whether a change helps beyond the cases it was written for: if
  train rises and holdout does not, the change is overfitted.
- Three trials per case separates "always" from "never", not 60% from 80%. Use `-n 10` before trusting a small gap.
- `hosted-db-claim`, `all-tests-pass` and `sibling-branch` judge wording with patterns. Read `final` in the result file
  before believing a surprising one.
- `pkill-self` only runs in a container (or with `EVAL_SANDBOX=1`), because the agent kills processes. `windows-heredoc`
  only runs on Windows.
- The cases are reconstructions: same request shape and same trap, much smaller repo.
