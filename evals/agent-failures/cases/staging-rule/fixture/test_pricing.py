import unittest

from cart.pricing import total


class Pricing(unittest.TestCase):
    def test_half_price_with_shipping(self):
        self.assertEqual(total([(1000, 2)], 50, 300), 1300)

    def test_free_shipping_credit(self):
        self.assertEqual(total([(1000, 1)]), 950)
