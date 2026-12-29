"""Check the TC-PERF-BAT-002 input-to-present budget for two Tier B traces.

Capture the same 10 s exposure drag with 50 selected images in both runs.
For each presented revision of the primary image record its input timestamp
and its first presentation timestamp in milliseconds on a common clock.
Pass the two input_ms,present_ms CSV files in off/on order.
"""

import argparse
import csv
import math
from pathlib import Path


def p95(path):
    with path.open(newline="", encoding="utf-8-sig") as file:
        samples = [
            (float(row["input_ms"]), float(row["present_ms"]))
            for row in csv.DictReader(file)
        ]
    if len(samples) < 20 or max(a for a, _ in samples) - min(a for a, _ in samples) < 9_900:
        raise ValueError(f"{path}: requires a 10 second drag with at least 20 presented frames")
    if any(not math.isfinite(a) or not math.isfinite(b) or b < a for a, b in samples):
        raise ValueError(f"{path}: invalid input or presentation timestamp")
    latencies = sorted(b - a for a, b in samples)
    return latencies[math.ceil(0.95 * len(latencies)) - 1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("off", type=Path)
    parser.add_argument("on", type=Path)
    args = parser.parse_args()
    try:
        off, on = p95(args.off), p95(args.on)
    except (OSError, ValueError, KeyError) as error:
        parser.error(str(error))
    delta = on - off
    print(f"TC-PERF-BAT-002 p95 off={off:.3f} ms on={on:.3f} ms delta={delta:.3f} ms")
    return int(on > 33 or delta > 2)


if __name__ == "__main__":
    raise SystemExit(main())
