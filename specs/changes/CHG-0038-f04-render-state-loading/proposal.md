---
id: CHG-0038
title: SPEC-F04 — cộng thêm trạng thái 'loading' cho dev://render-state
spec: SPEC-F04
status: Approved
owner: Tech Lead
---
# CHG-0038 — `dev://render-state{state:'loading'}`

## 1. Vấn đề

REQ-P11-04 và AC-P11-03 (SPEC-P11, Approved) yêu cầu trạng thái `loading` khi RAW chưa decode xong. `contracts/events.md` của F04 (Approved) chỉ có `idle|rendering|refining`. CHG-0020 (Q-P11-03) đã chốt hướng: CHG cộng thêm nhỏ vào F04, duyệt trước phần event của T-P11-04.

## 2. Đề xuất (chỉ cộng thêm)

1. `events.md`: `dev://render-state` có `state:'loading'|'idle'|'rendering'|'refining'`.
2. `RenderPhase::Loading` trong `crates/literaw-app/src/ipc/events.rs`.
3. `open_image` (`session/open.rs`) phát đúng 1 lần khi luồng nền bắt đầu decode, với `quality:'interactive'`, `gen:0`, `version` = `paramsVersion` lúc đó, `ms:0`. Khung đầu phát `rendering` như hiện tại, nên chuỗi là `loading → rendering → idle` (AC-P11-03).
4. Tăng minor `apiVersion` (REQ-F04-20); sinh lại `ipc-schema.json`, `bindings.ts`; cập nhật `UI_API_VERSION`.

## 3. Ảnh hưởng khi duyệt

- Mã: các tệp ở §2 và TC-INT-PYR-001 (`crates/literaw-app/tests/open_nonblocking.rs`) thêm `Loading` vào đầu chuỗi mong đợi.
- UI: T-P11-05 dùng trạng thái này cho nhãn `view.status.loading_raw`.

## 4. Câu hỏi mở cho người duyệt

- **Báo lỗi decode:** `dev_open_image` trả về trước khi decode xong, nên `E_DECODE_*` không còn đi qua giá trị trả về của lệnh như `05_API_CONTRACTS` ghi, và F04 chưa có event nào để báo. Hiện `open_image` gọi callback `on_failed(IpcError)`; session vẫn mở. Đề xuất thêm event `dev://open-failed` `{sessionId, error: IpcError}`; cần chốt vì không có nó UI sẽ ở mãi trạng thái `loading`.

## 5. Quyết định (2026-12-23)

Duyệt §2 và event `dev://open-failed {sessionId, error: IpcError}`: phát đúng 1 lần khi decode nền lỗi (không phát khi hủy), sau đó không có `render-state` nào của lần mở đó. Hiện thực ở T-P11-18.
