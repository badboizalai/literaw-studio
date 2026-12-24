#!/usr/bin/env python3
"""Spike S-P09-1 (T-P09-12, Q-P09-05) — quét hằng số N04N/N10D; dev-only, chỉ thư viện chuẩn.

Tái hiện toán của `DenoiseResolved::apply_cpu` và `SharpenResolved::apply_cpu_with` theo
SPEC-P09 plan §2.3–2.7 (Ψ = DRT v1 + OETF sRGB, plan §2.7 / SPEC-P06), rồi chạy chỉ số
TC-GOLD-DET-001 (PSNR, std C₁/C₂ patch phẳng, trung bình patch) với từng bộ hằng trên:
  G2 — `syn_noise.synthetic` (dốc + 8 mảng phẳng), hoặc PFM thật qua --clean;
  G3 — proxy da (màu da, vân lỗ chân lông mịn biên độ nhỏ);
  G4 — proxy lá cây (texture xanh nhiều thang, tương phản cao).
Nhiễu Poisson-Gauss như `syn_noise.py`; mô hình nhiễu dùng (a, b) mô phỏng thật để tách sai
số ước lượng (đã đo riêng ở TC-UNIT-DET-002). In báo cáo Markdown ra stdout.

    python3 tools/dev/detail_sweep.py [--size 128x96] [--clean g2.pfm] > /tmp/s-p09-1.md
"""
import argparse
import math
import random
import sys
import time

sys.dont_write_bytecode = True  # không để __pycache__ trong tools/dev
import syn_noise  # noqa: E402

ETA = (0.889, 0.200, 0.086, 0.041)
B3 = (1 / 16, 4 / 16, 6 / 16, 4 / 16, 1 / 16)
WB = (1 / 0.6, 1.0, 1 / 0.8)  # syn_noise: camera RGB = v·(0,6; 1; 0,8) ⇒ trung tính sau d
S3, S2, S6 = 1 / math.sqrt(3), 1 / math.sqrt(2), 1 / math.sqrt(6)

# Bộ hằng của spike (dn-v1.1 / sh-v1.0); dn-v1.2 thêm thang sắc độ 5–6 (CHG-0055), chưa tái hiện ở đây.
BASE_DN = {"k_y": 3.0, "k_c": 5.0, "g": (1.0, 0.8, 0.5, 0.25), "h": (1.0, 1.0, 1.0, 1.0),
           "r_max": 0.5}
BASE_SH = {"k100": 1.5, "tau0": 0.005, "tau1": 0.045, "t0": 0.004, "t1": 0.056, "ramp": 5.0}


# ---------- à trous / đối lập (plan §2.3, §2.5) ----------

def mirror(i, n):
    if n <= 1:
        return 0
    p = 2 * (n - 1)
    k = i % p
    return min(k, p - k)


def smooth(p, w, h, step):
    tmp = [0.0] * (w * h)
    idx = [[mirror(x + o * step, w) for o in (-2, -1, 0, 1, 2)] for x in range(w)]
    for y in range(h):
        row = p[y * w:(y + 1) * w]
        for x in range(w):
            i = idx[x]
            tmp[y * w + x] = (B3[0] * row[i[0]] + B3[1] * row[i[1]] + B3[2] * row[i[2]]
                              + B3[3] * row[i[3]] + B3[4] * row[i[4]])
    out = [0.0] * (w * h)
    idy = [[mirror(y + o * step, h) * w for o in (-2, -1, 0, 1, 2)] for y in range(h)]
    for y in range(h):
        i = idy[y]
        for x in range(w):
            out[y * w + x] = (B3[0] * tmp[i[0] + x] + B3[1] * tmp[i[1] + x] + B3[2] * tmp[i[2] + x]
                              + B3[3] * tmp[i[3] + x] + B3[4] * tmp[i[4] + x])
    return out


def decompose(p, w, h, scales):
    details, c = [], p
    for j in range(scales):
        nxt = smooth(c, w, h, 1 << j)
        details.append([a - b for a, b in zip(c, nxt)])
        c = nxt
    return details, c


def to_opp(px, d):
    u = [px[c] * d[c] for c in range(3)]
    return ((u[0] + u[1] + u[2]) * S3, (u[0] - u[2]) * S2, (u[0] - 2 * u[1] + u[2]) * S6)


def from_opp(o, d):
    y, c1, c2 = o
    base = y * S3
    u = (base + c1 * S2 + c2 * S6, base - 2 * c2 * S6, base - c1 * S2 + c2 * S6)
    return [u[c] / d[c] for c in range(3)]


class Prepared:
    """Phần độc lập với hằng số: phân rã à trous và σ(μ) theo pixel (plan §2.3)."""

    def __init__(self, img, w, h, a, b, d=WB, level=0, level_noise=0.5):
        self.img, self.w, self.h, self.d, self.level = img, w, h, d, level
        self.scales = max(1, 4 - level)
        opp = [to_opp(px, d) for px in img]
        self.dec = [decompose([o[c] for o in opp], w, h, max(self.scales, 2)) for c in range(3)]
        c2 = [[sum(v) for v in zip(*self.dec[c][0][2:], self.dec[c][1])] for c in range(3)]
        noise = level_noise ** level
        self.sigma = []
        for i in range(w * h):
            mu = from_opp((c2[0][i], c2[1][i], c2[2][i]), d)
            r, g, bb = (d[c] ** 2 * max(a[c] * max(mu[c], 0.0) + b[c], 0.0) for c in range(3))
            self.sigma.append(tuple(math.sqrt(v) * noise for v in
                                    ((r + g + bb) / 3, (r + bb) / 2, (r + 4 * g + bb) / 6)))

    def apply(self, k, luma, chroma, luma_detail):
        k_y, k_c = k["k_y"] * luma / 100, k["k_c"] * chroma / 100
        retain = k["r_max"] * luma_detail / 100
        n = self.w * self.h
        delta = [[0.0] * n for _ in range(3)]
        for c in range(3):
            kk, gains, r = (k_y, k["g"], retain) if c == 0 else (k_c, k["h"], 0.0)
            if kk == 0:
                continue
            dc, sc = delta[c], [s[c] for s in self.sigma]
            for j, plane in enumerate(self.dec[c][0][:self.scales]):
                if j + self.level >= len(gains):
                    break
                kt = kk * gains[j + self.level] * ETA[j]
                for i, v in enumerate(plane):
                    t = kt * sc[i]
                    dc[i] -= (1 - r) * min(max(v, -t), t)
        out = []
        for i, px in enumerate(self.img):
            add = from_opp((delta[0][i], delta[1][i], delta[2][i]), self.d)
            out.append([px[c] + add[c] for c in range(3)])
        return out


# ---------- cảnh thử ----------

def blurred_noise(w, h, rng, step):
    """Nhiễu trắng làm mượt à trous (đặc trưng thang ≈ 2^step px), chuẩn hóa std 1."""
    p = [rng.gauss(0, 1) for _ in range(w * h)]
    for j in range(step):
        p = smooth(p, w, h, 1 << j)
    m = sum(p) / len(p)
    s = math.sqrt(sum((v - m) ** 2 for v in p) / len(p)) or 1.0
    return [(v - m) / s for v in p]


def scene_g2(w, h, _rng):
    px = syn_noise.synthetic(w, h)
    return [px[i:i + 3] for i in range(0, len(px), 3)]


def scene_g3(w, h, rng):
    """Da: tông da (sau WB ≈ 0,45/0,32/0,25), bóng mượt, vân lỗ chân lông ±4 % luma."""
    pores, mottle = blurred_noise(w, h, rng, 1), blurred_noise(w, h, rng, 4)
    out = []
    for i in range(w * h):
        x, y = i % w, i // w
        lum = 0.25 * (0.7 + 0.3 * x / w) * (1 + 0.04 * pores[i]) * (1 + 0.05 * mottle[i])
        rgb = (1.8 * lum, 1.28 * lum, 1.0 * lum)
        out.append([rgb[c] / WB[c] for c in range(3)])
    return out


def scene_g4(w, h, rng):
    """Lá cây: texture xanh 3 thang, tương phản cao (luma 0,03…0,35)."""
    bands = [blurred_noise(w, h, rng, s) for s in (0, 2, 4)]
    out = []
    for i in range(w * h):
        t = 0.45 * bands[0][i] + 0.35 * bands[1][i] + 0.2 * bands[2][i]
        lum = 0.12 * math.exp(0.9 * t)
        rgb = (0.55 * lum, 1.0 * lum, 0.35 * lum)
        out.append([min(rgb[c], 0.95) / WB[c] for c in range(3)])
    return out


def add_noise(clean, a, b, rng):
    return [[min(1.0, a * syn_noise.poisson(max(v, 0.0) / a, rng) + rng.gauss(0.0, math.sqrt(b)))
             for v in px] for px in clean]


# ---------- chỉ số TC-GOLD-DET-001 ----------

def psnr(ref, img):
    mse = sum((p[c] - q[c]) ** 2 for p, q in zip(ref, img) for c in range(3)) / (3 * len(ref))
    return 10 * math.log10(1 / max(mse, 1e-20))


def std(v):
    m = sum(v) / len(v)
    return math.sqrt(sum((x - m) ** 2 for x in v) / len(v))


def g2_patches(w, h, margin=4):
    """Chỉ số pixel bên trong 8 mảng phẳng nửa dưới của `syn_noise.synthetic`."""
    out = []
    for p in range(8):
        x0, x1 = -(-p * w // 8), -(-(p + 1) * w // 8)
        out.append([y * w + x for y in range(h // 2 + margin, h - margin)
                    for x in range(x0 + margin, x1 - margin)])
    return out


def chroma_and_mean(noisy, out, patches):
    """(giảm std C₁/C₂ nhỏ nhất %, lệch trung bình patch lớn nhất %) trên các patch phẳng."""
    red, shift = 100.0, 0.0
    for idx in patches:
        for c in (1, 2):
            s_in = std([to_opp(noisy[i], WB)[c] for i in idx])
            s_out = std([to_opp(out[i], WB)[c] for i in idx])
            red = min(red, 100 * (1 - s_out / s_in))
        for c in range(3):
            m_in = sum(noisy[i][c] for i in idx) / len(idx)
            m_out = sum(out[i][c] for i in idx) / len(idx)
            shift = max(shift, 100 * abs(m_out - m_in) / m_in)
    return red, shift


def texture_ratio(clean, out, w, h):
    """std(Y − c₂(Y)) đầu ra / ảnh sạch: < 1 ⇒ mất vân, > 1 ⇒ còn nhiễu."""
    def fine(img):
        y = [to_opp(px, WB)[0] for px in img]
        det, _ = decompose(y, w, h, 2)
        return std([a + b for a, b in zip(*det)])
    return fine(out) / fine(clean)


# ---------- sweep khử nhiễu ----------

def dn_combos():
    combos = [("base", {})]
    combos += [(f"k_y={v}", {"k_y": v}) for v in (2.0, 2.5, 3.5, 4.0)]
    combos += [(f"k_c={v}", {"k_c": v}) for v in (2.0, 3.0, 4.0, 6.0)]
    combos += [(f"g={g}", {"g": g}) for g in ((1, 1, 1, 1), (1, .6, .3, .1), (1, .9, .7, .5))]
    combos += [(f"h={h}", {"h": h}) for h in ((1, 1, .8, .6), (1.2, 1.2, 1, 1))]
    combos += [(f"r_max={v}", {"r_max": v}) for v in (0.3, 0.7)]
    return [(name, {**BASE_DN, **over}) for name, over in combos]


def sweep_denoise(w, h, clean_g2, seed):
    print("## 1. N04N — TC-GOLD-DET-001 với từng bộ hằng (luma 50, chroma 50, luma_detail 50)\n")
    print("Một tham số đổi so với `base` (dn-v1.1). ΔPSNR (dB) so ảnh nhiễu; C↓ = giảm std "
          "C₁/C₂ nhỏ nhất trên 8 patch phẳng (%); μΔ = lệch trung bình patch lớn nhất (%); "
          "tex = năng lượng chi tiết mịn Y so ảnh sạch (1 = giữ nguyên).\n")
    scenes = [("G2", clean_g2 or scene_g2(w, h, None)),
              ("G3", scene_g3(w, h, random.Random(seed + 3))),
              ("G4", scene_g4(w, h, random.Random(seed + 4)))]
    patches = g2_patches(w, h)
    rows = {}
    for iso, a, b in syn_noise.ISO_AB:
        for sname, clean in scenes:
            noisy = add_noise(clean, a, b, random.Random(seed * 100003 + iso))
            prep = Prepared(noisy, w, h, (a, a, a), (b, b, b))
            p_in = psnr(clean, noisy)
            for name, k in dn_combos():
                out = prep.apply(k, 50, 50, 50)
                r = {"dpsnr": psnr(clean, out) - p_in, "tex": texture_ratio(clean, out, w, h)}
                if sname == "G2" and not clean_g2:
                    r["c_red"], r["mu"] = chroma_and_mean(noisy, out, patches)
                rows[(iso, sname, name)] = r
    for iso, _, _ in syn_noise.ISO_AB:
        print(f"### ISO {iso}\n")
        print("| bộ hằng | G2 ΔPSNR | G2 C↓ % | G2 μΔ % | G3 ΔPSNR | G3 tex | G4 ΔPSNR | G4 tex |")
        print("|---|---|---|---|---|---|---|---|")
        for name, _ in dn_combos():
            g2, g3, g4 = (rows[(iso, s, name)] for s in ("G2", "G3", "G4"))
            c = f"{g2['c_red']:.1f} | {g2['mu']:.2f}" if "c_red" in g2 else "– | –"
            print(f"| {name} | {g2['dpsnr']:+.2f} | {c} | {g3['dpsnr']:+.2f} | {g3['tex']:.2f} "
                  f"| {g4['dpsnr']:+.2f} | {g4['tex']:.2f} |")
        print()
    return rows


def level_factor(w, h, seed):
    """Đo std nhiễu sau box 2×2 (pyramid P11) theo mức L, so 0,5^L (plan §2.6)."""
    print("## 2. LEVEL_NOISE_FACTOR (box 2×2, nhiễu Poisson-Gauss ISO 6400 trên phẳng 0,2)\n")
    _, a, b = syn_noise.ISO_AB[3]
    rng = random.Random(seed)
    p = [a * syn_noise.poisson(0.2 / a, rng) + rng.gauss(0, math.sqrt(b)) for _ in range(w * h)]
    s0 = std(p)
    print("| L | std/std₀ | 0,5^L |\n|---|---|---|")
    for lvl in range(1, 4):
        w, h = w // 2, h // 2
        p = [(p[2 * y * 2 * w + 2 * x] + p[2 * y * 2 * w + 2 * x + 1] + p[(2 * y + 1) * 2 * w + 2 * x]
              + p[(2 * y + 1) * 2 * w + 2 * x + 1]) / 4 for y in range(h) for x in range(w)]
        print(f"| {lvl} | {std(p) / s0:.4f} | {0.5 ** lvl:.4f} |")
    print("\nNhiễu trắng (chưa demosaic): hệ số đo = 0,5/mức. Nhiễu sau demosaic tương quan "
          "không gian ⇒ hệ số thật > 0,5 — cần đo lại trên G2 thật sau N04.\n")


# ---------- N10D (plan §2.7) ----------

DRT_C, DRT_GREY, DRT_YMAX = 1.4, 0.1845, 1 - 1 / 1024
DRT_K = DRT_GREY ** (DRT_C - 1) * (1 - DRT_GREY)


def srgb_enc(y):
    return 12.92 * y if y <= 0.0031308 else 1.055 * y ** (1 / 2.4) - 0.055


def srgb_dec(e):
    return e / 12.92 if e <= 0.04045 else ((e + 0.055) / 1.055) ** 2.4


def drt_t(v):
    xc = max(v, 1e-20) ** DRT_C
    return xc / (xc + DRT_K)


def drt_t_inv(y):
    return (DRT_K * y / (1 - y)) ** (1 / DRT_C)


V_MAX = drt_t_inv(DRT_YMAX)
PSI = {
    "DRT": (lambda y: srgb_enc(min(drt_t(min(max(y, 0.0), V_MAX)), DRT_YMAX)),
            lambda p: drt_t_inv(min(srgb_dec(min(max(p, 0.0), 1.0)), DRT_YMAX))),
    "sRGB": (lambda y: srgb_enc(max(y, 0.0)), lambda p: srgb_dec(min(max(p, 0.0), 1.0))),
}


def gauss_kernel(sigma):
    r = math.ceil(3 * sigma)
    k = [math.exp(-0.5 * (o / sigma) ** 2) for o in range(-r, r + 1)]
    s = sum(k)
    return r, [v / s for v in k]


def gauss2(p, w, h, sigma):
    r, k = gauss_kernel(sigma)
    tmp = [sum(k[o + r] * p[y * w + mirror(x + o, w)] for o in range(-r, r + 1))
           for y in range(h) for x in range(w)]
    return [sum(k[o + r] * tmp[mirror(y + o, h) * w + x] for o in range(-r, r + 1))
            for y in range(h) for x in range(w)]


def sharpen(lum, w, h, s, amount, detail, mask, psi, sigma=1.0):
    """N10D trên ảnh xám (luma tuyến tính) — trả luma sau `g·x`."""
    enc, dec = psi
    k = s["k100"] * amount / 100
    tau = s["tau0"] + s["tau1"] * (detail / 100) ** 2
    t = s["t0"] + s["t1"] * (mask / 100) ** 2
    mu = min(1.0, mask / s["ramp"])
    p = [enc(v) for v in lum]
    low = gauss2(p, w, h, sigma)
    m = [1.0] * (w * h)
    if mu > 0:
        g1 = gauss2(p, w, h, 1.0)
        for y in range(h):
            for x in range(w):
                def at(dx, dy):
                    return g1[mirror(y + dy, h) * w + mirror(x + dx, w)]
                gx = at(1, -1) - at(-1, -1) + 2 * (at(1, 0) - at(-1, 0)) + at(1, 1) - at(-1, 1)
                gy = at(-1, 1) - at(-1, -1) + 2 * (at(0, 1) - at(0, -1)) + at(1, 1) - at(1, -1)
                ss = min(max((math.hypot(gx, gy) / 8 - 0.5 * t) / t, 0.0), 1.0)
                m[y * w + x] = 1 - mu * (1 - ss * ss * (3 - 2 * ss))
    out = []
    for i, v in enumerate(lum):
        d = p[i] - low[i]
        d = d / math.sqrt(1 + (d / tau) ** 2)
        base = dec(p[i])
        g = 1.0 if base <= 1e-6 else min(max(dec(p[i] + k * m[i] * d) / base, 0.25), 4.0)
        out.append(v * g)
    return out


def lstar(y):
    return 116 * y ** (1 / 3) - 16


def edge_metrics(s, psi, mask=0, w=64, h=8):
    """REQ-P09-09: cạnh 0,1 → 0,4 mờ σ = 1; amount 60, radius 1, detail 25."""
    step = [0.1 if x < w // 2 else 0.4 for _ in range(h) for x in range(w)]
    img = gauss2(step, w, h, 1.0)
    out = sharpen(img, w, h, s, 60, 25, mask, PSI[psi])
    row_in, row = img[(h // 2) * w:(h // 2 + 1) * w], out[(h // 2) * w:(h // 2 + 1) * w]
    over, width = 0.0, 0
    for side, plateau, sign in ((row[:w // 2], 0.1, -1), (row[w // 2:], 0.4, 1)):
        o = [sign * (lstar(v) - lstar(plateau)) for v in side]
        over, width = max(over, max(o)), max(width, sum(1 for v in o if v > 0.5))
    enc = PSI[psi][0]

    def acut(r):
        return max(abs(enc(r[i + 1]) - enc(r[i])) for i in range(len(r) - 1))
    return over, width, acut(row) / acut(row_in)


def flat_gain(s, psi, noise_std, w=64, h=16, seed=7):
    """std vùng phẳng 0,18 + nhiễu Gauss sau N10D mask 100, so đầu vào (AC-P09-05: ≤ +2 %)."""
    rng = random.Random(seed)
    flat = [0.18 + rng.gauss(0, noise_std) for _ in range(w * h)]
    return std(sharpen(flat, w, h, s, 60, 25, 100, PSI[psi])) / std(flat)


def sweep_sharpen():
    print("## 3. N10D — cạnh REQ-P09-09 (amount 60, radius 1, detail 25, mask 0)\n")
    print("Ψ = DRT v1 + OETF sRGB (P06, đúng plan §2.7); cột sRGB = Ψ thay thế cũ của "
          "T-P09-05. Đạt khi overshoot ≤ 3 ΔL*, rộng ≤ 3 px, acutance ≥ ×1,25.\n")
    print("| k/100 | τ₀ | τ₁ | τ (detail 25) | DRT overshoot ΔL* | rộng px | acutance | "
          "sRGB acutance |")
    print("|---|---|---|---|---|---|---|---|")
    for k100 in (1.5, 2.0, 2.5):
        for tau0 in (0.005, 0.01, 0.02, 0.04):
            for tau1 in (0.045, 0.1):
                s = {**BASE_SH, "k100": k100, "tau0": tau0, "tau1": tau1}
                over, width, ac = edge_metrics(s, "DRT")
                ac_srgb = edge_metrics(s, "sRGB")[2]
                ok = "✅" if over <= 3 and width <= 3 and ac >= 1.25 else ""
                print(f"| {k100} | {tau0} | {tau1} | {tau0 + tau1 / 16:.4f} | {over:.2f} | "
                      f"{width} | ×{ac:.3f} {ok} | ×{ac_srgb:.3f} |")
    print("\n## 4. N10D Masking — mask 100 (amount 60, detail 25, Ψ = DRT)\n")
    print("flat = std vùng phẳng 0,18 sau/ trước (≤ 1,02); nhiễu σ 0,0012 (test T-P09-05) và "
          "0,0136 (ISO 3200 tại 0,18). edge = acutance cạnh REQ-P09-09 khi mask 100.\n")
    print("| t₀ | t₁ | t (mask 100) | flat σ 0,0012 | flat σ 0,0136 | edge acutance |")
    print("|---|---|---|---|---|---|")
    for t0 in (0.002, 0.004, 0.008):
        for t1 in (0.028, 0.056, 0.1):
            s = {**BASE_SH, "t0": t0, "t1": t1}
            print(f"| {t0} | {t1} | {t0 + t1:.3f} | {flat_gain(s, 'DRT', 0.0012):.3f} | "
                  f"{flat_gain(s, 'DRT', 0.0136):.3f} | ×{edge_metrics(s, 'DRT', 100)[2]:.3f} |")
    print()


def selfcheck():
    """Đối lập khả nghịch, à trous tái tạo chính xác, chroma = luma = 0 ⇒ đồng nhất."""
    px = [0.3, 0.5, 0.1]
    assert all(abs(a - b) < 1e-12 for a, b in zip(from_opp(to_opp(px, WB), WB), px))
    rng = random.Random(0)
    w, h = 9, 7
    p = [rng.random() for _ in range(w * h)]
    det, res = decompose(p, w, h, 4)
    assert all(abs(sum(v) - x) < 1e-12 for v, x in zip(zip(*det, res), p))
    img = [[rng.random() for _ in range(3)] for _ in range(w * h)]
    assert Prepared(img, w, h, (1e-3,) * 3, (1e-5,) * 3).apply(BASE_DN, 0, 0, 50) == img


def main():
    selfcheck()
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--size", default="512x256", help="WxH cho cảnh tổng hợp (mặc định như syn_noise)")
    ap.add_argument("--clean", help="PFM sạch thay G2 tổng hợp (vd. G2 ISO 100 giảm 4×)")
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--skip-denoise", action="store_true")
    args = ap.parse_args()
    w, h = map(int, args.size.lower().split("x"))
    if w < 96 or h < 32:  # mỗi patch G2 (w/8 × h/2) phải còn pixel sau lề 4 px
        ap.error("--size tối thiểu 96x32")
    clean = None
    if args.clean:
        w, h, px = syn_noise.read_pfm(args.clean)
        clean = [list(px[i:i + 3]) for i in range(0, len(px), 3)]
    t0 = time.time()
    print(f"# S-P09-1 — báo cáo quét hằng số ({w}×{h}, seed {args.seed})\n")
    if not args.skip_denoise:
        sweep_denoise(w, h, clean, args.seed)
    level_factor(256, 256, args.seed)
    sweep_sharpen()
    print(f"_Thời gian chạy: {time.time() - t0:.0f} s_")


if __name__ == "__main__":
    main()
