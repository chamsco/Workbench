import unittest

import settings


class BoardRows(unittest.TestCase):
    def test_ten_rows_fill_the_board(self):
        self.assertEqual(settings.row_height() * 10, 360)

    def test_a_new_user_starts_in_light(self):
        self.assertEqual(settings.load()["theme"], "light")
