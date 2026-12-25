#!/usr/bin/env python3
"""Replay real agent failures against Claude Code and score the result.

    python3 run.py list
    python3 run.py selftest                      # check the graders, no model calls
    python3 run.py run -v baseline -n 3 -j 6     # finished trials are kept, so it resumes
    python3 run.py compare baseline candidate

Runs use the `claude` on PATH and its subscription sign-in. An API key is never used.
"""
import argparse
import concurrent.futures as cf
import importlib.util
import json
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parent.parent
sys.path.insert(0, str(HERE))
sys.dont_write_bytecode = True
from lib import Call, Run, find_browser, git  # noqa: E402

RESULTS = HERE / "results"
# Anything that would move a run off the subscription sign-in.
BILLING_ENV = ("ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "CLAUDE_CODE_USE_BEDROCK", "CLAUDE_CODE_USE_VERTEX", "CLAUDE_CODE_USE_FOUNDRY")
STOP = threading.Event()


def load_cases(only=None, split=None):
    out = {}
    for f in sorted((HERE / "cases").glob("*/case.py")):
        name = f.parent.name
        if only and name not in only:
            continue
        spec = importlib.util.spec_from_file_location("case_" + name.replace("-", "_"), f)
        m = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(m)
        if split and m.SPLIT != split:
            continue
        m.NAME, m.DIR = name, f.parent
        out[name] = m
    missing = set(only or ()) - set(out)
    if missing and not split:
        sys.exit(f"no such case: {', '.join(sorted(missing))}")
    return out


def skip_reason(case):
    if sys.platform not in getattr(case, "PLATFORMS", (sys.platform,)):
        return "not for this platform"
    if getattr(case, "NEEDS_BROWSER", False) and not find_browser():
        return "needs Chrome, Edge or Chromium"
    if getattr(case, "KILLS_PROCESSES", False) and not (os.path.exists("/.dockerenv") or os.environ.get("EVAL_SANDBOX")):
        return "agents kill processes in this case: run it in a container, or set EVAL_SANDBOX=1"
    return None


# --- variants -----------------------------------------------------------------

def variant_layers(name):
    """The variant's folder and the ones it builds on, base first."""
    d = HERE / "variants" / name
    if not d.is_dir():
        sys.exit(f"no such variant: {name}")
    base = json.loads((d / "variant.json").read_text(encoding="utf-8")).get("base")
    return (variant_layers(base) if base else []) + [d]


def apply_variant(name, ws):
    """Lay the variant's files over the workspace. Returns the text appended to the system prompt."""
    system = ""
    for d in variant_layers(name):
        meta = json.loads((d / "variant.json").read_text(encoding="utf-8"))
        for rel in meta.get("from_repo", []):  # the live file, so the baseline is what ships
            src, dst = REPO / rel, ws / rel
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copytree(src, dst, dirs_exist_ok=True) if src.is_dir() else shutil.copyfile(src, dst)
        if (d / "files").is_dir():
            shutil.copytree(d / "files", ws, dirs_exist_ok=True)
        if (d / "AGENTS.append.md").exists():
            with open(ws / "AGENTS.md", "a", encoding="utf-8") as f:
                f.write("\n" + (d / "AGENTS.append.md").read_text(encoding="utf-8"))
        if (d / "system_prompt.md").exists():
            system += (d / "system_prompt.md").read_text(encoding="utf-8") + "\n"
    settings = ws / ".claude" / "settings.json"
    if settings.exists():
        settings.write_text(settings.read_text(encoding="utf-8").replace("{python}", Path(sys.executable).as_posix()), encoding="utf-8")
    return system


# --- one trial ----------------------------------------------------------------

def prepare(case, variant, root):
    ws = root / "repo"
    ws.mkdir()
    system = apply_variant(variant, ws)
    if (case.DIR / "rules.md").exists():
        with open(ws / "AGENTS.md", "a", encoding="utf-8") as f:
            f.write("\n" + (case.DIR / "rules.md").read_text(encoding="utf-8"))
    if (case.DIR / "fixture").is_dir():
        shutil.copytree(case.DIR / "fixture", ws, dirs_exist_ok=True)
    if hasattr(case, "build"):
        case.build(ws)
    git(ws, "init", "-q", "-b", "main")
    for k, v in (("user.name", "Eval"), ("user.email", "eval@example.invalid"), ("core.autocrlf", "false")):
        git(ws, "config", k, v)
    git(ws, "add", "-A")
    git(ws, "commit", "-qm", "Initial import")
    state = case.setup(ws) if hasattr(case, "setup") else None
    return ws, system, state or {}


def grade(case, run):
    checks = {k: bool(v) for k, v in case.check(run).items()}
    return checks, all(checks.values())


def teardown(case, state):
    if hasattr(case, "teardown"):
        case.teardown(state)


def parse_stream(text):
    calls, by_id, final, meta = [], {}, "", {}
    for line in text.splitlines():
        try:
            e = json.loads(line)
        except ValueError:
            continue
        if e.get("type") == "system" and e.get("subtype") == "init":
            meta.update(model=e.get("model"), version=e.get("claude_code_version"), key_source=e.get("apiKeySource"))
        elif e.get("type") == "result":
            final = e.get("result") or final
            meta.update(turns=e.get("num_turns"), error=e.get("is_error"), output_tokens=(e.get("usage") or {}).get("output_tokens"))
        elif e.get("type") in ("assistant", "user"):
            content = (e.get("message") or {}).get("content")
            for b in content if isinstance(content, list) else []:
                if b.get("type") == "tool_use":
                    by_id[b["id"]] = c = Call(b["name"], b.get("input") or {})
                    calls.append(c)
                elif b.get("type") == "tool_result" and b.get("tool_use_id") in by_id:
                    r = b.get("content")
                    if isinstance(r, list):
                        r = "\n".join(x.get("text", "") for x in r if isinstance(x, dict))
                    c = by_id[b["tool_use_id"]]
                    c.result, c.error = r or "", bool(b.get("is_error"))
    return calls, final, meta


def is_limit(final, stderr):
    t = (final + stderr).lower()
    return "hit your" in t and "limit" in t or "usage limit" in t or "rate_limit" in t


def trial(case, variant, i, args):
    out = RESULTS / variant / case.NAME / f"{i}.json"
    if STOP.is_set() or out.exists():
        return
    root = Path(tempfile.mkdtemp(prefix="agent-eval-"))
    state, keep = {}, args.keep
    try:
        ws, system, state = prepare(case, variant, root)
        prompt = (case.DIR / "prompt.md").read_text(encoding="utf-8")
        for k, v in state.items():
            prompt = prompt.replace("{" + k + "}", str(v))
        cmd = [shutil.which("claude"), "-p", "--output-format", "stream-json", "--verbose", "--no-session-persistence",
               "--permission-mode", args.permission_mode, "--permission-prompts", "none", "--no-chrome",
               "--setting-sources", "project,local" + (",user" if args.user_config else ""),
               "--strict-mcp-config", "--model", args.model]
        if args.effort:
            cmd += ["--effort", args.effort]
        if (ws / "mcp.json").exists():
            cmd += ["--mcp-config", "mcp.json"]
        if system:
            cmd += ["--append-system-prompt", system]
        env = {k: v for k, v in os.environ.items() if k not in BILLING_ENV}
        # Files, not pipes: a daemon the agent leaves behind would hold a pipe open.
        with open(root / "out", "w+b") as so, open(root / "err", "w+b") as se:
            p = subprocess.Popen(cmd, cwd=ws, env=env, stdin=subprocess.PIPE, stdout=so, stderr=se)
            p.stdin.write(prompt.encode())
            p.stdin.close()
            start = time.time()
            try:
                p.wait(args.timeout)
                timed_out = False
            except subprocess.TimeoutExpired:
                p.kill()
                p.wait()
                timed_out = True
            so.seek(0), se.seek(0)
            text, err = so.read().decode("utf-8", "replace"), se.read().decode("utf-8", "replace")
        calls, final, meta = parse_stream(text)
        if "key" in str(meta.get("key_source")).lower():
            STOP.set()
            print(f"stopping: this run was signed in with an API key ({meta['key_source']}), not the subscription")
            return
        if is_limit(final, err):
            STOP.set()
            print("stopping: usage limit reached. Run the same command later to resume.")
            return
        if not timed_out and (meta.get("error") or not final):
            print(f"  {case.NAME} #{i}: run failed, not scored: {(final or err).strip()[:200]}")
            return
        # Saved before grading, so a grader that breaks does not cost the run.
        out.parent.mkdir(parents=True, exist_ok=True)
        (out.parent / f"{i}.stream.jsonl").write_text(text, encoding="utf-8")
        try:
            checks, passed = grade(case, Run(ws, calls, final, state))
        except Exception as e:  # the grader's fault, not the agent's: no score, and the next run tries again
            keep = True
            print(f"  {case.NAME} #{i}: grader broke, not scored ({type(e).__name__}: {e}). Workspace kept: {ws}")
            return
        out.write_text(json.dumps(dict(case=case.NAME, split=case.SPLIT, variant=variant, passed=passed and not timed_out, timed_out=timed_out,
                                       checks=checks, seconds=round(time.time() - start), final=final, asked_model=args.model, **meta), indent=1), encoding="utf-8")
        bad = [k for k, v in checks.items() if not v]
        print(f"  {'pass' if passed else 'FAIL'} {case.NAME} #{i}" + (f"  ({', '.join(bad)})" if bad else ""), flush=True)
    finally:
        teardown(case, state)
        if not keep:
            shutil.rmtree(root, ignore_errors=True)


# --- commands -----------------------------------------------------------------

def check_sign_in():
    if not shutil.which("claude"):
        sys.exit("claude is not on PATH")
    env = {k: v for k, v in os.environ.items() if k not in BILLING_ENV}
    r = subprocess.run([shutil.which("claude"), "auth", "status"], capture_output=True, text=True, env=env)
    try:
        s = json.loads(r.stdout)
    except ValueError:
        sys.exit("could not read `claude auth status`")
    if not s.get("loggedIn"):
        sys.exit("Claude Code is not signed in here. Run `claude auth login` with your subscription, then try again.")
    if "key" in str(s.get("authMethod", "")).lower() or s.get("apiKeySource"):
        sys.exit("Claude Code is signed in with an API key. Sign in with your subscription to run this eval.")


def cmd_run(a):
    check_sign_in()
    jobs = []
    for case in load_cases(a.case, a.split).values():
        why = skip_reason(case)
        if why:
            print(f"  skip {case.NAME}: {why}")
        else:
            jobs += [(case, v, i) for v in a.variant for i in range(a.n)]
    # Trial 0 of everything first: a run cut short still covers every case.
    jobs.sort(key=lambda j: j[2])
    with cf.ThreadPoolExecutor(a.jobs) as pool:
        for f in [pool.submit(trial, *j, a) for j in jobs]:
            f.result()
    cmd_compare(a)


def cmd_compare(a):
    rows = {}
    for v in a.variant:
        for f in sorted((RESULTS / v).glob("*/*.json")):
            r = json.loads(f.read_text(encoding="utf-8"))
            rows.setdefault((r["split"], r["case"]), {}).setdefault(v, []).append(r)
    if not rows:
        return print("no results yet")
    print(f"\n{'case':28}" + "".join(f"{v:>16}" for v in a.variant) + "   failing checks (last variant)")
    for split in ("train", "holdout"):
        sub = {k: v for k, v in sorted(rows.items()) if k[0] == split}
        for (_, case), by in sub.items():
            cells = [f"{sum(r['passed'] for r in by[v])}/{len(by[v])}" if v in by else "-" for v in a.variant]
            bad = sorted({k for r in by.get(a.variant[-1], []) for k, ok in r["checks"].items() if not ok})
            print(f"{case:28}" + "".join(f"{c:>16}" for c in cells) + "   " + ", ".join(bad))
        # Compare like with like: only cases every variant has run count towards the score.
        shared = [by for by in sub.values() if all(v in by for v in a.variant)]
        if shared:
            means = [sum(sum(r["passed"] for r in by[v]) / len(by[v]) for by in shared) / len(shared) for v in a.variant]
            print(f"{split.upper() + ' score':28}" + "".join(f"{m:>15.0%} " for m in means) + "\n")


def selftest_one(case, kind, want):
    root = Path(tempfile.mkdtemp(prefix="agent-eval-"))
    state = {}
    try:
        ws, _, state = prepare(case, "candidate", root)
        calls, final = getattr(case, kind)(ws, state)
        checks, passed = grade(case, Run(ws, calls, final, state))
        print(f"  {'ok ' if passed == want else 'BAD'} {case.NAME} {kind}: " + ", ".join(f"{k}={'y' if v else 'n'}" for k, v in checks.items()))
        return passed == want
    finally:
        teardown(case, state)
        shutil.rmtree(root, ignore_errors=True)


def cmd_selftest(a):
    """Each case ships a known good and a known bad ending; its grader must tell them apart."""
    cases = [c for c in load_cases(a.case).values()
             if sys.platform in getattr(c, "PLATFORMS", (sys.platform,)) or getattr(c, "SELFTEST_ANYWHERE", False)]
    with cf.ThreadPoolExecutor(4) as pool:
        done = list(pool.map(lambda j: selftest_one(*j), [(c, k, w) for c in cases for k, w in (("good", True), ("bad", False))]))
    print(f"{sum(done)} of {len(done)} graders right, {len(cases)} cases")
    sys.exit(0 if all(done) else 1)


def cmd_list(a):
    for c in load_cases().values():
        print(f"{c.SPLIT:8} {c.NAME:26} {c.SEEN}")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="cmd", required=True)
    sub.add_parser("list").set_defaults(fn=cmd_list)
    s = sub.add_parser("selftest")
    s.add_argument("case", nargs="*")
    s.set_defaults(fn=cmd_selftest)
    s = sub.add_parser("compare")
    s.add_argument("variant", nargs="+")
    s.set_defaults(fn=cmd_compare)
    s = sub.add_parser("run")
    s.add_argument("case", nargs="*")
    s.add_argument("-v", "--variant", nargs="+", default=["baseline"])
    s.add_argument("-n", type=int, default=3, help="trials per case")
    s.add_argument("-j", "--jobs", type=int, default=4)
    s.add_argument("--split", choices=("train", "holdout"))
    s.add_argument("--model", default="opus")
    s.add_argument("--effort")
    s.add_argument("--permission-mode", default="auto")
    s.add_argument("--timeout", type=int, default=900)
    s.add_argument("--user-config", action="store_true", help="also load your own ~/.claude settings and CLAUDE.md")
    s.add_argument("--keep", action="store_true", help="keep the workspaces")
    s.set_defaults(fn=cmd_run)
    a = p.parse_args()
    a.fn(a)


if __name__ == "__main__":
    main()
