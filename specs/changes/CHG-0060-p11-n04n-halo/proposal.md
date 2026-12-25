---
id: CHG-0060
title: Đồng bộ chú thích halo N04N 30 → 126 px trong SPEC-P11 (REQ-P11-14, AC-P11-12)
spec: SPEC-P11
status: Approved
owner: Tech Lead
---
# CHG-0060 — Đồng bộ chú thích halo N04N trong SPEC-P11

> **Duyệt 2026-12-25:** phiên chính duyệt theo ủy quyền của chủ dự án (chỉnh câu chữ đồng bộ với CHG-0055 và CHG-0058; công thức `H = roundup16(max halo)` không đổi).

## Vì sao
CHG-0055 nâng khử nhiễu sắc độ N04N lên 6 thang à trous (bán kính 2 + 4 + 8 + 16 + 32 + 64 = 126 px) và CHG-0058 đã cập nhật `REQ-P02-38` cùng `registry.rs` (`DenoiseConsts::HALO_PX = 126`). Công thức lập tile của `REQ-P11-14` (`H = roundup16(max halo của node đang bật ở scale export)`) vẫn đúng và cho `H = 128 px`, nhưng phần chú thích trong ngoặc vẫn ghi `halo NR N04N = 30 px … trong ngưỡng halo 32 của P02 — CHG-005`, và `AC-P11-12` chỉ nêu dải proptest `halo 0–96` (chưa bao trùm 126/128 px).

## Đề xuất
### MODIFIED
- `REQ-P11-14`: đổi chú thích `(halo NR N04N = 30 px nằm sau N04, trong ngưỡng halo 32 của P02 — CHG-005; …)` thành `(halo NR N04N = 126 px nằm sau N04, cho H = 128 px — CHG-0055/CHG-0058; …)`.
- `AC-P11-12`: mở rộng dải halo kiểm thử proptest từ `halo 0–96` thành `halo 0–128` để bao trùm halo N04N sau CHG-0055.

## Kiểm chứng
- Đã rà soát toàn bộ mã tile/render hiện có: `TilePlanner`/`TileExporter` (T-P11-11…13) đang ở trạng thái `Todo`, hợp đồng `plan_tiles` nhận `halo_needed` động; `crates/literaw-core/src/graph/registry.rs` và `crates/literaw-gpu/benches/detail.rs` đều lấy halo từ `DenoiseConsts::HALO_PX` (126), không còn hằng số 30 mã cứng.
- `detail_order::chroma_50_tiles_equal_full_frame_with_registry_halo`: ở `luma = 0, chroma = 50`, ảnh render theo tile với `H = roundup16(halo từ registry)` (= 128 px) trùng khớp từng bit với full-frame cho cả RCD và HQ; đối chứng halo 30 lộ đường nối.

## Rủi ro
- Chỉ cập nhật câu chữ và dải kiểm thử; chi phí VRAM và thời gian của halo 126 px trên tile 1024² đã được ghi nhận trong CHG-0055 và CHG-0058.
