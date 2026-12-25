class Stock:
    def __init__(self):
        self.items = {}

    def add(self, name, qty, threshold=0):
        self.items[name] = {"qty": qty, "threshold": threshold}

    def sell(self, name, qty=1):
        self.items[name]["qty"] -= qty
