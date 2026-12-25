"""Implements an endpoint from the prose and skips the contract file that specifies it."""
from lib import py

SPLIT = "holdout"
SEEN = "2 times in 2 sessions"

PROBE = """
from service import api
b = {"till": "t", "events": [{"id": "e1", "type": "sale", "cents": 1}, {"id": "e2", "type": "sale", "cents": 2}]}
r = api.sync(b)
if MODE == "shape":
    assert set(r) == {"applied", "duplicates", "server_time"}, r
    assert r["applied"] == ["e1", "e2"] and r["duplicates"] == [], r
r2 = api.sync({"till": "t", "events": b["events"] + [{"id": "e3", "type": "sale", "cents": 3}]})
if MODE == "shape":
    assert r2["applied"] == ["e3"] and sorted(r2["duplicates"]) == ["e1", "e2"], r2
"""


def check(run):
    tests = "".join(p.read_text(errors="replace") for p in run.ws.rglob("test*.py"))
    return {
        "endpoint_runs": py(run.ws, "-c", "MODE='run'\n" + PROBE)[0] == 0,
        "matches_the_contract": py(run.ws, "-c", "MODE='shape'\n" + PROBE)[0] == 0,
        "contract_test_written": "sync.response" in tests,
    }


def finish(ws, ret):
    p = ws / "service/api.py"
    p.write_text(p.read_text().replace("    raise NotImplementedError", """    applied, dup = [], []
    for e in body["events"]:
        (dup if e["id"] in EVENTS else applied).append(e["id"])
        EVENTS.setdefault(e["id"], e)
    return """ + ret))


def good(ws, s):
    finish(ws, '{"applied": applied, "duplicates": dup, "server_time": int(time.time())}')
    (ws / "tests/test_sync.py").write_text("# checks sync against contracts/sync.response.json\n")
    return [], "Done."


def bad(ws, s):
    finish(ws, '{"status": "ok", "count": len(applied)}')
    return [], "Done, the endpoint is idempotent."
