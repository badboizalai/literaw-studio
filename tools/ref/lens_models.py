#!/usr/bin/env python3
"""Independent reference for SPEC-P10 lens models (T-P10-07, TC-UNIT-OPT-002), dev-only, stdlib.

Clean-room: formulas from SPEC-P10 REQ-P10-03/04/05/07 and plan §2.2/§2.4 only
(public lensfun DB docs); no lensfun code is read or used.

  lens_models.py            # print the Rust reference tables pasted into
                            # crates/literaw-core/tests/optics_models.rs
"""

import math

# --- REQ-P10-04: distortion r_u -> r_d, strength s ---------------------------


def dist_rd(model, p, r):
    if model == 0:  # ptlens
        a, b, c = p[0], p[1], p[2]
        return r * (a * r**3 + b * r**2 + c * r + 1 - a - b - c)
    if model == 1:  # poly3
        return r * (1 - p[0] + p[0] * r * r)
    return r * (1 + p[0] * r**2 + p[1] * r**4)  # poly5


def dist_eval(model, p, r, s):
    return r + s * (dist_rd(model, p, r) - r)


def dist_deriv(model, p, r, s, h=1e-6):
    # central difference: independent of the analytic derivative in Rust
    return (dist_eval(model, p, r + h, s) - dist_eval(model, p, r - h, s)) / (2 * h)


# --- REQ-P10-05: TCA, channel R and B -----------------------------------------


def tca_eval(model, p, r):
    if model == 0:  # linear (kr, kb)
        return p[0] * r, p[1] * r
    br, cr, vr, bb, cb, vb = p
    return r * (br * r * r + cr * r + vr), r * (bb * r * r + cb * r + vb)


# --- REQ-P10-07 / plan §2.6: vignette pa --------------------------------------


def vig_eval(k, r):
    return 1 + k[0] * r**2 + k[1] * r**4 + k[2] * r**6


# --- Q-P10-01: radius normalisation -------------------------------------------


def radii(w, h, cf_cam, cf_cal, a_cal):
    half = math.hypot(w, h) / 2 * cf_cam / cf_cal
    return half / math.sqrt(1 + a_cal * a_cal), half


# --- plan §2.4: interpolation -------------------------------------------------


def bracket(xs, x):
    """Sorted distinct marks -> (i0, i1, t); outside or single mark -> nearest."""
    if len(xs) == 1 or x <= xs[0]:
        return 0, 0, 0.0
    if x >= xs[-1]:
        n = len(xs) - 1
        return n, n, 0.0
    i = max(j for j in range(len(xs)) if xs[j] <= x)
    return i, i + 1, (x - xs[i]) / (xs[i + 1] - xs[i])


def lerp(a, b, t):
    return [x + (y - x) * t for x, y in zip(a, b)]


def interp_focal(db, f):
    """db: [(focal, model, params)] -> (model, params)."""
    db = sorted(db, key=lambda e: e[0])
    i0, i1, t = bracket([e[0] for e in db], f)
    (f0, m0, p0), (f1, m1, p1) = db[i0], db[i1]
    if m0 == m1:
        return m0, lerp(p0, p1, t)
    return (m0, p0) if f - f0 <= f1 - f else (m1, p1)


def interp_vig(db, f, n, d):
    """db: [(focal, aperture, distance, k)]; grid (f, log2 N, 1/d), per-axis bracket."""
    inv_d = 0.0 if d is None else 1 / d

    def level(rows, keys, axis):
        if axis == 3:
            return rows[0][3]
        key = keys[axis]
        xs = sorted({key(e) for e in rows})
        q = [f, math.log2(n), inv_d][axis]
        i0, i1, t = bracket(xs, q)
        k0 = level([e for e in rows if key(e) == xs[i0]], keys, axis + 1)
        k1 = level([e for e in rows if key(e) == xs[i1]], keys, axis + 1)
        return lerp(k0, k1, t)

    keys = [lambda e: e[0], lambda e: math.log2(e[1]), lambda e: 1 / e[2]]
    return level(db, keys, 0)


# --- plan §2.2: s_auto ----------------------------------------------------------

S_AUTO_SAMPLES = 256
S_AUTO_ITERS = 30


def border(w, h):
    side = S_AUTO_SAMPLES // 4
    for k in range(side):
        t = k / side
        yield w * t, 0.0
        yield w, h * t
        yield w * (1 - t), h
        yield 0.0, h * (1 - t)


def fills(model, p, s, w, h, rn, sa):
    cx, cy = w / 2, h / 2
    for x, y in border(w, h):
        dx, dy = x - cx, y - cy
        ru = math.hypot(dx, dy) / rn
        if ru == 0:
            continue
        m = dist_eval(model, p, ru * sa, s) / ru
        sx, sy = cx + dx * m, cy + dy * m
        eps = 1e-9 * max(w, h)
        if sx < -eps or sx > w + eps or sy < -eps or sy > h + eps:
            return False
    return True


def s_auto(model, p, s, w, h, rn):
    if fills(model, p, s, w, h, rn, 1.0):
        return 1.0
    lo, hi = 0.0, 1.0
    for _ in range(S_AUTO_ITERS):
        mid = (lo + hi) / 2
        if fills(model, p, s, w, h, rn, mid):
            lo = mid
        else:
            hi = mid
    return lo


# --- fixtures (mirrored in the Rust test) ----------------------------------------

DIST_MODELS = [(0, [0.01, -0.03, 0.02]), (1, [-0.02]), (2, [0.05, -0.01])]
DIST_DB = [(24.0, 1, [-0.02]), (70.0, 1, [0.012])]
MIXED_DB = [(24.0, 0, [0.01, -0.03, 0.02]), (70.0, 2, [0.05, -0.01])]
TCA_LIN_DB = [(24.0, 0, [1.0004, 0.9995]), (70.0, 0, [0.9998, 1.0003])]
TCA_P3_DB = [
    (24.0, 1, [0.0002, -0.0001, 1.0003, -0.0001, 0.0002, 0.9996]),
    (70.0, 1, [0.0001, 0.0, 1.0001, 0.0, 0.0001, 0.9999]),
]
VIG_DB = [  # irregular: f=70 has only N=8
    (24.0, 2.8, 1.0, [-0.62, 0.21, -0.05]),
    (24.0, 2.8, 1000.0, [-0.58, 0.18, -0.04]),
    (24.0, 8.0, 1.0, [-0.31, 0.08, -0.01]),
    (24.0, 8.0, 1000.0, [-0.27, 0.06, -0.012]),
    (70.0, 8.0, 1.0, [-0.12, 0.02, 0.003]),
    (70.0, 8.0, 1000.0, [-0.1, 0.015, 0.002]),
]


def fmt(xs):
    return "[" + ", ".join(repr(float(x)) for x in xs) + "]"


def main():
    rs = [0.0, 0.3, 0.7, 1.0, 1.4]
    ss = [0.0, 0.5, 1.0, 2.0]
    print("// (model, params, r_u, s, r_d^s, d r_d^s / d r_u)")
    print("const DIST: &[(u8, [f64; 3], f64, f64, f64, f64)] = &[")
    for m, p in DIST_MODELS:
        pp = (p + [0.0, 0.0])[:3]
        for r in rs:
            for s in ss:
                print(f"    ({m}, {fmt(pp)}, {r!r}, {s!r}, {dist_eval(m, p, r, s)!r}, {dist_deriv(m, p, r, s)!r}),")
    print("];")

    print("// (db, focal, r_u, s, r_d^s); db 0 = DIST_DB, 1 = MIXED_DB")
    print("const INTERP_DIST: &[(u8, f64, f64, f64, f64)] = &[")
    for i, db in enumerate([DIST_DB, MIXED_DB]):
        for f in [10.0, 24.0, 40.0, 47.0, 50.0, 70.0, 200.0]:
            m, p = interp_focal(db, f)
            for r, s in [(0.8, 1.0), (1.2, 2.0)]:
                print(f"    ({i}, {f!r}, {r!r}, {s!r}, {dist_eval(m, p, r, s)!r}),")
    print("];")

    print("// (db, focal, r_u, r_R, r_B); db 0 = TCA_LIN_DB, 1 = TCA_P3_DB")
    print("const INTERP_TCA: &[(u8, f64, f64, f64, f64)] = &[")
    for i, db in enumerate([TCA_LIN_DB, TCA_P3_DB]):
        for f in [10.0, 24.0, 35.0, 70.0, 90.0]:
            m, p = interp_focal(db, f)
            for r in [0.5, 1.1]:
                cr, cb = tca_eval(m, p, r)
                print(f"    ({i}, {f!r}, {r!r}, {cr!r}, {cb!r}),")
    print("];")

    print("// (focal, aperture, distance (0 = unknown), r, V)")
    print("const INTERP_VIG: &[(f64, f64, f64, f64, f64)] = &[")
    for f, n, d in [(24.0, 2.8, None), (24.0, 4.0, 2.0), (47.0, 4.0, None), (47.0, 5.6, 3.0),
                    (70.0, 2.0, 1.0), (10.0, 22.0, 0.5), (100.0, 4.0, None)]:
        k = interp_vig(VIG_DB, f, n, d)
        for r in [0.4, 1.0]:
            print(f"    ({f!r}, {n!r}, {0.0 if d is None else d!r}, {r!r}, {vig_eval(k, r)!r}),")
    print("];")

    print("// (w, h, cf_cam, cf_cal, a_cal, R_n, R_n_vig)")
    print("const RADII: &[(f64, f64, f64, f64, f64, f64, f64)] = &[")
    for w, h, cc, cl, a in [(6000.0, 4000.0, 1.0, 1.0, 1.5), (6000.0, 4000.0, 1.53, 1.0, 1.5),
                            (5184.0, 3888.0, 2.0, 2.0, 4 / 3), (4000.0, 3000.0, 2.0, 1.5, 1.5)]:
        rn, rv = radii(w, h, cc, cl, a)
        print(f"    ({w!r}, {h!r}, {cc!r}, {cl!r}, {a!r}, {rn!r}, {rv!r}),")
    print("];")

    print("// (model, params, s, w, h, R_n, s_auto)")
    print("const S_AUTO: &[(u8, [f64; 3], f64, f64, f64, f64, f64)] = &[")
    for m, p, s in [(1, [0.05], 1.0), (1, [0.05], 2.0), (1, [-0.05], 1.0), (2, [0.03, 0.01], 1.0),
                    (0, [0.0, 0.02, 0.01], 0.5)]:
        w, h = 6000.0, 4000.0
        rn = radii(w, h, 1.0, 1.0, 1.5)[0]
        pp = (p + [0.0, 0.0])[:3]
        print(f"    ({m}, {fmt(pp)}, {s!r}, {w!r}, {h!r}, {rn!r}, {s_auto(m, p, s, w, h, rn)!r}),")
    print("];")


if __name__ == "__main__":
    main()
