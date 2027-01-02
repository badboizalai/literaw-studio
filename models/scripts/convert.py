"""Rebuild every derived file of models.lock.json from the fetched upstream files.

python -I convert.py --lock models/models.lock.json --work <dir used by fetch_upstream.py>
.task entries are checked by sha256, ONNX output numerically by parity.py. ONNX output is byte-reproducible
since `canonical_names`; files pinned before that (see `conversion` in the lock) keep their old bytes.
"""

import argparse
import pathlib
import struct
import subprocess
import sys
import zipfile

sys.path.append(str(pathlib.Path(__file__).resolve().parent))  # -I leaves the script dir out
from fetch_upstream import load_lock, verify  # noqa: E402
from fp16 import to_fp16  # noqa: E402

OPSET = 17
CUSTOM_OP = "Convolution2DTransposeBias"  # MediaPipe op that tf2onnx does not know


def transpose_conv_options(src):
    """{output tensor name: (padding, stride_w, stride_h)} of every CUSTOM_OP in a TFLite file."""
    from tf2onnx.tflite.Model import Model

    model = Model.GetRootAsModel(src.read_bytes(), 0)
    graph, found = model.Subgraphs(0), {}
    for op in (graph.Operators(i) for i in range(graph.OperatorsLength())):
        if model.OperatorCodes(op.OpcodeIndex()).CustomCode() == CUSTOM_OP.encode():
            # TfLiteTransposeConvParams: three little-endian int32.
            options = struct.unpack_from("<3i", op.CustomOptionsAsNumpy().tobytes())
            found[graph.Tensors(op.Outputs(0)).Name().decode()] = options
    return found


def conv_pads(padding, kernel, stride):
    """(before, after) along one axis; SAME means output = input * stride."""
    if padding == 2:  # kTfLitePaddingValid
        return 0, 0
    if padding != 1 or kernel < stride:  # kTfLitePaddingSame
        raise SystemExit(f"transposed convolution: padding {padding}, kernel {kernel}, stride {stride} not handled")
    return (kernel - stride) // 2, (kernel - stride + 1) // 2


def replace_custom_transpose_conv(model, options):
    """Swap each leftover TFL_ node (NHWC, OHWI kernel) for a standard ConvTranspose (NCHW, IOHW kernel)."""
    from onnx import helper, numpy_helper

    graph = model.graph
    weights = {t.name: t for t in graph.initializer}
    for node in [n for n in graph.node if n.op_type == f"TFL_{CUSTOM_OP}"]:
        out, (x, kernel_name, bias) = node.output[0], node.input
        padding, stride_w, stride_h = options[out]
        kernel = numpy_helper.to_array(weights[kernel_name]).transpose(3, 0, 1, 2)
        top, bottom = conv_pads(padding, kernel.shape[2], stride_h)
        left, right = conv_pads(padding, kernel.shape[3], stride_w)
        weights[kernel_name].CopyFrom(numpy_helper.from_array(kernel.copy(), kernel_name))
        at = list(graph.node).index(node)
        graph.node.remove(node)
        for new in [
            helper.make_node("Transpose", [f"{out}/nchw"], [out], f"{out}/to_nhwc", perm=[0, 2, 3, 1]),
            helper.make_node(
                "ConvTranspose",
                [f"{out}/input", kernel_name, bias],
                [f"{out}/nchw"],
                f"{out}/conv_transpose",
                strides=[stride_h, stride_w],
                pads=[top, left, bottom, right],
            ),
            helper.make_node("Transpose", [x], [f"{out}/input"], f"{out}/to_nchw", perm=[0, 3, 1, 2]),
        ]:
            graph.node.insert(at, new)


def canonical_names(model):
    """tf2onnx numbers tensors differently on every run: rename and sort them by first use."""
    graph = model.graph
    names = {v.name: v.name for v in [*graph.input, *graph.output]}
    for node in graph.node:
        for name in [*node.input, *node.output]:
            if name:
                names.setdefault(name, f"t{len(names)}")
    for i, node in enumerate(graph.node):
        node.name = f"n{i}"
        node.input[:] = [names.get(name, "") for name in node.input]
        node.output[:] = [names.get(name, "") for name in node.output]
    order = {name: i for i, name in enumerate(names.values())}
    weights = [t for t in graph.initializer if t.name in names]
    for t in weights:
        t.name = names[t.name]
    weights.sort(key=lambda t: order[t.name])
    del graph.initializer[:], graph.value_info[:]
    graph.initializer.extend(weights)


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
    replace_custom_transpose_conv(model, transpose_conv_options(src))
    canonical_names(model)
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
