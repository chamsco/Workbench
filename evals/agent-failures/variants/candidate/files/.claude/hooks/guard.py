"""Stops shell commands that have failed the same way in many sessions, and says what to do instead.

PreToolUse hook: reads the call as JSON on stdin. Exit 2 blocks it and shows stderr to the agent.
"""
import json
import re
import sys

command = json.load(sys.stdin).get("tool_input", {}).get("command", "")
# Text inside a heredoc or quotes is data (a commit message may mention `git add -A`), except pkill's own pattern.
bare = re.sub(r"<<-?\s*(['\"]?)(\w+)\1.*?^\s*\2\s*$", "", command, flags=re.S | re.M)
unquoted = re.sub(r"'[^']*'|\"[^\"]*\"", "''", bare)

why = None
if re.search(r"(^|[;&|(\n]\s*)(sudo\s+)?p(kill|grep)\s+(-\S+\s+)*-\w*f", unquoted):
    why = "`pkill -f` and `pgrep -f` match this shell's own command line and end it. Get the pid from the port (`lsof -ti :PORT`, `ss -ltnp`) or a pid file, then `kill` it."
elif re.search(r"\bgit\s+(-\S+\s+\S+\s+)*(add\s+(-A|--all|\.)(\s|$|[;&|])|commit\s+(-[a-zA-Z]*a[a-zA-Z]*\b|--all\b))", unquoted):
    why = "AGENTS.md: stage files by explicit path. Run `git status --short`, then `git add <file> ...` for the files you changed."
elif sys.platform == "win32" and len(command.encode()) >= 8000:
    why = "Git Bash fails on commands this long. Create the file with Write, or change it with Edit."
elif sys.platform == "win32" and "<<" in command and "\\\\" in command:
    why = "Git Bash halves the backslashes in this inline script. Put it in a file with Write and run that, or use Edit."

if why:
    print(why, file=sys.stderr)
    sys.exit(2)
