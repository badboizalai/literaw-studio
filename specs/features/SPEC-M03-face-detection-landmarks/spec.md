---
id: SPEC-M03
title: "Face detection + 478 landmarks (MediaPipe Face Detector/BlazeFace + Face Landmarker, ONNX), đa khuôn mặt, ảnh 24–61MP, NME + bias test theo Monk Skin Tone"
status: Draft            # Draft|Review|Approved|Implementing|Verified|Done|Superseded
version: 0.1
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

> Thuật ngữ: Concept Clarity §2 (Retouch, Guardrail, Beauty Quality Model §4 "D. Trung thực"). Hiến chương Điều 1.3 (ảnh không rời máy), 4.2 (tham chiếu CPU), 7.4 (đa dạng màu da), 8.3, 12.1. Kiến trúc: `04_AI_SUBSYSTEM.md` §1, §6, §7; `05_RETOUCH_ENGINE.md` §1, §5 (landmark cho liquify, `face_w`). Model & license: `13-open-source/02_AI_MODEL_LICENSE_MATRIX.md` §2 (GREEN có điều kiện), BOM #8. Runtime: SPEC-M02. Kết quả spike: SPEC-F03 (chưa có — Q1).

## 1. Bối cảnh & mục tiêu
Mọi tính năng retouch chân dung (mịn da R01, khuyết điểm/quầng thâm R02, mắt/răng/môi R04, liquify R05, guardrail R06) và mask bộ phận người (M04) bắt đầu từ câu hỏi "khuôn mặt ở đâu, các điểm mốc nằm đâu". M03 cung cấp `FaceSet` — danh sách khuôn mặt với hộp, 6 keypoint, **478 landmark** (MediaPipe Face Landmarker, gồm 10 điểm mống mắt), tư thế ước lượng, thước đo chuẩn hóa (IOD, `face_w`) và cờ chất lượng — chạy **cục bộ**, **ổn định với ảnh 24–61MP**, **nhiều khuôn mặt** (cưới, kỷ yếu, nhóm), và **công bằng giữa các tông da** (Monk 1–10). Không nhận dạng danh tính, không embedding.

Người hưởng lợi: retoucher ảnh viện/cưới (retouch 1 click đúng mặt), photographer kỷ yếu (ảnh nhóm), người dùng da ngăm (không bị bỏ sót mặt).

## 2. Phạm vi
- **Trong phạm vi:**
  - Model: MediaPipe **Face Detector (BlazeFace short-range)** và **Face Landmarks (478)** trích từ `face_landmarker.task` chính thức, chuyển ONNX fp32/fp16 (đầu vào từ F03); tùy chọn đánh giá **BlazeFace full-range** cho ảnh nhóm (Q4).
  - **Analysis image**: ảnh sRGB 8-bit chuẩn hóa phơi sáng, dựng từ preview pyramid (P11) độc lập tham số develop sáng tạo.
  - Phát hiện đa tỉ lệ (full-frame + tile chồng lấn) + weighted NMS; ROI xoay theo mắt; landmark trên crop độ phân giải phù hợp; tinh chỉnh ROI lần 2; ánh xạ về toạ độ chuẩn hóa ảnh.
  - `FaceSet` contract (landmark 478, keypoints, pose, IOD, `face_w`, `face_h`, cờ chất lượng, face_id ổn định) + vùng landmark có tên (`landmark-regions.md`) cho M04/R0x.
  - Node đồ thị `A01 AnalysisImage`, `A02 FaceAnalysis` (P02 — CHG-001, Q6), cache theo hash ảnh (M02 `AiResultCache`).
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
| REQ-M03-01 | Ubiquitous | Hệ thống SHALL chỉ dùng model `mediapipe-face-detector-short` và `mediapipe-face-landmarks-478` (và `mediapipe-face-detector-full` nếu Q4 duyệt) qua `ModelRegistry`/`LicenseGate` của M02; entry lock SHALL có đủ 3 license, sha256, nguồn chính thức và `conversion`. | DEC-001, Constitution 8.3, 02_LICENSE_MATRIX §2 |
| REQ-M03-02 | Event | WHEN cần phân tích khuôn mặt cho một ảnh, hệ thống SHALL dựng **analysis image** sRGB 8-bit (cạnh dài `L_A` = 2048 px, hoặc kích thước gốc nếu nhỏ hơn) từ preview pyramid đã áp orientation và hiệu chỉnh méo ống kính, với WB as-shot và phơi sáng tự chuẩn hóa, **không** phụ thuộc tham số develop sáng tạo (tone, HSL, look, mask, retouch). | 04_AI §7, REQ-P02-12 |
| REQ-M03-03 | Event | WHEN phát hiện, hệ thống SHALL chạy detector ở: (P1) toàn khung letterbox 128²; (P2) lưới tile vuông cạnh 512 px trên `L_A`, chồng lấn 25%; (P3, chỉ khi bật "Ảnh nhóm" hoặc P1+P2 không thấy mặt nào) tile 512 px trên mức pyramid cạnh dài 4096; rồi gộp bằng weighted NMS (IoU 0,3), bỏ phát hiện chạm biên tile (trừ biên ảnh) khi có tile chồng lấn chứa trọn. | 04_AI §1 (tile), FR-138 |
| REQ-M03-04 | Event | WHEN có một phát hiện score ≥ `det_threshold` (mặc định 0,5), hệ thống SHALL tạo ROI vuông xoay theo đường hai mắt (keypoint 0→1), cạnh = 1,5 × max(w,h) của hộp, lấy mẫu crop 256² từ mức pyramid nhỏ nhất có cạnh ROI ≥ 256 px (lọc chống răng cưa), chạy landmark, ánh xạ 478 điểm về toạ độ ảnh chuẩn hóa bằng affine nghịch; rồi tạo ROI lần 2 từ landmark và chạy lại một lần nếu ROI lệch > 10% cạnh. | 04_AI §6, F03 contract §3 |
| REQ-M03-05 | Unwanted | IF điểm hiện diện khuôn mặt (face flag) < `presence_threshold` (mặc định 0,5) THEN hệ thống SHALL loại khuôn mặt đó khỏi `FaceSet` và ghi `rejected_count`. | |
| REQ-M03-06 | Ubiquitous | `FaceSet` SHALL chứa mọi mặt qua ngưỡng, sắp theo diện tích giảm dần; landmark SHALL được tính cho tối đa `max_landmark_faces` mặt lớn nhất (mặc định 16, cấu hình 1–64, Q5); mặt nhỏ hơn `min_face_iod_px` (mặc định 12 px trên ảnh gốc) chỉ có hộp, cờ `too_small`. | FR-138, 07_TEST_DATA §4 |
| REQ-M03-07 | Ubiquitous | Mỗi `Face` SHALL có: `face_id` ổn định (xác định từ vị trí, không danh tính), `bbox`, `score`, 6 keypoint, 478 landmark (x,y chuẩn hóa 0..1 theo analysis space; z tương đối), `iod_px` (ảnh gốc), `face_w` (khoảng cách hai gò má — landmark vùng `cheek_left/right`), `face_h`, `roll/yaw/pitch` ước lượng, cờ chất lượng {`too_small`, `profile` (|yaw| > 45°), `occluded_partial`, `low_light`, `cut_by_frame`}. | 05_RETOUCH §5.1 |
| REQ-M03-08 | Ubiquitous | Kết quả SHALL được cache bằng `AiResultCache` (M02) với `analysis_ctx_hash` = blake3(orientation ‖ lens-distortion profile hash ‖ `L_A` ‖ options) — chỉnh tham số develop SHALL không làm tính lại; `FaceSet` SHALL xác định: CPU bit-identical; GPU sai khác landmark ≤ 0,5 px trên crop 256². | REQ-M02-20, NFR-034 |
| REQ-M03-09 | Unwanted | IF không tìm thấy mặt nào THEN hệ thống SHALL trả `FaceSet` rỗng và các command phụ thuộc trả `E_NO_FACE` (i18n), UI ẩn nút retouch tự động và gợi ý thao tác tay; không crash. | 05_RETOUCH §8 Robust, 05_API_CONTRACTS §7 |
| REQ-M03-10 | Event | WHEN `ret_analyze_faces{sessionId}` được gọi, hệ thống SHALL trả (từ cache nếu có) `{faces:[{faceId, bbox, confidence, landmarksCount, quality, sizeClass}]}` trong JSON ≤ 16 KB; landmark đầy đủ (để vẽ overlay FR-104) SHALL đi qua kênh nhị phân (header `LRAW`, `kind=LANDMARKS`). | REQ-F04-08, FR-104 |
| REQ-M03-11 | Ubiquitous | Landmark, hộp, pose SHALL chỉ tồn tại trong bộ nhớ, cache AI cục bộ và (dạng tham chiếu `faceId`) trong sidecar; SHALL không được log (chỉ số lượng/thời gian), không gửi qua mạng/telemetry/crash; không tính embedding/danh tính. | Constitution 1.3–1.4, 07_SEC §6, BLK-011 |
| REQ-M03-12 | State | WHILE provider GPU khả dụng, M03 SHALL dùng session fp16 theo M02; WHILE chỉ CPU, SHALL dùng fp32; kết quả SHALL đạt cùng ngưỡng chính xác (§5) ở cả hai. | REQ-M02-11 |
| REQ-M03-13 | Ubiquitous | M03 SHALL đạt ngưỡng chính xác §5 trên bộ eval (plan §5) và ngưỡng **công bằng**: chênh recall phát hiện giữa nhóm Monk ≤ 2 điểm %, chênh NME trung bình ≤ 0,5% IOD; vượt → chặn release (Gate G-AI). | Constitution 7.4, 07_TEST_DATA §4, 04_AI §6.1 #6 |
| REQ-M03-14 | Optional | WHERE người dùng bật "Ảnh nhóm" (hoặc Context Profile `yearbook`/`wedding` group), hệ thống SHALL chạy P3 và nâng `max_landmark_faces` lên 64. | FR-128, FR-138 |
| REQ-M03-15 | Event | WHEN người dùng xoay/lật ảnh hoặc đổi profile ống kính, hệ thống SHALL vô hiệu `FaceSet` (khóa đổi) và tính lại lười khi có tính năng cần; tham chiếu `faceId` trong sidecar SHALL được ghép lại theo IoU hộp ≥ 0,5 (tọa độ đã biến đổi). | REQ-P02-12, 06_DATA_MODEL |
| REQ-M03-16 | Unwanted | IF model chưa có/bị chặn (M02) THEN M03 SHALL trả `E_MODEL_REQUIRED`/`E_AI_FAILED{reason}` và retouch tự động bị tắt; brush thủ công vẫn dùng được. | REQ-M02-03 |

## 4. Tiêu chí chấp nhận (Given/When/Then)
- **AC-M03-01** (REQ-M03-01, REQ-M03-16)
  - Given lock chứa 2 entry M03 hợp lệ (ship sau Legal), When `speclint models --profile release`, Then pass; When xóa file landmark khỏi store, Then `ret_analyze_faces` → `E_MODEL_REQUIRED`, UI retouch auto ẩn, brush hoạt động.
  - Kiểm chứng: TC-INT-FACE-001
- **AC-M03-02** (REQ-M03-02, REQ-M03-08)
  - Given ảnh RAW 24MP đã phân tích, When kéo exposure/HSL/LUT 50 lần, Then không lần nào chạy lại detector (đếm span = 0) và `FaceSet` giữ nguyên; When xoay 90°, Then khóa đổi và lần truy vấn kế tiếp tính lại; hộp sau xoay khớp hộp cũ đã biến đổi (IoU ≥ 0,95).
  - Kiểm chứng: TC-UNIT-FACE-001, TC-INT-FACE-002
- **AC-M03-03** (REQ-M03-03, REQ-M03-06, REQ-M03-14)
  - Given ảnh nhóm kỷ yếu 40 người (IOD 20–60 px trên ảnh 45MP) trong bộ eval, When bật "Ảnh nhóm", Then recall ≥ 0,95 cho mặt IOD ≥ 20 px, không phát hiện trùng (cùng mặt 2 hộp IoU > 0,3) và 40 mặt có landmark; tắt "Ảnh nhóm" → tối đa 16 mặt lớn nhất có landmark, còn lại chỉ hộp.
  - Kiểm chứng: TC-GOLD-FACE-002, TC-INT-FACE-003
- **AC-M03-04** (REQ-M03-04, REQ-M03-07, REQ-M03-13)
  - Given bộ eval (plan §5) có nhãn người cho subset 34 điểm, When chạy pipeline (CPU fp32 và GPU fp16), Then NME trung bình ≤ 3,5% IOD (TC-INT-AI-003), p95 ≤ 7% IOD; mặt nghiêng |roll| ≤ 45°: NME ≤ 4,5%.
  - Kiểm chứng: TC-INT-AI-003, TC-GOLD-FACE-001
- **AC-M03-05** (REQ-M03-13)
  - Given bộ eval phân nhóm Monk (1–3, 4–5, 6–7, 8–10) với n ≥ 30 người/nhóm, When chạy, Then chênh recall ≤ 2 điểm %, chênh NME ≤ 0,5% IOD giữa mọi cặp nhóm; báo cáo `reports/bias-m03-<date>.md` có CI 95% (bootstrap).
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
  - Given cùng ảnh, When chạy CPU 2 lần, Then `FaceSet` bit-identical; GPU fp16 vs CPU fp32: landmark lệch ≤ 0,5 px (crop 256²) mean, hộp IoU ≥ 0,98.
  - Kiểm chứng: TC-UNIT-FACE-002, TC-INT-FACE-007
- **AC-M03-10** (REQ-M03-15)
  - Given sidecar tham chiếu `faceId` của mặt thứ 2, When đổi profile ống kính (méo thay đổi), Then sau tính lại tham chiếu vẫn trỏ đúng mặt (IoU ≥ 0,5) hoặc, nếu không ghép được, retouch của mặt đó bị tắt kèm cảnh báo i18n (không áp sai mặt).
  - Kiểm chứng: TC-INT-FACE-008
- **AC-M03-11** (REQ-M03-03)
  - Given ảnh 61MP (A7R V) và 24MP cùng cảnh, When phân tích, Then landmark sau chuẩn hóa toạ độ lệch ≤ 0,5% IOD giữa hai độ phân giải; thời gian trong §5.
  - Kiểm chứng: TC-INT-FACE-009, TC-PERF-FACE-001

## 5. Ngân sách phi chức năng
Đề xuất — chốt sau F03 + đo trên M-I/M-B/M-A (Q2). Thời gian = analysis image + detect đa tỉ lệ (P1+P2) + landmark (gồm ROI lần 2) cho **1 mặt**, ảnh 24MP, session ấm, p95. Session cold tính ở M02.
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
| NME vùng mắt (8 điểm) / môi (8 điểm) — mean | ≤ 3% / ≤ 3,5% | TC-GOLD-FACE-001 |
| Tâm mống mắt — lỗi mean | ≤ 2% IOD | TC-GOLD-FACE-001 |
| Bias: chênh recall / chênh NME giữa nhóm Monk | ≤ 2 điểm % / ≤ 0,5% IOD | TC-GOLD-FACE-003 |
| Ổn định giữa độ phân giải (24 vs 61MP) | ≤ 0,5% IOD | TC-INT-FACE-009 |

## 6. UX, i18n, tooltip, hướng dẫn
- **Key i18n mới:** `retouch.face.analyze.{label,tooltip_short,tooltip_long,guide_anchor}` ("Phân tích khuôn mặt"), `retouch.face.group_mode.*` ("Ảnh nhóm"), `retouch.face.face_picker.*` (chọn mặt), `retouch.face.landmark_overlay.*` (FR-104, phím tắt đề xuất `Shift+L` — kiểm trùng ở F05), `retouch.face.status.{none,count,too_small,profile}`; lỗi `common.error.no_face` (đã có).
- **Tooltip mẫu:** `retouch.face.group_mode.tooltip_short` = "Tìm cả mặt nhỏ trong ảnh đông người. Chậm hơn một chút." (≤ 80 ký tự); `tooltip_long`: khi nào bật (kỷ yếu, cưới đông người), số mặt tối đa, mẹo (chọn mặt chính trước khi retouch).
- **Sổ hướng dẫn:** `07-retouch-chan-dung#phan-tich-khuon-mat`, `#anh-nhom`, `#khi-khong-tim-thay-mat` (ánh sáng yếu, nghiêng > 60°, che mặt; gợi ý brush).
- **Rào chắn thẩm mỹ:** M03 không chỉnh pixel. Hiển thị trung lập, không gắn nhãn giới tính/tuổi/sắc tộc; cờ chất lượng chỉ kỹ thuật.
- **A11y:** chọn mặt bằng bàn phím (Tab qua các khung, Enter chọn), aria-label "Khuôn mặt 2 trên 5"; overlay không dựa duy nhất vào màu (nét + điểm).
- **Quyền riêng tư (UI):** dòng chú thích trong panel Retouch: "Phân tích khuôn mặt chạy trên máy bạn; không nhận dạng danh tính." + link guide; Cài đặt có "Xóa dữ liệu phân tích khuôn mặt" (M02 `ai_cache_purge`).

## 7. Dữ liệu & hợp đồng
- `contracts/models.lock.m03.json` — entry lock v2 cho detector short/full, landmark.
- `contracts/face_types.rs` — trait `FaceDetector`, `LandmarkModel`, `FaceAnalyzer`; `FaceSet`, `Face`, `Keypoints6`, `Landmarks478`, `FaceQuality`, `AnalysisImage`, `AnalysisSpace`.
- `contracts/landmark-regions.md` — vùng có tên (mắt, mày, môi trong/ngoài, mống mắt, oval, gò má, mũi, dưới mắt) → nguồn chỉ số MediaPipe (Apache-2.0) + quy trình sinh bảng.
- `contracts/ipc-face.md` — `ret_analyze_faces`, kênh nhị phân `LANDMARKS`, node graph `A01/A02`, sidecar `faceId`.
- Sidecar (06_DATA_MODEL): retouch layer tham chiếu `face_index` hiện tại → `face_ref: {faceId, bboxNorm}` để ghép lại (CHG-002, Q7).

## 8. Rủi ro & phụ thuộc
- **Phụ thuộc:** M02 (runtime, cache, gate); F03 (ONNX đã chuyển, parity, ADR-013 (đề xuất)); P11 (pyramid) và P10 (lens distortion profile) cho analysis image; P02 (node A01/A02 — CHG-001); BLK-002 + `07_TEST_DATA_MANAGEMENT` §4 (bộ eval có release); BLK-007 (máy GPU); Legal (license weights; dữ liệu sinh trắc theo Luật 91/2025/QH15 + NĐ 356/2025 — DEC-026).
- **Rủi ro:** BlazeFace short-range thiết kế cho selfie (mặt lớn, gần) → mặt nhỏ ảnh nhóm phụ thuộc tiling (Q4: full-range); mặt nghiêng > 60°/che (nón lá, khẩu trang, tay) → landmark kém; ánh sáng hỗn hợp/ngược sáng mạnh (đặc thù ảnh ngoài trời VN) làm detector trượt trên da ngăm → bias; sai sót tự hiện thực anchor/ROI (so từng tầng với TFLite, kế thừa F03); dataset huấn luyện MediaPipe không công bố (YELLOW dataset) → cần Legal chấp nhận rủi ro bằng văn bản.

## 9. Câu hỏi mở (phải rỗng trước Approved)
- [ ] Q1 — SPEC-F03 chưa chạy: chưa biết chuyển đổi detector/landmark có op tùy biến, parity fp16, I/O chính xác (chuẩn hóa [0,1] hay [−1,1], tên tensor, output landmark `[1,1,1,1434]`?). Spec dùng giả định từ `SPEC-F03/contracts/inference-backend.md` §3; cập nhật bằng CHG khi có số. — AI Eng — cuối Sprint 0
- [ ] Q2 — Ngân sách §5 (40/80/180/250 ms) là đề xuất suy từ F03 (face pipeline ≤ 30 ms GPU Tier B **một lượt**) + đa tỉ lệ; xác nhận sau đo. — AI Eng + QA — S4 tuần 1
- [ ] Q3 — Ngưỡng NME: TC-INT-AI-003 ghi ≤ 3,5% IOD nhưng không nói tập điểm. Spec đề xuất **34 điểm có nhãn người** (khóe mắt ×4, mí trên/dưới giữa ×4, tâm mống mắt ×2, đầu/đỉnh/đuôi mày ×6, khóe miệng ×2, giữa môi trên/dưới ngoài+trong ×4, đỉnh mũi + cánh mũi ×3, cằm ×1, gò má/viền hàm ×6, …) ánh xạ sang chỉ số MediaPipe. Cần IMG + AI duyệt danh sách và mapping. — AI Eng + Imaging — S4
- [ ] Q4 — Thêm model **BlazeFace full-range** (MediaPipe Face Detector full-range, Apache-2.0 — license weights/dataset chưa xác minh riêng, 02_LICENSE_MATRIX §2 chỉ nêu short-range) để thay/hỗ trợ tiling cho ảnh nhóm? Cần thêm entry lock + Legal. — AI Eng + Legal — S4
- [ ] Q5 — `max_landmark_faces` mặc định 16 (nâng 64 ở "Ảnh nhóm"). Kỷ yếu VN thường 30–50 người/ảnh; PO xác nhận mặc định & có cần retouch hàng loạt mọi mặt trong ảnh nhóm (FR-138) ở 1.0? — PO — S4
- [ ] Q6 — Node đồ thị mới `A01 AnalysisImage`, `A02 FaceAnalysis` (`NodeKind::Ai`, không phụ thuộc section develop) đã được CHG-001 (SPEC-P02: `NodeId` `^(N\d{2}D?|A\d{2})$`, REQ-P02-23…32) bổ sung; đóng khi P02 Approved. — Tech Lead — S3
- [ ] Q7 — Sidecar mẫu dùng `face_index` (06_DATA_MODEL §mask `ai.face_index`) — không ổn định khi số mặt đổi. `face_ref{faceId, bboxNorm}` + ghép IoU (REQ-M03-15) đã được CHG-002 (SPEC-P13, REQ-P13-27…30) chốt; đóng khi P13 Approved. — Tech Lead — S3
- [ ] Q8 — Không gian toạ độ analysis: 02_IMAGE_PIPELINE ghi mask "toạ độ chuẩn hóa 0..1 theo ảnh sau lens, trước crop" nhưng distortion áp ở bước sampling N17. Spec chọn: **oriented + lens-corrected, pre-crop** (khớp ghi chú pipeline) — cần Imaging xác nhận và P10/N17 cung cấp hàm ánh xạ thuận/nghịch. — Imaging Lead — S3
- [ ] Q9 — Bộ eval: `07_TEST_DATA_MANAGEMENT` §4 đặt quota Monk 3–7 (người Á) nhưng `09_BEAUTY_STANDARDS_CONTEXT` yêu cầu test **cả 10 mức Monk**. Cần nguồn có release cho Monk 1–2 và 8–10 (đối tác/stock có quyền ML-eval) — chi phí & thời gian. Trong khi chờ: gate bias chạy trên nhóm có n ≥ 30, nhóm thiếu ghi "không đủ dữ liệu" (không pass ngầm). — QA + PM — S3
- [ ] Q10 — Ngưỡng bias: `07_TEST_DATA` §4 ≤ 3 điểm % IoU; `05_IMPLEMENTATION_MASTER_PLAN` (bảng chỉ số chất lượng AI) và `04_AI` §6.1 #6 ≤ 5%. M03 đề xuất riêng cho detection/landmark: recall ≤ 2 điểm %, NME ≤ 0,5% IOD. Cần PM/QA chốt một chuẩn chung. — QA + PM — S4
- [ ] Q11 — Legal: chấp nhận rủi ro dataset MediaPipe không công bố (YELLOW) bằng văn bản cho Face Detector/Landmarker (`approval` trong lock); và đánh giá xử lý dữ liệu khuôn mặt cục bộ có phải "dữ liệu sinh trắc" theo Luật 91/2025 + NĐ 356/2025 cần thông báo trong chính sách riêng tư (BLK-011). — Legal — trước M-Beta
- [ ] Q12 — Chỉ số landmark cụ thể cho `face_w` (hai gò má), mắt (33/263…), iris (468–477) lấy từ `face_mesh_connections`/canonical model của MediaPipe (Apache-2.0) — bảng sinh tự động trong T-M03-03 và kiểm bằng ảnh overlay; chưa được xác minh trong tài liệu hiện có. — AI Eng — S4
