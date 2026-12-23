#!/usr/bin/env python3
"""Independent f64 reference for DCP HueSatMap/LookTable (SPEC-P04 T-P04-12, TC-GOLD-COLOR-003).

Dev-only, stdlib. Clean-room: DNG Specification tag layout and SPEC-P04 plan §3.1, §3.2, §3.5;
shares no code with literaw-color.

  cargo run -p dcp-gen -- <tmp-dir>
  python3 -I tools/dcp-ref/dcp_ref.py <tmp-dir>/valid > tools/dcp-ref/reference.csv

Output: file,T,intensity,r,g,b,R,G,B (linear Rec.2020 before and after the DCP).
"""

import colorsys
import itertools
import math
import pathlib
import struct
import sys

# (file, white-balance CCT in K, profile.intensity)
CASES = [
    ("hsm_90x30x1_linear.dcp", 2856, 100),
    ("hsm_90x30x1_linear.dcp", 4000, 100),
    ("hsm_90x30x1_linear.dcp", 9000, 100),
    ("hsm_36x8x16_srgb.dcp", 5000, 100),
    ("hsm_36x8x16_srgb.dcp", 5000, 50),
    ("look_36x8x16_srgb.dcp", 5000, 100),
    ("look_36x8x16_srgb.dcp", 5000, 200),
]
LEVELS = (0.0, 0.03, 0.35, 1.6)
CCT = {17: 2856.0, 21: 6504.0}  # EXIF LightSource codes used by dcp-gen

# --- DCP container -------------------------------------------------------------


def read_tags(data):
    end = {b"IIRC": "<", b"MMCR": ">"}[data[:4]]
    (ifd,) = struct.unpack_from(end + "I", data, 4)
    (count,) = struct.unpack_from(end + "H", data, ifd)
    tags = {}
    for i in range(count):
        at = ifd + 2 + 12 * i
        tag, kind, n = struct.unpack_from(end + "HHI", data, at)
        code = {3: "H", 4: "I", 11: "f"}.get(kind)
        if code is None:
            continue
        if struct.calcsize(code) * n > 4:
            (pos,) = struct.unpack_from(end + "I", data, at + 8)
        else:
            pos = at + 8
        tags[tag] = struct.unpack_from(f"{end}{n}{code}", data, pos)
    return tags


def read_table(tags, dims_tag, data_tag, enc_tag):
    if data_tag not in tags:
        return None
    vals = iter(tags[data_tag])
    hues, sats, values = tags[dims_tag]
    cells = {}
    for v, h, s in itertools.product(range(values), range(hues), range(sats)):
        cells[h, s, v] = (next(vals), next(vals), next(vals))
    return (hues, sats, values), cells, tags.get(enc_tag, (0,))[0]


# --- colour matrices (plan §3.1, §3.2) -------------------------------------------


def mul(a, b):
    return [[sum(x * y for x, y in zip(row, col)) for col in zip(*b)] for row in a]


def vec(m, v):
    return [sum(x * y for x, y in zip(row, v)) for row in m]


def inv(m):
    """Gauss-Jordan with partial pivoting."""
    a = [list(row) + [float(i == j) for j in range(3)] for i, row in enumerate(m)]
    for c in range(3):
        p = max(range(c, 3), key=lambda r: abs(a[r][c]))
        a[c], a[p] = a[p], a[c]
        a[c] = [x / a[c][c] for x in a[c]]
        for r in range(3):
            if r != c:
                a[r] = [x - a[r][c] * y for x, y in zip(a[r], a[c])]
    return [row[3:] for row in a]


def xyz(x, y):
    return [x / y, 1.0, (1 - x - y) / y]


def diag(v):
    return [[v[i] if i == j else 0.0 for j in range(3)] for i in range(3)]


def rgb_to_xyz(primaries, white):
    p = [list(row) for row in zip(*(xyz(*c) for c in primaries))]
    return mul(p, diag(vec(inv(p), white)))


D65, D50 = xyz(0.3127, 0.3290), xyz(0.3457, 0.3585)
BRADFORD = [
    [0.8951, 0.2664, -0.1614],
    [-0.7502, 1.7135, 0.0367],
    [0.0389, -0.0685, 1.0296],
]
REC2020 = rgb_to_xyz([(0.708, 0.292), (0.170, 0.797), (0.131, 0.046)], D65)
PROPHOTO = rgb_to_xyz([(0.7347, 0.2653), (0.1596, 0.8404), (0.0366, 0.0001)], D50)
CAT = mul(
    inv(BRADFORD),
    mul(
        diag([d / s for d, s in zip(vec(BRADFORD, D50), vec(BRADFORD, D65))]), BRADFORD
    ),
)
TO_PP = mul(inv(PROPHOTO), mul(CAT, REC2020))
FROM_PP = inv(TO_PP)

# --- tables (plan §3.5) ------------------------------------------------------------


def srgb_oetf(v):
    return 12.92 * v if v <= 0.0031308 else 1.055 * v ** (1 / 2.4) - 0.055


def lookup(table, hue_deg, s, v):
    """Weighted sum over the 8 surrounding cells."""
    (hues, sats, values), cells, encoding = table
    if encoding == 1:
        v = srgb_oetf(v)
    x = hue_deg / 360 * hues
    y = min(max(s, 0), 1) * (sats - 1)
    z = min(max(v, 0), 1) * (values - 1)
    out = [0.0, 0.0, 0.0]
    for i, j, k in itertools.product((0, 1), repeat=3):
        weight = 1.0
        idx = []
        for pos, step in ((x, i), (y, j), (z, k)):
            frac = pos - math.floor(pos)
            weight *= frac if step else 1 - frac
            idx.append(math.floor(pos) + step)
        cell = cells[idx[0] % hues, min(idx[1], sats - 1), min(idx[2], values - 1)]
        out = [o + weight * c for o, c in zip(out, cell)]
    return out


def mired_weight(t, t1, t2):
    return min(max((1 / t - 1 / t2) / (1 / t1 - 1 / t2), 0), 1)


def apply_dcp(tags, c, t, intensity):
    pp = vec(TO_PP, c)
    v = max(pp)
    if v <= 0:
        return c
    s = (v - min(pp)) / v
    # hue only depends on ratios; shift by the minimum so colorsys sees values in range
    hue = colorsys.rgb_to_hsv(*((x - min(pp)) / v for x in pp))[0] * 360

    def adjust(state, delta):
        h, s, v = state
        return (h + delta[0]) % 360, min(max(s * delta[1], 0), 1), v * delta[2]

    state = (hue, s, v)
    hsm1 = read_table(tags, 50937, 50938, 51107)
    hsm2 = read_table(tags, 50937, 50939, 51107)
    look = read_table(tags, 50981, 50982, 51108)
    if hsm1:
        delta = lookup(hsm1, *state)
        if hsm2:
            g = mired_weight(t, CCT[tags[50778][0]], CCT[tags[50779][0]])
            delta = [
                g * a + (1 - g) * b for a, b in zip(delta, lookup(hsm2, *state))
            ]
        state = adjust(state, delta)
    if look:
        state = adjust(state, lookup(look, *state))
    h, s, v = state
    out = vec(FROM_PP, [v * x for x in colorsys.hsv_to_rgb(h / 360, s, 1.0)])
    return [a + intensity / 100 * (b - a) for a, b in zip(c, out)]


def neutral_axis_ok(tags):
    """DNG requires Vscale = 1 at saturation 0; otherwise a neutral depends on its undefined hue."""
    for dims, data, enc in ((50937, 50938, 51107), (50937, 50939, 51107), (50981, 50982, 51108)):
        table = read_table(tags, dims, data, enc)
        if table and any(abs(c[2] - 1) > 1e-6 for (_, s, _), c in table[1].items() if s == 0):
            return False
    return True


def main():
    src = pathlib.Path(sys.argv[1])
    print("# generated by tools/dcp-ref/dcp_ref.py - do not edit")
    for name, t, intensity in CASES:
        tags = read_tags((src / name).read_bytes())
        neutrals = neutral_axis_ok(tags)
        for c in itertools.product(LEVELS, repeat=3):
            if c[0] == c[1] == c[2] and not neutrals:
                continue
            nums = ",".join(f"{x:.9g}" for x in (*c, *apply_dcp(tags, c, t, intensity)))
            print(f"{name},{t},{intensity},{nums}")


if __name__ == "__main__":
    main()
