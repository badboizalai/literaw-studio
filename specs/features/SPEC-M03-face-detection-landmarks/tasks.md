---
id: TASKS-M03
spec: SPEC-M03
status: Draft
---
# Tasks — SPEC-M03 (Face detection + 478 landmarks)

Routing SDD §7.2: hậu xử lý/hình học/hiệu năng = Sonnet high (Opus nếu fail 2 lần); IPC/UI = Sonnet medium; fixture/test từ AC = Haiku; gán nhãn, release, Legal, duyệt golden = human. **DoD chung:** test trước (TC-ID trong comment); fmt/clippy `-D warnings`; không `unwrap()`; không log toạ độ landmark/hộp (chỉ số lượng/thời gian); không ảnh mặt người thật trong repo công khai (fixture tổng hợp/CC0); cập nhật tasks/RTM/verification; không sửa spec Approved. **Phụ thuộc chặn:** F03 xong (ONNX + parity), M02 T-M02-03/09/10 (trait, service, cache) — có thể làm với mock backend trước.

```mermaid
flowchart LR
  01-->02-->04
  03-->05
  02-->05-->06-->07-->08
  04-->06
  06-->10
  07-->11
  12-->13
  08-->13
  09-.eval.->13
  10-->14
  13-->14
```

## T-M03-01 — Entry lock v2 cho detector + landmark (sha256, io, canary) + NOTICE
- **Refs:** REQ-M03-01, AC-M03-01, contracts/models.lock.m03.json
- **Depends:** F03 T-F03-02 (ONNX), T-M02-01 (schema v2)
- **Files:** `models/models.lock.json`, `models/LICENSES/mediapipe-face-*/{LICENSE,NOTICE}`
- **Mô tả:** Tách entry F03 thành 2 entry ship-candidate; điền sha256/size/conversion/io/canary từ artefact F03 đã review; `ship:false` tới khi Legal (Q11).
- **Routing:** model=haiku · effort=low · agent=test-writer; human: AI Eng xác nhận số
- **Test trước:** TC-INT-FACE-001 (speclint `models` xanh; model thiếu → `E_MODEL_REQUIRED`)
- **DoD:** [ ] speclint xanh dev + release (release loại vì ship:false)
- **Trạng thái:** Todo

## T-M03-02 — Anchors SSD + decode BlazeFace + weighted NMS (thuần Rust)
- **Refs:** REQ-M03-03, plan §2.3
- **Depends:** T-M03-01
- **Files:** `crates/literaw-ai/src/face/{anchors,decode,nms}.rs`, `crates/literaw-ai/tests/face_det_unit.rs`, `testdata/face/anchors_128.bin` (số liệu từ reference, LFS)
- **Mô tả:** Sinh 896 anchor từ tham số; so `anchors_128.bin` (sinh từ pipeline TFLite reference ở F03); decode box + 6 keypoint; sigmoid clamp; weighted NMS.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-FACE-002 (anchors bằng reference ≤ 1e-6; decode bảng ca; NMS gộp trọng số; thứ tự xác định)
- **DoD:** [ ] `#![forbid(unsafe_code)]` · [ ] proptest NMS bất biến (không tăng số hộp, score cụm = max)
- **Trạng thái:** Todo

## T-M03-03 — Generator vùng landmark + `regions.rs` + overlay golden
- **Refs:** REQ-M03-07, contracts/landmark-regions.md, Q12
- **Depends:** —
- **Files:** `tools/gen-landmark-regions/**`, `crates/literaw-ai/src/face/regions.rs` (sinh), `crates/literaw-ai/tests/regions.rs`, `testdata/face/regions.json` (snapshot)
- **Mô tả:** Đọc bảng kết nối/canonical model MediaPipe (Apache-2.0, ghi nguồn + commit) → vòng kín có thứ tự; dựng `lip_upper/lower`, `under_eye_*`, `nostrils`, `skin_sample_patches`, `cheek_*`; xuất Rust const.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-FACE-006 (bất biến §3 landmark-regions; đối xứng < 1% face_w; trái/phải theo chủ thể trên ảnh tổng hợp đánh dấu)
- **DoD:** [ ] overlay PNG golden được Imaging duyệt · [ ] NOTICE attribution
- **Trạng thái:** Todo

## T-M03-04 — Analysis image A01 (auto-exposure, sRGB8, ctx hash) + `AnalysisSource` từ pyramid
- **Refs:** REQ-M03-02, REQ-M03-08, AC-M03-02, plan §2.2, Q8
- **Depends:** P11 pyramid API (mock được), T-M02-10
- **Files:** `crates/literaw-pipeline/src/analysis/{mod,exposure,sample}.rs`, `crates/literaw-pipeline/tests/analysis.rs`
- **Mô tả:** Chọn mức pyramid, gain theo median trung tâm, nén highlight, Rec.2020→sRGB, OETF, u8; `sample_affine` chọn mức ≥ 256 px + box prefilter; ctx hash.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (toán màu — Imaging review)
- **Test trước:** TC-UNIT-FACE-001 (ctx hash không đổi khi đổi DevelopParams; đổi orientation/lens → đổi; gain kẹp [0,25; 8]; affine sample so tham chiếu CPU ΔE ≤ 0,5)
- **DoD:** [ ] tham chiếu CPU; GPU (nếu có) khớp · [ ] Imaging duyệt
- **Trạng thái:** Todo

## T-M03-05 — Đa tỉ lệ P1/P2/P3 + ghép tile + batch
- **Refs:** REQ-M03-03, REQ-M03-14, AC-M03-03
- **Depends:** T-M03-02, T-M03-04, T-M02-09
- **Files:** `crates/literaw-ai/src/face/{multiscale,detector}.rs`, `crates/literaw-ai/tests/face_multiscale.rs`
- **Mô tả:** Lưới tile 512/stride 384; letterbox/unletterbox; loại hộp chạm biên tile; NMS toàn cục; batch động nếu model hỗ trợ (cờ từ lock io shape −1); hủy giữa batch.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-FACE-003 (proptest letterbox nghịch ≤ 1e-4; mặt tổng hợp đặt trên biên tile → đúng 1 hộp), TC-INT-FACE-003 (ảnh nhóm fixture tổng hợp)
- **DoD:** [ ] hủy ≤ 200 ms giữa tile
- **Trạng thái:** Todo

## T-M03-06 — ROI xoay + landmark 2 lượt + thước đo (iod, face_w, pose) + face_id + quality
- **Refs:** REQ-M03-04, REQ-M03-05, REQ-M03-06, REQ-M03-07, plan §2.4
- **Depends:** T-M03-03, T-M03-05
- **Files:** `crates/literaw-ai/src/face/{roi,landmarks,metrics,quality}.rs`, `crates/literaw-ai/tests/face_landmarks.rs`
- **Mô tả:** Affine ROI ↔ nghịch; crop qua `AnalysisSource`; presence; ROI lần 2; iod/face_w/face_h trên ảnh gốc; pose xấp xỉ; face_id; cờ.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Opus nếu fail 2 lần)
- **Test trước:** TC-UNIT-FACE-004 (affine proptest; dấu roll trên mặt tổng hợp xoay ±30°; face_id ổn định; cờ too_small/cut_by_frame)
- **DoD:** [ ] parity với TFLite reference từng tầng (ROI, landmark) trên bộ parity F03: NME ≤ 0,5% IOD
- **Trạng thái:** Todo

## T-M03-07 — `FaceAnalyzer` điều phối + AiResultCache + xác định CPU/GPU
- **Refs:** REQ-M03-08, REQ-M03-12, REQ-M03-16, AC-M03-09
- **Depends:** T-M03-06
- **Files:** `crates/literaw-ai/src/face/analyzer.rs`, `crates/literaw-ai/tests/face_analyzer.rs`
- **Mô tả:** Ghép pipeline; cache khóa M02 (`analysis_ctx_hash`, impl_version); serialize `FaceSet` (bincode, versioned); lỗi model → `E_MODEL_REQUIRED`/`E_AI_FAILED`.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-FACE-005 (CPU 2 lần bit-identical; serialize round-trip), TC-INT-FACE-007 (GPU vs CPU ≤ 0,5 px)
- **DoD:** [ ] cache hit ≤ 5 ms
- **Trạng thái:** Todo

## T-M03-08 — Graph node A01/A02 (theo CHG-001) + vô hiệu khi xoay/lens + ghép faceId
- **Refs:** REQ-M03-15, AC-M03-02, AC-M03-10, Q6, Q7
- **Depends:** T-M03-07; CHG-001 (node A*) và CHG-002 (`face_ref`) Approved; liên kết T-P02-CHG1-04, T-P13-CHG2-03
- **Files:** `crates/literaw-core/src/graph/nodes_ai.rs`, `crates/literaw-pipeline/src/nodes/a01_a02.rs`, `crates/literaw-core/tests/graph_ai_nodes.rs`
- **Mô tả:** Đăng ký node; PathToNodeMap `/ai/face/*`; `match_faces` IoU ≥ 0,5; không ghép được → tắt layer + cảnh báo.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-FACE-002 (kéo slider 50 lần → 0 span detector; xoay → tính lại), TC-INT-FACE-008
- **DoD:** [ ] TC-INT-PIPE-013 (đếm dispatch) vẫn xanh
- **Trạng thái:** Todo

## T-M03-09 — (Tùy chọn, Q4) Đánh giá BlazeFace full-range cho ảnh nhóm
- **Refs:** Q4, REQ-M03-03
- **Depends:** T-M03-05, T-M03-12 (eval harness)
- **Files:** `models/scripts/convert_face_full.py`, `crates/literaw-ai/src/face/detector_full.rs` (feature `face-full-range`), báo cáo trong `verification.md`
- **Mô tả:** Chuyển đổi + parity; so recall IOD 20–40 px và thời gian với P3 tiling; đề xuất giữ/thay.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust; quyết định: Opus + PO
- **Test trước:** TC-GOLD-FACE-002 (so 2 phương án)
- **DoD:** [ ] khuyến nghị có số; entry lock vẫn `dev_only` tới khi Legal
- **Trạng thái:** Todo

## T-M03-10 — IPC `ret_analyze_faces` + kênh nhị phân LANDMARKS + riêng tư log
- **Refs:** REQ-M03-09, REQ-M03-10, REQ-M03-11, AC-M03-06, AC-M03-07, AC-M03-08, contracts/ipc-face.md
- **Depends:** T-M03-07
- **Files:** `src-tauri/src/commands/retouch_faces.rs`, `src-tauri/src/channels/landmarks.rs`, `src-tauri/tests/face_ipc.rs`
- **Mô tả:** Command (job khi chưa cache), kind `LANDMARKS` (đăng ký F04), scrub log; test grep log/bundle.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-FACE-004/005/006
- **DoD:** [ ] `gen-contracts` diff = 0 · [ ] JSON ≤ 16 KB với 64 mặt
- **Trạng thái:** Todo

## T-M03-11 — UI: nút Phân tích, Ảnh nhóm, chọn mặt (bàn phím), overlay landmark FR-104 + i18n/tooltip/guide
- **Refs:** spec §6, FR-104, AC-M03-07
- **Depends:** T-M03-10
- **Files:** `ui/src/lib/retouch/{FacePicker,LandmarkOverlay,GroupModeToggle}.svelte`, `locales/{vi,en}.json`, `docs/guide/{vi,en}/07-retouch-*.md`
- **Mô tả:** Theo §6; overlay nét + điểm (không chỉ màu); trạng thái không mặt; dòng chú thích riêng tư.
- **Routing:** UI model=sonnet · effort=medium · agent=implementer-ui; i18n model=haiku · agent=i18n-translator (Opus review)
- **Test trước:** Vitest (focus Tab qua khung mặt; aria-label); TC-E2E-FACE-001
- **DoD:** [ ] parity vi/en · [ ] tooltip ≤ 80 ký tự · [ ] AA
- **Trạng thái:** Todo

## T-M03-12 — Harness đánh giá `literaw-eval face` (matching, NME, recall, bias, bootstrap)
- **Refs:** REQ-M03-13, plan §5.3
- **Depends:** T-M03-07
- **Files:** `tools/literaw-eval/src/face/**`, `tools/literaw-eval/tests/face_metrics.rs`
- **Mô tả:** Đọc nhãn (định dạng CVAT/Label Studio export → JSON chuẩn nội bộ), Hungarian matching, NME 34 điểm (mapping Q3), bucket IOD, nhóm Monk, bootstrap theo người, xuất JSON + Markdown (không ảnh).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust; test: haiku
- **Test trước:** TC-UNIT-FACE-007 (metric trên dữ liệu tổng hợp có đáp án biết trước)
- **DoD:** [ ] chạy offline trên runner tự host; output không chứa đường dẫn/ảnh
- **Trạng thái:** Todo

## T-M03-13 — Bộ eval: thu thập/xác minh release, gán nhãn hộp + 34 điểm + Monk (human)
- **Refs:** plan §5.1–5.2, Q3, Q9, BLK-002
- **Depends:** T-M03-12 (định dạng nhãn); Model Release template (Legal)
- **Files:** `testdata/eval-face/MANIFEST.json` (bucket private; chỉ manifest trong repo nội bộ), `releases/` (private)
- **Mô tả:** Quota Monk, ngữ cảnh VN (áo dài, nón lá, ngược sáng, đèn vàng, kỷ yếu); 30% gán từ đầu; inter-annotator; CVAT/Label Studio tự host.
- **Routing:** model=human · agent=QA + AI Eng + annotator (Haiku hỗ trợ kiểm manifest)
- **Test trước:** CI chặn ảnh thiếu `release_id`
- **DoD:** [ ] n ≥ 30/nhóm hoặc ghi "không đủ dữ liệu" · [ ] inter-annotator NME ≤ 2% IOD
- **Trạng thái:** Todo

## T-M03-14 — Chạy accuracy + bias + perf ma trận tier, báo cáo, verification
- **Refs:** spec §5, AC-M03-03/04/05/06/11, TC-INT-AI-003
- **Depends:** T-M03-13, T-M03-10, T-M03-11
- **Files:** `reports/bias-m03-<date>.md` (nội bộ), `specs/features/SPEC-M03-face-detection-landmarks/verification.md`
- **Mô tả:** CPU fp32 + GPU fp16 trên M-I/M-B/M-A; 24/45/61MP; ảnh nhóm; tổng hợp.
- **Routing:** chạy: human (QA) · tổng hợp: model=sonnet · effort=low
- **Test trước:** —
- **DoD:** [ ] mọi ngưỡng §5 có số · [ ] vượt bias → mở issue chặn release
- **Trạng thái:** Todo
