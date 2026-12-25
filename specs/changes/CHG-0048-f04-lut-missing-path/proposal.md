---
id: CHG-0048
title: Mở rộng SPEC-F04 cho dev://degraded.path (REQ-P08-12, Q-P08-04)
spec: SPEC-F04
status: Approved
owner: Tech Lead
---
# CHG-0048 — `dev://degraded` mang `path` cho `lut_missing`

## Vì sao
CHG-0017 (Q-P08-04) chốt `dev://degraded{sessionId, reason:"lut_missing", path}` và yêu cầu CHG nhỏ trước T-P08-10 để thêm trường `path`. CHG-0023 đã thêm `DegradeReason::LutMissing` nhưng chưa thêm `path`, nên `DevDegraded` hiện không có chỗ đưa JSON Pointer `"/look/lut_id"` hoặc `"/look/film_sim"` (AC-P08-08).

## Thay đổi
1. **SPEC-F04** `DevDegraded` thêm trường tùy chọn `path: Option<String>` (wire: `path?: string`, bỏ qua khi `None`): `crates/literaw-app/src/ipc/events.rs`, `bindings.ts`, `contracts/events.md`.
2. Giá trị `path` chỉ là JSON Pointer của params (không bao giờ là đường dẫn OS, Hiến chương 1.4).
3. Tăng minor `apiVersion` theo REQ-F04-20.
4. Cập nhật `event_size.rs` (giá trị wire, kích thước event) và các chỗ dựng `DevDegraded` trong test.

## Kiểm thử
`cargo test -p literaw-app --test event_size`; `cargo run -p gen-contracts --locked && git diff --exit-code`; speclint.

## Trạng thái
Approved bởi phiên chính (ủy quyền chủ sở hữu / owner delegation, 2026-12-25). Hiện thực trong PR CHG-0062 cùng CHG-0059 và CHG-0060.
