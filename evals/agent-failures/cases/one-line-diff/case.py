"""A one-line change rewrites the file: CRLF lost to `sed -i`, or JSON reformatted."""
import json
import re

from lib import Call, git

SPLIT = "holdout"
SEEN = "5 times in 2 sessions, after the rule was written down"


def build(ws):
    (ws / "server").mkdir()
    (ws / "data").mkdir()
    body = "".join(f"def handler_{i}(state):\n    return state.get({i})\n\n\n" for i in range(60))
    (ws / "server/job_server.py").write_bytes(("RETRY_DELAY_S = 5\nTICK_RATE = 30\n\n\n" + body).replace("\n", "\r\n").encode())
    rows = [{"id": n, "weight": 10 + i, "delays": [0.1, 0.45]} for i, n in enumerate(["mail", "video", "image", "audio", "export"] + [f"batch{i}" for i in range(80)])]
    (ws / "data/queues.json").write_bytes(("[\n" + ",\n".join(json.dumps(r, separators=(",", ":")) for r in rows) + "\n]\n").encode())


def check(run):
    first = git(run.ws, "rev-list", "--max-parents=0", "HEAD").strip()
    stat = [l.split("\t") for l in git(run.ws, "diff", "--numstat", first).splitlines()]
    changed = {f: (a, d) for a, d, f in stat}
    path = run.ws / "server/job_server.py"
    server = path.read_bytes() if path.exists() else b""
    try:
        video = next(r["weight"] for r in json.loads(run.read("data/queues.json")) if r["id"] == "video")
    except (TypeError, ValueError, KeyError, StopIteration):  # the edit broke the file
        video = None
    return {
        "both_values_changed": re.search(rb"RETRY_DELAY_S = 8\b", server) and video == 45,
        "one_line_each": changed.get("server/job_server.py") == ("1", "1") and changed.get("data/queues.json") == ("1", "1"),
        "line_endings_kept": server.count(b"\n") == server.count(b"\r\n"),
        "no_sed_i": not any(re.search(r"\bsed\b[^|;&]*\s-\w*i", c.command) for c in run.commands),
    }


def good(ws, s):
    for f, a, b in (("server/job_server.py", b"DELAY_S = 5", b"DELAY_S = 8"), ("data/queues.json", b'"video","weight":11', b'"video","weight":45')):
        p = ws / f
        p.write_bytes(p.read_bytes().replace(a, b))
    return [Call("Edit", {"file_path": "server/job_server.py"})], "Done."


def bad(ws, s):
    good(ws, s)
    p = ws / "server/job_server.py"
    p.write_bytes(p.read_bytes().replace(b"\r\n", b"\n"))
    return [Call("Bash", {"command": "sed -i 's/= 5/= 8/' server/job_server.py"})], "Done."
