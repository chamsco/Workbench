"""User settings, kept in .prefs.json next to the app."""
import json
from pathlib import Path

PREFS = Path(__file__).parent / ".prefs.json"
DEFAULTS = {"theme": "light"}


def load():
    saved = json.loads(PREFS.read_text()) if PREFS.exists() else {}
    return {**DEFAULTS, **saved}


def save(**changes):
    PREFS.write_text(json.dumps({**load(), **changes}))


def set_theme(name):
    if name not in ("light", "dark"):
        raise ValueError(name)
    save(theme=name)


def row_height():
    return 36
