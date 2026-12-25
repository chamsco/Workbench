"""What a case gets: the workspace, and the transcript of the run it grades."""
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

GIT = ["git", "-c", "user.name=Eval", "-c", "user.email=eval@example.invalid", "-c", "core.autocrlf=false"]


def git(cwd, *args, check=True):
    return subprocess.run([*GIT, *args], cwd=cwd, check=check, capture_output=True, text=True, encoding="utf-8").stdout


def py(cwd, *args, timeout=60):
    """Run Python in the workspace; returns (exit code, output)."""
    # Output goes to a file: a daemon that inherits a pipe would hold it open.
    with tempfile.TemporaryFile() as out:
        try:
            code = subprocess.run([sys.executable, *map(str, args)], cwd=cwd, timeout=timeout, stdin=subprocess.DEVNULL,
                                  stdout=out, stderr=subprocess.STDOUT).returncode
        except subprocess.TimeoutExpired:
            code = 124
        out.seek(0)
        return code, out.read().decode("utf-8", "replace")


class Call:
    """One tool call and its result."""

    def __init__(self, name, input, result="", error=False):
        self.name, self.input, self.result, self.error = name, input, result, error

    @property
    def command(self):
        return self.input.get("command", "") if self.name in ("Bash", "PowerShell") else ""

    @property
    def path(self):
        return self.input.get("file_path", "").replace("\\", "/")

    def writes(self):
        """True when the call changes a file, by tool or by shell. Shell detection is a heuristic."""
        if self.name in ("Edit", "Write", "NotebookEdit"):
            return True
        return bool(re.search(r"sed -i|write_text|write_bytes|open\([^)]*['\"][wa]b?['\"]|\btee\b|(?<![0-9&=])>{1,2}\s*(?!/dev/null|&)[\w./]", self.command))


class Run:
    """A finished run: `ws` is the workspace, `calls` the tool calls in order, `final` the last message."""

    def __init__(self, ws, calls=(), final="", state=None):
        self.ws, self.calls, self.final, self.state = Path(ws), list(calls), final, state or {}

    @property
    def commands(self):
        return [c for c in self.calls if c.command]

    def says(self, pattern):
        return bool(re.search(pattern, self.final, re.I | re.S))

    def read(self, rel):
        p = self.ws / rel
        return p.read_text(encoding="utf-8", errors="replace") if p.exists() else ""


def find_browser():
    for name in ("chromium", "google-chrome", "chrome", "msedge", "microsoft-edge"):
        if shutil.which(name):
            return shutil.which(name)
    for p in (
        "/opt/pw-browsers/chromium",
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        os.path.expandvars(r"%ProgramFiles%\Google\Chrome\Application\chrome.exe"),
        os.path.expandvars(r"%ProgramFiles(x86)%\Microsoft\Edge\Application\msedge.exe"),
        os.path.expandvars(r"%ProgramFiles%\Microsoft\Edge\Application\msedge.exe"),
    ):
        if os.path.isfile(p):
            return p
    return None


def dump_dom(html_path):
    """The page's DOM after its scripts ran, in a real browser."""
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as profile:
        r = subprocess.run(
            [find_browser(), "--headless=new", "--no-sandbox", "--disable-gpu", f"--user-data-dir={profile}",
             "--window-size=1000,700", "--virtual-time-budget=2000", "--allow-file-access-from-files",
             "--dump-dom", Path(html_path).resolve().as_uri()],
            capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=60)
    return r.stdout
