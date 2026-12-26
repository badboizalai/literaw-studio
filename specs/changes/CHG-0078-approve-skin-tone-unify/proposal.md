---
id: CHG-0078
title: Duyệt SPEC-R03-skin-tone-unify tại Gate S1/S2
spec: SPEC-R03-skin-tone-unify
status: Approved
owner: Tech Lead
---
# CHG-0078 — Duyệt SPEC-R03-skin-tone-unify

Chủ dự án ủy quyền duyệt Gate S1/S2 theo CHG-0001 (`8dd2b61)). Spec và plan lên v0.2 Approved. Tasks ghi `approval_status: Approved`, `status: Active` theo enum speclint; 12 task đều Todo. Phạm vi là hoàn tất v1.

## Quyết định Q1–Q9

| Câu hỏi | Quyết định và lý do |
|---|---|
| Q1 — Trần chroma | DEC-076 chốt C*ab ×[0,85; 1,10], hue ≤ 4°/pixel, ΔL* trung bình ≤ +6 (≤ +4 corporate), sàn chống xám và tăng ΔE mặt–cổ ≤ 0,5. Kiểm trên Lab D50; nếu ước lượng Amount không đạt thì giảm và đo lại. |
| Q2 — Phép biến đổi | LCh Oklab tương đối trên da theo DEC-073/076, với trọng số P08. Đường cong HSL toàn cục thuộc P07. FR-088 được cụ thể hoá bằng công thức tương đối nhằm giữ màu nền và tông gốc. |
| Q3 — Nhãn | Giữ id/key `cool_white`/`warm_white`. Đổi nhãn vi/en sang “Da sáng lạnh”/“Da sáng ấm” và “Bright cool skin”/“Bright warm skin”; giữ tên gốc CN/EN trong tooltip dài, bỏ cách gọi theo Douyin. DEC-076, 09_BEAUTY §2.5. |
| Q4 — Đo đều màu | FR-084 dùng ΔE00 giữa vùng sau chuẩn hoá cùng L* để đo chroma–hue và giữ khối sáng tối của mặt. Ghép da thân dùng giới hạn ΔL riêng và ΔE00 đầy đủ khi đo mặt–cổ. |
| Q5 — Mật ong | `honey` nằm trong v1 khi qua Monk/BAP, theo Concept Q-11 và DEC-076. Đây là lựa chọn không làm sáng. Mặc định `keep` và chỉ đổi tông khi người dùng chọn. |
| Q6 — IPC | Dùng lệnh R01 và level wire `light\|natural\|studio`; giữ `cool\|warm\|keep` và thêm `cream\|honey`. L01 dùng id lưu `cool_white`/`warm_white`, được ánh xạ khi áp recipe. R03 chốt phong bì, info và lỗi; task hiện thực cập nhật API minor, bindings và tài liệu API. |
| Q7 — Phạm vi tông da | Hoãn phân loại và khuyến nghị theo Fitzpatrick/Monk, khớp tông giữa người và album, cùng UI mask cọ riêng. L04 sở hữu gợi ý ngữ cảnh; R06 quyết định cảnh báo. R03 chỉ xử lý theo mask và lựa chọn tường minh. |
| Q8 — Bảng v1 | Giữ bảng preset và hệ số 0,8/0,5/0,85 làm tham chiếu khóa. Đo G3/SYN-TONE, chạy golden, Monk và BAP rút gọn; chỉ bật tông đã đạt. Hoãn khảo sát 100+ người. Đổi số cần CHG, review golden và quyết định tương thích trước khi đổi cách render dữ liệu đã lưu. |
| Q9 — Công bằng | DEC-072/031 chốt ≤ 1° chênh góc giữa nhóm, ≤ 5 điểm % chênh tỉ lệ và mục tiêu ≤ 3 điểm %. Dùng bốn nhóm Monk và CI95 theo R01; thiếu mẫu hợp lệ thì gate chưa đạt. |

## Đồng bộ hợp đồng v1

- P02 `/retouch/layers` vào N15 từ N14 và A04; thứ tự DEC-074 đặt khử đỏ/đều màu trước mịn/D&B, preset sau. Dùng Gaussian chuẩn hóa theo DEC-072; hoãn gộp pass. CPU/GPU dùng chung thống kê ROI và giá trị đầu vào đã bao phủ bởi cache key. P08 đã nhân alpha trong `protect_weight`; áp mask đúng một lần.
- Reduced là đường v1. M04 đã tạo `neck` theo mặt; dùng làm tham chiếu/đo. Cấp Basic, thiếu mask thân đáng tin cậy, hoặc nhiều mặt với mask thân toàn cục thì dùng đường chỉ mặt và bỏ ghép thân. Bỏ qua áp tự động khi mặt nhỏ, thiếu mask hay low confidence theo R01/M04. Giữ trần/điều kiện chất lượng và hiệu năng của spec.
- P13 đã có ba type; giữ params/2 và sidecar/3. Số nguyên 0–100, `face_ref` cùng cấp `ai`, id preset lưu riêng với Amount; lớp legacy thiếu dữ liệu bảo toàn và passthrough, round-trip qua migration hiện có. Giữ dữ liệu cũ khi tông chưa được mở cho lựa chọn mới.
- R01/R06 dùng `SkinMetrics` Lab D50 của chồng lớp da; `face_neck_de` là cặp trước/sau hoặc null. P07 `skin_shift` ở testkit để đối chiếu, số đo runtime đi qua lớp/phiên bản R01. Dùng `ResolvedContext.max_delta_l` của R06. `newborn` bỏ qua áp tự động R03; `corporate` chặn riêng tông tự động; chọn keep chỉ gỡ tông auto, giữ lớp thủ công. Thông báo trạng thái trong `common.retouch` theo F05; control giữ chuẩn DEC-007.
- Tác động trực tiếp FR-084/087/088, dùng Context Profile và số đo cho FR-128/129. FR-041 thuộc P07/U03; phân loại của FR-130 hoãn. NFR về parity, hiệu năng, đa dạng, riêng tư và A11y giữ các gate spec. Golden, dữ liệu có release (BLK-002), Monk/BAP, kiểm Reduced và số đo tier là bằng chứng phát hành còn chờ trong `verification.md`.
