"""Rebuild every derived file of models.lock.json from the fetched upstream files.

python -I convert.py --lock models/models.lock.json --work <dir used by fetch_upstream.py>
.task entries are byte-reproducible and checked by sha256. ONNX output is not (embedded names/paths),
so parity.py compares it numerically instead.
"""

import argparse
import pathlib
import subprocess
import sys
import zipfile

sys.path.append(str(pathlib.Path(__file__).resolve().parent))  # -I leaves the script dir out
from fetch_upstream import load_lock, verify  # noqa: E402
from fp16 import to_fp16  # noqa: E402

OPSET = 17


def tflite_to_onnx(src, dst):
    import onnx

    subprocess.run(
        [sys.executable, "-I", "-m", "tf2onnx.convert", "--tflite", str(src), "--output", str(dst), "--opset", str(OPSET)],
        check=True,
    )
    model = onnx.load(dst)
    # tf2onnx emits a 0 batch dim for the landmark model.
    for value in [*model.graph.input, *model.graph.output]:
        dims = value.type.tensor_type.shape.dim
        if len(dims) and dims[0].dim_value == 0:
            dims[0].dim_value = 1
    onnx.checker.check_model(model)
    onnx.save(model, dst)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--lock", required=True)
    ap.add_argument("--work", required=True, type=pathlib.Path)
    args = ap.parse_args()
    for model in load_lock(args.lock)["models"]:
        root = args.work / model["id"]
        for f in model["files"]:
            parent = f.get("derived_from")
            if parent is None:
                continue
            src, dst = root / parent, root / f["name"]
            if parent.endswith(".task"):
                with zipfile.ZipFile(src) as task:
                    if task.getinfo(f["name"]).file_size != f["size"]:
                        raise SystemExit(f"{f['name']}: size in {parent} differs from the lock")
                    dst.write_bytes(task.read(f["name"]))
                verify(dst, f)
            elif parent.endswith(".tflite") and f["precision"] == "fp32":
                tflite_to_onnx(src, dst)
            elif parent.endswith(".onnx") and f["precision"] == "fp16":
                to_fp16(src, dst)
            else:
                raise SystemExit(f"{f['name']}: no conversion from {parent}")
            print(f"OK {model['id']}/{f['name']}")


if __name__ == "__main__":
    main()
