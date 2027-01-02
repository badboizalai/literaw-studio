"""Numeric (not byte) comparison on the canary input (REQ-M02-24).

Each rebuilt ONNX file is compared with the pinned upstream TFLite model, and with the published
file of the lock when fetch_upstream.py found one.

python -I parity.py --lock models/models.lock.json --work <dir>
python -I parity.py --self-test        # TC-INT-AIRT-011: one changed weight must fail
"""

import argparse
import pathlib
import sys
import tempfile

sys.path.append(str(pathlib.Path(__file__).resolve().parent))  # -I leaves the script dir out
from canary import inputs, run_onnx, seed_of  # noqa: E402
from fetch_upstream import load_lock  # noqa: E402

# shortcut: used while the lock has no io.canary.tol_max_abs (v1). Set from the F03 CPU max-abs on a
# real image (fp32 0.01, fp16 1.53 on raw detector outputs); drop once the lock is v2.
DEFAULT_TOL = {"fp32": 0.05, "fp16": 4.0}
MIN_IOU = 0.98  # person mask at 0.5 (T-M04-01)


def max_abs(got, want):
    """Largest difference over all outputs; inf for a different count, shape or a NaN."""
    import numpy as np

    if len(got) != len(want) or any(a.shape != b.shape for a, b in zip(got, want)):
        return float("inf")
    worst = max(float(np.abs(a.astype(np.float64) - b).max()) for a, b in zip(got, want))
    return float("inf") if np.isnan(worst) else worst


def portrait(seed):
    """Drawn head and shoulders, 1x256x256x3. The canary noise gives an empty person mask, so IoU needs this."""
    import numpy as np

    y, x = np.mgrid[0:256, 0:256].astype(np.float32) / 256
    img = np.full((256, 256, 3), (0.75, 0.78, 0.8), np.float32) * (1.05 - 0.25 * y)[..., None]
    hair, skin = (0.12, 0.08, 0.06), (0.87, 0.68, 0.57)
    shapes = [  # centre, radii, colour
        (0.5, 0.37, 0.18, 0.22, hair),
        (0.5, 1.05, 0.38, 0.36, (0.2, 0.28, 0.5)),
        (0.5, 0.66, 0.075, 0.13, (0.74, 0.58, 0.48)),
        (0.5, 0.42, 0.14, 0.19, skin),
        (0.5, 0.25, 0.15, 0.06, hair),
        (0.5, 0.47, 0.018, 0.012, (0.65, 0.5, 0.43)),
        (0.5, 0.53, 0.045, 0.013, (0.7, 0.3, 0.3)),
    ]
    for eye in (0.445, 0.555):
        shapes += [
            (eye, 0.4, 0.027, 0.011, (0.93, 0.92, 0.9)),
            (eye, 0.4, 0.011, 0.011, (0.15, 0.1, 0.08)),
            (eye, 0.365, 0.034, 0.007, hair),
        ]
    for cx, cy, rx, ry, colour in shapes:
        img[((x - cx) / rx) ** 2 + ((y - cy) / ry) ** 2 < 1] = colour
    noise = np.random.default_rng(seed).normal(0, 0.01, img.shape)
    return np.clip(img + noise, 0, 1)[None].astype(np.float32)


def check_mask(label, got, want):
    """IoU of the person masks. An empty reference proves nothing, so it fails."""
    a, b = got > 0.5, want > 0.5
    iou = float((a & b).sum() / max((a | b).sum(), 1))
    ok = iou >= MIN_IOU and b.mean() > 0.05
    print(f"{'OK' if ok else 'FAIL'} {label}: IoU {iou:.6f} (min {MIN_IOU}), reference area {b.mean():.3f}")
    return ok


def run_tflite(path, seed, xs=None):
    from ai_edge_litert.interpreter import Interpreter

    it = Interpreter(model_path=str(path))
    it.allocate_tensors()
    specs = it.get_input_details()
    for spec, x in zip(specs, xs or inputs([[int(d) for d in s["shape"]] for s in specs], seed)):
        it.set_tensor(spec["index"], x)
    it.invoke()
    return [it.get_tensor(d["index"]).copy() for d in it.get_output_details()]


def check(label, got, want, tol):
    diff = max_abs(got, want)
    print(f"{'OK' if diff <= tol else 'FAIL'} {label}: max-abs {diff:.6g} (tol {tol:g})")
    return diff <= tol


def tflite_source(files, f):
    while f["format"] != "tflite":
        f = files[f["derived_from"]]
    return f["name"]


# TC-INT-AIRT-011
def self_test():
    import numpy as np
    from onnx import TensorProto, helper, numpy_helper, save

    def model(path, weights):
        graph = helper.make_graph(
            [helper.make_node("MatMul", ["x", "w"], ["y"])],
            "g",
            [helper.make_tensor_value_info("x", TensorProto.FLOAT, [1, 4])],
            [helper.make_tensor_value_info("y", TensorProto.FLOAT, [1, 4])],
            [numpy_helper.from_array(weights, "w")],
        )
        save(helper.make_model(graph, opset_imports=[helper.make_opsetid("", 17)], ir_version=10), path)

    with tempfile.TemporaryDirectory() as tmp:
        same, changed = pathlib.Path(tmp, "a.onnx"), pathlib.Path(tmp, "b.onnx")
        weights = np.eye(4, dtype=np.float32)
        model(same, weights)
        weights[2, 1] = 1.0
        model(changed, weights)
        reference = run_onnx(same)
        assert check("unchanged model", run_onnx(same), reference, DEFAULT_TOL["fp32"])
        assert not check("one changed weight (FAIL expected)", run_onnx(changed), reference, DEFAULT_TOL["fp32"])
    mask = np.zeros((10, 10))
    mask[:5] = 1
    assert check_mask("same mask", mask, mask)
    assert not check_mask("one row less (FAIL expected)", np.roll(mask, -1, 0) * mask, mask)
    assert not check_mask("empty masks (FAIL expected)", mask * 0, mask * 0)
    print("OK TC-INT-AIRT-011")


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
    ok, compared = True, 0
    for model in load_lock(args.lock)["models"]:
        files = {f["name"]: f for f in model["files"]}
        root, seed = args.work / model["id"], seed_of(model)
        for f in model["files"]:
            if f["format"] != "onnx":
                continue
            tol = model.get("io", {}).get("canary", {}).get("tol_max_abs", DEFAULT_TOL[f["precision"]])
            got = run_onnx(root / f["name"], seed)
            label = f"{model['id']}/{f['name']}"
            ok &= check(f"{label} vs TFLite", got, run_tflite(root / tflite_source(files, f), seed), tol)
            if model["task"] == "subject_seg":
                xs = [portrait(seed)]
                got_mask = run_onnx(root / f["name"], xs=xs)
                want_mask = run_tflite(root / tflite_source(files, f), seed, xs)
                ok &= check(f"{label} vs TFLite, portrait", got_mask, want_mask, tol)
                ok &= check_mask(f"{label} vs TFLite, portrait", got_mask[0], want_mask[0])
            published = args.work / "published" / model["id"] / f["name"]
            if published.exists():
                ok &= check(f"{label} vs published", got, run_onnx(published, seed), tol)
            compared += 1
    if not compared:
        raise SystemExit("nothing was compared")
    if not ok:
        raise SystemExit("parity failed")


if __name__ == "__main__":
    main()
