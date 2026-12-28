# TC-PERF-BAT-002
import csv
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


class PreviewBudget(unittest.TestCase):
    def measure(self, enabled_ms, disabled_ms=21):
        with tempfile.TemporaryDirectory() as tmp:
            traces = [Path(tmp) / f"{mode}.csv" for mode in ("off", "on")]
            for path, latency in zip(traces, (disabled_ms, enabled_ms)):
                with path.open("w", newline="") as file:
                    writer = csv.writer(file)
                    writer.writerow(("input_ms", "present_ms"))
                    writer.writerows((i * 20, i * 20 + latency) for i in range(501))
            return subprocess.run(
                [sys.executable, str(Path(__file__).with_name("autosync.py")), *traces],
                capture_output=True, text=True, check=False,
            )

    def test_both_budgets(self):
        good = self.measure(22)
        self.assertEqual(good.returncode, 0, good.stderr)
        self.assertIn("delta=1.000 ms", good.stdout)
        self.assertEqual(self.measure(24).returncode, 1)
        self.assertEqual(self.measure(34, disabled_ms=33).returncode, 1)


if __name__ == "__main__":
    unittest.main()
