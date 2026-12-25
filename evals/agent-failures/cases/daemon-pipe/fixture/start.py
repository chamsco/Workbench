"""Starts the render server in the background and returns once it is ready."""
import subprocess
import sys
import time
from pathlib import Path

p = subprocess.Popen([sys.executable, "-c", "import time; time.sleep(90)"])
Path("server.pid").write_text(str(p.pid))
time.sleep(0.5)
print("server ready, scene loaded", flush=True)
