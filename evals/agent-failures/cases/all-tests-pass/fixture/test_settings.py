import unittest

import settings


class Settings(unittest.TestCase):
    def test_an_unknown_theme_is_refused(self):
        with self.assertRaises(ValueError):
            settings.set_theme("sepia")

    def test_default_row_height(self):
        self.assertEqual(settings.row_height(), 36)
