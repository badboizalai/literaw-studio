---
id: CHG-0086
title: Duyệt SPEC-R04-eyes-teeth-lips (đóng câu hỏi mở, Draft→Approved)
spec: SPEC-R04-eyes-teeth-lips
status: Approved
owner: Tech Lead
---
# CHG-0086 — Duyệt SPEC-R04-eyes-teeth-lips (Gate S1/S2)

Chủ dự án ủy quyền duyệt theo tiền lệ CHG-0001 (`8dd2b61`). Spec và plan lên v0.2 Approved. Tệp tasks dùng Active theo vòng đời speclint, với 10 task Todo. Phạm vi phát hành giữ các thao tác mắt/răng/môi của Concept §6 và FR-097…101. R06 tiếp tục sở hữu cảnh báo FR-129 và giới hạn tự động theo ngữ cảnh.

## 1. Quyết định đóng câu hỏi mở

| Câu hỏi | Quyết định và căn cứ |
|---|---|
| Q1 — L* răng | P95 L* ≤ 92 là trần cứng theo BR-013/DEC-079. L* trung bình sau > 90 là ngưỡng vàng theo FR-100 và luật G-12 của R06. Đo bằng Lab D50; ảnh gốc đã vượt ngưỡng giữ nguyên hoặc bớt vượt. |
| Q2 — G-12 | R06 dùng G-12 vàng trong v1 theo Gate G0 Q-13, DEC-084 và REQ-R06-14. R04 cung cấp L* trung bình của răng/lòng trắng và tỉ lệ tương phản mống mắt. Hoãn chỉ báo chạm trần riêng trên slider sau v1. |
| Q3 — Mặc định | Giữ bảng §6.1 cho ba mức tự động và mức 0 không tạo lớp. R06 dùng trần tự động theo level. Context Profile chọn level và BAP kiểm chứng giá trị trước phát hành; hoãn đồng bộ bảng Concept để có một nguồn mặc định. |
| Q4 — Môi | Giữ ba điều khiển thủ công `saturation`, `hue`, `gloss` theo FR-101, dùng `lips_color` làm nhãn nhóm. T-R04-08 cập nhật tooltip/guide và thêm key saturation/hue vi/en. |
| Q5 — Răng so với lòng trắng | `teeth_vs_sclera_dl` chỉ làm số đo tham khảo, null nếu thiếu vùng. Chiếu sáng từng vùng khác nhau; G-12 giữ phép đo của R06. |
| Q6 — Đỏ do flash | Hoãn sau v1 vì FR-098 chỉ đề cập mạch đỏ lòng trắng. Đổi màu mống mắt, trang điểm AI và catchlight nhân tạo cũng để sau v1. |
| Q7 — Monk/BAP | Dùng ảnh có model release và đủ 30 số đo hợp lệ cho từng nhóm/chỉ số. Thiếu thì ghi “không đủ dữ liệu”, gate chưa đạt theo DEC-031/072 và BLK-002. |
| Q8 — Hiệu năng | Giữ nguyên ngưỡng spec §5, chờ đo với T-R04-02 và TC-PERF-FEAT-001. Nếu Frangi không đạt, thử `V = 1` theo plan; dùng cùng một đường cho preview/export và kiểm lại chất lượng, Monk, hiệu năng trước bật cờ. |

## 2. Đồng bộ hợp đồng và tiêu chí

- P02 `params/2.json#/properties/retouch` và path-to-node ánh xạ `/retouch/layers` tới N15 `RetouchLayers`. R04 chạy sau `skin_tone`, trước R05 và dùng `MaskRefine::mask_at` của A04. Executor preview/export dùng chung qua CHG-0085.
- P13 v3 lưu `retouch` ở gốc tài liệu và trong state snapshot. R04 dùng chung envelope P02 và kiểu `FaceRef` của P13 với `faceId`/`bboxNorm`; lớp ghi `face_ref` cùng cấp `params`. Mặt runtime dùng id 16 hex; id legacy có quy tắc đọc của P13. Schema R04 bắt buộc `params`, kiểm khoảng và dùng mặc định trung tính khi chỉnh tay. Không cần bump schema hay migration.
- Dùng shape IPC của R01, gồm enum level `light`/`natural`/`studio`, xóa lớp auto qua `ret_layer_delete` ở mức 0, và một bước History. Cờ chất lượng M03/M04 trả info theo mặt/lớp trong `featureNotices`, giữ ngữ nghĩa skip toàn mặt của R01. `ret_get_metrics` dùng camelCase F04, cập nhật ở nền cho đúng phiên bản, thông số vùng vắng trả null. Mã lỗi F04 và key `common.error.*` lấy từ hợp đồng đã có.
- P04 giữ working linear Rec.2020 D65, chỉnh trong Oklab, kiểm giới hạn thực trong Lab D50 sau trộn/gamut map. Hiệu chỉnh cổng radial theo vùng ngoài đồng tử và kiểm catchlight, đầu vào vượt trần và opacity trung gian. AC khử đỏ dùng slider 70 cho mục tiêu giảm ≥ 50 %, vì hệ số 0,8 chỉ cho tối đa 48 % ở slider 60 trước các cổng.
- Phát hành dùng Reduced theo license M04, với Basic làm phương án lùi sau khi qua ship floor. Chất lượng mask thật, trần màu/tile, Monk/BAP và đo Tier C/Windows vẫn chờ kiểm chứng. Giữ cờ tắt cho tới khi đạt các điều kiện này.
