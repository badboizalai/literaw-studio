# Hợp đồng build `literaw-raw-sys` (SPEC-F01)

| Mục | Nội dung |
|---|---|
| Mục đích | Hợp đồng giữa `build.rs` của `literaw-raw-sys`, CI và máy dev: biến môi trường, thứ tự phát hiện LibRaw, cách link, allowlist bindgen |
| Trạng thái | Draft (spike) — bản chốt chuyển sang SPEC-P01 sau ADR-011 (đề xuất) |
| Liên quan | `../spec.md` REQ-F01-03/04/09/11/12, ADR-004, ADR-009, `docs/07-engineering/02_DEV_ENV_WSL.md` §5, §8 |

## 1. Biến môi trường (đọc theo thứ tự ưu tiên)
| Biến | Giá trị | Ý nghĩa | Ai đặt |
|---|---|---|---|
| `LIBRAW_PREBUILT` | thư mục có `bin/*.dll`, `lib/*.lib`, `include/libraw/*.h` | Link artifact Windows dựng sẵn (tải từ CI `libraw-win-x64-<route>`); dùng cho `cargo xwin` | dev (WSL) |
| `LIBRAW_DIR` | thư mục cài (`bin/`, `lib/`, `include/`) | Link bản do CI build (route A vcpkg / B CMake) | CI Windows |
| `LIBRAW_NO_VENDOR` | `1` | Dùng LibRaw hệ thống qua `pkg-config libraw` (chỉ Linux dev; cảnh báo nếu phiên bản ≠ bản ghim) | dev (WSL) |
| `LIBRAW_VENDOR_MODE` | `cmake` (mặc định) \| `cc` | Cách build từ `third_party/libraw` khi không có 3 biến trên | dev/CI |
| `LIBRAW_LINK_NAME` | ví dụ `libraw`, `raw`, `raw_r` | Tên thư viện để `cargo:rustc-link-lib=dylib=<name>` (vcpkg có thể khác upstream) | CI/dev |
| `LIBRAW_REGEN_BINDINGS` | `1` | Chạy bindgen thay vì dùng `src/bindings/<target>.rs` đã commit (Q4) | dev cập nhật LibRaw |
`build.rs` SHALL in `cargo:rerun-if-env-changed=` cho mọi biến trên và `cargo:warning=` mô tả nguồn đã chọn (ví dụ `literaw-raw-sys: using LIBRAW_DIR=… (dynamic, libraw.dll 0.22.0)`).

## 2. Thứ tự phát hiện
1. `LIBRAW_PREBUILT` → 2. `LIBRAW_DIR` → 3. `LIBRAW_NO_VENDOR=1` (Linux) → 4. vendored (`third_party/libraw`, submodule, tag ghim). Không tìm được → `panic!` trong build.rs với thông điệp hướng dẫn (được phép ở build script).

## 3. Link
- Windows MSVC: **luôn dynamic** (`dylib`) — thỏa LGPL đơn giản (ADR-004; xem spec Q1). Không cấu hình static nào trên Windows, kể cả test/nightly.
- Linux dev: dynamic (`.so`) mặc định; static chỉ chấp nhận cho test nội bộ không phân phối (không có trong spike).
- DLL runtime không được build.rs sao chép; test/example dùng `tools/ci/with-libraw-path.ps1` (thêm `bin/` vào `PATH`). Đóng gói DLL trong installer thuộc SPEC-D01.

## 4. Cờ biên dịch LibRaw (vendored)
| Define/option | Giá trị | Lý do |
|---|---|---|
| OpenMP | OFF | Tránh `vcomp140.dll` và tranh chấp với `rayon`; ta chỉ dùng `unpack` (Q5) |
| `USE_ZLIB` | ON | DNG deflate |
| `USE_JPEG` | ON (libjpeg-turbo) | DNG lossy |
| `USE_JASPER` | OFF | JPEG2000 hiếm; giảm phụ thuộc (02_DEV_ENV_WSL §1 ghi chú) |
| GPL demosaic packs / RawSpeed / DNG SDK | OFF / không có | Constitution 8.2, BOM #1 |
| `LIBRAW_NODLL` | không đặt (Windows) | Xuất ký hiệu DLL |

## 5. Bindgen allowlist
- Header: `libraw/libraw.h` (C API).
- `allowlist_function("libraw_.*")`; `allowlist_type("libraw_.*")`; `allowlist_var("LIBRAW_.*")`; `blocklist_type` cho kiểu C++ nội bộ; `layout_tests(true)`; `derive_default(true)`; `size_t_is_usize(true)`.
- Hàm tối thiểu spike dùng: `libraw_init`, `libraw_open_buffer`, `libraw_unpack`, `libraw_recycle`, `libraw_close`, `libraw_version`, `libraw_versionNumber`, `libraw_capabilities`, `libraw_strerror`, truy cập trường `libraw_data_t` (`sizes`, `idata`, `color`, `other`, `lens`, `rawdata`).
- Bindings commit theo target: `src/bindings/x86_64-pc-windows-msvc.rs`, `src/bindings/x86_64-unknown-linux-gnu.rs` (nếu Q4 chọn commit sẵn); CI kiểm regen = diff 0 khi cập nhật LibRaw.

## 6. Feature Cargo
| Feature | Mặc định | Ý nghĩa |
|---|---|---|
| `vendored` | on | cho phép bước 4 |
| `regen-bindings` | off | bật bindgen (thêm build-dep `bindgen`) |
| `xwin` | off | điều chỉnh tìm header/link cho `cargo xwin` |

## 7. An toàn
- Crate `-sys` chỉ có FFI thô (`#![allow(non_camel_case_types, …)]`), **không** có API an toàn (thuộc `literaw-raw`, SPEC-P01).
- Example spike dùng `unsafe` với chú thích `// SAFETY:` cho mỗi khối; mọi mã trả về ≠ `LIBRAW_SUCCESS` → lỗi, không `unwrap`.
