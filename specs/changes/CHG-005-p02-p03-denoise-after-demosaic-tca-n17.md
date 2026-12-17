---
id: CHG-005
title: Chuyển denoise cổ điển ra sau demosaic; TCA gộp vào resample N17; chốt N10D
spec: SPEC-P02
status: Merged            # Draft|Review|Approved|Merged|Rejected
owner: Tech Lead (A/R) · Imaging Lead (C) · Image Scientist (C)
---
# CHG-005 — Denoise sau demosaic, TCA ở N17, N10D chính thức

> Nguồn quyết định: DEC-054 (NR sau demosaic), DEC-055 (N10D sau N10, trước N11), DEC-056 (TCA sang N17). Spec đích: SPEC-P02 v0.2 → v0.3 (sau CHG-001/003), kèm sửa SPEC-P03. Đồng bộ SPEC-P09 (Q-P09-01, T-P09-08 đang Blocked) và SPEC-P10 (Q-P10-02, T-P10-13).

## Vì sao
- `path-to-node.md` §1 đặt **N03 Denoise trước N04 Demosaic** (cache high, halo 32). Hệ quả: kéo slider giảm nhiễu làm **chạy lại demosaic** (node đắt nhất, ★★), vi phạm mục tiêu tương tác NFR-004; ảnh không RAW (JPEG/TIFF, thay N00–N04) không dùng được NR cổ điển.
- SPEC-P09 thiết kế NR wavelet à trous B3 trên không gian đối màu trực chuẩn, ước lượng nhiễu Poisson-Gauss — cần dữ liệu 3 kênh đã demosaic, chạy theo từng tầng pyramid.
- N02 hiện gồm vignetting + TCA, còn distortion đã gộp N17. TCA là dịch chuyển hình học theo kênh ⇒ thực hiện trong **cùng một lần resample N17** cho chính xác và tránh hai lần nội suy (SPEC-P10 `GeomMap`).
- N10D đang ghi "tạm" (Q-P02-04); SPEC-P09 cần vị trí chính thức.

## Ảnh hưởng
- **SPEC-P02:** bảng node (`path-to-node.md` §1), thứ tự topo, dirty map, `params.schema.json` (`x-literaw.node` của `/denoise/*`, `/lens/ca*`, `/sharpen/*`), `graph_types.rs`; REQ bảng node, AC-P02-08.
- **SPEC-P03:** N04 không còn nhận đầu vào đã khử nhiễu; ước lượng nhiễu cho demosaic (nếu có) dùng tham số thô. Pyramid dựng sau N04 không đổi.
- **SPEC-P09:** mở khoá T-P09-08; NR chạy trên camera RGB tuyến tính sau N04, trước N05 WB, theo từng tầng pyramid (quy tắc giữ preview ≈ export của P09).
- **SPEC-P10:** TCA trong `GeomMap` (N17), mở khoá T-P10-13 (auto TCA).
- **SPEC-P11:** halo/tile: halo NR 30 px chuyển từ trước N04 sang sau N04 (vẫn trong ngưỡng halo 32 của P02).
- **Sidecar/preset:** path tham số không đổi ⇒ không bump schema; bump `impl_version` N02/N03/N17 để vô hiệu cache cũ.
- **TC:** TC-UNIT-PIPE-001/-002 (dirty), TC-INT-PIPE-013; mới: đổi `denoise.*` → N04 trúng cache (TC-INT-PIPE (đề xuất)); golden TCA trước/sau (P10).

## Delta yêu cầu
### MODIFIED
- Bảng node: trước → `N03 Denoise | denoise.* | high | 32 | P09` đứng trước N04 → sau → node **N04N Denoise (cổ điển)** đứng **sau N04, trước N05**, `denoise.*`, cache high theo tầng pyramid, halo 30, chủ P09. Mã N03 được giữ trống (không tái dùng) để tránh nhầm log/cache cũ.
- N02: trước → "Lens (vignette, TCA; distortion gộp N17)" → sau → "Lens vignetting"; `lens.ca*` ánh xạ **N17**.
- N17: trước → "Geometry (+ distortion N02)" → sau → "Geometry (+ distortion + TCA)", một lần resample (bilinear preview / Lanczos-3 thích ứng export).
- N10D: bỏ chữ "tạm"; vị trí chính thức **sau N10, trước N11** (DEC-055).
- Thứ tự topo (preview): `N00 → N01 → N02 → N04 → N04N → [pyramid] → N05 → … → N10 → N10D → N11 → … → N17 → N18`.

### ADDED
- REQ-P02-38 (đề xuất) (Event): WHEN chỉ tham số `denoise.*` đổi, N04 SHALL trúng cache và chỉ N04N trở xuống được tính lại.
- REQ-P02-39 (đề xuất) (Ubiquitous): Với nguồn RGB (không RAW), N04N SHALL chạy trên ảnh đã nạp (sau node nạp RGB, trước N05) với mô hình nhiễu ước lượng từ ảnh.

### REMOVED
- N03 trước demosaic. Lý do: DEC-054. Không xoá tham số.

## Rủi ro & phương án lui
- **Chất lượng NR sau demosaic kém hơn trên CFA ở ISO rất cao:** đo trên bộ ảnh ISO 6400–25600 (testdata P09); nếu kém hơn ΔL* / SSIM ngưỡng P09, thêm tuỳ chọn "pre-demosaic NR" mức nhẹ ở N04 (v1.x), không chặn 1.0.
- **Đổi tầng pyramid làm preview lệch export:** quy tắc của P09 + golden preview vs export ΔE00 p95 ≤ 1,0.
- **Lui:** giữ N03 trước N04 cho chế độ export-only; preview dùng N04N — chỉ khi đo cho thấy chênh lệch chất lượng vượt ngưỡng.

## Tasks
- T-P02-CHG5-01 — Sửa `path-to-node.md`, `params.schema.json`, `graph_types.rs`, topo order, dirty map (Sonnet, medium). Test trước: TC dirty mới (denoise không làm miss N04; `lens.ca` dirty N17).
- T-P03-CHG5-01 — Bỏ giả định đầu vào đã khử nhiễu trong demosaic (Sonnet, low).
- Sau duyệt: mở khoá T-P09-08, T-P10-13; SPEC-P02 → v0.3.

## Duyệt
PM: ___  Tech Lead: ___  Image Scientist: ___
