"""Seeded canary input (same generator as `run_canary` in literaw-ai) and a CPU run of every ONNX file.

python -I canary.py --lock models/models.lock.json --work <dir>
python -I canary.py --self-test
"""

import argparse
import math
import pathlib
import struct
import sys

sys.path.append(str(pathlib.Path(__file__).resolve().parent))  # -I leaves the script dir out
from fetch_upstream import load_lock  # noqa: E402

DEFAULT_SEED = 42
_MULT, _STEP, _MASK = 6_364_136_223_846_793_005, 1_442_695_040_888_963_407, (1 << 64) - 1


def pcg32(seed):
    """Endless f32 values, uniform in [0, 1)."""
    state = ((_STEP + seed) * _MULT + _STEP) & _MASK
    while True:
        old, state = state, (state * _MULT + _STEP) & _MASK
        x, rot = (((old >> 18) ^ old) >> 27) & 0xFFFF_FFFF, old >> 59
        bits = ((x >> rot) | (x << (32 - rot))) & 0xFFFF_FFFF
        yield struct.unpack("<f", struct.pack("<I", 0x3F80_0000 | bits >> 9))[0] - 1.0


def inputs(shapes, seed=DEFAULT_SEED):
    """One float32 array per shape, all drawn from one stream."""
    import numpy as np

    stream = pcg32(seed)
    return [np.array([next(stream) for _ in range(math.prod(s))], np.float32).reshape(s) for s in shapes]


def run_onnx(path, seed=DEFAULT_SEED, xs=None):
    """CPU outputs for `xs`, by default the canary input."""
    import onnxruntime as ort

    session = ort.InferenceSession(str(path), providers=["CPUExecutionProvider"])
    specs = session.get_inputs()
    shapes = [[d if isinstance(d, int) and d > 0 else 1 for d in s.shape] for s in specs]
    return session.run(None, {s.name: x for s, x in zip(specs, xs or inputs(shapes, seed))})


def seed_of(model):
    return model.get("io", {}).get("canary", {}).get("seed", DEFAULT_SEED)


def self_test():
    # Reference values printed by the Rust generator for seed 42.
    stream = pcg32(42)
    got = [next(stream) for _ in range(4)]
    assert got == RUST_SEED_42, got
    print("OK canary generator matches Rust")


RUST_SEED_42 = [0.7615581750869751, 0.4180872440338135, 0.4481154680252075, 0.2661334276199341]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--lock")
    ap.add_argument("--work", type=pathlib.Path)
    ap.add_argument("--self-test", action="store_true")
    args = ap.parse_args()
    if args.self_test:
        return self_test()
    if not (args.lock and args.work):
        ap.error("--lock and --work are required")
    import numpy as np

    for model in load_lock(args.lock)["models"]:
        for f in model["files"]:
            if f["format"] != "onnx":
                continue
            outputs = run_onnx(args.work / model["id"] / f["name"], seed_of(model))
            if not all(np.isfinite(o).all() for o in outputs):
                raise SystemExit(f"{f['name']}: canary output is not finite")
            print(f"OK canary CPU {model['id']}/{f['name']}")


if __name__ == "__main__":
    main()
