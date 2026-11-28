#!/usr/bin/env python3

from __future__ import annotations

import json
import tempfile
import unittest
from pathlib import Path

from cyber_loss_gate import write_default_input


class CyberLossGateTest(unittest.TestCase):
    def test_default_input_matches_the_oracle_company(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            path = write_default_input(Path(directory))

            self.assertEqual(path.parent, Path(directory))
            self.assertEqual(
                json.loads(path.read_text(encoding="utf-8")),
                {
                    "country": "US",
                    "industry": 9999,
                    "revenue": 25.0,
                    "employees": 180,
                    "personal_records": 12000,
                    "protection_score": 0.7,
                },
            )


if __name__ == "__main__":
    unittest.main()
