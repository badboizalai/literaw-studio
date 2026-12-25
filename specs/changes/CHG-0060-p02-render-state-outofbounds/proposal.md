---
id: CHG-0060
title: "SPEC-P02 — ghi nhận trường tùy chọn outOfBounds trong render-state (REQ-P10-14)"
spec: SPEC-P02
status: Approved
owner: Tech Lead
---
# CHG-0060 — `render-state.outOfBounds` phía P02

## 1. Vấn đề
Cờ `outOfBounds` (REQ-P10-14, SPEC-P10) do N17 sinh ra và được scheduler P02 đưa vào `dev://render-state`. Spec P02 hiện mô tả render-state chỉ với `{gen, version, level, final}` (`contracts/graph_types.rs`, dòng ~183) và `quality`, nên cần ghi nhận trường mới để nguồn gốc (P02 scheduler) khớp với F04.

## 2. Đề xuất (chỉ cộng thêm)
1. `contracts/graph_types.rs`: thêm trường tùy chọn `out_of_bounds: bool` (mặc định `false`, serde `outOfBounds` với `skip_serializing_if` khi `false`) vào kiểu render-state.
2. `spec.md` P02 (mục IPC): thêm `outOfBounds` vào danh sách trường bổ sung tương thích cộng thêm, cùng dòng với `quality`, `gen`, `version`.
3. Scheduler đặt cờ theo kết quả N17 của lần render `settled` gần nhất; `interactive` không đổi cờ.

## 3. Ảnh hưởng khi duyệt
- Phụ thuộc CHG-0059 (`SPEC-F04`, `events.md`) cho hợp đồng IPC; hai CHG phải duyệt cùng lúc.
- Không đổi thuật toán render; không đổi `params.schema.json`.

## 4. Tiêu chí duyệt
- Trường tùy chọn, mặc định `false`, không phá vỡ contract hiện có.
- Test: payload không có cờ ⇒ `false`; có cờ ⇒ `true`.

## 5. Trạng thái
Approved bởi phiên chính (ủy quyền chủ sở hữu / owner delegation, 2026-12-25). Hiện thực trong PR CHG-0062 cùng CHG-0048 và CHG-0059.
