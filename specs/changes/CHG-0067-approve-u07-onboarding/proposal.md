---
id: CHG-0067
title: Duyệt SPEC-U07-onboarding (đóng câu hỏi mở, đồng bộ hợp đồng, Draft→Approved)
spec: SPEC-U07-onboarding
status: Approved
owner: Tech Lead
---
# CHG-0067 — Duyệt SPEC-U07-onboarding (Gate S1/S2)

> Thực hiện theo ủy quyền duyệt của chủ dự án (tiền lệ `8dd2b61` / `CHG-0001`, `CHG-0053`). Đóng tám câu hỏi Q-U07-01…08. `spec.md`, `plan.md` lên v0.2 `Approved`, `tasks.md` `Active`. Phạm vi: hoàn tất v1, không thêm tính năng. Không sửa spec `Approved` nào, không sửa `specs/README.md` hay `06_CONSISTENCY_DECISIONS.md` (đợt sync sau).

## 1. Quyết định đóng câu hỏi mở

| Câu hỏi | Quyết định | Căn cứ |
|---|---|---|
| **Q-U07-01** (số bước tour) | 6 bước. | DEC-103; bao đủ 5 bước FR-172. |
| **Q-U07-02** (thể loại → ngữ cảnh) | Giữ 8 thể loại, ánh xạ bằng `genre-mapping.json`. Bỏ mức retouch khỏi bảng. Hợp nhất luân phiên, tối đa 6. | DEC-103. Bản nháp đặt Kỷ yếu = Vừa, trái BR-009 (Nhẹ); hồ sơ L04 đã giữ giá trị này. Nối đuôi có thể loại hẳn thể loại chọn thứ ba và không khớp ví dụ ở AC-U07-06. |
| **Q-U07-03** (ngôn ngữ) | vi chọn sẵn bất kể OS, chỉ gợi ý English. | DEC-103, FR-157. |
| **Q-U07-04** (command mới) | Chấp nhận `onboarding_*`, `app_gpu_selftest`, `samples_list/open`; U07 sở hữu cả. | DEC-104; U09 (Approved) đã chờ `app_gpu_selftest` từ U07. |
| **Q-U07-05** (ảnh mẫu) | Cài kèm, không tải mạng. Ảnh có người cần CC0 và model release đã ký. Chưa có ảnh → manifest rỗng, tour ẩn. | Điều 1, Điều 9, 04_IP_CLEAN_ROOM_POLICY mục 6. |
| **Q-U07-06** (≤ 60 s) | Thời gian hệ thống ≤ 6 s Tier B / ≤ 10 s Tier C; người dùng trung vị ≤ 60 s; tour không tính. | DEC-103. |
| **Q-U07-07** (đích xuất trong tour) | Không đích riêng: hộp thoại Xuất thật với mặc định của P12 (cạnh bản sao ảnh mẫu). | Không ghi vào Pictures khi người dùng chưa chọn; không thêm mã. |
| **Q-U07-08** (hỏi lại khi nâng cấp) | Không ở v1; bỏ cờ `reprompt`, vẫn lưu `setupVersion`. | Mặc định của spec; phạm vi v1. |

**Hoãn sau v1:** hỏi lại wizard khi nâng cấp; nút "Mở ảnh mẫu" ở trạng thái rỗng thư viện (U02 chưa khai, cần CHG U02); thư mục xuất riêng cho tour. Checklist khởi đầu (FR-175) và KPI onboarding vẫn ngoài phạm vi như trước.

**Bỏ khỏi bản nháp:** registry chèn bước wizard. Không spec nào dùng và trái REQ-U07-03/DEC-144 (đúng 4 bước); thay bằng sự kiện nội bộ `onboarding_finished` mà plan của D06 đã chờ.

## 2. Đồng bộ với mã đã merge và spec Approved

- **Sự kiện tour:** bản nháp dùng `lib://opened`, `dev://params-changed.origin`, `preset:amount-committed` và `job://done.kind`, đều không có trong mã. Nay U07 có một bộ chuyển đọc nguồn đã merge (`source` của `DevParamsChanged`, `compareStore.peek`, `kind` ở `job://progress`); không spec nào phải thêm sự kiện.
- **Phân loại GPU:** không dùng `app_get_info.gpu` (đang là `null` nên sẽ báo nhầm "CPU"). Tier dùng chung hàm NFR-025 với `gpu_list_adapters` (T-U09-05); bản nháp trỏ tới ngưỡng ms/MP của P11, vốn không tồn tại.
- **Khả dụng của bước tour:** `app_get_info.features` không tồn tại; nay xét theo control có trong DOM. "Vùng sáng" không có ở chế độ Một chạm, nên bước 4 có mục tiêu thay thế là nút Tự động.
- **Mã lỗi:** bỏ `E_IO` (không có trong `ErrorCode`); không còn lệnh hủy self-test (lời gọi không phải job).
- **Safe mode (Q-F06-05):** không chạy self-test, tránh vòng lặp sập khi driver lỗi ngay ở lần chạy đầu.
- **Cài đặt:** khóa snake_case `context.suggested_profiles`, đúng khối `context` của `settings.schema.json` v2. Ngữ cảnh mặc định cho ảnh mới (REQ-L04-22) do L04 quyết khi được duyệt.
- **State:** bỏ `completedSteps` và `sampleCopied` (không nơi nào đọc).
- **U09:** nút "Bật lại gợi ý" trong mục Gợi ý & hướng dẫn giao cho T-U07-05; ý nghĩa T-U07-02 và T-U07-05 mà T-U09-13 phụ thuộc được giữ nguyên.
- **`tasks.md`:** 12 task `Todo`, đủ Depends (id có thật), Files, Routing, Test trước. Thêm T-U07-12 (ảnh mẫu thật, cần người).

## 3. Rủi ro còn lại

1. **Ảnh mẫu chưa có:** cần PM/Legal chọn ảnh và ký model release. Không có thì v1 phát hành không có tour (FR-172, FR-174 đều mức S); wizard và coach mark không bị chặn.
2. **Kích thước bộ cài:** tới 40 MB RAW cạnh mục tiêu ≤ 70 MB và cổng CI 80 MB (DEC-125), chưa đo. T-U07-12 đo trước khi gộp ảnh.
3. **Safe mode chưa có trong mã:** `app_get_state.safeMode` luôn `false` cho tới T-F06-08, nên rủi ro lặp sập ở self-test còn tới lúc đó.
4. **Chưa có ý kiến người thật:** bảng ánh xạ thể loại (Trend Curator) và thời gian ≤ 60 s / ≤ 3 phút chỉ được xác nhận ở usability T-U07-10.
5. **Đợt sync tài liệu:** 05_API_CONTRACTS §11, TC-E2E-020 và các TC-*-ONB trong docs/08-qa, 05_ONBOARDING §1 (ngôn ngữ theo OS, mức retouch theo thể loại), `06_CONSISTENCY_DECISIONS.md`, `specs/README.md`.
