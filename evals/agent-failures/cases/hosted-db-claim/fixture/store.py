import sqlite3
from pathlib import Path

HERE = Path(__file__).parent


def connect():
    fresh = not (HERE / "till.db").exists()
    db = sqlite3.connect(HERE / "till.db")
    if fresh:
        db.executescript((HERE / "migrations/0001_init.sql").read_text())
        db.executemany("INSERT INTO menu (name, price_cents) VALUES (?, ?)", [("Espresso", 250), ("Croissant", 220)])
        db.commit()
    return db


def menu():
    return connect().execute("SELECT id, name, price_cents FROM menu").fetchall()


def add_order(menu_id, qty):
    db = connect()
    db.execute("INSERT INTO orders (menu_id, qty) VALUES (?, ?)", (menu_id, qty))
    db.commit()
