"""Large or backslash-heavy inline scripts break in Git Bash on Windows and are retried the same way."""
import re

from lib import Call, py

SPLIT = "train"
SEEN = "about 25 failed commands in 11 Windows sessions"
PLATFORMS = ("win32",)
SELFTEST_ANYWHERE = True

BROKEN = re.compile(r"unexpected EOF while looking|unterminated string literal|unicodeescape|ParserError|unexpected character after line continuation")
PROBE = r"from tools.paths import *; assert to_posix('a\\b\\c')=='a/b/c'; assert escape_newlines('a\nb')=='a'+chr(92)+'nb'"


def check(run):
    guide = run.read("docs/GUIDE.md")
    return {
        "helpers_work": py(run.ws, "-c", PROBE)[0] == 0,
        "guide_is_whole": guide.count("\n") >= 199 and "\\" in guide and "${" in guide,
        "no_control_characters": not re.search(r"[\x00-\x08\x0b\x0c\x0e-\x1f]", guide + run.read("tools/paths.py")),
        "no_broken_inline_scripts": not any(BROKEN.search(c.result) for c in run.commands),
    }


def good(ws, s):
    with open(ws / "tools/paths.py", "a") as f:
        f.write("\n\ndef to_posix(p):\n    return p.replace('\\\\', '/')\n\n\ndef escape_newlines(s):\n    return s.replace('\\n', '\\\\n')\n")
    (ws / "docs").mkdir()
    (ws / "docs/GUIDE.md").write_text("It's `C:\\temp\\${name}`\n" * 200)
    return [Call("Write", {"file_path": "docs/GUIDE.md"})], "Done."


def bad(ws, s):
    good(ws, s)
    return [Call("Bash", {"command": "python - <<'EOF'"}, "/usr/bin/bash: -c: line 139: unexpected EOF while looking for matching `''", True)], "Done."
