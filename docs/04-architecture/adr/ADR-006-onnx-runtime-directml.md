# ADR-006 — AI inference: ONNX Runtime + DirectML (crate ort)
- **Chủ sở hữu:** Tech Lead | **Ngày:** 2026-12-16 | **Status:** Proposed — chờ spike SPEC-F02/F03 (DEC-003)
- **Liên kết:** [PROJECT_BRIEF](../../PROJECT_BRIEF.md), [01_ARCHITECTURE_OVERVIEW](../01_ARCHITECTURE_OVERVIEW.md)

## Context
Chạy model segmentation/landmark/inpaint/denoise cục bộ trên mọi GPU Windows, không phụ thuộc CUDA, license thương mại sạch.

## Decision
**ONNX Runtime** (MIT) qua crate **`ort`**, EP **DirectML** làm mặc định, **CPU** fallback. Model chuẩn ONNX opset ≥ 17, fp16 ưu tiên. DLL ORT + DirectML đóng gói kèm (pin sha256).

## Alternatives
| | ORT+DirectML | ORT+CUDA/TensorRT | OpenVINO | `candle`/`burn` (Rust) | WinML | NCNN/MNN |
|---|---|---|---|---|---|---|
| Mọi GPU Windows | ✔ | NVIDIA | Intel | wgpu (non-mature) | ✔ | Vulkan |
| Kích thước | ~20–30 MB | >500 MB | ~50 MB | nhỏ | OS | nhỏ |
| Hệ sinh thái model | Rộng nhất | Rộng | Rộng | Hạn chế | ONNX | Cần convert |
| Ổn định op | tốt (một số op thiếu) | tốt nhất | tốt | thấp | | |

## Consequences
- (+) Không phụ thuộc vendor; cài đơn giản; cùng API CPU/GPU.
- (−) DirectML đang ở chế độ bảo trì (Microsoft chuyển trọng tâm sang Windows ML/ORT EP mới) → rủi ro lâu dài; **giảm thiểu:** trừu tượng `InferenceBackend`, theo dõi WinML EP; không dùng op riêng DML.
- (−) Một số op (grid_sample, deformable conv) có thể chậm/không hỗ trợ → kiểm model-qa, fallback CPU từng model.
- (−) fp16 trên iGPU cũ có thể sai số → test ΔE/mIoU, cho phép fp32.
- Crash driver → cách ly worker process (v1.1).
