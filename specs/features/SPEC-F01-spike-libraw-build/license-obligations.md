---
id: LIC-F01
spec: SPEC-F01
status: Draft (chờ Legal — Q2)
---
# Nghĩa vụ license LibRaw và phụ thuộc build (T-F01-08, bản nháp)

Nguồn: `third_party/libraw/{LICENSE.LGPL,LICENSE.CDDL,COPYRIGHT}` (tag 0.22.3). Đây là bản tóm tắt kỹ thuật, **không phải tư vấn pháp lý**; Legal chọn nhánh (Q2).

## Cấu hình build đang dùng (REQ-F01-08)
- Nguồn lõi LibRaw (79 file `src/**`, danh sách ở `tools/libraw-cmake/sources.txt`); `USE_ZLIB`, `USE_JPEG` bật; OpenMP, JPEG2000 tắt.
- **Không** định nghĩa `USE_RAWSPEED`, `USE_DNGSDK`, `USE_GPLPACK2/3` (demosaic packs GPL đã bị upstream bỏ — `README.demosaic-packs`). Thư mục `RawSpeed*`, `GoPro` trong submodule không được biên dịch.
- Windows: DLL động (DEC-002). Linux dev: `.so` động (cmake) hoặc static (cc, chỉ nội bộ).

## LGPL-2.1 (nếu chọn)
- Phân phối DLL LibRaw riêng, người dùng thay được bản DLL (relink/replace) — thỏa nhờ link động.
- Kèm notice bản quyền + văn bản license; cung cấp mã nguồn LibRaw (đúng tag) hoặc written offer; ghi rõ mọi bản vá cục bộ (`third_party/patches`, hiện chưa có).
- Phần mềm của ta không bị buộc mở mã nếu chỉ link động; EULA không được cấm reverse engineering để debug thay thế DLL.

## CDDL-1.0 (nếu chọn)
- Notice + giữ nguyên license cho các file CDDL; công bố nguồn của **file CDDL đã sửa** (file-level copyleft); phần mã riêng của ta không bị ảnh hưởng.

## Phụ thuộc build-time/runtime (cần xác minh trong BOM)
| Thành phần | License (theo metadata đã quan sát/cargo deny) | Ghi chú |
|---|---|---|
| bindgen 0.72 | BSD-3-Clause | build-dep tùy chọn (`regen-bindings`) |
| cc 1.x | MIT OR Apache-2.0 | build-dep |
| blake3, sha2, serde, serde_json | CC0-1.0 OR Apache-2.0 / MIT OR Apache-2.0 | dev-dependency (example/test) |
| zlib, libjpeg(-turbo) | Zlib; IJG/BSD | DLL/so phụ thuộc phải đóng gói kèm trên Windows |
| CMake, vcpkg | BSD-3-Clause, MIT (chưa xác minh trong catalog) | chỉ công cụ build, không phân phối |
`cargo deny check` (deny.toml hiện hành) xanh với các crate trên. Chờ Legal ký.
