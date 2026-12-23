#!/usr/bin/env python3
"""Black-box oracle for HQ-Bayer (T-P03-15, SPEC-P03 plan §3.3), dev-only, never shipped or run in CI.

Compares the CPSNR of `hq_cpu` with Menon2007 from `colour-demosaicing` (BSD-3-Clause) on the same
mosaics; fails when they differ by more than 0.2 dB. Only the package's public function is called.

  cargo test -p literaw-core --test demosaic_gt hq_oracle_dump -- --ignored --nocapture  # prints <dir>
  uv run --no-project --with colour-demosaicing tools/oracle-colour-demosaicing/compare.py <dir>
"""

import sys
from pathlib import Path

import numpy as np
from colour_demosaicing import demosaicing_CFA_Bayer_Menon2007

BORDER = 16  # px, same as TC-GOLD-DEMOS-001
MAX_DELTA_DB = 0.2


def load(path, channels):
    data = np.fromfile(path, dtype="<f4").astype(np.float64)
    side = round((data.size / channels) ** 0.5)
    return data.reshape((side, side, channels)).squeeze()


def cpsnr(gt, out):
    core = np.s_[BORDER:-BORDER, BORDER:-BORDER]
    return -10 * np.log10(np.mean((gt[core] - out[core]) ** 2))


def main(folder):
    mosaics = sorted(Path(folder).glob("*.mosaic.f32"))
    if not mosaics:
        sys.exit(f"no *.mosaic.f32 in {folder}; run hq_oracle_dump first")
    failed = False
    for path in mosaics:
        stem = path.name.removesuffix(".mosaic.f32")
        gt = load(path.with_name(f"{stem}.gt.f32"), 3)
        pattern = stem.rsplit("_", 1)[1].upper()
        oracle = cpsnr(gt, demosaicing_CFA_Bayer_Menon2007(load(path, 1), pattern))
        ours = cpsnr(gt, load(path.with_name(f"{stem}.hq.f32"), 3))
        ok = abs(ours - oracle) <= MAX_DELTA_DB
        failed |= not ok
        print(f"{stem}: hq {ours:.2f} dB, oracle {oracle:.2f} dB, delta {ours - oracle:+.2f} {'ok' if ok else 'FAIL'}")
    sys.exit(failed)


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(sys.argv[1])
