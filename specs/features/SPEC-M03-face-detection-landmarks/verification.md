---
id: VER-M03
spec: SPEC-M03
status: Draft
date:
---
# Báo cáo kiểm chứng — SPEC-M03 (Face detection + 478 landmarks)

> Skeleton. Ô `…` = chưa đo. Không đưa ảnh khuôn mặt người thật vào báo cáo (chỉ chỉ số; overlay minh họa dùng ảnh tổng hợp/CC0).

## 0. Cấu hình
| Mục | Giá trị |
|---|---|
| Model (id@ver, sha256 rút gọn) | detector … · landmarks … · full-range (nếu có) … |
| Provider/precision | CPU fp32 (mặc định) … · GPU DirectML (precision theo entry lock, chỉ khi `providers ∋ directml`) … (ADR-013 Accepted có điều kiện; spec REQ-M03-12) |
| Bộ eval (phiên bản manifest, số ảnh/người/mặt) | portrait … · group … · hard … · negative … |

## 1. Ma trận AC
| AC | REQ | Test (TC) | Kết quả | Bằng chứng |
|---|---|---|---|---|
| AC-M03-01 | 01, 16 | TC-INT-FACE-001 | Một phần (T-M03-01): entry lock v2 + NOTICE, ship=true từ 2027-01-02 (CHG-0117); `speclint models` dev + release xanh (0 lỗi); chưa kiểm `E_MODEL_REQUIRED` cho 2 id này | PR #345 |
| AC-M03-02 | 02, 08 | TC-UNIT-FACE-001, TC-INT-FACE-002 | T-M03-08: đạt ở executor core với nguồn tổng hợp 24 MP và detector giả. Sau 50 thay đổi exposure, HSL và LUT, kết quả từ cache giữ nguyên và có 0 lượt chạy detector. Xoay 90° làm truy vấn kế tiếp tính lại, hộp đạt IoU ≥ 0,95 so với hộp xoay tham chiếu. Khóa A02 trên đĩa khớp khóa P02. Luồng IPC của ứng dụng chưa gọi executor A02 này. | `cargo test -p literaw-core --test analysis --test graph_ai_nodes --test exec_cpu` (gồm TC-INT-PIPE-013) |
| AC-M03-03 | 03, 06, 14 | TC-GOLD-FACE-002, TC-INT-FACE-003 | Một phần (T-M03-05): TC-INT-FACE-003 đạt với model giả trên cảnh tổng hợp 40 mặt 45MP (đủ 40 mặt, không trùng). Chưa đo recall bằng model thật; chưa có giới hạn 32/16 mặt có landmark | `cargo test -p literaw-ai --test face_multiscale` |
| AC-M03-04 | 04, 07, 13 | TC-INT-AI-003, TC-GOLD-FACE-001 | … | … |
| AC-M03-05 | 13 | TC-GOLD-FACE-003 | … | … |
| AC-M03-06 | 05, 09 | TC-GOLD-FACE-004, TC-INT-FACE-004 | Một phần (T-M03-10): TC-INT-FACE-004 đạt (`ret_analyze_faces` trả mảng rỗng khi không có mặt, `require_faces` trả `E_NO_FACE` / `common.error.no_face`, ánh xạ đủ `E_MODEL_REQUIRED`/`E_MODEL_INTEGRITY`/`E_AI_FAILED`/`E_CANCELLED` không lọt đường dẫn). TC-GOLD-FACE-004 chờ bộ negative (T-M03-13/14) | `cargo test -p literaw-app --test face_ipc` |
| AC-M03-07 | 10 | TC-INT-FACE-005 | Một phần (T-M03-10): TC-INT-FACE-005 đạt (tóm tắt 3 mặt đúng thứ tự diện tích & `sizeClass`, 64 mặt JSON ≤ 16 KB gồm cả sự kiện `job://done`, cache hit trực tiếp, `ret_face_landmarks_stream` gửi khung nhị phân `LRAW` `kind=5` `LANDMARKS` khớp từng bit 478×3 f32). T-M03-11: giải mã đúng ID 64 bit và 478 bộ tọa độ, vẽ nét và điểm qua phép chiếu viewport với fixture nhân tạo ở DPR 2, giải phóng dữ liệu khi tắt. Chromium với dữ liệu IPC giả lập vẽ đúng pixel kỳ vọng ở 100%. Chưa đo sai lệch trên cửa sổ ứng dụng. | `cargo test -p literaw-app --test face_ipc`; `pnpm -C ui exec vitest run src/lib/panels/retouch/LandmarkOverlay.test.ts` |
| AC-M03-08 | 11 | TC-INT-FACE-006 | Đạt (T-M03-10): TC-INT-FACE-006 qua ở mức log `TRACE` trên 20 ảnh + redaction bundle giả lập: 0 tọa độ hộp/landmark/pose, 0 đường dẫn đầy đủ trong log/lỗi/bundle, 0 byte ra mạng | `cargo test -p literaw-app --test face_ipc` |
| AC-M03-09 | 08, 12 | TC-UNIT-FACE-005, TC-INT-FACE-007 | Một phần (T-M03-07): TC-UNIT-FACE-005 đạt (CPU 2 lượt giống từng bit; serialize nhị phân có phiên bản round-trip + từ chối payload hỏng; khóa cache khớp P02 `analysis_key`, không chứa provider; cache hit ≤ 5 ms; thiếu/chặn model trả `E_MODEL_REQUIRED`/`E_AI_FAILED`). TC-INT-FACE-007 đạt với mock DirectML (CPU fp32 mặc định khi lock chưa bật `directml`; khi bật `directml` sai lệch ≤ 0,5 px crop 256² và IoU ≥ 0,98). Chưa đo trên GPU DirectML thật (chờ T-M03-14) | `cargo test -p literaw-ai --test face_analyzer` |
| AC-M03-10 | 15 | TC-INT-FACE-008 | T-M03-08: đổi profile ống kính làm truy vấn kế tiếp tính lại và ghép được tham chiếu trong fixture. Kiểm đủ thứ tự ưu tiên ID, IoU ≥ 0,5, confidence khi hòa, loại mặt đã ghép và trả `None` khi không có mặt phù hợp. Cảnh báo i18n và trạng thái layer thuộc phần tích hợp `FaceRefResolver` của P13. | `cargo test -p literaw-core --test graph_ai_nodes` |
| AC-M03-11 | 03 | TC-INT-FACE-009, TC-PERF-FACE-001 | … | … |
| (unit/e2e) | — | TC-UNIT-FACE-002…004, TC-UNIT-FACE-006…007 | … | … |
| (T-M03-04) | 02, 08 | TC-UNIT-FACE-001 | Đạt (CPU tham chiếu): `sample_affine` so tham chiếu độc lập ΔE2000 p99 = 0, mean ≤ 0,002, mọi kênh lệch ≤ 1 bậc u8 (một bậc gần trung tính ≈ ΔE 0,8–1,0 nên max không chặn được ở 0,5). Chờ Imaging duyệt; chưa có đường GPU | `cargo test -p literaw-core --test analysis` |
| (T-M03-03) | 07 | TC-UNIT-FACE-006 | Đạt trên canonical model; chờ Imaging duyệt overlay. Chưa đo `iris` < `eye` và `lip_upper ∩ lip_lower` trên 50 mặt eval | `cargo test -p literaw-ai -p gen-landmark-regions`; `testdata/face/regions_overlay.png` |
| (T-M03-02) | 03 | TC-UNIT-FACE-002 | Đạt: 896 anchor khớp `anchors_128.bin` ≤ 1e-6; decode (hộp, 6 keypoint, kẹp sigmoid, loại NaN/w,h âm); weighted NMS bảng ca + 2 proptest. Tham số và thứ tự keypoint đã đối chiếu MediaPipe 79bd85e (`face_detection_short_range.pbtxt`, `face_detection.pbtxt`, `face_detection.py`). `anchors_128.bin` (sha256 `7527f7bf…e231`) tính lại theo thuật toán `SsdAnchorsCalculator`, trùng `anchors()` của F03 `parity.py`; **không** phải bản dump từ MediaPipe đang chạy. Chưa so hộp sau decode/NMS với TFLite trên ảnh | `cargo test -p literaw-ai --test face_det_unit` |
| (T-M03-05) | 03, 14 | TC-UNIT-FACE-003, TC-INT-FACE-003 | Đạt với model giả (không có ảnh mặt thật): lưới phủ kín, chồng ≥ 25%; letterbox nghịch ≤ 1e-4 (proptest); mặt trên biên tile → đúng 1 hộp; P3 chạy khi bật "Ảnh nhóm" hoặc P1+P2 rỗng; batch động trùng từng bit với tuần tự; hủy ≤ 200 ms khi lần chạy đang dở mất 600 ms. Chưa chạy BlazeFace thật, chưa đo ngân sách §2 | `cargo test -p literaw-ai --test face_multiscale` |
| (T-M03-06) | 04, 05, 06, 07 | TC-UNIT-FACE-004 | Đạt trên mặt tổng hợp (canonical face model) và model giả: affine ROI ↔ nghịch (proptest); hai lượt ROI; presence < 0,5 bị loại và đếm; giới hạn số mặt có landmark; dấu roll/yaw/pitch ở ±30° và sai số ≤ 10° khi quay kết hợp; `face_id` ổn định, không trùng trong một ảnh; đủ 5 cờ. Tầng ROI khớp công thức F03 `parity.py` (NME < 0,1% IOD). **Chưa chạy** parity trên model thật: `parity_with_the_f03_reference` đang `#[ignore]` | `cargo test -p literaw-ai --test face_landmarks` |
| (T-M03-09) | 03 (Q4) | TC-GOLD-FACE-002 | Đạt trên cảnh tổng hợp 45MP (40 mặt: 24 mặt IOD 20–40 px, 16 mặt IOD 40–60 px) với model giả: `BlazeFaceFull` (192², 2304 anchor, feature `face-full-range`, bắt buộc `dev_only=true, ship=false`) P1+P2 cần 21 ô (774K px đầu vào) vs P3 tiling `BlazeFaceShort` 98 ô (1,61M px, gấp 2,08×); ở cùng ngưỡng đầu vào 5 px, P3 giữ recall IOD 20–40 px = 1,00 trong khi full-range P1+P2 tụt recall trên mặt nhỏ nhất do mật độ pixel hiệu dụng thấp hơn (0,093 vs 0,124 px_in/px_full). **Chưa chạy** chuyển đổi/parity trên file `.tflite` thật và bộ `eval-face-group` thật (chờ Python ML env + T-M03-13/14). **Khuyến nghị 1.0:** giữ P3 tiling; `mediapipe-face-detector-full` giữ `dev_only`, không ship 1.0 (xem §7) | `cargo test -p literaw-ai --features face-full-range --lib detector_full`; `python3 -I models/scripts/convert_face_full.py --self-test` |
| (T-M03-11) | 10, 14 | TC-E2E-FACE-001 | Đạt trong Vitest và Chromium với IPC giả lập: Tab và Enter chọn mặt, Shift+L bật/tắt lớp phủ, phân tích nhóm trả job và trạng thái rỗng đổi vi/en. Axe trên Chromium không báo vi phạm trong các quy tắc A/AA đã chạy. Tỷ lệ tương phản theo token thấp nhất 10,73:1, tooltip ngắn tối đa 55/80 ký tự. Còn chờ kiểm thử với shell và ảnh thật. | `pnpm -C ui exec vitest run src/lib/panels/retouch`; Playwright Chromium với harness thành phần |
| (T-M03-12) | 13 | TC-UNIT-FACE-007 | Đạt trên dữ liệu tổng hợp: NME/recall/precision đúng đáp án biết trước, bucket IOD, loại yaw > 60°, Hungarian, gate DEC-031, nhóm n < 30 → "không đủ dữ liệu", đọc export CVAT (COCO Keypoints) và Label Studio. **Chưa chạy** trên bộ eval thật, export thật hay runner tự host (AC-M03-05 còn chờ T-M03-13/14). Harness chỉ chấm file dự đoán JSON, chưa tự chạy model (plan §5.3 bước 1) | `cargo test -p literaw-eval` |

## 2. Ngân sách hiệu năng (p95, ms)
| Chỉ số | Tier A | Tier B | Tier C | CPU | Đạt |
|---|---|---|---|---|---|
| Analysis image | … / ≤10 | … / ≤20 | … / ≤40 | … / ≤60 | … |
| Detect P1+P2 | … / ≤15 | … / ≤35 | … / ≤90 | … / ≤120 | … |
| Landmark/mặt | … / ≤6 | … / ≤15 | … / ≤35 | … / ≤50 | … |
| Tổng 1 mặt 24MP | … / ≤40 | … / ≤80 | … / ≤180 | … / ≤250 | … |
| Tổng 1 mặt 61MP | … / ≤50 | … / ≤100 | … / ≤220 | … / ≤300 | … |
| Nhóm 40 mặt 45MP (P3) | … / ≤500 | … / ≤1200 | … / ≤3000 | … / ≤4000 | … |
| Cache hit | … / ≤5 | | | | … |
| VRAM resident / RAM tạm | … / ≤60 MB · … / ≤32 MB | | | | … |

## 3. Chính xác
| Chỉ số | Ngưỡng | CPU fp32 | GPU (DML) | Đạt |
|---|---|---|---|---|
| Recall IOD ≥ 40 px | ≥ 0,98 | … | … | … |
| Recall IOD 20–40 px (P3) | ≥ 0,95 | … | … | … |
| FP / 100 negative | ≤ 2 | … | … | … |
| NME 34 điểm mean / p95 | ≤ 3,5% / ≤ 7% | … | … | … |
| NME mắt (8) / môi (6) | ≤ 3% / ≤ 3,5% | … | … | … |
| Tâm mống mắt | ≤ 2% IOD | … | … | … |
| 24 vs 61MP | ≤ 0,5% IOD | … | … | … |

## 4. Bias theo Monk Skin Tone
| Nhóm Monk | n người / n mặt | Recall (CI95) | NME mean (CI95) | Ghi chú |
|---|---|---|---|---|
| 1–3 | … | … | … | … |
| 4–5 | … | … | … | … |
| 6–7 | … | … | … | … |
| 8–10 | … | … | … | "không đủ dữ liệu" nếu n < 30 |
| **Chênh max — gate (DEC-031)** | | ≤ 5 điểm % → … | — | |
| **Chênh max — mục tiêu thiết kế** | | ≤ 2 điểm % → … | ≤ 0,5% IOD → … | vượt → issue + QA/PM ký |
Lát cắt bổ sung (báo cáo, không gate): ngược sáng, đèn tungsten, kính, khẩu trang, nón lá, trẻ em, > 60 tuổi.

## 5. i18n / Tooltip / Guide / A11y
- [ ] `retouch.face.*` vi/en  - [ ] tooltip ≤ 80  - [ ] guide `06-retouch-da#phan-tich-khuon-mat`  - [ ] chọn mặt bằng bàn phím, overlay không chỉ dựa vào màu

## 6. Hiến chương
- [ ] 1.3/1.4 không landmark ra mạng/log  - [ ] 4.2 CPU tham chiếu  - [ ] 7.4 bias gate  - [ ] 8 approval Legal  - [ ] 9 attribution MediaPipe  - [ ] 12 không crash khi không mặt/thiếu model

## 7. Vấn đề tồn đọng & ngoại lệ
- Q1–Q12 đã đóng ở CHG-0032 (xem spec §9). Hạng mục đo còn mở: ngân sách GPU §2 (Q2), bias Monk cực trị (Q9), approval Legal (Q11).
- T-M03-01 (2026-12-24): phiên chính (owner uỷ quyền) duyệt Apache-2.0 của cả 2 model cho phân phối lại, kèm LICENSE, NOTICE, ghi chú sửa đổi và sha256 nguồn. Dữ liệu huấn luyện **không công bố**. Comment google-ai-edge/mediapipe#6425 **không dùng làm bằng chứng**. Giữ `ship:false` tới khi có số canary/requirements đo thật. → 2027-01-02: đã đo (CPU fp32 p95 0,96 ms và 6,93 ms, RSS 32 MB và 42 MB; parity fp32 6,1e-5 và 2,4e-4), `ship:true` theo CHG-0116/CHG-0117, hết hạn 2027-07-02. Còn mở: thông báo quyền riêng tư (BLK-011), gate Monk.
- T-M03-05 (2026-12-24), **câu hỏi mở**: mặt lớn hơn vùng chồng (128 px trên `L_A`) có thể bị mọi ô P2 cắt. REQ-M03-03 chỉ bỏ hộp cắt khi có tile khác chứa trọn, nên các mảnh được giữ và weighted NMS trộn vào hộp trọn của P1. Đo với model giả (mặt 200×240 px, ảnh 1600×1000, 6 mảnh): IoU hộp cuối 0,64. Có nên bỏ mảnh khi P1 đã có hộp trọn chứa nó? Cần CHG nếu đổi; nên đo bằng model thật trước T-M03-06.
- T-M03-05: ảnh 2048×1365 cần 5×4 = 20 ô P2 (plan §2.3 ghi 15) vì 3 hàng bước 384 bỏ sót 85 px đáy; khung 4096×2731 cần 77 ô P3 (plan ghi ≈ 70). Ngân sách §2 tính theo số ô này.
- T-M03-06 (2026-12-24), **DoD còn mở**: chưa có số NME ≤ 0,5% IOD trên model và ảnh thật. Chạy: `ORT_DYLIB_PATH=<libonnxruntime 1.24.4> LITERAW_FACE_PARITY=<thư mục có face_detector.fp32.onnx, face_landmarks.fp32.onnx, portrait.ppm> cargo test -p literaw-ai --test face_landmarks -- --ignored --nocapture`. Test so với công thức tham chiếu viết lại bằng Rust trên cùng model ONNX, không gọi TFLite; phần ONNX ↔ TFLite dựa vào số của F03 (NME ≤ 7,4e-7 IOD).
- T-M03-06: yaw không dùng công thức `asin` của plan §2.4 vì sai ≈ 20° khi mặt quay 30° (vượt ±10°); thay bằng `atan2` theo độ nhô của mũi trên mặt chuẩn. `face_id` trùng ô lượng tử trong cùng ảnh thì băm lại để khác nhau, nên mã của mặt nhỏ hơn trong cặp trùng phụ thuộc mặt lớn hơn. `occluded_partial` chỉ tính landmark ra ngoài ảnh, chưa thấy tay/tóc/khẩu trang.
- T-M03-07 (2026-12-25): mã hóa `FaceSet` dùng định dạng nhị phân little-endian có phiên bản (`LRFS` v1) thuần Rust thay vì thêm crate `bincode` (không có trong BOM `01_OSS_CATALOG.md §16`). Đối chiếu GPU DirectML ↔ CPU trên phần cứng thật chờ T-M03-14.
- T-M03-09 (2026-12-26, Q4 — đánh giá BlazeFace full-range 192² vs P3 tiling):
  - **Hạ tầng đã dựng:** `models/scripts/convert_face_full.py` (chuyển TFLite → ONNX fp32/fp16 opset 17, parity canary seed 3003, xuất snippet lock `dev_only: true, ship: false`; `--self-test` kiểm 2304 anchor 48×48 + decode + IoU bằng stdlib) và `crates/literaw-ai/src/face/detector_full.rs` sau feature `face-full-range` (`BlazeFaceFull`, `ssd_anchors_full_range`, `detect_full_range_p1_p2`, chặn `ship=true`/`dev_only=false`). Không thêm entry full-range vào `models/models.lock.json` (giữ không ship 1.0 theo Q4).
  - **So sánh định lượng (ảnh nhóm 45MP, 8256×5504, 40 mặt):**
    - P3 tiling (`BlazeFaceShort` 128², P1+P2+P3): 1 + 20 + 77 = **98 ô**, tổng **1,605,632 px** đầu vào; mật độ hiệu dụng ở P3 = **0,124 px_in/px_full** (mặt IOD 20 px, rộng ~44 px → **5,46 px** trên đầu vào 128²).
    - Full-range P1+P2 (`BlazeFaceFull` 192², không P3): 1 + 20 = **21 ô** (ít hơn **4,67×** số lần gọi suy luận), tổng **774,144 px** đầu vào (ít hơn **2,07×**); mật độ hiệu dụng ở P2 = **0,093 px_in/px_full** (mặt IOD 20 px → **4,09 px** trên đầu vào 192²).
    - Trên cảnh tổng hợp 45MP (24 mặt IOD 20–40 px, 16 mặt ≥ 40 px): khi full-range nhận được mặt ≥ 4 px đầu vào, cả 2 phương án đạt recall = 1,00 và 0 trùng hộp; khi cùng ngưỡng 5 px đầu vào, P3 giữ recall IOD 20–40 px = 1,00 còn full-range P1+P2 giảm recall ở dải IOD 20–24 px.
  - **Giới hạn đo:** máy phát triển chưa cài gói Python ML (`tf2onnx`/`ai_edge_litert`/`onnxruntime`) và chưa có bộ `eval-face-group` thật (T-M03-13), nên chưa có số parity TFLite↔ONNX thật và thời gian/recall thật trên GPU/CPU. Lệnh chạy khi có file `.tflite`: `python -I models/scripts/convert_face_full.py --tflite face_detection_full_range_sparse.tflite --out /tmp/face-full --fp16 --emit-lock`.
  - **Khuyến nghị (1.0):** **Giữ P3 tiling (`BlazeFaceShort`)** cho 1.0 — đạt mật độ pixel cao hơn 1,33× cho mặt IOD 20 px trên 45MP, không phát sinh rủi ro license weights full-range chưa xác minh (Q4), và giữ ngân sách model đóng gói nhỏ gọn. Xem xét lại full-range ở v1.1+ sau khi có kết quả đo thật ở T-M03-13/14 + duyệt Legal + CHG.

## 8. Ký duyệt
QA: ___  Tech Lead: ___  PM: ___  AI Eng: ___  Imaging: ___  Legal: ___
