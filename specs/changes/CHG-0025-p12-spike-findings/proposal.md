---
id: CHG-0025
title: Kết quả spike encoder P12 — AVIF P3/ICC, EXIF PNG, quick-xml, DLL JPEG
spec: SPEC-P12
status: Approved
owner:
---
# CHG-0025 — Kết quả spike T-P12-01 trái giả định của SPEC-P12

## Vì sao
Số liệu đầy đủ: `specs/features/SPEC-P12-export-encoders/verification.md` §2.
1. `ravif` 0.13.0 không có API đặt ICC hay colour primaries; tệp sRGB 8/10-bit không có box `colr` nào. Không thể xuất Display P3 đúng như Q-P12-03/REQ-P12-07.
2. `little_exif` 0.6.23 ghi EXIF vào PNG bằng `zTXt` "Raw profile type exif", không phải `eXIf` (`metadata-mapping.md` §2 yêu cầu `eXIf`); kamadak-exif không đọc được.
3. `little_exif` 0.6.23 (bản mới nhất) kéo `quick-xml` 0.37.5: `cargo deny check` FAIL (RUSTSEC-2026-0194, -0195).
4. vcpkg libjpeg-turbo 3.2.1: `jpeg62.dll` (LibRaw) và `turbojpeg.dll` cùng phiên bản nhưng là hai DLL, mỗi DLL chứa mã codec riêng; `turbojpeg.dll` còn nạp `spng.dll`.

## Ảnh hưởng
REQ-P12-07, REQ-P12-10, AC-P12-06, AC-P12-08; `contracts/metadata-mapping.md` §2; DEC-051; installer (D01); T-P12-05 (PNG), T-P12-06 (AVIF), T-P12-07 (metadata).

## Delta yêu cầu (đề xuất, chờ duyệt)
### MODIFIED
- REQ-P12-07: AVIF 1.0 **chỉ `srgb`**; `displayP3` bị từ chối như AdobeRGB/Rec.2020. Phương án khác: giữ P3 bằng `rav1e` + `avif-serialize` (`set_color_primaries`) thay `ravif` — chưa thử.
- `metadata-mapping.md` §2 (PNG): giữ `eXIf`; ghi bằng crate `png` (`Info::exif_metadata`) thay vì `little_exif` — chưa thử.
- DEC-051: "một bản" = một **phiên bản** ghim (3.2.1); installer đóng gói thêm `turbojpeg.dll`, `spng.dll`.
### ADDED
- Trước khi thêm `little_exif` vào workspace: chờ bản dùng `quick-xml` đã vá, hoặc dùng writer IFD tối thiểu (BOM #2 fallback). Không thêm ngoại lệ vào `deny.toml` nếu chưa được duyệt.

## Rủi ro & phương án lui
TIFF qua `little_exif` đã đạt, nhưng vẫn bị chặn bởi mục 3. Writer IFD tự viết tốn thêm công ở T-P12-07. Bỏ P3 cho AVIF ít ảnh hưởng vì flag `export-avif` tắt mặc định.

## Tasks (liên kết tasks.md)
T-P12-05, T-P12-06, T-P12-07: chờ CHG này.

Đính chính khi áp (T-P12-CHG25-01): theo `tasks.md`, PNG là T-P12-09, AVIF là T-P12-13, metadata là T-P12-05 (T-P12-06/07 là preset và ghi nguyên tử, không đổi).

## Duyệt
Tech Lead (chủ dự án ủy quyền), 2026-12-23. AVIF 1.0 chỉ `srgb`; EXIF của PNG ghi `eXIf` bằng crate `png`; không thêm `little_exif` và không thêm ngoại lệ `deny.toml`, dùng writer IFD tối thiểu; đóng gói `turbojpeg.dll` và `spng.dll`. Áp dụng ở T-P12-CHG25-01.
