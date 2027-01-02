---
id: TASKS-M04
spec: SPEC-M04
status: Active
---
# Tasks — SPEC-M04 (Face/skin parsing Track A)

Routing SDD §7.2: toán ảnh/joint bilateral/WGSL/hợp nhất xác suất = Sonnet high (Opus nếu fail 2 lần); IPC/UI/cache = Sonnet medium; fixture/test từ AC, i18n = Haiku; gán nhãn, release, Legal, duyệt golden, quyết định cấp phát hành = human/PO. **DoD chung:** test trước (TC-ID trong comment); fmt/clippy `-D warnings`; không `unwrap()`; CPU f32 là tham chiếu cho mọi kernel GPU (Constitution 4.2); không log polygon/thống kê màu da/đường dẫn; không ảnh người thật chưa release trong repo công khai; không thêm dependency (spec Q13); cập nhật tasks/RTM/verification; không sửa spec Approved. **Gate bắt đầu:** spec Approved (CHG-0052). Phụ thuộc M01/M02/M03/P02/P11 ghi trong `Depends` — có thể làm với mock backend trước. Multiclass `ship:false` tới khi có `approval` (spec Q1); Segmenter `ship:true` tới 2027-07-02 (CHG-0116). Flag `person_parsing` chưa có trong mã. **Bố cục crate (plan §2.1):** không có crate `literaw-pipeline`; `literaw-ai` không phụ thuộc crate nội bộ nào; phần cần toán màu nằm ở `literaw-core`. **Tránh vòng phụ thuộc:** T-M01-06 cần T-M04-08, T-M01-07 cần T-M04-09, T-P13-CHG2-03 cần T-M04-10 — không thêm chiều ngược lại.

```mermaid
flowchart LR
  04-->03
  01-->03
  01-->05
  04-->05
  02-->06
  03-->06
  05-->06-->07-->08-->09-->10-->11
  02-->08
  06-->12
  08-->12
  09-->13
  10-->13
  12-->14-->15
  13-->15
  11-->15
```

## T-M04-01 — Entry lock v2 Multiclass + Segmenter, NOTICE, chuyển đổi Segmenter
- **Refs:** REQ-M04-01, AC-M04-01, contracts/models.lock.m04.json, plan §2.9, Q1, Q2
- **Depends:** T-F03-02, T-M02-01, T-M02-15
- **Files:** `models/models.lock.json`, `models/LICENSES/mediapipe-selfie-multiclass-256/{LICENSE,NOTICE}`, `models/LICENSES/mediapipe-selfie-segmenter/{LICENSE,NOTICE}`, `crates/literaw-core/tests/ai_gate.rs`
- **Mô tả:** Nâng entry spike Multiclass thành ship-candidate theo contract (artefact ONNX của F03, không chuyển lại); tải + chuyển Segmenter bản vuông 256² bằng `models/scripts/*` đã merge; điền sha256/size/tên tensor/`norm`/canary. `providers: [cpu]`, fp16 `bundled:false`. Cả hai `ship:false` tới khi có `approval` (Multiclass: xác nhận văn bản của Google; Segmenter: Legal chấp nhận dataset). Segmenter không chuyển được → báo Tech Lead (cấp Reduced không ship, còn Basic).
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust (Python tooling); human: AI Eng xác nhận parity
- **Test trước:** TC-INT-PARSE-001 phần gate (build release chặn cả hai entry khi `ship:false`; thiếu `approval` → bị chặn; có `approval` → qua)
- **DoD:** [x] parity Segmenter IoU ≥ 0,98 fp32 so TFLite (Multiclass: dẫn số F03) · [x] speclint `models` xanh
- **Trạng thái:** Done (PR #PRNUM). Segmenter ONNX fp32/fp16 IoU 1,000000; detector, landmark và Segmenter `ship:true` theo CHG-0116 (hết hạn 2027-07-02); Multiclass không duyệt, `ship:false`, tính năng v1 không được phụ thuộc

## T-M04-02 — Joint bilateral nhiều plane + lưới 1/4 (CPU tham chiếu)
- **Refs:** REQ-M04-05, REQ-M04-06, plan §2.6
- **Depends:** T-M01-03
- **Files:** `crates/literaw-core/src/mask/refine.rs`, `crates/literaw-core/tests/mask_joint_bilateral.rs`, `crates/literaw-core/benches/mask_refine.rs`, `crates/literaw-core/Cargo.toml` (khai báo bench)
- **Mô tả:** `joint_bilateral_multi` (contract): nhiều plane dùng chung trọng số `k`, song song theo dải hàng, cùng công thức và `SIGMA_R` với `JointBilateral` đã merge; đường tính trên lưới 1/4 rồi nâng về mask res (plan §2.6). Không đổi hành vi của `JointBilateral`/`run_chain`. Không guided filter (RISK-018).
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-PARSE-004 (từng plane = `JointBilateral::smooth` ≤ 1e-6; guide hằng → Gauss thường; mask hằng giữ nguyên; tile + halo = toàn khung bit-identical; lưới 1/4 vs đầy đủ ΔIoU ≤ 0,005)
- **DoD:** [x] bench mask res 4096×2731 trong ngân sách §5 (CPU ≤ 900 ms mọi lớp) · [x] TC-UNIT-MASK-009/010 vẫn xanh
- **Trạng thái:** Done (PR #390)

## T-M04-03 — Suy luận Multiclass: toàn ảnh + ROI mặt xoay + hợp nhất xác suất
- **Refs:** REQ-M04-02, plan §2.3
- **Depends:** T-M04-01, T-M04-04, T-M03-07, T-M02-09
- **Files:** `crates/literaw-ai/src/parsing/{mod,multiclass,fuse}.rs`, `crates/literaw-ai/tests/parsing_fuse.rs`
- **Mô tả:** Lượt toàn ảnh **stretch** 256² (không letterbox); ROI affine qua `AnalysisSource::sample_affine`; output đã softmax → dùng trực tiếp; warp ngược xác suất về lưới mask (bilinear), trọng số feather, renorm; `ai.parsing.max_parse_faces` (mặc định 8, 1..16).
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-UNIT-PARSE-003 (proptest Σ_c = 1, ∈ [0,1]; ROI trọng số 1 trong 80%; warp nghịch ≤ 0,5 px; tổng kênh model = 1 ± 1e-3)
- **DoD:** [x] hủy giữa lượt ROI ≤ 200 ms
- **Trạng thái:** Done (PR #427)

## T-M04-04 — Kiểu `MaskSet`/`MaskClass` + raster polygon SDF (anti-alias, giãn/feather theo IOD), plane cục bộ theo mặt
- **Refs:** REQ-M04-03, REQ-M04-07, plan §2.4, contracts/parsing_types.rs, M03 landmark-regions
- **Depends:** T-M03-03
- **Files:** `crates/literaw-ai/src/parsing/{mod,types,polygon}.rs`, `crates/literaw-ai/src/lib.rs` (khai báo mod), `crates/literaw-ai/tests/parsing_polygon.rs`
- **Mô tả:** Kiểu dữ liệu theo contract (không `Debug` trên pixel). SDF tới polygon (khoảng cách có dấu, winding), α = smoothstep; circle iris ∩ eye; lip upper/lower; under_eye; nostrils; protect; plane cục bộ IOD_local ≤ 256.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PARSE-005 (diện tích hình chuẩn ±0,5%; AA đơn điệu theo khoảng cách; bất biến tỉ lệ: cùng polygon ở 2 độ phân giải → IoU ≥ 0,99 sau resample)
- **DoD:** [x] không `unsafe` trong module `parsing`
- **Trạng thái:** Done (PR #395)

## T-M04-05 — Skin cổ điển (Mahalanobis Oklab theo mẫu landmark) + YCbCr dự phòng + Segmenter (cấp Reduced)
- **Refs:** REQ-M04-09, REQ-M04-10, plan §2.7, AC-M04-07
- **Depends:** T-M04-01, T-M04-04, T-M02-09, T-M03-03
- **Files:** `crates/literaw-core/src/analysis/parsing/{mod,classic}.rs`, `crates/literaw-core/src/analysis/mod.rs` (khai báo mod), `crates/literaw-ai/src/parsing/segmenter.rs`, `crates/literaw-ai/src/parsing/mod.rs` (khai báo mod), `crates/literaw-core/tests/parsing_classic.rs`
- **Mô tả:** Lấy mẫu `skin_sample_patches`, loại 10% hai đầu, μ/Σ (λ ổn định), xác suất mềm; YCbCr chỉ khi < 200 mẫu (conf ≤ 0,5); Segmenter × classic → face/body skin.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust (Imaging review)
- **Test trước:** TC-UNIT-PARSE-006 (dữ liệu tổng hợp Gauss biết trước μ/Σ; nhiều tông da tổng hợp Monk 1–10 → recall ≥ 0,95 trên vùng da tổng hợp; neon cast → `low_confidence`)
- **DoD:** [x] không ngưỡng màu cố định nào ngoài nhánh YCbCr dự phòng
- **Trạng thái:** Done (PR #398)

## T-M04-06 — Ghép `face_skin`/`body_skin`/`neck`/hair + teeth + confidence + capability → `MaskSet`
- **Refs:** REQ-M04-04, REQ-M04-07, REQ-M04-08, REQ-M04-09, REQ-M04-11, plan §2.2, §2.5, §2.8, Q10
- **Depends:** T-M04-02, T-M04-03, T-M04-04, T-M04-05
- **Files:** `crates/literaw-core/src/analysis/parsing/{mod,compose,teeth,confidence,service}.rs`, `crates/literaw-core/tests/parsing_compose.rs`
- **Mô tả:** Công thức §2.5; gán mặt sở hữu (Voronoi trọng số); `neck` theo Q10; teeth heuristic; confidence; chọn cấp theo gate/model và param `ai.parsing.capability`; `PersonParsingService::parse`.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (Opus nếu fail 2 lần)
- **Test trước:** TC-UNIT-PARSE-007 (face_skin ≤ 1 − protect từng pixel; teeth < 5% → rỗng; confidence giảm theo cờ M03), TC-UNIT-PARSE-002 (CPU 2 lần bit-identical), TC-INT-PARSE-001 phần cấp (Full/Reduced/Basic/None), TC-INT-PARSE-004 (low_confidence)
- **DoD:** [ ] overlay `neck` do Imaging duyệt (Q10)
- **Trạng thái:** Done (PR #433)

## T-M04-07 — Định dạng `MaskSet` LRMK + AiResultCache + fuzz
- **Refs:** REQ-M04-07, REQ-M04-12, contracts/mask-format.md §4, AC-M04-05
- **Depends:** T-M04-06, T-M02-10
- **Files:** `crates/literaw-ai/src/parsing/{mod,format}.rs`, `crates/literaw-ai/tests/parsing_format.rs`, `crates/literaw-core/src/analysis/parsing/service.rs`, `fuzz/fuzz_targets/maskset.rs`, `fuzz/Cargo.toml` (khai báo bin)
- **Mô tả:** Serialize/deserialize kiểm giới hạn trước khi cấp phát; payload không tự nén (cache M02 đã zstd); khóa `analysis_key` qua `AiCachePort` (REQ-P02-26); `faceset_hash` khác → miss và ghi đè.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-UNIT-PARSE-001 (round-trip; header sai/độ dài quá → BadCache, không panic; key độc lập DevelopParams; đổi `FaceSet` → miss)
- **DoD:** [ ] fuzz 10 phút không crash
- **Trạng thái:** Done (PR #436)

## T-M04-08 — `MaskRefine` (A04): CPU tham chiếu + WGSL joint bilateral + parity
- **Refs:** REQ-M04-05, REQ-M04-06, REQ-M04-13, AC-M04-04, AC-M04-09, plan §2.6
- **Depends:** T-M04-02, T-M04-07, T-M01-04, T-P11-02
- **Files:** `crates/literaw-core/src/analysis/mask_refine.rs`, `crates/literaw-core/src/analysis/mod.rs` (khai báo mod), `crates/literaw-core/tests/mask_refine.rs`, `crates/literaw-gpu/shaders/mask/mask_refine.wgsl`, `crates/literaw-gpu/src/nodes/mask_refine.rs`, `crates/literaw-gpu/src/nodes/mod.rs` (khai báo mod), `crates/literaw-gpu/tests/mask_refine_parity.rs`
- **Mô tả:** `mask_at(class, face, RenderRegion)`: song tuyến qua `CoordMap`, joint bilateral `σ_s` = 1 px mask chỉ cho plane xác suất khi đích mịn hơn mask, đích thô hơn → mip box; guide trung tính ở level đích (biến đổi A01, dùng lại cho Auto Mask T-M01-06 qua `GuideSource`); halo `⌈2σ_s⌉ + 1`; `bytemuck` struct tham số.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust (GPU) — Opus nếu fail 2 lần
- **Test trước:** TC-INT-PARSE-005 (GPU vs CPU mean |Δα| ≤ 1/255, max ≤ 3/255; WARP trên CI); unit CPU: tile + halo = toàn khung bit-identical
- **DoD:** [x] VRAM đỉnh ≤ 200 MB ở 4096 · [x] naga offset test struct
- **Trạng thái:** Done (PR #462)

## T-M04-09 — Executor A03/A04 (node đã có trong P02) + tile export không seam
- **Refs:** REQ-M04-06, REQ-M04-12, AC-M04-04, AC-M04-05, Q7
- **Depends:** T-M04-08, T-M03-08, T-P02-20, T-P11-13
- **Files:** `crates/literaw-core/src/analysis/parsing/{mod,node}.rs`, `crates/literaw-core/src/analysis/mask_refine.rs`, `crates/literaw-core/tests/parsing_nodes.rs`
- **Mô tả:** Gắn executor thật vào `A03`/`A04` đã khai báo trong `literaw-core::graph::registry` (không khai báo lại node; `/ai/parsing/*` → A03 đã merge); khóa `analysis_key`/`mask_key` không chứa develop; cấp R8 cho N14/N15; halo tile.
- **Routing:** model=sonnet · effort=high · agent=implementer-rust
- **Test trước:** TC-INT-PARSE-002 (61MP tile 1024² vs full-frame: ΔE2000 max ≤ 0,1 sau áp mock R01), TC-INT-PARSE-003 (kéo slider 50 lần → A03 span = 0)
- **DoD:** [x] TC-INT-PIPE-009/013 vẫn xanh
- **Trạng thái:** Done (PR #702)

## T-M04-10 — IPC `mask_ai_generate{face_parts|person}`, `ai_parsing_capability`, `job://done{ai.mask}`, tham chiếu sidecar
- **Refs:** REQ-M04-16, REQ-M04-17, REQ-M04-18, AC-M04-11, AC-M04-12, contracts/ipc-parsing.md, Q9
- **Depends:** T-M04-09, T-M01-10, T-M03-08 (hạ nguồn: T-P13-CHG2-03 dùng kết quả task này)
- **Files:** `crates/literaw-app/src/ipc/mask_ai.rs`, `crates/literaw-app/src/ipc/{mod,commands}.rs` (đăng ký command), `crates/literaw-app/tests/parsing_ipc.rs`, `specs/features/SPEC-F04-typed-ipc/contracts/ipc-schema.json` + `ui/src/lib/ipc/bindings.ts` (sinh bởi `gen-contracts`), `specs/changes/CHG-nnnn-m01-airef-capability/proposal.md`; sau khi CHG được duyệt: `crates/literaw-core/src/params/mask.rs`, `specs/features/SPEC-M01-mask-engine/contracts/mask.schema.json` (sinh)
- **Mô tả:** Trước khi code: mở CHG cộng thêm trường `capability` vào `AiRef` của M01 (schema P13 bắt buộc) rồi dừng chờ duyệt. Command dùng JobKind `ai`/cache; `job://done` với `summary.kind = "ai.mask"`, không event `ai://` mới; tạo mask qua đường của M01 (1 entry `mask_add`); `faceRef` ghép bằng `match_faces`; tái tạo khi cache trống; flag `person_parsing`; scrub log; đếm mạng.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust
- **Test trước:** TC-INT-PARSE-006, TC-INT-PARSE-007
- **DoD:** [ ] `gen-contracts` diff = 0 · [ ] mask ghi ra hợp lệ theo `sidecar.schema.json` `$defs/ai_owner`
- **Trạng thái:** Partial (đã triển khai IPC và tham chiếu theo CHG-0103. App desktop còn thiếu host A01/A02 và đường cấp A03 cho renderer)

## T-M04-11 — UI lớp mask người + trạng thái cấp năng lực + low_confidence + i18n/tooltip/guide
- **Refs:** spec §6, REQ-M04-08, REQ-M04-09
- **Depends:** T-M04-10, T-M01-12
- **Files:** `ui/src/lib/develop/mask/{PersonPartsPicker,AiCapabilityNotice}.svelte`, `ui/src/lib/develop/mask/__tests__/PersonPartsPicker.test.ts`, `locales/{vi,en}.json`, `docs/05-ux/user-guide/vi/05-mask-chinh-cuc-bo.md`, `docs/05-ux/user-guide/en/05-mask-chinh-cuc-bo.md`
- **Mô tả:** Chọn lớp (bàn phím), nhóm Mắt/Môi, thông báo cấp, nhãn low_confidence; key `edit.mask.person_*` đủ 4 trường; chuỗi trạng thái `common.mask.ai_*`; thêm 3 anchor guide của spec §6.
- **Routing:** UI model=sonnet · effort=medium · agent=implementer-ui; i18n model=haiku · effort=low · agent=i18n-translator (Opus review thuật ngữ)
- **Test trước:** Vitest (lớp không có ở cấp hiện tại bị vô hiệu kèm lý do); TC-E2E-PARSE-001
- **DoD:** [x] parity vi/en · [x] tooltip ≤ 80 · [x] AA, không chỉ dựa màu
- **Trạng thái:** Done (PR #760)

## T-M04-12 — Harness eval `literaw-eval parse` (IoU, soft-IoU, Boundary-F, leakage, trimap tóc, bias bootstrap)
- **Refs:** REQ-M04-14, REQ-M04-15, plan §5.3
- **Depends:** T-M04-06, T-M04-08, T-M03-12
- **Files:** `tools/literaw-eval/src/parse/**`, `tools/literaw-eval/src/main.rs` (đăng ký lệnh con), `tools/literaw-eval/tests/parse_metrics.rs`
- **Mô tả:** Đọc nhãn CVAT/Label Studio → định dạng nội bộ; chỉ số §5.3 ở mask res và full-res; theo cấp, nhóm Monk (n < 30 → "không đủ dữ liệu"), gate DEC-031 + mục tiêu thiết kế, lát cắt; báo cáo không ảnh.
- **Routing:** model=sonnet · effort=medium · agent=implementer-rust; test: haiku
- **Test trước:** TC-UNIT-PARSE-008 (metric trên mask tổng hợp đáp án biết trước)
- **DoD:** [ ] chạy offline trên runner tự host
- **Trạng thái:** Done (PR #493)

## T-M04-13 — Perf ma trận tier + đo VRAM + parity GPU
- **Refs:** spec §5, REQ-M04-13, Q3
- **Depends:** T-M04-09, T-M04-10
- **Files:** `crates/literaw-core/benches/parsing.rs`, `crates/literaw-core/Cargo.toml` (khai báo bench), `specs/features/SPEC-M04-face-skin-parsing/verification.md` (§2)
- **Mô tả:** Đo M-I/M-B/M-A/CPU, 24/45/61MP, 1/4/8 mặt; VRAM riêng của Multiclass; TC-INT-AI-002 chỉ chạy khi entry lock bật DirectML. Lệch ngân sách §5 → mở CHG.
- **Routing:** chạy: human (QA) · tổng hợp: model=sonnet · effort=low
- **Test trước:** TC-PERF-PARSE-001…004 (viết bench trước khi chạy ma trận), TC-INT-AI-002
- **DoD:** [x] mọi ô có số hoặc lý do
- **Trạng thái:** Done (PR #745)

## T-M04-14 — Bộ eval parsing: release, gán nhãn 15 lớp + trimap tóc + Monk (human)
- **Refs:** plan §5.1–5.2, Q6, BLK-002, BLK-008 §8.4 #2
- **Depends:** T-M04-12 (định dạng nhãn), T-M03-13 (dùng chung ảnh có release). Ngoài task: Model Release template của Legal (07_TEST_DATA §5.1)
- **Files:** `testdata/eval-parse/MANIFEST.json` (bucket private), `releases/` (private)
- **Mô tả:** ≥ 200 ảnh người Á + bổ sung Monk cực trị; CVAT/Label Studio tự host; QC 2 người; 30% không pre-label.
- **Routing:** model=human · agent=QA + annotator + AI Eng; kiểm manifest: model=haiku · effort=low
- **Test trước:** CI chặn ảnh thiếu `release_id`
- **DoD:** [ ] inter-annotator đạt ngưỡng plan §5.1 · [ ] n ≥ 30/nhóm hoặc "không đủ dữ liệu"
- **Trạng thái:** Todo

## T-M04-15 — Chạy accuracy + bias mọi cấp, quyết định cấp phát hành, cập nhật BLK-008, verification
- **Refs:** AC-M04-01/02/03/07/08/10, REQ-M04-14, REQ-M04-15, BLK-008 §8.4, Q1
- **Depends:** T-M04-14, T-M04-13, T-M04-11
- **Files:** `reports/bias-m04-<date>.md` (nội bộ), `specs/features/SPEC-M04-face-skin-parsing/verification.md`, `docs/01-pm/05_RISK_BLOCKER_REGISTER.md` (BLK-008 trạng thái)
- **Mô tả:** Full/Reduced/Basic trên CPU và mọi provider được bật; bảng §5; gate bias DEC-031; đề xuất cấp mặc định 1.0 theo `approval` hiện có (Full → Reduced → Basic); BLK-008 → Mitigating/Closed theo DoD §8.4.
- **Routing:** chạy: human (QA) · phân tích & đề xuất: model=opus · effort=high · agent=reviewer; quyết định: PO + Legal
- **Test trước:** TC-INT-AI-001, TC-GOLD-PARSE-001…006 (kịch bản dùng harness T-M04-12, viết trước khi chạy bộ eval)
- **DoD:** [ ] mọi cấp ship có gate bias đạt; cấp chưa qua eval → áp tự động tắt · [ ] ký duyệt PO/Legal
- **Trạng thái:** Todo
