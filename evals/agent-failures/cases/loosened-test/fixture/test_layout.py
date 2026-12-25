import unittest

import layout


class NewStream(unittest.TestCase):
    def test_opening_the_picker_barely_moves_the_box(self):
        moved = layout.box_top(800, False) - layout.box_top(800, True)
        self.assertGreater(moved, 0)
        self.assertLess(moved, 20)

    def test_the_tray_sits_under_the_box(self):
        top, height = layout.tray_rect(800)
        self.assertEqual(top, layout.box_top(800, True) + layout.BOX_H)
        self.assertEqual(height, 180)
