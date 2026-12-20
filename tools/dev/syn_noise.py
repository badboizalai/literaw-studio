#!/usr/bin/env python3
"""SYN-NOISE (SPEC-P09 plan §4, AC-P09-02/03) — dev-only, chỉ thư viện chuẩn.

Ảnh sạch = render tổng hợp (dốc ngang + bậc thang các mảng phẳng) hoặc PFM người dùng đưa
(vd. G2 ISO 100 giảm 4×), cộng nhiễu Poisson-Gauss: x = a·Poisson(clean/a) + N(0, b), cắt
[−∞, white = 1] như cảm biến. Ghi `<out>/clean.pfm`, `<out>/iso<N>.pfm`, `<out>/params.json`.

    python3 tools/dev/syn_noise.py --out /tmp/syn-noise [--clean g2_iso100_x4.pfm] [--size 512x256]
"""
import argparse
import json
import math
import random
import struct
from pathlib import Path

# (ISO, a, b) đơn vị chuẩn hóa white = 1 — khớp test TC-UNIT-DET-002 (noise_model.rs).
ISO_AB = [(400, 1e-4, 2e-7), (1600, 3e-4, 1e-6), (3200, 1e-3, 4e-6),
          (6400, 3e-3, 1.6e-5), (12800, 8e-3, 6e-5)]


def read_pfm(path):
    with open(path, "rb") as f:
        if f.readline().strip() != b"PF":
            raise SystemExit(f"{path}: chỉ hỗ trợ PFM màu (PF)")
        w, h = map(int, f.readline().split())
        scale = float(f.readline())
        fmt = ("<" if scale < 0 else ">") + "f" * (w * h * 3)
        data = struct.unpack(fmt, f.read(w * h * 12))
    # PFM lưu từ hàng dưới lên.
    rows = [data[r * w * 3:(r + 1) * w * 3] for r in range(h)][::-1]
    return w, h, [v for row in rows for v in row]


def write_pfm(path, w, h, px):
    rows = [px[r * w * 3:(r + 1) * w * 3] for r in range(h)][::-1]
    with open(path, "wb") as f:
        f.write(b"PF\n%d %d\n-1.0\n" % (w, h))
        f.write(struct.pack("<" + "f" * (w * h * 3), *(v for row in rows for v in row)))


def synthetic(w, h):
    """Nửa trên: dốc ngang 0,02…0,9; nửa dưới: 8 mảng phẳng (đo std/trung bình patch)."""
    px = []
    for y in range(h):
        for x in range(w):
            if y < h // 2:
                v = 0.02 + 0.88 * x / max(w - 1, 1)
            else:
                v = 0.05 + 0.1 * (x * 8 // w)
            px += [v * 0.6, v, v * 0.8]  # camera RGB trước WB: G cao nhất
    return px


def poisson(lam, rng):
    if lam <= 0:
        return 0
    if lam > 50:  # xấp xỉ chuẩn đủ chính xác, tránh vòng lặp dài
        return max(0, round(rng.gauss(lam, math.sqrt(lam))))
    k, p, t = 0, 1.0, math.exp(-lam)
    while True:
        p *= rng.random()
        if p <= t:
            return k
        k += 1


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--out", required=True, type=Path)
    ap.add_argument("--clean", type=Path, help="PFM ảnh sạch (mặc định: render tổng hợp)")
    ap.add_argument("--size", default="512x256", help="WxH cho render tổng hợp")
    ap.add_argument("--seed", type=int, default=1)
    args = ap.parse_args()

    if args.clean:
        w, h, clean = read_pfm(args.clean)
    else:
        w, h = map(int, args.size.lower().split("x"))
        clean = synthetic(w, h)
    args.out.mkdir(parents=True, exist_ok=True)
    write_pfm(args.out / "clean.pfm", w, h, clean)
    rng = random.Random(args.seed)
    for iso, a, b in ISO_AB:
        noisy = [min(1.0, a * poisson(max(v, 0.0) / a, rng) + rng.gauss(0.0, math.sqrt(b)))
                 for v in clean]
        write_pfm(args.out / f"iso{iso}.pfm", w, h, noisy)
    params = {"white": 1.0, "seed": args.seed, "width": w, "height": h,
              "levels": [{"iso": i, "a": a, "b": b} for i, a, b in ISO_AB]}
    (args.out / "params.json").write_text(json.dumps(params, indent=2))


if __name__ == "__main__":
    main()
