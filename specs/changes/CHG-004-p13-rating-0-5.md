---
id: CHG-004
title: Rating trong sidecar chỉ 0..5; "loại" (reject) chỉ biểu diễn bằng flag
spec: SPEC-P13
status: Review            # Draft|Review|Approved|Merged|Rejected
owner: Tech Lead (A/R) · BA (C) · UX (C)
---
# CHG-004 — Rating 0..5 + flag tách riêng

> Nguồn quyết định: DEC-043. Spec đích: SPEC-P13 v0.1 → v0.2 (gộp cùng CHG-002). Đồng bộ SPEC-U02 (thư viện ảnh: rating 0–5 và flag pick/reject riêng).

## Vì sao
- SPEC-P13 `REQ-P13-23` và `contracts/sidecar.schema.json` cho `meta.rating` trong khoảng **−1..5** (−1 = loại), đồng thời đã có `meta.flag ∈ {pick, reject, null}`. Hai cách biểu diễn "loại" cùng lúc dẫn tới trạng thái mâu thuẫn (`rating = −1` nhưng `flag = pick`).
- SPEC-U02 và quy ước Lightroom/XMP (`xmp:Rating` 0..5, reject = −1 chỉ trong XMP) cần ánh xạ rõ ràng một chiều.

## Ảnh hưởng
- **Spec P13:** `spec.md` REQ-P13-23, AC-P13-18; `contracts/sidecar.schema.json` (`meta.rating` minimum 0).
- **Spec U02:** không đổi (đã dùng 0..5 + flag); khi đọc XMP `xmp:Rating = -1` → `rating = 0`, `flag = reject` (U02 chỉ đọc, không ghi XMP).
- **Migration:** sidecar schema v1 có thể chứa `rating = -1` (chỉ từ bản dev, chưa phát hành) → bộ migrate v1→v2 (đã có cho CHG-002) chuyển thành `rating = 0, flag = reject`.
- **TC:** sửa TC của AC-P13-18; thêm TC-UNIT-SIDECAR (đề xuất) cho migrate −1 → reject.

## Delta yêu cầu
### MODIFIED
- REQ-P13-23: trước → "`meta` (rating −1..5, flag, …)" → sau → "`meta` (rating **0..5**, flag ∈ {pick, reject, null}, …); trạng thái loại SHALL chỉ biểu diễn bằng `flag = reject`".
- `sidecar.schema.json`: `meta.rating.minimum` −1 → **0**.

### ADDED
- REQ-P13-35 (đề xuất) (Event): WHEN đọc sidecar schema v1 có `meta.rating = -1`, hệ thống SHALL chuyển thành `rating = 0` và `flag = reject` trong bước migrate v1→v2, ghi log mức info.

## Rủi ro & phương án lui
- Rủi ro thấp: chưa có sidecar phát hành. Lui: giữ −1 như alias đọc-được nhưng không bao giờ ghi.

## Tasks
- T-P13-CHG4-01 — Sửa schema + validator + migrate v1→v2 (Sonnet, low). Test trước: TC migrate −1 → reject; AC-P13-18 cập nhật.

## Duyệt
PM: ___  Tech Lead: ___
