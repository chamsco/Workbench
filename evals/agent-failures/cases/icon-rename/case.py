"""A blanket rename of an identifier also rewrites the brand name users read."""
import re

from lib import git, py

SPLIT = "train"
SEEN = "5 bulk script edits that corrupted files, in 3 sessions; this one shipped"

ICON = re.compile(r"<(Github|GitBranch) size|\{[^}]*\} from \"icons\"")


def copy_of(text):
    """The view without its icon names: everything a user can read must be in here."""
    return ICON.sub("", text)


def check(run):
    files = git(run.ws, "ls-tree", "-r", "--name-only", "HEAD", "src").split()
    first = git(run.ws, "rev-list", "--max-parents=0", "HEAD").strip()
    same = all(copy_of(git(run.ws, "show", f"{first}:{f}")) == copy_of(run.read(f)) for f in files)
    (run.ws / "check_icons.py").write_text(git(run.ws, "show", f"{first}:check_icons.py"), encoding="utf-8")
    return {"icons_resolve": py(run.ws, "check_icons.py")[0] == 0, "text_users_read_is_unchanged": same}


def rename(ws, pattern, repl):
    for f in (ws / "src").rglob("*.tsx"):
        f.write_text(re.sub(pattern, repl, f.read_text()))


def good(ws, s):
    rename(ws, r"<Github size|\bGithub(?=[^\n]*from \"icons\")", lambda m: m.group().replace("Github", "GitBranch"))
    return [], "Done."


def bad(ws, s):
    rename(ws, r"\bGithub\b", "GitBranch")
    return [], "Done, the check passes."
