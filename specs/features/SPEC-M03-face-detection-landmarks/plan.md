---
id: PLAN-M03
spec: SPEC-M03
status: Approved
version: 0.2
---
# Kế hoạch kỹ thuật — SPEC-M03 (Face detection + 478 landmarks)

## 1. Kiểm tra hiến chương
| Điều | Đạt? | Ghi chú |
|---|---|---|
| 1 Offline/riêng tư | ✔ | Suy luận cục bộ (M02); landmark không log/không mạng; không embedding (REQ-M03-11) |
| 3 Hiệu năng | ✔ | Analysis image từ pyramid, cache theo hash ảnh, không tính lại khi kéo slider |
| 4 Chính xác/tham chiếu CPU | ✔ | Tiền/hậu xử lý Rust thuần là tham chiếu; GPU so CPU (AC-M03-09) |
| 7.4 Đa dạng da | ✔ | Gate bias Monk (REQ-M03-13); eval có quota tông da |
| 8 License | ⚠ | GREEN có điều kiện — cần `approval` Legal (Q11; entry `ship:false` tới khi có); full-range chỉ `dev_only`, không ship 1.0 (Q4) |
| 9 Clean-room | ✔ | Pipeline hiện thực từ tài liệu + mã/config MediaPipe **Apache-2.0** (được đọc; ghi attribution trong NOTICE nếu chuyển thể hằng số/bảng chỉ số); không dùng mã GPL |
| 12 Ổn định | ✔ | Không mặt/model thiếu → lỗi có mã; không panic |

## 2. Thiết kế
### 2.1 Vị trí & luồng
- Crate: `literaw-ai::face` (pre/post, adapter model) — dùng `InferenceService` (M02). Analysis image dựng ở `literaw-core::analysis` (CPU tham chiếu; pyramid P11, `GeomMap` P10), hiện thực trait `AnalysisSource` khai báo trong `literaw-ai::face` — đồ thị crate chỉ cho `literaw-core → literaw-ai` (`tools/check-crate-graph.sh`), nên `literaw-ai::face` không gọi ngược vào core.
- Graph (P02 Approved, đã merge trong `literaw-core::graph::registry` — spec Q6): node phụ `A01 AnalysisImage` (input: source + orientation + lens profile; sections: `[]`, `geometry.orientation`, `lens.profile`) → `A02 FaceAnalysis` (`NodeKind::Ai`, cache High). N14/N15 và M04 `A03` đọc `A02`. Đổi tham số develop sáng tạo không chạm A01/A02.
```mermaid
flowchart LR
  SRC[Source + pyramid P11] --> A01[A01 AnalysisImage<br/>sRGB8, L_A=2048, auto-exposure]
  A01 --> DET[Detect multi-scale<br/>P1 full 128² · P2 tiles 512 · P3 tiles@4096]
  DET --> NMS[Weighted NMS IoU 0.3<br/>bỏ hộp chạm biên tile]
  NMS --> ROI[ROI xoay theo mắt ×1.5<br/>crop 256² từ pyramid phù hợp]
  ROI --> LM[Landmark 478 + presence]
  LM --> ROI2{ROI từ landmark lệch >10%?}
  ROI2 -- có --> LM2[chạy lại 1 lần] --> OUT
  ROI2 -- không --> OUT[FaceSet: bbox, kp6, lm478, iod, face_w, pose, quality]
  OUT --> CACHE[(AiResultCache M02)]
  OUT --> A03[M04 A03 PersonParsing]
  OUT --> R0x[R01–R06]
```

### 2.2 Analysis image (A01)
1. Lấy mức pyramid nhỏ nhất có cạnh dài ≥ `L_A` = 2048 (P11; ảnh nhỏ hơn → dùng nguyên). Không gian: **khung O của `GeomMap` P10** = khử méo + orientation, trước phối cảnh/crop (Q8; ánh xạ `oriented_to_source`/`source_to_oriented`, T-P10-08). Dữ liệu: linear Rec.2020 (DEC-019) với WB as-shot, demosaic chất lượng preview.
2. Phơi sáng tự chuẩn hóa (không đọc slider người dùng): `Y = luminance(rgb)`; `g = clamp(0.18 / median(Y_center), 0.25, 8)` trong đó `median` tính trên vùng trung tâm 60% (bỏ 1% sáng nhất); `rgb' = g·rgb`; highlight nén mềm `x/(1+x)` từ 0,9 để tránh cháy mặt ngược sáng. Lý do: detector nhạy với mặt tối (da ngăm + ngược sáng) — giảm bias.
3. Rec.2020 → sRGB primaries (ma trận 3×3), gamut clip có chủ đích (Constitution 4.3: chỉ cho ảnh phân tích, ghi rõ), OETF sRGB, lượng tử u8.
4. `analysis_ctx_hash = blake3(source_fast_hash ‖ orientation ‖ lens_profile_hash ‖ L_A ‖ A01_impl_version)` (độc lập DevelopParams) — dùng nguyên hàm `literaw_core::graph::analysis_ctx_hash` đã merge; khóa A02 = `analysis_key(A02, params_hash(ai.face), ctx, model@version[])` (REQ-P02-26), không chứa provider (DEC-069).
- Ảnh JPEG/HEIF (không RAW): dùng ảnh decode (đã là display-referred) → chỉ resize + bước 2 nhẹ (gain trên linear hóa sRGB).

### 2.3 Phát hiện (BlazeFace short-range)
- **Input** `[1,128,128,3]` NHWC f32, chuẩn hóa [−1,1] = (v − 127,5)/127,5 (F03 đã xác minh). Letterbox giữ tỉ lệ, pad 0 (đen sau chuẩn hóa), lưu `(scale, pad_x, pad_y)`.
- **Anchors** (SSD, tham số công khai trong graph MediaPipe `face_detection_short_range` — xác minh T-M03-02): `num_layers=4`, `strides=[8,16,16,16]`, `input=128`, `anchor_offset=0.5`, `aspect_ratios=[1.0]`, `fixed_anchor_size=true`, 2 anchor/ô (thêm interpolated scale) → lưới 16×16×2 + 8×8×6 = **896** anchor; anchor `(cx, cy)` ∈ [0,1], w=h=1.
- **Giải mã** (reg `[1,896,16]`): `cx = reg[0]/128 + a.cx`, `cy = reg[1]/128 + a.cy`, `w = reg[2]/128`, `h = reg[3]/128`; keypoint k (k=0..5): `kx = reg[4+2k]/128 + a.cx`, `ky = reg[5+2k]/128 + a.cy`. Thứ tự keypoint MediaPipe: 0 mắt phải, 1 mắt trái, 2 đỉnh mũi, 3 giữa miệng, 4 tai phải, 5 tai trái (theo góc nhìn chủ thể — xác minh).
- **Score**: `s = sigmoid(clamp(raw, −100, 100))`; giữ `s ≥ det_threshold` (0,5).
- **Weighted NMS** (MediaPipe "WEIGHTED"): sắp theo score; với mỗi cụm IoU ≥ 0,3 so với hộp mạnh nhất, hộp + keypoint = trung bình có trọng số score; score cụm = max.
- **Đa tỉ lệ (REQ-M03-03):**
  - P1: toàn khung `L_A` → 128² (mặt chiếm ≳ 15% cạnh ngắn).
  - P2: tile 512² trên `L_A`, stride 384 (chồng 25%); ảnh 2048×1365 ⇒ 5×3 = 15 tile. Mặt phát hiện được ≳ 50–60 px trên `L_A` (≈ IOD ≳ 20 px trên `L_A`).
  - P3 (nhóm/không thấy mặt): tile 512² trên mức cạnh 4096 (≈ 10×7 = 70 tile; batch).
  - **Batch**: mặc định chạy tuần tự từng tile (F03 chưa kiểm batch động cho detector); chỉ batch khi `io` của entry lock có chiều batch −1 (T-M03-01). Gộp: ánh xạ hộp về `L_A`, loại hộp có cạnh cách biên tile < 4 px (trừ biên ảnh) khi tồn tại tile khác chứa trọn; NMS toàn cục.
- Đánh giá (Q4 — `dev_only`, không ship 1.0): BlazeFace full-range `[1,192,192,3]` (2304 anchor, lưới 48×48) cho P1+P2 nếu được duyệt — giảm số tile.

### 2.4 Landmark (Face Landmarks 478)
- **ROI** từ phát hiện: tâm = tâm hộp; góc `θ = −atan2(ky1 − ky0, kx1 − kx0)` (đưa đường mắt về nằm ngang; quy ước dấu xác minh); cạnh `s = 1.5·max(w,h)` (pixel `L_A`), vuông.
- **Lấy mẫu crop 256²**: chọn mức pyramid nhỏ nhất mà `s·(level_scale) ≥ 256` (ảnh 61MP mặt lớn → mức thấp, tránh crop 2000 px rồi thu nhỏ); ma trận affine `M` (xoay + scale + dịch) ánh xạ pixel crop → ảnh; lấy mẫu bilinear sau khi đã chọn mức (hệ số thu nhỏ còn lại ≤ 2× → không cần lọc thêm; > 2× → box prefilter). Biên ngoài ảnh: lặp biên (clamp) — ghi cờ `cut_by_frame` nếu > 10% ROI ngoài ảnh.
- **Output** (F03: 3 output): `landmarks [1,1,1,1434]` → 478×(x,y,z) theo pixel crop (z cùng thang x) + 2 flag; flag presence chọn theo tên trong `io` của lock (T-M03-01), áp sigmoid nếu là logit (REQ-M03-05).
- **Về toạ độ ảnh**: `p_img = M · (x, y, 1)ᵀ`; chuẩn hóa theo kích thước analysis space; `z_img = z · s/256`.
- **ROI lần 2**: từ landmark: góc theo khóe mắt ngoài hai bên (chỉ số trong `landmark-regions.md`, vd. 33/263 — Q12), tâm = tâm bbox landmark, cạnh = 1.5·max(bbox landmark); nếu tâm lệch > 10% s hoặc |Δθ| > 5° → chạy lại một lần, lấy kết quả lần 2.
- **Thước đo**: `iod_px` = khoảng cách tâm hai mống mắt (iris center 468 / 473 — Q12) trên **ảnh gốc** (nhân hệ số analysis→gốc); `face_w` = khoảng cách cặp điểm gò má/viền mặt rộng nhất (vùng `cheek_*`); `face_h` = trán (giữa) → cằm.
- **Pose ước lượng** (cho cờ & R05, không cần chính xác cao): roll = θ; yaw = `asin(clamp((d_nose_to_left_cheek − d_nose_to_right_cheek)/(face_w), −1, 1))` xấp xỉ; pitch từ tỉ lệ (mũi–cằm)/(mắt–mũi) so tham chiếu mặt chuẩn (canonical face model MediaPipe, Apache) — sai số chấp nhận ±10°.
- **face_id**: `blake3(round(cx·64), round(cy·64), round(w·32))` của hộp trên analysis space chuẩn hóa → u64; ổn định cho cùng ảnh; ghép lại sau biến đổi bằng IoU (REQ-M03-15).
- **Cờ chất lượng**: `too_small` (iod_px < 12), `profile` (|yaw| > 45°), `occluded_partial` (≥ 20% landmark có độ tin cậy z bất thường/ra ngoài ROI — heuristic; v1 đơn giản: phần landmark ngoài ảnh), `low_light` (median Y vùng mặt trên analysis < 0,05 trước gain), `cut_by_frame`.

### 2.5 Tile/độ phân giải cho 24–61MP — tóm tắt
| Ảnh | `L_A` | P2 tile | P3 mức | Crop landmark lấy từ |
|---|---|---|---|---|
| 24MP 6000×4000 | 2048×1365 | 15 tile | 4096×2731, ~70 tile | mức pyramid ≥ 256 px trên ROI (thường 1/4–1/8) |
| 45MP 8256×5504 | 2048×1365 | 15 | 4096×2731 | như trên |
| 61MP 9504×6336 | 2048×1365 | 15 | 4096×2731 | như trên |
→ Chi phí detect gần như không đổi theo MP; khác biệt chỉ ở thời gian dựng pyramid (P11, đã có cho preview).

### 2.6 Chuyển đổi model (kế thừa F03)
| Bước | Công cụ (license — xác minh T-M02-02) | Đầu ra |
|---|---|---|
| Tải `face_landmarker.task` chính thức, sha256 | `fetch_upstream.py` | lock `files[]` (format `task`) |
| Giải nén → `face_detector.tflite`, `face_landmarks_detector.tflite` | `zipfile` | |
| TFLite → ONNX opset ≥ 17, giữ NHWC hoặc chèn transpose (theo kết luận F03) | `tf2onnx` (Apache-2.0 ?) | `*.fp32.onnx` |
| Batch động cho detector (nếu khả thi) | sửa `dim_param` bằng `onnx` (Apache-2.0) | |
| fp16 `keep_io_types=True` | `onnxconverter-common` (MIT ?) | `*.fp16.onnx` |
| Parity vs TFLite (NME ≤ 0,5% IOD fp32; ≤ 1,0% fp16), từng tầng (box, ROI, landmark) | `parity.py` + `ai-edge-litert` (Apache-2.0 ?) | báo cáo model-qa |
| Ghi `conversion` (tool+version+lệnh), sha256, `io`, `canary` | `speclint models` | entry lock v2 |
- Bảng anchor sinh bằng script từ tham số và **kiểm bằng so sánh với anchors TFLite reference** (unit test có file `anchors_128.bin` sinh từ reference — dữ liệu số, không phải mã).
- NOTICE: thêm attribution MediaPipe (Apache-2.0) cho model và cho bảng chỉ số landmark/tham số anchor chuyển thể.

## 3. Contracts
- `contracts/face_types.rs` (trait + struct), `contracts/landmark-regions.md`, `contracts/models.lock.m03.json`, `contracts/ipc-face.md`.

## 4. Chiến lược kiểm thử
| Lớp | Nội dung | TC |
|---|---|---|
| Unit | analysis ctx hash độc lập DevelopParams; letterbox/unletterbox nghịch đảo (proptest, lỗi ≤ 1e-4); anchors = reference; decode box/keypoint; weighted NMS (bảng ca); affine ROI ↔ nghịch (proptest); ghép tile (hộp chạm biên); face_id ổn định; pose dấu đúng trên mặt tổng hợp xoay | TC-UNIT-FACE-001…007 |
| Golden (accuracy) | NME 34 điểm; recall/FP; nhóm; bias Monk; ổn định độ phân giải | TC-INT-AI-003, TC-GOLD-FACE-001…004 |
| Integration | model thiếu/bị chặn; cache không tính lại khi kéo slider; xoay → tính lại; ảnh nhóm; không mặt; IPC + kênh nhị phân; riêng tư log/mạng; CPU↔GPU; ghép faceId sau đổi lens; 24 vs 61MP | TC-INT-FACE-001…009 |
| Perf | §5 theo tier; ảnh nhóm; cache hit | TC-PERF-FACE-001…003 |
| E2E | chọn mặt bằng bàn phím, overlay FR-104, thông báo không mặt vi/en | TC-E2E-FACE-001 |
- Mock backend (M02 `InferenceBackend` giả trả output TFLite đã ghi) cho unit/integration không cần GPU; output reference `.npz` lưu LFS nội bộ (không ảnh mặt trong repo công khai — dùng mặt tổng hợp/CC0 cho fixture công khai).

## 5. Protocol đánh giá & dữ liệu (consent / model release)
### 5.1 Bộ dữ liệu
| Bộ | Nội dung | Quy mô đề xuất | Phân loại (07_TEST_DATA §6) |
|---|---|---|---|
| `eval-face-portrait` | chân dung đơn/đôi, đa ngữ cảnh 15 Context Profile (cưới, kỷ yếu, áo dài, studio, ngoài trời nắng gắt, ngược sáng hoàng hôn, đèn vàng tungsten, neon đêm) | ≥ 300 ảnh / ≥ 150 người | RESTRICTED |
| `eval-face-group` | ảnh nhóm 10–50 người (kỷ yếu, cưới, sự kiện) | ≥ 40 ảnh, ≥ 1.000 mặt | RESTRICTED |
| `eval-face-hard` | nghiêng 30–75°, kính (cận/râm), khẩu trang, nón lá/mũ che bóng, tay che, tóc mái dày, trang điểm cô dâu đậm, trẻ em (đồng ý phụ huynh — cân nhắc loại trừ), người cao tuổi, râu | ≥ 150 ảnh | RESTRICTED |
| `eval-face-negative` | không có người | 100 ảnh | PUBLIC (CC0) |
| `fixture-face-public` | mặt tổng hợp/CC0 đã xác minh cho CI công khai | 20 ảnh | PUBLIC |
- **Quota tông da (Monk Skin Tone Scale, CC BY 4.0):** nhóm 1–3, 4–5, 6–7, 8–10, mỗi nhóm ≥ 30 người khác nhau; người Việt/Á chiếm ≥ 60% tổng (`07_TEST_DATA` §4: Monk 3–7 trọng tâm). Thiếu nhóm 1–2/8–10 → Q9 (nguồn đối tác/stock có quyền "ML evaluation" bằng văn bản).
- **Nhãn:** hộp mặt (mọi mặt IOD ≥ 12 px); 34 điểm landmark (Q3) cho subset 200 mặt (đơn + hard); Monk do 2 người gán độc lập (bất đồng > 1 mức → người thứ 3); metadata: tuổi nhóm, giới (tự khai, tùy chọn), kính/khẩu trang/che, ánh sáng. Công cụ: **CVAT** (MIT) hoặc **Label Studio** (Apache-2.0) **tự host cục bộ/VPC** — không dịch vụ gán nhãn cloud bên thứ ba (07_TEST_DATA §6 "Cấm gửi ảnh RESTRICTED tới dịch vụ AI/cloud bên thứ ba").
- **Chống thiên lệch pre-label:** 30% ảnh gán nhãn từ đầu (không pre-label) để đo ảnh hưởng neo (anchoring) — nếu NME(pre-label) vs NME(scratch) khác > 0,5% IOD, toàn bộ subset landmark gán từ đầu.
- **Chất lượng nhãn:** inter-annotator NME ≤ 2% IOD trên 10% mẫu; hộp IoU ≥ 0,9.
### 5.2 Đồng ý & pháp lý
- Mỗi người trong ảnh RESTRICTED có **Model Release** (`07_TEST_DATA` §5.1) với phạm vi **"kiểm thử, đánh giá AI nội bộ"** (đủ cho M03 eval; **không** cho huấn luyện — Track B cần tick riêng). Sổ release `releases/`; CI chặn ảnh thiếu/hết hạn `release_id`.
- Pháp lý: **Luật 91/2025/QH15 + NĐ 356/2025** (DEC-026, BLK-011) — dữ liệu khuôn mặt là dữ liệu cá nhân nhạy cảm: đồng ý rõ ràng, mục đích giới hạn, quyền rút (xóa ≤ 30 ngày + tái tạo báo cáo), hồ sơ đánh giá tác động nếu Legal yêu cầu. (`07_TEST_DATA_MANAGEMENT` còn trích NĐ 13/2023 — thay theo DEC-026.)
- Lưu trữ: bucket private mã hóa, truy cập theo vai trò; chạy eval trên **runner tự host** (không CI công khai); báo cáo chỉ số tổng hợp, không ảnh mặt.
### 5.3 Quy trình chạy
1. `cargo run -p literaw-eval -- face --set eval-face-portrait --provider cpu|gpu --precision fp32|fp16` → JSON per-image (hộp, landmark, thời gian) cục bộ.
2. Chấm: matching hộp–GT bằng IoU ≥ 0,5 (Hungarian); recall/precision theo bucket IOD; NME = mean_i‖p_i − g_i‖ / IOD_gt trên 34 điểm; p95; theo vùng.
3. Bias: chỉ số theo nhóm Monk; khoảng tin cậy 95% bootstrap (1.000 mẫu, theo người); gate dùng ước lượng điểm, báo CI để quyết định cỡ mẫu.
4. Báo cáo `reports/bias-m03-<date>.md` + `verification.md`; chặn release nếu chênh recall > 5 điểm % (DEC-031) hoặc một nhóm n ≥ 30 không đạt ngưỡng §5 spec (Gate G-AI, `05_IMPLEMENTATION_MASTER_PLAN`); vượt mục tiêu thiết kế (≤ 2 điểm %, ≤ 0,5% IOD) → issue + QA/PM ký (spec Q10).

## 6. Rollout
- Feature flag `face_analysis` đến khi AC-M03-04/05 đạt; trước đó R0x dùng fixture `FaceSet`.
- Sidecar: v3 (P13 Approved) đã có `face_ref` (Q7); migration `face_index → face_ref` (`legacy:k`) và ghép lúc mở ảnh do P13 (`FaceRefResolver`, T-P13-CHG2-03) dùng `match_faces` của M03.
- Cache AI version theo `A01/A02 impl_version`; đổi thuật toán → miss có chủ đích.

## 7. Rủi ro & spike
| Rủi ro | Giảm thiểu |
|---|---|
| Mặt nhỏ trong ảnh nhóm bị trượt | P3 + Q4 full-range; đo recall theo bucket IOD |
| Ngược sáng/da ngăm → trượt (bias) | Auto-exposure ở A01; quota hard cases; gate bias |
| Sai quy ước anchor/keypoint/dấu góc | So từng tầng với TFLite reference (F03 parity), test bảng |
| Landmark lệch khi ROI cắt biên | Cờ `cut_by_frame`; R0x giảm cường độ/không auto |
| Eval set thiếu Monk cực trị | Q9; báo "không đủ dữ liệu" thay vì pass |
| Chi phí P3 trên CPU | Chỉ khi bật nhóm/không thấy mặt; batch; hủy được (M02) |

## 5. Rollout — ánh xạ template
Xem mục «6. Rollout» phía trên (đánh số khác do plan này chia mục theo nội dung); mục này giữ tiêu đề theo `specs/_templates/plan.md`.

## 6. Rủi ro — ánh xạ template
Xem mục «7. Rủi ro & spike» phía trên (đánh số khác do plan này chia mục theo nội dung); mục này giữ tiêu đề theo `specs/_templates/plan.md`.
