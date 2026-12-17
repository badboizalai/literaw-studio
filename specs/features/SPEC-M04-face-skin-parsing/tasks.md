---
id: TASKS-M04
spec: SPEC-M04
status: Draft
---
# Tasks — SPEC-M04 (Face/skin parsing Track A)

Routing SDD §7.2: toán ảnh/guided filter/WGSL/hợp nhất xác suất = Sonnet high (Opus nếu fail 2 lần); IPC/UI/cache = Sonnet medium; fixture/test từ AC, i18n = Haiku; gán nhãn, release, Legal, duyệt golden, quyết định cấp phát hành = human/PO. **DoD chung:** test trước (TC-ID trong comment); fmt/clippy `-D warnings`; không `unwrap()`; CPU f32 là tham chiếu cho mọi kernel GPU (Constitution 4.2); không log polygon/thống kê màu da/đường dẫn; không ảnh người thật chưa release trong repo công khai; cập nhật tasks/RTM/verification; không sửa spec Approved. **Phụ thuộc chặn:** F03 (chuyển đổi Multiclass/Segmenter + parity), M02 (service, gate, cache), M03 (FaceSet, regions, AnalysisSource) — làm trước với mock.

```mermaid
flowchart LR
  01-->03
  02-->05
  03-->06
  04-->06
  05-->06-->07-->08-->09-->10
  04-->11
  08-->11
  09-->12
  10-->13
  12-->13
  14-.eval.->15
  13-->15
  11-->15
```

## T-M04-01 — Entry lock v2 Multiclass + Segmenter, NOTICE, xử lý op tùy biến (nếu F03 báo)
- **Refs:** REQ-M04-01, AC-M04-01, contracts/models.lock.m04.json, Q1, Q2
- **Depends:** F03 T-F03-02, T-M02-01
- **Files:** `models/models.lock.json`, `models/LICENSES/mediapipe-selfie-*/{LICENSE,NOTICE}`, `models/scripts/convert_selfie.py`
- **Mô tả:** Chuyển Segmenter (F03 chưa làm) + tái dùng Multiclass ONNX của F03; phân rã op tùy biến (time-box 3 giờ/model); điền sha256/io/canary; Multiclass `ship:false` tới Q1.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust (Python tooling); human: AI Eng xác nhận parity
- **Test trước:** TC-INT-PARSE-001 (gate → capability Full/Reduced theo approval)
- **DoD:** [ ] parity IoU ≥ 0,98 fp32 / ≥ 0,97 fp16 mỗi lớp · [ ] speclint xanh
- **Trạng thái:** Todo

## T-M04-02 — Guided filter CPU tham chiếu (luma + màu 3×3) + fast GF + hệ số a,b
- **Refs:** REQ-M04-05, REQ-M04-06, plan §2.6
- **Depends:** —
- **Files:** `crates/literaw-pipeline/src/refine/{guided_cpu,boxfilter}.rs`, `crates/literaw-pipeline/tests/guided.rs`, `crates/literaw-pipeline/benches/guided.rs`
- **Mô tả:** Box filter bằng tổng tích lũy f64 (chống sai số), GF luma/màu (nghịch đảo 3×3 giải tích), fast GF (subsample s), xuất `GfCoeffs`; rayon theo dải.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-PARSE-004 (so brute-force ≤ 1e-5; guide hằng → q = mean p; ε→∞ → q = box(p); fast vs full ΔIoU ≤ 0,005)
- **DoD:** [ ] bench 4096×2731 luma ≤ 900 ms CPU Tier B (một lớp)
- **Trạng thái:** Todo

## T-M04-03 — Suy luận Multiclass: toàn ảnh + ROI mặt xoay + softmax + hợp nhất xác suất
- **Refs:** REQ-M04-02, plan §2.3
- **Depends:** T-M04-01, M03 T-M03-07, T-M02-09
- **Files:** `crates/literaw-ai/src/parsing/{multiclass,fuse}.rs`, `crates/literaw-ai/tests/parsing_fuse.rs`
- **Mô tả:** Letterbox/ROI affine (dùng `AnalysisSource::sample_affine`), softmax nếu cần, warp ngược xác suất về lưới mask (bilinear), trọng số feather, renorm; `max_parse_faces`.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-PARSE-003 (proptest Σ_c = 1, ∈ [0,1]; ROI trọng số 1 trong 80%; warp nghịch ≤ 0,5 px)
- **DoD:** [ ] hủy giữa lượt ROI ≤ 200 ms
- **Trạng thái:** Todo

## T-M04-04 — Raster polygon SDF (anti-alias, giãn/feather theo IOD), plane cục bộ theo mặt, lớp bộ phận
- **Refs:** REQ-M04-03, plan §2.4, M03 landmark-regions
- **Depends:** M03 T-M03-03
- **Files:** `crates/literaw-ai/src/parsing/polygon.rs`, `crates/literaw-ai/tests/parsing_polygon.rs`
- **Mô tả:** SDF tới polygon (khoảng cách có dấu, winding), α = smoothstep; circle iris ∩ eye; lip upper/lower; under_eye; nostrils; protect; plane cục bộ IOD_local ≤ 256.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PARSE-005 (diện tích hình chuẩn ±0,5%; AA đơn điệu theo khoảng cách; bất biến tỉ lệ: cùng polygon ở 2 độ phân giải → IoU ≥ 0,99 sau resample)
- **DoD:** [ ] `#![forbid(unsafe_code)]`
- **Trạng thái:** Todo

## T-M04-05 — Skin cổ điển (Mahalanobis Oklab theo mẫu landmark) + YCbCr dự phòng + Segmenter (cấp Reduced)
- **Refs:** REQ-M04-09, REQ-M04-10, plan §2.7, AC-M04-07
- **Depends:** T-M02-09, M03 T-M03-03
- **Files:** `crates/literaw-ai/src/parsing/{classic,segmenter}.rs`, `crates/literaw-ai/tests/parsing_classic.rs`
- **Mô tả:** Lấy mẫu `skin_sample_patches`, loại 10% hai đầu, μ/Σ (λ ổn định), xác suất mềm; YCbCr chỉ khi < 200 mẫu (conf ≤ 0,5); Segmenter × classic → face/body skin.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust (Imaging review)
- **Test trước:** TC-UNIT-PARSE-006 (dữ liệu tổng hợp Gauss biết trước μ/Σ; nhiều tông da tổng hợp Monk 1–10 → recall ≥ 0,95 trên vùng da tổng hợp; neon cast → `low_confidence`)
- **DoD:** [ ] không ngưỡng màu cố định nào ngoài nhánh YCbCr dự phòng
- **Trạng thái:** Todo

## T-M04-06 — Ghép `face_skin`/`body_skin`/`neck`/hair (GF) + teeth + confidence + capability → `MaskSet`
- **Refs:** REQ-M04-04, REQ-M04-07, REQ-M04-08, REQ-M04-09, REQ-M04-11, plan §2.5, §2.8
- **Depends:** T-M04-02, T-M04-03, T-M04-04, T-M04-05
- **Files:** `crates/literaw-ai/src/parsing/{compose,teeth,confidence,service}.rs`, `crates/literaw-ai/tests/parsing_compose.rs`
- **Mô tả:** Công thức §2.5; gán mặt sở hữu (Voronoi trọng số); teeth heuristic; confidence; chọn cấp theo gate/model; `PersonParsingService::parse`.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Opus nếu fail 2 lần)
- **Test trước:** TC-UNIT-PARSE-007 (face_skin ≤ 1 − protect từng pixel; teeth < 5% → rỗng; confidence giảm theo cờ M03), TC-INT-PARSE-004 (low_confidence)
- **DoD:** [ ] CPU 2 lần bit-identical (TC-UNIT-PARSE-002)
- **Trạng thái:** Todo

## T-M04-07 — Định dạng `MaskSet` LRMK + AiResultCache + fuzz
- **Refs:** REQ-M04-07, REQ-M04-12, contracts/mask-format.md §4, AC-M04-05
- **Depends:** T-M04-06, T-M02-10
- **Files:** `crates/literaw-ai/src/parsing/format.rs`, `crates/literaw-ai/tests/parsing_format.rs`, `fuzz/fuzz_targets/maskset.rs`
- **Mô tả:** Serialize/deserialize kiểm giới hạn; zstd; key cache (ctx M03 + FaceSet hash + options).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PARSE-001 (round-trip; header sai/độ dài quá → BadCache, không panic; key độc lập DevelopParams)
- **DoD:** [ ] fuzz 10 phút không crash
- **Trạng thái:** Todo

## T-M04-08 — WGSL guided filter + fast guided upsampling (A04) + parity CPU
- **Refs:** REQ-M04-05, REQ-M04-06, REQ-M04-13, AC-M04-04, AC-M04-09
- **Depends:** T-M04-02, T-M04-07, F02/P11 GPU executor
- **Files:** `crates/literaw-gpu/src/kernels/{box_filter,guided_filter,guided_upsample}.wgsl`, `crates/literaw-gpu/src/refine.rs`, `crates/literaw-gpu/tests/guided_parity.rs`
- **Mô tả:** Box 2 pass tách (shared memory), GF luma/màu, upsample a,b + q = A·I + B, halo theo level; `bytemuck` struct tham số.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (GPU) — Opus nếu fail 2 lần
- **Test trước:** TC-INT-PARSE-005 (GPU vs CPU mean |Δα| ≤ 1/255, max ≤ 3/255; WARP trên CI)
- **DoD:** [ ] VRAM đỉnh ≤ 200 MB ở 4096 · [ ] bench Tier B ≤ 80 ms
- **Trạng thái:** Todo

## T-M04-09 — Node A03/A04 vào graph (theo CHG-001) + tile export không seam + mask atlas
- **Refs:** REQ-M04-06, REQ-M04-12, AC-M04-04, AC-M04-05, Q7
- **Depends:** T-M04-08; CHG-001 (node A*) Approved; M03 T-M03-08; liên kết T-P02-CHG1-04
- **Files:** `crates/literaw-pipeline/src/nodes/{a03,a04}.rs`, `crates/literaw-core/src/graph/nodes_ai.rs`, `crates/literaw-pipeline/tests/a04_tiles.rs`
- **Mô tả:** Đăng ký node; key không chứa develop; `mask_at(class, face, level, roi)` cấp R8 cho atlas N14/N15; halo tile.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-PARSE-002 (61MP tile 1024² vs full-frame: ΔE2000 max ≤ 0,1 sau áp mock R01), TC-INT-PARSE-003 (kéo slider 50 lần → A03 span = 0)
- **DoD:** [ ] TC-INT-PIPE-009/013 vẫn xanh
- **Trạng thái:** Todo

## T-M04-10 — IPC `mask_ai_generate{face_parts|person}`, `ai_parsing_capability`, `ai://mask-ready`, sidecar ref (theo CHG-002)
- **Refs:** REQ-M04-16, REQ-M04-17, REQ-M04-18, AC-M04-11, AC-M04-12, contracts/ipc-parsing.md, Q9
- **Depends:** T-M04-09; CHG-002 Approved (liên kết T-P13-CHG2-03)
- **Files:** `src-tauri/src/commands/mask_ai.rs`, `src-tauri/src/events/ai_mask.rs`, `src-tauri/tests/parsing_ipc.rs`
- **Mô tả:** Command job/cache; event; tham chiếu sidecar + `maskset_hash`; tái tạo khi cache trống; scrub log; đếm mạng.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-PARSE-006, TC-INT-PARSE-007
- **DoD:** [ ] `gen-contracts` diff = 0
- **Trạng thái:** Todo

## T-M04-11 — UI lớp mask người + trạng thái cấp năng lực + low_confidence + i18n/tooltip/guide
- **Refs:** spec §6, REQ-M04-08, REQ-M04-09
- **Depends:** T-M04-10
- **Files:** `ui/src/lib/mask/{PersonPartsPicker,AiCapabilityNotice}.svelte`, `locales/{vi,en}.json`, `docs/guide/{vi,en}/05-mask-*.md`
- **Mô tả:** Chọn lớp (bàn phím), nhóm Mắt/Môi, thông báo cấp, nhãn low_confidence; key `edit.mask.person_*` đủ 4 trường.
- **Routing:** UI model=sonnet · effort=medium · agent=implementer-ui; i18n model=haiku · agent=i18n-translator (Opus review thuật ngữ)
- **Test trước:** Vitest (lớp không có ở cấp hiện tại bị vô hiệu kèm lý do); TC-E2E-PARSE-001
- **DoD:** [ ] parity vi/en · [ ] tooltip ≤ 80 · [ ] AA, không chỉ dựa màu
- **Trạng thái:** Todo

## T-M04-12 — Harness eval `literaw-eval parse` (IoU, soft-IoU, Boundary-F, leakage, trimap tóc, bias bootstrap)
- **Refs:** REQ-M04-14, REQ-M04-15, plan §5.3
- **Depends:** T-M04-06, M03 T-M03-12 (khung eval)
- **Files:** `tools/literaw-eval/src/parse/**`, `tools/literaw-eval/tests/parse_metrics.rs`
- **Mô tả:** Đọc nhãn CVAT/Label Studio → định dạng nội bộ; chỉ số §5.3 ở mask res và full-res; theo cấp, nhóm Monk, lát cắt; báo cáo không ảnh.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust; test: haiku
- **Test trước:** TC-UNIT-PARSE-008 (metric trên mask tổng hợp đáp án biết trước)
- **DoD:** [ ] chạy offline trên runner tự host
- **Trạng thái:** Todo

## T-M04-13 — Perf ma trận tier + parity DML/CPU (TC-INT-AI-002)
- **Refs:** spec §5, REQ-M04-13
- **Depends:** T-M04-09, T-M04-10
- **Files:** `crates/literaw-ai/benches/parsing.rs`, `specs/features/SPEC-M04-face-skin-parsing/verification.md` (§2)
- **Mô tả:** TC-PERF-PARSE-001…004 trên M-I/M-B/M-A/CPU, 24/45/61MP, 1/4/8 mặt.
- **Routing:** chạy: human (QA) · tổng hợp: model=sonnet · effort=low
- **Test trước:** —
- **DoD:** [ ] mọi ô có số hoặc lý do
- **Trạng thái:** Todo

## T-M04-14 — Bộ eval parsing: release, gán nhãn 15 lớp + trimap tóc + Monk (human)
- **Refs:** plan §5.1–5.2, Q6, BLK-002, BLK-008 §8.4 #2
- **Depends:** T-M04-12 (định dạng); release template (Legal); dùng chung ảnh với M03 T-M03-13
- **Files:** `testdata/eval-parse/MANIFEST.json` (bucket private), `releases/` (private)
- **Mô tả:** ≥ 200 ảnh người Á + bổ sung Monk cực trị; CVAT/Label Studio tự host; QC 2 người; 30% không pre-label.
- **Routing:** model=human · agent=QA + annotator + AI Eng (Haiku kiểm manifest)
- **Test trước:** CI chặn ảnh thiếu `release_id`
- **DoD:** [ ] inter-annotator đạt ngưỡng plan §5.1 · [ ] n ≥ 30/nhóm hoặc "không đủ dữ liệu"
- **Trạng thái:** Todo

## T-M04-15 — Chạy accuracy + bias mọi cấp, quyết định cấp phát hành, cập nhật BLK-008, verification
- **Refs:** AC-M04-01/02/03/07/08/10, REQ-M04-14, REQ-M04-15, BLK-008 §8.4
- **Depends:** T-M04-14, T-M04-13, T-M04-11
- **Files:** `reports/bias-m04-<date>.md` (nội bộ), `specs/features/SPEC-M04-face-skin-parsing/verification.md`, `docs/01-pm/05_RISK_BLOCKER_REGISTER.md` (BLK-008 trạng thái)
- **Mô tả:** Full/Reduced/Basic × CPU/GPU; bảng §5; gate bias; đề xuất cấp mặc định 1.0; BLK-008 → Mitigating/Closed theo DoD §8.4.
- **Routing:** chạy: human (QA) · phân tích & đề xuất: model=opus · effort=high · agent=reviewer; quyết định: PO + Legal
- **Test trước:** —
- **DoD:** [ ] mọi cấp ship có gate bias đạt · [ ] ký duyệt PO/Legal
- **Trạng thái:** Todo
