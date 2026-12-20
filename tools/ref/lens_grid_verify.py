#!/usr/bin/env python3
"""Spike S-P10-1 (T-P10-18, V-P10-Q01): black-box check of the lensfun radius
normalisation used by SPEC-P10 (dev-only, stdlib only).

Clean-room: models and formulas come from SPEC-P10 REQ-P10-03/04/07 and the
public lensfun DB documentation only; no lensfun code is read or used.

  R_n     = (diag_cam_px / 2) * (cf_cam / cf_cal) / sqrt(1 + a_cal^2)   (distortion)
  R_n_vig = (diag_cam_px / 2) * (cf_cam / cf_cal)                       (vignetting)

Usage:
  lens_grid_verify.py selftest          # synthetic 5-lens scenario (TC-UNIT-OPT-002)
  lens_grid_verify.py check lenses.json # real grid shots

lenses.json: {"lenses": [{"name", "format", "width", "height", "cf_cam", "cf_cal",
  "a_cal" (default 1.5), "distortion": {"model": "ptlens"|"poly3"|"poly5", coeffs},
  "corners": "corners.csv" (columns i,j,x,y; detected grid corners in source pixels,
  pixel centre at +0.5), "vignetting": {"k1","k2","k3"}, "flat": "flat.csv"
  (columns x,y,value; block means of a linear flat-field shot, same focal/aperture)}]}
Coefficients are copied from the lensfun DB entry for the shot's focal/aperture.
"""

import csv
import json
import math
import os
import random
import sys

GEOM_TOL_PX = 0.3  # RMS residual after undistortion (spec §3 "Hình học < 0,3 px")
VIG_TOL = 0.01  # max |block / mean - 1| after correction (REQ-P10-07)


def radii(w, h, cf_cam, cf_cal, a_cal=1.5):
    """Candidate normalisation radii; 'spec' is the formula under test."""
    half_diag = math.hypot(w, h) / 2
    k = cf_cam / cf_cal
    return {
        "spec": (half_diag * k / math.sqrt(1 + a_cal * a_cal), half_diag * k),
        "short_side_cam": (min(w, h) / 2, min(w, h) / 2),
        "half_diag_cam": (half_diag, half_diag),
    }


def distort(model, c, ru):
    """r_u -> r_d per REQ-P10-04 (s = 1)."""
    if model == "ptlens":
        a, b, cc = c["a"], c["b"], c["c"]
        return ru * (a * ru**3 + b * ru**2 + cc * ru + 1 - a - b - cc)
    if model == "poly3":
        return ru * (1 - c["k1"] + c["k1"] * ru * ru)
    if model == "poly5":
        return ru * (1 + c["k1"] * ru**2 + c["k2"] * ru**4)
    raise ValueError(f"unknown distortion model {model!r}")


def undistort_r(model, c, rd):
    """Newton inverse of distort(); numeric derivative is enough for a dev tool."""
    ru = rd
    for _ in range(50):
        f = distort(model, c, ru) - rd
        d = (distort(model, c, ru + 1e-7) - distort(model, c, ru - 1e-7)) / 2e-7
        step = f / d
        ru -= step
        if abs(step) < 1e-13:
            break
    return ru


def solve(a, b):
    """Gaussian elimination with partial pivoting."""
    n = len(b)
    m = [row[:] + [b[i]] for i, row in enumerate(a)]
    for col in range(n):
        p = max(range(col, n), key=lambda r: abs(m[r][col]))
        m[col], m[p] = m[p], m[col]
        for r in range(col + 1, n):
            f = m[r][col] / m[col][col]
            for k in range(col, n + 1):
                m[r][k] -= f * m[col][k]
    x = [0.0] * n
    for r in range(n - 1, -1, -1):
        x[r] = (m[r][n] - sum(m[r][k] * x[k] for k in range(r + 1, n))) / m[r][r]
    return x


def fit_homography_rms(grid, pts):
    """Least-squares homography grid(i,j) -> pts (h33 = 1); returns RMS px residual."""
    ata = [[0.0] * 8 for _ in range(8)]
    atb = [0.0] * 8
    for (i, j), (x, y) in zip(grid, pts):
        for row, rhs in (
            ([i, j, 1, 0, 0, 0, -i * x, -j * x], x),
            ([0, 0, 0, i, j, 1, -i * y, -j * y], y),
        ):
            for r in range(8):
                atb[r] += row[r] * rhs
                for k in range(8):
                    ata[r][k] += row[r] * row[k]
    h = solve(ata, atb)
    se = 0.0
    for (i, j), (x, y) in zip(grid, pts):
        wz = h[6] * i + h[7] * j + 1
        se += ((h[0] * i + h[1] * j + h[2]) / wz - x) ** 2
        se += ((h[3] * i + h[4] * j + h[5]) / wz - y) ** 2
    return math.sqrt(se / len(pts))


def geom_rms(lens, corners, rn):
    """Undistort detected corners with radius rn; RMS of residual to a planar grid."""
    cx, cy = lens["width"] / 2, lens["height"] / 2
    dist = lens["distortion"]
    grid, pts = [], []
    for i, j, x, y in corners:
        dx, dy = x - cx, y - cy
        rd = math.hypot(dx, dy) / rn
        s = 1.0 if rd == 0 else undistort_r(dist["model"], dist, rd) / rd
        grid.append((i, j))
        pts.append((cx + dx * s, cy + dy * s))
    return fit_homography_rms(grid, pts)


def vig_dev(lens, flat, rn_vig):
    """Max |corrected / mean - 1| after dividing by V(r) = 1 + k1 r^2 + k2 r^4 + k3 r^6."""
    cx, cy = lens["width"] / 2, lens["height"] / 2
    v = lens["vignetting"]
    out = []
    for x, y, val in flat:
        r2 = ((x - cx) ** 2 + (y - cy) ** 2) / (rn_vig * rn_vig)
        out.append(val / (1 + v["k1"] * r2 + v["k2"] * r2**2 + v["k3"] * r2**3))
    mean = sum(out) / len(out)
    return max(abs(o / mean - 1) for o in out)


def evaluate(lens, corners, flat):
    rows = {}
    for name, (rn, rn_vig) in radii(
        lens["width"], lens["height"], lens["cf_cam"], lens["cf_cal"], lens.get("a_cal", 1.5)
    ).items():
        rows[name] = (geom_rms(lens, corners, rn), vig_dev(lens, flat, rn_vig))
    return rows


def report(name, rows):
    print(f"{name}")
    for cand, (g, v) in rows.items():
        ok = "PASS" if g < GEOM_TOL_PX and v <= VIG_TOL else "FAIL"
        print(f"  {cand:15s} geom_rms={g:8.4f} px  vig_dev={100 * v:7.3f} %  {ok}")


# Synthetic stand-ins for the 5 real lenses (FF/APS-C/MFT, mixed calibration frames).
SYNTH = [
    dict(name="FF ptlens 24mm", format="FF", width=6000, height=4000, cf_cam=1.0, cf_cal=1.0,
         distortion=dict(model="ptlens", a=0.01, b=-0.04, c=0.0),
         vignetting=dict(k1=-0.35, k2=0.05, k3=-0.02)),
    dict(name="FF poly5 50mm", format="FF", width=8256, height=5504, cf_cam=1.0, cf_cal=1.0,
         distortion=dict(model="poly5", k1=0.03, k2=-0.005),
         vignetting=dict(k1=-0.25, k2=0.0, k3=0.0)),
    dict(name="APS-C poly3 on FF cal", format="APS-C", width=6000, height=4000, cf_cam=1.53,
         cf_cal=1.0, distortion=dict(model="poly3", k1=-0.03),
         vignetting=dict(k1=-0.6, k2=0.1, k3=0.0)),
    dict(name="APS-C ptlens 18mm", format="APS-C", width=6240, height=4160, cf_cam=1.5,
         cf_cal=1.5, distortion=dict(model="ptlens", a=0.0, b=-0.05, c=0.02),
         vignetting=dict(k1=-0.4, k2=0.08, k3=-0.01)),
    dict(name="MFT 4:3 poly3 12mm", format="MFT", width=5184, height=3888, cf_cam=2.0,
         cf_cal=2.0, a_cal=4 / 3, distortion=dict(model="poly3", k1=0.02),
         vignetting=dict(k1=-0.3, k2=0.02, k3=0.0)),
]


def synth_data(lens, rng):
    """Grid shot (projective plane, lens distortion, 0.05 px noise) + flat field V(r)."""
    w, h = lens["width"], lens["height"]
    cx, cy = w / 2, h / 2
    rn, rn_vig = radii(w, h, lens["cf_cam"], lens["cf_cal"], lens.get("a_cal", 1.5))["spec"]
    dist = lens["distortion"]
    corners = []
    for i in range(25):
        for j in range(17):
            u, v = (i + 0.5) / 25 - 0.5, (j + 0.5) / 17 - 0.5
            wz = 1 + 0.03 * u - 0.02 * v
            xu, yu = cx + 0.95 * w * u / wz, cy + 0.95 * h * v / wz
            ru = math.hypot(xu - cx, yu - cy) / rn
            s = 1.0 if ru == 0 else distort(dist["model"], dist, ru) / ru
            corners.append((i, j, cx + (xu - cx) * s + rng.gauss(0, 0.05),
                            cy + (yu - cy) * s + rng.gauss(0, 0.05)))
    vg = lens["vignetting"]
    flat = []
    for bx in range(16):
        for by in range(16):
            x, y = (bx + 0.5) * w / 16, (by + 0.5) * h / 16
            r2 = ((x - cx) ** 2 + (y - cy) ** 2) / (rn_vig * rn_vig)
            val = 0.5 * (1 + vg["k1"] * r2 + vg["k2"] * r2**2 + vg["k3"] * r2**3)
            flat.append((x, y, val * (1 + rng.gauss(0, 0.001))))
    return corners, flat


def selftest():
    # TC-UNIT-OPT-002 (V-P10-Q01 scenario): the spec radius must pass on all 5 lenses and
    # the check must be discriminative (each wrong convention fails on at least one lens).
    rng = random.Random(0x5010)
    wrong_failed = {"short_side_cam": False, "half_diag_cam": False}
    for lens in SYNTH:
        corners, flat = synth_data(lens, rng)
        rows = evaluate(lens, corners, flat)
        report(lens["name"], rows)
        g, v = rows["spec"]
        assert g < GEOM_TOL_PX and v <= VIG_TOL, f"spec formula failed on {lens['name']}"
        for cand in wrong_failed:
            g, v = rows[cand]
            wrong_failed[cand] |= g >= GEOM_TOL_PX or v > VIG_TOL
    assert all(wrong_failed.values()), f"check not discriminative: {wrong_failed}"
    print("selftest OK (synthetic only; V-P10-Q01 still needs 5 real grid shots)")


def read_csv(path, cols):
    with open(path, newline="") as f:
        return [tuple(float(r[c]) for c in cols) for r in csv.DictReader(f)]


def check(cfg_path):
    with open(cfg_path) as f:
        lenses = json.load(f)["lenses"]
    base = os.path.dirname(os.path.abspath(cfg_path))
    all_ok = True
    for lens in lenses:
        corners = read_csv(os.path.join(base, lens["corners"]), ("i", "j", "x", "y"))
        flat = read_csv(os.path.join(base, lens["flat"]), ("x", "y", "value"))
        rows = evaluate(lens, corners, flat)
        report(f"{lens['name']} [{lens['format']}]", rows)
        g, v = rows["spec"]
        all_ok &= g < GEOM_TOL_PX and v <= VIG_TOL
    formats = {lens["format"] for lens in lenses}
    print(f"lenses={len(lenses)} formats={sorted(formats)} spec_formula={'PASS' if all_ok else 'FAIL'}")
    return 0 if all_ok and len(lenses) >= 5 and {"FF", "APS-C", "MFT"} <= formats else 1


if __name__ == "__main__":
    if sys.argv[1:] == ["selftest"]:
        selftest()
    elif len(sys.argv) == 3 and sys.argv[1] == "check":
        sys.exit(check(sys.argv[2]))
    else:
        sys.exit(__doc__)
