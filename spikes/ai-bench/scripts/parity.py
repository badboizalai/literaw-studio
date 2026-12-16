"""Dev-only (SPEC-F03 T-F03-02/04): TFLite reference vs ONNX (fp32/fp16) parity + reference dump for the Rust harness.
Run: python -I parity.py --models-dir <dir> --onnx-dir <dir> --image <png/jpg> --ref-out <dir>
Metrics: landmark NME (normalised by inter-ocular distance from TFLite), per-class mask IoU, raw max-abs diff.
Pre-processing here is the *reference* implementation; the Rust harness has its own and is checked against it."""
import argparse, json, math, pathlib, sys, warnings
import numpy as np
from PIL import Image, ImageEnhance
warnings.filterwarnings("ignore")
import tensorflow as tf
import onnxruntime as ort

def anchors():
    a = []
    for stride, per in ((8, 2), (16, 6)):
        n = 128 // stride
        for y in range(n):
            for x in range(n):
                for _ in range(per): a.append(((x + .5) / n, (y + .5) / n))
    return np.array(a, np.float32)  # 896x2, fixed anchor size 1

def sig(x): return 1 / (1 + np.exp(-np.clip(x, -100, 100)))

def letterbox(im, size):
    w, h = im.size; s = size / max(w, h); nw, nh = round(w * s), round(h * s)
    out = Image.new("RGB", (size, size)); ox, oy = (size - nw) // 2, (size - nh) // 2
    out.paste(im.resize((nw, nh), Image.BILINEAR), (ox, oy)); return out, (ox / size, oy / size, nw / size, nh / size)

def run_tflite(path, x):
    it = tf.lite.Interpreter(path); it.allocate_tensors()
    it.set_tensor(it.get_input_details()[0]["index"], x); it.invoke()
    return [it.get_tensor(d["index"]).copy() for d in it.get_output_details()]

def detect(reg, cls, lb):
    sc = sig(cls[0, :, 0]); i = int(np.argmax(sc)); A = anchors()[i]; r = reg[0, i]
    cx = r[0] / 128 + A[0]; cy = r[1] / 128 + A[1]; w = r[2] / 128; h = r[3] / 128
    kp = np.array([[r[4 + 2 * k] / 128 + A[0], r[5 + 2 * k] / 128 + A[1]] for k in range(6)])
    ox, oy, lw, lh = lb  # undo letterbox -> normalised image coords
    f = lambda x, y: ((x - ox) / lw, (y - oy) / lh)
    cx, cy = f(cx, cy); w /= lw; h /= lh; kp = np.array([f(*p) for p in kp])
    return float(sc[i]), (cx, cy, w, h), kp

def roi_crop(im, box, kp, scale=1.5):
    W, H = im.size; cx, cy, w, h = box
    rot = 0 - math.atan2(-((kp[1][1] - kp[0][1]) * H), (kp[1][0] - kp[0][0]) * W)
    rot = rot - 2 * math.pi * math.floor((rot + math.pi) / (2 * math.pi))
    side = max(w * W, h * H) * scale
    c, s = math.cos(rot), math.sin(rot)
    # output (u,v) in [0,256) -> source px; PIL wants inverse (output->input) coefficients
    k = side / 256
    a, b = k * c, -k * s; d, e = k * s, k * c
    cxp, cyp = cx * W, cy * H
    c0 = cxp - 128 * a - 128 * b; f0 = cyp - 128 * d - 128 * e
    crop = im.transform((256, 256), Image.AFFINE, (a, b, c0, d, e, f0), Image.BILINEAR)
    return crop, (a, b, c0, d, e, f0)

def nme(a, b):
    a = a.reshape(-1, 3)[:, :2]; b = b.reshape(-1, 3)[:, :2]
    iod = np.linalg.norm((b[33] + b[133]) / 2 - (b[362] + b[263]) / 2)
    return float(np.mean(np.linalg.norm(a - b, axis=1)) / iod)

def iou_per_class(a, b, n=6):
    out = []
    for c in range(n):
        A = a == c; B = b == c; u = (A | B).sum(); out.append(float((A & B).sum() / u) if u else 1.0)
    return out, [float((b == c).mean()) for c in range(n)]

def variants(im):
    W, H = im.size; v = {"orig": im, "rot_p30": im.rotate(30, Image.BILINEAR), "rot_m30": im.rotate(-30, Image.BILINEAR),
         "flip": im.transpose(Image.FLIP_LEFT_RIGHT),
         "backlit_dark": Image.eval(im, lambda p: int(255 * (p / 255) ** 2.2)),
         "lowcontrast_bright": ImageEnhance.Contrast(ImageEnhance.Brightness(im).enhance(1.4)).enhance(0.5),
         "face_closeup": im.crop((120, 0, 120 + 260, 260)).resize((512, 512), Image.BICUBIC)}
    can = Image.new("RGB", (1024, 768), (60, 60, 60)); can.paste(im, (400, 200)); v["small_in_wide"] = can
    return v

def main():
    ap = argparse.ArgumentParser()
    for k in ("models-dir", "onnx-dir", "image", "ref-out"): ap.add_argument("--" + k, required=True)
    a = ap.parse_args()
    md, od, ro = pathlib.Path(a.models_dir), pathlib.Path(a.onnx_dir), pathlib.Path(a.ref_out)
    ro.mkdir(parents=True, exist_ok=True)
    T = {"det": str(md / "task/face_detector.tflite"), "lm": str(md / "task/face_landmarks_detector.tflite"),
         "sel": str(md / "official/selfie_multiclass_256x256.tflite")}
    O = {}
    for prec in ("fp32", "fp16"):
        for k, n in (("det", "face_detector"), ("lm", "face_landmarks"), ("sel", "selfie_multiclass_256x256")):
            O[(k, prec)] = ort.InferenceSession(str(od / f"{n}.{prec}.onnx"), providers=["CPUExecutionProvider"])
    im0 = Image.open(a.image).convert("RGB")
    rows = []; index = []
    for vn, im in variants(im0).items():
        im.save(ro / f"{vn}.png")
        lbim, lb = letterbox(im, 128)
        x_det = (np.asarray(lbim, np.float32)[None] - 127.5) / 127.5
        reg, cls = run_tflite(T["det"], x_det)
        score, box, kp = detect(reg, cls, lb)
        row = {"variant": vn, "det_score": round(score, 4), "ok": score > 0.5}
        for prec in ("fp32", "fp16"):
            r2 = O[("det", prec)].run(None, {O[("det", prec)].get_inputs()[0].name: x_det})
            row[f"det_maxabs_{prec}"] = float(max(np.abs(r2[0] - reg).max(), np.abs(r2[1] - cls).max()))
            s2, b2, _ = detect(r2[0], r2[1], lb)
            row[f"det_box_dcenter_{prec}"] = float(np.hypot(b2[0] - box[0], b2[1] - box[1]))
        if score > 0.5:
            crop, M = roi_crop(im, box, kp); x_lm = np.asarray(crop, np.float32)[None] / 255.0
            lm = run_tflite(T["lm"], x_lm)
            row["face_flag"] = float(lm[1].ravel()[0])
            for prec in ("fp32", "fp16"):
                s = O[("lm", prec)]; r2 = s.run(None, {s.get_inputs()[0].name: x_lm})
                row[f"lm_nme_{prec}_vs_tflite"] = nme(r2[0], lm[0]); row[f"lm_maxabs_{prec}"] = float(np.abs(r2[0] - lm[0]).max())
            s32 = O[("lm", "fp32")].run(None, {O[("lm", "fp32")].get_inputs()[0].name: x_lm})
            s16 = O[("lm", "fp16")].run(None, {O[("lm", "fp16")].get_inputs()[0].name: x_lm})
            row["lm_nme_fp16_vs_fp32"] = nme(s16[0], s32[0])
            crop.save(ro / f"{vn}.lmcrop.png")
            x_lm.tofile(ro / f"{vn}.lm_in.f32"); lm[0].astype(np.float32).tofile(ro / f"{vn}.lm_out.f32")
        x_sel = (np.asarray(im.resize((256, 256), Image.BILINEAR), np.float32)[None]) / 255.0
        sel = run_tflite(T["sel"], x_sel)[0]; ref_arg = sel[0].argmax(-1)
        o32 = O[("sel", "fp32")].run(None, {O[("sel", "fp32")].get_inputs()[0].name: x_sel})[0]
        o16 = O[("sel", "fp16")].run(None, {O[("sel", "fp16")].get_inputs()[0].name: x_sel})[0]
        i32, area = iou_per_class(o32[0].argmax(-1), ref_arg); i16, _ = iou_per_class(o16[0].argmax(-1), o32[0].argmax(-1))
        row.update(sel_maxabs_fp32=float(np.abs(o32 - sel).max()), sel_maxabs_fp16=float(np.abs(o16 - sel).max()),
                   sel_iou_fp32_vs_tflite=i32, sel_iou_fp16_vs_fp32=i16, sel_area=area)
        x_det.astype(np.float32).tofile(ro / f"{vn}.det_in.f32"); reg.tofile(ro / f"{vn}.det_reg.f32"); cls.tofile(ro / f"{vn}.det_cls.f32")
        x_sel.astype(np.float32).tofile(ro / f"{vn}.sel_in.f32"); sel.astype(np.float32).tofile(ro / f"{vn}.sel_out.f32")
        rows.append(row); index.append(vn)
    (ro / "index.json").write_text(json.dumps(index))
    (ro / "parity_report.json").write_text(json.dumps(rows, indent=1))
    print(json.dumps(rows, indent=1))

if __name__ == "__main__":
    main()
