"""fp32 ONNX -> fp16 ONNX with fp32 inputs/outputs (from the reviewed F03 export script).

python -I fp16.py <fp32.onnx> <fp16.onnx>
"""

import sys


def to_fp16(src, dst):
    import onnx
    from onnxconverter_common import float16

    model = float16.convert_float_to_float16(onnx.load(src), keep_io_types=True)
    onnx.checker.check_model(model)
    onnx.save(model, dst)


if __name__ == "__main__":
    to_fp16(sys.argv[1], sys.argv[2])
