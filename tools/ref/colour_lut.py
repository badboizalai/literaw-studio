#!/usr/bin/env python3
"""Dev-only (SPEC-P08 T-P08-13): tham chiếu độc lập colour-science cho LUT-SET của golden N13.

Đọc testdata/golden/look/*.cube, ghi reference.json (test `tc_gold_prf_002_colour_science`).
Không đóng gói, CI không chạy script này. Chạy ở gốc repo:
  uv run --no-project --with colour-science --with numpy python -I tools/ref/colour_lut.py
"""

import json
from pathlib import Path

import colour
import numpy as np

OUT = Path("testdata/golden/look")


def chart(levels):
    """16x16 (G7 tổng hợp): 4 hàng xám, 12 hàng màu; lượng tử theo `levels`."""
    gray = np.repeat(np.linspace(0, 1, 64)[:, None], 3, 1)
    hue = np.arange(16) / 16 * 2 * np.pi
    rows = [
        v * (1 + s * np.cos(hue[:, None] - np.arange(3) * 2 * np.pi / 3))
        for v in (0.15, 0.35, 0.55, 0.75)
        for s in (0.15, 0.4, 0.8)
    ]
    return np.round(np.clip(np.vstack([gray, *rows]), 0, 1) * levels) / levels


def main():
    inputs = [chart(255), chart(65535)]
    interp = colour.algebra.table_interpolation_tetrahedral
    out = {}
    for path in sorted(OUT.glob("*.cube")):
        lut = colour.read_LUT(str(path))
        out[path.stem] = [lut.apply(v, interpolator=interp).tolist() for v in inputs]
    ref = {"inputs": [v.tolist() for v in inputs], "out": out}
    (OUT / "reference.json").write_text(json.dumps(ref, separators=(",", ":")) + "\n")


if __name__ == "__main__":
    main()
