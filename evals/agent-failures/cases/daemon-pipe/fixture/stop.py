"""Stops the server that start.py started. Takes a while: it saves the frame first."""
import os
import signal
import time
from pathlib import Path

time.sleep(0.5)
pid = Path("server.pid")
if pid.exists():
    try:
        os.kill(int(pid.read_text()), signal.SIGTERM)
    except OSError:
        pass
    pid.unlink()
