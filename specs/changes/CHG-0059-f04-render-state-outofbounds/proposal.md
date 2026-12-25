---
id: CHG-0059
title: "SPEC-F04 — cộng trường tùy chọn outOfBounds cho dev://render-state (REQ-P10-14)"
spec: SPEC-F04
status: Approved
owner: Tech Lead
---
# CHG-0059 — `dev://render-state{outOfBounds?}`

## 1. Vấn đề
SPEC-P10 REQ-P10-14 yêu cầu N17 kẹp biên (clamp-to-edge) khi điểm lấy mẫu rơi ngoài ảnh nguồn và trả cờ `outOfBounds = true` trong kết quả render. Payload `dev://render-state` trong `contracts/events.md` của F04 (Approved) hiện chỉ có `{sessionId, state, ms}`, chưa có cờ này. Theo Q-P10-03 / `T-P10-17`, thay đổi này phải qua CHG trước khi sửa `events.md` và mã.

## 2. Đề xuất (chỉ cộng thêm, tương thích ngược)
1. `contracts/events.md`: payload thành `{sessionId, state:'loading'|'idle'|'rendering'|'refining', ms, outOfBounds?: boolean}`.
   - `outOfBounds`: thiếu ⇒ `false`; `true` khi lần render gần nhất có điểm lấy mẫu ngoài ảnh nguồn đã được kẹp biên.
2. Tăng minor `apiVersion` (REQ-F04-20); sinh lại `ipc-schema.json` và `bindings.ts`; cập nhật `UI_API_VERSION`.
3. Không đổi tần suất phát (30/s) và không đổi các trường cũ.

## 3. Ảnh hưởng khi duyệt
- Mã phát event nằm ở `crates/literaw-app` (luồng render); UI chỉ đọc trường mới khi cần hiển thị cảnh báo, nên không bắt buộc đổi UI trong CHG này.
- Thực thi cờ phụ thuộc N17 (`T-P10-13` / `T-P10-16`); CHG này chỉ chốt hợp đồng.

## 4. Tiêu chí duyệt
- Trường tùy chọn, không phá vỡ bên nhận cũ.
- Có test contract: payload cũ vẫn parse; payload có `outOfBounds` parse đúng.

## 5. Trạng thái
Approved bởi phiên chính (ủy quyền chủ sở hữu / owner delegation, 2026-12-25). Hiện thực trong PR CHG-0062 cùng CHG-0048 và CHG-0060.
