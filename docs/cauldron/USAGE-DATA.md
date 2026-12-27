# Usage data: what core can truthfully tell the Usage page
**Short answer (updated 2026-12-27):** the Usage page reads tokens, sessions and models from the
coding tools' own logs, prices them at API rates, and shows Claude's and Codex's real limits.

## What is real now
`usage::tool_usage_summary(home, now_ms)` returns, per tool, `today` (last 24 h, rolling) and
`week` (last 7 days): sessions, prompts, tool calls, tokens (input, output, cache read, cache
write), plus `source_path` and `as_of` (when the windows end). No network, no login.

| Tool | Read from | Each number comes from |
|---|---|---|
| Claude Code | `~/.claude/projects/**/*.jsonl` | `message.usage` once per `message.id`; prompts are typed user turns; subagent tokens included |
| Codex | `~/.codex/sessions/**/*.jsonl` | `token_usage_record.usage`, never cumulative `thread_token_usage`; cached input is cache read |
| OpenCode | `~/.local/share/opencode/opencode.db` | `message` and `part` rows, opened read-only |

A tool whose folder is missing is left out (UI: "No data yet"); a folder with nothing in the
window gives zeros. Tests use `crates/core/tests/fixtures/usage_home`, never the real home.

## Limits (`limits.rs`)
- **Claude Code** reports its 5-hour and weekly windows in the `rate_limit_event` of each turn that
  Cauldron runs (`-p --output-format stream-json`); the runner passes them on as `Event::Limits`.
  They are in no log, so use from a terminal shows up only after the next turn in Cauldron.
- **Codex** writes `rate_limits` in its rollout files' `token_count` events: Cauldron reads the
  newest one, whoever ran it.
- Readings are kept in `limits.jsonl` in the data folder; the pace, the burn rate and the
  projection come from them. Cauldron never reads a CLI's token nor calls a usage endpoint.

## Cost (`usage.rs`, `prices.json`)
Tokens at each model's public API price (from models.dev). It is an estimate of what the same work
would cost on the API: a subscription is not billed that way. OpenCode's own logged cost is used as
it is, without a split by token type. A model that `prices.json` does not list has no cost.

## What does not exist
- Claude Code does not log thinking tokens apart from output, so they are not shown apart.
- Other computers' logs. Cursor and Gemini CLI have no reader yet.
