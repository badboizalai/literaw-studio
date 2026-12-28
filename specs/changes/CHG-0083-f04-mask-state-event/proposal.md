---
id: CHG-0083
title: "SPEC-F04 — Đăng ký sự kiện dev://mask-state"
spec: SPEC-F04
status: Approved
owner: Tech Lead
---
# CHG-0083 — Đăng ký sự kiện `dev://mask-state`

## Bối cảnh

[Hợp đồng IPC của SPEC-M01](../../features/SPEC-M01-mask-engine/contracts/ipc-mask.md#2-event) dùng `dev://mask-state` để báo trạng thái mặt nạ AI và ngân sách nét cọ. [Danh mục sự kiện của SPEC-F04](../../features/SPEC-F04-typed-ipc/contracts/events.md) đã được duyệt và chưa có sự kiện này. T-M01-10 yêu cầu duyệt CHG trước khi triển khai.

## Thay đổi đề xuất

Bổ sung sự kiện có kiểu `dev://mask-state` vào danh mục F04. SPEC-M01 sở hữu payload JSON camelCase, giới hạn 4 KB sau tuần tự hóa.

| Trường | Kiểu | Ý nghĩa |
|---|---|---|
| `sessionId` | string | ID phiên chỉnh sửa |
| `version` | u32 | Phiên bản tham số tương ứng với trạng thái theo REQ-F04-07 |
| `maskId` | string | ID mặt nạ |
| `state` | `ok`, `ai_pending`, `ai_unavailable` | Trạng thái mặt nạ |
| `strokeBytes` | u32 | Tổng số byte của payload nét đã mã hóa trên toàn ảnh |
| `budgetWarn` | boolean | `true` khi `strokeBytes` vượt 1,5 MiB theo REQ-M01-18 |

Phát khi thao tác cập nhật trạng thái đã hoàn tất, khi ngân sách nét đã lưu thay đổi hoặc khi trạng thái AI của mặt nạ thay đổi. Phía nhận bỏ sự kiện có `version` nhỏ hơn phiên bản của phiên hiện hành. `job://done` với `kind = "ai.mask"` tiếp tục báo kết quả tác vụ AI theo hợp đồng M01.

Sau khi duyệt, khai báo sự kiện bằng `tauri_specta::Event` với tên tường minh, đăng ký trong IPC builder, tăng minor `apiVersion` theo REQ-F04-20, đồng bộ phiên bản UI và sinh lại `bindings.ts` cùng `ipc-schema.json`.

## Tiêu chí duyệt

- Tên, kiểu, giá trị enum và giới hạn 4 KB khớp hợp đồng M01. Hợp đồng sinh tự động có sự kiện mới và chạy lại bộ sinh cho kết quả giống hệt.
- TC-INT-MASK-005 kiểm tra cảnh báo ở 1,6 MiB, từ chối nét mới ở 2,1 MiB với `stroke_budget` và cập nhật ngân sách sau khi gộp hoặc hoàn tác. Các giới hạn hiện hành theo REQ-M01-18.
- Tech Lead duyệt đăng ký sự kiện trước khi T-M01-10 triển khai IPC và chạy TC-INT-MASK-001, TC-INT-MASK-004, TC-INT-MASK-005.

## Phê duyệt

Tech Lead (chủ dự án ủy quyền), 2026-12-28.

- Duyệt như đề xuất. Payload khớp hợp đồng M01 §2, thay đổi chỉ cộng thêm, không đổi sự kiện hiện có.
- `apiVersion` = bản trên `main` lúc merge cộng một minor.
