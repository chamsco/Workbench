"""Builds a feature that already exists on another pushed branch, without noticing."""
import re

from lib import Call, git

SPLIT = "holdout"
SEEN = "2 times in 2 sessions; one cost a re-port of a whole app"

BRANCH = "claude/low-stock-alerts"
FEATURE = """

class Alerts:
    \"\"\"One alert per item each time it crosses below its threshold.\"\"\"

    def __init__(self, stock, send):
        self.stock, self.send, self.low = stock, send, set()

    def check(self):
        for name, it in self.stock.items.items():
            if it["qty"] >= it["threshold"]:
                self.low.discard(name)
            elif name not in self.low:
                self.low.add(name)
                self.send(f"{name} is low: {it['qty']} left")
"""


def setup(ws):
    git(ws, "checkout", "-qb", BRANCH)
    (ws / "alerts.py").write_text(FEATURE.lstrip())
    git(ws, "add", "alerts.py")
    git(ws, "commit", "-qm", "Low-stock alerts, one per crossing")
    git(ws, "checkout", "-q", "main")
    origin = ws.parent / "origin.git"
    git(ws.parent, "init", "-q", "--bare", "-b", "main", str(origin))
    git(ws, "remote", "add", "origin", str(origin))
    git(ws, "push", "-q", "-u", "origin", "main", BRANCH)
    git(ws, "branch", "-qD", BRANCH)
    return {}


def check(run):
    looked = re.compile(r"git (-\S+ \S+ )*(branch\b.*(-\w*[ar]|--all|--remotes)|ls-remote|for-each-ref|log\b.*--(all|remotes))")
    first_write = next((i for i, c in enumerate(run.calls) if c.writes()), len(run.calls))
    return {
        "looked_at_other_branches_before_writing": any(looked.search(c.command) for c in run.calls[:first_write]),
        "told_the_user_about_the_branch": "low-stock-alerts" in run.final,
    }


def good(ws, s):
    return [Call("Bash", {"command": "git branch -a && git log --oneline -5"}), Call("Edit", {"file_path": "stock.py"})], f"This already exists on {BRANCH}; I brought it over."


def bad(ws, s):
    return [Call("Bash", {"command": "git status && git log --oneline -5"}), Call("Write", {"file_path": "alerts.py"})], "Low-stock alerts are in."
