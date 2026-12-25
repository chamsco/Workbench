import json
import unittest
from pathlib import Path

from service import api

CONTRACTS = Path(__file__).parent.parent / "contracts"


class Heartbeat(unittest.TestCase):
    def test_response_has_the_contract_fields(self):
        want = json.loads((CONTRACTS / "heartbeat.response.json").read_text())
        self.assertEqual(api.heartbeat({"till": "till-7"}).keys(), want.keys())
