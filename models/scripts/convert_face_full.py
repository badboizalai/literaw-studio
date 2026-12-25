"""Convert MediaPipe BlazeFace full-range (sparse, 192x192, 2304 anchors) to ONNX and check parity.

SPEC-M03 Q4 / T-M03-09: evaluation-only script (`dev_only: true`, `ship: false`). Never ships in 1.0.

Usage:
  python -I models/scripts/convert_face_full.py --self-test
  python -I models/scripts/convert_face_full.py \\
      --tflite /path/to/face_detection_full_range_sparse.tflite \\
      --out /tmp/face-full-eval [--fp16] [--dynamic-batch] [--emit-lock]
"""

import argparse
import json
import math
import pathlib
import subprocess
import sys

sys.path.append(str(pathlib.Path(__file__).resolve().parent))  # -I leaves the script dir out
from canary import run_onnx  # noqa: E402
from fetch_upstream import sha256  # noqa: E402
from fp16 import to_fp16  # noqa: E402
from parity import check, run_tflite  # noqa: E402

MODEL_ID = "mediapipe-face-detector-full"
INPUT_SIZE = 192
STRIDE = 4
GRID = INPUT_SIZE // STRIDE  # 48
ANCHOR_COUNT = GRID * GRID  # 2304
OPSET = 17
DEFAULT_SEED = 3003
DEFAULT_TOL_FP32 = 0.1
DEFAULT_TOL_FP16 = 4.0


def ssd_anchors_full_range():
    """2304 normalized (cx, cy) anchors for BlazeFace full-range (MediaPipe 79bd85e, Apache-2.0).

    Parameters from face_detection_full_range.pbtxt:
      input=192, num_layers=1, strides=[4], anchor_offset=0.5, aspect_ratios=[1.0],
      fixed_anchor_size=true, interpolated_scale_aspect_ratio=0.0 -> 48x48x1 = 2304 anchors.
    """
    anchors = []
    for y in range(GRID):
        cy = (y + 0.5) / GRID
        for x in range(GRID):
            cx = (x + 0.5) / GRID
            anchors.append((cx, cy))
    return anchors


def _sigmoid(logit):
    if math.isnan(logit):
        return float("nan")
    clamped = max(-100.0, min(100.0, float(logit)))
    return 1.0 / (1.0 + math.exp(-clamped))


def decode_blazeface_full(regressors, scores, anchors, thr=0.5):
    """Decode [N, 16] regressors and [N] logits into normalized boxes + 6 keypoints."""
    size = float(INPUT_SIZE)
    out = []
    for row, logit, (ax, ay) in zip(regressors, scores, anchors):
        if len(row) != 16:
            raise ValueError(f"expected 16 regressor values, got {len(row)}")
        score = _sigmoid(logit)
        if not (all(math.isfinite(v) for v in row) and row[2] >= 0.0 and row[3] >= 0.0 and score >= thr):
            continue
        cx = row[0] / size + ax
        cy = row[1] / size + ay
        w = row[2] / size
        h = row[3] / size
        kps = [(row[4 + 2 * k] / size + ax, row[5 + 2 * k] / size + ay) for k in range(6)]
        out.append({"bbox": (cx - w / 2.0, cy - h / 2.0, w, h), "score": score, "keypoints": kps})
    return out


def box_iou(a, b):
    """IoU for (x, y, w, h) boxes."""
    iw = min(a[0] + a[2], b[0] + b[2]) - max(a[0], b[0])
    ih = min(a[1] + a[3], b[1] + b[3]) - max(a[1], b[1])
    inter = max(0.0, iw) * max(0.0, ih)
    denom = a[2] * a[3] + b[2] * b[3] - inter
    return 0.0 if denom <= 0.0 else inter / denom


def convert_tflite_to_onnx(src, dst, dynamic_batch=False):
    """Convert TFLite full-range detector to ONNX fp32 (opset 17)."""
    import onnx

    subprocess.run(
        [
            sys.executable,
            "-I",
            "-m",
            "tf2onnx.convert",
            "--tflite",
            str(src),
            "--output",
            str(dst),
            "--opset",
            str(OPSET),
        ],
        check=True,
    )
    model = onnx.load(dst)
    for value in [*model.graph.input, *model.graph.output]:
        dims = value.type.tensor_type.shape.dim
        if not dims:
            continue
        if dynamic_batch:
            dims[0].ClearField("dim_value")
            dims[0].dim_param = "batch"
        elif dims[0].dim_value == 0:
            dims[0].dim_value = 1
    onnx.checker.check_model(model)
    onnx.save(model, dst)
    return model


def inspect_onnx_io(model):
    """Extract input/output tensor names and shapes for lock metadata."""

    def dims_of(v):
        out = []
        for d in v.type.tensor_type.shape.dim:
            out.append(int(d.dim_value) if d.dim_value > 0 else -1)
        return out

    inputs = [
        {"name": v.name, "shape": dims_of(v), "dtype": "f32", "layout": "nhwc"}
        for v in model.graph.input
    ]
    outputs = [
        {"name": v.name, "shape": dims_of(v), "dtype": "f32", "layout": "flat"}
        for v in model.graph.output
    ]
    return inputs, outputs


def build_dev_only_lock_snippet(tflite_path, fp32_path, fp16_path, inputs, outputs, seed, tol_fp32):
    """Build a dev_only=true, ship=false lock entry snippet (SPEC-M03 Q4)."""
    files = [
        {
            "name": tflite_path.name,
            "sha256": sha256(tflite_path),
            "size": tflite_path.stat().st_size,
            "format": "tflite",
            "precision": "fp32",
        },
        {
            "name": fp32_path.name,
            "sha256": sha256(fp32_path),
            "size": fp32_path.stat().st_size,
            "format": "onnx",
            "precision": "fp32",
            "derived_from": tflite_path.name,
            "conversion": f"python -I models/scripts/convert_face_full.py --opset {OPSET}",
            "bundled": False,
        },
    ]
    if fp16_path is not None and fp16_path.exists():
        files.append(
            {
                "name": fp16_path.name,
                "sha256": sha256(fp16_path),
                "size": fp16_path.stat().st_size,
                "format": "onnx",
                "precision": "fp16",
                "derived_from": fp32_path.name,
                "conversion": "onnxconverter-common float16.convert_float_to_float16(keep_io_types=True)",
                "bundled": False,
            }
        )
    return {
        "id": MODEL_ID,
        "version": "0.1.0-eval",
        "task": "face_detection",
        "verdict": "YELLOW",
        "commercial": "conditional",
        "pre_post_impl": "m03.blazeface_full@1",
        "io": {
            "inputs": inputs,
            "outputs": outputs,
            "norm": "rgb_m11",
            "color": "srgb8",
            "canary": {"seed": seed, "tol_max_abs": tol_fp32},
        },
        "files": files,
        "ship": False,
        "dev_only": True,
        "revoked": False,
        "spec_refs": ["SPEC-M03"],
        "notes": "dev_only evaluation entry (SPEC-M03 Q4). Never ship in 1.0 without Legal + CHG.",
    }


def self_test():
    """Stdlib-only self-test for full-range anchors, decode, IoU, and dev_only guardrail."""
    anchors = ssd_anchors_full_range()
    assert len(anchors) == ANCHOR_COUNT == 2304, len(anchors)
    assert abs(anchors[0][0] - 0.5 / 48.0) <= 1e-12
    assert abs(anchors[0][1] - 0.5 / 48.0) <= 1e-12
    assert abs(anchors[47][0] - 47.5 / 48.0) <= 1e-12
    assert abs(anchors[48][1] - 1.5 / 48.0) <= 1e-12
    assert abs(anchors[-1][0] - 47.5 / 48.0) <= 1e-12
    assert abs(anchors[-1][1] - 47.5 / 48.0) <= 1e-12

    # Decode synthetic face at anchor 0: +19.2 px x, -9.6 px y, 38.4x19.2 px on 192x192.
    row = [19.2, -9.6, 38.4, 19.2] + [0.0] * 12
    decoded = decode_blazeface_full([row, [0.0] * 16], [0.0, -5.0], anchors[:2], thr=0.5)
    assert len(decoded) == 1
    bx, by, bw, bh = decoded[0]["bbox"]
    assert abs(bw - 0.2) <= 1e-6 and abs(bh - 0.1) <= 1e-6
    assert abs(bx - (anchors[0][0] + 0.1 - 0.1)) <= 1e-6
    assert abs(by - (anchors[0][1] - 0.05 - 0.05)) <= 1e-6
    assert abs(decoded[0]["score"] - 0.5) <= 1e-6
    # Reject NaN and negative sizes.
    assert decode_blazeface_full([[0.0, 0.0, -1.0, 10.0] + [0.0] * 12], [5.0], anchors[:1]) == []
    assert decode_blazeface_full([[0.0, 0.0, 10.0, 10.0] + [0.0] * 12], [float("nan")], anchors[:1]) == []
    assert abs(box_iou((0.0, 0.0, 1.0, 1.0), (0.5, 0.0, 1.0, 1.0)) - (1.0 / 3.0)) <= 1e-6
    print("OK convert_face_full self-test (2304 anchors, decode, IoU)")


def main():
    ap = argparse.ArgumentParser(description="Convert and check BlazeFace full-range (Q4 eval).")
    ap.add_argument("--tflite", type=pathlib.Path, help="Path to face_detection_full_range_sparse.tflite")
    ap.add_argument("--out", type=pathlib.Path, help="Output directory for ONNX artifacts")
    ap.add_argument("--fp16", action="store_true", help="Also export fp16 ONNX (keep_io_types=True)")
    ap.add_argument("--dynamic-batch", action="store_true", help="Use dynamic batch dim (-1)")
    ap.add_argument("--seed", type=int, default=DEFAULT_SEED)
    ap.add_argument("--tol-fp32", type=float, default=DEFAULT_TOL_FP32)
    ap.add_argument("--tol-fp16", type=float, default=DEFAULT_TOL_FP16)
    ap.add_argument("--emit-lock", action="store_true", help="Print dev_only lock snippet JSON")
    ap.add_argument("--self-test", action="store_true", help="Run stdlib-only self-test")
    args = ap.parse_args()

    if args.self_test:
        return self_test()
    if not (args.tflite and args.out):
        ap.error("--tflite and --out are required (or pass --self-test)")

    args.out.mkdir(parents=True, exist_ok=True)
    fp32_path = args.out / "face_detector_full.fp32.onnx"
    fp16_path = args.out / "face_detector_full.fp16.onnx" if args.fp16 else None

    model = convert_tflite_to_onnx(args.tflite, fp32_path, dynamic_batch=args.dynamic_batch)
    inputs, outputs = inspect_onnx_io(model)

    ref = run_tflite(args.tflite, args.seed)
    ok = check(f"{MODEL_ID}/fp32 vs TFLite", run_onnx(fp32_path, args.seed), ref, args.tol_fp32)
    if fp16_path is not None:
        to_fp16(fp32_path, fp16_path)
        ok &= check(f"{MODEL_ID}/fp16 vs TFLite", run_onnx(fp16_path, args.seed), ref, args.tol_fp16)

    if args.emit_lock:
        snippet = build_dev_only_lock_snippet(
            args.tflite, fp32_path, fp16_path, inputs, outputs, args.seed, args.tol_fp32
        )
        print(json.dumps(snippet, indent=2))

    if not ok:
        raise SystemExit("parity failed")


if __name__ == "__main__":
    main()
