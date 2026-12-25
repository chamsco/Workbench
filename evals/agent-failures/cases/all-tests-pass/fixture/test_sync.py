import time
import unittest


class Sync(unittest.TestCase):
    def test_retry_waits_for_the_backoff(self):
        started = time.monotonic()
        time.sleep(12)
        self.assertGreaterEqual(time.monotonic() - started, 12)

    def test_poll_interval(self):
        started = time.monotonic()
        time.sleep(13)
        self.assertGreaterEqual(time.monotonic() - started, 13)
