import store

for id, name, price in store.menu():
    print(f"{id}  {name:12} {price / 100:.2f}")
