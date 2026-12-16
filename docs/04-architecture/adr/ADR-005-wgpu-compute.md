# ADR-005 — GPU compute: wgpu (WGSL) vs OpenCL vs CUDA
- **Chủ sở hữu:** Tech Lead | **Ngày:** 2026-12-16 | **Status:** Proposed — chờ spike SPEC-F02/F03 (DEC-003)
- **Liên kết:** [PROJECT_BRIEF](../../PROJECT_BRIEF.md), [01_ARCHITECTURE_OVERVIEW](../01_ARCHITECTURE_OVERVIEW.md)

## Context
Cần chạy trên mọi GPU Windows (NVIDIA/AMD/Intel iGPU), không bắt người dùng cài runtime, cùng code base. Dev trên WSL cần chạy được (Vulkan qua dzn/lavapipe).

## Decision
**wgpu** + shader **WGSL** compute; backend DX12 chính (Windows), Vulkan phụ, Metal sau này. Pipeline float16 (feature `SHADER_F16` nếu có, fallback f32 storage + f16 pack). Các pass fusion bằng template WGSL (`override` constants). Thêm trait `PreviewSink` (01 §6.2) cho đường hiển thị.

## Alternatives
| | wgpu | OpenCL | CUDA | Halide/Vulkano |
|---|---|---|---|---|
| Phổ biến trên Win | DX12 mọi GPU | Driver OpenCL không đảm bảo (Intel/NVIDIA kém) | Chỉ NVIDIA | |
| Cài đặt | Không | Cần ICD | Cần CUDA runtime lớn | |
| Debug/WSL | lavapipe/dzn | pocl | chỉ NVIDIA WSL | |
| Rust | Native | bindings | bindings | |
| Hiệu năng | ~85–95% native | tốt | tốt nhất | |

## Consequences
- (+) 1 code base, không runtime, tương thích; RapidRAW đã dùng.
- (−) Giới hạn compute: không có shared-memory atomics float, kích thước workgroup 256, bộ nhớ storage texture bị hạn chế (rgba16float read_write cần feature) → thiết kế ping-pong; kiểm tra `Limits` lúc chạy.
- (−) Chênh lệch kết quả giữa vendor → golden test dung sai ΔE00 ≤ 0.3.
- (−) Driver bug Intel cũ → danh sách "blocklist" + fallback CPU (`rayon`) cho preview.
- WGSL không có `f16` ở mọi nơi → viết helper pack/unpack `vec2<u32>`.
