---
id: TASKS-M03
spec: SPEC-M03
status: Active
---
# Tasks — SPEC-M03 (Face detection + 478 landmarks)

Routing SDD §7.2: hậu xử lý/hình học/hiệu năng = Sonnet high (Opus nếu fail 2 lần); IPC/UI = Sonnet medium; fixture/test từ AC = Haiku; gán nhãn, release, Legal, duyệt golden = human. **DoD chung:** test trước (TC-ID trong comment); fmt/clippy `-D warnings`; không `unwrap()`; không log toạ độ landmark/hộp (chỉ số lượng/thời gian); không ảnh mặt người thật trong repo công khai (fixture tổng hợp/CC0); cập nhật tasks/RTM/verification; không sửa spec Approved. **Gate bắt đầu:** spec Approved (CHG-0032). F03 đã xong (ONNX + parity); phụ thuộc M02/P02/P10/P11/P13 ghi trong `Depends` — có thể làm với mock backend trước. Detector và landmark `ship:true` tới 2027-07-02 (CHG-0117). Feature flag `face_analysis` chưa có trong mã; kết luận quyền riêng tư (spec Q11, BLK-011) vẫn chặn phát hành.

```mermaid
flowchart LR
  01-->02-->05
  04-->05-->06
  03-->06-->07-->08
  05-->09
  12-->09
  07-->10-->11
  07-->12
  03-->12-->13-->14
  10-->14
  11-->14
```

## T-M03-01 — Entry lock v2 cho detector + landmark (sha256, io, canary) + NOTICE
- **Refs:** REQ-M03-01, AC-M03-01, contracts/models.lock.m03.json
- **Depends:** T-F03-02, T-M02-01
- **Files:** `models/models.lock.json`, `models/LICENSES/mediapipe-face-*/{LICENSE,NOTICE}`
- **Mô tả:** Tách entry F03 thành 2 entry ship-candidate theo `contracts/models.lock.m03.json`; điền sha256/size/conversion/tên tensor `io` (gồm output presence của landmark)/canary từ artefact F03 đã review; `providers: [cpu]`, fp16 `bundled:false` tới khi qua parity GPU (M02 Q1); `ship:false` tới khi Legal (Q11); entry full-range (nếu thêm) `dev_only:true`.
- **Routing:** model=haiku · effort=low · agent=test-writer; human: AI Eng xác nhận số
- **Test trước:** TC-INT-FACE-001 (speclint `models` xanh; model thiếu → `E_MODEL_REQUIRED`)
- **DoD:** [ ] speclint xanh dev + release (release loại vì ship:false) · [ ] `approval` Legal ghi vào lock trước khi đổi `ship:true` (Q11)
- **Trạng thái:** Done (PR #345)

## T-M03-02 — Anchors SSD + decode BlazeFace + weighted NMS (thuần Rust)
- **Refs:** REQ-M03-03, plan §2.3
- **Depends:** T-M03-01
- **Files:** `crates/literaw-ai/src/face/{anchors,decode,nms}.rs`, `crates/literaw-ai/tests/face_det_unit.rs`, `testdata/face/anchors_128.bin` (số liệu từ reference, LFS)
- **Mô tả:** Sinh 896 anchor từ tham số; so `anchors_128.bin` (sinh từ pipeline TFLite reference ở F03); decode box + 6 keypoint; sigmoid clamp; weighted NMS.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-FACE-002 (anchors bằng reference ≤ 1e-6; decode bảng ca; NMS gộp trọng số; thứ tự xác định)
- **DoD:** [x] `#![forbid(unsafe_code)]` · [x] proptest NMS bất biến (không tăng số hộp, score cụm = max)
- **Trạng thái:** Done (PR #361)

## T-M03-03 — Generator vùng landmark + `regions.rs` + overlay golden
- **Refs:** REQ-M03-07, contracts/landmark-regions.md, Q12
- **Depends:** —
- **Files:** `tools/gen-landmark-regions/**`, `Cargo.toml` (workspace member), `crates/literaw-ai/src/face/regions.rs` (sinh), `crates/literaw-ai/tests/regions.rs`, `testdata/face/regions.json` (snapshot), `models/LICENSES/mediapipe-face-landmarker/NOTICE`
- **Mô tả:** Đọc bảng kết nối/canonical model MediaPipe (Apache-2.0, ghi nguồn + commit) → vòng kín có thứ tự; dựng `lip_upper/lower`, `under_eye_*`, `nostrils`, `skin_sample_patches`, `cheek_*`, tập điểm `nme34`/`nme_eye`/`nme_lips` (spec Q3); xuất Rust const.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-FACE-006 (bất biến §3 landmark-regions; đối xứng < 1% face_w; trái/phải theo chủ thể trên ảnh tổng hợp đánh dấu)
- **DoD:** [ ] overlay PNG golden được Imaging duyệt · [x] NOTICE attribution
- **Trạng thái:** Done (PR #195)

## T-M03-04 — Analysis image A01 (auto-exposure, sRGB8, ctx hash) + `AnalysisSource` từ pyramid
- **Refs:** REQ-M03-02, REQ-M03-08, AC-M03-02, plan §2.2, Q8
- **Depends:** T-P11-02, T-P10-08, T-P02-18 (pyramid/GeomMap mock được tới khi xong)
- **Files:** `crates/literaw-ai/src/face/{mod,source}.rs` (trait `AnalysisSource`, `AnalysisImage`, `Affine2`), `crates/literaw-core/src/analysis/{mod,exposure,sample}.rs`, `crates/literaw-core/src/lib.rs` (khai báo mod), `crates/literaw-core/tests/analysis.rs`
- **Mô tả:** Khung O qua `GeomMap` (Q8); chọn mức pyramid, gain theo median trung tâm, nén highlight, Rec.2020→sRGB, OETF, u8; `sample_affine` chọn mức ≥ 256 px + box prefilter; ctx hash dùng `literaw_core::graph::analysis_ctx_hash` (không viết lại).
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (toán màu — Imaging review)
- **Test trước:** TC-UNIT-FACE-001 (ctx hash không đổi khi đổi DevelopParams; đổi orientation/lens → đổi; gain kẹp [0,25; 8]; affine sample so tham chiếu CPU ΔE ≤ 0,5)
- **DoD:** [x] tham chiếu CPU; GPU (nếu có) khớp · [ ] Imaging duyệt
- **Trạng thái:** Done (PR #216)

## T-M03-05 — Đa tỉ lệ P1/P2/P3 + ghép tile + batch
- **Refs:** REQ-M03-03, REQ-M03-14, AC-M03-03
- **Depends:** T-M03-02, T-M03-04, T-M02-09
- **Files:** `crates/literaw-ai/src/face/{multiscale,detector}.rs`, `crates/literaw-ai/tests/face_multiscale.rs`
- **Mô tả:** Lưới tile 512/stride 384; letterbox/unletterbox; loại hộp chạm biên tile; NMS toàn cục; batch động nếu model hỗ trợ (cờ từ lock io shape −1); hủy giữa batch.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-FACE-003 (proptest letterbox nghịch ≤ 1e-4; mặt tổng hợp đặt trên biên tile → đúng 1 hộp), TC-INT-FACE-003 (ảnh nhóm fixture tổng hợp)
- **DoD:** [x] hủy ≤ 200 ms giữa tile
- **Trạng thái:** Done (PR #373)

## T-M03-06 — ROI xoay + landmark 2 lượt + thước đo (iod, face_w, pose) + face_id + quality
- **Refs:** REQ-M03-04, REQ-M03-05, REQ-M03-06, REQ-M03-07, plan §2.4
- **Depends:** T-M03-03, T-M03-05
- **Files:** `crates/literaw-ai/src/face/{roi,landmarks,metrics,quality}.rs`, `crates/literaw-ai/tests/face_landmarks.rs`
- **Mô tả:** Affine ROI ↔ nghịch; crop qua `AnalysisSource`; presence; ROI lần 2; iod/face_w/face_h trên ảnh gốc; pose xấp xỉ; face_id; cờ.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Opus nếu fail 2 lần)
- **Test trước:** TC-UNIT-FACE-004 (affine proptest; dấu roll trên mặt tổng hợp xoay ±30°; face_id ổn định; cờ too_small/cut_by_frame)
- **DoD:** [ ] parity với TFLite reference từng tầng (ROI, landmark) trên bộ parity F03: NME ≤ 0,5% IOD
- **Trạng thái:** Done (PR #379); DoD parity trên model thật chưa chạy, xem verification.md §7

## T-M03-07 — `FaceAnalyzer` điều phối + AiResultCache + xác định CPU/GPU
- **Refs:** REQ-M03-08, REQ-M03-12, REQ-M03-16, AC-M03-09
- **Depends:** T-M03-06, T-M02-10
- **Files:** `crates/literaw-ai/src/face/analyzer.rs`, `crates/literaw-ai/tests/face_analyzer.rs`
- **Mô tả:** Ghép pipeline; cache qua `AiCachePort` với khóa `analysis_key(A02, params_hash(ai.face), analysis_ctx_hash, model@version[])` (P02 REQ-P02-26, không chứa provider — DEC-069); provider/precision theo M02 (CPU fp32 mặc định — REQ-M03-12); serialize `FaceSet` (bincode, versioned); lỗi model → `E_MODEL_REQUIRED`/`E_AI_FAILED`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-FACE-005 (CPU 2 lần bit-identical; serialize round-trip), TC-INT-FACE-007 (GPU vs CPU ≤ 0,5 px — chạy khi entry bật DirectML)
- **DoD:** [x] cache hit ≤ 5 ms
- **Trạng thái:** Done (PR #402)

## T-M03-08 — Executor A01/A02 (node đã có trong P02) + vô hiệu khi xoay/lens + `match_faces`
- **Refs:** REQ-M03-15, AC-M03-02, AC-M03-10, Q6, Q7
- **Depends:** T-M03-07, T-P02-19, T-P02-20 (hạ nguồn: T-P13-CHG2-03 `FaceRefResolver` dùng `match_faces`)
- **Files:** `crates/literaw-core/src/analysis/nodes.rs` (executor A01/A02 gắn vào khung T-P02-18/T-P02-20), `crates/literaw-ai/src/face/matching.rs`, `crates/literaw-core/tests/graph_ai_nodes.rs`
- **Mô tả:** Gắn executor thật vào `A01`/`A02` đã khai báo trong `literaw-core::graph::registry` (không khai báo lại node; `PathToNodeMap` `/ai/face/*` đã merge); `match_faces` theo REQ-P13-29 (`faceId` → IoU ≥ 0,5, hoà → confidence cao hơn) → không ghép được trả `None` để P13 đặt `unbound`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-FACE-002 (kéo slider 50 lần → 0 span detector; xoay → tính lại), TC-INT-FACE-008
- **DoD:** [ ] TC-INT-PIPE-013 (đếm dispatch) vẫn xanh
- **Trạng thái:** Done (PR #696)

## T-M03-09 — (Tùy chọn, Q4) Đánh giá BlazeFace full-range cho ảnh nhóm
- **Refs:** Q4, REQ-M03-03
- **Depends:** T-M03-05, T-M03-12 (eval harness)
- **Files:** `models/scripts/convert_face_full.py`, `crates/literaw-ai/src/face/detector_full.rs` (feature `face-full-range`), báo cáo trong `verification.md`
- **Mô tả:** Chuyển đổi + parity; so recall IOD 20–40 px và thời gian với P3 tiling; đề xuất giữ/thay.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust; quyết định: Opus + PO
- **Test trước:** TC-GOLD-FACE-002 (so 2 phương án)
- **DoD:** [x] khuyến nghị có số; entry lock vẫn `dev_only`, không ship 1.0 (Q4); ship cần Legal + CHG
- **Trạng thái:** Done (PR #451); chuyển đổi/parity trên file `.tflite` thật và bộ `eval-face-group` thật chờ T-M03-13/14, xem verification.md §7

## T-M03-10 — IPC `ret_analyze_faces` + kênh nhị phân LANDMARKS + riêng tư log
- **Refs:** REQ-M03-09, REQ-M03-10, REQ-M03-11, AC-M03-06, AC-M03-07, AC-M03-08, contracts/ipc-face.md
- **Depends:** T-M03-07
- **Files:** `crates/literaw-app/src/ipc/retouch_faces.rs`, `crates/literaw-app/src/ipc/{mod,commands,frames}.rs` (đăng ký command, `KIND_LANDMARKS = 5`), `crates/literaw-app/tests/face_ipc.rs`, `specs/features/SPEC-F04-typed-ipc/contracts/binary-frames.md` (§2 thêm dòng kind 5 theo quy tắc đăng ký của bảng), `specs/features/SPEC-F04-typed-ipc/contracts/ipc-schema.json` + `ui/src/lib/ipc/bindings.ts` (sinh bởi `gen-contracts`)
- **Mô tả:** Command `ret_analyze_faces` (JobKind `ai` khi chưa cache), `ret_face_landmarks_stream` với `Channel<Bin>` top-level, khung kind 5 `LANDMARKS` theo header 16 B F04 (`contracts/ipc-face.md` §2), scrub log; test grep log/bundle.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-FACE-004/005/006
- **DoD:** [x] `gen-contracts` diff = 0 · [x] JSON ≤ 16 KB với 64 mặt
- **Trạng thái:** Done (PR #432)

## T-M03-11 — UI: nút Phân tích, Ảnh nhóm, chọn mặt (bàn phím), overlay landmark FR-104 + i18n/tooltip/guide
- **Refs:** spec §6, FR-104, AC-M03-07
- **Depends:** T-M03-10
- **Files:** `ui/src/lib/panels/retouch/{FacePicker,LandmarkOverlay,GroupModeToggle}.svelte`, `ui/src/lib/panels/retouch/{FacePicker,LandmarkOverlay}.test.ts`, `locales/{vi,en}.json`, `docs/05-ux/user-guide/vi/06-retouch-da.md` (+ bản en khi có, U06 REQ-U06-05/06)
- **Mô tả:** Theo §6; key `retouch.face.{analyze,group_mode,face_picker,landmark_overlay,status}` đủ 4 trường tool-leaf (U05 REQ-U05-01), anchor `06-retouch-da#phan-tich-khuon-mat|#anh-nhom|#khi-khong-tim-thay-mat`; phím `Shift+KeyL` qua `ShortcutRegistry`; overlay nét + điểm (không chỉ màu); trạng thái không mặt; dòng chú thích riêng tư.
- **Routing:** UI model=sonnet · effort=medium · agent=implementer-ui; i18n model=haiku · effort=low · agent=i18n-translator (Opus review)
- **Test trước:** Vitest (focus Tab qua khung mặt; aria-label); TC-E2E-FACE-001
- **DoD:** [ ] parity vi/en · [ ] tooltip ≤ 80 ký tự · [ ] AA
- **Trạng thái:** Done (PR #443)

## T-M03-12 — Harness đánh giá `literaw-eval face` (matching, NME, recall, bias, bootstrap)
- **Refs:** REQ-M03-13, plan §5.3, Q3, Q10
- **Depends:** T-M03-07, T-M03-03
- **Files:** `tools/literaw-eval/**` (crate mới: `Cargo.toml`, `src/main.rs`, `src/face/**`), `tools/literaw-eval/tests/face_metrics.rs`, `Cargo.toml` (workspace member)
- **Mô tả:** Đọc nhãn (định dạng CVAT/Label Studio export → JSON chuẩn nội bộ), Hungarian matching, NME 34 điểm (mapping `nme34` từ T-M03-03), bucket IOD, nhóm Monk (n < 30 → "không đủ dữ liệu"), gate DEC-031 + mục tiêu thiết kế (Q10), bootstrap theo người, xuất JSON + Markdown (không ảnh).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust; test: haiku
- **Test trước:** TC-UNIT-FACE-007 (metric trên dữ liệu tổng hợp có đáp án biết trước)
- **DoD:** [ ] chạy offline trên runner tự host; output không chứa đường dẫn/ảnh
- **Trạng thái:** Done (PR #418)

## T-M03-13 — Bộ eval: thu thập/xác minh release, gán nhãn hộp + 34 điểm + Monk (human)
- **Refs:** plan §5.1–5.2, Q3, Q9, BLK-002
- **Depends:** T-M03-12 (định dạng nhãn). Ngoài task: Model Release template của Legal (07_TEST_DATA §5.1)
- **Files:** `testdata/eval-face/MANIFEST.json` (bucket private; chỉ manifest trong repo nội bộ), `releases/` (private)
- **Mô tả:** Quota Monk, ngữ cảnh VN (áo dài, nón lá, ngược sáng, đèn vàng, kỷ yếu); 30% gán từ đầu; inter-annotator; CVAT/Label Studio tự host.
- **Routing:** model=human · agent=QA + AI Eng + annotator; kiểm manifest: model=haiku · effort=low
- **Test trước:** CI chặn ảnh thiếu `release_id`
- **DoD:** [ ] n ≥ 30/nhóm hoặc ghi "không đủ dữ liệu" · [ ] inter-annotator NME ≤ 2% IOD
- **Trạng thái:** Todo

## T-M03-14 — Chạy accuracy + bias + perf ma trận tier, báo cáo, verification
- **Refs:** spec §5, AC-M03-03/04/05/06/11, TC-INT-AI-003
- **Depends:** T-M03-13, T-M03-10, T-M03-11
- **Files:** `reports/bias-m03-<date>.md` (nội bộ), `specs/features/SPEC-M03-face-detection-landmarks/verification.md`
- **Mô tả:** CPU fp32 + GPU DirectML (fp32; fp16 chỉ khi entry qua parity — REQ-M03-12) trên M-I/M-B/M-A; kết quả parity GPU quyết định thêm `directml` vào `providers` của lock; 24/45/61MP; ảnh nhóm; tổng hợp.
- **Routing:** chạy: human (QA) · tổng hợp: model=sonnet · effort=low
- **Test trước:** TC-GOLD-FACE-001…004, TC-INT-AI-003, TC-PERF-FACE-001…003 (đã viết ở T-M03-05…12; task này chạy trên ma trận máy, không viết test mới)
- **DoD:** [ ] mọi ngưỡng §5 có số · [ ] vượt gate bias (DEC-031) hoặc nhóm n ≥ 30 không đạt §5 → issue chặn release; vượt mục tiêu thiết kế → issue + QA/PM ký
- **Trạng thái:** Todo
