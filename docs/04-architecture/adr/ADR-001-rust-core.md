# ADR-001 — Dùng Rust làm ngôn ngữ cho core
- **Chủ sở hữu:** Tech Lead | **Ngày:** 2026-12-16 | **Status:** Accepted
- **Liên kết:** [PROJECT_BRIEF](../../PROJECT_BRIEF.md), [01_ARCHITECTURE_OVERVIEW](../01_ARCHITECTURE_OVERVIEW.md)

## Context
Cần core xử lý ảnh nặng (RAW, GPU, AI), RAM idle < 400 MB, không GC pause khi kéo slider, FFI với LibRaw/ONNX Runtime, đa luồng an toàn, build được từ Linux (WSL) sang Windows. Team nhỏ (7 vai), cần giảm lỗi bộ nhớ trong parser file đa dạng (RAW/XMP/LUT).

## Decision
Viết toàn bộ core bằng **Rust** (edition 2021→2024), tổ chức Cargo workspace nhiều crate (`literaw-*`). Dùng `unsafe` chỉ ở biên FFI (`literaw-raw`, `literaw-ai` ort) theo chính sách trong 07-engineering/03. C++ chỉ xuất hiện như thư viện bên thứ ba (LibRaw, lensfun, ONNX Runtime).

## Alternatives
| Lựa chọn | Ưu | Nhược | Loại vì |
|---|---|---|---|
| C++ | Hệ sinh thái imaging lớn nhất (darktable, RawTherapee), LibRaw native | Memory safety, build system (CMake/vcpkg) nặng, tuyển người, cross-compile khó | Rủi ro bảo mật parser + tốc độ phát triển |
| C#/.NET (WPF/WinUI) | UI Windows tốt | GC, nặng runtime, không cross dev trên WSL, GPU interop phải P/Invoke | Mục tiêu nhẹ + dev WSL |
| Go / Zig | Đơn giản / kiểm soát | Hệ sinh thái GPU/imaging yếu | Thiếu wgpu/ort/tauri |
| Python + native ext | Nhanh prototype | Đóng gói nặng, GIL | Không phù hợp sản phẩm nhẹ |

## Consequences
- (+) An toàn bộ nhớ, `rayon`/`tokio` mạnh, `wgpu` & `ort` & `tauri` đều Rust-native, 1 toolchain cho core + app.
- (+) Cross-compile `x86_64-pc-windows-msvc` bằng `cargo-xwin` (dev), CI windows-latest (release).
- (−) Thời gian biên dịch dài → dùng `sccache`, workspace chia crate, `mold`/`lld`.
- (−) Đường cong học; tuyển Rust+imaging khó → tài liệu coding standards, pair-review.
- (−) FFI C++ (LibRaw) cần crate `-sys` và bindgen/cc, rủi ro khi cross-compile (xem ADR-004, ADR-009).
