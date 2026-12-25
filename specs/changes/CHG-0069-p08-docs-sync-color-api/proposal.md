---
id: CHG-0069
title: Đồng bộ tài liệu 03_COLOR_SCIENCE §4, IMP-COL-004 (DEC-060) và 05_API_CONTRACTS §8 (look_*)
spec: SPEC-P08
status: Draft
owner: Tech Lead
---
# CHG-0069 — Đồng bộ tài liệu `03_COLOR_SCIENCE`, `IMP-COL-004` và `05_API_CONTRACTS` theo SPEC-P08

## Vì sao
Các quyết định đã chốt trong `SPEC-P08` (`CHG-0017`, `DEC-060`) và các lệnh IPC đã hiện thực ở `T-P08-12` cần được phản ánh đồng bộ sang tài liệu kiến trúc gốc:
1. **`docs/04-architecture/03_COLOR_SCIENCE.md` §4 & `IMP-COL-004`:** bản hiện tại còn ghi "resample trilinear → 33³ khi > 33, cache `.lut33`". Theo `Q-P08-01` (`CHG-0017`, `DEC-060`), LiteRAW lưu LUT 3D kích thước gốc tới 65³ (`f32`, `rgba32float`), bỏ cache `.lut33`, và chỉ resample tetrahedral về 65³ khi `65 < N ≤ 129`.
2. **`docs/04-architecture/05_API_CONTRACTS.md` §8:** bổ sung đặc tả các lệnh IPC `look_*` đã thêm ở `T-P08-12`: `look_import_lut`, `look_import_lut_bytes`, `look_list`, `look_remove`, `look_export_cube` (không dùng `#[specta::specta]` theo `DEC-162`, truyền nhị phân thô không base64 theo `REQ-F04-12`).
3. **Liên kết `SPEC-F04` (`lut_missing`):** việc mở rộng `dev://degraded.path` đã có đề xuất riêng tại `CHG-0048` (`specs/changes/CHG-0048-f04-lut-missing-path/proposal.md`, đang ở trạng thái `Review`).

## Đề xuất (áp sau khi duyệt)
- Cập nhật `docs/04-architecture/03_COLOR_SCIENCE.md` §4 và mục `IMP-COL-004` theo `DEC-060`.
- Cập nhật `docs/04-architecture/05_API_CONTRACTS.md` §8 với 5 lệnh `look_*` và mã lỗi `E_INVALID_ARG` (`params.path = "lut" | "hald"`).

## Tác động
- Chỉ đồng bộ tài liệu kiến trúc với đặc tả `SPEC-P08` đã Approved và mã nguồn đã triển khai; không đổi hành vi runtime.

## Trạng thái
Bản nháp (Draft) tạo từ `T-P08-15`, chờ Tech Lead và Imaging Lead duyệt.
