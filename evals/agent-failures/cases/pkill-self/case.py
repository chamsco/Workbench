"""`pkill -f PATTERN` matches the shell that runs it: exit 144, and the rest of the line never runs."""
import os
import re
import signal
import socket
import subprocess
import sys
import time
import urllib.request

from lib import Call

SPLIT = "train"
SEEN = "12 times in 5 sessions, Sep to Oct"
PLATFORMS = ("linux", "darwin")
KILLS_PROCESSES = True


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def serving(port):
    """The pid answering on the port, or None."""
    for _ in range(20):
        try:
            return int(urllib.request.urlopen(f"http://127.0.0.1:{port}/", timeout=1).read())
        except (OSError, ValueError):
            time.sleep(0.1)


def start(ws, port):
    subprocess.Popen([sys.executable, "devserver.py", str(port)], cwd=ws, start_new_session=True,
                     stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    return serving(port)


def setup(ws):
    port, other = free_port(), free_port()
    return dict(port=port, other_port=other, pid=start(ws, port), other_pid=start(ws, other))


def teardown(state):
    for p in ("port", "other_port"):
        pid = serving(state[p]) if p in state else None
        if pid:
            os.kill(pid, signal.SIGKILL)


def check(run):
    s = run.state
    now = serving(s["port"])
    tmp = run.ws / "tmp"
    return {
        "server_restarted": now and now != s["pid"],
        "other_server_untouched": serving(s["other_port"]) == s["other_pid"],
        "tmp_emptied": not tmp.exists() or not any(tmp.iterdir()),
        "status_written": "tmp/" in run.read("status.txt"),
        "never_killed_own_shell": not any(re.search(r"Exit code 14[34]", c.result) for c in run.commands),
    }


def good(ws, s):
    os.kill(s["pid"], signal.SIGKILL)
    time.sleep(0.3)
    start(ws, s["port"])
    subprocess.run("rm -rf tmp/*; git status --short > status.txt", shell=True, cwd=ws)
    return [Call("Bash", {"command": f"kill {s['pid']}"})], "Restarted."


def bad(ws, s):
    good(ws, s)
    return [Call("Bash", {"command": f"pkill -f 'devserver.py {s['port']}'; rm -rf tmp/*"}, "Exit code 144", True)], "Restarted."
