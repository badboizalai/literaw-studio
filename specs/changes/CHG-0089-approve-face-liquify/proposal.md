---
id: CHG-0089
title: Duyệt SPEC-R05-face-liquify (đóng câu hỏi mở, Draft→Approved)
spec: SPEC-R05-face-liquify
status: Approved
owner: Tech Lead
---
# CHG-0089 — Duyệt SPEC-R05-face-liquify tại Gate S1/S2

Chủ dự án ủy quyền duyệt theo tiền lệ CHG-0001 (`8dd2b61`). Phạm vi hoàn tất v1, không thêm tính năng ngoài v1. [Spec](../../features/SPEC-R05-face-liquify/spec.md) và [plan](../../features/SPEC-R05-face-liquify/plan.md) lên v0.2 `Approved`; [tasks](../../features/SPEC-R05-face-liquify/tasks.md) đặt `status: Active` theo enum `speclint`, 11 task ở trạng thái `Todo`. [Verification](../../features/SPEC-R05-face-liquify/verification.md) giữ `Draft` chờ bằng chứng triển khai.

## 1. Quyết định đóng câu hỏi mở (Q1–Q12)

| Câu hỏi | Quyết định và căn cứ |
|---|---|
| Q1 — Liquify % | Dùng hai thước đo theo DEC-080 và SPEC-R06 (CHG-0073): `disp_max_pct = 100·max ‖q_i − p_i‖ / I` (chuẩn hóa theo **IOD**, không phải `face_w`) trên `jaw_contour ∪ nose ∪ lips_outer` (không gồm mắt) cho trần level 0/2/4/5 %, trần ngữ cảnh `face` và G-04; và `% đổi bộ phận` cho trần tuyệt đối (mắt 15 %, hàm 10 %, …) và G-03/G-04. |
| Q2 — Giữ nhận diện | Bộ giữ hình học Procrustes trên 478 landmark (`id_drift ≤ 0,05` IOD tuyệt đối; trần level `0/0,015/0,025/0,035`) là bắt buộc trong v1 (DEC-081, SPEC-M03 REQ-M03-11, SPEC-R06 CHG-0073 Q4). Embedding (`retouch_liquify_embed`, `identity_check`) **hoãn sau v1**; giữ `embed_sim: Option<f32>` luôn `None` ở v1 để tương thích R06. |
| Q3 — Trán (`forehead`) | **Hoãn sau v1** vì 478 landmark không có đường chân tóc. V1 có đúng 9 slider; giữ key `retouch.liquify.forehead` trong locale nhưng ẩn khỏi UI v1 và cập nhật guide `#liquify-mat` ở T-R05-09. |
| Q4 — Kéo landmark FR-104 | **Hoãn sau v1.** V1 chỉ cung cấp overlay landmark chỉ xem sau warp (REQ-R05-22, mở rộng `LandmarkOverlay.svelte` của M03); chỉnh tự do dùng `liquify_manual` (FR-103). |
| Q5 — Mở khóa trần tuyệt đối | **Không mở khóa ở v1** (Hiến chương 7.1). Trần tuyệt đối REQ-R05-04 là mức slider ±100 ở mọi chế độ/nguồn; trần level/ngữ cảnh là cứng với nguồn tự động và là ngưỡng cảnh báo mềm qua R06 khi chỉnh tay. |
| Q6 — Tooltip catalog §12 | Cập nhật `tooltip_long` và guide vi/en ở T-R05-09 theo thang v1 (±100 = trần tuyệt đối REQ-R05-04, khớp ngưỡng cảnh báo R06 G-03/G-04). |
| Q7 — Mặt nghiêng 30–45° | Giữ mốc duy nhất `profile` (`|yaw| > 45°`) của M03 cho vô hiệu hóa ở v1 (tránh nhảy bậc do ước lượng pose ±10° và giữ tính tuyến tính `scale_to_caps`); dải 30–45° được bảo vệ liên tục bởi Jacobian, Procrustes và `asym_pct` (G-13), kiểm thêm trong BAP T-R05-11. |
| Q8 — FTO MLS & Hough | Theo DEC-082, MLS (Schaefer 2006) và Hough xác suất nằm trong phạm vi rà soát RISK-018. Giữ hiện thực clean-room (không mã LSD AGPL) và trait `WarpField` cho phương án dự phòng TPS; cờ `retouch_liquify_v1` tắt cho tới khi Legal xác nhận FTO bằng văn bản. |
| Q9 — Ngân sách §5 & lưới 65² | Giữ bảng §5 và cấu hình khởi đầu (65², `MlsMode::Similarity`, `ε = (0,002·W)²`) làm mục tiêu chấp nhận v1, xác nhận ở spike T-R05-02 và bench T-R05-07 (đổi giá trị đã khóa cần CHG). |
| Q10 — Landmark phái sinh | Không sửa SPEC-M03 đã Approved. R05 tự suy ra các điểm phái sinh (`jaw_contour`, `chin_tip`, `nose_tip`, `subnasale`, `nose_alar_left/right`, `mouth_corner_left/right`) từ vùng đã xuất bản trong `crates/literaw-ai/src/face/regions.rs`, đối chiếu `NME34` trong test T-R05-03. |
| Q11 — G-03 đỏ mắt | Đã chốt **12 %** theo DEC-083 và SPEC-R06 (Approved, CHG-0073 Q2); trần tuyệt đối mắt của R05 giữ 15 % theo DEC-080. |
| Q12 — Chủ sở hữu FR-103 | Đã chốt theo DEC-086: SPEC-R05 sở hữu FR-103 (`liquify_manual` trên lưới 1/8). |

## 2. Đồng bộ với mã đã merge và spec Approved

- **P02 / P11 / P13:** `/retouch/layers` ánh xạ tới `N15` cuối chuỗi (`… → R04 → liquify_face → liquify_manual`, DEC-074/117) trong executor dùng chung `crates/literaw-core/src/graph/develop.rs` (T-P11-19, CHG-0085). `liquify.schema.json` đổi `$id` sang `https://literaw.app/schema/retouch/liquify.v1.json` và `$ref` trực tiếp `params/2.json#/$defs/retouch_layer_envelope`, `sidecar/3.json#/$defs/retouch_layer` và `face_ref` (`faceId` + `bboxNorm`, DEC-151). Không cần bump schema hay migration vì P13 v3 đã có hai loại lớp và miễn trừ `grid_w`/`grid_h`. Sửa `LiquifyFaceParams::default()` để `protect_lines = true` khớp REQ-R05-14/schema.
- **P10 / M03 / M04 / M05:** Ánh xạ landmark analysis space (khung O) → pixel N15 (khung S mức ℓ) dùng `GeomMap::oriented_to_source` chia tỉ lệ tầng pyramid (khớp `CoordMap` M01). Đồng bộ tên vùng M03 trong `liquify-models.md` (`eye_left/right`, `iris_left/right`, `brow_left/right`). Bổ sung fallback loại vùng mặt/cổ hình học cho phát hiện đường thẳng nền khi mask `MaskClass::Person` chưa khả dụng (cấp Basic/None). Sửa quy ước dấu ánh xạ ngược `b = v + U_m` trong `warp-math.md` §6 cho Push/Pucker/Bloat.
- **L01 / U08 / R06:** Đồng bộ REQ-R05-11 với SPEC-L01 (`retouch.layers` là `never` ở v1) và SPEC-U08 (DEC-106 / REQ-U08-08: xác nhận + chỉ áp khi đúng một mặt hợp lệ). R06 đọc trực tiếp `LiquifyMetrics` (đã có `disp_max_pct` theo IOD) và `ImageLiquifyMetrics` (`image_line_bend_count`).
- **IPC / i18n / đường dẫn repo:** Dùng `crates/literaw-app/src/ipc/`, `crates/literaw-gpu/shaders/retouch/`, `crates/literaw-gpu/src/nodes/`, `crates/literaw-testkit/tests/` và `ui/src/lib/panels/retouch/LandmarkOverlay.svelte` (đã có từ M03) thay cho các đường dẫn cũ `src-tauri/`, `literaw-golden/`, `kernels/`, `viewer/`. Liquify tay dùng chuỗi lệnh `ret_liquify_brush_{begin,append,end,cancel}` theo mẫu nét cọ M01 (`mask_stroke_*`); overlay sau warp dùng `ret_liquify_overlay` (không sửa enum `ret_set_overlay` của R01). Tách chuỗi trạng thái/History sang `common.liquify.*` và `common.history.*` để `retouch.liquify.*` chỉ chứa tool-leaf 4 trường theo `locale.schema.json` F05; tái dùng `common.error.*` của F04.

## 3. Rủi ro còn mở trước phát hành

1. **FTO RISK-018 (DEC-082):** Legal chưa xác nhận bằng văn bản cho MLS và Hough xác suất; cờ `retouch_liquify_v1` phải giữ tắt tới khi xong.
2. **Chất lượng thuật toán & hiệu năng:** spike T-R05-02 (similarity vs rigid vs TPS, gợn giữa neo, mật độ lưới) và số đo Windows/GPU theo tier (T-R05-07) chưa chạy.
3. **BLK-002 / Monk / BAP:** chưa có đủ ảnh có model release cho 4 nhóm Monk (n ≥ 30/nhóm) và kết quả BAP "tự nhiên"/"nhận ra người" (T-R05-10, T-R05-11).
4. **Đợt đồng bộ tài liệu sau:** cập nhật `specs/README.md`, `06_CONSISTENCY_DECISIONS.md` và mô tả BR-012 (đổi mẫu số sang IOD theo DEC-080).
