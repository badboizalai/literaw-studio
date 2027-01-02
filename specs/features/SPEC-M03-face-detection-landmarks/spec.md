---
id: SPEC-M03
title: "Face detection + 478 landmarks (MediaPipe Face Detector/BlazeFace + Face Landmarker, ONNX), đa khuôn mặt, ảnh 24–61MP, NME + bias test theo Monk Skin Tone"
status: Approved         # Draft|Review|Approved|Implementing|Verified|Done|Superseded
version: 0.2
owner: AI/Retouch Engineer (A/R) · Imaging Lead (C — analysis image) · QA (C — eval set, bias) · Legal (C — license, dữ liệu sinh trắc)
refs:
  fr: [FR-067, FR-078, FR-095, FR-102, FR-104, FR-105, FR-138]
  us: [US-053, US-064, US-067, US-069, US-080]
  nfr: [NFR-011, NFR-018, NFR-025, NFR-034, NFR-045, NFR-046]
  adr: [ADR-006]
  dec: [DEC-001, DEC-004, DEC-026]
  risk: [RISK-004, RISK-005, RISK-007, RISK-013]
  blk: [BLK-002, BLK-007, BLK-008, BLK-011]
  depends: [SPEC-M02, SPEC-F03, SPEC-P01, SPEC-P02, SPEC-P11]
  consumers: [SPEC-M04, SPEC-R01, SPEC-R02, SPEC-R04, SPEC-R05, SPEC-R06]
---
# SPEC-M03 — Phát hiện khuôn mặt + 478 landmark

> Thuật ngữ: Concept Clarity §2 (Retouch, Guardrail, Beauty Quality Model §4 "D. Trung thực"). Hiến chương Điều 1.3 (ảnh không rời máy), 4.2 (tham chiếu CPU), 7.4 (đa dạng màu da), 8.3, 12.1. Kiến trúc: `04_AI_SUBSYSTEM.md` §1, §6, §7; `05_RETOUCH_ENGINE.md` §1, §5 (landmark cho liquify, `face_w`). Model & license: `13-open-source/02_AI_MODEL_LICENSE_MATRIX.md` §2 (GREEN có điều kiện), BOM #8. Runtime: SPEC-M02 (Approved). Kết quả spike: SPEC-F03 (Approved — `report.md`, `verification.md`, `contracts/inference-backend.md` §3; Q1).

## 1. Bối cảnh & mục tiêu
Mọi tính năng retouch chân dung (mịn da R01, khuyết điểm/quầng thâm R02, mắt/răng/môi R04, liquify R05, guardrail R06) và mask bộ phận người (M04) bắt đầu từ câu hỏi "khuôn mặt ở đâu, các điểm mốc nằm đâu". M03 cung cấp `FaceSet` — danh sách khuôn mặt với hộp, 6 keypoint, **478 landmark** (MediaPipe Face Landmarker, gồm 10 điểm mống mắt), tư thế ước lượng, thước đo chuẩn hóa (IOD, `face_w`) và cờ chất lượng — chạy **cục bộ**, **ổn định với ảnh 24–61MP**, **nhiều khuôn mặt** (cưới, kỷ yếu, nhóm), và **công bằng giữa các tông da** (Monk 1–10). Không nhận dạng danh tính, không embedding.

Người hưởng lợi: retoucher ảnh viện/cưới (retouch 1 click đúng mặt), photographer kỷ yếu (ảnh nhóm), người dùng da ngăm (không bị bỏ sót mặt).

## 2. Phạm vi
- **Trong phạm vi:**
  - Model: MediaPipe **Face Detector (BlazeFace short-range)** và **Face Landmarks (478)** trích từ `face_landmarker.task` chính thức, chuyển ONNX fp32 (fp16 chỉ khi qua parity GPU theo M02; đầu vào từ F03); **BlazeFace full-range** chỉ là entry `dev_only` để đánh giá (T-M03-09), không ship ở 1.0 (Q4).
  - **Analysis image**: ảnh sRGB 8-bit chuẩn hóa phơi sáng, dựng từ preview pyramid (P11) độc lập tham số develop sáng tạo, trong khung O của `GeomMap` (P10 REQ-P10-15 — Q8).
  - Phát hiện đa tỉ lệ (full-frame + tile chồng lấn) + weighted NMS; ROI xoay theo mắt; landmark trên crop độ phân giải phù hợp; tinh chỉnh ROI lần 2; ánh xạ về toạ độ chuẩn hóa ảnh.
  - `FaceSet` contract (landmark 478, keypoints, pose, IOD, `face_w`, `face_h`, cờ chất lượng, face_id ổn định) + vùng landmark có tên (`landmark-regions.md`) cho M04/R0x.
  - Executor thật cho node đồ thị `A01 AnalysisImage`, `A02 FaceAnalysis` (đã khai báo trong P02 REQ-P02-23…32, mã `literaw-core::graph::registry` — Q6), cache qua `AiCachePort`/`analysis_key` (P02) do `AiResultCache` (M02) hiện thực.
  - IPC `ret_analyze_faces` + overlay landmark (FR-104) qua kênh nhị phân; trạng thái "không có mặt" (`E_NO_FACE`).
  - Bộ đánh giá: detection AP/recall, NME (subset điểm có nhãn), bias theo Monk; protocol dữ liệu có model release.
- **Ngoài phạm vi (Out of scope):**
  - Mask da/tóc/mắt/môi (M04) — M03 chỉ cung cấp landmark + vùng polygon thô (danh sách chỉ số).
  - Liquify/warp (R05), guardrail displacement (R06) — chỉ cung cấp `face_w`, `iod` làm thước.
  - Blendshapes / face transformation matrix của Face Landmarker (không dùng).
  - Nhận dạng/đối sánh danh tính, gom nhóm theo người (face clustering — Should, sau 1.0), identity guard embedding (05_RETOUCH §7 — v1.1).
  - Pose cơ thể (MediaPipe Pose — R07, v1.1/v2).
  - Video/tracking.

## 3. Yêu cầu (EARS)
| ID | Loại | Yêu cầu | Nguồn |
|---|---|---|---|
| REQ-M03-01 | Ubiquitous | Hệ thống SHALL chỉ dùng model `mediapipe-face-detector-short` và `mediapipe-face-landmarks-478` qua `ModelRegistry`/`LicenseGate` của M02; entry lock SHALL có đủ 3 license, sha256, nguồn chính thức và `conversion`. `mediapipe-face-detector-full` SHALL chỉ tồn tại dạng entry `dev_only` (đánh giá, Q4) và không được ship ở 1.0. | DEC-001, Constitution 8.3, 02_LICENSE_MATRIX §2 |
| REQ-M03-02 | Event | WHEN cần phân tích khuôn mặt cho một ảnh, hệ thống SHALL dựng **analysis image** sRGB 8-bit (cạnh dài `L_A` = 2048 px, hoặc kích thước gốc nếu nhỏ hơn) từ preview pyramid trong khung O của `GeomMap` P10 (đã khử méo ống kính + áp orientation, trước phối cảnh/crop — REQ-P10-15), với WB as-shot và phơi sáng tự chuẩn hóa, **không** phụ thuộc tham số develop sáng tạo (tone, HSL, look, mask, retouch). | 04_AI §7, REQ-P02-12 |
| REQ-M03-03 | Event | WHEN phát hiện, hệ thống SHALL chạy detector ở: (P1) toàn khung letterbox 128²; (P2) lưới tile vuông cạnh 512 px trên `L_A`, chồng lấn 25%; (P3, chỉ khi bật "Ảnh nhóm" hoặc P1+P2 không thấy mặt nào) tile 512 px trên mức pyramid cạnh dài 4096; rồi gộp bằng weighted NMS (IoU 0,3), bỏ phát hiện chạm biên tile (trừ biên ảnh) khi có tile chồng lấn chứa trọn. | 04_AI §1 (tile), FR-138 |
| REQ-M03-04 | Event | WHEN có một phát hiện score ≥ `det_threshold` (mặc định 0,5), hệ thống SHALL tạo ROI vuông xoay theo đường hai mắt (keypoint 0→1), cạnh = 1,5 × max(w,h) của hộp, lấy mẫu crop 256² từ mức pyramid nhỏ nhất có cạnh ROI ≥ 256 px (lọc chống răng cưa), chạy landmark, ánh xạ 478 điểm về toạ độ ảnh chuẩn hóa bằng affine nghịch; rồi tạo ROI lần 2 từ landmark và chạy lại một lần nếu ROI lệch > 10% cạnh. | 04_AI §6, F03 contract §3 |
| REQ-M03-05 | Unwanted | IF điểm hiện diện khuôn mặt (face flag) < `presence_threshold` (mặc định 0,5) THEN hệ thống SHALL loại khuôn mặt đó khỏi `FaceSet` và ghi `rejected_count`. | |
| REQ-M03-06 | Ubiquitous | `FaceSet` SHALL chứa mọi mặt qua ngưỡng, sắp theo diện tích giảm dần; landmark SHALL được tính cho tối đa `max_landmark_faces` mặt lớn nhất (param `ai.face.max_landmark_faces`, mặc định 16, khoảng 1–32 theo REQ-P02-31; Q5); mặt nhỏ hơn `min_face_iod_px` (mặc định 12 px trên ảnh gốc) chỉ có hộp, cờ `too_small`. | FR-138, 07_TEST_DATA §4 |
| REQ-M03-07 | Ubiquitous | Mỗi `Face` SHALL có: `face_id` ổn định (xác định từ vị trí, không danh tính), `bbox`, `score`, 6 keypoint, 478 landmark (x,y chuẩn hóa 0..1 theo analysis space; z tương đối), `iod_px` (ảnh gốc), `face_w` (khoảng cách hai gò má — landmark vùng `cheek_left/right`), `face_h`, `roll/yaw/pitch` ước lượng, cờ chất lượng {`too_small`, `profile` (|yaw| > 45°), `occluded_partial`, `low_light`, `cut_by_frame`}. | 05_RETOUCH §5.1 |
| REQ-M03-08 | Ubiquitous | Kết quả SHALL được cache bằng `AiResultCache` (M02) với khóa `analysis_key(A02, params_hash(ai.face), analysis_ctx_hash, model@version[])` của P02 (REQ-P02-26), trong đó `analysis_ctx_hash` = blake3(`source.fast_hash` ‖ orientation ‖ `lens_profile_hash` ‖ `L_A` ‖ `A01.impl_version`) (hàm `literaw_core::graph::analysis_ctx_hash` đã merge) và tùy chọn phân tích nằm trong `params_hash(ai.face)`; khóa không chứa provider/precision (DEC-033, DEC-069) — chỉnh tham số develop SHALL không làm tính lại; `FaceSet` SHALL xác định: CPU bit-identical; GPU sai khác landmark ≤ 0,5 px trên crop 256². | REQ-M02-20, NFR-034 |
| REQ-M03-09 | Unwanted | IF không tìm thấy mặt nào THEN hệ thống SHALL trả `FaceSet` rỗng và các command phụ thuộc trả `E_NO_FACE` (i18n), UI ẩn nút retouch tự động và gợi ý thao tác tay; không crash. | 05_RETOUCH §8 Robust, 05_API_CONTRACTS §7 |
| REQ-M03-10 | Event | WHEN `ret_analyze_faces{sessionId}` được gọi, hệ thống SHALL trả (từ cache nếu có) `{faces:[{faceId, bbox, confidence, landmarksCount, quality, sizeClass}]}` trong JSON ≤ 16 KB; landmark đầy đủ (để vẽ overlay FR-104) SHALL đi qua kênh nhị phân (header `LRAW`, `kind=LANDMARKS`). | REQ-F04-08, FR-104 |
| REQ-M03-11 | Ubiquitous | Landmark, hộp, pose SHALL chỉ tồn tại trong bộ nhớ, cache AI cục bộ và (dạng tham chiếu `faceId`) trong sidecar; SHALL không được log (chỉ số lượng/thời gian), không gửi qua mạng/telemetry/crash; M03 SHALL không tính embedding/danh tính. Bảo vệ nhận dạng khi liquify (R05/R06) SHALL là kiểm tra hình học trên landmark M03 (sai khác Procrustes / IOD ≤ 0,05 — DEC-081); embedding (nếu có) nằm ngoài M03, tùy chọn, cục bộ, chỉ trong bộ nhớ và qua LicenseGate (DEC-081, DEC-108). | Constitution 1.3–1.4, 07_SEC §6, BLK-011, DEC-081 |
| REQ-M03-12 | State | WHILE entry lock M03 chưa có `requirements.providers ∋ directml` (thêm sau gate parity GPU thật), M03 SHALL chạy CPU fp32 (mặc định); WHILE DirectML được bật, M03 SHALL dùng provider/precision do M02 chọn — fp16 chỉ khi entry qua parity fp16 và `ai.force_fp32 = false`; kết quả SHALL đạt cùng ngưỡng chính xác (§5) trên mọi provider/precision được bật. | REQ-M02-11, ADR-013, DEC-052, F03 SQ6 |
| REQ-M03-13 | Ubiquitous | M03 SHALL đạt ngưỡng chính xác §5 trên bộ eval (plan §5) **ở từng nhóm Monk có n ≥ 30** và ngưỡng **công bằng**: gate phát hành chênh recall phát hiện giữa các nhóm Monk ≤ 5 điểm % (DEC-031); mục tiêu thiết kế M03 chênh recall ≤ 2 điểm %, chênh NME trung bình ≤ 0,5% IOD. Vượt gate hoặc một nhóm không đạt ngưỡng §5 → chặn release (Gate G-AI); vượt mục tiêu thiết kế → mở issue theo dõi, QA + PM ký trong `verification.md`. | Constitution 7.4, DEC-031, 07_TEST_DATA §4, 04_AI §6.1 #6 |
| REQ-M03-14 | Optional | WHERE người dùng bật "Ảnh nhóm" (hoặc Context Profile `yearbook`/`wedding` group), hệ thống SHALL chạy P3 và dùng giới hạn landmark hiệu lực = 32 (mức tối đa của `ai.face.max_landmark_faces`, REQ-P02-31). | FR-128, FR-138, REQ-P02-31 |
| REQ-M03-15 | Event | WHEN người dùng xoay/lật ảnh hoặc đổi profile ống kính, hệ thống SHALL vô hiệu `FaceSet` (khóa đổi) và tính lại lười khi có tính năng cần; `face_ref` trong sidecar SHALL được ghép lại theo REQ-P13-29: `faceId` trùng → nếu không, IoU(`bboxNorm`, hộp đã biến đổi) lớn nhất ≥ 0,5 → nếu không, layer `unbound` (không áp, không xóa). M03 cung cấp `match_faces`; `FaceRefResolver` thuộc P13 (T-P13-CHG2-03). | REQ-P02-25, REQ-P13-29, 06_DATA_MODEL |
| REQ-M03-16 | Unwanted | IF model chưa có/bị chặn (M02) THEN M03 SHALL trả `E_MODEL_REQUIRED`/`E_AI_FAILED{reason}` và retouch tự động bị tắt; brush thủ công vẫn dùng được. | REQ-M02-03 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-M03-01** (REQ-M03-01, REQ-M03-16)
  - Given lock chứa 2 entry M03 hợp lệ (ship sau `approval`), When `speclint models --profile release`, Then pass; When xóa file landmark khỏi store, Then `ret_analyze_faces` → `E_MODEL_REQUIRED`, UI retouch auto ẩn, brush hoạt động.
  - Kiểm chứng: TC-INT-FACE-001
- **AC-M03-02** (REQ-M03-02, REQ-M03-08)
  - Given ảnh RAW 24MP đã phân tích, When kéo exposure/HSL/LUT 50 lần, Then không lần nào chạy lại detector (đếm span = 0) và `FaceSet` giữ nguyên; When xoay 90°, Then khóa đổi và lần truy vấn kế tiếp tính lại; hộp sau xoay khớp hộp cũ đã biến đổi (IoU ≥ 0,95).
  - Kiểm chứng: TC-UNIT-FACE-001, TC-INT-FACE-002
- **AC-M03-03** (REQ-M03-03, REQ-M03-06, REQ-M03-14)
  - Given ảnh nhóm kỷ yếu 40 người (IOD 20–60 px trên ảnh 45MP) trong bộ eval, When bật "Ảnh nhóm", Then recall ≥ 0,95 cho mặt IOD ≥ 20 px, không phát hiện trùng (cùng mặt 2 hộp IoU > 0,3) và 32 mặt lớn nhất có landmark (8 mặt còn lại chỉ hộp, REQ-M03-14); tắt "Ảnh nhóm" → tối đa 16 mặt lớn nhất có landmark (mặc định), còn lại chỉ hộp.
  - Kiểm chứng: TC-GOLD-FACE-002, TC-INT-FACE-003
- **AC-M03-04** (REQ-M03-04, REQ-M03-07, REQ-M03-13)
  - Given bộ eval (plan §5) có nhãn người cho subset 34 điểm, When chạy pipeline (CPU fp32 và, nếu entry bật DirectML, GPU theo precision của entry — REQ-M03-12), Then NME trung bình ≤ 3,5% IOD (TC-INT-AI-003), p95 ≤ 7% IOD; mặt nghiêng |roll| ≤ 45°: NME ≤ 4,5%.
  - Kiểm chứng: TC-INT-AI-003, TC-GOLD-FACE-001
- **AC-M03-05** (REQ-M03-13)
  - Given bộ eval phân nhóm Monk (1–3, 4–5, 6–7, 8–10) với n ≥ 30 người/nhóm, When chạy, Then mọi nhóm có n ≥ 30 đạt ngưỡng §5, chênh recall ≤ 5 điểm % giữa mọi cặp nhóm (gate DEC-031); chênh recall ≤ 2 điểm % và chênh NME ≤ 0,5% IOD được báo cáo là mục tiêu thiết kế (vượt → issue); nhóm n < 30 ghi "không đủ dữ liệu" (không pass ngầm); báo cáo `reports/bias-m03-<date>.md` có CI 95% (bootstrap).
  - Kiểm chứng: TC-GOLD-FACE-003
- **AC-M03-06** (REQ-M03-05, REQ-M03-09)
  - Given 100 ảnh không có người (phong cảnh, đồ vật, thú cưng, hoa văn; ảnh có tượng/poster mặt người tách riêng, không tính vào negative) trong bộ negative, When chạy, Then ≤ 2 ảnh có false positive (score ≥ 0,5 và presence ≥ 0,5); ảnh không mặt → `FaceSet` rỗng, `E_NO_FACE` ở `ret_apply_auto`, không crash.
  - Kiểm chứng: TC-GOLD-FACE-004, TC-INT-FACE-004
- **AC-M03-07** (REQ-M03-10)
  - Given ảnh 3 mặt, When `ret_analyze_faces`, Then JSON ≤ 16 KB với 3 mục sắp theo diện tích; overlay landmark nhận qua kênh nhị phân 478×3 f32/mặt, vẽ khớp (sai lệch hiển thị ≤ 1 px màn hình ở 100%).
  - Kiểm chứng: TC-INT-FACE-005
- **AC-M03-08** (REQ-M03-11)
  - Given log mức `trace` và crash report giả lập, When phân tích 20 ảnh, Then grep log/bundle không có toạ độ landmark/hộp/đường dẫn đầy đủ; proxy đếm 0 byte ra mạng.
  - Kiểm chứng: TC-INT-FACE-006
- **AC-M03-09** (REQ-M03-08, REQ-M03-12)
  - Given cùng ảnh, When chạy CPU 2 lần, Then `FaceSet` bit-identical; GPU (DirectML, precision theo entry lock) vs CPU fp32: landmark lệch ≤ 0,5 px (crop 256²) mean, hộp IoU ≥ 0,98.
  - Kiểm chứng: TC-UNIT-FACE-005, TC-INT-FACE-007
- **AC-M03-10** (REQ-M03-15)
  - Given sidecar tham chiếu `faceId` của mặt thứ 2, When đổi profile ống kính (méo thay đổi), Then sau tính lại tham chiếu vẫn trỏ đúng mặt (IoU ≥ 0,5) hoặc, nếu không ghép được, retouch của mặt đó bị tắt kèm cảnh báo i18n (không áp sai mặt).
  - Kiểm chứng: TC-INT-FACE-008
- **AC-M03-11** (REQ-M03-03)
  - Given ảnh 61MP (A7R V) và 24MP cùng cảnh, When phân tích, Then landmark sau chuẩn hóa toạ độ lệch ≤ 0,5% IOD giữa hai độ phân giải; thời gian trong §5.
  - Kiểm chứng: TC-INT-FACE-009, TC-PERF-FACE-001

## 5. Ngân sách phi chức năng
Mục tiêu chấp nhận (Q2): đường CPU dựa trên số đo F03 (face pipeline p95 9–25 ms CPU một lượt), đường GPU xác nhận ở T-M03-14 trên M-I/M-B/M-A; lệch → CHG. Thời gian = analysis image + detect đa tỉ lệ (P1+P2) + landmark (gồm ROI lần 2) cho **1 mặt**, ảnh 24MP, session ấm, p95. Session cold tính ở M02.
| Chỉ số | Tier A GPU | Tier B GPU | Tier C (iGPU) | CPU (Tier B CPU) | Cách đo | TC |
|---|---|---|---|---|---|---|
| Analysis image (từ pyramid) | ≤ 10 ms | ≤ 20 ms | ≤ 40 ms | ≤ 60 ms | span | TC-PERF-FACE-001 |
| Detect P1+P2 (≈ 16 lần 128²) | ≤ 15 ms | ≤ 35 ms | ≤ 90 ms | ≤ 120 ms | span | TC-PERF-FACE-001 |
| Landmark / mặt (2 lượt) | ≤ 6 ms | ≤ 15 ms | ≤ 35 ms | ≤ 50 ms | span | TC-PERF-FACE-001 |
| **Tổng 1 mặt, 24MP** | **≤ 40 ms** | **≤ 80 ms** | **≤ 180 ms** | **≤ 250 ms** | span | TC-PERF-FACE-001 |
| Tổng 1 mặt, 61MP | ≤ 50 ms | ≤ 100 ms | ≤ 220 ms | ≤ 300 ms | span | TC-PERF-FACE-001 |
| Ảnh nhóm 40 mặt, P3 bật, 45MP | ≤ 0,5 s | ≤ 1,2 s | ≤ 3 s | ≤ 4 s | span | TC-PERF-FACE-002 |
| Cache hit `ret_analyze_faces` | ≤ 5 ms | | | | IPC | TC-PERF-FACE-003 |
- **Ngân sách tổng:** M03 + M04 ≤ NFR-011 (< 2 s Tier B DML; < 8 s CPU / ảnh 24MP).
- **VRAM:** detector + landmark resident ≤ 60 MB (trong Track A ≤ 300 MB của M02). **RAM:** `FaceSet` ≤ 8 KB/mặt; buffer tạm ≤ 32 MB (analysis image 2048² RGB8 ≈ 12 MB).
- **Kích thước model:** detector + landmark fp16 ≤ 3 MB, fp32 ≤ 6 MB (ghi số thật khi chuyển đổi — F03).
- **Chính xác** (bộ eval plan §5; nhãn người):
| Chỉ số | Ngưỡng | TC |
|---|---|---|
| Detection recall, mặt IOD ≥ 40 px, |yaw| ≤ 60° | ≥ 0,98 | TC-GOLD-FACE-002 |
| Detection recall, IOD 20–40 px (P3 bật) | ≥ 0,95 | TC-GOLD-FACE-002 |
| False positive / 100 ảnh negative | ≤ 2 | TC-GOLD-FACE-004 |
| Landmark NME (34 điểm, chuẩn hóa IOD) — mean / p95 | ≤ 3,5% / ≤ 7% | TC-INT-AI-003, TC-GOLD-FACE-001 |
| NME vùng mắt (8 điểm) / môi (6 điểm) — mean | ≤ 3% / ≤ 3,5% | TC-GOLD-FACE-001 |
| Tâm mống mắt — lỗi mean | ≤ 2% IOD | TC-GOLD-FACE-001 |
| Bias — gate phát hành: chênh recall giữa nhóm Monk; mọi nhóm n ≥ 30 đạt các ngưỡng trên | ≤ 5 điểm % (DEC-031) | TC-GOLD-FACE-003 |
| Bias — mục tiêu thiết kế: chênh recall / chênh NME | ≤ 2 điểm % / ≤ 0,5% IOD (vượt → issue) | TC-GOLD-FACE-003 |
| Ổn định giữa độ phân giải (24 vs 61MP) | ≤ 0,5% IOD | TC-INT-FACE-009 |

## 6. UX, i18n, tooltip, hướng dẫn
- **Key i18n mới:** `retouch.face.analyze.{label,tooltip_short,tooltip_long,guide_anchor}` ("Phân tích khuôn mặt"), `retouch.face.group_mode.*` ("Ảnh nhóm"), `retouch.face.face_picker.*` (chọn mặt), `retouch.face.landmark_overlay.*` (FR-104, phím tắt `Shift+KeyL` phạm vi Retouch, đăng ký qua `ShortcutRegistry` — chưa trùng `SPEC-U01/contracts/shortcuts.default.json`), `retouch.face.status.{none,count,too_small,profile}`; lỗi `common.error.no_face` (đã có).
- **Tooltip mẫu:** `retouch.face.group_mode.tooltip_short` = "Tìm cả mặt nhỏ trong ảnh đông người. Chậm hơn một chút." (≤ 80 ký tự); `tooltip_long`: khi nào bật (kỷ yếu, cưới đông người), số mặt tối đa, mẹo (chọn mặt chính trước khi retouch).
- **Sổ hướng dẫn:** `06-retouch-da#phan-tich-khuon-mat`, `06-retouch-da#anh-nhom`, `06-retouch-da#khi-khong-tim-thay-mat` (mục mới trong `docs/05-ux/user-guide/{vi,en}/06-*`) (ánh sáng yếu, nghiêng > 60°, che mặt; gợi ý brush).
- **Rào chắn thẩm mỹ:** M03 không chỉnh pixel. Hiển thị trung lập, không gắn nhãn giới tính/tuổi/sắc tộc; cờ chất lượng chỉ kỹ thuật.
- **A11y:** chọn mặt bằng bàn phím (Tab qua các khung, Enter chọn), aria-label "Khuôn mặt 2 trên 5"; overlay không dựa duy nhất vào màu (nét + điểm).
- **Quyền riêng tư (UI):** dòng chú thích trong panel Retouch: "Phân tích khuôn mặt chạy trên máy bạn; không nhận dạng danh tính." + link guide; Cài đặt có "Xóa dữ liệu phân tích khuôn mặt" (M02 `ai_cache_purge`).

## 7. Dữ liệu & hợp đồng
- `contracts/models.lock.m03.json` — entry lock v2 cho detector short/full, landmark.
- `contracts/face_types.rs` — trait `FaceDetector`, `LandmarkModel`, `FaceAnalyzer`; `FaceSet`, `Face`, `Keypoints6`, `Landmarks478`, `FaceQuality`, `AnalysisImage`, `AnalysisSpace`.
- `contracts/landmark-regions.md` — vùng có tên (mắt, mày, môi trong/ngoài, mống mắt, oval, gò má, mũi, dưới mắt) → nguồn chỉ số MediaPipe (Apache-2.0) + quy trình sinh bảng.
- `contracts/ipc-face.md` — `ret_analyze_faces`, kênh nhị phân `LANDMARKS`, node graph `A01/A02`, sidecar `faceId`.
- Sidecar: `face_ref: {faceId, bboxNorm}` ở cấp mask/layer (P13 REQ-P13-27…29, `sidecar.schema.json` `$defs/face_ref`, DEC-151; Q7); `faceId` = 16 ký tự hex thường của `FaceId(u64)`.

## 8. Rủi ro & phụ thuộc
- **Phụ thuộc:** M02 (runtime, cache, gate); F03 (ONNX đã chuyển, parity — Approved; ADR-013 Accepted có điều kiện); P11 (pyramid) và P10 (`GeomMap`, lens profile) cho analysis image; P02 (node A01/A02, `analysis_ctx_hash`, `AiCachePort` — đã merge); P13 (`face_ref`, `FaceRefResolver`); BLK-002 + `07_TEST_DATA_MANAGEMENT` §4 (bộ eval có release); BLK-007 (máy GPU); Legal (license weights; dữ liệu sinh trắc theo Luật 91/2025/QH15 + NĐ 356/2025 — DEC-026).
- **Rủi ro:** BlazeFace short-range thiết kế cho selfie (mặt lớn, gần) → mặt nhỏ ảnh nhóm phụ thuộc tiling (Q4: full-range); mặt nghiêng > 60°/che (nón lá, khẩu trang, tay) → landmark kém; ánh sáng hỗn hợp/ngược sáng mạnh (đặc thù ảnh ngoài trời VN) làm detector trượt trên da ngăm → bias; sai sót tự hiện thực anchor/ROI (so từng tầng với TFLite, kế thừa F03); dataset huấn luyện MediaPipe không công bố (YELLOW dataset) → cần Legal chấp nhận rủi ro bằng văn bản.

## 9. Câu hỏi mở (phải rỗng trước Approved)
> Đóng toàn bộ ở CHG-0032 (duyệt theo ủy quyền, Gate S1/S2).
- [x] Q1 — I/O và chuyển đổi detector/landmark. → **Theo kết quả SPEC-F03 (Approved, `contracts/inference-backend.md` §3, `verification.md`):** không op tùy biến; detector `[1,128,128,3]` NHWC f32 letterbox nền đen, chuẩn hóa `[-1,1]` = (v − 127,5)/127,5, output `regressors [1,896,16]` + `scores [1,896,1]` (logit); landmark `[1,256,256,3]` NHWC f32 chuẩn hóa `[0,1]`, **3 output** (`[1,1,1,1434]` + 2 flag), batch tf2onnx ghim 1. Parity fp32 đạt (NME ≤ 7,4e-7 IOD); fp16 trên DirectML làm logit detector lệch tới 14,8–64,8 ⇒ **fp32 mặc định** (REQ-M03-12, M02 Q1). Tên tensor thật và output nào là presence ghi vào `io` của lock ở T-M03-01 từ artefact đã chuyển. F03 ghi nhận ngược sáng làm ROI lệch (NME 11,4%) ⇒ giữ ROI lần 2 (REQ-M03-04) và golden riêng cho M03.
- [x] Q2 — Ngân sách §5. → Giữ số §5 làm **mục tiêu chấp nhận**: F03 đo face pipeline một lượt p95 3,08 ms (RTX 5070 Ti fp32), 10,57 ms (AMD iGPU), 9–25 ms CPU — đủ dư cho đa tỉ lệ. Đường GPU xác nhận trên M-I/M-B/M-A ở T-M03-14; lệch thì mở CHG (cách xử lý hạng mục đo như CHG-0001, CHG-0029 Q5).
- [x] Q3 — Tập điểm NME. → **Theo đề xuất, 34 điểm có nhãn người:** khóe mắt ×4, giữa mí trên/dưới ×4, tâm mống mắt ×2, đầu/đỉnh/đuôi mày ×6, khóe miệng ×2, giữa môi trên/dưới ngoài + trong ×4, đỉnh mũi + hai cánh mũi ×3, sống mũi giữa hai mắt (nasion) ×1, chân mũi (subnasale) ×1, cằm ×1, gò má/viền hàm ×6. Tập con: mắt = 8 điểm (khóe ×4 + mí ×4), môi = 6 điểm (khóe miệng ×2 + giữa môi ×4) — §5 sửa "môi (8 điểm)" → 6. Ánh xạ sang chỉ số MediaPipe do generator T-M03-03 sinh (`regions.json` mục `nme34`), Imaging duyệt bằng overlay golden; harness T-M03-12 đọc mapping này.
- [x] Q4 — BlazeFace full-range. → **Không ship ở 1.0.** License weights full-range chưa xác minh riêng và `02_AI_MODEL_LICENSE_MATRIX` §2 chỉ nêu short-range ⇒ entry `mediapipe-face-detector-full` giữ `dev_only: true`, `ship: false`; T-M03-09 (tùy chọn) chỉ đo so sánh với P3 tiling. Muốn ship phải có Legal xác nhận + CHG. Ảnh nhóm ở 1.0 dựa vào P2/P3 tiling.
- [x] Q5 — `max_landmark_faces`. → Mặc định **16**; "Ảnh nhóm" nâng giới hạn hiệu lực lên **32** — mức tối đa của `ai.face.max_landmark_faces` trong P02 (REQ-P02-31, `params.schema.json` 1..32, mã đã merge), không phải 64. Mặt vượt giới hạn chỉ có hộp (vẫn có trong `FaceSet`, retouch tự động không áp). Retouch hàng loạt mọi mặt trong ảnh nhóm (FR-138) thuộc R0x/U08, không mở rộng ở M03. AC-M03-03 sửa: 32 mặt có landmark, còn lại chỉ hộp.
- [x] Q6 — Node A01/A02. → **Đóng:** SPEC-P02 Approved (REQ-P02-23…32, CHG-001); `NodeRegistry` đã merge khai báo `A01 AnalysisImage` (Mixed, sections `geometry.orientation`, `lens.profile`, cache Normal) và `A02 FaceAnalysis` (Ai, input A01, section `ai.face`, cache High); `PathToNodeMap` `/ai/face/*` → A02 đã merge. M03 chỉ hiện thực executor thật (T-M03-08), không khai báo lại node.
- [x] Q7 — `face_index` → `face_ref`. → **Đóng:** SPEC-P13 Approved (REQ-P13-27…30, CHG-002, DEC-151): `face_ref{faceId (hex 16–32), bboxNorm}` ở cấp mask/layer; ghép `faceId` → IoU ≥ 0,5 → `unbound`. REQ-M03-15 viết lại theo REQ-P13-29; `FaceRefResolver` là T-P13-CHG2-03 (phụ thuộc T-M03-08), M03 cấp `match_faces`.
- [x] Q8 — Không gian toạ độ analysis. → **Khung O của `GeomMap` P10** (khử méo ống kính + áp orientation, trước phối cảnh và crop). P10 Approved đã chốt Mask/AI (M01/M03) nằm ở khung O và cấp `oriented_to_source`/`source_to_oriented` (REQ-P10-15, T-P10-08); khớp ghi chú 02_IMAGE_PIPELINE ("sau lens, trước crop") và P13 `bboxNorm` (sau orientation). T-M03-04 phụ thuộc T-P10-08.
- [x] Q9 — Bộ eval thiếu Monk 1–2/8–10. → **Theo đề xuất:** gate bias chạy trên nhóm có n ≥ 30; nhóm thiếu ghi "không đủ dữ liệu", không pass ngầm; QA + PM ghi quyết định phát hành trong `verification.md`. Nguồn có release cho Monk cực trị (đối tác/stock có quyền "ML evaluation" bằng văn bản) theo dõi ở T-M03-13; không chặn duyệt spec.
- [x] Q10 — Ngưỡng bias. → **Theo DEC-031:** gate phát hành chênh recall giữa nhóm Monk ≤ 5 điểm %, cộng điều kiện mọi nhóm có n ≥ 30 phải tự đạt ngưỡng §5 (recall, NME). Đề xuất riêng của M03 (recall ≤ 2 điểm %, NME ≤ 0,5% IOD) thành **mục tiêu thiết kế**: vượt thì mở issue, QA + PM ký, không tự chặn release. Áp vào REQ-M03-13, AC-M03-05, §5.
- [x] Q11 — Legal (dataset YELLOW, dữ liệu sinh trắc). → Không chặn duyệt spec: mọi entry M03 giữ `ship: false` và feature flag `face_analysis` tắt ở bản phát hành cho tới khi Legal ký chấp nhận rủi ro dataset bằng văn bản (`approval` trong lock) và kết luận về thông báo chính sách riêng tư theo Luật 91/2025/QH15 + NĐ 356/2025 (DEC-026, BLK-011). Theo dõi ở T-M03-01 (DoD) và verification §6. **Cập nhật CHG-0117 (2027-01-02):** rủi ro dataset được chấp nhận theo ủy quyền của chủ dự án, không phải bởi Legal; detector và landmark `ship: true` tới 2027-07-02. Phần thông báo quyền riêng tư vẫn mở và vẫn chặn phát hành công khai.
- [x] Q12 — Chỉ số landmark (`face_w`, khóe mắt, iris). → Không hardcode trong spec: generator T-M03-03 sinh từ `face_mesh_connections`/canonical model MediaPipe (Apache-2.0, ghi nguồn + commit, attribution NOTICE) và kiểm bằng TC-UNIT-FACE-006 + overlay golden Imaging duyệt. Các chỉ số 33/263 (khóe mắt ngoài) và 468/473 (tâm mống mắt) trong plan chỉ là giá trị dự kiến; test so với bảng sinh ra quyết định.
