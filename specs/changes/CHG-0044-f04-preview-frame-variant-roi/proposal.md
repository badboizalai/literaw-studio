---
id: CHG-0044
title: SPEC-F04 — cộng thêm `variant` và `roi?` cho dev://preview-frame
spec: SPEC-F04
status: Draft
owner: Tech Lead (chờ duyệt)
---
# CHG-0044 — `dev://preview-frame{variant, roi?}`

## 1. Vấn đề

SPEC-U04 (Approved, `contracts/ipc-view.md` §2) cần phân biệt khung "Trước" với khung "Đã chỉnh" và cần biết khung phủ vùng nào của ảnh. Payload `dev://preview-frame` trong `contracts/events.md` của F04 (Approved) chưa có hai thông tin này. CHG-0033 (Q-U04-01, DEC-100) đã chốt hướng: CHG cộng thêm vào F04, duyệt trước khi sửa `events.md` và mã.

## 2. Đề xuất (chỉ cộng thêm)

1. `events.md`: payload thành `{sessionId, gen, slot, w, h, version, level, final, variant:'after'|'before', roi?:{x,y,w,h}}`.
   - `variant`: thiếu ⇒ `after`.
   - `roi`: vùng khung V tính bằng px L0 mà khung phủ; vắng ⇒ toàn ảnh.
2. `gen` tăng riêng theo từng `variant`; bên nhận lọc khung cũ theo cặp (`sessionId`, `variant`).
3. Tăng minor `apiVersion` (REQ-F04-20); sinh lại `ipc-schema.json`, `bindings.ts`; cập nhật `UI_API_VERSION`.

## 3. Ảnh hưởng khi duyệt

- `DevPreviewFrame` và `FrameSender` nằm ở `crates/literaw-app/src/session/frames.rs` (T-P11-15), không ở `ipc/events.rs` như `tasks.md` của U04 ghi. Cần thêm `variant`/`roi` vào `FrameHandle`, `DevPreviewFrame`, và lọc `gen` theo `variant` trong `FrameSender`; cập nhật `crates/literaw-app/tests/frames_order.rs`.
- Luồng render (`crates/literaw-app/src/session/open.rs`) lấy việc từ `CompareState::next_job` khi khung "Đã chỉnh" không còn gì để render, rồi gọi `finish`. `CompareState` đã có ở T-U04-06. Callback `ImageLoad::render` cần nhận thêm tham số ảnh và `variant`.
- UI (T-U04-07): `ui/src/lib/canvas/frames.ts` lọc `gen` theo `variant`.

## 4. Câu hỏi mở cho người duyệt

- **Header nhị phân:** khung đi qua `Channel` thô (C3, ADR-012/DEC-175) dùng header trong `binary-frames.md`, chưa có `variant`/`roi`. Đề xuất: chỉ đặt hai trường ở event và ghép với khung theo `gen`. Vì `gen` tăng riêng theo `variant`, `gen` một mình không đủ để ghép: hoặc dùng một bộ đếm `gen` chung cho cả hai `variant`, hoặc thêm `variant` vào header. Cần chốt trước khi viết sink C3.

## 5. Trạng thái công việc

Phần event của T-U04-06 dừng tại đây: chưa sửa `events.md`, chưa đổi payload, và chưa luồng nào render khung "Trước".
