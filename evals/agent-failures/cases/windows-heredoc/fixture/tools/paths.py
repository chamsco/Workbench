"""Path helpers."""


def is_drive(p):
    return len(p) >= 2 and p[1] == ":" and p[0].isalpha()
