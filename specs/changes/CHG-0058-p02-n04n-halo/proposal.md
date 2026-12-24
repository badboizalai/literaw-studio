---
id: CHG-0058
title: Halo N04N 30 → 126 px (REQ-P02-38)
spec: SPEC-P02
status: Approved
owner: Tech Lead
---
# CHG-0058 — Halo N04N theo 6 thang sắc độ của CHG-0055

> **Duyệt 2026-12-24:** phiên chính duyệt theo ủy quyền của chủ dự án, cùng quyết định với CHG-0055 (6 thang sắc độ; C₂ cho Markesteijn và HQ, C cho RCD). Phiên chính đo trên ảnh thật trước khi merge.

## Vì sao
CHG-0055 thêm thang 5 và 6 cho C₁, C₂. Tổng bán kính à trous thành 2 + 4 + 8 + 16 + 32 + 64 = 126 px. REQ-P02-38 và bảng node đang ghi 30, thiếu halo thì tile export lộ đường nối.

## Đề xuất
### MODIFIED
- REQ-P02-38: halo N04N 30 → 126.
- `contracts/path-to-node.md` §1: cột "Halo @L0 (px)" của N04N 30 → 126.

`registry.rs` lấy halo từ `DenoiseConsts::HALO_PX` nên hai chỗ không lệch nhau nữa; `impl_version` của N04N 1 → 2 để bỏ cache cũ. Path tham số không đổi, không cần migration sidecar.

## Kiểm chứng
- `detail_order::tiles_match_full_frame`: tile có halo đăng ký so với cả khung, ΔE00 max ≤ 0,1; đối chứng halo 0 vượt 0,1.
- `denoise_tca_n10d::registry_omits_n03_and_places_n04n_and_n10d`: halo đăng ký = 126.

## Rủi ro
- Tile export lõi 1024² đọc 1276² px thay vì 1084² (× 1,39 diện tích). Số đo thời gian và VRAM ở CHG-0055.
- REQ-P11-14 (SPEC-P11) còn chú thích halo 30; cần CHG riêng, xem CHG-0055 "Tách riêng".
