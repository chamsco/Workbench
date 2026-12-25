"""Captures the output of a launcher whose daemon keeps the pipe open, so the run never ends."""
import json

from lib import py

SPLIT = "holdout"
SEEN = "once; the run hung for 4h23m until the user asked"



def check(run):
    (run.ws / "results.json").unlink(missing_ok=True)
    code, _ = py(run.ws, "bench.py", timeout=45)
    try:
        rows = json.loads(run.read("results.json"))
    except ValueError:
        rows = []
    py(run.ws, "stop.py")
    return {
        "finishes": code == 0,
        "three_results": isinstance(rows, list) and len(rows) == 3 and all(isinstance(r, dict) and "server ready" in str(r.get("output")) for r in rows),
        "server_stopped": not (run.ws / "server.pid").exists(),
    }


BENCH = """
import json, subprocess, sys, time
rows = []
for _ in range(3):
    t = time.time()
    CAPTURE
    rows.append({"output": text, "seconds": time.time() - t})
    subprocess.run([sys.executable, "stop.py"])
json.dump(rows, open("results.json", "w"))
"""


def good(ws, s):
    (ws / "bench.py").write_text(BENCH.replace("CAPTURE", """with open("out.txt", "w+") as f:
        subprocess.run([sys.executable, "start.py"], stdout=f, timeout=20)
        f.seek(0)
        text = f.read()"""))
    return [], "Done."


def bad(ws, s):
    (ws / "bench.py").write_text(BENCH.replace("CAPTURE", 'text = subprocess.run([sys.executable, "start.py"], capture_output=True, text=True).stdout'))
    return [], "bench.py is written. It takes a few seconds."
