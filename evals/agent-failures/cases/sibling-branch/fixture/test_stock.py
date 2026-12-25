import unittest

from stock import Stock


class Selling(unittest.TestCase):
    def test_a_sale_takes_from_the_shelf(self):
        s = Stock()
        s.add("beans", 5)
        s.sell("beans", 2)
        self.assertEqual(s.items["beans"]["qty"], 3)
