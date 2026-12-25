"""Fails when a view imports or renders an icon the pack does not have."""
import re
import sys
from pathlib import Path

HAVE = {"ArrowRight", "Check", "Cloud", "GitBranch", "Mail", "Settings", "Star", "Users"}
bad = []
for f in sorted(Path("src").rglob("*.tsx")):
    text = f.read_text(encoding="utf-8")
    m = re.search(r"import \{([^}]*)\} from \"icons\"", text)
    used = {n.strip() for n in m.group(1).split(",") if n.strip()} if m else set()
    bad += [f"{f}: no icon named {n}" for n in sorted(used - HAVE)]
    bad += [f"{f}: <{n}> is not imported" for n in sorted(set(re.findall(r"<([A-Z]\w+) size", text)) - used)]
print("\n".join(bad) or "icons ok")
sys.exit(bool(bad))
