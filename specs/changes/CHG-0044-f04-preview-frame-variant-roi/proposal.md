---
id: CHG-0044
title: SPEC-F04 — cộng thêm `variant` và `roi?` cho dev://preview-frame
spec: SPEC-F04
status: Approved
owner: Phiên chính (duyệt theo ủy quyền chủ dự án, 2026-12-24)
---
# CHG-0044 — `dev://preview-frame{variant, roi?}`

## 1. Vấn đề

SPEC-U04 (Approved, `contracts/ipc-view.md` §2) cần phân biệt khung "Trước" với khung "Đã chỉnh" và cần biết khung phủ vùng nào của ảnh. Payload `dev://preview-frame` trong `contracts/events.md` của F04 (Approved) chưa có hai thông tin này. CHG-0033 (Q-U04-01, DEC-100) đã chốt hướng: CHG cộng thêm vào F04, duyệt trước khi sửa `events.md` và mã.

## 2. Đề xuất (chỉ cộng thêm)

1. `events.md`: payload thành `{sessionId, gen, slot, w, h, version, level, final, variant:'after'|'before', roi?:{x,y,w,h}}`.
   - `variant`: thiếu ⇒ `after`.
   - `roi`: vùng khung V tính bằng px L0 mà khung phủ; vắng ⇒ toàn ảnh.
2. Mỗi phiên có một bộ đếm `gen` đơn điệu, chung cho cả hai `variant`; bên nhận lọc khung cũ theo cặp (`sessionId`, `variant`), tức chỉ bỏ khung có `gen` nhỏ hơn `gen` cuối của cùng `variant`.
3. Tăng minor `apiVersion` (REQ-F04-20); sinh lại `ipc-schema.json`, `bindings.ts`; cập nhật `UI_API_VERSION`.

## 3. Ảnh hưởng khi duyệt

- `DevPreviewFrame` và `FrameSender` nằm ở `crates/literaw-app/src/session/frames.rs` (T-P11-15), không ở `ipc/events.rs` như `tasks.md` của U04 ghi. Cần thêm `variant`/`roi` vào `FrameHandle`, `DevPreviewFrame`, và lọc `gen` theo `variant` trong `FrameSender`; cập nhật `crates/literaw-app/tests/frames_order.rs`.
- Luồng render (`crates/literaw-app/src/session/open.rs`) lấy việc từ `CompareState::next_job` khi khung "Đã chỉnh" không còn gì để render, rồi gọi `finish`. `CompareState` đã có ở T-U04-06. Callback `ImageLoad::render` cần nhận thêm tham số ảnh và `variant`.
- UI (T-U04-07): `ui/src/lib/canvas/frames.ts` lọc `gen` theo `variant`.

## 4. Quyết định (2026-12-24)

Duyệt §2. Câu hỏi về header nhị phân (khung C3 qua `Channel` không có `variant`/`roi`) được chốt như sau:

- Mỗi phiên có **một** bộ đếm `gen` đơn điệu, chung cho cả hai `variant`. Một mình `gen` đủ để ghép event với khung nhị phân của nó.
- Header trong `binary-frames.md` **không đổi**; `variant` và `roi` chỉ nằm ở event.
- Bên nhận bỏ khung cũ theo cặp (`sessionId`, `variant`): chỉ bỏ khi `gen` nhỏ hơn `gen` cuối đã nhận của **cùng** `variant`.

## 5. Hiện thực

T-U04-06 (PR #333). Luồng render của phiên (`session/open.rs`) render cả hai `variant` nên giữ bộ đếm; số thế hệ nội bộ của `RenderScheduler` không ra ngoài. `gen` của `dev://render-state` lấy từ cùng bộ đếm và chỉ theo khung "Đã chỉnh". Phần UI thuộc T-U04-07. Sửa tương ứng ở hợp đồng SPEC-U04: CHG-0046.
