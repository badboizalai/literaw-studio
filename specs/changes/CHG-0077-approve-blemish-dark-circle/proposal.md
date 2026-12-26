---
id: CHG-0077
title: Duyệt SPEC-R02-blemish-wrinkle-dark-circle
spec: SPEC-R02-blemish-wrinkle-dark-circle
status: Approved
owner: Tech Lead
---
# CHG-0077 — Duyệt SPEC-R02-blemish-wrinkle-dark-circle (Gate S1/S2)

Chủ dự án ủy quyền duyệt đặc tả và kế hoạch v1 theo tiền lệ `8dd2b61` (CHG-0001). `spec.md` và `plan.md` lên v0.2 `Approved`. `tasks.md` ghi `approval_status: Approved`, `status: Active` theo enum của speclint; mười hai task v1 ở trạng thái Todo. `verification.md` chờ bằng chứng triển khai.

## 1. Quyết định Q1–Q9

| Câu hỏi | Quyết định và lý do |
|---|---|
| Q1 — Ngưỡng phát hiện | Heuristic phát hành khi recall ≥ 0,75 và precision ≥ 0,80, luôn duyệt tay (DEC-075). Trượt floor thì chưa phát hành luồng tự động. Ngưỡng 0,85/0,80 của FR-089 áp cho classifier hậu v1. |
| Q2 — Engine heal | Gọi thẳng `HealEngine::heal` của M06 (REQ-M06-18, T-M06-08). Bỏ cổng `SkinHealPort` riêng. LaMa hoãn (DEC-064). |
| Q3 — Bộ nhãn | Phần giữ kín ≥ 100 ảnh và ≥ 30 mặt mỗi nhóm Monk, chia 60/40 theo người nên tổng bộ ≥ 250 ảnh. Dùng lại ảnh BAP có release kiểm thử; không huấn luyện ở v1. |
| Q4 — Tàn nhang | Giữ mặc định, như nốt ruồi và sẹo (Hiến chương 7.4, Concept §4.1). |
| Q5 — Ngân sách | Bảng §5 tính p95 cho mỗi mặt; ảnh nhóm báo riêng tổng sáu mặt. |
| Q6 — Ranh giới | R02 giữ quầng thâm (FR-086, Should). Nếp nhăn (FR-085, Could) hoãn sau v1. Đỏ da lan tỏa thuộc R03, mạch máu mắt thuộc R04. |
| Q7 — ID ngữ cảnh | Dùng `newborn`, `elderly`, `mens`, `corporate` có sẵn; alias `male` → `mens` (DEC-097). Không tạo profile mới. |
| Q8 — Lưu điểm | Chỉ lưu điểm đã áp hoặc người dùng bỏ chọn rõ ràng. P13 v3 đã liệt kê ba loại lớp; không bump schema. |
| Q9 — Hệ số | Giá trị trong hợp đồng là baseline; hiệu chỉnh trên split 60 % rồi đóng băng `impl_version`. Đổi ngưỡng đã khóa cần CHG. |

## 2. Quyết định bổ sung khi đối chiếu

- **Nguồn patch được lưu theo điểm (`spots[].src`).** Việc chọn nguồn phải tránh mọi ứng viên của lần dò, nhưng ứng viên thô không được lưu. Nếu chọn lại lúc mở ảnh, cùng một sidecar có thể cho pixel khác. Lưu nguồn giữ preview, export và lần mở sau giống nhau.
- **ID điểm** lượng tử tọa độ ở 1e-6 thay cho 1e-4, vì 1e-4 có thể trùng ở mặt nhỏ trong ảnh lớn. ID chỉ ổn định với cùng đầu vào; khi đầu vào đổi, dò lại ghép với điểm đã lưu theo vị trí.
- **Đo tương phản và kind trên CPU;** GPU chỉ tìm cực trị, để hai đường cho cùng danh sách.
- **Không tự dò lại khi kéo slider Develop.** Kết quả cũ trả `E_INVALID_STATE` khi áp; người dùng dò lại.
- **Lớp tự động và lớp tay:** `ret_blemish_apply` tạo lớp `auto: false`; `ret_apply_auto` không ghi đè lớp đó.
- **IPC:** hợp đồng mới `contracts/ipc-blemish.md`. `ret_blemish_apply` bỏ `engine`, thêm `detectionId` và `deselectedIds`; `ret_blemish_detect` thêm `keepFreckles`, `faceIds`. Không có mã lỗi mới, không thêm giá trị cho `ret_set_overlay`.
- **Đồng bộ mã đã merge:** bỏ `literaw-golden` và `kernels/`, dùng `literaw-testkit`, `literaw-gpu/shaders` và `src/ipc`; mask dùng `UnderEyeL/R`, `Protect` của `literaw-ai`; mặt dùng `require_faces`; job dùng `JobKind::Ai`. `/retouch/layers` vẫn ánh xạ N15; `$id` schema theo `literaw.app`.
- **i18n:** dùng anchor có thật `#xoa-vat-the` và `#da-nang-cao`. Tooltip `retouch.heal.auto_detect` đang ghi "AI phát hiện", T-R02-08 sửa cho đúng heuristic.

## 3. Hoãn sau v1

Nếp nhăn (task số 09, REQ-R02-13), classifier (task số 11, REQ-R02-06), LaMa cho khuyết điểm, thêm điểm hoặc cọ riêng của R02 (dùng công cụ M06), tự dò lại. ID task, AC và TC tương ứng được giữ, không dùng lại.

## 4. Rủi ro và bằng chứng còn chờ

1. **SPEC-M06 còn Draft.** T-R02-04 chờ T-M06-08; bật heal còn chờ xác nhận FTO (DEC-040/067). Nếu chữ ký `HealEngine` đổi khi duyệt M06, R02 cập nhật theo.
2. **Heuristic có thể trượt floor DEC-075.** Chưa có số đo nào; T-R02-02 đo sớm. Không hạ ngưỡng để qua gate.
3. **BLK-002:** chưa có bộ ảnh có release đủ nhóm Monk. Thiếu mẫu thì không chọn sẵn điểm và không bật quầng thâm tự động.
4. Hiệu năng, BAP và parity GPU chưa đo.

## 5. Đợt đồng bộ sau

`specs/README.md`, `06_CONSISTENCY_DECISIONS.md`, và `docs/07-engineering/05_API_CONTRACTS.md` (hai lệnh `ret_blemish_*`, cùng M06 Q10).
