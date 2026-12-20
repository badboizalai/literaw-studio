"""Dev-only (SPEC-F03 T-F03-02): TFLite -> ONNX (fp32 + fp16) with tf2onnx, then onnx.checker.
Run:  python -I export_onnx.py --models-dir <dir with official/ and task/> --out <dir> [--fp16]
Never run inside the downloaded-model directory; outputs live outside the repo."""
import argparse, json, subprocess, sys, pathlib, zipfile, hashlib
import onnx
from onnx import TensorProto
from onnxconverter_common import float16

MODELS = {  # name -> (source tflite relative to models-dir, extra info)
    "face_detector": "task/face_detector.tflite",
    "face_landmarks": "task/face_landmarks_detector.tflite",
    "selfie_multiclass_256x256": "official/selfie_multiclass_256x256.tflite",
}
OPSET = 17

def fix_batch(m: onnx.ModelProto):
    """tf2onnx emits a 0/unknown batch dim for the landmark model; pin it to 1."""
    for vi in list(m.graph.input) + list(m.graph.output):
        d = vi.type.tensor_type.shape.dim
        if len(d) and d[0].dim_value in (0,) :
            d[0].dim_value = 1
    return m

def sha(p): return hashlib.sha256(pathlib.Path(p).read_bytes()).hexdigest()

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--models-dir", required=True); ap.add_argument("--out", required=True)
    ap.add_argument("--fp16", action="store_true"); ap.add_argument("--all", action="store_true")
    a = ap.parse_args()
    md, out = pathlib.Path(a.models_dir), pathlib.Path(a.out); out.mkdir(parents=True, exist_ok=True)
    task = md / "official/face_landmarker.task"
    (md / "task").mkdir(exist_ok=True)
    if task.exists():
        with zipfile.ZipFile(task) as z: z.extractall(md / "task")
    report = {}
    for name, rel in MODELS.items():
        f32 = out / f"{name}.fp32.onnx"
        cmd = [sys.executable, "-I", "-m", "tf2onnx.convert", "--tflite", str(md / rel), "--output", str(f32), "--opset", str(OPSET)]
        subprocess.run(cmd, check=True, capture_output=True)
        m = fix_batch(onnx.load(f32)); onnx.checker.check_model(m); onnx.save(m, f32)
        entry = {"fp32": {"sha256": sha(f32), "size": f32.stat().st_size,
                          "ops": sorted({n.op_type for n in m.graph.node}),
                          "custom_ops": sorted({n.op_type for n in m.graph.node if n.domain not in ("", "ai.onnx")})}}
        if a.fp16:
            f16 = out / f"{name}.fp16.onnx"
            m16 = float16.convert_float_to_float16(m, keep_io_types=True)
            onnx.checker.check_model(m16); onnx.save(m16, f16)
            entry["fp16"] = {"sha256": sha(f16), "size": f16.stat().st_size}
        report[name] = entry
        print(name, json.dumps(entry)[:300])
    (out / "export_report.json").write_text(json.dumps(report, indent=1))

if __name__ == "__main__":
    main()
