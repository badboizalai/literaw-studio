---
id: CHG-0072
title: Duyệt SPEC-R01-skin-smoothing
spec: SPEC-R01-skin-smoothing
status: Approved
owner: Tech Lead
---
# CHG-0072 — Duyệt SPEC-R01-skin-smoothing (Gate S1/S2)

Chủ dự án ủy quyền duyệt đặc tả và kế hoạch v1 theo tiền lệ `8dd2b61` (CHG-0001). `spec.md` và `plan.md` lên v0.2 Approved. `tasks.md` ghi `approval_status: Approved` và `status: Active` theo enum của speclint và tiền lệ CHG-0065. Mười ba task v1 ở trạng thái Todo; `verification.md` tiếp tục ghi bằng chứng triển khai khi có.

## 1. Quyết định Q1–Q12

| Câu hỏi | Quyết định và lý do |
|---|---|
| Q1 — TRS | Dùng biên độ trung bình có trọng số của P sau/trước trên ROI má ở W_f = 384 px. DEC-071/088 chốt TRS_min = 1,00/0,75/0,55/0,40, G-01 < 0,9× ngưỡng và G-02 < 0,15. Level 0 là identity; chỉ level 1–3 áp mục tiêu trung bình +0,10. Cờ độ tin cậy loại ROI thiếu mẫu khỏi gate và phải báo số mẫu bị loại. |
| Q2 — Hiệu quả Neutral-gray | Đo độ lệch chuẩn T+M để loại khối C. Các dải giảm 20–28 / 28–36 / 34–40 % với dnb 30/50/80 giữ biên FR-080 và chứa mục tiêu 30 % của US-056 ở mức giữa. TRS ≥ 0,80 tại texture 90. |
| Q3 — ΔE | Đo ΔE00 của thành phần màu ở cùng L* trong Lab D50, ngưỡng ≤ 2. Giữ giới hạn trị tuyệt đối ΔH*ab ≤ 1,0, trị tuyệt đối ΔC*ab ≤ 2,0 và các giới hạn sáng trung bình/hue riêng, phù hợp FR-094 và DEC-072/073. |
| Q4 — Kiểu và dữ liệu cũ | Lớp mới ghi mode và mức phần trăm nguyên 0–100 (DEC-078, CHG-006); giữ float cho fs_radius, radius, flow_pct theo P13. Tái dùng migration số P13 rồi đọc bí danh algo/smooth/tex_keep tại R01, ưu tiên tên chuẩn. Nếu thiếu thông số trong dữ liệu legacy, dùng High-pass khi không có algo, amount/texture/dnb lần lượt 0/100/0 để tránh tự thêm hiệu ứng. Không nhân lại phần trăm hoặc ghi lại khi chỉ đọc. |
| Q5 — Monk | Bổ sung dữ liệu có release ở hai đầu thang. Giữ bốn nhóm 1–3/4–5/6–7/8–10, n ≥ 30 mặt có số đo hợp lệ mỗi nhóm, gate 0,05 TRS/5 điểm %, mục tiêu 0,03/3 điểm %. Thiếu dữ liệu hoặc vượt ngưỡng thì chưa bật mặc định liên quan (BLK-002, DEC-031). |
| Q6 — Hiệu năng | NFR-010 áp riêng High-pass 24MP (≤ 80 ms preview, ≤ 1,5 s render đủ). Giữ ngân sách CPU B+C ≤ 2,5 s và đo riêng trong T-R01-12. |
| Q7 — UX | Giữ wire light/natural/studio, dùng lại smooth_natural/medium/strong với nhãn Nhẹ/Vừa/Cao (ảnh viện) và Light/Medium/High (studio). Tooltip và guide vi/en dùng mức thực, hướng dẫn xem trước/sau và kiểm kết cấu theo Concept §5.3. |
| Q8 — D&B tay | R01 sở hữu FR-093 (DEC-077). Dùng codec lrs1, khung O và dab M01 đã merge; mỗi nét một bước History theo DEC-062. |
| Q9 — Tạo khối | Hoãn FR-095 sau v1 theo DEC-077 và phạm vi PO. |
| Q10 — Trần level | 20/35/50 áp cho mặc định và nguồn tự động. Slider chỉnh tay 0–100, R06 giữ quyền cảnh báo (BR-014, DEC-085, Hiến chương 7.1). |
| Q11 — Context Profile | Lấy level đã khai báo, làm tròn phần trăm rồi kẹp trần. Profile nguồn dùng skin_retouch_level, hợp đồng L04/R06 dùng retouch.retouch_level_default. Graduation/aodai level 1, prewedding level 2 theo DEC-089. Lệnh với level tường minh ưu tiên lựa chọn người dùng. |
| Q12 — Hằng số | Giữ 0,85/0,75/0,9 và cổng 3–6σ̂, 2,5–5σ̂ cho tham chiếu v1. BAP/benchmark xác nhận; đổi hằng hoặc mặc định cần CHG và review golden. |

## 2. Phạm vi v1 và đồng bộ hợp đồng

- **Giữ trong v1:** High-pass, tách tần số, Neutral-gray tự động, D&B tay và grayscale quan sát để đáp ứng FR-080. Toggle grayscale dùng Space/Enter trên control; chỉ đổi trạng thái viewer. **Hoãn sau v1:** backend/model/cờ và chế độ UI AI (FR-082), tạo khối FR-095, tùy chọn mịn thân/cổ, Contrast Curve và sắp xếp lại lớp. Đọc lớp đã lưu `mode:"ai"` bằng freqsep với cùng amount/texture, báo info và giữ dữ liệu lưu. Chuyển hạng mục backend khỏi đồ thị v1.
- **Graph/cache:** P02 `/retouch/layers` → N15 (N14 + mask A04); Heal/Clone/Remove ở N04R, `/heal/ops` (CHG-006). Thứ tự da cố định DEC-074. Dải thô dùng chung ROI chuẩn; khóa bao phủ ảnh trước lớp, mask và tham số hình dạng. Chỉ cường độ ghép dải dùng lại cache. Áp gain D&B sau khi chuẩn bị trường hiệu chỉnh chưa nhân cường độ, rồi mới kẹp. B0 tile dùng kernel hữu hạn có halo; gate tile/CPU/GPU giữ trong spec.
- **Màu và mask:** dùng `OklabWork` và WGSL Rec.2020 tuyến tính của P04; CIELAB D50 chỉ đo. Tận dụng `FaceSet`, `MaskSet.face_owner` và A04 R8 đã merge. Đường v1 là Reduced; Basic dùng khi đạt gate M04, cả hai lưu capability `lite` theo P13. Bỏ qua mặt < 64 px hoặc mask tin cậy thấp khi chạy tự động; người dùng có thể chọn mask cọ.
- **Sidecar:** giữ params/2 và sidecar/3. Schema R01 bổ sung chi tiết lớp với tham chiếu tới hai phong bì đã có. Lưu `retouch.layers` ở gốc sidecar, `ai` và `face_ref` cùng cấp lớp theo DEC-151, brush ở `mask.ref`; không nhúng pixel AI. Khóa JSON lưu khác tên wire IPC theo quy ước F04.
- **IPC/i18n:** các lệnh sửa lớp và số đo mới được giao T-R01-10, dùng FaceSet/History sẵn có, kiểu sinh và mã lỗi F04 hiện hữu, cùng key `common.error.*`. Áp tự động lặp lại chỉ thay lớp `auto:true`; ghi nguyên tử. `ret_get_metrics` trả số đo phiên bản hiện tại; R06/R0x bổ sung trường tổng hợp khi triển khai. T-R01-11 dùng lại key UI hiện có, thêm các key điều khiển/skip/fallback và nhãn History trong vi/en. Không cần API mới cho R02/R03 để chạy R01.

## 3. Bằng chứng còn chờ

QA/Imaging cần xác nhận BLK-002, BAP/golden, sai số Gaussian và parity/hiệu năng trên cấu hình đích. S1/S2 duyệt phạm vi, tiêu chí và hợp đồng. Kết quả triển khai sẽ được ghi trong `verification.md`. Chỉ mục và sổ DEC do đợt đồng bộ tiếp theo cập nhật.
